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
    let error = execute(&["var v.ls 1 2 y x".to_string()], "").unwrap_err();
    assert!(error.starts_with("command not supported yet"), "{error}");
}

#[test]
fn least_squares_recovers_a_hand_computed_fit() {
    // for x = 1..4 and y = 2,4,5,8: slope 1.9, constant 0, residual sum 0.7
    let folder = std::env::temp_dir().join("rustviews_ls_test");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("d.csv"), "x,y\n1,2\n2,4\n3,5\n4,8\nNA,1\n").unwrap();
    let folder = folder.display().to_string();

    let commands = expand("wfopen d.csv\nequation eq.ls y c x", &folder).unwrap();
    let output = execute(&commands, &folder).unwrap();
    let value = |label: &str| -> Vec<f64> {
        let line = output.lines().find(|line| line.starts_with(label)).unwrap();
        line.split(',').skip(1).map(|v| v.parse().unwrap()).collect()
    };
    assert!(output.contains("observations: 4"));
    assert!(value("c,")[0].abs() < 1e-12);
    assert!((value("x,")[0] - 1.9).abs() < 1e-12);
    // se of the slope: sqrt(0.7 / 2 / 5)
    assert!((value("x,")[1] - 0.07_f64.sqrt()).abs() < 1e-12);
    assert!((value("r_squared")[0] - (1.0 - 0.7 / 18.75)).abs() < 1e-12);
}
