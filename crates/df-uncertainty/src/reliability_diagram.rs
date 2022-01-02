use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};

/// Single calibration bin comparing forecasted exceedance probability against empirical frequency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReliabilityBin {
    pub bin_index: usize,
    pub prob_low: f64,
    pub prob_high: f64,
    pub count: usize,
    pub mean_predicted_prob: f64,
    pub empirical_frequency: f64,
    pub abs_calibration_error: f64,
}

/// Combined PIT uniformness + reliability curve diagnostics for ensemble forecasts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleReliabilityReport {
    pub observation_count: usize,
    pub ece_expected_calibration_error: f64,
    pub mce_max_calibration_error: f64,
    pub pit_ks_discrepancy: f64,
    pub pit_histogram: Vec<usize>,
    pub reliability_bins: Vec<ReliabilityBin>,
}

/// Evaluates Expected Calibration Error (ECE), Maximum Calibration Error (MCE), and
/// Probability Integral Transform (PIT) KS uniformity across paired forecast/outcome observations.
pub fn evaluate_reliability_and_pit(
    prob_observations: &[(f64, bool)],
    pit_values: &[f64],
    num_bins: usize,
) -> DfResult<EnsembleReliabilityReport> {
    if prob_observations.is_empty() || pit_values.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "reliability evaluation requires non-empty observation vectors",
        ));
    }

    let b = num_bins.clamp(4, 20);
    let mut bin_sum_p = vec![0.0; b];
    let mut bin_sum_y = vec![0.0; b];
    let mut bin_cnt = vec![0usize; b];

    for &(p_raw, y_bool) in prob_observations {
        let p = p_raw.clamp(0.0, 1.0);
        let idx = ((p * b as f64).floor() as usize).min(b - 1);
        bin_cnt[idx] += 1;
        bin_sum_p[idx] += p;
        if y_bool {
            bin_sum_y[idx] += 1.0;
        }
    }

    let n = prob_observations.len() as f64;
    let mut ece = 0.0;
    let mut mce = 0.0_f64;
    let mut reliability_bins = Vec::with_capacity(b);

    for i in 0..b {
        let c = bin_cnt[i];
        let low = i as f64 / b as f64;
        let high = (i + 1) as f64 / b as f64;
        let (mean_p, emp_f, err) = if c > 0 {
            let mp = bin_sum_p[i] / c as f64;
            let ef = bin_sum_y[i] / c as f64;
            let diff = (mp - ef).abs();
            ece += (c as f64 / n) * diff;
            mce = mce.max(diff);
            (mp, ef, diff)
        } else {
            (0.5 * (low + high), 0.0, 0.0)
        };
        reliability_bins.push(ReliabilityBin {
            bin_index: i,
            prob_low: low,
            prob_high: high,
            count: c,
            mean_predicted_prob: mean_p,
            empirical_frequency: emp_f,
            abs_calibration_error: err,
        });
    }

    // PIT histogram & Kolmogorov-Smirnov distance against Uniform(0, 1).
    let mut pit_hist = vec![0usize; b];
    let mut sorted_pit: Vec<f64> = pit_values.iter().map(|v| v.clamp(0.0, 1.0)).collect();
    sorted_pit.sort_by(f64::total_cmp);

    let mut ks_max = 0.0_f64;
    let m = sorted_pit.len() as f64;
    for (idx, &u) in sorted_pit.iter().enumerate() {
        let h_idx = ((u * b as f64).floor() as usize).min(b - 1);
        pit_hist[h_idx] += 1;
        let emp_cdf_hi = (idx + 1) as f64 / m;
        let emp_cdf_lo = idx as f64 / m;
        ks_max = ks_max
            .max((emp_cdf_hi - u).abs())
            .max((u - emp_cdf_lo).abs());
    }

    Ok(EnsembleReliabilityReport {
        observation_count: prob_observations.len(),
        ece_expected_calibration_error: ece,
        mce_max_calibration_error: mce,
        pit_ks_discrepancy: ks_max,
        pit_histogram: pit_hist,
        reliability_bins,
    })
}
