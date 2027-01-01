//! Sample descriptive statistics and Pearson correlations on complete rows.
fn fmt(value: f64) -> String {
    if value.is_finite() { value.to_string() } else { "NA".into() }
}

// Normalize before centering to avoid squaring values in their original units.
fn centered(values: &[f64]) -> (f64, f64, Vec<f64>) {
    let scale = values.iter().fold(0.0_f64, |a, v| a.max(v.abs()));
    let scale = if scale == 0.0 { 1.0 } else { scale };
    let mean = values.iter().map(|v| v / scale).sum::<f64>() / values.len() as f64;
    (scale, mean, values.iter().map(|v| v / scale - mean).collect())
}

pub fn describe(names: &[String], columns: &[Vec<f64>]) -> String {
    let n = columns[0].len();
    let mut report = format!("statistics: common sample\nobservations: {n}\nseries,mean,median,min,max,std_dev,skewness,kurtosis,jarque_bera,jb_p_value\n");
    for (name, values) in names.iter().zip(columns) {
        let (scale, mean, deviations) = centered(values);
        let m2 = deviations.iter().map(|v| v*v).sum::<f64>() / n as f64;
        let m3 = deviations.iter().map(|v| v.powi(3)).sum::<f64>() / n as f64;
        let m4 = deviations.iter().map(|v| v.powi(4)).sum::<f64>() / n as f64;
        let (skew, kurtosis) = if m2 > 0.0 { (m3 / m2.powf(1.5), m4 / (m2*m2)) } else { (f64::NAN, f64::NAN) };
        let jb = n as f64 / 6.0 * (skew*skew + (kurtosis - 3.0).powi(2)/4.0);
        let sd = if n > 1 { (m2 * n as f64 / (n-1) as f64).sqrt()*scale } else { f64::NAN };
        let mut sorted = values.clone();
        sorted.sort_by(f64::total_cmp);
        let median = if n % 2 == 0 { sorted[n/2-1]/2.0 + sorted[n/2]/2.0 } else { sorted[n/2] };
        let cells = [mean*scale, median, sorted[0], sorted[n-1], sd, skew, kurtosis, jb, (-jb/2.0).exp()];
        report.push_str(&format!("{name},{}\n", cells.into_iter().map(fmt).collect::<Vec<_>>().join(",")));
    }
    report.push('\n');
    report
}

pub fn correlation(names: &[String], columns: &[Vec<f64>]) -> String {
    let n = columns[0].len();
    let normalized: Vec<Vec<f64>> = columns.iter().map(|c| {
        let (_, _, mut d) = centered(c);
        let norm = d.iter().map(|v| v*v).sum::<f64>().sqrt();
        d.iter_mut().for_each(|v| *v /= norm);
        d
    }).collect();
    let mut report = format!("correlation: Pearson, common sample\nobservations: {n}\nseries,{}\n", names.join(","));
    for (name, a) in names.iter().zip(&normalized) {
        let row = normalized.iter().map(|b| fmt(a.iter().zip(b).map(|(x,y)| x*y).sum::<f64>().clamp(-1.0,1.0))).collect::<Vec<_>>();
        report.push_str(&format!("{name},{}\n", row.join(",")));
    }
    report.push('\n');
    report
}
