//! The data side of a program: CSV files and series.

use std::{fs, path::Path};

use crate::arithmetic::{self, Series};

#[derive(Default)]
struct Workfile {
    names: Vec<String>,
    series: Series,
    length: usize,
}

/// Execute expanded commands and return every series as CSV.
pub fn execute(commands: &[String], folder: &str) -> Result<String, String> {
    let mut workfile = Workfile::default();
    for command in commands {
        workfile
            .command(command, folder)
            .map_err(|error| format!("{error} in command: {command}"))?;
    }
    Ok(workfile.to_csv())
}

impl Workfile {
    fn command(&mut self, command: &str, folder: &str) -> Result<(), String> {
        let (keyword, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
        let rest = rest.trim();

        match keyword.to_ascii_lowercase().as_str() {
            "wfopen" | "import" => {
                let file = rest.trim_matches('"');
                if !file.to_ascii_lowercase().ends_with(".csv") {
                    return Err("only CSV files without options are supported".into());
                }
                let path = Path::new(folder).join(file.replace('\\', "/"));
                let text = fs::read_to_string(path).map_err(|_| format!("cannot read {file}"))?;
                self.load(&text)
            }
            "series" | "genr" => {
                if self.length == 0 {
                    return Err("no data has been loaded".into());
                }
                let (name, values) = match rest.split_once('=') {
                    Some((name, expression)) => (
                        name.trim(),
                        arithmetic::evaluate_series(expression, &self.series, self.length)?,
                    ),
                    None => (rest, vec![f64::NAN; self.length]),
                };
                if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    return Err("unsupported series name".into());
                }
                self.set(name, values);
                Ok(())
            }
            // every observation is already in the sample
            "smpl" if rest.eq_ignore_ascii_case("@all") => Ok(()),
            _ => Err("command not supported yet".into()),
        }
    }

    fn set(&mut self, name: &str, values: Vec<f64>) {
        let name = name.to_ascii_lowercase();
        // log of a negative number or division by zero is a missing value
        let values = values
            .into_iter()
            .map(|v| if v.is_finite() { v } else { f64::NAN })
            .collect();
        if self.series.insert(name.clone(), values).is_none() {
            self.names.push(name);
        }
    }

    /// A header row, then one row per observation. Columns that are not numbers,
    /// such as dates, are not loaded.
    fn load(&mut self, text: &str) -> Result<(), String> {
        let mut rows = text
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(fields);
        let header = rows.next().ok_or("empty CSV file")?;
        let rows: Vec<Vec<String>> = rows.collect();
        if rows.iter().any(|row| row.len() != header.len()) {
            return Err("CSV rows have different numbers of fields".into());
        }

        *self = Workfile { length: rows.len(), ..Workfile::default() };
        for (column, name) in header.iter().enumerate() {
            let values: Option<Vec<f64>> = rows
                .iter()
                .map(|row| match row[column].trim() {
                    "" | "NA" => Some(f64::NAN),
                    cell => cell.parse().ok(),
                })
                .collect();
            match values {
                Some(values) => self.set(name.trim(), values),
                None => eprintln!("column {name} is not numeric and was not loaded"),
            }
        }
        Ok(())
    }

    fn to_csv(&self) -> String {
        let mut csv = self.names.join(",");
        csv.push('\n');
        for t in 0..self.length {
            let row: Vec<String> = self
                .names
                .iter()
                .map(|name| match self.series[name][t] {
                    value if value.is_nan() => "NA".to_string(),
                    value => value.to_string(),
                })
                .collect();
            csv.push_str(&row.join(","));
            csv.push('\n');
        }
        csv
    }
}

/// Split one CSV line; quoted fields may contain commas and doubled quotes.
fn fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut quoted = false;
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                fields.last_mut().unwrap().push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(String::new()),
            c => fields.last_mut().unwrap().push(c),
        }
    }
    fields
}
