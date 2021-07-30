use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use df_core::{DfResult, EpochSec, LatLon};
use df_osm::{RoadClass, RoadGraph};
use df_overlay::OverlayRevision;

use crate::correlation::{cholesky_lower, normal_from_uniform, spatial_correlation_matrix};

/// Correlated travel-time and disruption scenario ensemble across a RoadGraph + OverlayRevision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioEnsemble {
    pub num_scenarios: usize,
    pub seed: u64,
    pub graph_revision_sha256: String,
    pub overlay_revision_sha256: String,
    /// Per-edge scenario travel-time multiplier (num_edges x num_scenarios).
    /// Stored flat as `edge_idx * num_scenarios + scenario_idx` for cache-friendly lookups.
    pub edge_multipliers: Vec<f64>,
    /// Per-edge additive delay seconds per scenario (num_edges x num_scenarios).
    pub edge_extra_delays_sec: Vec<f64>,
    pub num_edges: usize,
}

impl ScenarioEnsemble {
    /// Generates `num_scenarios` spatially and corridor-correlated delay scenarios.
    /// Neighboring edges share spatial anchor factors + active work-zone spillback shocks.
    pub fn generate(
        graph: &RoadGraph,
        overlays: &OverlayRevision,
        departure_epoch: EpochSec,
        num_scenarios: usize,
        seed: u64,
    ) -> DfResult<Self> {
        let s_count = num_scenarios.clamp(4, 512);
        let n_edges = graph.edges.len();
        if n_edges == 0 {
            return Ok(Self {
                num_scenarios: s_count,
                seed,
                graph_revision_sha256: graph.graph_revision_sha256.clone(),
                overlay_revision_sha256: overlays.overlay_revision_sha256.clone(),
                edge_multipliers: Vec::new(),
                edge_extra_delays_sec: Vec::new(),
                num_edges: 0,
            });
        }

        // Select up to 16 spatial anchor points evenly across graph edge midpoints.
        let mut midpoints: Vec<LatLon> = Vec::with_capacity(n_edges);
        for e in &graph.edges {
            let mid = e.geometry[e.geometry.len() / 2];
            midpoints.push(mid);
        }
        let anchor_count = n_edges.min(16);
        let mut anchors = Vec::with_capacity(anchor_count);
        for k in 0..anchor_count {
            let idx = (k * n_edges) / anchor_count;
            anchors.push(midpoints[idx]);
        }
        let anchor_cov = spatial_correlation_matrix(&anchors, 2_500.0, 0.85);
        let chol = cholesky_lower(&anchor_cov)?;

        // Seed deterministically with explicit seed + overlay revision hash prefix + departure hour bucket.
        let rev_seed = u64::from_str_radix(
            overlays.overlay_revision_sha256.get(0..12).unwrap_or("0"),
            16,
        )
        .unwrap_or(0);
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ rev_seed ^ (departure_epoch as u64 / 900));

        // Sample correlated anchor normal vectors per scenario: [scenario][anchor].
        let mut anchor_factors = vec![vec![0.0; anchor_count]; s_count];
        let mut global_regime = vec![0.0; s_count];
        for s in 0..s_count {
            let (g_z, _) = normal_from_uniform(rng.random::<f64>(), rng.random::<f64>());
            global_regime[s] = g_z;

            let mut z = vec![0.0; anchor_count];
            let mut k = 0;
            while k < anchor_count {
                let (z1, z2) = normal_from_uniform(rng.random::<f64>(), rng.random::<f64>());
                z[k] = z1;
                if k + 1 < anchor_count {
                    z[k + 1] = z2;
                }
                k += 2;
            }
            for (i, chol_row) in chol.iter().enumerate().take(anchor_count) {
                let mut acc = 0.0;
                for (j, &zj) in z.iter().enumerate().take(i + 1) {
                    acc += chol_row[j] * zj;
                }
                anchor_factors[s][i] = acc;
            }
        }

        // Precompute anchor interpolation weights for each edge (inverse-distance Gaussian kernel).
        let mut edge_weights = vec![vec![0.0; anchor_count]; n_edges];
        for (ei, mid) in midpoints.iter().enumerate() {
            let mut sum_w = 0.0;
            for (ai, anc) in anchors.iter().enumerate() {
                let d = mid.haversine_meters(*anc);
                let w = (-d / 1_800.0).exp();
                edge_weights[ei][ai] = w;
                sum_w += w;
            }
            if sum_w > 1e-9 {
                for w in &mut edge_weights[ei] {
                    *w /= sum_w;
                }
            }
        }

