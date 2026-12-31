use rustviews::{execute, expand};

#[test]
fn series_from_a_csv_file() {
    let folder = std::env::temp_dir().join("rustviews_run_test");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("data.csv"), "date,x\n2024Q1,2\n2024Q2,8\n2024Q3,NA\n").unwrap();
    let folder = folder.display().to_string();

    let program = "wfopen data.csv\nfor !p = 1 to 1\nseries lag{!p} = x(-!p)\nnext\ngenr dx = d(x)\nseries y = x^2 / (x - 2)";
    let commands = expand(program, &folder).unwrap();
    assert_eq!(
        execute(&commands, &folder).unwrap(),
        "x,lag1,dx,y\n2,NA,NA,NA\n8,2,6,10.666666666666666\nNA,8,NA,NA\n"
    );
}

#[test]
fn unsupported_commands_stop_the_run() {
    let error = execute(&["equation eq.ls y c x".to_string()], "").unwrap_err();
    assert!(error.starts_with("command not supported yet"), "{error}");
}
