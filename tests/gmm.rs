use rustviews::execute;
fn run(file:&str,cmd:&str)->Result<String,String>{
 let folder=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
 execute(&[format!("wfopen {file}"),cmd.into()],folder.to_str().unwrap())
}
fn field(out:&str,key:&str)->f64{out.lines().find_map(|l|l.strip_prefix(&format!("{key},"))).unwrap().parse().unwrap()}
fn coefficients(out:&str,expected:&[(f64,f64)]){
 let lines:Vec<_>=out.lines().skip(3).take(expected.len()).collect();assert_eq!(lines.len(),expected.len());
 for (line,(b,se)) in lines.into_iter().zip(expected){let fields:Vec<f64>=line.split(',').skip(1).map(|v|v.parse().unwrap()).collect();assert!((fields[0]-b).abs()<1e-7,"{line} != {b}");assert!((fields[1]-se).abs()<1e-7,"{line} != {se}");}
}
#[test]
fn linear_gmm_matches_numpy_one_and_two_step(){
 let out=run("gmm.csv","gmm(steps=1) y c x1 x2 @ z1 z2 z3").unwrap();
 coefficients(&out,&[(1.1018700850173,0.1033013644082),(1.2557037737478,0.1341806108958),(-0.617336463194,0.071884846385)]);
 assert!(!out.contains("hansen_j,"));
 let out=run("gmm.csv","equation eq.gmm y c x1 x2 @ z1 z2 z3").unwrap();
 coefficients(&out,&[(1.163215350036,0.0940585556541),(1.3009464880235,0.1245847072925),(-0.6157377475467,0.0702477716423)]);
 assert!((field(&out,"hansen_j")-3.1537251979757848).abs()<1e-9);
 assert!((field(&out,"hansen_p_value")-0.07575383883816052).abs()<1e-10);
}
#[test]
fn joint_anderson_rubin_matches_numpy_scipy(){
 let out=run("gmm.csv","ivtest 1.4,-0.7 y c x1 x2 @ z1 z2 z3").unwrap();
 assert!((field(&out,"wald_chi2")-6.3247302255138775).abs()<1e-9);
 assert!((field(&out,"p_value")-0.09683699444912379).abs()<1e-10);
 assert!(run("gmm.csv","ivtest 1.4 y c x1 x2 @ z1 z2 z3").is_err());
}
#[test]
fn difference_gmm_matches_numpy_one_and_two_step(){
 let out=run("dynamic_panel.csv","dpd y x @ id time lags=2:4 steps=1").unwrap();
 coefficients(&out,&[(0.574600184662,0.0992272925542),(0.7777158026251,0.0548369997015)]);
 assert!(out.contains("observations: 480; units: 80; instruments: 4"));
 let out=run("dynamic_panel.csv","dpd y x @ id time lags=2:4 steps=2").unwrap();
 coefficients(&out,&[(0.6248287876545,0.0957517411607),(0.7937067399098,0.05394494569)]);
 assert!((field(&out,"hansen_j")-4.71058814144245).abs()<1e-8);
 assert!((field(&out,"hansen_p_value")-0.09486560523539556).abs()<1e-10);
 let block=out.split("order,pairs,z_statistic,p_value\n").nth(1).unwrap();
 let vals:Vec<f64>=block.lines().take(2).map(|l|l.split(',').nth(2).unwrap().parse().unwrap()).collect();
 assert!((vals[0]+5.468875979979634).abs()<1e-8);assert!((vals[1]+0.3214532134887552).abs()<1e-8);
}
#[test]
fn gmm_and_dpd_reject_invalid_designs(){
 assert!(run("gmm.csv","gmm y c x1 x2 @ z1").is_err());
 assert!(run("gmm.csv","gmm y c x1 @ z1 z1").is_err());
 assert!(run("dynamic_panel.csv","dpd y x @ id time lags=1:4").is_err());
 assert!(run("dynamic_panel.csv","dpd y x @ id id").is_err());
}
#[test]
fn robust_rank_test_matches_numpy_scipy(){
 let out=run("gmm.csv","ivrank y c x1 x2 @ z1 z2 z3").unwrap();
 assert!((field(&out,"rank_minimum_distance")-104.89165685770278).abs()<1e-7);
 assert!((field(&out,"p_value")/1.6713450309421135e-23-1.0).abs()<1e-6);
 assert!(run("gmm.csv","ivrank y c x1 @ z1 z2 z3").is_err());
}
