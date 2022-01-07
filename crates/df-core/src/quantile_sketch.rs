use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};

/// Streaming relative-error bounded quantile sketch (DDSketch style logarithmic bucketizer)
/// for route query latencies, cache timings, and trip telemetry without retaining raw histories.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DdSketch {
    alpha: f64,
    gamma: f64,
    log_gamma: f64,
    min_value: f64,
    max_value: f64,
    sum: f64,
    zero_count: u64,
    total_count: u64,
    bins: BTreeMap<i32, u64>,
}

impl DdSketch {
    /// Constructs a new sketch with bounded relative quantile error `alpha in [0.001, 0.25]`.
    pub fn new(alpha: f64) -> DfResult<Self> {
        if !alpha.is_finite() || alpha <= 0.0 || alpha >= 0.5 {
            return Err(DfError::new(
                ErrorCode::InvalidConfig,
                format!("DDSketch relative accuracy alpha={alpha} must lie in (0, 0.5)"),
            ));
        }
        let gamma = (1.0 + alpha) / (1.0 - alpha);
        Ok(Self {
            alpha,
            gamma,
            log_gamma: gamma.ln(),
            min_value: f64::INFINITY,
            max_value: f64::NEG_INFINITY,
            sum: 0.0,
            zero_count: 0,
            total_count: 0,
            bins: BTreeMap::new(),
        })
    }

    pub fn alpha(&self) -> f64 {
        self.alpha
    }

    pub fn count(&self) -> u64 {
        self.total_count
    }

    pub fn mean(&self) -> f64 {
        if self.total_count == 0 {
            0.0
        } else {
            self.sum / self.total_count as f64
        }
    }

    pub fn min(&self) -> Option<f64> {
        if self.total_count == 0 {
            None
        } else {
            Some(self.min_value)
        }
    }

    pub fn max(&self) -> Option<f64> {
        if self.total_count == 0 {
            None
        } else {
            Some(self.max_value)
        }
    }

    fn key_for(&self, v: f64) -> i32 {
        (v.ln() / self.log_gamma).ceil() as i32
    }

    fn value_for_key(&self, k: i32) -> f64 {
        let hi = self.gamma.powi(k);
        let lo = hi / self.gamma;
        0.5 * (hi + lo)
    }

    /// Inserts a non-negative finite observation (e.g., duration_ms, edge_delay_sec).
    pub fn add(&mut self, value: f64) -> DfResult<()> {
        if !value.is_finite() || value < 0.0 {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "DDSketch only accepts non-negative finite observations",
            ));
        }
        self.total_count += 1;
        self.sum += value;
        self.min_value = self.min_value.min(value);
        self.max_value = self.max_value.max(value);

        if value <= 1e-12 {
            self.zero_count += 1;
        } else {
            let k = self.key_for(value);
            *self.bins.entry(k).or_insert(0) += 1;
        }
        Ok(())
    }

    /// Merges another compatible `DdSketch` into `self`.
    pub fn merge(&mut self, other: &Self) -> DfResult<()> {
        if (self.alpha - other.alpha).abs() > 1e-9 {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "cannot merge DDSketch instances with differing alpha parameters",
            ));
        }
        if other.total_count == 0 {
            return Ok(());
        }
        if self.total_count == 0 {
            *self = other.clone();
            return Ok(());
        }
        self.total_count += other.total_count;
        self.zero_count += other.zero_count;
        self.sum += other.sum;
        self.min_value = self.min_value.min(other.min_value);
        self.max_value = self.max_value.max(other.max_value);
        for (&k, &cnt) in &other.bins {
            *self.bins.entry(k).or_insert(0) += cnt;
        }
        Ok(())
    }

    /// Evaluates approximate quantile `q in [0.0, 1.0]` within factor `1 +/- alpha`.
    pub fn quantile(&self, q: f64) -> Option<f64> {
        if self.total_count == 0 {
            return None;
        }
        let qc = q.clamp(0.0, 1.0);
        if qc == 0.0 {
            return Some(self.min_value);
        }
        if qc >= 1.0 {
            return Some(self.max_value);
        }
        let target_rank = (qc * (self.total_count as f64 - 1.0)).floor() as u64 + 1;
        if target_rank <= self.zero_count {
            return Some(0.0);
        }
        let mut cum = self.zero_count;
        for (&k, &cnt) in &self.bins {
            cum += cnt;
            if cum >= target_rank {
                return Some(self.value_for_key(k).clamp(self.min_value, self.max_value));
            }
        }
        Some(self.max_value)
    }

    /// Evaluates summary quantiles `(p50, p90, p99)`.
    pub fn summary_p50_p90_p99(&self) -> Option<(f64, f64, f64)> {
        Some((
            self.quantile(0.50)?,
            self.quantile(0.90)?,
            self.quantile(0.99)?,
        ))
    }
}
