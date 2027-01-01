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
    design: Vec<Vec<f64>>,
    responses: Vec<Vec<f64>>,
    bootstrap_initial: Option<Vec<Vec<f64>>>,
    residuals: Vec<Vec<f64>>,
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
    let mut responses = Vec::new();
    for (dependent, v) in names.iter().zip(values) {
        let y: Vec<f64> = rows.iter().map(|&t| v[t]).collect();
        let fit = regression::fit(&y,&columns)?;
        for ((term,b),se) in terms.iter().zip(&fit.coefficients).zip(&fit.std_errors) {
            report.push_str(&format!("{dependent},{term},{b},{se},{}\n",b/se));
        }
        let errors: Vec<f64> = y.iter().enumerate().map(|(i,y)| y - columns.iter().zip(&fit.coefficients).map(|(col,b)| col[i]*b).sum::<f64>()).collect();
        if errors.iter().any(|v| !v.is_finite()) { return Err("non-finite VAR residuals".into()); }
        residuals.push(errors);
        responses.push(y);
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
    let first=rows[0];let bootstrap_initial:Vec<Vec<f64>>=(first-end..first).map(|t|values.iter().map(|v|v[t]).collect()).collect();
    let bootstrap_initial=(rows.windows(2).all(|w|w[1]==w[0]+1)&&bootstrap_initial.iter().flatten().all(|v|v.is_finite())).then_some(bootstrap_initial);
    Ok((report, Model { names: names.to_vec(), start, end, constant, coefficients, covariance: covariances, history, design: columns, responses, bootstrap_initial, residuals }))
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

    fn cholesky(&self)->Result<Vec<Vec<f64>>,String>{
        let m=self.names.len();
        // Lower triangular Cholesky factor; identification depends on series order.
        let mut l=vec![vec![0.0;m];m];
        for i in 0..m { for j in 0..=i {
            let a=self.covariance[i][j]-(0..j).map(|k|l[i][k]*l[j][k]).sum::<f64>();
            if i==j { if a<=0.0 || !a.is_finite() {return Err("VAR residual covariance is not positive definite".into());} l[i][j]=a.sqrt(); }
            else {l[i][j]=a/l[j][j];}
        } }
        Ok(l)
    }

    pub fn fevd(&self,name:&str,horizon:usize)->Result<String,String>{
        let psi=self.impulse_matrices(horizon-1)?;
        let l=self.cholesky()?;let m=self.names.len();
        let mut sums=vec![vec![0.0;m];m];
        let mut out=format!("VAR {name}: Cholesky forecast error variance decomposition\nhorizon: {horizon}; shares sum to one; identification uses input series order\nstep,response,shock,share\n");
        for (h,matrix) in psi.iter().enumerate(){
            for i in 0..m{for j in 0..m {let v=(0..m).map(|k|matrix[i][k]*l[k][j]).sum::<f64>();sums[i][j]+=v*v;}
                let total=sums[i].iter().sum::<f64>();if !total.is_finite()||total<=0.0{return Err("invalid VAR forecast error variance".into());}
                for j in 0..m{out.push_str(&format!("{},{},{},{}\n",h+1,self.names[i],self.names[j],sums[i][j]/total));}
            }
        }
        out.push('\n');Ok(out)
    }

    /// Equation-wise classical F tests for exclusion of all specified lags
    /// of one other endogenous variable. Not a system-wide Wald test.
    pub fn granger(&self,name:&str)->Result<String,String>{
        let n=self.responses[0].len();let k=self.design.len();let p=self.end-self.start+1;let m=self.names.len();
        let mut out=format!("VAR {name}: pairwise conditional Granger exclusion F tests\nobservations: {n}\nresponse,excluded,f_statistic,df_num,df_den,p_value\n");
        for i in 0..m{let rss=self.covariance[i][i]*(n-k) as f64;
            if rss<=0.0||!rss.is_finite(){return Err("undefined Granger test residual variance".into());}
            for j in 0..m{if i==j{continue;}
                let reduced:Vec<Vec<f64>>=self.design.iter().enumerate().filter(|(c,_)|*c<j*p||*c>=(j+1)*p).map(|(_,c)|c.clone()).collect();
                let restricted=regression::fit(&self.responses[i],&reduced)?.se_regression.powi(2)*(n-k+p) as f64;
                let f=((restricted-rss).max(0.0)/p as f64)/(rss/(n-k) as f64);
                out.push_str(&format!("{},{},{f},{p},{},{}\n",self.names[i],self.names[j],n-k,crate::distributions::f_tail(f,p,n-k)));
            }
        }
        out.push('\n');Ok(out)
    }

    fn orthogonal_responses(&self,horizon:usize)->Result<Vec<f64>,String>{
        let psi=self.impulse_matrices(horizon)?;let l=self.cholesky()?;let m=self.names.len();let mut out=Vec::new();
        for matrix in psi{for i in 0..m{for j in 0..m{let value=(0..m).map(|k|matrix[i][k]*l[k][j]).sum::<f64>();if !value.is_finite(){return Err("non-finite VAR response".into());}out.push(value);}}}
        Ok(out)
    }

    /// Conditional residual bootstrap, resampling entire centered innovation
    /// vectors; reestimate each draw. Pointwise percentile intervals.
    pub fn irf_bootstrap(&self,name:&str,horizon:usize,reps:usize,seed:u64)->Result<String,String>{
        let initial=self.bootstrap_initial.as_ref().ok_or("VAR bootstrap requires contiguous complete estimation data")?;
        let m=self.names.len();let n=self.responses[0].len();let k=self.design.len();
        if !(100..=500).contains(&reps)||!(1..=40).contains(&horizon)||seed==0||m>8||self.end>12||reps.saturating_mul(n).saturating_mul(k).saturating_mul(k).saturating_mul(m)>100_000_000{return Err("IRF bootstrap requires horizon 1..40, 100..500 draws, nonzero seed, <=8 series, <=12 lags and a bounded sample/design".into());}
        let centers:Vec<f64>=self.residuals.iter().map(|e|e.iter().sum::<f64>()/n as f64).collect();
        let point=self.orthogonal_responses(horizon)?;let mut draws=vec![Vec::with_capacity(reps);point.len()];let mut state=seed;
        // Xorshift64, deterministic and portable. Rejection removes modulo bias.
        let mut next_index=||{let bound=n as u64;let cutoff=u64::MAX-u64::MAX%bound;loop{state^=state<<13;state^=state>>7;state^=state<<17;if state<=cutoff{return ((state-1)%bound) as usize;}}};
        for draw in 0..reps{
            let mut history=initial.clone();
            for _ in 0..n{let index=next_index();let mut next=vec![0.0;m];
                for i in 0..m{let mut value=self.residuals[i][index]-centers[i];if self.constant{value+=self.coefficients[i][k-1];}
                    for j in 0..m{for lag in self.start..=self.end{value+=self.lag_coefficient(i,j,lag)*history[history.len()-lag][j];}}
                    if !value.is_finite(){return Err(format!("non-finite bootstrap simulation at draw {}",draw+1));}next[i]=value;
                }history.push(next);
            }
            let columns:Vec<Vec<f64>>=(0..m).map(|i|history.iter().map(|row|row[i]).collect()).collect();let refs:Vec<&Vec<f64>>=columns.iter().collect();let sample=vec![true;history.len()];
            let (_,fit)=estimate(name,&self.names,&refs,&sample,self.start,self.end,self.constant).map_err(|e|format!("bootstrap draw {} failed: {e}",draw+1))?;
            let values=fit.orthogonal_responses(horizon)?;for (store,value) in draws.iter_mut().zip(values){store.push(value);}
        }
        let mut out=format!("VAR {name}: Cholesky IRF pointwise residual-bootstrap percentile intervals\nhorizon: {horizon}; replications: {reps}; seed: {seed}\nstep,response,shock,impulse_response,lower_95,upper_95\n");
        for (index,values) in draws.iter_mut().enumerate(){values.sort_by(f64::total_cmp);let quantile=|p:f64|{let index=p*(reps-1) as f64;let lo=index.floor() as usize;let hi=index.ceil() as usize;values[lo]+(index-lo as f64)*(values[hi]-values[lo])};
            let h=index/(m*m);let i=(index/m)%m;let j=index%m;out.push_str(&format!("{h},{},{},{},{},{}\n",self.names[i],self.names[j],point[index],quantile(0.025),quantile(0.975)));}
        out.push('\n');Ok(out)
    }

    pub fn irf(&self, name: &str, horizon: usize) -> Result<String,String> {
        let psi=self.impulse_matrices(horizon)?;
        let m=self.names.len();
        let l=self.cholesky()?;
        let mut out=format!("VAR {name}: Cholesky impulse responses\nhorizon: {horizon}; identification uses input series order\nstep,response,shock,impulse_response\n");
        for (h, matrix) in psi.iter().enumerate() { for i in 0..m { for j in 0..m {
            let v=(0..m).map(|k|matrix[i][k]*l[k][j]).sum::<f64>();
            if !v.is_finite() {return Err("non-finite VAR response".into());}
            out.push_str(&format!("{h},{},{},{v}\n",self.names[i],self.names[j]));
        } } }
        out.push('\n'); Ok(out)
    }
}
