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

/// KPSS stationarity statistic with explicit Bartlett bandwidth B, i.e.
/// lags 0..B-1. Asymptotic critical values from KPSS (1992), Table 1.
pub fn kpss(name:&str,values:&[f64],sample:&[bool],method:&str)->Result<String,String>{
    let options=method.strip_prefix("uroot(").and_then(|s|s.strip_suffix(')')).ok_or("invalid KPSS options")?;
    let (mut test,mut trend,mut band,mut kernel)=(false,None,None,false);
    for option in options.split(','){match option {
        "kpss" if !test=>test=true,
        "exog=const"|"const" if trend.is_none()=>trend=Some(false),
        "exog=trend"|"trend" if trend.is_none()=>trend=Some(true),
        "hac=bt" if !kernel=>kernel=true,
        _ if option.starts_with("band=")&&band.is_none()=>band=Some(option[5..].parse::<usize>().ok().filter(|b|(1..=10000).contains(b)).ok_or("KPSS band must be a positive integer no greater than 10000")?),
        _=>return Err(format!("unsupported KPSS option: {option}")),
    }}
    if !test{return Err("expected KPSS".into());}
    let band=band.ok_or("KPSS requires explicit Bartlett bandwidth (band=N)")?;let trend=trend.unwrap_or(false);
    let rows:Vec<usize>=(0..values.len()).filter(|&t|sample[t]&&values[t].is_finite()).collect();if rows.windows(2).any(|w|w[1]!=w[0]+1){return Err("KPSS requires contiguous complete observations".into());}
    let n=rows.len();if n<3||band>n{return Err("not enough observations for KPSS bandwidth".into());}
    let scale=rows.iter().map(|&i|values[i].abs()).fold(0.0_f64,f64::max);if scale==0.0{return Err("KPSS is undefined for a constant series".into());}
    let y:Vec<f64>=rows.iter().map(|&i|values[i]/scale).collect();let mean=y.iter().sum::<f64>()/n as f64;
    let tmean=(n-1) as f64/2.0;let beta=if trend{y.iter().enumerate().map(|(t,v)|(t as f64-tmean)*(v-mean)).sum::<f64>()/(0..n).map(|t|(t as f64-tmean).powi(2)).sum::<f64>()}else{0.0};
    let residuals:Vec<f64>=y.iter().enumerate().map(|(t,v)|v-mean-beta*(t as f64-tmean)).collect();let rss=residuals.iter().map(|v|v*v).sum::<f64>();if rss<=1e-28*y.iter().map(|v|v*v).sum::<f64>(){return Err("KPSS is undefined without residual variation".into());}
    let mut lrv=rss;for lag in 1..band{lrv+=2.0*(1.0-lag as f64/band as f64)*residuals[lag..].iter().zip(&residuals[..n-lag]).map(|(a,b)|a*b).sum::<f64>();}lrv/=n as f64;
    if lrv<=0.0||!lrv.is_finite(){return Err("KPSS long-run variance is not positive".into());}
    let (mut s,mut ss)=(0.0,0.0);for v in residuals{s+=v;ss+=s*s;}let statistic=ss/(n as f64).powi(2)/lrv;
    let critical=if trend{[0.119,0.146,0.176,0.216]}else{[0.347,0.463,0.574,0.739]};let levels=[0.10,0.05,0.025,0.01];
    let p=if statistic<critical[0]{">0.10".to_string()}else if statistic>critical[3]{"<0.01".to_string()}else{let i=(0..3).find(|&i|statistic<=critical[i+1]).unwrap_or(2);let weight=(statistic-critical[i])/(critical[i+1]-critical[i]);format!("{}",levels[i]+weight*(levels[i+1]-levels[i]))};
    Ok(format!("KPSS stationarity test: {name}\nobservations: {n}\nstatistic,value\nkpss,{statistic}\nbartlett_bandwidth,{band}\nnull,{}\np_value_approx,{p}\ncritical_10pct,{}\ncritical_5pct,{}\ncritical_2_5pct,{}\ncritical_1pct,{}\n\n",if trend{"trend stationary"}else{"level stationary"},critical[0],critical[1],critical[2],critical[3]))
}
