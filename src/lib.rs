//! First stage of the interpreter: replacement variables, `for` loops,
//! `if` blocks, `include` and subroutines. The result is the flat list of commands a program would run.

use std::collections::HashMap;

mod arithmetic;
mod condition;
mod gmm;
mod dpd;
mod distributions;
mod periods;
mod panel;
mod regression;
mod instrumental;
mod server;
mod source;
mod statistics;
mod unitroot;
mod var_model;
mod arima;
mod arima_ml;
mod strings;
mod tidy;
mod workfile;
mod wf1;
mod wf2;

pub use server::serve;
pub use tidy::translate;
pub use workfile::execute;

use source::{first_word, Line, Subroutine};

type Vars = HashMap<String, String>;

const UNSUPPORTED: [&str; 2] = ["while", "wend"];

// stops a subroutine that calls itself
const MAX_CALL_DEPTH: usize = 64;
const MAX_LOOP_ITERATIONS: usize = 100_000;
const MAX_EXPANSION_STEPS: usize = 1_000_000;

/// `run_path` is the program's folder, which `@runpath` returns and `include`
/// paths are relative to.
pub fn expand(source: &str, run_path: &str) -> Result<Vec<String>, String> {
    let lines = source::read(source, run_path)?;
    let (main, subroutines) = source::split_subroutines(lines)?;
    let mut program = Program {
        subroutines,
        vars: Vars::from([("@runpath".to_string(), run_path.to_string())]),
        output: Vec::new(),
        depth: 0,
        steps: 0,
    };
    program.run(&main)?;
    Ok(program.output)
}

struct Program {
    subroutines: HashMap<String, Subroutine>,
    vars: Vars,
    output: Vec<String>,
    depth: usize,
    steps: usize,
}

/// What the lines just run ask for next.
#[derive(PartialEq)]
enum Flow {
    Continue,
    ExitLoop,
    Return,
    Stop,
}

impl Program {
    fn run(&mut self, lines: &[Line]) -> Result<Flow, String> {
        let mut index = 0;
        while index < lines.len() {
            let line = &lines[index];
            self.steps += 1;
            if self.steps > MAX_EXPANSION_STEPS {
                return Err(line.error("program expansion step limit exceeded"));
            }
            let keyword = first_word(&line.text);

            if keyword == "for" {
                let end = matching_next(lines, index)
                    .ok_or_else(|| line.error("for without next"))?;
                let header = substitute(line.text[3..].trim(), &self.vars, true)
                    .map_err(|e| line.error(e))?;
                let (name, values) = loop_values(&header).map_err(|e| line.error(e))?;
                for value in values {
                    self.steps += 1;
                    if self.steps > MAX_EXPANSION_STEPS {
                        return Err(line.error("program expansion step limit exceeded"));
                    }
                    self.vars.insert(name.clone(), value);
                    match self.run(&lines[index + 1..end])? {
                        Flow::Continue => {}
                        Flow::ExitLoop => break,
                        other => return Ok(other),
                    }
                }
                index = end + 1;
                continue;
            }
            if keyword == "if" {
                let (otherwise, end) = matching_endif(lines, index)
                    .ok_or_else(|| line.error("if without endif"))?;
                let text = line.text[2..].trim();
                let condition = text
                    .len()
                    .checked_sub(5)
                    .filter(|start| {
                        text.get(*start..)
                            .is_some_and(|tail| tail.eq_ignore_ascii_case(" then"))
                    })
                    .map(|start| &text[..start])
                    .ok_or_else(|| line.error("expected 'then' at the end of if"))?;

                let branch = if condition::evaluate(condition, &self.vars)
                    .map_err(|e| line.error(e))?
                {
                    &lines[index + 1..otherwise.unwrap_or(end)]
                } else {
                    otherwise.map_or(&lines[end..end], |at| &lines[at + 1..end])
                };
                let flow = self.run(branch)?;
                if flow != Flow::Continue {
                    return Ok(flow);
                }
                index = end + 1;
                continue;
            }
            index += 1;

            if keyword == "else" || keyword == "endif" {
                return Err(line.error(format!("{keyword} without if")));
            }
            if keyword == "exitloop" {
                return Ok(Flow::ExitLoop);
            }
            if keyword == "return" {
                return Ok(Flow::Return);
            }
            if keyword == "next" {
                return Err(line.error("next without for"));
            }
            if keyword == "stop" {
                return Ok(Flow::Stop);
            }
            if keyword == "call" {
                if self.call(line)? == Flow::Stop {
                    return Ok(Flow::Stop);
                }
                continue;
            }
            if UNSUPPORTED.contains(&keyword.as_str()) {
                return Err(line.error(format!("'{keyword}' is not supported yet")));
            }

            match assignment(&line.text) {
                Some((name, expression)) => {
                    let value = evaluate(&name, expression, &self.vars)
                        .map_err(|e| line.error(e))?;
                    self.vars.insert(name, value);
                }
                None => {
                    let command = substitute(&line.text, &self.vars, false)
                        .map_err(|e| line.error(e))?;
                    self.output.push(command);
                }
            }
        }
        Ok(Flow::Continue)
    }

