//! Expressions over numbers and series: `+ - * / ^`, parentheses, lags such as
//! `x(-1)` and a few functions. A missing value is NaN.

use std::collections::HashMap;

pub type Series = HashMap<String, Vec<f64>>;

const FUNCTIONS: [&str; 9] = [
    "sqrt", "abs", "exp", "log", "round", "floor", "ceil", "d", "dlog",
];

/// A single number, as used by control variables.
pub fn evaluate(text: &str) -> Result<f64, String> {
    Parser::new(text, None).value_at(0)
}

/// The value of an expression for every observation.
pub fn evaluate_series(text: &str, series: &Series, length: usize) -> Result<Vec<f64>, String> {
    let mut parser = Parser::new(text, Some(series));
    (0..length).map(|t| parser.value_at(t as isize)).collect()
}

struct Parser<'a> {
    text: &'a str,
    characters: Vec<char>,
    position: usize,
    series: Option<&'a Series>,
    t: isize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, series: Option<&'a Series>) -> Self {
        let characters = text.chars().filter(|c| !c.is_whitespace()).collect();
        Parser { text, characters, position: 0, series, t: 0 }
    }

    fn value_at(&mut self, t: isize) -> Result<f64, String> {
        self.position = 0;
        self.t = t;
        let value = self.sum()?;
        if self.position == self.characters.len() {
            Ok(value)
        } else {
            Err(format!("unsupported expression: {}", self.text))
        }
    }

    fn peek(&self) -> Option<char> {
        self.characters.get(self.position).copied()
    }

    fn expect(&mut self, wanted: char) -> Result<(), String> {
        if self.peek() != Some(wanted) {
            return Err(format!("missing {wanted}"));
        }
        self.position += 1;
        Ok(())
    }

    fn sum(&mut self) -> Result<f64, String> {
        let mut value = self.product()?;
        while let Some(operator @ ('+' | '-')) = self.peek() {
            self.position += 1;
            let next = self.product()?;
            value = if operator == '+' { value + next } else { value - next };
        }
        Ok(value)
    }

    fn product(&mut self) -> Result<f64, String> {
        let mut value = self.power()?;
        while let Some(operator @ ('*' | '/')) = self.peek() {
            self.position += 1;
            let next = self.power()?;
            value = if operator == '*' { value * next } else { value / next };
        }
        Ok(value)
    }

    fn power(&mut self) -> Result<f64, String> {
        let negated = self.peek() == Some('-');
        let mut value = self.factor()?;
        while self.peek() == Some('^') {
            // whether -2^2 is 4 or -4 has not been checked against EViews
            if negated {
                return Err("write -x^y with parentheses".into());
            }
            self.position += 1;
            value = value.powf(self.factor()?);
        }
        Ok(value)
    }

    fn factor(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some('-') => {
                self.position += 1;
                Ok(-self.factor()?)
            }
            Some('(') => {
                self.position += 1;
                let value = self.sum()?;
                self.expect(')')?;
                Ok(value)
            }
            Some(c) if c.is_alphabetic() || c == '@' || c == '_' => self.named(),
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Result<f64, String> {
        let start = self.position;
        while self.peek().is_some_and(|d| d.is_ascii_digit() || d == '.') {
            self.position += 1;
        }
        let number: String = self.characters[start..self.position].iter().collect();
        number
            .parse()
            .map_err(|_| "unsupported expression: expected a number".to_string())
    }

    /// A function call, or a series with an optional lag or lead.
    fn named(&mut self) -> Result<f64, String> {
        let start = self.position;
        self.position += 1;
        while self.peek().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            self.position += 1;
        }
        let name: String = self.characters[start..self.position].iter().collect();
        let name = name.to_ascii_lowercase();
        let plain = name.strip_prefix('@').unwrap_or(&name);

        if FUNCTIONS.contains(&plain) && self.peek() == Some('(') {
            return self.function(plain);
        }
        let Some(values) = self.series.and_then(|series| series.get(&name)) else {
            return Err(format!("unsupported expression: unknown name {name}"));
        };
        let mut offset = 0;
        if self.peek() == Some('(') {
            self.position += 1;
            let sign = if self.peek() == Some('-') { -1.0 } else { 1.0 };
            if matches!(self.peek(), Some('-' | '+')) {
                self.position += 1;
            }
            offset = (sign * self.number()?) as isize;
            self.expect(')')?;
        }
        let index = usize::try_from(self.t + offset).ok();
        Ok(index.and_then(|i| values.get(i)).copied().unwrap_or(f64::NAN))
    }

    fn function(&mut self, name: &str) -> Result<f64, String> {
        self.expect('(')?;
        let argument = self.position;
        let x = self.sum()?;
        let value = match name {
            "sqrt" => x.sqrt(),
            "abs" => x.abs(),
            "exp" => x.exp(),
            "log" => x.ln(),
            "round" => x.round(),
            "floor" => x.floor(),
            "ceil" => x.ceil(),
            // differences read the argument again one observation earlier
            _ => {
                self.position = argument;
                self.t -= 1;
                let previous = self.sum()?;
                self.t += 1;
                if name == "d" {
                    x - previous
                } else {
                    x.ln() - previous.ln()
                }
            }
        };
        self.expect(')')?;
        Ok(value)
    }
}
