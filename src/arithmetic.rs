//! `+ - * / ^`, parentheses and a few functions over numbers.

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
    let mut value = power(c, position)?;
    while let Some(&operator @ ('*' | '/')) = c.get(*position) {
        *position += 1;
        let next = power(c, position)?;
        value = if operator == '*' { value * next } else { value / next };
    }
    Ok(value)
}

fn power(c: &[char], position: &mut usize) -> Result<f64, String> {
    let negated = c.get(*position) == Some(&'-');
    let mut value = factor(c, position)?;
    while c.get(*position) == Some(&'^') {
        // whether -2^2 is 4 or -4 has not been checked against EViews
        if negated {
            return Err("write -x^y with parentheses".into());
        }
        *position += 1;
        value = value.powf(factor(c, position)?);
    }
    Ok(value)
}

fn function(c: &[char], position: &mut usize) -> Result<f64, String> {
    let start = *position;
    *position += 1;
    while c.get(*position).is_some_and(|d| d.is_ascii_alphabetic()) {
        *position += 1;
    }
    let name: String = c[start..*position].iter().collect::<String>().to_ascii_lowercase();
    if c.get(*position) != Some(&'(') {
        return Err(format!("unsupported function: {name}"));
    }

    // the argument is read as a parenthesised expression
    let x = factor(c, position)?;
    match name.as_str() {
        "@sqrt" => Ok(x.sqrt()),
        "@abs" => Ok(x.abs()),
        "@exp" => Ok(x.exp()),
        "@log" => Ok(x.ln()),
        "@round" => Ok(x.round()),
        "@floor" => Ok(x.floor()),
        "@ceil" => Ok(x.ceil()),
        _ => Err(format!("unsupported function: {name}")),
    }
}

fn factor(c: &[char], position: &mut usize) -> Result<f64, String> {
    match c.get(*position) {
        Some('@') => function(c, position),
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
