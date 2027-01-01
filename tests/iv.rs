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
