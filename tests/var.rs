use rustviews::execute;
fn run(case:&str,cmd:&str)->Result<String,String>{
    let dir=std::env::temp_dir().join(format!("rustviews_var_{case}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("data.csv"),"x,y\n2,5\n3,2\n1,8\n4,4\n5,6\n3,4\n7,9\n5,3\n6,7\n4,8\n8,2\n7,6\n6,5\n9,8\n10,3\n8,9\n12,5\n10,7\n").unwrap();
    execute(&["wfopen data.csv".into(),cmd.into()],dir.to_str().unwrap())
}
#[test]
fn var_two_lags_matches_numpy_multivariate_lstsq(){
    let out=run("ref","var v.ls 1 2 x y").unwrap();
    assert!(out.contains("observations: 16"));
    let expected=[0.12760210476098505,0.6416694516922983,0.577479978035257,0.5742353690440368,-4.154661494097246,-0.03385747092714965,0.2822400446177664,-0.8444493618244079,-0.2288880897190513,10.50049633824157];
    for (line,expected) in out.lines().skip(3).take(10).zip(expected){
        let b:f64=line.split(',').nth(2).unwrap().parse().unwrap();assert!((b-expected).abs()<1e-10,"{b} != {expected}");
    }
    let cov=out.split("\n\n").nth(1).unwrap();
    let vals:Vec<f64>=cov.lines().skip(3).flat_map(|l|l.split(',').skip(1)).map(|s|s.parse().unwrap()).collect();
    for (a,b) in vals.into_iter().zip([2.73181847081767,0.15488192835945191,0.15488192835945191,2.6965844274756865]){assert!((a-b).abs()<1e-10);}
}
#[test]
fn noconst_and_bad_lag_options(){
    let out=run("noconst","var v.ls(noconst) 1 1 x y").unwrap();assert!(!out.contains(",c,"));
    assert!(run("invalid","var v.ls 0 2 x y").is_err());
    assert!(run("duplicate","var v.ls 1 2 x x").is_err());
    assert!(run("insufficient","var v.ls 1 10 x y").is_err());
}

#[test]
fn recursive_forecast_and_cholesky_irf_match_numpy() {
    let dir=std::env::temp_dir().join("rustviews_var_forecast");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("data.csv"),"x,y\n2,5\n3,2\n1,8\n4,4\n5,6\n3,4\n7,9\n5,3\n6,7\n4,8\n8,2\n7,6\n6,5\n9,8\n10,3\n8,9\n12,5\n10,7\n").unwrap();
    let out=execute(&["wfopen data.csv".into(),"var v.ls 1 2 x y".into(),"v.forecast 3".into(),"v.irf 2".into()],dir.to_str().unwrap()).unwrap();
    let blocks:Vec<&str>=out.split("\n\n").collect();
    let expected=[[11.734929665287169,1.652821366880786],[6.493216183017159,1.6421280179924118],[11.528784669393684,1.9231198419842765],[5.840172854474511,2.152090275026378],[11.947598861887684,2.216464343309285],[7.004277830620348,2.3482895523648106]];
    for (line, exp) in blocks[2].lines().skip(3).zip(expected) { for (a,b) in line.split(',').skip(2).zip(exp) {assert!((a.parse::<f64>().unwrap()-b).abs()<1e-10);} }
    let irf=[1.652821366880786,0.0,0.09370760292852819,1.6394521379500762,0.26501774968881964,0.946750784613265,-0.1350916768680286,-1.3844343116336029,1.0701792842504223,0.2627557003931347,0.5501490716708967,0.7617790157403023];
    for (line, exp) in blocks[3].lines().skip(3).zip(irf) { assert!((line.split(',').last().unwrap().parse::<f64>().unwrap()-exp).abs()<1e-10); }
    assert!(execute(&["v.forecast 2".into()],"").unwrap_err().contains("unknown VAR"));
}
