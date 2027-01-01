use rustviews::translate;

fn r(commands: &[&str]) -> Result<String, String> {
    translate(&commands.iter().map(|c| c.to_string()).collect::<Vec<_>>())
}

#[test]
fn series_lags_and_models() {
    let script = r(&[
        "wfopen data.csv",
        "series g = 100 * dlog(gdp)",
        "series high = gdp >= 100 and not cpi(-1) <> 2",
        "ls g c cpi(-1)",
    ])
    .unwrap();
    assert!(script.contains("mutate(g = 100 * (log(gdp) - dplyr::lag(log(gdp))))"));
    assert!(script.contains("mutate(high = gdp >= 100 & !(dplyr::lag(cpi, 1) != 2))"));
    assert!(script.contains("lm(g ~ I(dplyr::lag(cpi, 1)), data = data)"));
}

#[test]
fn what_cannot_be_translated_stops() {
    assert!(r(&["var v.ls 1 2 y x"]).is_err());
    assert!(r(&["series a = @obs(x)"]).is_err());
    assert!(r(&["smpl 2001 2002"]).is_err());
}

#[test]
fn sampled_mutation_checks_imported_columns_at_runtime() {
    let script = r(&["wfopen data.csv", "smpl @all if x", "series x = 42", "series new = x^2^3", "ls new c x", "smpl @all"]).unwrap();
    assert!(script.contains("is.finite(.value) & .value != 0"));
    assert!(script.contains("if (\"x\" %in% names(.env$data)) as.numeric(.data[[\"x\"]]) else NA_real_"));
    assert!(script.contains("(x^2)^3"));
    assert!(script.contains("subset = .rustviews_sample"));
    assert!(script.contains("select(-.rustviews_sample)"));
}

#[test]
fn invalid_models_and_names_are_rejected() {
    assert!(r(&["ls y"]).is_err());
    assert!(r(&["series bad name = 2"]).is_err());
}
