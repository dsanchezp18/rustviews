use rustviews::execute;

fn run(commands: &[&str]) -> Result<String, String> {
    execute(&commands.iter().map(|c|c.to_string()).collect::<Vec<_>>(), ".")
}

fn rows(output:&str)->Vec<Vec<&str>> {
    output.rsplit("\n\n").next().unwrap().lines().skip(1)
        .map(|r|r.split(',').collect()).collect()
}

fn close(got:&str, expected:f64) {
    let got=got.parse::<f64>().unwrap();
    assert!((got-expected).abs()<1e-10,"{got} != {expected}");
}

#[test]
fn stored_residuals_and_static_forecasts_use_correct_samples() {
    let out=run(&[
        "wfcreate u 6","series x=@trend+1","series y=1+2*x",
        "smpl 3 3","series y=y+1","smpl 1 4","equation Eq.ls y c x",
        "smpl 5 6","EQ.makeresids residual","eq.fit(f=na) predicted",
    ]).unwrap();
    let data=rows(&out);
    assert_eq!(data.len(),6);
    for (row,want) in data[..4].iter().zip([-0.1,-0.2,0.7,-0.4]){
        close(row[2],want);assert_eq!(row[3],"NA");
    }
    assert_eq!(data[4][2],"NA");close(data[4][3],11.5);
    assert_eq!(data[5][2],"NA");close(data[5][3],13.6);
}

#[test]
fn reestimation_replaces_snapshot_and_missing_regressors_stay_missing() {
    let out=run(&[
        "wfcreate u 5","series x=@trend+1","series y=2*x","equation e.ls y c x",
        "series y=3*x","e.ls y c x","smpl 5 5","series x=0/0","smpl @all",
        "e.fit p","e.makeresids r",
    ]).unwrap();
    let data=rows(&out);
    close(data[0][2],3.0);close(data[3][2],12.0);
    assert_eq!(data[4][2],"NA");
    for row in data {close(row[3],0.0);}
}

#[test]
fn rejects_conflicts_and_old_workfile_objects() {
    assert!(run(&["wfcreate u 4","series x=@trend+1","series y=x","equation x.ls y c x"]).is_err());
    assert!(run(&["wfcreate u 4","series x=@trend+1","series y=x","equation e.ls y c x","e.fit y"]).is_err());
    assert!(run(&["wfcreate u 4","series x=@trend+1","series y=x","equation e.ls y c x","wfcreate u 4","e.makeresids r"]).is_err());
}
