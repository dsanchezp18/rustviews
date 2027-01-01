use rustviews::execute;
fn run(name:&str,cmd:&str)->Result<String,String>{
 let dir=std::env::temp_dir().join(format!("rustviews_iv_{name}"));std::fs::create_dir_all(&dir).unwrap();
 std::fs::write(dir.join("data.csv"),"z1,z2,x,y\n1,3,2,4\n2,2,3,7\n3,1,5,10\n4,5,5,9\n5,4,6,13\n6,6,9,18\n7,3,8,20\n8,8,7,12\n9,5,12,26\n10,9,11,25\nNA,3,4,9\n").unwrap();
 execute(&["wfopen data.csv".into(),cmd.into()],dir.to_str().unwrap())
}
#[test]
fn overidentified_tsls_matches_numpy_structural_covariance(){
 let out=run("reference","equation iv.tsls y c x @ z1 z2").unwrap();assert!(out.contains("observations: 10"));
 for (line,exp) in out.lines().skip(3).take(2).zip([[-1.067411261866685,1.3655360771079132],[2.274619303215689,0.18446698055369665]]){for (a,b) in line.split(',').skip(1).zip(exp){assert!((a.parse::<f64>().unwrap()-b).abs()<1e-10);}}
 let ser:f64=out.lines().find_map(|l|l.strip_prefix("se_of_regression,")).unwrap().parse().unwrap();assert!((ser-1.7065490433979993).abs()<1e-10);
}
#[test]
fn invalid_instrument_sets_are_rejected(){
 assert!(run("under","tsls y c x @ c").is_err());assert!(run("rank","iv.tsls y c x @ z1 z1").unwrap_err().contains("rank-deficient"));assert!(run("noat","tsls y c x").is_err());
}

#[test]
fn robust_iv_and_classical_diagnostics_match_numpy_scipy(){
 let out=run("white","equation iv.tsls(cov=white) y c x @ z1 z2").unwrap();
 assert!(out.contains("White HC1"));
 for (line,expected) in out.lines().skip(3).take(2).zip([0.82667371,0.14585626]){let se=line.split(',').nth(2).unwrap().parse::<f64>().unwrap();assert!((se-expected).abs()<1e-8);}
 assert!(!out.contains("sargan_statistic"));
 let out=run("diag","tsls y c x @ z1 z2").unwrap();
 let value=|name:&str|out.lines().find_map(|l|l.strip_prefix(name)).unwrap().parse::<f64>().unwrap();
 assert!((value("sargan_statistic,")-3.076767685304219).abs()<1e-10);
 assert!((value("sargan_p_value,")-0.07941821450588199).abs()<1e-10);
 let line=out.lines().find(|l|l.starts_with("x,2,")).unwrap();let parts:Vec<&str>=line.split(',').collect();assert!((parts[3].parse::<f64>().unwrap()-29.911603898782754).abs()<1e-10);assert!((parts[6].parse::<f64>().unwrap()-0.00037204675487423767).abs()<1e-12);
}
#[test]
fn no_constant_iv_does_not_implicitly_add_an_instrument(){
 let out=run("noc","tsls y x @ z1").unwrap();assert!(!out.contains("sargan_statistic"));assert!(out.contains("x,1,"));
}

#[test]
fn robust_first_stage_and_anderson_rubin_match_numpy_scipy(){
 let out=run("robust_wald","tsls y c x @ z1 z2").unwrap();
 let block=out.split("first_stage,excluded_instruments,robust_wald_chi2,robust_f,df_num,df_den,p_value_f\n").nth(1).unwrap();
 let v:Vec<f64>=block.lines().next().unwrap().split(',').skip(2).map(|v|v.parse().unwrap()).collect();
 let effective=out.lines().find_map(|l|l.strip_prefix("effective_f,")).unwrap().parse::<f64>().unwrap();assert!((effective-52.955754883689046).abs()<1e-9);
 assert!((v[0]-121.34863951339118).abs()<1e-9);assert!((v[4]-3.788555874055908e-05).abs()<1e-12);
 let out=run("ar","ivtest 2 y c x @ z1 z2").unwrap();
 let value=|k:&str|out.lines().find_map(|l|l.strip_prefix(k)).unwrap().parse::<f64>().unwrap();
 assert!((value("wald_chi2,")-12.96538343093208).abs()<1e-10);
 assert!((value("p_value,")-0.0015296876488987234).abs()<1e-12);
}
