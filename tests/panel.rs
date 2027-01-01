use rustviews::execute;
fn run(commands:&[&str])->Result<String,String>{
 let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
 let mut cmds=vec!["wfopen panel.csv".to_string()];cmds.extend(commands.iter().map(|c|c.to_string()));
 execute(&cmds,path.to_str().unwrap())
}
fn fit(out:&str,expected:&[(f64,f64)]) {
 for (line,(b,se)) in out.lines().skip(3).take(expected.len()).zip(expected){let values:Vec<f64>=line.split(',').skip(1).map(|v|v.parse().unwrap()).collect();assert!((values[0]-b).abs()<1e-8,"{line} {b}");assert!((values[1]-se).abs()<1e-8,"{line} {se}");}
}
#[test]
fn fixed_effects_and_cluster_match_dummy_ols(){
 fit(&run(&["panel fe y x z @ id"]).unwrap(),&[(1.79187010,0.20122625),(-0.06920896,0.25688038)]);
 fit(&run(&["panel fe(cluster) y x z @ id"]).unwrap(),&[(1.79187010,0.13624561),(-0.06920896,0.18673924)]);
 fit(&run(&["panel fe y x z @ id time"]).unwrap(),&[(1.78018349,0.21546902),(-0.17216325,0.24796606)]);
 let out=run(&["panel fe(cluster) y x z @ id time"]).unwrap();
 fit(&out,&[(1.78018349,0.16558914),(-0.17216325,0.22206431)]);
 assert!(out.contains("absorbed_rank,10"));assert!(out.contains("inference_df,5"));
}
#[test]
fn panel_rejects_duplicates_absorbed_regressors_and_unbalanced_re(){
 assert!(run(&["panel fe y x id @ id"]).is_err());
 assert!(run(&["series t = 1","panel fe y x @ id t"]).unwrap_err().contains("duplicate"));
 assert!(run(&["smpl @all if id <> 1 or time <> 1","panel re y c x z @ id time"]).is_err());
 assert!(run(&["panel fe y c x @ id"]).is_err());
}

#[test]
fn balanced_random_effects_matches_numpy_swamy_arora(){
 let out=run(&["panel re y c x z @ id time"]).unwrap();
 fit(&out,&[(2.007681794037,1.820176981292),(1.786681949986,0.194019213418),(-0.076491271685,0.248083201546)]);
 let field=|k:&str|out.lines().find_map(|l|l.strip_prefix(k)).unwrap().parse::<f64>().unwrap();
 assert!((field("variance_unit,")-20.094814174012104).abs()<1e-8);assert!((field("theta,")-0.900728087988814).abs()<1e-8);
}
#[test]
fn eviews_style_panel_structure_and_equation_matches_native(){
 let out=run(&["pagestruct @date(time) id","equation model.ls(cx=f,per=f,cov=cxcluster) y c x z"]).unwrap();
 fit(&out,&[(1.78018349,0.16558914),(-0.17216325,0.22206431)]);
 assert!(run(&["pagestruct @date(time) id","arima y 1 0 0"]).unwrap_err().contains("structured panels"));
 assert!(run(&["pagestruct @date(time) id","series id=1"]).is_err());
}
#[test]
fn panel_lags_respect_units_missing_periods_and_unsorted_rows(){
 let dir=std::env::temp_dir().join(format!("rustviews_panel_lag_{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();
 std::fs::write(dir.join("data.csv"),"id,time,y\n1,3,30\n2,1,100\n1,1,10\n2,2,200\n1,2,20\n2,4,400\n").unwrap();
 let commands=["wfopen data.csv","pagestruct @date(time) id","series lag=y(-1)","series change=d(y)","series lead=y(1)"].map(String::from);
 let out=execute(&commands,dir.to_str().unwrap()).unwrap();
 assert_eq!(out,"id,time,y,lag,change,lead\n1,3,30,20,10,NA\n2,1,100,NA,NA,200\n1,1,10,NA,NA,20\n2,2,200,100,100,NA\n1,2,20,10,10,30\n2,4,400,NA,NA,NA\n");
}

#[test]
fn period_and_two_way_cluster_match_dummy_ols_sandwich(){
 fit(&run(&["panel fe(periodcluster) y x z @ id time"]).unwrap(),&[(1.78018349,0.27915196),(-0.17216325,0.16340842)]);
 let out=run(&["panel fe(bothcluster) y x z @ id time"]).unwrap();
 let values:Vec<f64>=out.lines().skip(3).take(2).map(|l|l.split(',').nth(2).unwrap().parse::<f64>().unwrap()).collect();
 assert!((values[0].powi(2)-0.06923202).abs()<1e-8);assert!((values[1].powi(2)-0.02674482).abs()<1e-8);assert!(out.contains("inference_df,4"));
}
