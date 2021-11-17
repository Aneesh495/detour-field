use serde::{Deserialize, Serialize};

/// Analytical shifted log-normal moment matching summary for fast quantile bounding.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShiftedLogNormalFit {
    pub shift_sec: f64,
    pub mu: f64,
    pub sigma: f64,
}

impl ShiftedLogNormalFit {
    /// Fits `(shift, mu, sigma)` to empirical `(mean, std_dev, skew)` of travel durations.
    pub fn fit_moments(mean_sec: f64, std_sec: f64, skewness: f64) -> Self {
        let s = std_sec.max(1e-3);
        let g = skewness.clamp(0.15, 2.5);
        // Fenton-Wilkinson / shifted lognormal moment inversion via positive root for w = exp(sigma^2).
        let term = (1.0 + 0.5 * g * g + g * (1.0 + 0.25 * g * g).sqrt()).cbrt();
        let eta = term + 1.0 / term - 1.0;
        let sigma_sq = (eta).max(1.0 + 1e-4).ln();
        let sigma = sigma_sq.sqrt();
        let scale = s / (eta - 1.0).max(1e-6).sqrt();
        let mu = scale.max(1e-3).ln() - 0.5 * sigma_sq;
        let shift_sec = (mean_sec - scale).max(0.0);

        Self {
            shift_sec,
            mu,
            sigma,
        }
    }

    /// Evaluates analytical quantile for standard normal z-score `z` (e.g., `z = 1.2816` for P90).
    pub fn quantile_for_z(self, z: f64) -> f64 {
        self.shift_sec + (self.mu + self.sigma * z).exp()
    }
}

/// Computes sample mean, std-dev, and skewness of a duration vector.
pub fn sample_first_three_moments(samples: &[f64]) -> (f64, f64, f64) {
    let n = samples.len();
    if n < 2 {
        return (samples.first().copied().unwrap_or(0.0), 0.0, 0.5);
    }
    let nf = n as f64;
    let mean = samples.iter().sum::<f64>() / nf;
    let mut m2 = 0.0;
    let mut m3 = 0.0;
    for &x in samples {
        let d = x - mean;
        m2 += d * d;
        m3 += d * d * d;
    }
    let var = (m2 / nf).max(1e-9);
    let std = var.sqrt();
    let skew = (m3 / nf) / (std * std * std);
    (mean, std, skew)
}
