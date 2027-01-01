//! Fixed-order ARIMA/SARIMA via conditional sum of squares (CSS).
//! Also supports Gaussian likelihood on the stationary differenced process.
fn stationary(parameters:&[f64])->Vec<f64>{
    let mut coefficients:Vec<f64>=Vec::new();
    for &v in parameters {let reflection=0.999*v.tanh();let old=coefficients.clone();let k=old.len();coefficients=(0..k).map(|j|old[j]-reflection*old[k-1-j]).collect();coefficients.push(reflection);}
    coefficients
}
fn unpack(params:&[f64],p:usize,q:usize,constant:bool)->(f64,Vec<f64>,Vec<f64>){
    let offset=usize::from(constant);let c=if constant{params[0]}else{0.0};let ar=stationary(&params[offset..offset+p]);let ma=stationary(&params[offset+p..offset+p+q]).into_iter().map(|v|-v).collect();(c,ar,ma)
}
fn multiply(a:&[f64],b:&[f64])->Vec<f64>{let mut out=vec![0.0;a.len()+b.len()-1];for (i,x) in a.iter().enumerate(){for (j,y) in b.iter().enumerate(){out[i+j]+=x*y;}}out}
fn seasonal_terms(params:&[f64],p:usize,q:usize,constant:bool,seasonal:(usize,usize,usize,usize))->(f64,Vec<f64>,Vec<f64>){
    let (sp,_,sq,period)=seasonal;
    let base=usize::from(constant)+p+q;let (c,ar,ma)=unpack(&params[..base],p,q,constant);
    if sp+sq==0{return (c,ar,ma);}
    let sar=stationary(&params[base..base+sp]);let sma:Vec<f64>=stationary(&params[base+sp..base+sp+sq]).into_iter().map(|v|-v).collect();
    let polynomial=|v:&[f64],step:usize,sign:f64|{let mut out=vec![0.0;1+v.len()*step];out[0]=1.0;for (i,b) in v.iter().enumerate(){out[(i+1)*step]=sign*b;}out};
    let ar=multiply(&polynomial(&ar,1,-1.0),&polynomial(&sar,period,-1.0)).into_iter().skip(1).map(|v|-v).collect();
    let ma=multiply(&polynomial(&ma,1,1.0),&polynomial(&sma,period,1.0)).into_iter().skip(1).collect();
    (c,ar,ma)
}
fn innovations(y:&[f64],c:f64,ar:&[f64],ma:&[f64])->(f64,Vec<f64>){
    let burn=ar.len().max(ma.len());let mut e=vec![0.0;y.len()];let mut rss=0.0;
    for t in burn..y.len(){let prediction=c+ar.iter().enumerate().map(|(j,a)|a*y[t-j-1]).sum::<f64>()+ma.iter().enumerate().map(|(j,m)|m*e[t-j-1]).sum::<f64>();e[t]=y[t]-prediction;rss+=e[t]*e[t];}
    (rss,e)
}
// Deterministic Nelder-Mead optimizer with relative objective and simplex
// diameter convergence; a failed search is reported, not treated as a fit.
fn minimize(start:Vec<f64>,objective:impl Fn(&[f64])->f64)->Option<(Vec<f64>,f64)>{
    let k=start.len();if k==0{return Some((start,objective(&[])));}
    let mut simplex=vec![(start.clone(),objective(&start))];for i in 0..k{let mut v=start.clone();v[i]+=0.15;let f=objective(&v);simplex.push((v,f));}
    for _ in 0..1800{
        simplex.sort_by(|a,b|a.1.total_cmp(&b.1));let best=&simplex[0];let spread=simplex[k].1-best.1;let diameter=simplex.iter().map(|(v,_)|v.iter().zip(&best.0).map(|(a,b)|(a-b).abs()).fold(0.0_f64,f64::max)).fold(0.0_f64,f64::max);
        if spread<=1e-11*(1.0+best.1.abs())&&diameter<1e-5{return best.1.is_finite().then(||best.clone());}
        let centroid:Vec<f64>=(0..k).map(|j|simplex[..k].iter().map(|(v,_)|v[j]).sum::<f64>()/k as f64).collect();let worst=simplex[k].0.clone();
        let trial=|factor:f64|{let v:Vec<f64>=centroid.iter().zip(&worst).map(|(c,w)|c+factor*(c-w)).collect();let f=objective(&v);(v,f)};
        let reflected=trial(1.0);
        if reflected.1<simplex[0].1{let expanded=trial(2.0);simplex[k]=if expanded.1<reflected.1{expanded}else{reflected};}
        else if reflected.1<simplex[k-1].1{simplex[k]=reflected;}
        else {let outside=reflected.1<simplex[k].1;let contracted=trial(if outside{0.5}else{-0.5});let threshold=if outside{reflected.1}else{simplex[k].1};if contracted.1<threshold{simplex[k]=contracted;}else{let best=simplex[0].0.clone();for (v,f) in simplex.iter_mut().skip(1){for (x,b) in v.iter_mut().zip(&best){*x=b+0.5*(*x-b);}*f=objective(v);}}}
    }
    None
}

