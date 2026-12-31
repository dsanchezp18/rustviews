//! `+ - * /` and parentheses over numbers, for control variables and loops.

pub fn evaluate(text: &str) -> Result<f64, String> {
    let characters: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut position = 0;
    let value = sum(&characters, &mut position)?;
    if position == characters.len() {
        Ok(value)
    } else {
        Err(format!("unsupported expression: {text}"))
    }
}

fn sum(c: &[char], position: &mut usize) -> Result<f64, String> {
    let mut value = product(c, position)?;
    while let Some(&operator @ ('+' | '-')) = c.get(*position) {
        *position += 1;
        let next = product(c, position)?;
        value = if operator == '+' { value + next } else { value - next };
    }
    Ok(value)
}

fn product(c: &[char], position: &mut usize) -> Result<f64, String> {
    let mut value = factor(c, position)?;
    while let Some(&operator @ ('*' | '/')) = c.get(*position) {
        *position += 1;
        let next = factor(c, position)?;
        value = if operator == '*' { value * next } else { value / next };
    }
    Ok(value)
}

fn factor(c: &[char], position: &mut usize) -> Result<f64, String> {
    match c.get(*position) {
        Some('-') => {
            *position += 1;
            Ok(-factor(c, position)?)
        }
        Some('(') => {
            *position += 1;
            let value = sum(c, position)?;
            if c.get(*position) != Some(&')') {
                return Err("missing )".into());
            }
            *position += 1;
            Ok(value)
        }
        _ => {
            let start = *position;
            while c.get(*position).is_some_and(|d| d.is_ascii_digit() || *d == '.') {
                *position += 1;
            }
            let number: String = c[start..*position].iter().collect();
            number
                .parse()
                .map_err(|_| "unsupported expression: expected a number".to_string())
        }
    }
}
