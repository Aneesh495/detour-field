use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};

/// Output of Ledoit-Wolf linear covariance shrinkage toward a scaled diagonal target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShrunkCovarianceResult {
    pub covariance: Vec<Vec<f64>>,
    pub shrinkage_intensity: f64,
    pub trace_variance: f64,
    pub min_diagonal: f64,
    pub max_diagonal: f64,
}

/// Computes empirical sample covariance matrix across `samples_by_obs[obs_idx][dim]`.
pub fn sample_covariance_matrix(samples_by_obs: &[Vec<f64>]) -> DfResult<Vec<Vec<f64>>> {
    let n = samples_by_obs.len();
    if n < 2 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "sample covariance requires at least 2 observations",
        ));
    }
    let p = samples_by_obs[0].len();
    if p == 0 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "covariance dimension cannot be zero",
        ));
    }
    for row in samples_by_obs {
        if row.len() != p {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "inconsistent sample vector width in covariance estimation",
            ));
        }
    }

    let mut means = vec![0.0; p];
    for row in samples_by_obs {
        for (j, &val) in row.iter().enumerate() {
            means[j] += val;
        }
    }
    for m in &mut means {
        *m /= n as f64;
    }

    let mut cov = vec![vec![0.0; p]; p];
    for row in samples_by_obs {
        for i in 0..p {
            let di = row[i] - means[i];
            for j in i..p {
                let dj = row[j] - means[j];
                cov[i][j] += di * dj;
            }
        }
    }
    let denom = (n - 1) as f64;
    for i in 0..p {
        for j in i..p {
            cov[i][j] /= denom;
            cov[j][i] = cov[i][j];
        }
    }
    Ok(cov)
}

/// Estimates optimal Ledoit-Wolf shrinkage `delta* in [0, 1]` blending sample covariance `S`
/// with isotropic scaled identity target `mu * I` so high-dimensional corridor covariance stays PD.
pub fn ledoit_wolf_shrinkage(samples_by_obs: &[Vec<f64>]) -> DfResult<ShrunkCovarianceResult> {
    let sample_cov = sample_covariance_matrix(samples_by_obs)?;
    let n = samples_by_obs.len();
    let p = sample_cov.len();

    let mut means = vec![0.0; p];
    for row in samples_by_obs {
        for (j, &v) in row.iter().enumerate() {
            means[j] += v;
        }
    }
    for m in &mut means {
        *m /= n as f64;
    }

    let trace: f64 = (0..p).map(|i| sample_cov[i][i]).sum();
    let mu = (trace / p as f64).max(1e-8);

    // Squared Frobenius distance ||S - mu * I||_F^2.
    let mut gamma_sq = 0.0;
    for (i, row) in sample_cov.iter().enumerate() {
        for (j, &val) in row.iter().enumerate() {
            let target = if i == j { mu } else { 0.0 };
            gamma_sq += (val - target).powi(2);
        }
    }

    // Empirical asymptotic variance of entries S_ij across observations.
    let mut pi_sum = 0.0;
    for row in samples_by_obs {
        let mut norm_err_sq = 0.0;
        for i in 0..p {
            let di = row[i] - means[i];
            for j in 0..p {
                let prod = di * (row[j] - means[j]) - sample_cov[i][j];
                norm_err_sq += prod * prod;
            }
        }
        pi_sum += norm_err_sq;
    }
    let nf = n as f64;
    let delta = if gamma_sq > 1e-12 {
        (pi_sum / (nf * nf * gamma_sq)).clamp(0.0, 1.0)
    } else {
        1.0
    };

    let mut shrunk = vec![vec![0.0; p]; p];
    let mut min_diag = f64::INFINITY;
    let mut max_diag = f64::NEG_INFINITY;
    for i in 0..p {
        for j in 0..p {
            let target = if i == j { mu } else { 0.0 };
            let val = (1.0 - delta) * sample_cov[i][j] + delta * target;
            shrunk[i][j] = if i == j { val.max(1e-6) } else { val };
        }
        min_diag = min_diag.min(shrunk[i][i]);
        max_diag = max_diag.max(shrunk[i][i]);
    }

    Ok(ShrunkCovarianceResult {
        covariance: shrunk,
        shrinkage_intensity: delta,
        trace_variance: trace,
        min_diagonal: min_diag,
        max_diagonal: max_diag,
    })
}

/// Converts any symmetric covariance matrix to a clean correlation matrix in `[-1, 1]`.
pub fn covariance_to_correlation(cov: &[Vec<f64>]) -> DfResult<Vec<Vec<f64>>> {
    let p = cov.len();
    if p == 0 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "empty covariance matrix",
        ));
    }
    let stds: Vec<f64> = (0..p).map(|i| cov[i][i].max(1e-9).sqrt()).collect();
    let mut corr = vec![vec![0.0; p]; p];
    for i in 0..p {
        for j in 0..p {
            corr[i][j] = if i == j {
                1.0
            } else {
                (cov[i][j] / (stds[i] * stds[j])).clamp(-1.0, 1.0)
            };
        }
    }
    Ok(corr)
}
