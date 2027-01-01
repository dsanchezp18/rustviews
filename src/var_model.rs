//! Unrestricted VAR with common estimation rows and equation-by-equation OLS.
use crate::regression;
use std::collections::HashSet;

pub struct Model {
    names: Vec<String>,
    start: usize,
    end: usize,
    constant: bool,
    coefficients: Vec<Vec<f64>>,
    covariance: Vec<Vec<f64>>,
    history: Option<Vec<Vec<f64>>>,
}

pub fn estimate(name: &str, names: &[String], values: &[&Vec<f64>], sample: &[bool], start: usize, end: usize, constant: bool) -> Result<(String,Model),String> {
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
    let mut coefficients = Vec::new();
    for (dependent, v) in names.iter().zip(values) {
        let y: Vec<f64> = rows.iter().map(|&t| v[t]).collect();
        let fit = regression::fit(&y,&columns)?;
        for ((term,b),se) in terms.iter().zip(&fit.coefficients).zip(&fit.std_errors) {
            report.push_str(&format!("{dependent},{term},{b},{se},{}\n",b/se));
        }
        let errors: Vec<f64> = y.iter().enumerate().map(|(i,y)| y - columns.iter().zip(&fit.coefficients).map(|(col,b)| col[i]*b).sum::<f64>()).collect();
        if errors.iter().any(|v| !v.is_finite()) { return Err("non-finite VAR residuals".into()); }
        residuals.push(errors);
        coefficients.push(fit.coefficients);
    }
    report.push_str(&format!("\nVAR {name}: residual covariance (df corrected)\nobservations: {n}\nseries,{}\n", names.join(",")));
    let mut covariances = Vec::new();
    for (name,a) in names.iter().zip(&residuals) {
        let covariance: Vec<f64> = residuals.iter().map(|b| a.iter().zip(b).map(|(x,y)| x*y).sum::<f64>()/(n-k) as f64).collect();
        if covariance.iter().any(|v| !v.is_finite()) { return Err("non-finite VAR residual covariance".into()); }
        report.push_str(&format!("{name},{}\n", covariance.iter().map(f64::to_string).collect::<Vec<_>>().join(",")));
        covariances.push(covariance);
    }
    report.push('\n');
    let last = *rows.last().unwrap();
    let history: Vec<Vec<f64>> = (last+1-end..=last).map(|t| values.iter().map(|v|v[t]).collect()).collect();
    let history = history.iter().flatten().all(|v|v.is_finite()).then_some(history);
    Ok((report, Model { names: names.to_vec(), start, end, constant, coefficients, covariance: covariances, history }))
}

impl Model {
    fn lag_coefficient(&self, response: usize, predictor: usize, lag: usize) -> f64 {
        if lag < self.start || lag > self.end { 0.0 } else {
            self.coefficients[response][predictor*(self.end-self.start+1)+lag-self.start]
        }
    }

    // psi_h = sum A_l psi_(h-l); psi_0 = I.
    fn impulse_matrices(&self, horizon: usize) -> Result<Vec<Vec<Vec<f64>>>,String> {
        let m = self.names.len();
        let mut psi = vec![vec![vec![0.0;m];m];horizon+1];
        for i in 0..m { psi[0][i][i]=1.0; }
        for h in 1..=horizon {
            for lag in self.start..=self.end.min(h) {
                for i in 0..m { for j in 0..m { for k in 0..m {
                    psi[h][i][j] += self.lag_coefficient(i,k,lag)*psi[h-lag][k][j];
                } } }
            }
        }
        if psi.iter().flatten().flatten().any(|v| !v.is_finite()) { return Err("non-finite VAR impulse response".into()); }
        Ok(psi)
    }

    pub fn forecast(&self, name: &str, horizon: usize) -> Result<String,String> {
        let mut history=self.history.clone().ok_or("VAR forecast requires complete terminal lag history")?;
        let psi=self.impulse_matrices(horizon-1)?;
        let m=self.names.len();
        let mut variances=vec![0.0;m];
        let mut out=format!("VAR {name}: recursive forecasts\nhorizon: {horizon}\nstep,series,forecast,std_error\n");
        for h in 1..=horizon {
            let mut next=vec![0.0;m];
            for i in 0..m {
                if self.constant { next[i]=*self.coefficients[i].last().unwrap(); }
                for lag in self.start..=self.end { for j in 0..m {
                    next[i]+=self.lag_coefficient(i,j,lag)*history[history.len()-lag][j];
                } }
                for j in 0..m { for k in 0..m {
                    variances[i]+=psi[h-1][i][j]*self.covariance[j][k]*psi[h-1][i][k];
                } }
                if !next[i].is_finite() || !variances[i].is_finite() || variances[i] < -1e-10 {return Err("non-finite VAR forecast or error variance".into());}
                out.push_str(&format!("{h},{},{},{}\n",self.names[i],next[i],variances[i].max(0.0).sqrt()));
            }
            history.push(next);
        }
        out.push('\n'); Ok(out)
    }

    pub fn irf(&self, name: &str, horizon: usize) -> Result<String,String> {
        let psi=self.impulse_matrices(horizon)?;
        let m=self.names.len();
        // Lower triangular Cholesky factor; identification depends on series order.
        let mut l=vec![vec![0.0;m];m];
        for i in 0..m { for j in 0..=i {
            let a=self.covariance[i][j]-(0..j).map(|k|l[i][k]*l[j][k]).sum::<f64>();
            if i==j { if a<=0.0 || !a.is_finite() {return Err("VAR residual covariance is not positive definite".into());} l[i][j]=a.sqrt(); }
            else {l[i][j]=a/l[j][j];}
        } }
        let mut out=format!("VAR {name}: Cholesky impulse responses\nhorizon: {horizon}; identification uses input series order\nstep,response,shock,impulse_response\n");
        for (h, matrix) in psi.iter().enumerate() { for i in 0..m { for j in 0..m {
            let v=(0..m).map(|k|matrix[i][k]*l[k][j]).sum::<f64>();
            if !v.is_finite() {return Err("non-finite VAR response".into());}
            out.push_str(&format!("{h},{},{},{v}\n",self.names[i],self.names[j]));
        } } }
        out.push('\n'); Ok(out)
    }
}
