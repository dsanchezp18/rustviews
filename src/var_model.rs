//! Unrestricted VAR with common estimation rows and equation-by-equation OLS.
use crate::regression;
use std::collections::HashSet;

pub fn estimate(name: &str, names: &[String], values: &[&Vec<f64>], sample: &[bool], start: usize, end: usize, constant: bool) -> Result<String,String> {
    if start == 0 || end < start || end > 100 { return Err("VAR requires 1 <= start <= end <= 100".into()); }
    if names.len() < 2 || names.len() > 32 || names.iter().collect::<HashSet<_>>().len() != names.len() { return Err("VAR requires 2 to 32 distinct series".into()); }
    let k = names.len()*(end-start+1) + usize::from(constant);
    if k > 256 { return Err("VAR supports at most 256 regressors per equation".into()); }
    let rows: Vec<usize> = (end..sample.len()).filter(|&t| sample[t] && values.iter().all(|v| v[t].is_finite() && (start..=end).all(|lag| v[t-lag].is_finite()))).collect();
    let n = rows.len();
    if n <= k { return Err("not enough complete observations for VAR".into()); }
    let mut columns = Vec::with_capacity(k);
    let mut terms = Vec::with_capacity(k);
    for (name, v) in names.iter().zip(values) {
        for lag in start..=end {
            terms.push(format!("{name}(-{lag})"));
            columns.push(rows.iter().map(|&t| v[t-lag]).collect::<Vec<_>>());
        }
    }
    if constant { terms.push("c".into()); columns.push(vec![1.0;n]); }
    let mut report = format!("VAR {name}: OLS, lags {start} to {end}\nobservations: {n}\nequation,regressor,coefficient,std_error,t_statistic\n");
    let mut residuals = Vec::new();
    for (dependent, v) in names.iter().zip(values) {
        let y: Vec<f64> = rows.iter().map(|&t| v[t]).collect();
        let fit = regression::fit(&y,&columns)?;
        for ((term,b),se) in terms.iter().zip(&fit.coefficients).zip(&fit.std_errors) {
            report.push_str(&format!("{dependent},{term},{b},{se},{}\n",b/se));
        }
        let errors: Vec<f64> = y.iter().enumerate().map(|(i,y)| y - columns.iter().zip(&fit.coefficients).map(|(col,b)| col[i]*b).sum::<f64>()).collect();
        if errors.iter().any(|v| !v.is_finite()) { return Err("non-finite VAR residuals".into()); }
        residuals.push(errors);
    }
    report.push_str(&format!("\nVAR {name}: residual covariance (df corrected)\nobservations: {n}\nseries,{}\n", names.join(",")));
    for (name,a) in names.iter().zip(&residuals) {
        let covariance: Vec<f64> = residuals.iter().map(|b| a.iter().zip(b).map(|(x,y)| x*y).sum::<f64>()/(n-k) as f64).collect();
        if covariance.iter().any(|v| !v.is_finite()) { return Err("non-finite VAR residual covariance".into()); }
        report.push_str(&format!("{name},{}\n", covariance.iter().map(f64::to_string).collect::<Vec<_>>().join(",")));
    }
    report.push('\n');
    Ok(report)
}
