use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

/// Non-parametric bootstrap confidence interval for a statistic (e.g., mean, P90, miss rate delta).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BootstrapInterval {
    pub point_estimate: f64,
    pub ci_low_95: f64,
    pub ci_high_95: f64,
    pub std_error: f64,
    pub bootstrap_replicates: usize,
}

/// Computes a 95% percentile bootstrap confidence interval for the sample mean of `values`.
pub fn bootstrap_mean_ci(values: &[f64], replicates: usize, seed: u64) -> BootstrapInterval {
    if values.is_empty() {
        return BootstrapInterval {
            point_estimate: 0.0,
            ci_low_95: 0.0,
            ci_high_95: 0.0,
            std_error: 0.0,
            bootstrap_replicates: 0,
        };
    }
    let n = values.len();
    let point = values.iter().sum::<f64>() / (n as f64);
    let reps = replicates.clamp(50, 4000);
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut boot_means = Vec::with_capacity(reps);

    for _ in 0..reps {
        let mut sum = 0.0;
        for _ in 0..n {
            let idx = rng.random_range(0..n);
            sum += values[idx];
        }
        boot_means.push(sum / (n as f64));
    }

    boot_means.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mean_b = boot_means.iter().sum::<f64>() / (reps as f64);
    let var_b = boot_means
        .iter()
        .map(|&m| {
            let d = m - mean_b;
            d * d
        })
        .sum::<f64>()
        / (reps as f64);

    let lo_idx = ((reps as f64) * 0.025).floor() as usize;
    let hi_idx = ((reps as f64) * 0.975).ceil() as usize;
    BootstrapInterval {
        point_estimate: point,
        ci_low_95: boot_means[lo_idx.min(reps - 1)],
        ci_high_95: boot_means[hi_idx.min(reps - 1)],
        std_error: var_b.sqrt(),
        bootstrap_replicates: reps,
    }
}

/// Computes paired-difference bootstrap CI (`treatment[i] - baseline[i]`).
pub fn bootstrap_paired_diff_ci(
    treatment: &[f64],
    baseline: &[f64],
    replicates: usize,
    seed: u64,
) -> BootstrapInterval {
    let n = treatment.len().min(baseline.len());
    let diffs: Vec<f64> = (0..n).map(|i| treatment[i] - baseline[i]).collect();
    bootstrap_mean_ci(&diffs, replicates, seed)
}
