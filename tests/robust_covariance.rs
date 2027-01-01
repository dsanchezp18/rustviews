use rustviews::execute;
fn run(case: &str, equation: &str, gap: bool) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("rustviews_robust_{case}"));
    std::fs::create_dir_all(&dir).unwrap();
    let csv = if gap { "x,z,y\n1,2,4\n2,-1,3\nNA,3,9\n5,0,7\n7,4,15\n8,8,12\n12,5,20\n" } else { "x,z,y\n1,2,4\n2,-1,3\n4,3,9\n5,0,7\n7,4,15\n8,8,12\n12,5,20\n" };
    std::fs::write(dir.join("data.csv"), csv).unwrap();
    execute(&["wfopen data.csv".into(),equation.into()],dir.to_str().unwrap())
}
#[test]
fn white_and_bartlett_sandwich_match_numpy() {
    // NumPy direct sandwich: (X'X)^-1 S'S (X'X)^-1; Bartlett adds
    // cross-lag score products, HC1 uses n/(n-k).
    for (case, cmd, expected) in [
        ("hc0","ls(cov=white,nodf) y c x z",[0.7030989427228288,0.14701091326314902,0.3411013577415139]),
        ("hc1","equation eq.ls(cov=white) y c x z",[0.9301124747585259,0.19447715825338968,0.4512346822252612]),
        ("hac","eq.ls(cov=hac,covbw=3,covlag=0,covkern=bart) y c x z",[0.4763343649664267,0.22139312376851306,0.44761312211989496])
    ] {
        let out=run(case,cmd,false).unwrap();
        for (i,line) in out.lines().skip(3).take(3).enumerate() {
            let vals:Vec<f64>=line.split(',').skip(1).map(|v|v.parse().unwrap()).collect();
            assert!((vals[1]-expected[i]).abs()<1e-10,"{case}: {} != {}",vals[1],expected[i]);
            assert!((vals[0]-[1.430225505871974,1.4380548050945579,0.1859182885813526][i]).abs()<1e-10);
        }
    }
}
#[test]
fn invalid_options_and_missing_hac_rows_fail() {
    assert!(run("gap","ls(cov=hac,covbw=3,covlag=0) y c x z",true).unwrap_err().contains("contiguous"));
    assert!(run("band","ls(cov=hac,covbw=99,covlag=0) y c x z",false).unwrap_err().contains("bandwidth"));
    assert!(run("unspecified","ls(cov=hac) y c x z",false).is_err());
}