        // Map active overlay disruption spillover onto adjacent corridor edges (spatial spillback).
        let mut edge_spillback_std = vec![0.0f64; n_edges];
        for ov in &overlays.active_overlays {
            if let Some(edge) = graph.edges.get(ov.edge_id as usize) {
                let ov_mid = edge.geometry[edge.geometry.len() / 2];
                for (ei, mid) in midpoints.iter().enumerate() {
                    let dist = ov_mid.haversine_meters(*mid);
                    if dist < 1_500.0 {
                        let decay = (-dist / 600.0).exp();
                        edge_spillback_std[ei] += ov.effect.extra_delay_std_sec * 0.45 * decay;
                    }
                }
            }
        }

        let local_clock = graph.timezone.to_local(departure_epoch);
        let peak_amp = if !local_clock.is_weekend()
            && ((local_clock.hour >= 7 && local_clock.hour < 9)
                || (local_clock.hour >= 15 && local_clock.hour < 18))
        {
            1.35
        } else {
            0.90
        };

        let mut edge_multipliers = vec![1.0; n_edges * s_count];
        let mut edge_extra_delays_sec = vec![0.0; n_edges * s_count];

        for (ei, edge) in graph.edges.iter().enumerate() {
            let base_sigma = match edge.class {
                RoadClass::Motorway | RoadClass::Trunk => 0.22,
                RoadClass::MotorwayLink | RoadClass::Primary => 0.19,
                RoadClass::Secondary | RoadClass::Tertiary => 0.15,
                RoadClass::Ferry => 0.08,
                _ => 0.12,
            } * peak_amp;

            let ov_eff = overlays.effect_for_edge(edge.id, departure_epoch);
            let (ov_speed_mult, ov_mean_delay, ov_std_delay) = match ov_eff {
                Some(ref eff) if !eff.is_closed => (
                    eff.speed_multiplier.max(0.1),
                    eff.extra_delay_mean_sec,
                    eff.extra_delay_std_sec,
                ),
                _ => (1.0, 0.0, 0.0),
            };

            for s in 0..s_count {
                let mut spatial_z = 0.0;
                for ai in 0..anchor_count {
                    spatial_z += edge_weights[ei][ai] * anchor_factors[s][ai];
                }
                let (idiosyncratic_z, _) =
                    normal_from_uniform(rng.random::<f64>(), rng.random::<f64>());
                // Combined correlated latent shock: 45% global regime + 40% spatial field + 15% local edge noise.
                let combined_z =
                    0.45 * global_regime[s] + 0.40 * spatial_z + 0.15 * idiosyncratic_z;

                // Log-normal speed-degradation factor centered around 1.04 at baseline.
                let raw_mult = (0.04 + base_sigma * combined_z).exp() / ov_speed_mult;
                let mult = raw_mult.clamp(0.88, 3.8);

                // Positively skewed incident/queue delay shock when combined_z > 0.
                let spill_shock = (edge_spillback_std[ei] + ov_std_delay) * combined_z.max(-0.4);
                let extra_delay = (ov_mean_delay + spill_shock).max(0.0);

                let idx = ei * s_count + s;
                edge_multipliers[idx] = mult;
                edge_extra_delays_sec[idx] = extra_delay;
            }
        }

        Ok(Self {
            num_scenarios: s_count,
            seed,
            graph_revision_sha256: graph.graph_revision_sha256.clone(),
            overlay_revision_sha256: overlays.overlay_revision_sha256.clone(),
            edge_multipliers,
            edge_extra_delays_sec,
            num_edges: n_edges,
        })
    }

    /// Returns traversal duration in seconds for `edge_id` under scenario `s_idx`.
    #[inline]
    pub fn edge_duration_sec(&self, edge_id: u32, base_sec: f64, s_idx: usize) -> f64 {
        let ei = edge_id as usize;
        if ei >= self.num_edges {
            return base_sec;
        }
        let s = s_idx % self.num_scenarios;
        let idx = ei * self.num_scenarios + s;
        base_sec * self.edge_multipliers[idx] + self.edge_extra_delays_sec[idx]
    }
}
