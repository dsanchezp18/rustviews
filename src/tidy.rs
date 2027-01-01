//! Translate expanded commands into tidyverse R code.

const FUNCTIONS: [&str; 6] = ["log", "exp", "abs", "sqrt", "floor", "ceil"];

/// One R script for the whole program. Anything without a faithful translation
/// is an error.
pub fn translate(commands: &[String]) -> Result<String, String> {
    let mut script = Script {
        code: "library(dplyr)\nlibrary(readr)\n".to_string(),
        ..Script::default()
    };
    for command in commands {
        script
            .command(command)
            .map_err(|error| format!("{error} in command: {command}"))?;
    }
    Ok(script.code)
}

#[derive(Default)]
struct Script {
    code: String,
    sampled: bool,
    equations: usize,
}

impl Script {
    fn command(&mut self, command: &str) -> Result<(), String> {
        let (keyword, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
        let rest = rest.trim();
        let lower = keyword.to_ascii_lowercase();
        if let Some((name, "ls")) = lower.split_once('.') {
            return self.model(name, rest);
        }

        match lower.as_str() {
            "wfopen" | "import" => {
                let file = rest.trim_matches('"').replace('\\', "/");
                if !file.to_ascii_lowercase().ends_with(".csv") {
                    return Err("only CSV files without options are supported".into());
                }
                self.code.push_str(&format!(
                    "\ndata <- read_csv(\"{file}\", show_col_types = FALSE) |>\n  rename_with(tolower)\nif (\".rustviews_sample\" %in% names(data)) stop(\"reserved RustViews column\")\n"
                ));
                self.sampled = false;
                Ok(())
            }
            "series" | "genr" => {
                let (name, expression) = rest.split_once('=').ok_or("series without a value")?;
                let name = name.trim().to_ascii_lowercase();
                if !name.chars().next().is_some_and(|c| c.is_alphabetic())
                    || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
                {
                    return Err("unsupported R series name".into());
                }
                let mut value = expression_to_r(expression)?;
                if self.sampled {
                    // outside the sample a series keeps what it had
                    // Imported columns aren't known until the CSV is read in R.
                    // Inspect the data mask at runtime rather than assuming a
                    // name that has not appeared in a prior mutate is new.
                    let old = format!("if (\"{name}\" %in% names(.env$data)) as.numeric(.data[[\"{name}\"]]) else NA_real_");
                    value = format!("if_else(.rustviews_sample, as.numeric({value}), {old})");
                }
                self.code
                    .push_str(&format!("\ndata <- data |>\n  mutate({name} = {value})\n"));

                Ok(())
            }
            "smpl" => self.sample(rest),
            "ls" => self.model("", rest),
            "equation" => match rest.split_once(char::is_whitespace) {
                Some((declared, terms)) => match declared.split_once('.') {
                    Some((name, method)) if method.eq_ignore_ascii_case("ls") => {
                        self.model(name, terms)
                    }
                    _ => Err("only least squares is supported".into()),
                },
                None => Ok(()),
            },
            _ => Err("command not supported yet".into()),
        }
    }

    fn sample(&mut self, specification: &str) -> Result<(), String> {
        let (first, rest) = specification
            .split_once(char::is_whitespace)
            .unwrap_or((specification, ""));
        if !first.eq_ignore_ascii_case("@all") {
            return Err("only 'smpl @all' and 'smpl @all if ...' are translated".into());
        }
        let rest = rest.trim();
        if rest.is_empty() {
            if self.sampled {
                self.code.push_str("\ndata <- data |> select(-.rustviews_sample)\n");
            }
            self.sampled = false;
            return Ok(());
        }
        let condition = rest
            .get(..3)
            .filter(|word| word.eq_ignore_ascii_case("if "))
            .map(|_| &rest[3..])
            .ok_or("unsupported sample")?;
        let condition = expression_to_r(condition)?;
        // a missing condition leaves the observation out
        self.code.push_str(&format!(
            "\ndata <- data |>\n  mutate(.rustviews_sample = {{ .value <- as.numeric({condition}); is.finite(.value) & .value != 0 }})\n"
        ));
        self.sampled = true;
        Ok(())
    }

    fn model(&mut self, name: &str, specification: &str) -> Result<(), String> {
        let terms: Vec<&str> = crate::strings::split(specification, ' ')?
            .into_iter()
            .filter(|term| !term.is_empty())
            .collect();
        let [dependent, regressors @ ..] = terms.as_slice() else {
            return Err("ls needs a dependent variable".into());
        };
        let term = |text: &str| -> Result<String, String> {
            let value = expression_to_r(text)?;
            let plain = value.chars().all(|c| c.is_alphanumeric() || c == '_');
            Ok(if plain { value } else { format!("I({value})") })
        };
        if regressors.is_empty() {
            return Err("ls needs at least one regressor".into());
        }
        let constant = regressors.iter().any(|r| r.eq_ignore_ascii_case("c"));
        let mut right = Vec::new();
        for regressor in regressors.iter().filter(|r| !r.eq_ignore_ascii_case("c")) {
            right.push(term(regressor)?);
        }
        if !constant {
            right.insert(0, "0".to_string());
        } else if right.is_empty() {
            right.push("1".to_string());
        }

        self.equations += 1;
        let name = if name.is_empty() {
            format!("equation_{}", self.equations)
        } else {
            name.to_ascii_lowercase()
        };
        let subset = if self.sampled { ", subset = .rustviews_sample" } else { "" };
        self.code.push_str(&format!(
            "\n{name} <- lm({} ~ {}, data = data{subset})\nsummary({name})\n",
            term(dependent)?,
            right.join(" + ")
        ));
        Ok(())
    }
}

/// Translate one EViews series expression.
pub fn expression_to_r(expression: &str) -> Result<String, String> {
    let mut reader = Reader {
        characters: expression.trim().chars().collect(),
        position: 0,
    };
    let value = reader.either()?;
    if reader.peek().is_some() {
        return Err(format!("unsupported expression: {expression}"));
    }
    Ok(value)
}

struct Reader {
    characters: Vec<char>,
    position: usize,
}

impl Reader {
    fn peek(&mut self) -> Option<char> {
        while self.raw().is_some_and(char::is_whitespace) {
            self.position += 1;
        }
        self.raw()
    }

