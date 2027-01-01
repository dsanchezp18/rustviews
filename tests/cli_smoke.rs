use std::process::Command;

#[test]
fn full_econometrics_example_runs_from_cli() {
    let root=env!("CARGO_MANIFEST_DIR");
    let output=Command::new(env!("CARGO_BIN_EXE_rustviews")).args(["run","examples/econometrics.prg"]).current_dir(root).output().unwrap();
    assert!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
    let report=String::from_utf8(output.stdout).unwrap();
    for expected in ["White HC1","sargan_p_value,","first_stage,","ADF unit-root statistic","Hobijn automatic","stationary Gaussian likelihood","SARIMA(0,0,0)(0,1,0)[4]","recursive forecasts","forecast error variance decomposition","Granger exclusion F tests","residual-bootstrap percentile intervals"]{
        assert!(report.contains(expected),"missing {expected}");
    }
}

#[test]
fn help_and_version_work() {
    for (arg,expected) in [("--help","Usage:"),("--version","rustviews"),("--licenses","statsmodels")]{
        let result=Command::new(env!("CARGO_BIN_EXE_rustviews")).arg(arg).output().unwrap();
        assert!(result.status.success());
        assert!(String::from_utf8(result.stdout).unwrap().contains(expected));
    }
}

#[test]
fn panel_example_runs_end_to_end(){
 let out=Command::new(env!("CARGO_BIN_EXE_rustviews")).args(["run","examples/panel.prg"]).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
 assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stderr));
 let output=String::from_utf8(out.stdout).unwrap();
 for marker in ["pooled OLS","unit fixed effects","two-way cluster CR1","balanced random effects","lag_x"]{assert!(output.contains(marker),"missing {marker}");}
}

#[test]
fn gmm_example_runs_end_to_end(){
 let out=Command::new(env!("CARGO_BIN_EXE_rustviews")).args(["run","examples/gmm.prg"]).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
 assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stderr));
 let output=String::from_utf8(out.stdout).unwrap();
 for marker in ["GMM","hansen_j,","Anderson-Rubin HC0 test","rank_minimum_distance,","Dynamic panel difference GMM","serial-correlation moment tests"]{assert!(output.contains(marker),"missing {marker}");}
}

#[test]
fn wf2_and_workfile_objects_example_runs(){
 let out=Command::new(env!("CARGO_BIN_EXE_rustviews")).args(["run","examples/workfiles.prg"]).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
 assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stderr));
 let report=String::from_utf8(out.stdout).unwrap();
 assert!(report.contains("observations: 6"));
 assert!(report.contains("gdp,investment,original_gdp"));
}
