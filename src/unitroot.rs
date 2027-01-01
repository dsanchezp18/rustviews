//! Fixed-lag augmented Dickey-Fuller test regression, without p-value tables.
use crate::regression;

#[derive(Clone, Copy)]
enum Deterministic { None, Constant, Trend }
pub struct AdfOptions { lag: usize, deterministic: Deterministic }
impl AdfOptions {
    pub fn parse(method: &str) -> Result<Self, String> {
        let options = method.strip_prefix("uroot(").and_then(|s| s.strip_suffix(')')).ok_or("expected uroot(adf,lag=N)")?;
        let mut adf = false;
        let mut lag = None;
        let mut exog = None;
        for option in options.split(',') {
            match option {
                "adf" if !adf => adf = true,
                "exog=none" | "none" if exog.is_none() => exog = Some(Deterministic::None),
                "exog=const" | "const" if exog.is_none() => exog = Some(Deterministic::Constant),
                "exog=trend" | "trend" if exog.is_none() => exog = Some(Deterministic::Trend),
                _ if option.starts_with("lag=") && lag.is_none() => {
                    lag = Some(option[4..].parse::<usize>().ok().filter(|n| *n <= 1000).ok_or("lag must be an integer between 0 and 1000")?);
                }
                _ => return Err(format!("unsupported unit-root option: {option}")),
            }
        }
        if !adf { return Err("only explicit ADF is supported".into()); }
        Ok(Self { lag: lag.ok_or("ADF requires a fixed lag length")?, deterministic: exog.unwrap_or(Deterministic::Constant) })
    }
}

/// Regress Δy_t on y_(t-1), lagged Δy terms and the chosen deterministic terms.
/// The t statistic for the lagged level is the ADF statistic, not a Student-t
/// statistic for hypothesis testing; applicable Dickey-Fuller critical values
/// depend on specification and sample size and are intentionally not supplied.
pub fn adf(name: &str, values: &[f64], sample: &[bool], options: AdfOptions) -> Result<String,String> {
    let lag = options.lag;
    let mut y = Vec::new();
    let mut columns = vec![Vec::new(); lag + 1 + match options.deterministic { Deterministic::None => 0, Deterministic::Constant => 1, Deterministic::Trend => 2 }];
    let mut last = None;
    for t in lag+1..values.len() {
        if !sample[t] || !values[t-lag-1..=t].iter().all(|v|v.is_finite()) { continue; }
        if last.is_some_and(|previous| t != previous+1) { return Err("ADF requires a contiguous complete-case regression sample".into()); }
        last = Some(t);
        y.push(values[t]-values[t-1]);
        columns[0].push(values[t-1]);
        for p in 1..=lag { columns[p].push(values[t-p]-values[t-p-1]); }
        if !matches!(options.deterministic, Deterministic::None) { columns[lag+1].push(1.0); }
        if matches!(options.deterministic, Deterministic::Trend) { columns[lag+2].push(t as f64+1.0); }
    }
    if y.iter().chain(columns.iter().flatten()).any(|v|!v.is_finite()) { return Err("non-finite ADF regression data".into()); }
    let fit = regression::fit(&y, &columns)?;
    let se = fit.std_errors[0];
    let statistic = fit.coefficients[0]/se;
    if !statistic.is_finite() || se <= 0.0 { return Err("ADF test statistic is undefined".into()); }
    let deterministic = match options.deterministic { Deterministic::None => "none", Deterministic::Constant => "constant", Deterministic::Trend => "constant and trend" };
    Ok(format!("ADF unit-root statistic: {name}\nobservations: {}\nstatistic,value\nadf_t,{statistic}\nlagged_level_coefficient,{}\nstd_error,{se}\nlagged_differences,{lag}\ndeterministic,{deterministic}\np_value,NA\ncritical_values,NA\n\n", y.len(),fit.coefficients[0]))
}
