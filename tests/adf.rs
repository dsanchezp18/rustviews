use rustviews::execute;
fn run(command:&str, gap:bool) -> Result<String,String> {
    static NEXT:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
    let dir=std::env::temp_dir().join(format!("rustviews_adf_{}_{}",std::process::id(),NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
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
        assert!(out.contains("p_value_approx,")); assert!(out.contains("critical_5pct,"));
    }
}
#[test]
fn unsupported_selection_and_gaps_fail_explicitly() {
    assert!(run("y.uroot(adf,lag=1,maxlag=3)",false).is_err());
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
 assert!(run("y.uroot(kpss,band=4)",true).is_err());assert!(run("y.uroot(kpss)",false).unwrap().contains("bandwidth_selection,Hobijn automatic"));
}

#[test]
fn mackinnon_p_values_and_finite_sample_critical_values_match_statsmodels(){
 for (cmd,p,crit) in [
  ("y.uroot(adf,exog=none,lag=0)",0.6842796360469544,[-2.709807820069204,-1.9620884184815794,-1.6054248442906573]),
  ("y.uroot(adf,exog=const,lag=1)",0.9187475331082682,[-3.9240193847656246,-3.0684982031250003,-2.67389265625]),
  ("y.uroot(adf,exog=trend,lag=2)",0.551812204958198,[-4.7284062962962965,-3.7567874814814814,-3.323498888888889])
 ]{let out=run(cmd,false).unwrap();let val=|key:&str|out.lines().find_map(|l|l.strip_prefix(key)).unwrap().parse::<f64>().unwrap();assert!((val("p_value_approx,")-p).abs()<1e-7);for (key,expected) in ["critical_1pct,","critical_5pct,","critical_10pct,"].into_iter().zip(crit){assert!((val(key)-expected).abs()<1e-10);}}
}
#[test]
fn automatic_lag_selection_uses_identical_comparison_rows(){
 let aic=run("y.uroot(adf,exog=const,lagmethod=aic,maxlag=3)",false).unwrap();assert!(aic.contains("lagged_differences,3\nlag_selection,AIC"));
 let sic=run("y.uroot(adf,exog=const,lagmethod=sic,maxlag=3)",false).unwrap();assert!(sic.contains("lagged_differences,2\nlag_selection,SIC"));
}

#[test]
fn kpss_automatic_bandwidth_matches_independent_reference(){
 for (trend,band,stat) in [("const",2,0.9054245008561499),("trend",18,0.5000000000000017)]{
 let out=run(&format!("y.uroot(kpss,exog={trend},band=auto)"),false).unwrap();
 assert!(out.contains(&format!("bartlett_bandwidth,{band}")));
 let v=out.lines().find_map(|l|l.strip_prefix("kpss,")).unwrap().parse::<f64>().unwrap();assert!((v-stat).abs()<1e-10);
 }
}
