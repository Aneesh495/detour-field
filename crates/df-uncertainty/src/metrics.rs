use serde::{Deserialize, Serialize};

/// Calibrated summary of an arrival-duration distribution in seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrivalDistribution {
    pub sample_count: usize,
    pub mean_sec: f64,
    pub std_dev_sec: f64,
    pub p10_sec: f64,
    pub p25_sec: f64,
    pub p50_sec: f64,
    pub p75_sec: f64,
    pub p90_sec: f64,
    pub p95_sec: f64,
    pub cvar_90_sec: f64,
    pub missed_arrival_prob: f64,
}

impl ArrivalDistribution {
    /// Summarizes scenario travel durations against an optional time budget (`budget_sec`).
    pub fn from_samples(samples: &[f64], budget_sec: Option<f64>) -> Self {
        if samples.is_empty() {
            return Self {
                sample_count: 0,
                mean_sec: 0.0,
                std_dev_sec: 0.0,
                p10_sec: 0.0,
                p25_sec: 0.0,
                p50_sec: 0.0,
                p75_sec: 0.0,
                p90_sec: 0.0,
                p95_sec: 0.0,
                cvar_90_sec: 0.0,
                missed_arrival_prob: 0.0,
            };
        }

        let mut sorted = samples.to_vec();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = sorted.len() as f64;
        let mean_sec = sorted.iter().sum::<f64>() / n;
        let var = sorted
            .iter()
            .map(|x| {
                let d = x - mean_sec;
                d * d
            })
            .sum::<f64>()
            / n;

        let p90 = quantile_sorted(&sorted, 0.90);
        let tail_start = ((sorted.len() as f64) * 0.90).floor() as usize;
        let tail_slice = &sorted[tail_start.min(sorted.len() - 1)..];
        let cvar_90_sec = tail_slice.iter().sum::<f64>() / (tail_slice.len().max(1) as f64);

        let missed_arrival_prob = match budget_sec {
            Some(b) => {
                let misses = sorted.iter().filter(|&&t| t > b).count() as f64;
                misses / n
            }
            None => 0.0,
        };

        Self {
            sample_count: sorted.len(),
            mean_sec,
            std_dev_sec: var.sqrt(),
            p10_sec: quantile_sorted(&sorted, 0.10),
            p25_sec: quantile_sorted(&sorted, 0.25),
            p50_sec: quantile_sorted(&sorted, 0.50),
            p75_sec: quantile_sorted(&sorted, 0.75),
            p90_sec: p90,
            p95_sec: quantile_sorted(&sorted, 0.95),
            cvar_90_sec,
            missed_arrival_prob,
        }
    }

    /// Interpolates the requested quantile in [0.0, 1.0] from summary breakpoints.
    pub fn quantile(&self, q: f64) -> f64 {
        let qc = q.clamp(0.0, 1.0);
        if qc <= 0.10 {
            self.p10_sec
        } else if qc <= 0.50 {
            let t = (qc - 0.10) / 0.40;
            self.p10_sec + t * (self.p50_sec - self.p10_sec)
        } else if qc <= 0.90 {
            let t = (qc - 0.50) / 0.40;
            self.p50_sec + t * (self.p90_sec - self.p50_sec)
        } else {
            let t = (qc - 0.90) / 0.05;
            self.p90_sec + t.min(1.0) * (self.p95_sec - self.p90_sec)
        }
    }
}

fn quantile_sorted(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = q.clamp(0.0, 1.0) * ((sorted.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - (lo as f64);
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

/// Pinball quantile loss for calibration evaluation.
pub fn pinball_loss(actual: f64, predicted_q: f64, q: f64) -> f64 {
    let diff = actual - predicted_q;
    if diff >= 0.0 {
        q * diff
    } else {
        (q - 1.0) * diff
    }
}
