use serde::{Deserialize, Serialize};

use crate::access::SurfaceKind;
use crate::compiler::{RoadEdge, RoadGraph};

/// Ambient road surface state affecting braking distance, traction speed caps, and hydroplaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadSurfaceCondition {
    Dry,
    Wet,
    HeavyRainPooling,
    FrostOrIce,
}

impl RoadSurfaceCondition {
    /// Longitudinal tire-pavement peak friction coefficient `mu` under standard tires.
    pub fn friction_coeff(self, surface: SurfaceKind) -> f64 {
        let base = match self {
            Self::Dry => 0.82,
            Self::Wet => 0.56,
            Self::HeavyRainPooling => 0.40,
            Self::FrostOrIce => 0.19,
        };
        let surf_scale = match surface {
            SurfaceKind::Paved => 1.0_f64,
            SurfaceKind::Compacted => 0.72_f64,
            SurfaceKind::Unpaved => 0.62_f64,
        };
        (base * surf_scale).clamp(0.12, 0.90)
    }

    pub fn hydroplaning_cap_mps(self, is_bridge: bool) -> f64 {
        match (self, is_bridge) {
            (Self::Dry, _) => 45.0,
            (Self::Wet, false) => 31.3,
            (Self::Wet, true) => 26.8,
            (Self::HeavyRainPooling, false) => 24.6,
            (Self::HeavyRainPooling, true) => 20.1,
            (Self::FrostOrIce, false) => 20.1,
            (Self::FrostOrIce, true) => 15.6,
        }
    }
}

/// Stopping sight distance and traction-capped advisory speed evaluation on a directed `RoadEdge`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SegmentSurfacePhysics {
    pub edge_id: u32,
    pub friction_mu: f64,
    pub effective_safe_speed_mps: f64,
    pub stopping_distance_m: f64,
    pub traction_limited: bool,
}

/// Computes AASHTO stopping distance `d = v*t_r + v^2 / (2*g*(mu + grade))` and effective speed cap.
pub fn evaluate_segment_surface_physics(
    edge: &RoadEdge,
    condition: RoadSurfaceCondition,
    reaction_time_sec: f64,
) -> SegmentSurfacePhysics {
    let mu = condition.friction_coeff(edge.access.surface);
    let cap_mps = condition.hydroplaning_cap_mps(edge.is_bridge);
    let effective_safe_speed_mps = edge.base_speed_mps.min(cap_mps).max(2.0);
    let traction_limited = effective_safe_speed_mps + 0.05 < edge.base_speed_mps;

    let g = 9.806_65;
    let grade_dec = (edge.access.grade_percent / 100.0).clamp(-0.20, 0.20);
    let decel_eff = (mu + grade_dec).max(0.08);
    let t_r = reaction_time_sec.clamp(0.5, 3.0);
    let v = effective_safe_speed_mps;
    let stopping_distance_m = v * t_r + (v * v) / (2.0 * g * decel_eff);

    SegmentSurfacePhysics {
        edge_id: edge.id,
        friction_mu: mu,
        effective_safe_speed_mps,
        stopping_distance_m,
        traction_limited,
    }
}

/// Evaluates corridor traversal duration penalty under wet or icy deck conditions across `edge_ids`.
pub fn evaluate_corridor_weather_exposure(
    graph: &RoadGraph,
    edge_ids: &[u32],
    condition: RoadSurfaceCondition,
) -> (f64, usize) {
    let mut total_sec = 0.0;
    let mut limited_count = 0usize;
    for &eid in edge_ids {
        let Some(edge) = graph.edges.get(eid as usize) else {
            continue;
        };
        let phys = evaluate_segment_surface_physics(edge, condition, 1.5);
        total_sec += edge.length_m / phys.effective_safe_speed_mps;
        if phys.traction_limited {
            limited_count += 1;
        }
    }
    (total_sec, limited_count)
}
