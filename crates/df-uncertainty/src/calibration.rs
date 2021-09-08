use serde::{Deserialize, Serialize};

use crate::metrics::{ArrivalDistribution, pinball_loss};

/// Calibration diagnostics measuring sharpness, empirical interval coverage, PIT uniformity, and CRPS.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalibrationSummary {
    pub observations: usize,
    pub coverage_80_pct: f64,
    pub mean_p10_p90_width_sec: f64,
    pub mean_crps_sec: f64,
    pub mean_pinball_p90_sec: f64,
    pub pit_bins_10: Vec<usize>,
}

/// Computes empirical Continuous Ranked Probability Score (CRPS) for an ensemble `samples` vs `observed`.
pub fn crps_empirical(samples: &[f64], observed: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let n = samples.len() as f64;
    let term1 = samples.iter().map(|&x| (x - observed).abs()).sum::<f64>() / n;
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // O(n log n) identity for (1 / 2n^2) * sum_{i,j} |x_i - x_j|
    let mut weighted_sum = 0.0;
    for (idx, &x) in sorted.iter().enumerate() {
        let coeff = (2 * idx as isize - samples.len() as isize + 1) as f64;
        weighted_sum += coeff * x;
    }
    let term2 = weighted_sum / (n * n);
    (term1 - term2).max(0.0)
}

/// Evaluates forecast calibration across paired `(ensemble_samples, observed_duration_sec)` records.
pub fn evaluate_calibration(pairs: &[(Vec<f64>, f64)]) -> CalibrationSummary {
    if pairs.is_empty() {
        return CalibrationSummary {
            observations: 0,
            coverage_80_pct: 0.0,
            mean_p10_p90_width_sec: 0.0,
            mean_crps_sec: 0.0,
            mean_pinball_p90_sec: 0.0,
            pit_bins_10: vec![0; 10],
        };
    }

    let mut covered_80 = 0usize;
    let mut width_sum = 0.0;
    let mut crps_sum = 0.0;
    let mut pinball_sum = 0.0;
    let mut pit_bins = vec![0usize; 10];

    for (samples, obs) in pairs {
        let dist = ArrivalDistribution::from_samples(samples, None);
        if *obs >= dist.p10_sec && *obs <= dist.p90_sec {
            covered_80 += 1;
        }
        width_sum += (dist.p90_sec - dist.p10_sec).max(0.0);
        crps_sum += crps_empirical(samples, *obs);
        pinball_sum += pinball_loss(*obs, dist.p90_sec, 0.90);

        let below = samples.iter().filter(|&&x| x <= *obs).count() as f64;
        let pit = (below / samples.len().max(1) as f64).clamp(0.0, 0.9999);
        let bin = (pit * 10.0).floor() as usize;
        pit_bins[bin.min(9)] += 1;
    }

    let n = pairs.len() as f64;
    CalibrationSummary {
        observations: pairs.len(),
        coverage_80_pct: covered_80 as f64 / n,
        mean_p10_p90_width_sec: width_sum / n,
        mean_crps_sec: crps_sum / n,
        mean_pinball_p90_sec: pinball_sum / n,
        pit_bins_10: pit_bins,
    }
}
