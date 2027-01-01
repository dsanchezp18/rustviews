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
