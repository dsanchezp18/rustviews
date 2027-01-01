//! Classical homoskedastic two-stage least squares using orthonormal bases.
use crate::regression::Fit;
fn dot(a:&[f64],b:&[f64])->f64 {a.iter().zip(b).map(|(a,b)|a*b).sum()}
struct Qr { q:Vec<Vec<f64>>, inverse:Vec<Vec<f64>>, scales:Vec<f64> }
impl Qr {
    fn new(columns:&[Vec<f64>])->Result<Self,String>{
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
    fn project(&self,v:&[f64])->Vec<f64>{let w:Vec<f64>=self.q.iter().map(|q|dot(q,v)).collect();(0..v.len()).map(|t|self.q.iter().zip(&w).map(|(q,w)|q[t]*w).sum()).collect()}
    fn solve(&self,y:&[f64])->Vec<f64>{let w:Vec<f64>=self.q.iter().map(|q|dot(q,y)).collect();self.inverse.iter().zip(&self.scales).map(|(r,s)|dot(r,&w)/s).collect()}
}

pub fn fit(y:&[f64],x:&[Vec<f64>],z:&[Vec<f64>])->Result<Fit,String>{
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
    let std_errors:Vec<f64>=projected.inverse.iter().zip(&projected.scales).zip(&xscales).map(|((r,p),s)|sigma*dot(r,r).sqrt()/p*scale/s).collect();
    if coefficients.iter().chain(&std_errors).any(|v|!v.is_finite())||!(sigma*scale).is_finite(){return Err("non-finite TSLS fit".into());}
    Ok(Fit{coefficients,std_errors,r_squared:if tss>0.0{1.0-rss/tss}else{f64::NAN},se_regression:sigma*scale})
}
