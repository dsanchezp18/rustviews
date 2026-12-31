//! First stage of the interpreter: comments, replacement variables and `for`
//! loops. The result is the flat list of commands a program would run.

use std::collections::HashMap;

mod arithmetic;

type Vars = HashMap<String, String>;

// Control flow that changes which lines run. Passing these through would give
// wrong results, so they stop the program until they are implemented.
const UNSUPPORTED: [&str; 8] = [
    "if", "else", "endif", "while", "wend", "subroutine", "call", "include",
];

struct Line {
    number: usize,
    text: String,
}

pub fn expand(source: &str) -> Result<Vec<String>, String> {
    let mut output = Vec::new();
    run(&read_lines(source), &mut Vars::new(), &mut output)?;
    Ok(output)
}

/// Drop comments and blank lines, and join lines that end in ` _`.
fn read_lines(source: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut pending: Option<Line> = None;

    for (index, raw) in source.lines().enumerate() {
        let code = strip_comment(raw).trim();
        let mut line = pending.take().unwrap_or(Line {
            number: index + 1,
            text: String::new(),
        });

        if code == "_" || code.ends_with(" _") {
            line.text.push_str(&code[..code.len() - 1]);
            pending = Some(line);
            continue;
        }
        line.text.push_str(code);
        if !line.text.is_empty() {
            lines.push(line);
        }
    }
    lines.extend(pending);
    lines
}

/// An apostrophe starts a comment unless it is inside double quotes.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (position, character) in line.char_indices() {
        match character {
            '"' => quoted = !quoted,
            '\'' if !quoted => return &line[..position],
            _ => {}
        }
    }
    line
}

fn first_word(text: &str) -> String {
    text.split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn run(lines: &[Line], vars: &mut Vars, output: &mut Vec<String>) -> Result<(), String> {
    let mut index = 0;
    while index < lines.len() {
        let line = &lines[index];
        let at = |message: String| format!("line {}: {message}", line.number);
        let keyword = first_word(&line.text);

        if keyword == "for" {
            let end = matching_next(lines, index).ok_or_else(|| at("for without next".into()))?;
            let header = substitute(line.text[3..].trim(), vars, true).map_err(at)?;
            let (name, values) = loop_values(&header).map_err(at)?;
            for value in values {
                vars.insert(name.clone(), value);
                run(&lines[index + 1..end], vars, output)?;
            }
            index = end + 1;
            continue;
        }
        if keyword == "next" {
            return Err(at("next without for".into()));
        }
        if UNSUPPORTED.contains(&keyword.as_str()) {
            return Err(at(format!("'{keyword}' is not supported yet")));
        }

        match assignment(&line.text) {
            Some((name, expression)) => {
                let value = evaluate(&name, expression, vars).map_err(at)?;
                vars.insert(name, value);
            }
            None => output.push(substitute(&line.text, vars, false).map_err(at)?),
        }
        index += 1;
    }
    Ok(())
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
    if name.starts_with('!') {
        let number = arithmetic::evaluate(&substitute(expression, vars, false)?)?;
        return Ok(number.to_string());
    }

    // strings: quoted text and %variables joined with +
    let mut value = String::new();
    let mut rest = expression;
    loop {
        rest = rest.trim_start();
        if let Some(inner) = rest.strip_prefix('"') {
            let (text, tail) = inner.split_once('"').ok_or("unclosed quote")?;
            value.push_str(text);
            rest = tail;
        } else {
            let end = rest.find('+').unwrap_or(rest.len());
            let term = rest[..end].trim().to_ascii_lowercase();
            let known = vars
                .get(&term)
                .ok_or_else(|| format!("unsupported string expression: {expression}"))?;
            value.push_str(known);
            rest = &rest[end..];
        }
        rest = rest.trim_start();
        if rest.is_empty() {
            return Ok(value);
        }
        rest = rest
            .strip_prefix('+')
            .ok_or_else(|| format!("unsupported string expression: {expression}"))?;
    }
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
    if step == 0.0 {
        return Err("for step cannot be zero".into());
    }

    let count = ((stop - start) / step + 1e-9).floor();
    let values = (0..)
        .take_while(|i| f64::from(*i) <= count)
        .map(|i| (start + f64::from(i) * step).to_string())
        .collect();
    Ok((name, values))
}
