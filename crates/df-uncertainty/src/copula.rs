use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::correlation::{cholesky_lower, normal_from_uniform};

/// Generates correlated Student-t samples (`df` degrees of freedom) via Gaussian Cholesky factor
/// divided by an independent Chi-square scaling variable, capturing joint extreme tail disruptions.
pub fn sample_student_t_copula(
    corr_matrix: &[Vec<f64>],
    df: f64,
    num_samples: usize,
    seed: u64,
) -> Result<Vec<Vec<f64>>, String> {
    let n = corr_matrix.len();
    if n == 0 || df <= 2.0 {
        return Err("correlation matrix must be non-empty and df > 2.0".to_string());
    }
    let chol = cholesky_lower(corr_matrix).map_err(|e| e.to_string())?;
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let df_int = df.round().max(3.0) as usize;
    let mut out = Vec::with_capacity(num_samples);

    for _ in 0..num_samples {
        let mut z = vec![0.0; n];
        let mut i = 0;
        while i < n {
            let (z1, z2) = normal_from_uniform(rng.random::<f64>(), rng.random::<f64>());
            z[i] = z1;
            if i + 1 < n {
                z[i + 1] = z2;
            }
            i += 2;
        }
        let mut chi2 = 0.0;
        let mut k = 0;
        while k < df_int {
            let (c1, c2) = normal_from_uniform(rng.random::<f64>(), rng.random::<f64>());
            chi2 += c1 * c1;
            if k + 1 < df_int {
                chi2 += c2 * c2;
            }
            k += 2;
        }
        let scale = (df / chi2.max(1e-6)).sqrt();
        // Normalize variance by sqrt((df - 2) / df) to preserve unit marginal scale.
        let unit_norm = ((df - 2.0) / df).sqrt();
        let mut row = vec![0.0; n];
        for (ri, chol_row) in chol.iter().enumerate() {
            let mut acc = 0.0;
            for (cj, &zj) in z.iter().enumerate().take(ri + 1) {
                acc += chol_row[cj] * zj;
            }
            row[ri] = acc * scale * unit_norm;
        }
        out.push(row);
    }
    Ok(out)
}

/// Computes empirical Pearson correlation between two equal-length sample slices.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PairwiseCorrelationStats {
    pub pearson_r: f64,
    pub upper_tail_co_exceedance_prob: f64,
}

pub fn measure_pairwise_correlation(xs: &[f64], ys: &[f64]) -> PairwiseCorrelationStats {
    let n = xs.len().min(ys.len());
    if n < 3 {
        return PairwiseCorrelationStats {
            pearson_r: 0.0,
            upper_tail_co_exceedance_prob: 0.0,
        };
    }
    let nf = n as f64;
    let mx = xs[..n].iter().sum::<f64>() / nf;
    let my = ys[..n].iter().sum::<f64>() / nf;
    let mut num = 0.0;
    let mut vx = 0.0;
    let mut vy = 0.0;
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        num += dx * dy;
        vx += dx * dx;
        vy += dy * dy;
    }
    let denom = (vx * vy).sqrt();
    let pearson_r = if denom > 1e-12 { num / denom } else { 0.0 };

    let mut xs_sorted = xs[..n].to_vec();
    let mut ys_sorted = ys[..n].to_vec();
    xs_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    ys_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let q80_idx = ((n as f64) * 0.80).floor() as usize;
    let tx = xs_sorted[q80_idx.min(n - 1)];
    let ty = ys_sorted[q80_idx.min(n - 1)];
    let both_high = (0..n).filter(|&i| xs[i] >= tx && ys[i] >= ty).count();
    PairwiseCorrelationStats {
        pearson_r,
        upper_tail_co_exceedance_prob: both_high as f64 / nf,
    }
}
