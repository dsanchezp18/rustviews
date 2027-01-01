//! Concentrated Gaussian likelihood of the stationary differenced ARMA
//! process. Integration is conditional on observed initial levels, not diffuse.
type Matrix=Vec<Vec<f64>>;
fn zeros(n:usize)->Matrix{vec![vec![0.0;n];n]}
fn mv(a:&Matrix,x:&[f64])->Vec<f64>{a.iter().map(|r|r.iter().zip(x).map(|(v,w)|v*w).sum()).collect()}
fn mul(a:&Matrix,b:&Matrix)->Matrix{let n=a.len();let mut c=zeros(n);for i in 0..n{for k in 0..n{if a[i][k]!=0.0{for j in 0..n{c[i][j]+=a[i][k]*b[k][j];}}}}c}
fn propagate(a:&Matrix,p:&Matrix)->Matrix{let ap=mul(a,p);let n=a.len();let mut c=zeros(n);for i in 0..n{for j in 0..=i{let v=ap[i].iter().zip(&a[j]).filter(|(_,y)|**y!=0.0).map(|(x,y)|x*y).sum();c[i][j]=v;c[j][i]=v;}}c}
fn add(a:&mut Matrix,b:&Matrix){for (r,s) in a.iter_mut().zip(b){for (x,y) in r.iter_mut().zip(s){*x+=y;}}}
fn outer(x:&[f64])->Matrix{x.iter().map(|a|x.iter().map(|b|a*b).collect()).collect()}
fn transition(ar:&[f64],ma:&[f64])->(Matrix,Vec<f64>){
    let p=ar.len().max(1);let q=ma.len();let n=p+q;let mut a=zeros(n);let mut r=vec![0.0;n];
    a[0][..ar.len()].copy_from_slice(ar);a[0][p..].copy_from_slice(ma);r[0]=1.0;
    for i in 1..p{a[i][i-1]=1.0;}if q>0{r[p]=1.0;for i in p+1..n{a[i][i-1]=1.0;}}
    (a,r)
}
fn stationary_covariance(a:&Matrix,r:&[f64])->Option<Matrix>{
    // Doubling sums R R' + A R R' A' + ... in logarithmically many steps.
    let mut p=outer(r);let mut b=a.clone();
    for _ in 0..50{let extra=propagate(&b,&p);let largest=extra.iter().flatten().map(|v|v.abs()).fold(0.0_f64,f64::max);add(&mut p,&extra);
        let size=p.iter().flatten().map(|v|v.abs()).fold(0.0_f64,f64::max);if !size.is_finite(){return None;}if largest<=1e-13*size{return Some(p);}b=mul(&b,&b);}
    None
}
pub struct Filter {pub rss:f64,pub log_determinant:f64,mean:f64,state:Vec<f64>,covariance:Matrix,a:Matrix,r:Vec<f64>}
pub fn filter(y:&[f64],c:f64,ar:&[f64],ma:&[f64])->Option<Filter>{
    let mean=c/(1.0-ar.iter().sum::<f64>());if !mean.is_finite(){return None;}
    let (a,r)=transition(ar,ma);let noise=outer(&r);let mut covariance=stationary_covariance(&a,&r)?;let mut state=vec![0.0;a.len()];let (mut rss,mut log_determinant)=(0.0,0.0);
    for (t,&v) in y.iter().enumerate(){
        if t>0{state=mv(&a,&state);covariance=propagate(&a,&covariance);add(&mut covariance,&noise);}
        let variance=covariance[0][0];if variance<=0.0||!variance.is_finite(){return None;}
        let error=v-mean-state[0];rss+=error*error/variance;log_determinant+=variance.ln();
        let column:Vec<f64>=covariance.iter().map(|row|row[0]).collect();
        for i in 0..state.len(){state[i]+=column[i]*error/variance;for j in 0..state.len(){covariance[i][j]-=column[i]*column[j]/variance;}}
        // The current observation is known exactly, so its posterior variance is zero.
        for i in 0..state.len(){covariance[i][0]=0.0;covariance[0][i]=0.0;}
    }
    if !rss.is_finite()||!log_determinant.is_finite()||rss<=0.0{return None;}
    Some(Filter{rss,log_determinant,mean,state,covariance,a,r})
}
impl Filter{
    pub fn forecasts(&self,horizon:usize,initial:&[f64],seasonal:&[f64],scale:f64,sigma:f64)->Option<Vec<(f64,f64)>>{
        let n=self.state.len();let d=initial.len();let s=seasonal.len();let m=n+s+d;
        // Work in differenced-data units. Append integration states starting
        // at the highest lower difference and ending at the observed level.
        let mut state=self.state.clone();state.extend(seasonal.iter().map(|v|v/scale));state.extend(initial.iter().rev().map(|v|v/scale));
        let mut covariance=zeros(m);let mut a=zeros(m);let mut r=self.r.clone();r.resize(m,0.0);
        for i in 0..n{a[i][..n].copy_from_slice(&self.a[i]);covariance[i][..n].copy_from_slice(&self.covariance[i]);}
        let mut intercept=vec![0.0;m];
        // Seasonal queue: shift history, then append the newly undifferenced value.
        if s>0{for i in n..n+s-1{a[i][i+1]=1.0;}let i=n+s-1;a[i][..n].copy_from_slice(&self.a[0]);a[i][n]=1.0;r[i]=self.r[0];intercept[i]=self.mean;}
        for i in n+s..m{a[i][..n].copy_from_slice(&self.a[0]);if s>0{a[i][n]=1.0;}for j in n+s..=i{a[i][j]=1.0;}r[i]=self.r[0];intercept[i]=self.mean;}
        let noise=outer(&r);let mut out=Vec::new();
        for _ in 0..horizon{state=mv(&a,&state);for (v,c) in state.iter_mut().zip(&intercept){*v+=c;}covariance=propagate(&a,&covariance);add(&mut covariance,&noise);
            let i=if d+s==0{0}else{m-1};let forecast=(state[i]+if d+s==0{self.mean}else{0.0})*scale;let se=covariance[i][i].max(0.0).sqrt()*sigma;
            if !forecast.is_finite()||!se.is_finite(){return None;}out.push((forecast,se));}
        Some(out)
    }
}