    /// Run a subroutine. Arguments are passed by reference, so a variable given
    /// as an argument receives the parameter's final value.
    fn call(&mut self, line: &Line) -> Result<Flow, String> {
        let text = line.text["call".len()..].trim();
        let (name, list) = match text.split_once('(') {
            Some((name, rest)) => {
                let list = rest.strip_suffix(')').ok_or_else(|| line.error("missing )"))?;
                (name, list)
            }
            None => (text, ""),
        };
        let name = substitute(name.trim(), &self.vars, false)
            .map_err(|e| line.error(e))?
            .to_ascii_lowercase();
        let subroutine = self
            .subroutines
            .get(&name)
            .ok_or_else(|| line.error(format!("unknown subroutine: {name}")))?;
        let parameters = subroutine.parameters.clone();
        let body = subroutine.body.clone();

        let mut arguments = strings::split(list, ',').map_err(|e| line.error(e))?;
        arguments.retain(|argument| !argument.trim().is_empty());
        if arguments.len() != parameters.len() {
            return Err(line.error(format!("{name} takes {} arguments", parameters.len())));
        }
        let mut values = Vec::new();
        for (parameter, argument) in parameters.iter().zip(&arguments) {
            values.push(
                evaluate(parameter, argument.trim(), &self.vars).map_err(|e| line.error(e))?,
            );
        }

        if self.depth == MAX_CALL_DEPTH {
            return Err(line.error("subroutine calls are nested too deeply"));
        }
        let saved: Vec<Option<String>> =
            parameters.iter().map(|p| self.vars.get(p).cloned()).collect();
        self.vars.extend(parameters.iter().cloned().zip(values));
        self.depth += 1;
        let flow = self.run(&body)?;
        self.depth -= 1;

        let results: Vec<Option<String>> =
            parameters.iter().map(|p| self.vars.get(p).cloned()).collect();
        for (parameter, previous) in parameters.iter().zip(saved) {
            match previous {
                Some(value) => self.vars.insert(parameter.clone(), value),
                None => self.vars.remove(parameter),
            };
        }
        for (argument, result) in arguments.iter().zip(results) {
            let key = argument.trim().to_ascii_lowercase();
            if let (true, Some(value)) = (self.vars.contains_key(&key), result) {
                self.vars.insert(key, value);
            }
        }
        // `return` and `exitloop` end at the subroutine; `stop` ends the program
        Ok(if flow == Flow::Stop {
            Flow::Stop
        } else {
            Flow::Continue
        })
    }
}

/// Positions of the `else`, if any, and the `endif` closing the `if` at `start`.
fn matching_endif(lines: &[Line], start: usize) -> Option<(Option<usize>, usize)> {
    let (mut depth, mut otherwise) = (0, None);
    for (index, line) in lines.iter().enumerate().skip(start) {
        match first_word(&line.text).as_str() {
            "if" => depth += 1,
            "else" if depth == 1 => otherwise = Some(index),
            "endif" => {
                depth -= 1;
                if depth == 0 {
                    return Some((otherwise, index));
                }
            }
            _ => {}
        }
    }
    None
}

