//! Two-stage least squares using orthonormal bases, with classical and White covariance.
use crate::regression::{self, Fit, Covariance};
fn dot(a:&[f64],b:&[f64])->f64 {a.iter().zip(b).map(|(a,b)|a*b).sum()}
pub(crate) struct Qr { q:Vec<Vec<f64>>, inverse:Vec<Vec<f64>>, scales:Vec<f64> }
impl Qr {
    pub(crate) fn new(columns:&[Vec<f64>])->Result<Self,String>{
        let k=columns.len();let scales:Vec<f64>=columns.iter().map(|c|c.iter().fold(0.0_f64,|a,v|a.max(v.abs()))).collect();
        if scales.iter().any(|s|*s==0.0||!s.is_finite()){return Err("rank-deficient design".into());}
        let mut q:Vec<Vec<f64>>=columns.iter().zip(&scales).map(|(c,s)|c.iter().map(|v|v/s).collect()).collect();let mut r=vec![vec![0.0;k];k];
        for j in 0..k {
            let original=dot(&q[j],&q[j]).sqrt();
            // reorthogonalization improves rank detection for correlated columns.
            for _ in 0..2 {for i in 0..j {let v=dot(&q[i],&q[j]);r[i][j]+=v;let (head,tail)=q.split_at_mut(j);for (x,b) in tail[0].iter_mut().zip(&head[i]){*x-=v*b;}}}
            r[j][j]=dot(&q[j],&q[j]).sqrt();if r[j][j]<=1e-10*original{return Err("rank-deficient design".into());} let d=r[j][j];q[j].iter_mut().for_each(|v|*v/=d);
        }
        let mut inverse=vec![vec![0.0;k];k];for j in (0..k).rev(){inverse[j][j]=1.0/r[j][j];for c in j+1..k{inverse[j][c]=-(j+1..=c).map(|i|r[j][i]*inverse[i][c]).sum::<f64>()/r[j][j];}}
        Ok(Self{q,inverse,scales})
    }
    // Row j of the least-squares pseudoinverse in original regressor units.
    pub(crate) fn influence(&self,j:usize,t:usize)->f64{(j..self.q.len()).map(|i|self.inverse[j][i]*self.q[i][t]).sum::<f64>()/self.scales[j]}
    fn inverse_quadratic(&self,b:&[f64])->f64{
        (0..b.len()).map(|j|(0..=j).map(|i|self.inverse[i][j]*b[i]/self.scales[i]).sum::<f64>().powi(2)).sum()
    }
    fn project(&self,v:&[f64])->Vec<f64>{let w:Vec<f64>=self.q.iter().map(|q|dot(q,v)).collect();(0..v.len()).map(|t|self.q.iter().zip(&w).map(|(q,w)|q[t]*w).sum()).collect()}
    pub(crate) fn solve(&self,y:&[f64])->Vec<f64>{let w:Vec<f64>=self.q.iter().map(|q|dot(q,y)).collect();self.inverse.iter().zip(&self.scales).map(|(r,s)|dot(r,&w)/s).collect()}
}

