//! Least squares by QR decomposition.

pub struct Fit {
    pub coefficients: Vec<f64>,
    pub std_errors: Vec<f64>,
    pub r_squared: f64,
    pub se_regression: f64,
}

// a column that keeps less than this share of its length after removing the
// other columns is treated as a combination of them
const COLLINEAR: f64 = 1e-10;

/// Fit `y` on the given columns, which include the constant if there is one.
pub fn fit(y: &[f64], columns: &[Vec<f64>]) -> Result<Fit, String> {
    let (n, k) = (y.len(), columns.len());
    if k == 0 || n <= k {
        return Err("not enough observations".into());
    }

    if columns.iter().any(|column| column.len() != n) {
        return Err("regressors have different observation counts".into());
    }
    if y.iter().chain(columns.iter().flatten()).any(|v| !v.is_finite()) {
        return Err("non-finite value in regression".into());
    }
    // Normalize each regressor and the response before QR. This avoids
    // overflow/underflow in sum-of-squares for differently scaled series.
    let scale = |values: &[f64]| values.iter().fold(0.0_f64, |a, v| a.max(v.abs()));
    let scales: Vec<f64> = columns.iter().map(|c| scale(c)).collect();
    if scales.contains(&0.0) {
        return Err("near singular matrix".into());
    }
    let y_scale = scale(y);
    let y_scale = if y_scale == 0.0 { 1.0 } else { y_scale };
    let y: Vec<f64> = y.iter().map(|v| v / y_scale).collect();
    let mut q: Vec<Vec<f64>> = columns.iter().zip(&scales)
        .map(|(column, scale)| column.iter().map(|v| v / scale).collect())
        .collect();
    // modified Gram-Schmidt: scaled columns = q * r
    let mut r = vec![vec![0.0; k]; k];
    for j in 0..k {
        let original = norm(&q[j]);
        for i in 0..j {
            r[i][j] = dot(&q[i], &q[j]);
            let (done, rest) = q.split_at_mut(j);
            for (value, basis) in rest[0].iter_mut().zip(&done[i]) {
                *value -= r[i][j] * basis;
            }
        }
        r[j][j] = norm(&q[j]);
        if r[j][j] <= original * COLLINEAR {
            return Err("near singular matrix".into());
        }
        let length = r[j][j];
        q[j].iter_mut().for_each(|value| *value /= length);
    }

    // solve r * b = q'y from the last coefficient up
    let mut remainder = y.to_vec();
    let mut projections = vec![0.0; k];
    for j in 0..k {
        projections[j] = dot(&q[j], &remainder);
        for (value, basis) in remainder.iter_mut().zip(&q[j]) {
            *value -= projections[j] * basis;
        }
    }
    let mut inverse = vec![vec![0.0; k]; k];
    for j in (0..k).rev() {
        inverse[j][j] = 1.0 / r[j][j];
        for column in j + 1..k {
            let total: f64 = (j + 1..=column).map(|i| r[j][i] * inverse[i][column]).sum();
            inverse[j][column] = -total / r[j][j];
        }
    }
    let coefficients: Vec<f64> = (0..k)
        .map(|j| (j..k).map(|i| inverse[j][i] * projections[i]).sum::<f64>() * y_scale / scales[j])
        .collect();

    let residual_sum = dot(&remainder, &remainder);
    let variance = residual_sum / (n - k) as f64;
    let mean = y.iter().sum::<f64>() / n as f64;
    let total_sum: f64 = y.iter().map(|v| (v - mean) * (v - mean)).sum();

    // (x'x)^-1 = r^-1 r^-1'
    let std_errors: Vec<f64> = inverse
        .iter()
        .zip(&scales)
        .map(|(row, scale)| (variance * dot(row, row)).sqrt() * y_scale / scale)
        .collect();
    let se_regression = variance.sqrt() * y_scale;
    if coefficients.iter().chain(&std_errors).any(|v| !v.is_finite()) || !se_regression.is_finite() {
        return Err("regression result is outside the numeric range".into());
    }

    Ok(Fit {
        coefficients,
        std_errors,
        // Centered R² is undefined when the response is constant.
        r_squared: if y.iter().all(|v| *v == y[0]) { f64::NAN } else { 1.0 - residual_sum / total_sum },
        se_regression,
    })
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}
