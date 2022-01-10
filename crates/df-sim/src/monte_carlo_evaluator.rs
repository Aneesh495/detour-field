use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};

/// Variance-reduced antithetic paired comparison between candidate routing policies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AntitheticPolicyComparison {
    pub pair_count: usize,
    pub policy_a_mean_sec: f64,
    pub policy_b_mean_sec: f64,
    pub mean_diff_a_minus_b_sec: f64,
    pub paired_se_sec: f64,
    pub variance_reduction_ratio: f64,
    pub ci95_low_sec: f64,
    pub ci95_high_sec: f64,
    pub policy_a_statistically_faster: bool,
}

fn inverse_lognormal_sample(u: f64, mu: f64, sigma: f64, shift: f64) -> f64 {
    let uc = u.clamp(1e-6, 1.0 - 1e-6);
    // Acklam/Beasley rational approximation of Phi^-1(uc)
    let sign = if uc < 0.5 { -1.0 } else { 1.0 };
    let p = if uc < 0.5 { uc } else { 1.0 - uc };
    let t = (-2.0 * p.ln()).sqrt();
    let num = 2.515_517 + 0.802_853 * t + 0.010_328 * t * t;
    let den = 1.0 + 1.432_788 * t + 0.189_269 * t * t + 0.001_308 * t * t * t;
    let z = sign * (t - num / den);
    shift + (mu + sigma * z).exp()
}

/// Evaluates paired duration difference `(Policy A - Policy B)` using antithetic uniform draws
/// `(u, 1 - u)` to reduce Monte Carlo estimator variance on skewed highway congestion distributions.
#[allow(clippy::too_many_arguments)]
pub fn run_antithetic_policy_evaluation(
    pair_count: usize,
    mu_a: f64,
    sigma_a: f64,
    shift_a: f64,
    mu_b: f64,
    sigma_b: f64,
    shift_b: f64,
    seed: u64,
) -> DfResult<AntitheticPolicyComparison> {
    if pair_count < 16 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "antithetic policy evaluation requires >= 16 pairs",
        ));
    }
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut pair_diffs = Vec::with_capacity(pair_count);
    let mut raw_diffs = Vec::with_capacity(pair_count);
    let mut sum_a = 0.0;
    let mut sum_b = 0.0;

    for _ in 0..pair_count {
        let u: f64 = rng.random_range(1e-5..1.0 - 1e-5);
        let ua = u;
        let ub = 1.0 - u;

        let a1 = inverse_lognormal_sample(ua, mu_a, sigma_a, shift_a);
        let a2 = inverse_lognormal_sample(ub, mu_a, sigma_a, shift_a);
        let b1 = inverse_lognormal_sample(ua, mu_b, sigma_b, shift_b);
        let b2 = inverse_lognormal_sample(ub, mu_b, sigma_b, shift_b);

        sum_a += 0.5 * (a1 + a2);
        sum_b += 0.5 * (b1 + b2);
        pair_diffs.push(0.5 * ((a1 - b1) + (a2 - b2)));
        raw_diffs.push(a1 - b1);
    }

    let n = pair_count as f64;
    let mean_diff: f64 = pair_diffs.iter().sum::<f64>() / n;
    let var_antithetic: f64 = pair_diffs
        .iter()
        .map(|d| (d - mean_diff).powi(2))
        .sum::<f64>()
        / (n - 1.0);
    let mean_raw: f64 = raw_diffs.iter().sum::<f64>() / n;
    let var_raw: f64 = raw_diffs
        .iter()
        .map(|d| (d - mean_raw).powi(2))
        .sum::<f64>()
        / (n - 1.0);

    let se = (var_antithetic / n).max(1e-12).sqrt();
    let half_w = 1.96 * se;
    let ci95_low = mean_diff - half_w;
    let ci95_high = mean_diff + half_w;
    let variance_reduction_ratio = if var_antithetic > 1e-12 {
        (var_raw / var_antithetic).max(1.0)
    } else {
        1.0
    };

    Ok(AntitheticPolicyComparison {
        pair_count,
        policy_a_mean_sec: sum_a / n,
        policy_b_mean_sec: sum_b / n,
        mean_diff_a_minus_b_sec: mean_diff,
        paired_se_sec: se,
        variance_reduction_ratio,
        ci95_low_sec: ci95_low,
        ci95_high_sec: ci95_high,
        policy_a_statistically_faster: ci95_high < 0.0,
    })
}