pub fn fit(y:&[f64],x:&[Vec<f64>],z:&[Vec<f64>],cov:Covariance)->Result<(Fit,Option<f64>),String>{
    let (n,k,l)=(y.len(),x.len(),z.len());if k==0||l<k||n<=l||n<=k{return Err("insufficient instruments or observations".into());}
    if x.iter().chain(z).any(|c|c.len()!=n)||y.iter().chain(x.iter().chain(z).flatten()).any(|v|!v.is_finite()){return Err("invalid TSLS data".into());}
    let scale=y.iter().fold(0.0_f64,|a,v|a.max(v.abs()));let scale=if scale==0.0{1.0}else{scale};let yn:Vec<f64>=y.iter().map(|v|v/scale).collect();
    let xscales:Vec<f64>=x.iter().map(|c|c.iter().fold(0.0_f64,|a,v|a.max(v.abs()))).collect();if xscales.contains(&0.0){return Err("rank-deficient regressors".into());}
    let xn:Vec<Vec<f64>>=x.iter().zip(&xscales).map(|(c,s)|c.iter().map(|v|v/s).collect()).collect();
    let zqr=Qr::new(z).map_err(|_|"rank-deficient instruments")?;
    let xhat:Vec<Vec<f64>>=xn.iter().map(|v|zqr.project(v)).collect();
    if xhat.iter().any(|c|dot(c,c).sqrt()<1e-10){return Err("unidentified projected regressors".into());}
    let projected=Qr::new(&xhat).map_err(|_|"unidentified or collinear projected regressors")?;let b=projected.solve(&yn);
    let residual:Vec<f64>=(0..n).map(|t|yn[t]-xn.iter().zip(&b).map(|(c,b)|c[t]*b).sum::<f64>()).collect();
    let rss=dot(&residual,&residual);let sigma=(rss/(n-k) as f64).sqrt();let mean=yn.iter().sum::<f64>()/n as f64;let tss=yn.iter().map(|v|(v-mean).powi(2)).sum::<f64>();
    let coefficients:Vec<f64>=b.iter().zip(&xscales).map(|(b,s)|b*scale/s).collect();
    let std_errors:Vec<f64>=match cov {
        Covariance::Ordinary=>projected.inverse.iter().zip(&projected.scales).zip(&xscales).map(|((r,p),s)|sigma*dot(r,r).sqrt()/p*scale/s).collect(),
        Covariance::White{df}=>{let factor=if df{n as f64/(n-k) as f64}else{1.0};(0..k).map(|j|{let variance=(0..n).map(|t|{let influence=residual[t]*(j..k).map(|i|projected.inverse[j][i]*projected.q[i][t]).sum::<f64>();influence*influence}).sum::<f64>();(variance*factor).sqrt()*scale/(projected.scales[j]*xscales[j])}).collect()},
        _=>return Err("TSLS supports ordinary or White covariance".into()),
    };
    if coefficients.iter().chain(&std_errors).any(|v|!v.is_finite())||!(sigma*scale).is_finite(){return Err("non-finite TSLS fit".into());}
    let sargan=if l>k&&rss>0.0&&matches!(cov,Covariance::Ordinary){let residual_projection=zqr.project(&residual);Some(n as f64*dot(&residual_projection,&residual_projection)/rss)}else{None};
    Ok((Fit{coefficients,std_errors,r_squared:if tss>0.0{1.0-rss/tss}else{f64::NAN},se_regression:sigma*scale},sargan))
}


// Excluded-instrument tests are classical first-stage F tests, not a
// joint weak-identification test or heteroskedasticity-robust diagnostic.
pub fn first_stages(x:&[Vec<f64>],z:&[Vec<f64>],regressors:&[String],instruments:&[String])->Result<String,String>{
    let included:Vec<Vec<f64>>=instruments.iter().zip(z).filter(|(name,_)|regressors.contains(name)).map(|(_,c)|c.clone()).collect();
    let n=x[0].len();let l=z.len();let excluded=l-included.len();
    let mut out=String::from("\nTSLS classical first-stage diagnostics\nfirst_stage,excluded_instruments,partial_r_squared,f_statistic,df_num,df_den,p_value\n");
    if excluded==0{return Ok(String::new());}
    for (name,y) in regressors.iter().zip(x){
        if instruments.contains(name){continue;}
        let full=regression::fit(y,z)?;let rss=full.se_regression.powi(2)*(n-l) as f64;
        let restricted=if included.is_empty(){dot(y,y)}else{let fit=regression::fit(y,&included)?;fit.se_regression.powi(2)*(n-included.len()) as f64};
        if restricted<=0.0||rss<=0.0||!restricted.is_finite()||!rss.is_finite(){out.push_str(&format!("{name},{excluded},NA,NA,{excluded},{},NA\n",n-l));continue;}
        let gain=(restricted-rss).max(0.0);let f=gain/excluded as f64/(rss/(n-l) as f64);
        out.push_str(&format!("{name},{excluded},{},{f},{excluded},{},{}\n",gain/restricted,n-l,crate::distributions::f_tail(f,excluded,n-l)));
    }
    Ok(out)
}


