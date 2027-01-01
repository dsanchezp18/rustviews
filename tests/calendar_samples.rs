use rustviews::execute;

#[test]
fn smpl_respects_leap_days_and_month_ends() {
    let folder = std::env::temp_dir().join("rustviews_leap_sample");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("data.csv"), "date,x\n2024-02-28,1\n2024-02-29,2\n2024-03-01,3\n2024-03-31,4\n").unwrap();
    let folder = folder.to_str().unwrap();
    let run = |sample: &str| execute(&["wfopen data.csv".into(), format!("smpl {sample}"), "series included = 1".into()], folder);
    assert_eq!(run("2024m2 2024m2").unwrap(), "x,included\n1,1\n2,1\n3,NA\n4,NA\n");
    assert_eq!(run("2024-02-29 2024-03-01").unwrap(), "x,included\n1,NA\n2,1\n3,1\n4,NA\n");
    for invalid in ["2024-02-30", "2024-02-29-1", "2024-04-31"] {
        assert!(run(&format!("2024m2 {invalid}")).unwrap_err().contains("unknown observation"));
    }
}
