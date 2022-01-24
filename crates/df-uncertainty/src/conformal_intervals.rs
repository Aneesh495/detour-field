use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};

/// Finite-sample distribution-free Split Conformal Quantile Regression calibration offset.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConformalQuantileCalibrator {
    pub alpha: f64,
    pub sample_count: usize,
    pub conformal_margin_sec: f64,
    pub empirical_calibration_coverage: f64,
}

/// Calibrated arrival prediction interval guaranteeing distribution-free `>= 1 - alpha` coverage.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConformalArrivalInterval {
    pub lower_sec: f64,
    pub upper_sec: f64,
    pub margin_applied_sec: f64,
    pub target_coverage: f64,
}

/// Calibrates a conformal prediction margin `Q_hat` from held-out triples `(raw_low, raw_high, y_true)`
/// using standard Romano et al. (2019) CQR nonconformity score `s_i = max(raw_low - y_i, y_i - raw_high)`.
pub fn calibrate_cqr_intervals(
    calib_triples: &[(f64, f64, f64)],
    miscoverage_alpha: f64,
) -> DfResult<ConformalQuantileCalibrator> {
    if calib_triples.len() < 10 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "conformal calibration requires at least 10 held-out observations",
        ));
    }
    let alpha = miscoverage_alpha.clamp(0.01, 0.49);
    let mut scores: Vec<f64> = calib_triples
        .iter()
        .map(|&(lo, hi, y)| (lo - y).max(y - hi))
        .collect();
    scores.sort_by(f64::total_cmp);

    let n = scores.len();
    let q_level = (((1.0 - alpha) * (n as f64 + 1.0)).ceil() / (n as f64)).clamp(0.0, 1.0);
    let idx = ((q_level * (n - 1) as f64).ceil() as usize).min(n - 1);
    let margin = scores[idx].max(0.0);

    let covered = calib_triples
        .iter()
        .filter(|&&(lo, hi, y)| y >= (lo - margin) && y <= (hi + margin))
        .count();

    Ok(ConformalQuantileCalibrator {
        alpha,
        sample_count: n,
        conformal_margin_sec: margin,
        empirical_calibration_coverage: covered as f64 / n as f64,
    })
}

impl ConformalQuantileCalibrator {
    /// Expands a raw ensemble interval `(raw_low_sec, raw_high_sec)` with the calibrated margin.
    pub fn apply(&self, raw_low_sec: f64, raw_high_sec: f64) -> ConformalArrivalInterval {
        let lower_sec = (raw_low_sec - self.conformal_margin_sec).max(0.0);
        let upper_sec = (raw_high_sec + self.conformal_margin_sec).max(lower_sec);
        ConformalArrivalInterval {
            lower_sec,
            upper_sec,
            margin_applied_sec: self.conformal_margin_sec,
            target_coverage: 1.0 - self.alpha,
        }
    }
}
