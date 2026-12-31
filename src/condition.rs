//! `if` conditions: comparisons of numbers or strings, joined with `and`, `or`
//! and `not`.

use crate::{number, strings, Vars};

const OPERATORS: [&str; 6] = ["<>", "<=", ">=", "=", "<", ">"];
const STRING_FUNCTIONS: [&str; 7] = [
    "@upper(", "@lower(", "@left(", "@right(", "@mid(", "@word(", "@str(",
];

pub fn evaluate(text: &str, vars: &Vars) -> Result<bool, String> {
    let text = text.trim();

    // `or` binds less tightly than `and`, so it is split first
    for (word, is_or) in [(" or ", true), (" and ", false)] {
        if let Some(position) = find_top_level(text, word) {
            let left = evaluate(&text[..position], vars)?;
            let right = evaluate(&text[position + word.len()..], vars)?;
            return Ok(if is_or { left || right } else { left && right });
        }
    }
    if text.to_ascii_lowercase().starts_with("not ") {
        return Ok(!evaluate(&text[4..], vars)?);
    }
    if let Some(inside) = outer_parentheses(text) {
        return evaluate(inside, vars);
    }

    for position in 0..text.len() {
        let Some(operator) = OPERATORS.iter().find(|operator| {
            text.is_char_boundary(position)
                && text[position..].starts_with(*operator)
                && is_top_level(text, position)
        }) else {
            continue;
        };
        let left = text[..position].trim();
        let right = text[position + operator.len()..].trim();
        return if is_string(left) || is_string(right) {
            let left = strings::evaluate(left, vars)?;
            let right = strings::evaluate(right, vars)?;
            compare(operator, &left, &right)
        } else {
            compare(operator, &number(left, vars)?, &number(right, vars)?)
        };
    }
    Ok(number(text, vars)? != 0.0)
}

fn compare<T: PartialOrd>(operator: &str, left: &T, right: &T) -> Result<bool, String> {
    Ok(match operator {
        "<>" => left != right,
        "<=" => left <= right,
        ">=" => left >= right,
        "=" => left == right,
        "<" => left < right,
        _ => left > right,
    })
}

fn is_string(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with(['"', '%']) || STRING_FUNCTIONS.iter().any(|f| lower.starts_with(f))
}

/// True when `position` is outside quotes and parentheses.
fn is_top_level(text: &str, position: usize) -> bool {
    let (mut depth, mut quoted) = (0, false);
    for character in text[..position].chars() {
        match character {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            _ => {}
        }
    }
    depth == 0 && !quoted
}

fn find_top_level(text: &str, word: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    lower
        .match_indices(word)
        .map(|(position, _)| position)
        .find(|position| is_top_level(text, *position))
}

/// The inside of `( ... )` when those two parentheses enclose everything.
fn outer_parentheses(text: &str) -> Option<&str> {
    let inside = text.strip_prefix('(')?.strip_suffix(')')?;
    let closes_early = (1..text.len() - 1)
        .filter(|position| text.is_char_boundary(*position))
        .any(|position| text[position..].starts_with(')') && is_top_level(text, position + 1));
    (!closes_early).then_some(inside)
}
