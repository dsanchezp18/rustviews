use rustviews::execute;

fn run(case: &str, csv: &str, equation: &str) -> Result<String, String> {
    let folder = std::env::temp_dir().join(format!("rustviews_ols_{case}"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("data.csv"), csv).unwrap();
    execute(&["wfopen data.csv".into(), equation.into()], folder.to_str().unwrap())
}

fn numbers(output: &str, label: &str) -> Vec<f64> {
    output.lines().find(|line| line.starts_with(label)).unwrap()
        .split(',').skip(1).map(|v| v.parse().unwrap()).collect()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-10 * expected.abs().max(1.0), "{actual} != {expected}");
}

#[test]
fn multiple_regression_matches_independent_numpy_reference() {
    // References: numpy.linalg.lstsq(X,y,rcond=None); conventional covariance
    // s² (X'X)^-1, s² = RSS/(n-k), centered R². Missing row excluded.
    let x = [1., 2., 4., 5., 7., 8., 12.];
    let z = [2., -1., 3., 0., 4., 8., 5.];
    let y = [4., 3., 9., 7., 15., 12., 20.];
    for (case, sx, sz, sy) in [("normal", 1., 1., 1.), ("extreme", 1e-200, 1e200, 1e100)] {
        let mut csv = String::from("x,z,y\n");
        for i in 0..x.len() {
            csv.push_str(&format!("{},{},{}\n", x[i]*sx, z[i]*sz, y[i]*sy));
        }
        csv.push_str("NA,1,2\n");
        let output = run(case, &csv, "ls y c x z").unwrap();
        assert!(output.contains("observations: 7"));
        let c = numbers(&output, "c,");
        let bx = numbers(&output, "x,");
        let bz = numbers(&output, "z,");
        close(c[0] / sy, 1.430225505871974);
        close(c[1] / sy, 1.5762228767965998);
        close(bx[0] / sy * sx, 1.4380548050945579);
        close(bx[1] / sy * sx, 0.32605376418898446);
        close(bz[0] / sy * sz, 0.1859182885813526);
        close(bz[1] / sy * sz, 0.40338691826743067);
        close(numbers(&output, "r_squared,")[0], 0.9121645570617286);
        close(numbers(&output, "se_of_regression,")[0] / sy, 2.2178333581545746);
    }
}

#[test]
fn singular_design_is_rejected() {
    let csv = "x,z,y\n1,2,4\n2,4,1\n3,6,8\n4,8,3\n";
    assert!(run("singular", csv, "ls y c x z").unwrap_err().contains("singular"));
}

#[test]
fn constant_response_has_undefined_centered_r_squared() {
    let output = run("constant", "x,y\n1,10\n2,10\n3,10\n4,10\n", "ls y c x").unwrap();
    assert!(numbers(&output, "r_squared,")[0].is_nan());
}
