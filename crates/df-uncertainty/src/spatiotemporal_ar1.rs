use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, LatLon};

use crate::correlation::{cholesky_lower, normal_from_uniform, spatial_correlation_matrix};

/// Discrete-time spatially & temporally correlated congestion AR(1) field simulation:
/// `X_{t+1} = phi * X_t + sqrt(1 - phi^2) * L * Z_t`, preserving stationary covariance `L * L^T`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatiotemporalCongestionField {
    pub edge_count: usize,
    pub step_count: usize,
    pub ar1_phi: f64,
    pub correlation_length_m: f64,
    /// Multipliers indexed `[step_idx][edge_idx]` (>= 0.35).
    pub delay_factors: Vec<Vec<f64>>,
    pub lag_1_empirical_autocorr: f64,
}

/// Generates a stationary spatially-correlated AR(1) congestion delay multiplier trajectory
/// over `anchors.len()` road links across `steps` discrete time horizons.
pub fn simulate_spatiotemporal_ar1_field(
    anchors: &[LatLon],
    steps: usize,
    ar1_phi: f64,
    correlation_length_m: f64,
    volatility_sigma: f64,
    seed: u64,
) -> DfResult<SpatiotemporalCongestionField> {
    if anchors.is_empty() || steps < 2 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "spatiotemporal AR(1) requires >= 1 anchor and >= 2 time steps",
        ));
    }

    let phi = ar1_phi.clamp(0.0, 0.98);
    let sigma = volatility_sigma.clamp(0.02, 0.8);
    let n = anchors.len();
    let cov = spatial_correlation_matrix(anchors, correlation_length_m, 0.05);
    let chol = cholesky_lower(&cov)?;
    let innovation_scale = (1.0 - phi * phi).max(0.0).sqrt();

    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut raw_z_history = vec![vec![0.0; n]; steps];
    let mut delay_factors = Vec::with_capacity(steps);

    let draw_correlated = |rng: &mut ChaCha8Rng| -> Vec<f64> {
        let std_normals: Vec<f64> = (0..n)
            .map(|_| {
                let u1: f64 = rng.random_range(1e-6..1.0 - 1e-6);
                let u2: f64 = rng.random_range(1e-6..1.0 - 1e-6);
                normal_from_uniform(u1, u2).0
            })
            .collect();
        let mut out = vec![0.0; n];
        for i in 0..n {
            let mut sum = 0.0;
            for (j, &sn) in std_normals.iter().enumerate().take(i + 1) {
                sum += chol[i][j] * sn;
            }
            out[i] = sum;
        }
        out
    };

    // Initialize at stationary distribution X_0 = L * Z_0.
    let mut state = draw_correlated(&mut rng);
    for (t, slot) in raw_z_history.iter_mut().enumerate().take(steps) {
        if t > 0 {
            let eps = draw_correlated(&mut rng);
            for i in 0..n {
                state[i] = phi * state[i] + innovation_scale * eps[i];
            }
        }
        *slot = state.clone();
        let step_factors: Vec<f64> = state
            .iter()
            .map(|&z| (sigma * z).exp().clamp(0.75, 2.8))
            .collect();
        delay_factors.push(step_factors);
    }

    // Measure empirical lag-1 temporal autocorrelation on node 0 (or average across nodes).
    let mut num = 0.0;
    let mut den = 0.0;
    for i in 0..n {
        let mean_i: f64 = raw_z_history.iter().map(|r| r[i]).sum::<f64>() / steps as f64;
        for t in 0..(steps - 1) {
            num += (raw_z_history[t][i] - mean_i) * (raw_z_history[t + 1][i] - mean_i);
        }
        for r in &raw_z_history {
            den += (r[i] - mean_i).powi(2);
        }
    }
    let lag_1_empirical_autocorr = if den > 1e-9 {
        (num / den).clamp(-1.0, 1.0)
    } else {
        0.0
    };

    Ok(SpatiotemporalCongestionField {
        edge_count: n,
        step_count: steps,
        ar1_phi: phi,
        correlation_length_m,
        delay_factors,
        lag_1_empirical_autocorr,
    })
}
