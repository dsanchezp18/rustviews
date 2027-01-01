//! Numeric-ID panel estimators, with one-way unit-clustered inference.
use std::collections::HashMap;
use crate::{instrumental::Qr,regression,distributions};

fn groups(ids:&[f64])->(Vec<usize>,Vec<Vec<usize>>){
    let mut lookup=HashMap::new();let mut indices=Vec::new();let mut rows:Vec<Vec<usize>>=Vec::new();
    for (t,&v) in ids.iter().enumerate(){let key=if v==0.0{0}else{v.to_bits()};let index=*lookup.entry(key).or_insert_with(||{rows.push(Vec::new());rows.len()-1});indices.push(index);rows[index].push(t);}
    (indices,rows)
}
fn dot(a:&[f64],b:&[f64])->f64{a.iter().zip(b).map(|(a,b)|a*b).sum()}
fn means(values:&[f64],groups:&[Vec<usize>])->Vec<f64>{groups.iter().map(|g|g.iter().map(|&i|values[i]).sum::<f64>()/g.len() as f64).collect()}
fn demean(values:&mut [f64],groups:&[Vec<usize>])->f64{
    let averages=means(values,groups);let mut largest=0.0_f64;
    for (group,mean) in groups.iter().zip(averages){largest=largest.max(mean.abs());for &i in group{values[i]-=mean;}}
    largest
}
fn absorb(values:&mut [f64],units:&[Vec<usize>],times:Option<&[Vec<usize>]>)->Result<(),String>{
    if let Some(times)=times{for _ in 0..10000{let a=demean(values,units);let b=demean(values,times);if a.max(b)<1e-12{return Ok(());}}return Err("two-way fixed-effect projection did not converge".into());}
    demean(values,units);Ok(())
}
fn root(parent:&mut[usize],mut i:usize)->usize{while parent[i]!=i{parent[i]=parent[parent[i]];i=parent[i];}i}
fn absorbed_rank(units:&[usize],times:&[usize],g:usize,t:usize)->usize{
    let mut parent:Vec<usize>=(0..g+t).collect();
    for (&u,&v) in units.iter().zip(times){let a=root(&mut parent,u);let b=root(&mut parent,g+v);parent[a]=b;}
    let connected=(0..g+t).filter(|&i|root(&mut parent,i)==i).count();g+t-connected
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Cluster{ None,Unit,Period,Both }
pub fn estimate(method:&str,cluster:Cluster,terms:&[String],y:&[f64],x:&[Vec<f64>],ids:&[f64],time:Option<&[f64]>)->Result<String,String>{
    let n=y.len();let k=x.len();if k==0||n<=k||ids.len()!=n||x.iter().any(|c|c.len()!=n)||time.is_some_and(|v|v.len()!=n){return Err("insufficient or inconsistent panel observations".into());}
    let (unit_index,units)=groups(ids);let g=units.len();if g<2{return Err("panel regression requires at least two units".into());}
    let time_groups=time.map(groups);if let Some((indices,_))=&time_groups{let mut seen=std::collections::HashSet::new();for (&i,&t) in unit_index.iter().zip(indices){if !seen.insert((i,t)){return Err("duplicate unit-time observations".into());}}}
    let scale=|v:&[f64]|{let s=v.iter().map(|v|v.abs()).fold(0.0_f64,f64::max);if s==0.0{1.0}else{s}};
    let ys=scale(y);let xs:Vec<f64>=x.iter().map(|v|scale(v)).collect();let mut yn:Vec<f64>=y.iter().map(|v|v/ys).collect();let mut xn:Vec<Vec<f64>>=x.iter().zip(&xs).map(|(v,s)|v.iter().map(|v|v/s).collect()).collect();
    if matches!(cluster,Cluster::Period|Cluster::Both)&&time_groups.as_ref().is_none_or(|(_,t)|t.len()<2){return Err("period or two-way clustering requires at least two time periods".into());}
    let mut absorbed=0;let mut variance_components=None;
    match method{
        "fe"=>{
            if terms.iter().any(|v|v=="c"){return Err("fixed effects absorb the intercept; omit c".into());}
            absorbed=g;
            let times=time_groups.as_ref().map(|(_,rows)|rows.as_slice());
            if let Some((indices,rows))=&time_groups{absorbed=absorbed_rank(&unit_index,indices,g,rows.len());}
            absorb(&mut yn,&units,times)?;for (v,original) in xn.iter_mut().zip(x){absorb(v,&units,times)?;if dot(v,v).sqrt()<1e-10*original.iter().map(|v|v/scale(original)).map(|v|v*v).sum::<f64>().sqrt(){return Err("regressor absorbed by fixed effects".into());}}
        }
        "pooled"=>{},
        "re"=>{
            // Balanced Swamy-Arora variance components. The within model
            // estimates idiosyncratic variance and the between regression
            // estimates variance of group means. Truncate negative components.
            if !terms.iter().any(|v|v=="c"){return Err("random effects requires a constant c".into());}
            let (_,times)=time_groups.as_ref().ok_or("random effects requires a time identifier and balanced panel")?;
            let t=times.len();if t<2||units.iter().any(|u|u.len()!=t){return Err("random effects requires a balanced rectangular panel".into());}
            let mut within_y=yn.clone();demean(&mut within_y,&units);let mut within_x=Vec::new();
            for (v,s) in xn.iter().zip(terms){if s=="c"{continue;}let mut w=v.clone();demean(&mut w,&units);if dot(&w,&w).sqrt()>1e-10*dot(v,v).sqrt(){within_x.push(w);}}
            if n<=g+within_x.len()||g<=k{return Err("insufficient observations for random-effects variance components".into());}
            let ve=if within_x.is_empty(){dot(&within_y,&within_y)/(n-g) as f64}else{let fit=regression::fit(&within_y,&within_x)?;fit.se_regression.powi(2)*(n-within_x.len()) as f64/(n-g-within_x.len()) as f64};
            if ve<=0.0||!ve.is_finite(){return Err("random-effects idiosyncratic variance is undefined".into());}
            let between_y=means(&yn,&units);let between_x:Vec<Vec<f64>>=xn.iter().map(|v|means(v,&units)).collect();
            let vb=regression::fit(&between_y,&between_x)?.se_regression.powi(2);
            let vu=(vb-ve/t as f64).max(0.0);let theta=1.0-(ve/(ve+t as f64*vu)).sqrt();
            for v in std::iter::once(&mut yn).chain(xn.iter_mut()){let avg=means(v,&units);for (i,value) in v.iter_mut().enumerate(){*value-=theta*avg[unit_index[i]];}}
            variance_components=Some((ve*ys*ys,vu*ys*ys,theta));
        }
        _=>return Err("unsupported panel estimator".into())
    }
    if n<=absorbed+k{return Err("insufficient residual degrees of freedom after absorbing fixed effects".into());}
    let df=n-absorbed-k;let qr=Qr::new(&xn)?;let b=qr.solve(&yn);
    let e:Vec<f64>=(0..n).map(|i|yn[i]-xn.iter().zip(&b).map(|(c,b)|c[i]*b).sum::<f64>()).collect();
    let rss=dot(&e,&e);let sigma=(rss/df as f64).sqrt();
    let mean=yn.iter().sum::<f64>()/n as f64;let tss=if method=="fe"{dot(&yn,&yn)}else{yn.iter().map(|v|(v-mean).powi(2)).sum()};
    let correction=|count:usize|count as f64/(count-1) as f64*(n-1) as f64/df as f64;
    let time_count=time_groups.as_ref().map_or(0,|(_,v)|v.len());
    let title=match method{"fe" if time.is_some()=>"two-way fixed effects","fe"=>"unit fixed effects","re"=>"balanced random effects (Swamy-Arora GLS)",_=>"pooled OLS"};
    let mut out=format!("Panel {title}{}\nobservations: {n}; units: {g}; residual df: {df}\nvariable,coefficient,std_error,t_statistic,p_value\n",match cluster{Cluster::None=>"",Cluster::Unit=>" (unit-cluster CR1)",Cluster::Period=>" (period-cluster CR1)",Cluster::Both=>" (two-way cluster CR1)"});
    let inference_df=match cluster{Cluster::None=>df,Cluster::Unit=>g-1,Cluster::Period=>time_count-1,Cluster::Both=>g.min(time_count)-1};
    for j in 0..k{
        let score:Vec<f64>=(0..n).map(|t|qr.influence(j,t)*e[t]).collect();
        let cluster_variance=|groups:&[Vec<usize>]|correction(groups.len())*groups.iter().map(|rows|rows.iter().map(|&t|score[t]).sum::<f64>().powi(2)).sum::<f64>();
        let variance=match cluster{Cluster::None=>sigma*sigma*(0..n).map(|t|qr.influence(j,t).powi(2)).sum::<f64>(),
            Cluster::Unit=>cluster_variance(&units),Cluster::Period=>cluster_variance(&time_groups.as_ref().unwrap().1),
            Cluster::Both=>cluster_variance(&units)+cluster_variance(&time_groups.as_ref().unwrap().1)-correction(n)*dot(&score,&score)};
        if variance<0.0{return Err("negative two-way cluster variance; covariance is not positive semidefinite for this coefficient".into());}
        let coefficient=b[j]*ys/xs[j];let se=variance.sqrt()*ys/xs[j];let t=coefficient/se;
        if !coefficient.is_finite()||!se.is_finite(){return Err("non-finite panel estimates".into());}
        out.push_str(&format!("{},{coefficient},{se},{t},{}\n",terms[j],distributions::f_tail(t*t,1,inference_df)));
    }
    out.push_str(&format!("\nPanel diagnostics\nstatistic,value\nr_squared_transformed,{}\nse_regression_transformed,{}\nabsorbed_rank,{absorbed}\ninference_df,{inference_df}\n",if tss>0.0{1.0-rss/tss}else{f64::NAN},sigma*ys));
    if let Some((ve,vu,theta))=variance_components{out.push_str(&format!("variance_idiosyncratic,{ve}\nvariance_unit,{vu}\ntheta,{theta}\n"));}
    out.push('\n');Ok(out)
}
