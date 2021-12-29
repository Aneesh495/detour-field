use serde::{Deserialize, Serialize};

use df_core::LatLon;
use df_osm::RoadGraph;

use crate::events::SnappedOverlay;

/// Candidate nearby arterial / ramp edge affected by spillover queuing from a closed/restricted link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpilloverArterialImpact {
    pub affected_edge_id: u32,
    pub affected_edge_name: String,
    pub distance_to_incident_m: f64,
    pub estimated_spillover_multiplier: f64,
    pub estimated_extra_delay_sec: f64,
    pub source_overlay_id: String,
}

fn edge_midpoint(pts: &[LatLon]) -> Option<LatLon> {
    if pts.is_empty() {
        return None;
    }
    Some(pts[pts.len() / 2])
}

/// Identifies connected and spatially adjacent arterial/ramp segments within `radius_m`
/// of major incidents (`is_closed` or `extra_delay_mean_sec >= 60s`), projecting decaying
/// spillover queue multipliers onto nearby feeders.
pub fn find_spillover_candidates(
    graph: &RoadGraph,
    overlays: &[SnappedOverlay],
    radius_m: f64,
) -> Vec<SpilloverArterialImpact> {
    let r_lim = radius_m.clamp(50.0, 10_000.0);
    let mut impacts = Vec::new();

    for ov in overlays {
        if !ov.effect.is_closed && ov.effect.extra_delay_mean_sec < 60.0 {
            continue;
        }
        let Some(inc_edge) = graph.edges.get(ov.edge_id as usize) else {
            continue;
        };
        let Some(inc_mid) = edge_midpoint(&inc_edge.geometry) else {
            continue;
        };

        for cand in &graph.edges {
            if cand.id == inc_edge.id {
                continue;
            }
            let Some(cand_mid) = edge_midpoint(&cand.geometry) else {
                continue;
            };
            let dist = inc_mid.haversine_meters(cand_mid);
            if dist <= r_lim {
                let decay = (1.0 - dist / r_lim).clamp(0.05, 1.0);
                let severity_boost = if ov.effect.is_closed { 0.45 } else { 0.25 };
                let speed_mult = (1.0 - severity_boost * decay).clamp(0.35, 0.98);
                let extra_delay = if ov.effect.is_closed {
                    120.0 * decay
                } else {
                    (ov.effect.extra_delay_mean_sec * 0.4) * decay
                };
                impacts.push(SpilloverArterialImpact {
                    affected_edge_id: cand.id,
                    affected_edge_name: cand.name.clone(),
                    distance_to_incident_m: dist,
                    estimated_spillover_multiplier: speed_mult,
                    estimated_extra_delay_sec: extra_delay,
                    source_overlay_id: ov.event_id.clone(),
                });
            }
        }
    }

    impacts.sort_by(|a, b| {
        b.estimated_extra_delay_sec
            .total_cmp(&a.estimated_extra_delay_sec)
            .then_with(|| a.affected_edge_id.cmp(&b.affected_edge_id))
    });
    impacts
}