// Joint heteroskedasticity-robust Wald test of the selected coefficients
// in an OLS regression. Compute covariance from influence vectors by QR.
fn robust_wald(y:&[f64],z:&[Vec<f64>],excluded:&[usize],df:bool)->Result<f64,String>{
    let n=y.len();let k=z.len();if n<=k||excluded.is_empty(){return Err("invalid Wald test degrees of freedom".into());}
    let qr=Qr::new(z)?;let b=qr.solve(y);
    let residuals:Vec<f64>=(0..n).map(|t|y[t]-z.iter().zip(&b).map(|(c,b)|c[t]*b).sum::<f64>()).collect();
    let influences:Vec<Vec<f64>>=excluded.iter().map(|&j|(0..n).map(|t|qr.influence(j,t)*residuals[t]).collect()).collect();
    let covariance=Qr::new(&influences).map_err(|_|"singular robust Wald covariance")?;
    let coefficients:Vec<f64>=excluded.iter().map(|&j|b[j]).collect();
    let w=covariance.inverse_quadratic(&coefficients)*if df{(n-k) as f64/n as f64}else{1.0};
    if w.is_finite(){Ok(w)}else{Err("non-finite robust Wald statistic".into())}
}
pub fn robust_first_stages(x:&[Vec<f64>],z:&[Vec<f64>],regressors:&[String],instruments:&[String])->String{
    let excluded:Vec<usize>=instruments.iter().enumerate().filter(|(_,s)|!regressors.contains(s)).map(|(i,_)|i).collect();
    if excluded.is_empty(){return String::new();}
    let mut out=String::from("\nTSLS heteroskedasticity-robust first-stage exclusion tests (not KP rank tests)\nfirst_stage,excluded_instruments,robust_wald_chi2,robust_f,df_num,df_den,p_value_f\n");
    let n=x[0].len();let l=z.len();let q=excluded.len();
    for (name,y) in regressors.iter().zip(x){if instruments.contains(name){continue;}
        if let Ok(w)=robust_wald(y,z,&excluded,true){let f=w/q as f64;out.push_str(&format!("{name},{q},{w},{f},{q},{},{}\n",n-l,crate::distributions::f_tail(f,q,n-l)));}
        else {out.push_str(&format!("{name},{q},NA,NA,{q},{},NA\n",n-l));}
    }
    // Montiel Olea-Pflueger effective F (HC0), one endogenous regressor.
    let endogenous:Vec<usize>=regressors.iter().enumerate().filter(|(_,s)|!instruments.contains(s)).map(|(i,_)|i).collect();
    if endogenous.len()==1{
        let included:Vec<Vec<f64>>=instruments.iter().zip(z).filter(|(s,_)|regressors.contains(s)).map(|(_,v)|v.clone()).collect();
        if let Ok(value)=effective_f(&x[endogenous[0]],z,&excluded,&included){
            out.push_str(&format!("\nMontiel Olea-Pflueger effective F (HC0; no critical values)\nstatistic,value\neffective_f,{value}\n"));
        }
    }
    out
}
// Residualize excluded instruments on included exogenous variables. Using
// their orthonormal basis Q, numerator x'QQ'x and denominator tr(Q'diag(e²)Q).
fn effective_f(y:&[f64],z:&[Vec<f64>],excluded:&[usize],included:&[Vec<f64>])->Result<f64,String>{
    let ex=if included.is_empty(){None}else{Some(Qr::new(included)?)};
    let residualize=|v:&[f64]|if let Some(q)=&ex{v.iter().zip(q.project(v)).map(|(a,b)|a-b).collect::<Vec<_>>()}else{v.to_vec()};
    let x=residualize(y);let columns:Vec<Vec<f64>>=excluded.iter().map(|&i|residualize(&z[i])).collect();let q=Qr::new(&columns)?;
    let fitted=q.project(&x);let numerator=dot(&fitted,&fitted);
    let denominator=(0..x.len()).map(|i|(x[i]-fitted[i]).powi(2)*q.q.iter().map(|c|c[i]*c[i]).sum::<f64>()).sum::<f64>();
    if denominator<=0.0||!denominator.is_finite()||!numerator.is_finite(){return Err("effective F is undefined".into());}Ok(numerator/denominator)
}
// Anderson-Rubin test of one hypothesized endogenous coefficient. Unlike
// the 2SLS Wald test, validity does not require strong first-stage instruments.
pub fn anderson_rubin(y:&[f64],x:&[Vec<f64>],z:&[Vec<f64>],regressors:&[String],instruments:&[String],null:&[f64])->Result<String,String>{
    let endogenous:Vec<usize>=regressors.iter().enumerate().filter(|(_,s)|!instruments.contains(s)).map(|(i,_)|i).collect();
    if endogenous.is_empty()||endogenous.len()!=null.len(){return Err("Anderson-Rubin requires one hypothesized coefficient per endogenous regressor, in structural order; list all exogenous regressors as instruments".into());}
    let excluded:Vec<usize>=instruments.iter().enumerate().filter(|(_,s)|!regressors.contains(s)).map(|(i,_)|i).collect();
    let adjusted:Vec<f64>=y.iter().enumerate().map(|(i,y)|y-endogenous.iter().zip(null).map(|(&j,b)|x[j][i]*b).sum::<f64>()).collect();
    if null.iter().any(|v|!v.is_finite())||adjusted.iter().any(|v|!v.is_finite()){return Err("invalid Anderson-Rubin null".into());}
    let w=robust_wald(&adjusted,z,&excluded,false)?;let df=excluded.len();
    let hypothesis=endogenous.iter().zip(null).map(|(&j,b)|format!("{} = {b}",regressors[j])).collect::<Vec<_>>().join("; ");
    Ok(format!("Anderson-Rubin HC0 test: {hypothesis}\nobservations: {}\nstatistic,value\nwald_chi2,{w}\ndf,{df}\np_value,{}\n\n",y.len(),crate::distributions::chi_square_tail(w,df)))
}

