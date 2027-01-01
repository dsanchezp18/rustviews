use rustviews::execute;
fn run(command:&str, gap:bool) -> Result<String,String> {
    let dir=std::env::temp_dir().join(if gap {"rustviews_adf_gap"} else {"rustviews_adf_ref"});
    std::fs::create_dir_all(&dir).unwrap();
    let csv=if gap { "y\n2\n3\n1\n4\n5\nNA\n7\n5\n6\n4\n8\n7\n6\n9\n10\n8\n12\n10\n" } else { "y\n2\n3\n1\n4\n5\n3\n7\n5\n6\n4\n8\n7\n6\n9\n10\n8\n12\n10\n" };
    std::fs::write(dir.join("data.csv"),csv).unwrap();
    execute(&["wfopen data.csv".into(),command.into()],dir.to_str().unwrap())
}
#[test]
fn fixed_lag_adf_matches_independent_numpy_regression() {
    for (cmd,n,t) in [
        ("y.uroot(adf,exog=none,lag=0)",17,0.0),
        ("uroot(adf,exog=const,lag=1) y",16,-0.3458981692539128),
        ("y.uroot(adf,exog=trend,lag=2)",15,-2.089784695215442)
    ] {
        let out=run(cmd,false).unwrap();
        assert!(out.contains(&format!("observations: {n}")));
        let actual:f64=out.lines().find_map(|l|l.strip_prefix("adf_t,")).unwrap().parse().unwrap();
        assert!((actual-t).abs()<1e-10,"{actual} != {t}");
        assert!(out.contains("p_value,NA\ncritical_values,NA"));
    }
}
#[test]
fn unsupported_selection_and_gaps_fail_explicitly() {
    assert!(run("y.uroot(adf)",false).unwrap_err().contains("fixed lag"));
    assert!(run("y.uroot(adf,lag=1)",true).unwrap_err().contains("contiguous"));
    assert!(run("y.uroot(pp,lag=1)",false).is_err());
    assert!(run("y.uroot(adf,lag=100)",false).is_err());
}

#[test]
fn kpss_matches_independent_bartlett_reference(){
 for (cmd,expected) in [("y.uroot(kpss,exog=const,hac=bt,band=4)",0.5522080107878472),("uroot(kpss,exog=trend,band=4) y",0.0982155696389807)] {
  let out=run(cmd,false).unwrap();let actual:f64=out.lines().find_map(|l|l.strip_prefix("kpss,")).unwrap().parse().unwrap();assert!((actual-expected).abs()<1e-10,"{actual}");
  assert!(out.contains("critical_5pct,"));
 }
 assert!(run("y.uroot(kpss,band=4)",true).is_err());assert!(run("y.uroot(kpss)",false).is_err());
}
