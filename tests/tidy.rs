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
