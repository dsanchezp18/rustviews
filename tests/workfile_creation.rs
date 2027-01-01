use rustviews::{execute, expand};

fn run(program: &str) -> Result<String, String> {
    execute(&expand(program, "")?, "")
}

#[test]
fn undated_workfile_supports_trends_lags_and_samples() {
    let output = run("wfcreate u 4\nseries t = @trend\nseries dt = d(@trend)\nsmpl 2 3\nseries lag = t(-1)\nsmpl @all").unwrap();
    assert_eq!(output, "t,dt,lag\n0,NA,NA\n1,1,0\n2,1,1\n3,1,NA\n");
}

#[test]
fn creation_resets_previous_workfile_and_sample() {
    assert_eq!(run("wfcreate U 2\nseries x = 3\nsmpl 1 1\nwfcreate u 3\nseries t = @trend() ").unwrap(), "t\n0\n1\n2\n");
}

#[test]
fn unsupported_creation_and_trend_options_report_errors() {
    for command in ["wfcreate u 0", "wfcreate u -1", "wfcreate u 1000001", "wfcreate u 1.5", "wfcreate q 2024q0 2025q4", "wfcreate q 2025q4 2024q1", "wfcreate m 2024q1 2025q4", "wfcreate u 3 2", "wfcreate u"] {
        assert!(run(command).is_err(), "{command}");
    }
    assert!(run("wfcreate u 3\nseries t = @trend(2)").unwrap_err().contains("base dates"));
    assert!(run("!n = @trend\nseries x = 1").unwrap_err().contains("requires a workfile"));
}


#[test]
fn dated_workfiles_generate_calendar_periods_and_support_samples(){
 let out=run("wfcreate q 2024q3 2025q2\nseries t=@trend\nsmpl 2024q4 2025q1\nseries subset=t\nsmpl @all").unwrap();
 assert_eq!(out,"t,subset\n0,NA\n1,1\n2,2\n3,NA\n");
 let out=run("wfcreate m 2024m12 2025m2\nseries t=@trend\nsmpl 2025m1 @last\nseries d=d(t)\nsmpl @all").unwrap();
 assert_eq!(out,"t,d\n0,NA\n1,1\n2,1\n");
 assert_eq!(run("wfcreate a 2021 2023\nseries t=@trend").unwrap(),"t\n0\n1\n2\n");
}
