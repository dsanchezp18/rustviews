//! Linear one- and two-step GMM using independent group moment sums.
type Matrix=Vec<Vec<f64>>;
fn zeros(n:usize,m:usize)->Matrix{vec![vec![0.0;m];n]}
fn dot(a:&[f64],b:&[f64])->f64{a.iter().zip(b).map(|(a,b)|a*b).sum()}
fn mv(a:&Matrix,b:&[f64])->Vec<f64>{a.iter().map(|r|dot(r,b)).collect()}
fn transpose(a:&Matrix)->Matrix{(0..a[0].len()).map(|j|a.iter().map(|r|r[j]).collect()).collect()}
fn mul(a:&Matrix,b:&Matrix)->Matrix{let b=transpose(b);a.iter().map(|r|b.iter().map(|c|dot(r,c)).collect()).collect()}
fn cross(a:&Matrix,b:&Matrix)->Matrix{a.iter().map(|r|b.iter().map(|c|dot(r,c)).collect()).collect()}
// Equilibrated Cholesky inverse, with explicit failure on singular weights.
pub(crate) fn inverse_spd(a:&Matrix)->Result<Matrix,String>{
    let n=a.len();let s:Vec<f64>=(0..n).map(|i|a[i][i].sqrt()).collect();
    if s.iter().any(|v|!v.is_finite()||*v<=0.0){return Err("singular GMM moment/design covariance".into());}
    let mut l=zeros(n,n);
    for i in 0..n{for j in 0..=i{let v=a[i][j]/s[i]/s[j]-(0..j).map(|k|l[i][k]*l[j][k]).sum::<f64>();if i==j{if v<=1e-12||!v.is_finite(){return Err("singular or ill-conditioned GMM moment/design covariance".into());}l[i][j]=v.sqrt();}else{l[i][j]=v/l[j][j];}}}
    let mut li=zeros(n,n);for i in 0..n{li[i][i]=1.0/l[i][i];for j in 0..i{li[i][j]=-(j..i).map(|k|l[i][k]*li[k][j]).sum::<f64>()/l[i][i];}}
    let mut out=mul(&transpose(&li),&li);for i in 0..n{for j in 0..n{out[i][j]/=s[i]*s[j];}}
    Ok(out)
}
fn moment_sums(z:&Matrix,e:&[f64],groups:&[Vec<usize>])->Matrix{
    groups.iter().map(|rows|z.iter().map(|col|rows.iter().map(|&i|col[i]*e[i]).sum()).collect()).collect()
}
fn meat(scores:&Matrix)->Matrix{let t=transpose(scores);cross(&t,&t)}
fn residual(y:&[f64],x:&Matrix,b:&[f64])->Vec<f64>{(0..y.len()).map(|i|y[i]-x.iter().zip(b).map(|(c,v)|c[i]*v).sum::<f64>()).collect()}
fn solve(d:&Matrix,a:&[f64],w:&Matrix)->Result<(Vec<f64>,Matrix),String>{
    let dw=mul(&transpose(d),w);let bread=inverse_spd(&mul(&dw,d))?;let sensitivity=mul(&bread,&dw);Ok((mv(&sensitivity,a),sensitivity))
}
pub struct Fit {pub b:Vec<f64>,pub se:Vec<f64>,pub residual:Vec<f64>,pub influence:Matrix,pub j:Option<f64>}
/// For differenced panel errors, times identifies the exact integer periods:
/// H has 2 on diagonal and -1 for adjacent retained periods of a unit.
pub fn fit(y:&[f64],x:&Matrix,z:&Matrix,groups:&[Vec<usize>],times:Option<&[i64]>,steps:usize)->Result<Fit,String>{
    let (n,k,l)=(y.len(),x.len(),z.len());
    if n<=l||l<k||k==0||l>64||groups.len()<=l||!(1..=2).contains(&steps){return Err("GMM requires n > instruments >= regressors, more independent groups than instruments, at most 64 instruments".into());}
    if x.iter().chain(z).any(|c|c.len()!=n)||y.iter().chain(x.iter().chain(z).flatten()).any(|v|!v.is_finite()){return Err("invalid GMM data".into());}
    let scale=|c:&[f64]|c.iter().map(|v|v.abs()).fold(0.0_f64,f64::max);
    let ys=scale(y).max(f64::MIN_POSITIVE);let xs:Vec<f64>=x.iter().map(|c|scale(c)).collect();let zs:Vec<f64>=z.iter().map(|c|scale(c)).collect();
    if xs.contains(&0.0)||zs.contains(&0.0){return Err("zero GMM regressor or instrument".into());}
    let y:Vec<f64>=y.iter().map(|v|v/ys).collect();let x:Matrix=x.iter().zip(&xs).map(|(c,s)|c.iter().map(|v|v/s).collect()).collect();let z:Matrix=z.iter().zip(&zs).map(|(c,s)|c.iter().map(|v|v/s).collect()).collect();
    let d=cross(&z,&x);let a=mv(&z,&y);
    let mut zz=cross(&z,&z);
    if let Some(t)=times{
        for row in &mut zz{for v in row{*v*=2.0;}}
        for group in groups{for pair in group.windows(2){let (i,j)=(pair[0],pair[1]);if t[i].checked_add(1)==Some(t[j]){for r in 0..l{for c in 0..l{zz[r][c]-=z[r][i]*z[c][j]+z[r][j]*z[c][i];}}}}}
    }
    let w1=inverse_spd(&zz)?;let (b1,bread1)=solve(&d,&a,&w1)?;
    let (b,bread,w)=if steps==2{
        let e=residual(&y,&x,&b1);let w=inverse_spd(&meat(&moment_sums(&z,&e,groups)))?;let (b,bread)=solve(&d,&a,&w)?;(b,bread,w)
    }else{(b1,bread1,w1)};
    let e=residual(&y,&x,&b);let scores=moment_sums(&z,&e,groups);
    let mut influence:Matrix=scores.iter().map(|s|mv(&bread,s)).collect();
    for row in &mut influence{for (v,s) in row.iter_mut().zip(&xs){*v*=ys/s;}}
    let se:Vec<f64>=(0..k).map(|j|influence.iter().map(|row|row[j].powi(2)).sum::<f64>().sqrt()).collect();
    let coefficients:Vec<f64>=b.iter().zip(&xs).map(|(b,s)|b*ys/s).collect();
    let j=if steps==2&&l>k{let sum=mv(&z,&e);Some(dot(&sum,&mv(&w,&sum)))}else{None};
    let residual:Vec<f64>=e.iter().map(|v|v*ys).collect();
    if coefficients.iter().chain(&se).chain(&residual).any(|v|!v.is_finite())||j.is_some_and(|v|!v.is_finite()||v<0.0){return Err("non-finite GMM results".into());}
    Ok(Fit{b:coefficients,se,residual,influence,j})
}
pub fn report(title:&str,terms:&[String],y:&[f64],x:&Matrix,z:&Matrix,groups:&[Vec<usize>],steps:usize)->Result<String,String>{
    let fit=fit(y,x,z,groups,None,steps)?;
    let mut out=format!("{title}: {steps}-step linear GMM (robust asymptotic covariance)\nobservations: {}; instruments: {}; independent groups: {}\nvariable,coefficient,std_error,z_statistic,p_value\n",y.len(),z.len(),groups.len());
    for (i,term) in terms.iter().enumerate(){let t=fit.b[i]/fit.se[i];out.push_str(&format!("{term},{},{},{t},{}\n",fit.b[i],fit.se[i],crate::distributions::chi_square_tail(t*t,1)));}
    if let Some(j)=fit.j{let df=z.len()-x.len();out.push_str(&format!("\nGMM overidentification\nstatistic,value\nhansen_j,{j}\nhansen_df,{df}\nhansen_p_value,{}\n",crate::distributions::chi_square_tail(j,df)));}
    out.push('\n');Ok(out)
}