pub fn estimate(name:&str,levels:&[f64],p:usize,d:usize,q:usize,constant:bool,horizon:usize,ml:bool,seasonal:Option<(usize,usize,usize,usize)>)->Result<String,String>{
    if p>3||q>3||d>2{return Err("ARIMA supports p and q from 0 to 3 and d from 0 to 2".into());}
    let season=seasonal.unwrap_or((0,0,0,0));let (sp,sd,sq,period)=season;
    if seasonal.is_some()&&(sp>2||sq>2||sd>1||!(2..=24).contains(&period)||sp+sd+sq==0){return Err("seasonal ARIMA supports P,Q=0..2, D=0..1, period=2..24 and requires a nonzero seasonal order".into());}
    if ml&&((p+sp*period).max(1)+q+sq*period>24){return Err("seasonal Gaussian likelihood supports at most 24 ARMA states".into());}
    if ml&&levels.len()>2000{return Err("ARIMA ML sample limit is 2000 observations".into());}
    if levels.len()>10000{return Err("ARIMA CSS sample limit is 10000 observations".into());}
    let mut y=levels.to_vec();let mut last=Vec::new();for _ in 0..d{last.push(*y.last().ok_or("not enough observations to difference")?);y=y.windows(2).map(|w|w[1]-w[0]).collect();}
    let mut seasonal_history=Vec::new();
    if sd==1{if y.len()<=period{return Err("not enough observations for seasonal differencing".into());}seasonal_history=y[y.len()-period..].to_vec();y=(period..y.len()).map(|t|y[t]-y[t-period]).collect();}
    let burn=(p+sp*period).max(q+sq*period);let k=p+q+sp+sq+usize::from(constant);if y.len()<=burn+k+1{return Err("not enough observations for ARIMA".into());}
    let scale=y.iter().fold(0.0_f64,|a,v|a.max(v.abs()));if !scale.is_finite()||scale==0.0{return Err("ARIMA differenced data are zero or non-finite".into());}y.iter_mut().for_each(|v|*v/=scale);
    let objective=|params:&[f64]|{if params.iter().any(|v|!v.is_finite()||v.abs()>12.0){return f64::INFINITY;}let (c,ar,ma)=seasonal_terms(params,p,q,constant,season);if ml{crate::arima_ml::filter(&y,c,&ar,&ma).map_or(f64::INFINITY,|f|y.len() as f64*(f.rss/y.len() as f64).ln()+f.log_determinant)}else{innovations(&y,c,&ar,&ma).0}};
    let mut fits=Vec::new();for seed in [0.0,0.35,-0.35]{let mut start=vec![seed;k];if constant{start[0]=y.iter().sum::<f64>()/y.len() as f64;}if let Some(fit)=minimize(start,&objective){fits.push(fit);}}
    let (params,rss)=fits.into_iter().min_by(|a,b|a.1.total_cmp(&b.1)).ok_or("ARIMA optimizer did not converge")?;let (c,ar,ma)=seasonal_terms(&params,p,q,constant,season);
    if ml{
        let filter=crate::arima_ml::filter(&y,c,&ar,&ma).ok_or("invalid ARIMA Gaussian likelihood")?;
        let n=y.len();let sigma=(filter.rss/n as f64).sqrt()*scale;
        if !sigma.is_finite()||sigma<=0.0{return Err("invalid ARIMA innovation scale".into());}
        let loglik=-0.5*(n as f64*(1.0+(2.0*std::f64::consts::PI).ln()+2.0*sigma.ln())+filter.log_determinant);
        let model=if seasonal.is_some(){format!("SARIMA({p},{d},{q})({sp},{sd},{sq})[{period}]")}else{format!("ARIMA({p},{d},{q})")};
        let mut out=format!("{model} {name}: stationary Gaussian likelihood (conditional on initial differences)\nobservations: {n}\nparameter,estimate\n");
        if constant{out.push_str(&format!("intercept,{}\n",c*scale));}
        let base=usize::from(constant)+p+q;let (_,base_ar,base_ma)=unpack(&params[..base],p,q,constant);
        for (i,v) in base_ar.iter().enumerate(){out.push_str(&format!("ar{},{}\n",i+1,v));}for (i,v) in base_ma.iter().enumerate(){out.push_str(&format!("ma{},{}\n",i+1,v));}
        for (i,v) in stationary(&params[base..base+sp]).iter().enumerate(){out.push_str(&format!("sar{},{}\n",i+1,v));}for (i,v) in stationary(&params[base+sp..]).iter().enumerate(){out.push_str(&format!("sma{},{}\n",i+1,-v));}
        let params=k+1;out.push_str(&format!("innovation_sd,{sigma}\nlog_likelihood,{loglik}\naic,{}\nbic,{}\nconvergence,converged\n\n",2.0*params as f64-2.0*loglik,params as f64*(n as f64).ln()-2.0*loglik));
        if horizon>0{out.push_str(&format!("ARIMA {name}: conditional Gaussian forecast intervals (innovation uncertainty only)\nstep,forecast,std_error,lower_95,upper_95\n"));for (i,(v,se)) in filter.forecasts(horizon,&last,&seasonal_history,scale,sigma).ok_or("invalid ARIMA ML forecast")?.into_iter().enumerate(){let delta=1.959963984540054*se;out.push_str(&format!("{},{v},{se},{},{}\n",i+1,v-delta,v+delta));}out.push('\n');}
        return Ok(out);
    }
    let (_,mut e)=innovations(&y,c,&ar,&ma);let n=y.len()-burn;let sigma=(rss/n as f64).sqrt()*scale;
    if !sigma.is_finite()||sigma<=0.0||!(rss*scale*scale).is_finite(){return Err("ARIMA innovation variance is undefined".into());}
    let model=if seasonal.is_some(){format!("SARIMA({p},{d},{q})({sp},{sd},{sq})[{period}]")}else{format!("ARIMA({p},{d},{q})")};
    let mut out=format!("{model} {name}: conditional sum of squares\nobservations: {n}\nparameter,estimate\n");if constant{out.push_str(&format!("intercept,{}\n",c*scale));}
    let base=usize::from(constant)+p+q;let (_,base_ar,base_ma)=unpack(&params[..base],p,q,constant);
    for (i,v) in base_ar.iter().enumerate(){out.push_str(&format!("ar{},{}\n",i+1,v));}for (i,v) in base_ma.iter().enumerate(){out.push_str(&format!("ma{},{}\n",i+1,v));}
    for (i,v) in stationary(&params[base..base+sp]).iter().enumerate(){out.push_str(&format!("sar{},{}\n",i+1,v));}for (i,v) in stationary(&params[base+sp..]).iter().enumerate(){out.push_str(&format!("sma{},{}\n",i+1,-v));}out.push_str(&format!("innovation_sd,{sigma}\ncss_rss,{}\nconvergence,converged\n\n",rss*scale*scale));
    if horizon>0{let mut forecasts=Vec::new();out.push_str(&format!("ARIMA {name}: recursive point forecasts\nhorizon: {horizon}\nstep,forecast\n"));for h in 1..=horizon{let t=y.len();let value=c+ar.iter().enumerate().map(|(j,a)|a*y[t-j-1]).sum::<f64>()+ma.iter().enumerate().map(|(j,m)|m*e[t-j-1]).sum::<f64>();y.push(value);e.push(0.0);let mut level=value*scale;if sd==1{level+=seasonal_history[seasonal_history.len()-period];seasonal_history.push(level);}for v in last.iter_mut().rev(){*v+=level;level=*v;}if !level.is_finite(){return Err("non-finite ARIMA forecast".into());}out.push_str(&format!("{h},{level}\n"));forecasts.push(level);}out.push('\n');
        // Future innovations propagate through ARMA and inverse differencing.
        let mut weights=vec![1.0;horizon];
        for h in 1..horizon{weights[h]=ma.get(h-1).copied().unwrap_or(0.0)+(1..=ar.len().min(h)).map(|lag|ar[lag-1]*weights[h-lag]).sum::<f64>();}
        if sd==1{for h in period..horizon{weights[h]+=weights[h-period];}}
        for _ in 0..d{for h in 1..horizon{weights[h]+=weights[h-1];}}
        let mut variance=0.0;out.push_str(&format!("ARIMA {name}: conditional Gaussian forecast intervals (innovation uncertainty only)\nstep,forecast,std_error,lower_95,upper_95\n"));
        for (h,(level,w)) in forecasts.into_iter().zip(weights).enumerate(){variance+=(sigma*w).powi(2);let se=variance.sqrt();if !se.is_finite(){return Err("non-finite ARIMA forecast interval".into());}let delta=1.959963984540054*se;out.push_str(&format!("{},{level},{se},{},{}\n",h+1,level-delta,level+delta));}
        out.push('\n');}
    Ok(out)
}
