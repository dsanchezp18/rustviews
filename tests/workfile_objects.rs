use rustviews::execute;
fn run(commands:&[&str],folder:&str)->Result<String,String>{
    execute(&commands.iter().map(|s|s.to_string()).collect::<Vec<_>>(),folder)
}
#[test]
fn named_samples_re_evaluate_conditions_and_groups_use_current_sample(){
    let out=run(&["wfcreate u 5","series x=@trend","series y=2*x+1","sample selected @all if x>=2","smpl selected","series z=y","smpl @all","series x=x+1","smpl selected","series later=y","group xy x y","xy.stats","xy.cor","smpl @all","copy y y_copy"],"").unwrap();
    assert!(out.contains("observations: 4"));
    assert!(out.ends_with("x,y,z,later,y_copy\n1,1,NA,NA,1\n2,3,NA,3,3\n3,5,5,5,5\n4,7,7,7,7\n5,9,9,9,9\n"));
}
#[test]
fn object_collisions_and_invalid_groups_are_rejected(){
    let prefix=["wfcreate u 3","series x=@trend","sample s @all","group g x"];
    for cmd in ["group q missing","group q x x","copy x g","sample x @all","series s=1","group g x","copy missing q"]{
        let mut commands=prefix.to_vec();commands.push(cmd);assert!(run(&commands,"").is_err(),"{cmd}");
    }
}
#[test]
fn csv_export_preserves_labels_and_missing_values_without_overwriting(){
    let dir=std::env::temp_dir().join(format!("rustviews-export-{}",std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let folder=dir.to_str().unwrap();
    let commands=["wfcreate m 2024m12 2025m2","series x=@trend","smpl 2025m1 2025m1","series obs=x","wfsave(type=csv) sample.csv"];
    run(&commands,folder).unwrap();
    let path=dir.join("sample.csv");
    let text=std::fs::read_to_string(&path).unwrap();
    assert_eq!(text,"obs_,x,obs\n\"2024m12\",0,NA\n\"2025m1\",1,1\n\"2025m2\",2,NA\n");
    assert!(run(&commands,folder).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(),text);
    let out=run(&["wfopen sample.csv","smpl 2025m2 2025m2","series last=x"],folder).unwrap();
    assert!(out.ends_with("x,obs,last\n0,NA,NA\n1,1,NA\n2,NA,2\n"));
    std::fs::remove_dir_all(dir).unwrap();
}
