//! Expressions over numbers and series: `+ - * / ^`, comparisons, `and`, `or`,
//! `not`, parentheses, lags such as `x(-1)` and a few functions. A missing value
//! is NaN, and a comparison with a missing value is missing.

use std::collections::HashMap;

pub type Series = HashMap<String, Vec<f64>>;

/// Panel dates are integer period indices. Missing cells are not compressed.
pub struct PanelIndex {keys:Vec<(u64,i64)>,rows:HashMap<(u64,i64),usize>}
impl PanelIndex{
    pub fn new(ids:&[f64],times:&[f64])->Result<Self,String>{
        if ids.len()!=times.len()||ids.is_empty(){return Err("invalid panel identifiers".into());}
        let mut keys=Vec::new();let mut rows=HashMap::new();
        for (i,(&id,&time)) in ids.iter().zip(times).enumerate(){
            if !id.is_finite()||!time.is_finite()||time.fract()!=0.0||time.abs()>9_007_199_254_740_991.0{return Err("panel IDs must be finite and time must be an exact integer period index".into());}
            let key=(if id==0.0{0}else{id.to_bits()},time as i64);
            if rows.insert(key,i).is_some(){return Err("duplicate unit-time observations".into());}keys.push(key);
        }
        Ok(Self{keys,rows})
    }
    fn offset(&self,t:isize,lag:isize)->Option<usize>{let &(unit,period)=self.keys.get(usize::try_from(t).ok()?)?;self.rows.get(&(unit,period.checked_add(i64::try_from(lag).ok()?)?)).copied()}
}
const FUNCTIONS: [&str; 9] = [
    "sqrt", "abs", "exp", "log", "round", "floor", "ceil", "d", "dlog",
];

/// A single number, as used by control variables.
pub fn evaluate(text: &str) -> Result<f64, String> {
    Parser::new(text, None).value_at(0)
}

/// The value of an expression for every observation.
pub fn evaluate_series(text: &str, series: &Series, length: usize, panel:Option<&PanelIndex>) -> Result<Vec<f64>, String> {
    let mut parser = Parser::new(text, Some(series));parser.panel=panel;
    (0..length).map(|t| parser.value_at(t as isize)).collect()
}

struct Parser<'a> {
    text: &'a str,
    characters: Vec<char>,
    position: usize,
    series: Option<&'a Series>,
    panel: Option<&'a PanelIndex>,
    t: isize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, series: Option<&'a Series>) -> Self {
        let characters = text.trim_end().chars().collect();
        Parser { text, characters, position: 0, series, panel:None, t: 0 }
    }

    fn offset(&self,lag:isize)->Option<usize>{if let Some(panel)=self.panel{panel.offset(self.t,lag)}else{self.t.checked_add(lag).and_then(|t|usize::try_from(t).ok())}}
    fn value_at(&mut self, t: isize) -> Result<f64, String> {
        self.position = 0;
        self.t = t;
        let value = self.either()?;
        if self.position == self.characters.len() {
            Ok(value)
        } else {
            Err(format!("unsupported expression: {}", self.text))
        }
    }

    /// The next character, skipping spaces.
    fn peek(&mut self) -> Option<char> {
        while self.raw().is_some_and(char::is_whitespace) {
            self.position += 1;
        }
        self.raw()
    }

    fn raw(&self) -> Option<char> {
        self.characters.get(self.position).copied()
    }

    /// Consume `word` if it comes next as a whole word.
    fn keyword(&mut self, word: &str) -> bool {
        self.peek();
        let end = self.position + word.len();
        let found = self.characters.get(self.position..end).is_some_and(|next| {
            next.iter().collect::<String>().eq_ignore_ascii_case(word)
        });
        let ends = !self
            .characters
            .get(end)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_');
        if found && ends {
            self.position = end;
        }
        found && ends
    }

    fn either(&mut self) -> Result<f64, String> {
        let mut value = self.both()?;
        while self.keyword("or") {
            let next = self.both()?;
            value = logic(value, next, value != 0.0 || next != 0.0);
        }
        Ok(value)
    }

    fn both(&mut self) -> Result<f64, String> {
        let mut value = self.negation()?;
        while self.keyword("and") {
            let next = self.negation()?;
            value = logic(value, next, value != 0.0 && next != 0.0);
        }
        Ok(value)
    }

    fn negation(&mut self) -> Result<f64, String> {
        if self.keyword("not") {
            let value = self.negation()?;
            return Ok(logic(value, value, value == 0.0));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<f64, String> {
        let left = self.sum()?;
        let Some(first @ ('=' | '<' | '>')) = self.peek() else {
            return Ok(left);
        };
        self.position += 1;
        let second = self.raw().filter(|c| {
            matches!((first, *c), ('<', '>') | ('<', '=') | ('>', '='))
        });
        self.position += usize::from(second.is_some());
        let right = self.sum()?;
        let holds = match (first, second) {
            ('<', Some('>')) => left != right,
            ('<', Some(_)) => left <= right,
            ('>', Some(_)) => left >= right,
            ('=', _) => left == right,
            ('<', None) => left < right,
            _ => left > right,
        };
        Ok(logic(left, right, holds))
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
                let value = self.either()?;
                self.expect(')')?;
                Ok(value)
            }
            Some(c) if c.is_alphabetic() || c == '@' || c == '_' => self.named(),
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Result<f64, String> {
        self.peek();
        let start = self.position;
        while self.raw().is_some_and(|d| d.is_ascii_digit() || d == '.') {
            self.position += 1;
        }
        if self.position > start && matches!(self.raw(), Some('e' | 'E')) {
            self.position += 1;
            if matches!(self.raw(), Some('+' | '-')) {
                self.position += 1;
            }
            while self.raw().is_some_and(|d| d.is_ascii_digit()) {
                self.position += 1;
            }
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
        while self.raw().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            self.position += 1;
        }
        let name: String = self.characters[start..self.position].iter().collect();
        let name = name.to_ascii_lowercase();
        let plain = name.strip_prefix('@').unwrap_or(&name);

        if name == "@trend" {
            if self.panel.is_some(){return Err("@trend is not supported on structured panels; use the time series directly".into());}
            if self.series.is_none() {
                return Err("@trend requires a workfile".into());
            }
            if self.peek() == Some('(') {
                self.position += 1;
                self.expect(')').map_err(|_| "@trend base dates are not supported".to_string())?;
            }
            return Ok(if self.t < 0 { f64::NAN } else { self.t as f64 });
        }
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
            let lag = sign * self.number()?;
            if !lag.is_finite() || lag.fract() != 0.0 || lag < isize::MIN as f64 || lag >= -(isize::MIN as f64) {
                return Err("lag or lead must be an integer in range".into());
            }
            offset = lag as isize;
            self.expect(')')?;
        }
        let index = self.offset(offset);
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
                let original=self.t;let prior=self.offset(-1);self.t=prior.and_then(|i|isize::try_from(i).ok()).unwrap_or(-1);
                let previous = self.sum()?;
                self.t=original;
                let previous=if prior.is_some(){previous}else{f64::NAN};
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

/// The result of a comparison or logical operation on `a` and `b`.
fn logic(a: f64, b: f64, holds: bool) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        f64::from(u8::from(holds))
    }
}
