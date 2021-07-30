use df_core::{DfError, DfResult, LatLon};

/// Computes lower-triangular Cholesky factor `L` such that `L * L^T = mat` (with tiny diagonal jitter fallback).
pub fn cholesky_lower(mat: &[Vec<f64>]) -> DfResult<Vec<Vec<f64>>> {
    let n = mat.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        if mat[i].len() != n {
            return Err(DfError::invalid_input("correlation matrix must be square"));
        }
        for j in 0..=i {
            let mut sum = mat[i][j];
            for k in 0..j {
                sum -= l[i][k] * l[j][k];
            }
            if i == j {
                if sum <= 1e-12 {
                    // Add minimal numerical jitter if nearly singular.
                    sum = 1e-9;
                }
                l[i][j] = sum.sqrt();
            } else {
                l[i][j] = sum / l[j][j].max(1e-9);
            }
        }
    }
    Ok(l)
}

/// Builds a positive-definite spatial correlation matrix over `points` using an exponential kernel
/// with correlation length `corr_length_m` and baseline nugget variance `1.0 - spatial_share`.
pub fn spatial_correlation_matrix(
    points: &[LatLon],
    corr_length_m: f64,
    spatial_share: f64,
) -> Vec<Vec<f64>> {
    let n = points.len();
    let len = corr_length_m.max(50.0);
    let share = spatial_share.clamp(0.0, 0.98);
    let mut mat = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let val = if i == j {
                1.0
            } else {
                let d = points[i].haversine_meters(points[j]);
                share * (-d / len).exp()
            };
            mat[i][j] = val;
            mat[j][i] = val;
        }
    }
    mat
}

/// Deterministic Box-Muller standard normal pairs from uniform samples in (0, 1).
pub fn normal_from_uniform(u1: f64, u2: f64) -> (f64, f64) {
    let u1_safe = u1.clamp(1e-12, 1.0 - 1e-12);
    let r = (-2.0 * u1_safe.ln()).sqrt();
    let theta = 2.0 * std::f64::consts::PI * u2;
    (r * theta.cos(), r * theta.sin())
}
