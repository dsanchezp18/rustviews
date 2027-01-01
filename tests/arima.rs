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

#[test]
fn random_walk_forecast_interval_scales_with_sqrt_horizon(){
 let out=run("arima y 0 1 0 forecast=3").unwrap();let sigma=field(&out,"innovation_sd");let block=out.split("step,forecast,std_error,lower_95,upper_95\n").nth(1).unwrap();
 for (h,l) in block.lines().take(3).enumerate(){let v:Vec<f64>=l.split(',').map(|s|s.parse().unwrap()).collect();let expected=sigma*((h+1) as f64).sqrt();assert!((v[2]-expected).abs()<1e-10);assert!((v[3]-(28.0-1.959963984540054*expected)).abs()<1e-10);}
}

#[test]
fn arima_gaussian_likelihood_matches_dense_scipy_reference(){
 let out=run("arima y 1 1 1 constant method=ml forecast=3").unwrap();
 assert!((field(&out,"log_likelihood")+78.34672328753756).abs()<1e-7,"{out}");
 for (key,expected) in [("intercept",0.95119719),("ar1",-0.27346945),("ma1",-0.68162445),("innovation_sd",1.77990992)]{assert!((field(&out,key)-expected).abs()<1e-4,"{key}: {out}");}
 let block=out.split("step,forecast,std_error,lower_95,upper_95\n").nth(1).unwrap();
 for (line,(mean,se)) in block.lines().take(3).zip([(31.84079647,1.77990992),(31.74165317,1.78170366),(32.71996302,1.86314214)]){let v:Vec<f64>=line.split(',').map(|s|s.parse().unwrap()).collect();assert!((v[1]-mean).abs()<1e-4,"{line}");assert!((v[2]-se).abs()<1e-4,"{line}");}
}
#[test]
fn ml_integrated_order_two_preserves_initial_differences(){
 let out=run("arima y 0 2 0 method=ml forecast=3").unwrap();let sigma=field(&out,"innovation_sd");
 let block=out.split("step,forecast,std_error,lower_95,upper_95\n").nth(1).unwrap();
 for (line,(value,scale)) in block.lines().take(3).zip([(24.0,1.0_f64),(20.0,5.0),(16.0,14.0)]){let v:Vec<f64>=line.split(',').map(|s|s.parse().unwrap()).collect();assert!((v[1]-value).abs()<1e-10);assert!((v[2]-sigma*scale.sqrt()).abs()<1e-10);}
}

#[test]
fn seasonal_random_walk_repeats_last_season_and_accumulates_uncertainty(){
 let out=run("arima y 0 0 0 seasonal=0,1,0,4 forecast=6").unwrap();
 assert!(out.contains("SARIMA(0,0,0)(0,1,0)[4]"));let sigma=field(&out,"innovation_sd");
 let block=out.split("step,forecast,std_error,lower_95,upper_95\n").nth(1).unwrap();
 for (h,(l,v)) in block.lines().take(6).zip([29.0,30.0,32.0,28.0,29.0,30.0]).enumerate(){let a:Vec<f64>=l.split(',').map(|s|s.parse().unwrap()).collect();assert!((a[1]-v).abs()<1e-10);assert!((a[2]-sigma*((1+h/4) as f64).sqrt()).abs()<1e-10);}
 assert!(run("arima y 0 0 0 seasonal=0,1,0,4 method=ml").is_ok());
}

#[test]
fn seasonal_ar_matches_numpy_regression(){
 let out=run("arima y 0 1 0 constant seasonal=1,0,0,4").unwrap();
 assert!((field(&out,"sar1")-0.15487094).abs()<1e-5);
 assert!((field(&out,"intercept")-0.55537052).abs()<1e-5);
 assert!((field(&out,"css_rss")-222.94754371357203).abs()<1e-7);
}

#[test]
fn seasonal_gaussian_random_walk_restores_season_and_integrated_levels(){
 let out=run("arima y 0 0 0 seasonal=0,1,0,4 method=ml forecast=6").unwrap();let sigma=field(&out,"innovation_sd");
 let block=out.split("step,forecast,std_error,lower_95,upper_95\n").nth(1).unwrap();
 for (h,(l,v)) in block.lines().take(6).zip([29.0,30.0,32.0,28.0,29.0,30.0]).enumerate(){let a:Vec<f64>=l.split(',').map(|s|s.parse().unwrap()).collect();assert!((a[1]-v).abs()<1e-10);assert!((a[2]-sigma*((1+h/4) as f64).sqrt()).abs()<1e-10);}
}

#[test]
fn seasonal_ar_ml_matches_dense_scipy_likelihood(){
 let out=run("arima y 0 1 0 constant seasonal=1,0,0,4 method=ml forecast=3").unwrap();
 assert!((field(&out,"log_likelihood")+90.44322100080261).abs()<1e-7);
 assert!((field(&out,"sar1")-0.14642705).abs()<1e-5);
 assert!((field(&out,"intercept")-0.57146663).abs()<1e-5);
}
