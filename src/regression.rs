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
    if n <= k {
        return Err("not enough observations".into());
    }

    // modified Gram-Schmidt: columns = q * r
    let mut q: Vec<Vec<f64>> = columns.to_vec();
    let mut r = vec![vec![0.0; k]; k];
    for j in 0..k {
        let original = norm(&columns[j]);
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
        .map(|j| (j..k).map(|i| inverse[j][i] * projections[i]).sum())
        .collect();

    let residual_sum = dot(&remainder, &remainder);
    let variance = residual_sum / (n - k) as f64;
    let mean = y.iter().sum::<f64>() / n as f64;
    let total_sum: f64 = y.iter().map(|v| (v - mean) * (v - mean)).sum();

    // (x'x)^-1 = r^-1 r^-1'
    let std_errors = inverse
        .iter()
        .map(|row| (variance * dot(row, row)).sqrt())
        .collect();

    Ok(Fit {
        coefficients,
        std_errors,
        r_squared: 1.0 - residual_sum / total_sum,
        se_regression: variance.sqrt(),
    })
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}