// Heteroskedasticity-robust reduced-form minimum-distance rank test for
// exactly two endogenous regressors. Under rank one, the unidentified
// direction lies on a circle; minimizing its Wald criterion removes one
// nuisance parameter. This is a rank test, not a weak-IV bias test or a
// claim of numerical Kleibergen-Paap parity.
pub fn rank_two(x:&[Vec<f64>],z:&[Vec<f64>],regressors:&[String],instruments:&[String])->Result<String,String>{
    let end:Vec<usize>=regressors.iter().enumerate().filter(|(_,s)|!instruments.contains(s)).map(|(i,_)|i).collect();
    let excluded:Vec<usize>=instruments.iter().enumerate().filter(|(_,s)|!regressors.contains(s)).map(|(i,_)|i).collect();
    let q=excluded.len();let n=x[0].len();if end.len()!=2||!(2..=32).contains(&q)||n<=z.len(){return Err("IV rank test requires two endogenous regressors, 2..32 excluded instruments, and residual degrees of freedom".into());}
    let qr=Qr::new(z)?;let beta:Vec<Vec<f64>>=end.iter().map(|&j|qr.solve(&x[j])).collect();
    let errors:Vec<Vec<f64>>=end.iter().zip(&beta).map(|(&j,b)|(0..n).map(|i|x[j][i]-z.iter().zip(b).map(|(v,b)|v[i]*b).sum::<f64>()).collect()).collect();
    let influence:Vec<Vec<f64>>=excluded.iter().map(|&j|(0..n).map(|i|qr.influence(j,i)).collect()).collect();
    let (mut v1,mut v2,mut v12)=(vec![vec![0.0;q];q],vec![vec![0.0;q];q],vec![vec![0.0;q];q]);
    for i in 0..q{for j in 0..=i{for t in 0..n{let a=influence[i][t]*influence[j][t];v1[i][j]+=a*errors[0][t].powi(2);v2[i][j]+=a*errors[1][t].powi(2);v12[i][j]+=a*errors[0][t]*errors[1][t];}
        v1[j][i]=v1[i][j];v2[j][i]=v2[i][j];v12[j][i]=v12[i][j];}}
    let objective=|angle:f64|->f64{
        let (s,c)=angle.sin_cos();
        let b:Vec<f64>=excluded.iter().map(|&j|c*beta[0][j]+s*beta[1][j]).collect();
        let v:Vec<Vec<f64>>=(0..q).map(|i|(0..q).map(|j|c*c*v1[i][j]+s*s*v2[i][j]+2.0*c*s*v12[i][j]).collect()).collect();
        match crate::gmm::inverse_spd(&v){Ok(inv)=>{let w:Vec<f64>=inv.iter().map(|r|dot(r,&b)).collect();dot(&b,&w).max(0.0)},Err(_)=>f64::INFINITY}
    };
    let grid=720;let step=std::f64::consts::PI/grid as f64;
    let values:Vec<f64>=(0..grid).map(|i|objective(i as f64*step)).collect();
    if values.iter().any(|v|!v.is_finite()){return Err("singular covariance along a rank-test direction".into());}
    let mut best=values.iter().copied().fold(f64::INFINITY,f64::min);
    // Refine every bracketed local minimum (period pi, sign immaterial).
    for i in 0..grid{if values[i]<=values[(i+grid-1)%grid]&&values[i]<=values[(i+1)%grid]{
        let mut a=(i as f64-1.0)*step;let mut b=(i as f64+1.0)*step;
        for _ in 0..60{let c=a+(b-a)/3.0;let d=b-(b-a)/3.0;if objective(c)<=objective(d){b=d;}else{a=c;}}
        best=best.min(objective((a+b)/2.0));
    }}
    let df=q-1;
    Ok(format!("Robust reduced-form rank test (two endogenous; regular rank-one null)\nobservations: {n}\nstatistic,value\nrank_minimum_distance,{best}\ndf,{df}\np_value,{}\n\n",crate::distributions::chi_square_tail(best,df)))
}
