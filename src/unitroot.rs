//! ADF and KPSS stationarity diagnostics.
use crate::regression;

#[derive(Clone, Copy)]
enum Deterministic { None, Constant, Trend }
#[derive(Clone, Copy)]
enum LagChoice { Fixed(usize), Auto { max: Option<usize>, bic: bool } }
pub struct AdfOptions { choice: LagChoice, deterministic: Deterministic }
impl AdfOptions {
    pub fn parse(method: &str) -> Result<Self, String> {
        let options = method.strip_prefix("uroot(").and_then(|s| s.strip_suffix(')')).ok_or("expected uroot(adf,lag=N)")?;
        let (mut adf,mut lag,mut exog,mut max,mut bic)=(false,None,None,None,None);
        let parse=|s:&str|s.parse::<usize>().ok().filter(|n|*n<=1000).ok_or("lag must be an integer between 0 and 1000");
        for option in options.split(',') {match option {
            "adf" if !adf => adf=true,
            "exog=none"|"none" if exog.is_none()=>exog=Some(Deterministic::None),
            "exog=const"|"const" if exog.is_none()=>exog=Some(Deterministic::Constant),
            "exog=trend"|"trend" if exog.is_none()=>exog=Some(Deterministic::Trend),
            "lagmethod=aic" if bic.is_none()=>bic=Some(false),
            "lagmethod=sic"|"lagmethod=bic" if bic.is_none()=>bic=Some(true),
            _ if option.starts_with("lag=")&&lag.is_none()=>lag=Some(parse(&option[4..])?),
            _ if option.starts_with("maxlag=")&&max.is_none()=>max=Some(parse(&option[7..])?),
            _=>return Err(format!("unsupported unit-root option: {option}")),
        }}
        if !adf{return Err("only explicit ADF is supported".into());}
        let choice=if let Some(lag)=lag{if max.is_some()||bic.is_some(){return Err("cannot combine fixed and automatic ADF lag options".into());}LagChoice::Fixed(lag)}else{LagChoice::Auto{max,bic:bic.unwrap_or(true)}};
        Ok(Self{choice,deterministic:exog.unwrap_or(Deterministic::Constant)})
    }
}
fn deterministic_count(d:Deterministic)->usize{match d{Deterministic::None=>0,Deterministic::Constant=>1,Deterministic::Trend=>2}}
fn adf_regression(values:&[f64],sample:&[bool],lag:usize,burn:usize,det:Deterministic)->Result<(regression::Fit,usize,usize),String>{
    let mut y=Vec::new();let mut columns=vec![Vec::new();lag+1+deterministic_count(det)];let mut last=None;
    for t in burn+1..values.len(){
        // Require the same availability window for all candidate lag orders.
        if !sample[t]||!values[t-burn-1..=t].iter().all(|v|v.is_finite()){continue;}
        if last.is_some_and(|previous|t!=previous+1){return Err("ADF requires a contiguous complete-case regression sample".into());}last=Some(t);
        y.push(values[t]-values[t-1]);columns[0].push(values[t-1]);for p in 1..=lag{columns[p].push(values[t-p]-values[t-p-1]);}
        if !matches!(det,Deterministic::None){columns[lag+1].push(1.0);}if matches!(det,Deterministic::Trend){columns[lag+2].push(t as f64+1.0);}
    }
    if y.iter().chain(columns.iter().flatten()).any(|v|!v.is_finite()){return Err("non-finite ADF regression data".into());}
    Ok((regression::fit(&y,&columns)?,y.len(),columns.len()))
}

