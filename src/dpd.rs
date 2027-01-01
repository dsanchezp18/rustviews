//! Collapsed Arellano-Bond-style difference GMM for AR(1) dynamic panels.
use std::collections::{BTreeMap,BTreeSet};
use crate::{gmm,distributions};

pub fn estimate(y:&[f64],controls:&[Vec<f64>],names:&[String],ids:&[f64],periods:&[f64],sample:&[bool],lo:usize,hi:usize,steps:usize)->Result<String,String>{
    if !(2..=10).contains(&lo)||hi<lo||hi>10||!(1..=2).contains(&steps){return Err("DPD lag instruments require 2 <= min <= max <= 10, steps 1 or 2".into());}
    let mut units:BTreeMap<u64,BTreeMap<i64,usize>>=BTreeMap::new();
    for i in 0..ids.len(){let id=ids[i];let time=periods[i];if !id.is_finite()||!time.is_finite()||time.fract()!=0.0||time.abs()>9_007_199_254_740_991.0{return Err("DPD requires finite numeric IDs and exact integer periods".into());}
        let key=if id==0.0{0}else{id.to_bits()};if units.entry(key).or_default().insert(time as i64,i).is_some(){return Err("duplicate DPD unit-time observation".into());}}
    let mut dy=Vec::new();let mut x=vec![Vec::new();1+controls.len()];let mut z=vec![Vec::new();hi-lo+1+controls.len()];let mut groups=Vec::new();let mut times=Vec::new();
    for rows in units.values(){let mut group=Vec::new();
        for (&t,&i) in rows{
            if !sample[i]{continue;}
            let (Some(&i1),Some(&i2))=(rows.get(&(t-1)),rows.get(&(t-2))) else{continue;};
            if ![y[i],y[i1],y[i2]].iter().all(|v|v.is_finite())||controls.iter().any(|c|!c[i].is_finite()||!c[i1].is_finite()){continue;}
            let lag_values:Vec<Option<f64>>=(lo..=hi).map(|l|rows.get(&(t-l as i64)).map(|&r|y[r]).filter(|v|v.is_finite())).collect();
            if lag_values.iter().all(Option::is_none){continue;}
            group.push(dy.len());times.push(t);dy.push(y[i]-y[i1]);x[0].push(y[i1]-y[i2]);
            for (j,v) in lag_values.iter().enumerate(){z[j].push(v.unwrap_or(0.0));}
            for (j,c) in controls.iter().enumerate(){let d=c[i]-c[i1];x[j+1].push(d);z[hi-lo+1+j].push(d);}
        }
        if !group.is_empty(){groups.push(group);}
    }
    // Drop structurally unavailable lag columns, but reject numerical collinearity.
    z.retain(|col|col.iter().any(|v|*v!=0.0));
    let fit=gmm::fit(&dy,&x,&z,&groups,Some(&times),steps)?;
    let n=dy.len();let k=x.len();let l=z.len();
    let mut out=format!("Dynamic panel difference GMM: {steps}-step, collapsed instruments, robust asymptotic covariance (no Windmeijer correction)\nobservations: {n}; units: {}; instruments: {l}\nvariable,coefficient,std_error,z_statistic,p_value\n",groups.len());
    let mut terms=vec![format!("{}(-1)",names[0])];terms.extend_from_slice(&names[1..]);
    for (j,name) in terms.iter().enumerate(){let t=fit.b[j]/fit.se[j];out.push_str(&format!("{name},{},{},{t},{}\n",fit.b[j],fit.se[j],distributions::chi_square_tail(t*t,1)));}
    if let Some(j)=fit.j{let df=l-k;out.push_str(&format!("\nDPD overidentification\nstatistic,value\nhansen_j,{j}\nhansen_df,{df}\nhansen_p_value,{}\n",distributions::chi_square_tail(j,df)));}
    // Serial-correlation moment test: include parameter estimation influence
    // and independent unit clusters. This is not claimed as Stata xtabond2 m-test parity.
    out.push_str("\nDPD residual serial-correlation moment tests (cluster delta method)\norder,pairs,z_statistic,p_value\n");
    for lag in 1..=2{
        let mut moments=vec![0.0;groups.len()];let mut deriv=vec![0.0;k];let mut pairs=0;let mut contributing=BTreeSet::new();
        for (g,rows) in groups.iter().enumerate(){let map:BTreeMap<i64,usize>=rows.iter().map(|&i|(times[i],i)).collect();
            for &i in rows{if let Some(&j)=map.get(&(times[i]-lag)){pairs+=1;contributing.insert(g);moments[g]+=fit.residual[i]*fit.residual[j];
                for a in 0..k{deriv[a]-=x[a][i]*fit.residual[j]+x[a][j]*fit.residual[i];}
            }}
        }
        let total=moments.iter().sum::<f64>();let var=moments.iter().zip(&fit.influence).map(|(m,inf)|(m+deriv.iter().zip(inf).map(|(a,b)|a*b).sum::<f64>()).powi(2)).sum::<f64>();
        if contributing.len()<2||var<=0.0||!var.is_finite(){out.push_str(&format!("{lag},{pairs},NA,NA\n"));}else{let stat=total/var.sqrt();out.push_str(&format!("{lag},{pairs},{stat},{}\n",distributions::chi_square_tail(stat*stat,1)));}
    }
    out.push('\n');Ok(out)
}
