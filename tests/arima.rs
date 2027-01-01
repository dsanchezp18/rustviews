use rustviews::{execute,expand};
fn run(cmd:&str)->Result<String,String>{let dir=std::env::temp_dir().join(format!("rustviews_arima_css_{}",cmd.replace(' ',"_")));std::fs::create_dir_all(&dir).unwrap();std::fs::write(dir.join("data.csv"),"y\n2\n3\n1\n4\n5\n3\n7\n5\n6\n4\n8\n7\n6\n9\n10\n8\n12\n10\n11\n15\n14\n16\n13\n17\n19\n18\n17\n21\n23\n22\n25\n21\n24\n26\n28\n25\n29\n30\n32\n28\n").unwrap();execute(&expand(&format!("wfopen data.csv\n{cmd}"),dir.to_str().unwrap())?,dir.to_str().unwrap())}
fn field(out:&str,name:&str)->f64{out.lines().find_map(|l|l.strip_prefix(&format!("{name},"))).unwrap().parse().unwrap()}
#[test]
fn arima_111_matches_scipy_conditional_sum_of_squares(){
 let out=run("arima y 1 1 1 constant forecast=3").unwrap();
 assert!((field(&out,"css_rss")-126.05318131875654).abs()<1e-7);
 for (term,reference) in [("intercept",0.9596258109932339),("ar1",-0.2978866199308009),("ma1",-0.6613369335115734)]{assert!((field(&out,term)-reference).abs()<1e-4,"{term}: {}",field(&out,term));}
 assert!(out.contains("step,forecast"));
}
#[test]
fn random_walk_without_drift_forecasts_last_level(){let out=run("arima y 0 1 0 forecast=2").unwrap();assert!(out.contains("step,forecast\n1,28\n2,28"));assert!(run("arima y 4 1 0").is_err());}
