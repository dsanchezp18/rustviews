use rustviews::execute;
fn run(cmd: &str) -> Result<String,String> {
    static NEXT:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("rustviews_stats_{}_{}",std::process::id(),NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("data.csv"), "x,y,z\n1,5,2\n2,3,2\n4,7,2\n8,NA,2\nNA,9,2\n").unwrap();
    execute(&["wfopen data.csv".into(), cmd.into()], dir.to_str().unwrap())
}
fn close(a: f64,b:f64) { assert!((a-b).abs()<1e-12,"{a} != {b}"); }
#[test]
fn common_sample_statistics() {
    let out=run("stats x y").unwrap();
    assert!(out.contains("observations: 3"));
    let x:Vec<f64>=out.lines().nth(3).unwrap().split(',').skip(1).map(|v| v.parse().unwrap()).collect();
    close(x[0],7.0/3.0); close(x[1],2.0); close(x[4],(7.0_f64/3.0).sqrt());
    assert!(run("z.stats").unwrap().contains("z,2,2,2,2,0,NA,NA,NA,NA"));
    assert!(run("stats missing").is_err());
}
#[test]
fn pearson_correlation_uses_same_sample() {
    let out=run("cor x y z").unwrap();
    let x:Vec<&str>=out.lines().nth(3).unwrap().split(',').collect();
    close(x[1].parse().unwrap(),1.0); close(x[2].parse().unwrap(),0.6546536707079771); // NumPy corrcoef reference
    assert_eq!(x[3],"NA");
}
