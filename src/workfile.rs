//! The data side of a program: CSV files, series and equations.

use std::{fs, path::Path};

use crate::{
    arithmetic::{self, Series},
    periods, regression, strings,
};

#[derive(Default)]
struct Workfile {
    names: Vec<String>,
    series: Series,
    length: usize,
    // observation labels that `smpl` refers to, and the current sample
    labels: Vec<String>,
    sample: Vec<bool>,
    report: String,
}

/// Execute expanded commands and return the equation results, then every series
/// as CSV.
pub fn execute(commands: &[String], folder: &str) -> Result<String, String> {
    let mut workfile = Workfile::default();
    for command in commands {
        workfile
            .command(command, folder)
            .map_err(|error| format!("{error} in command: {command}"))?;
    }
    let csv = workfile.to_csv();
    Ok(workfile.report + &csv)
}

impl Workfile {
    fn command(&mut self, command: &str, folder: &str) -> Result<(), String> {
        let (keyword, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
        let rest = rest.trim();
        let lower = keyword.to_ascii_lowercase();

        if lower == "tsls" { return self.two_stage_least_squares("untitled", rest); }
        if let Some((name, "tsls")) = lower.split_once('.') { return self.two_stage_least_squares(name, rest); }
        // Options have no embedded whitespace in this subset.
        if lower.starts_with("ls(") {
            return self.least_squares_cov("", rest, regression::Covariance::parse(&lower)?);
        }
        if let Some((name, method)) = lower.split_once('.') {
            if method.starts_with("ls(") {
                return self.least_squares_cov(name, rest, regression::Covariance::parse(method)?);
            }
        }
        // `eq.ls y c x`, where eq names the equation
        if let Some((name, "ls")) = lower.split_once('.') {
            return self.least_squares(name, rest);
        }
        match lower.as_str() {
            "ls" => self.least_squares("", rest),
            "equation" => match rest.split_once(char::is_whitespace) {
                Some((declared, terms)) => {
                    let (name, method) = declared.split_once('.').unwrap_or((declared, ""));
                    if method.eq_ignore_ascii_case("tsls") { self.two_stage_least_squares(name, terms) }
                    else { self.least_squares_cov(name, terms, regression::Covariance::parse(&method.to_ascii_lowercase())?) }
                }
                // a declaration without an estimate has nothing to do yet
                None if !rest.contains('.') => Ok(()),
                None => Err("equation needs a dependent variable".into()),
            },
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
                let (name, mut values) = match rest.split_once('=') {
                    Some((name, expression)) => (
                        name.trim(),
                        arithmetic::evaluate_series(expression, &self.series, self.length)?,
                    ),
                    None => (rest, vec![f64::NAN; self.length]),
                };
                if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    return Err("unsupported series name".into());
                }
                // outside the sample a series keeps what it had
                let previous = self.series.get(&name.to_ascii_lowercase());
                for (t, value) in values.iter_mut().enumerate() {
                    if !self.sample[t] {
                        *value = previous.map_or(f64::NAN, |old| old[t]);
                    }
                }
                self.set(name, values);
                Ok(())
            }
            "smpl" => self.set_sample(rest),
            _ => Err("command not supported yet".into()),
        }
    }

    /// `smpl @all`, one or more `start end` pairs such as `2001q1 @last`, and an
    /// optional `if` condition after them.
    fn set_sample(&mut self, specification: &str) -> Result<(), String> {
        if self.length == 0 {
            return Err("no data has been loaded".into());
        }
        let lower = specification.to_ascii_lowercase();
        let (ranges, condition) = match lower.split_once("if ") {
            Some((ranges, _)) if ranges.is_empty() || ranges.ends_with(char::is_whitespace) => {
                (&specification[..ranges.len()], Some(&specification[ranges.len() + 3..]))
            }
            _ => (specification, None),
        };
        let words: Vec<&str> = ranges.split_whitespace().collect();

        let mut sample = if matches!(words.as_slice(), [all] if all.eq_ignore_ascii_case("@all")) {
            vec![true; self.length]
        } else if words.is_empty() {
            // which range EViews assumes here has not been checked
            return Err("put a range such as @all before 'if'".into());
        } else if words.len() % 2 != 0 {
            return Err("smpl needs start and end pairs".into());
        } else {
            let mut sample = vec![false; self.length];
            for pair in words.chunks(2) {
                self.add_range(&mut sample, pair[0], pair[1])?;
            }
            sample
        };

        if let Some(condition) = condition {
            let holds = arithmetic::evaluate_series(condition, &self.series, self.length)?;
            for (included, value) in sample.iter_mut().zip(holds) {
                *included &= value.is_finite() && value != 0.0;
            }
        }
        self.sample = sample;
        Ok(())
    }

    /// Include the observations from `start` to `end`. Dates are compared as
    /// dates, so `2001 2002` covers every quarter of both years.
    fn add_range(&self, sample: &mut [bool], start: &str, end: &str) -> Result<(), String> {
        let dates: Option<Vec<u32>> = self
            .labels
            .iter()
            .map(|label| periods::days(label).map(|(first, _)| first))
            .collect();
        let exact = |word: &str| match word.to_ascii_lowercase().as_str() {
            "@first" => Some(0),
            "@last" => Some(self.length - 1),
            wanted => self.labels.iter().position(|l| l.eq_ignore_ascii_case(wanted)),
        };
        let unknown = |word: &str| format!("unknown observation: {word}");

        match dates {
            Some(dates) => {
                let bound = |word: &str, is_end: bool| match exact(word) {
                    Some(at) if word.starts_with('@') => Ok(dates[at]),
                    _ => periods::days(word)
                        .map(|(first, last)| if is_end { last } else { first })
                        .ok_or_else(|| unknown(word)),
                };
                let (from, to) = (bound(start, false)?, bound(end, true)?);
                let mut any = false;
                for (included, date) in sample.iter_mut().zip(dates) {
                    if (from..=to).contains(&date) {
                        *included = true;
                        any = true;
                    }
                }
                if !any {
                    return Err(format!("no observations between {start} and {end}"));
                }
            }
            None => {
                let from = exact(start).ok_or_else(|| unknown(start))?;
                let to = exact(end).ok_or_else(|| unknown(end))?;
                if from > to {
                    return Err("sample starts after it ends".into());
                }
                sample[from..=to].iter_mut().for_each(|included| *included = true);
            }
        }
        Ok(())
    }

    fn two_stage_least_squares(&mut self, name: &str, specification: &str) -> Result<(),String> {
        if self.length == 0 {return Err("no data has been loaded".into());}
        let words:Vec<&str>=specification.split_whitespace().collect();
        let at=words.iter().position(|w|*w=="@").ok_or("tsls requires @ followed by instruments")?;
        let terms:Vec<String>=words[..at].iter().map(|w|w.to_ascii_lowercase()).collect();
        let [dependent,regressors @ ..]=terms.as_slice() else {return Err("tsls needs dependent and regressors".into());};
        if regressors.is_empty() {return Err("tsls needs regressors".into());}
        let mut instruments:Vec<String>=words[at+1..].iter().map(|w|w.to_ascii_lowercase()).collect();
        if instruments.is_empty(){return Err("tsls needs instruments".into());}
        if !instruments.iter().any(|x|x=="c"){instruments.insert(0,"c".into());}
        let column=|term:&str, constant:bool| -> Result<Vec<f64>,String> {
            if constant && term=="c" {Ok(vec![1.0;self.length])}
            else {arithmetic::evaluate_series(term,&self.series,self.length)}
        };
        let y=column(dependent,false)?;
        let x:Vec<Vec<f64>>=regressors.iter().map(|r|column(r,true)).collect::<Result<_,_>>()?;
        let z:Vec<Vec<f64>>=instruments.iter().map(|r|column(r,true)).collect::<Result<_,_>>()?;
        let rows:Vec<usize>=(0..self.length).filter(|&t|self.sample[t]&&y[t].is_finite()&&x.iter().chain(&z).all(|c|c[t].is_finite())).collect();
        let select=|v:&Vec<f64>|rows.iter().map(|&t|v[t]).collect::<Vec<_>>();
        let y=select(&y);let x:Vec<Vec<f64>>=x.iter().map(select).collect();let z:Vec<Vec<f64>>=z.iter().map(select).collect();
        let fit=crate::instrumental::fit(&y,&x,&z)?;
        let mut report=format!("equation {name}: {dependent} by two-stage least squares\nobservations: {}\nvariable,coefficient,std_error,t_statistic\n",y.len());
        for ((term,b),se) in regressors.iter().zip(&fit.coefficients).zip(&fit.std_errors){report.push_str(&format!("{term},{b},{se},{}\n",b/se));}
        report.push_str(&format!("r_squared,{}\nse_of_regression,{}\n\n",fit.r_squared,fit.se_regression));
        self.report.push_str(&report);
        Ok(())
    }

    /// `ls y c x x(-1)`: rows with any missing value are left out.
    fn least_squares(&mut self, name: &str, specification: &str) -> Result<(), String> {
        self.least_squares_cov(name, specification, regression::Covariance::Ordinary)
    }

    fn least_squares_cov(&mut self, name: &str, specification: &str, covariance: regression::Covariance) -> Result<(), String> {
        if self.length == 0 {
            return Err("no data has been loaded".into());
        }
        let terms: Vec<&str> = strings::split(specification, ' ')?
            .into_iter()
            .filter(|term| !term.is_empty())
            .collect();
        let [dependent, regressors @ ..] = terms.as_slice() else {
            return Err("ls needs a dependent variable".into());
        };
        if regressors.is_empty() {
            return Err("ls needs at least one regressor".into());
        }

        let mut columns = Vec::new();
        for term in &terms {
            columns.push(if term.eq_ignore_ascii_case("c") {
                vec![1.0; self.length]
            } else {
                arithmetic::evaluate_series(term, &self.series, self.length)?
            });
        }
        let complete: Vec<usize> = (0..self.length)
            .filter(|&t| self.sample[t] && columns.iter().all(|column| column[t].is_finite()))
            .collect();
        // HAC lag weights refer to consecutive rows, not compressed gaps.
        if matches!(covariance, regression::Covariance::Hac { .. }) && complete.windows(2).any(|w| w[1] != w[0]+1) {
            return Err("HAC requires a contiguous complete-case sample".into());
        }
        for column in &mut columns {
            *column = complete.iter().map(|&t| column[t]).collect();
        }
        let y = columns.remove(0);
        let fit = if matches!(covariance, regression::Covariance::Ordinary) { regression::fit(&y, &columns)? } else { regression::fit_with_covariance(&y, &columns, covariance)? };

        let name = if name.is_empty() { "untitled" } else { name };
        self.report.push_str(&format!(
            "equation {name}: {dependent} by least squares{}\nobservations: {}\n\
             variable,coefficient,std_error,t_statistic\n",
            covariance.label(), y.len()
        ));
        for ((term, b), se) in regressors.iter().zip(&fit.coefficients).zip(&fit.std_errors) {
            self.report.push_str(&format!("{term},{b},{se},{}\n", b / se));
        }
        self.report.push_str(&format!(
            "r_squared,{}\nse_of_regression,{}\n\n",
            fit.r_squared, fit.se_regression
        ));
        Ok(())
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

        // loading data keeps the equation results already reported
        *self = Workfile {
            length: rows.len(),
            labels: labels(&rows),
            sample: vec![true; rows.len()],
            report: std::mem::take(&mut self.report),
            ..Workfile::default()
        };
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

/// The first column names the observations when it holds text such as dates, or
/// consecutive integers such as years. Otherwise they are numbered from 1.
fn labels(rows: &[Vec<String>]) -> Vec<String> {
    let first: Vec<&str> = rows.iter().filter_map(|row| row.first()).map(|c| c.trim()).collect();
    let is_text = first.iter().all(|cell| cell.parse::<f64>().is_err() && *cell != "NA");
    let consecutive = first.windows(2).all(|pair| {
        matches!(
            (pair[0].parse::<i64>(), pair[1].parse::<i64>()),
            (Ok(a), Ok(b)) if b == a + 1
        )
    });
    if first.len() == rows.len() && (is_text || consecutive) {
        first.into_iter().map(String::from).collect()
    } else {
        (1..=rows.len()).map(|number| number.to_string()).collect()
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
