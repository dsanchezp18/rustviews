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
    let error = execute(&["var v.bvar 1 2 y x".to_string()], "").unwrap_err();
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

#[test]
fn smpl_limits_assignments_and_estimation() {
    let folder = std::env::temp_dir().join("rustviews_smpl_test");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("d.csv"), "year,x\n2001,1\n2002,2\n2003,3\n2004,4\n").unwrap();
    let folder = folder.display().to_string();

    // the lag still reads the observation before the sample starts
    let program = "wfopen d.csv\nsmpl 2002 2003\nseries lag = x(-1)\nsmpl @all";
    let commands = expand(program, &folder).unwrap();
    assert_eq!(
        execute(&commands, &folder).unwrap(),
        "year,x,lag\n2001,1,NA\n2002,2,1\n2003,3,2\n2004,4,NA\n"
    );

    let commands = expand("wfopen d.csv\nsmpl 2002 @last\nls x c year", &folder).unwrap();
    assert!(execute(&commands, &folder).unwrap().contains("observations: 3"));
}

#[test]
fn smpl_with_dates_and_conditions() {
    let folder = std::env::temp_dir().join("rustviews_dates_test");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("d.csv"),
        "date,x\n2000-10-01,1\n2001-01-01,2\n2001-04-01,NA\n2001-10-01,4\n2002-01-01,5\n",
    )
    .unwrap();
    let folder = folder.display().to_string();
    let run = |program: &str| {
        let commands = expand(program, &folder).unwrap();
        execute(&commands, &folder).unwrap()
    };

    // a year covers all of its quarters; a missing x fails the condition
    let program = "wfopen d.csv\nsmpl 2001 2001 if x > 1 and not x = 4\nseries y = 1";
    assert_eq!(run(program), "x,y\n1,NA\n2,1\nNA,NA\n4,NA\n5,NA\n");

    let program = "wfopen d.csv\nsmpl 2001q4 @last\nseries y = x >= 5 or x < 2";
    assert_eq!(run(program), "x,y\n1,NA\n2,NA\nNA,NA\n4,0\n5,1\n");
}
