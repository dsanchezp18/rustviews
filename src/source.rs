//! Reading a program: comments, continued lines, `include` files and
//! `subroutine` blocks.

use std::{collections::HashMap, fs, path::Path, rc::Rc};

// a file that includes itself would otherwise never finish
const MAX_INCLUDE_DEPTH: usize = 16;

#[derive(Clone)]
pub struct Line {
    pub file: Option<Rc<str>>,
    pub number: usize,
    pub text: String,
}

impl Line {
    pub fn error(&self, message: impl std::fmt::Display) -> String {
        match &self.file {
            Some(file) => format!("{file} line {}: {message}", self.number),
            None => format!("line {}: {message}", self.number),
        }
    }
}

pub struct Subroutine {
    pub parameters: Vec<String>,
    pub body: Vec<Line>,
}

pub fn first_word(text: &str) -> String {
    text.split([' ', '\t', '('])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Lines of the program, with included files placed where they are included.
pub fn read(source: &str, folder: &str) -> Result<Vec<Line>, String> {
    let mut lines = Vec::new();
    read_into(source, folder, None, 0, &mut lines)?;
    Ok(lines)
}

fn read_into(
    source: &str,
    folder: &str,
    file: Option<Rc<str>>,
    depth: usize,
    lines: &mut Vec<Line>,
) -> Result<(), String> {
    for line in join_lines(source, file) {
        if first_word(&line.text) != "include" {
            lines.push(line);
            continue;
        }
        if depth == MAX_INCLUDE_DEPTH {
            return Err(line.error("include files are nested too deeply"));
        }

        // paths are relative to the program folder and may omit .prg
        let name = line.text["include".len()..].trim().trim_matches('"');
        let mut path = Path::new(folder).join(name.replace('\\', "/"));
        if path.extension().is_none() {
            path.set_extension("prg");
        }
        let bytes = fs::read(&path).map_err(|_| line.error(format!("cannot include {name}")))?;
        let included = String::from_utf8_lossy(&bytes);
        read_into(&included, folder, Some(name.into()), depth + 1, lines)?;
    }
    Ok(())
}

/// Drop comments and blank lines, and join lines that end in ` _`.
fn join_lines(source: &str, file: Option<Rc<str>>) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut pending: Option<Line> = None;

    for (index, raw) in source.lines().enumerate() {
        let code = strip_comment(raw).trim();
        let mut line = pending.take().unwrap_or_else(|| Line {
            file: file.clone(),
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

/// Separate subroutine definitions, which may appear after their calls.
pub fn split_subroutines(
    lines: Vec<Line>,
) -> Result<(Vec<Line>, HashMap<String, Subroutine>), String> {
    let mut main = Vec::new();
    let mut subroutines = HashMap::new();
    let mut lines = lines.into_iter();

    while let Some(line) = lines.next() {
        match first_word(&line.text).as_str() {
            "subroutine" => {
                let header = line.text["subroutine".len()..].trim();
                let (name, parameters) = parse_header(header).map_err(|e| line.error(e))?;
                let mut body = Vec::new();
                loop {
                    let next = lines.next().ok_or_else(|| line.error("missing endsub"))?;
                    match first_word(&next.text).as_str() {
                        "endsub" => break,
                        "subroutine" => return Err(next.error("missing endsub")),
                        _ => body.push(next),
                    }
                }
                subroutines.insert(name, Subroutine { parameters, body });
            }
            "endsub" => return Err(line.error("endsub without subroutine")),
            _ => main.push(line),
        }
    }
    Ok((main, subroutines))
}

/// `name` or `name(string %a, scalar !b)`. Only control variables can be
/// passed for now.
fn parse_header(header: &str) -> Result<(String, Vec<String>), String> {
    if first_word(header) == "local" {
        return Err("local subroutines are not supported yet".into());
    }
    let (name, list) = match header.split_once('(') {
        Some((name, rest)) => {
            let list = rest.trim_end().strip_suffix(')').ok_or("missing )")?;
            (name, list)
        }
        None => (header, ""),
    };

    let mut parameters = Vec::new();
    for item in list.split(',').filter(|item| !item.trim().is_empty()) {
        let parameter = item.split_whitespace().last().unwrap_or("");
        if !parameter.starts_with(['%', '!']) {
            return Err("object arguments are not supported yet".into());
        }
        parameters.push(parameter.to_ascii_lowercase());
    }
    Ok((name.trim().to_ascii_lowercase(), parameters))
}