fn matching_next(lines: &[Line], start: usize) -> Option<usize> {
    let mut depth = 0;
    for (index, line) in lines.iter().enumerate().skip(start) {
        match first_word(&line.text).as_str() {
            "for" => depth += 1,
            "next" => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// `!name = ...` or `%name = ...`
fn assignment(text: &str) -> Option<(String, &str)> {
    let (left, right) = text.split_once('=')?;
    let name = left.trim();
    let rest = name.strip_prefix(['!', '%'])?;
    let valid = !rest.is_empty() && rest.chars().all(|c| c.is_alphanumeric() || c == '_');
    valid.then(|| (name.to_ascii_lowercase(), right.trim()))
}

fn evaluate(name: &str, expression: &str, vars: &Vars) -> Result<String, String> {
    if !name.starts_with('!') {
        return strings::evaluate(expression, vars);
    }

    Ok(number(expression, vars)?.to_string())
}

/// A numeric expression. `@wcount`, `@len` and `@val` take strings, so they are
/// resolved before the arithmetic.
fn number(expression: &str, vars: &Vars) -> Result<f64, String> {
    let mut text = expression.to_string();
    for name in ["@wcount(", "@len(", "@val("] {
        while let Some(start) = text.to_ascii_lowercase().find(name) {
            let open = start + name.len();
            let length = text[open..].find(')').ok_or("missing ) after function")?;
            let argument = strings::evaluate(&text[open..open + length], vars)?;
            let value = match name {
                "@wcount(" => argument.split_whitespace().count().to_string(),
                "@len(" => argument.chars().count().to_string(),
                _ => argument
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| format!("@val of a non-number: {argument}"))?
                    .to_string(),
            };
            text.replace_range(start..=open + length, &value);
        }
    }
    arithmetic::evaluate(&substitute(&text, vars, false)?)
        .map_err(|error| format!("{error} in: {expression}"))
}

/// Replace `{%x}`, `{!x}` and bare `%x`, `!x` with their current values.
/// `keep_first` leaves the loop variable of a `for` header untouched.
fn substitute(text: &str, vars: &Vars, keep_first: bool) -> Result<String, String> {
    let mut result = String::new();
    let mut rest = text;
    if keep_first {
        let end = text.find([' ', '=']).unwrap_or(text.len());
        result.push_str(&text[..end]);
        rest = &text[end..];
    }

    while let Some(position) = rest.find(['{', '%', '!']) {
        result.push_str(&rest[..position]);
        rest = &rest[position..];
        let braced = rest.starts_with('{');
        let body = if braced { &rest[1..] } else { rest };
        let length = body
            .char_indices()
            .skip(1)
            .find(|(_, c)| !(c.is_alphanumeric() || *c == '_'))
            .map_or(body.len(), |(i, _)| i);
        let name = body[..length].to_ascii_lowercase();
        let closed = !braced || body[length..].starts_with('}');

        match vars.get(&name) {
            Some(value) if closed => {
                result.push_str(value);
                rest = &body[length + usize::from(braced)..];
            }
            _ if braced && name.starts_with(['%', '!']) => {
                return Err(format!("unknown replacement variable: {name}"));
            }
            _ => {
                result.push_str(&rest[..1]);
                rest = &rest[1..];
            }
        }
    }
    result.push_str(rest);
    Ok(result)
}

/// Header of `for !i = 1 to 10 step 2` or `for %x gdp cpi`.
fn loop_values(header: &str) -> Result<(String, Vec<String>), String> {
    let end = header.find([' ', '=']).ok_or("incomplete for")?;
    let name = header[..end].to_ascii_lowercase();
    let rest = header[end..].trim();

    if name.starts_with('%') {
        if rest.starts_with(['%', '!']) {
            return Err("for with several variables is not supported yet".into());
        }
        // quoted items may contain spaces
        let mut values = Vec::new();
        for (index, part) in rest.split('"').enumerate() {
            if index % 2 == 1 {
                values.push(part.to_string());
            } else {
                values.extend(part.split_whitespace().map(String::from));
            }
        }
        return Ok((name, values));
    }
    if !name.starts_with('!') {
        return Err("for needs a %string or !number variable".into());
    }

    let range = rest.strip_prefix('=').ok_or("expected = in for")?.to_ascii_lowercase();
    let (start, tail) = range.split_once(" to ").ok_or("expected 'to' in for")?;
    let (stop, step) = tail.split_once(" step ").unwrap_or((tail, "1"));
    let start = arithmetic::evaluate(start)?;
    let stop = arithmetic::evaluate(stop)?;
    let step = arithmetic::evaluate(step)?;
    if !start.is_finite() || !stop.is_finite() || !step.is_finite() {
        return Err("for bounds and step must be finite".into());
    }
    if step == 0.0 {
        return Err("for step cannot be zero".into());
    }

    let count = ((stop - start) / step + 1e-9).floor();
    if count >= MAX_LOOP_ITERATIONS as f64 {
        return Err("for loop iteration limit exceeded".into());
    }
    let iterations = if count < 0.0 { 0 } else { count as usize + 1 };
    let values = (0..iterations)
        .map(|i| (start + i as f64 * step).to_string())
        .collect();
    Ok((name, values))
}