// MacKinnon (1994) p-value response surfaces and MacKinnon (2010) critical
// value response surfaces, N=1. Numeric coefficients cross-checked against
// statsmodels 0.15.0 tsa/adfvalues.py; see THIRD_PARTY_STATS.md.
fn inference(t:f64,n:usize,det:Deterministic)->(f64,[f64;3]){
    let (min,max,star,small,large,crit)=match det{
        Deterministic::None=>(-19.04,f64::INFINITY,-1.04,[0.6344,1.2378,0.032496],[0.4797,0.93557,-0.06999,0.033066],[[-2.56574,-2.2358,-3.627,0.0],[-1.941,-0.2686,-3.365,31.223],[-1.61682,0.2656,-2.714,25.364]]),
        Deterministic::Constant=>(-18.83,2.74,-1.61,[2.1659,1.4412,0.038269],[1.7339,0.93202,-0.12745,-0.010368],[[-3.43035,-6.5393,-16.786,-79.433],[-2.86154,-2.8903,-4.234,-40.04],[-2.56677,-1.5384,-2.809,0.0]]),
        Deterministic::Trend=>(-16.18,0.7,-2.89,[3.2512,1.6047,0.049588],[2.5261,0.61654,-0.37956,-0.060285],[[-3.95877,-9.0531,-28.428,-134.155],[-3.41049,-4.3904,-9.036,-45.374],[-3.12705,-2.5856,-3.925,-22.38]]),
    };
    let poly=|c:&[f64],x:f64|c.iter().rev().fold(0.0,|a,b|a*x+b);
    let p=if t<min{0.0}else if t>max{1.0}else{normal_cdf(poly(if t<=star{&small[..]}else{&large[..]},t))};
    (p,crit.map(|c|poly(&c,1.0/n as f64)))
}
// Normal CDF approximation (Abramowitz & Stegun 26.2.17), max absolute
// error ~7.5e-8. Evaluate the tail directly for negative inputs.
fn normal_cdf(x:f64)->f64{let z=x.abs();let t=1.0/(1.0+0.2316419*z);let tail=(-z*z/2.0).exp()/ (2.0*std::f64::consts::PI).sqrt()*t*(0.319381530+t*(-0.356563782+t*(1.781477937+t*(-1.821255978+t*1.330274429))));if x<0.0{tail}else{1.0-tail}}