    fn raw(&self) -> Option<char> {
        self.characters.get(self.position).copied()
    }

    fn word(&mut self) -> String {
        self.peek();
        let start = self.position;
        while self
            .raw()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '@' || c == '.')
        {
            self.position += 1;
        }
        self.characters[start..self.position]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase()
    }

    fn keyword(&mut self, wanted: &str) -> bool {
        let start = self.position;
        let found = self.word() == wanted;
        if !found {
            self.position = start;
        }
        found
    }

    fn either(&mut self) -> Result<String, String> {
        let mut value = self.both()?;
        while self.keyword("or") {
            value = format!("{value} | {}", self.both()?);
        }
        Ok(value)
    }

    fn both(&mut self) -> Result<String, String> {
        let mut value = self.negation()?;
        while self.keyword("and") {
            value = format!("{value} & {}", self.negation()?);
        }
        Ok(value)
    }

    fn negation(&mut self) -> Result<String, String> {
        if self.keyword("not") {
            return Ok(format!("!({})", self.negation()?));
        }
        let left = self.sum()?;
        let Some(first @ ('=' | '<' | '>')) = self.peek() else {
            return Ok(left);
        };
        self.position += 1;
        let second = self
            .raw()
            .filter(|c| matches!((first, *c), ('<', '>') | ('<', '=') | ('>', '=')));
        self.position += usize::from(second.is_some());
        let operator = match (first, second) {
            ('<', Some('>')) => "!=".to_string(),
            ('=', _) => "==".to_string(),
            (first, second) => std::iter::once(first).chain(second).collect(),
        };
        Ok(format!("{left} {operator} {}", self.sum()?))
    }

    fn sum(&mut self) -> Result<String, String> {
        let mut value = self.product()?;
        while let Some(operator @ ('+' | '-')) = self.peek() {
            self.position += 1;
            value = format!("{value} {operator} {}", self.product()?);
        }
        Ok(value)
    }

    fn product(&mut self) -> Result<String, String> {
        let mut value = self.power()?;
        while let Some(operator @ ('*' | '/')) = self.peek() {
            self.position += 1;
            value = format!("{value} {operator} {}", self.power()?);
        }
        Ok(value)
    }

    fn power(&mut self) -> Result<String, String> {
        let negated = self.peek() == Some('-');
        let mut value = self.factor()?;
        let mut chained = false;
        while self.peek() == Some('^') {
            if negated {
                return Err("write -x^y with parentheses".into());
            }
            self.position += 1;
            let exponent = self.factor()?;
            if chained {
                value = format!("({value})^{exponent}");
            } else {
                value = format!("{value}^{exponent}");
            }
            chained = true;
        }
        Ok(value)
    }

    fn close(&mut self) -> Result<(), String> {
        if self.peek() != Some(')') {
            return Err("missing )".into());
        }
        self.position += 1;
        Ok(())
    }

    fn factor(&mut self) -> Result<String, String> {
        match self.peek() {
            Some('-') => {
                self.position += 1;
                return Ok(format!("-{}", self.factor()?));
            }
            Some('(') => {
                self.position += 1;
                let inside = self.either()?;
                self.close()?;
                return Ok(format!("({inside})"));
            }
            _ => {}
        }
        let word = self.word();
        if word.is_empty() {
            return Err("unsupported expression".into());
        }
        if word.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            return Ok(word);
        }
        if self.peek() != Some('(') {
            if word.contains(['@', '.']) {
                return Err(format!("unsupported name: {word}"));
            }
            return Ok(word);
        }

        self.position += 1;
        let argument = self.either()?;
        self.close()?;
        let plain = word.strip_prefix('@').unwrap_or(&word);
        if FUNCTIONS.contains(&plain) {
            let name = if plain == "ceil" { "ceiling" } else { plain };
            return Ok(format!("{name}({argument})"));
        }
        match plain {
            "d" => Ok(format!("(({argument}) - dplyr::lag({argument}))")),
            "dlog" => Ok(format!("(log({argument}) - dplyr::lag(log({argument})))")),
            // anything else followed by a number is a lag or a lead
            _ if !word.starts_with('@') => match argument.replace(' ', "").parse::<i64>() {
                Ok(0) => Ok(word),
                Ok(k) if k < 0 => Ok(format!("dplyr::lag({word}, {})", k.unsigned_abs())),
                Ok(k) => Ok(format!("dplyr::lead({word}, {k})")),
                Err(_) => Err(format!("unsupported function: {word}")),
            },
            _ => Err(format!("unsupported function: {word}")),
        }
    }
}
