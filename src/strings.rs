//! String expressions: quoted text, `%variables` and a few `@functions`
//! joined with `+`.

use crate::{arithmetic, substitute, Vars};

pub fn evaluate(expression: &str, vars: &Vars) -> Result<String, String> {
    let unsupported = || format!("unsupported string expression: {expression}");
    let mut value = String::new();

    for term in split(expression, '+')? {
        let term = term.trim();
        if term.len() >= 2 && term.starts_with('"') && term.ends_with('"') {
            value.push_str(&term[1..term.len() - 1]);
        } else if let Some(known) = vars.get(&term.to_ascii_lowercase()) {
            value.push_str(known);
        } else if term.starts_with('@') {
            let (name, rest) = term.split_once('(').ok_or_else(unsupported)?;
            let inside = rest.strip_suffix(')').ok_or_else(unsupported)?;
            value.push_str(&call(&name.to_ascii_lowercase(), inside, vars)?);
        } else {
            return Err(unsupported());
        }
    }
    Ok(value)
}

/// Split on `separator`, ignoring those inside quotes or parentheses.
pub fn split(text: &str, separator: char) -> Result<Vec<&str>, String> {
    let (mut parts, mut start, mut depth, mut quoted) = (Vec::new(), 0, 0, false);
    for (position, character) in text.char_indices() {
        match character {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            c if c == separator && !quoted && depth == 0 => {
                parts.push(&text[start..position]);
                start = position + 1;
            }
            _ => {}
        }
    }
    if quoted || depth != 0 {
        return Err(format!("unclosed quote or parenthesis: {text}"));
    }
    parts.push(&text[start..]);
    Ok(parts)
}

fn call(name: &str, inside: &str, vars: &Vars) -> Result<String, String> {
    let arguments = split(inside, ',')?;
    let text = |i: usize| -> Result<String, String> {
        let argument = arguments
            .get(i)
            .ok_or_else(|| format!("{name} needs more arguments"))?;
        evaluate(argument, vars)
    };
    // positions and lengths are numbers, counted in characters from 1
    let number = |i: usize| -> Result<usize, String> {
        let argument = arguments
            .get(i)
            .ok_or_else(|| format!("{name} needs more arguments"))?;
        let value = arithmetic::evaluate(&substitute(argument, vars, false)?)?;
        Ok(value.max(0.0) as usize)
    };

    Ok(match (name, arguments.len()) {
        ("@str", 1) => number_text(&substitute(arguments[0], vars, false)?)?,
        ("@upper", 1) => text(0)?.to_uppercase(),
        ("@lower", 1) => text(0)?.to_lowercase(),
        ("@left", 2) => text(0)?.chars().take(number(1)?).collect(),
        ("@right", 2) => {
            let whole = text(0)?;
            let skip = whole.chars().count().saturating_sub(number(1)?);
            whole.chars().skip(skip).collect()
        }
        ("@mid", 2 | 3) => {
            let length = if arguments.len() == 3 { number(2)? } else { usize::MAX };
            text(0)?
                .chars()
                .skip(number(1)?.saturating_sub(1))
                .take(length)
                .collect()
        }
        ("@word", 2) => {
            let index = number(1)?;
            let words = text(0)?;
            let word = words.split_whitespace().nth(index.wrapping_sub(1));
            word.unwrap_or("").to_string()
        }
        ("@wsort", 1) => {
            let words = text(0)?;
            let mut sorted: Vec<&str> = words.split_whitespace().collect();
            sorted.sort_by_key(|word| word.to_lowercase());
            sorted.join(" ")
        }
        _ => return Err(format!("unsupported function: {name}")),
    })
}

fn number_text(expression: &str) -> Result<String, String> {
    Ok(arithmetic::evaluate(expression)?.to_string())
}
