use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};

/// Fitted Generalized Pareto Distribution (GPD) over extreme delay exceedances `Y = X - u > 0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GeneralizedParetoFit {
    pub threshold_u: f64,
    pub scale_sigma: f64,
    pub shape_xi: f64,
    pub tail_fraction: f64,
    pub total_samples: usize,
    pub exceedance_count: usize,
}

/// Tail risk return-level report across exceedance probabilities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TailReturnProfile {
    pub fit: GeneralizedParetoFit,
    pub return_p95: f64,
    pub return_p99: f64,
    pub expected_shortfall_p99: f64,
    pub is_heavy_tailed: bool,
}

/// Evaluates empirical quantile using linear interpolation on a sorted slice.
fn sorted_quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = q.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

impl GeneralizedParetoFit {
    /// Fits a Generalized Pareto tail using Probability Weighted Moments (Hosking & Wallis, 1987)
    /// above threshold quantile `threshold_quantile` (typically `0.80`..`0.90`).
    pub fn fit_peaks_over_threshold(samples: &[f64], threshold_quantile: f64) -> DfResult<Self> {
        if samples.len() < 12 {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "GPD tail fitting requires at least 12 duration samples",
            ));
        }
        let mut sorted: Vec<f64> = samples.iter().copied().filter(|v| v.is_finite()).collect();
        if sorted.len() < 12 {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "insufficient finite samples for GPD fitting",
            ));
        }
        sorted.sort_by(f64::total_cmp);

        let q = threshold_quantile.clamp(0.5, 0.95);
        let threshold_u = sorted_quantile(&sorted, q);
        let mut exceedances: Vec<f64> = sorted
            .iter()
            .filter_map(|&v| {
                if v > threshold_u {
                    Some(v - threshold_u)
                } else {
                    None
                }
            })
            .collect();

        if exceedances.len() < 4 {
            // Fall back to top-25% exceedances if upper quantiles tie tightly.
            let cutoff_idx = (sorted.len() * 3) / 4;
            let u_fb = sorted[cutoff_idx];
            exceedances = sorted
                .iter()
                .filter_map(|&v| if v > u_fb { Some(v - u_fb) } else { None })
                .collect();
            if exceedances.len() < 3 {
                return Ok(Self {
                    threshold_u,
                    scale_sigma: 1.0,
                    shape_xi: 0.0,
                    tail_fraction: (exceedances.len() as f64 / sorted.len() as f64).max(0.05),
                    total_samples: sorted.len(),
                    exceedance_count: exceedances.len(),
                });
            }
            return Self::from_exceedances(u_fb, sorted.len(), &exceedances);
        }

        Self::from_exceedances(threshold_u, sorted.len(), &exceedances)
    }

    fn from_exceedances(
        threshold_u: f64,
        total_samples: usize,
        sorted_exceedances: &[f64],
    ) -> DfResult<Self> {
        let k = sorted_exceedances.len();
        let kf = k as f64;
        // First PWM moment a_0 = mean(Y); weighted first order a_1 = mean(Y_i * (1 - p_i)).
        let mut a0 = 0.0;
        let mut a1 = 0.0;
        for (i, &y) in sorted_exceedances.iter().enumerate() {
            let p_i = ((i as f64) + 0.35) / kf;
            a0 += y;
            a1 += y * (1.0 - p_i);
        }
        a0 /= kf;
        a1 /= kf;

        let denom = (a0 - a1).max(1e-6);
        let raw_xi = 2.0 - a0 / denom;
        let shape_xi = raw_xi.clamp(-0.45, 0.45);
        let raw_sigma = (2.0 * a0 * a1) / denom;
        let scale_sigma = raw_sigma.max(1e-3);

        Ok(Self {
            threshold_u,
            scale_sigma,
            shape_xi,
            tail_fraction: (kf / total_samples.max(1) as f64).clamp(1e-4, 1.0),
            total_samples,
            exceedance_count: k,
        })
    }

    /// Evaluates full unconditional return-level quantile `Q(p)` for extreme probability `p >= 1 - tail_fraction`.
    pub fn return_level(&self, p: f64) -> f64 {
        let p_clamped = p.clamp(0.0, 0.9999);
        let exceed_prob = 1.0 - p_clamped;
        if exceed_prob >= self.tail_fraction {
            return self.threshold_u;
        }
        let ratio = (exceed_prob / self.tail_fraction).max(1e-9);
        if self.shape_xi.abs() < 1e-6 {
            self.threshold_u - self.scale_sigma * ratio.ln()
        } else {
            self.threshold_u
                + (self.scale_sigma / self.shape_xi) * (ratio.powf(-self.shape_xi) - 1.0)
        }
    }

    /// Computes closed-form GPD Expected Shortfall `E[X | X >= Q(p)]` for `xi < 1`.
    pub fn expected_shortfall(&self, p: f64) -> f64 {
        let q = self.return_level(p);
        let denom = (1.0 - self.shape_xi).max(0.05);
        let var_exceed = (q - self.threshold_u).max(0.0);
        q + (self.scale_sigma + self.shape_xi * var_exceed) / denom
    }

    /// Evaluates cumulative probability `P(X <= x)` conditioned on exceeding `threshold_u`.
    pub fn cdf_above_threshold(&self, x: f64) -> f64 {
        if x <= self.threshold_u {
            return 1.0 - self.tail_fraction;
        }
        let y = x - self.threshold_u;
        let cond_sf = if self.shape_xi.abs() < 1e-6 {
            (-y / self.scale_sigma).exp()
        } else {
            let arg = 1.0 + self.shape_xi * y / self.scale_sigma;
            if arg <= 0.0 {
                0.0
            } else {
                arg.powf(-1.0 / self.shape_xi)
            }
        };
        (1.0 - self.tail_fraction * cond_sf).clamp(0.0, 1.0)
    }
}

/// Evaluates tail risk profile (`P95`, `P99`, `ES99`) for heavy bridge/tunnel delay regimes.
pub fn analyze_extreme_delay_tail(samples: &[f64]) -> DfResult<TailReturnProfile> {
    let fit = GeneralizedParetoFit::fit_peaks_over_threshold(samples, 0.80)?;
    let return_p95 = fit.return_level(0.95);
    let return_p99 = fit.return_level(0.99);
    let expected_shortfall_p99 = fit.expected_shortfall(0.99);
    let is_heavy_tailed = fit.shape_xi > 0.05;
    Ok(TailReturnProfile {
        fit,
        return_p95,
        return_p99,
        expected_shortfall_p99,
        is_heavy_tailed,
    })
}