pub fn adf(name:&str,values:&[f64],sample:&[bool],options:AdfOptions)->Result<String,String>{
    let det=options.deterministic;
    let (lag,selection)=match options.choice{
        LagChoice::Fixed(p)=>(p,"fixed"),
        LagChoice::Auto{max,bic}=>{
            let available=sample.iter().zip(values).filter(|(s,v)|**s&&v.is_finite()).count();
            let default=((12.0*(available as f64/100.0).powf(0.25)).ceil() as usize).min((available/2).saturating_sub(deterministic_count(det)+1));
            let max=max.unwrap_or(default);if max>100{return Err("automatic ADF maxlag cannot exceed 100".into());}
            let mut best=None;
            for p in 0..=max{let (fit,n,k)=adf_regression(values,sample,p,max,det)?;let rss=fit.se_regression.powi(2)*(n-k) as f64;if rss<=0.0||!rss.is_finite(){return Err("undefined ADF information criterion".into());}let score=n as f64*(rss/n as f64).ln()+k as f64*if bic{(n as f64).ln()}else{2.0};if best.is_none_or(|(_,old)|score<old){best=Some((p,score));}}
            (best.ok_or("no feasible ADF order")?.0,if bic{"SIC"}else{"AIC"})
        }
    };
    let (fit,n,_)=adf_regression(values,sample,lag,lag,det)?;let se=fit.std_errors[0];let t=fit.coefficients[0]/se;if !t.is_finite()||se<=0.0{return Err("ADF test statistic is undefined".into());}
    let deterministic=match det{Deterministic::None=>"none",Deterministic::Constant=>"constant",Deterministic::Trend=>"constant and trend"};let (p,critical)=inference(t,n,det);
    Ok(format!("ADF unit-root statistic: {name}\nobservations: {n}\nstatistic,value\nadf_t,{t}\nlagged_level_coefficient,{}\nstd_error,{se}\nlagged_differences,{lag}\nlag_selection,{selection}\ndeterministic,{deterministic}\np_value_approx,{p}\ncritical_1pct,{}\ncritical_5pct,{}\ncritical_10pct,{}\n\n",fit.coefficients[0],critical[0],critical[1],critical[2]))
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
        _ if option.starts_with("band=")&&band.is_none()=>band=Some(if &option[5..]=="auto"{0}else{option[5..].parse::<usize>().ok().filter(|b|(1..=10000).contains(b)).ok_or("KPSS band must be auto or a positive integer no greater than 10000")?}),
        _=>return Err(format!("unsupported KPSS option: {option}")),
    }}
    if !test{return Err("expected KPSS".into());}
    let automatic=band.unwrap_or(0)==0;let trend=trend.unwrap_or(false);
    let rows:Vec<usize>=(0..values.len()).filter(|&t|sample[t]&&values[t].is_finite()).collect();if rows.windows(2).any(|w|w[1]!=w[0]+1){return Err("KPSS requires contiguous complete observations".into());}
    let n=rows.len();if n<3||band.is_some_and(|b|b>n){return Err("not enough observations for KPSS bandwidth".into());}
    let scale=rows.iter().map(|&i|values[i].abs()).fold(0.0_f64,f64::max);if scale==0.0{return Err("KPSS is undefined for a constant series".into());}
    let y:Vec<f64>=rows.iter().map(|&i|values[i]/scale).collect();let mean=y.iter().sum::<f64>()/n as f64;
    let tmean=(n-1) as f64/2.0;let beta=if trend{y.iter().enumerate().map(|(t,v)|(t as f64-tmean)*(v-mean)).sum::<f64>()/(0..n).map(|t|(t as f64-tmean).powi(2)).sum::<f64>()}else{0.0};
    let residuals:Vec<f64>=y.iter().enumerate().map(|(t,v)|v-mean-beta*(t as f64-tmean)).collect();let rss=residuals.iter().map(|v|v*v).sum::<f64>();if rss<=1e-28*y.iter().map(|v|v*v).sum::<f64>(){return Err("KPSS is undefined without residual variation".into());}
    // Hobijn et al. (2004) data-dependent Bartlett lag selection.
    // The chosen lag L corresponds to our bandwidth B=L+1.
    let band=if automatic{
        let pilot=(n as f64).powf(2.0/9.0) as usize;
        let mut s0=rss/n as f64;let mut s1=0.0;
        for lag in 1..=pilot.min(n-1){let ac=2.0/n as f64*residuals[lag..].iter().zip(&residuals[..n-lag]).map(|(a,b)|a*b).sum::<f64>();s0+=ac;s1+=lag as f64*ac;}
        if s0.abs()<=f64::EPSILON*(rss/n as f64){return Err("KPSS automatic bandwidth is undefined; specify band=N".into());}
        let lag=(1.1447*(s1/s0).abs().powf(2.0/3.0)*(n as f64).cbrt()) as usize;
        lag.min(n-1).min(9999)+1
    }else{band.unwrap()};
    let mut lrv=rss;for lag in 1..band{lrv+=2.0*(1.0-lag as f64/band as f64)*residuals[lag..].iter().zip(&residuals[..n-lag]).map(|(a,b)|a*b).sum::<f64>();}lrv/=n as f64;
    if lrv<=0.0||!lrv.is_finite(){return Err("KPSS long-run variance is not positive".into());}
    let (mut s,mut ss)=(0.0,0.0);for v in residuals{s+=v;ss+=s*s;}let statistic=ss/(n as f64).powi(2)/lrv;
    let critical=if trend{[0.119,0.146,0.176,0.216]}else{[0.347,0.463,0.574,0.739]};let levels=[0.10,0.05,0.025,0.01];
    let p=if statistic<critical[0]{">0.10".to_string()}else if statistic>critical[3]{"<0.01".to_string()}else{let i=(0..3).find(|&i|statistic<=critical[i+1]).unwrap_or(2);let weight=(statistic-critical[i])/(critical[i+1]-critical[i]);format!("{}",levels[i]+weight*(levels[i+1]-levels[i]))};
    Ok(format!("KPSS stationarity test: {name}\nobservations: {n}\nstatistic,value\nkpss,{statistic}\nbartlett_bandwidth,{band}\nbandwidth_selection,{}\nnull,{}\np_value_approx,{p}\ncritical_10pct,{}\ncritical_5pct,{}\ncritical_2_5pct,{}\ncritical_1pct,{}\n\n",if automatic{"Hobijn automatic"}else{"fixed"},if trend{"trend stationary"}else{"level stationary"},critical[0],critical[1],critical[2],critical[3]))
}
