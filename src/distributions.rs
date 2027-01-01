//! Tail probabilities needed by classical regression diagnostics.
fn log_gamma(z: f64) -> f64 {
    // Lanczos approximation, g=7, evaluated only for positive arguments.
    let coefficients = [676.5203681218851,-1259.1392167224028,771.3234287776531,-176.6150291621406,12.507343278686905,-0.13857109526572012,9.984369578019572e-6,1.5056327351493116e-7];
    if z < 0.5 {return std::f64::consts::PI.ln()-(std::f64::consts::PI*z).sin().ln()-log_gamma(1.0-z);}
    let x=z-1.0; let mut a=0.9999999999998099;
    for (i,c) in coefficients.iter().enumerate(){a+=c/(x+i as f64+1.0);}
    let t=x+7.5;
    0.5*(2.0*std::f64::consts::PI).ln()+(x+0.5)*t.ln()-t+a.ln()
}
fn beta_fraction(a:f64,b:f64,x:f64)->f64 {
    let tiny=1e-300;let safe=|n:f64|if n.abs()<tiny{tiny.copysign(n)}else{n};
    let mut c=1.0;let mut d=1.0/safe(1.0-(a+b)*x/(a+1.0));let mut h=d;
    for m in 1..=1000 {let m=m as f64;let j=2.0*m;
        let t=m*(b-m)*x/((a+j-1.0)*(a+j));d=1.0/safe(1.0+t*d);c=safe(1.0+t/c);h*=d*c;
        let t=-(a+m)*(a+b+m)*x/((a+j)*(a+j+1.0));d=1.0/safe(1.0+t*d);c=safe(1.0+t/c);let delta=d*c;h*=delta;
        if (delta-1.0).abs()<3e-14{return h;}
    }
    f64::NAN
}
fn beta_cdf(x:f64,a:f64,b:f64)->f64 {
    if x<=0.0{return 0.0;}if x>=1.0{return 1.0;}
    let t=(log_gamma(a+b)-log_gamma(a)-log_gamma(b)+a*x.ln()+b*(-x).ln_1p()).exp();
    (if x<(a+1.0)/(a+b+2.0){t*beta_fraction(a,b,x)/a}else{1.0-t*beta_fraction(b,a,1.0-x)/b}).clamp(0.0,1.0)
}
pub fn f_tail(f:f64, num:usize, den:usize)->f64{
    if f<0.0||num==0||den==0{return f64::NAN;}
    let (a,b)=(num as f64,den as f64);
    beta_cdf(b/(b+a*f),b/2.0,a/2.0)
}
// Regularized upper incomplete gamma using a series or continued fraction.
pub fn chi_square_tail(x:f64,df:usize)->f64{
    if x<0.0||df==0{return f64::NAN;}if x==0.0{return 1.0;}if x==f64::INFINITY{return 0.0;}
    let (x,a)=(x/2.0,df as f64/2.0);let factor=(a*x.ln()-x-log_gamma(a)).exp();
    if x<a+1.0 {let mut term=1.0/a;let mut sum=term;for n in 1..=10000{term*=x/(a+n as f64);sum+=term;if term.abs()<sum.abs()*1e-14{return (1.0-factor*sum).clamp(0.0,1.0);}}}
    else {let tiny=1e-300;let mut b=x+1.0-a;let mut c=1.0/tiny;let mut d=1.0/b;let mut h=d;for n in 1..=10000{let n=n as f64;let an=-n*(n-a);b+=2.0;d=an*d+b;if d.abs()<tiny{d=tiny;}c=b+an/c;if c.abs()<tiny{c=tiny;}d=1.0/d;let delta=d*c;h*=delta;if (delta-1.0).abs()<1e-14{return (factor*h).clamp(0.0,1.0);}}}
    f64::NAN
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn known_tails(){assert!((f_tail(4.0,1,10)-0.07338803477074039).abs()<1e-12);assert!((chi_square_tail(3.841458820694124,1)-0.05).abs()<1e-12);assert!((chi_square_tail(5.991464547107979,2)-0.05).abs()<1e-12);}
}
