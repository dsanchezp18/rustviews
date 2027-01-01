use rustviews::{expand, execute};

#[test]
fn invalid_numeric_loops_report_errors() {
    for header in ["1 to 1/0", "1 to 2 step 0/0", "1 to 100001", "1 to 2 step 0"] {
        let program = format!("for !i = {header}\nseries x{{!i}}\nnext");
        assert!(expand(&program, "").unwrap_err().starts_with("line 1:"));
    }
}

#[test]
fn finite_loops_keep_direction_and_fractional_steps() {
    assert_eq!(expand("for !i = 1 to 0 step 1\nseries x\nnext", "").unwrap(), Vec::<String>::new());
    assert_eq!(expand("for !i = 0 to 1 step 5e-1\nseries x{!i}\nnext", "").unwrap(), ["series x0", "series x0.5", "series x1"]);
}

#[test]
fn nested_empty_loops_are_bounded() {
    let program = "for !i = 1 to 100000\nfor !j = 1 to 100000\nnext\nnext";
    assert!(expand(program, "").unwrap_err().contains("step limit"));
}

#[test]
fn scientific_notation_and_invalid_lags() {
    let folder = std::env::temp_dir().join("rustviews_numeric_literals");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("data.csv"), "x\n2\n3\n").unwrap();
    let folder = folder.to_str().unwrap();
    let run = |body: &str| execute(&expand(&format!("wfopen data.csv\n{body}"), folder).unwrap(), folder);
    assert_eq!(run("series y = x * 1e2 + 2E-1").unwrap(), "x,y\n2,200.2\n3,300.2\n");
    assert!(run("series y = x(-1.5)").unwrap_err().contains("lag or lead"));
    assert!(run("series y = x(1e100)").unwrap_err().contains("lag or lead"));
    assert!(run("series y = x(1e18)").unwrap().contains("2,NA"));
}
