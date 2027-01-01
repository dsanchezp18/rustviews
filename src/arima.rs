//! Fixed-order nonseasonal ARIMA via conditional sum of squares (CSS).
//! No exact maximum likelihood, seasonal terms, or parameter covariance.
fn stationary(parameters:&[f64])->Vec<f64>{
    let mut coefficients:Vec<f64>=Vec::new();
    for &v in parameters {let reflection=0.999*v.tanh();let old=coefficients.clone();let k=old.len();coefficients=(0..k).map(|j|old[j]-reflection*old[k-1-j]).collect();coefficients.push(reflection);}
    coefficients
}
fn unpack(params:&[f64],p:usize,q:usize,constant:bool)->(f64,Vec<f64>,Vec<f64>){
    let offset=usize::from(constant);let c=if constant{params[0]}else{0.0};let ar=stationary(&params[offset..offset+p]);let ma=stationary(&params[offset+p..offset+p+q]).into_iter().map(|v|-v).collect();(c,ar,ma)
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

pub fn estimate(name:&str,levels:&[f64],p:usize,d:usize,q:usize,constant:bool,horizon:usize)->Result<String,String>{
    if p>3||q>3||d>2{return Err("ARIMA supports p and q from 0 to 3 and d from 0 to 2".into());}
    if levels.len()>10000{return Err("ARIMA CSS sample limit is 10000 observations".into());}
    let mut y=levels.to_vec();let mut last=Vec::new();for _ in 0..d{last.push(*y.last().ok_or("not enough observations to difference")?);y=y.windows(2).map(|w|w[1]-w[0]).collect();}
    let burn=p.max(q);let k=p+q+usize::from(constant);if y.len()<=burn+k+1{return Err("not enough observations for ARIMA".into());}
    let scale=y.iter().fold(0.0_f64,|a,v|a.max(v.abs()));if !scale.is_finite()||scale==0.0{return Err("ARIMA differenced data are zero or non-finite".into());}y.iter_mut().for_each(|v|*v/=scale);
    let objective=|params:&[f64]|{if params.iter().any(|v|!v.is_finite()||v.abs()>12.0){return f64::INFINITY;}let (c,ar,ma)=unpack(params,p,q,constant);innovations(&y,c,&ar,&ma).0};
    let mut fits=Vec::new();for seed in [0.0,0.35,-0.35]{let mut start=vec![seed;k];if constant{start[0]=y.iter().sum::<f64>()/y.len() as f64;}if let Some(fit)=minimize(start,&objective){fits.push(fit);}}
    let (params,rss)=fits.into_iter().min_by(|a,b|a.1.total_cmp(&b.1)).ok_or("ARIMA CSS optimizer did not converge")?;let (c,ar,ma)=unpack(&params,p,q,constant);let (_,mut e)=innovations(&y,c,&ar,&ma);let n=y.len()-burn;let sigma=(rss/n as f64).sqrt()*scale;
    if !sigma.is_finite()||sigma<=0.0||!(rss*scale*scale).is_finite(){return Err("ARIMA innovation variance is undefined".into());}
    let mut out=format!("ARIMA({p},{d},{q}) {name}: conditional sum of squares\nobservations: {n}\nparameter,estimate\n");if constant{out.push_str(&format!("intercept,{}\n",c*scale));}for (i,v) in ar.iter().enumerate(){out.push_str(&format!("ar{},{}\n",i+1,v));}for (i,v) in ma.iter().enumerate(){out.push_str(&format!("ma{},{}\n",i+1,v));}out.push_str(&format!("innovation_sd,{sigma}\ncss_rss,{}\nconvergence,converged\n\n",rss*scale*scale));
    if horizon>0{out.push_str(&format!("ARIMA {name}: recursive point forecasts\nhorizon: {horizon}\nstep,forecast\n"));for h in 1..=horizon{let t=y.len();let value=c+ar.iter().enumerate().map(|(j,a)|a*y[t-j-1]).sum::<f64>()+ma.iter().enumerate().map(|(j,m)|m*e[t-j-1]).sum::<f64>();y.push(value);e.push(0.0);let mut level=value*scale;for v in last.iter_mut().rev(){*v+=level;level=*v;}if !level.is_finite(){return Err("non-finite ARIMA forecast".into());}out.push_str(&format!("{h},{level}\n"));}out.push('\n');}
    Ok(out)
}
