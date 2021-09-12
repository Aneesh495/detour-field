use serde::{Deserialize, Serialize};

use df_core::signed_turn_angle_deg;
use df_osm::RoadGraph;

use crate::state::RouteAlternative;

/// Detailed side-by-side comparison delta between two route alternatives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteDiffSummary {
    pub primary_route_id: String,
    pub alternative_route_id: String,
    pub delta_p50_sec: f64,
    pub delta_p90_sec: f64,
    pub delta_toll_cents: i64,
    pub delta_energy_wh: f64,
    pub delta_risk_prob: f64,
    pub diverging_roads: Vec<String>,
    pub narrative: String,
}

/// Computes a structured diff explaining the tradeoff between `primary` and `alternative`.
pub fn compare_route_alternatives(
    primary: &RouteAlternative,
    alternative: &RouteAlternative,
) -> RouteDiffSummary {
    let delta_p50_sec = alternative.distribution.p50_sec - primary.distribution.p50_sec;
    let delta_p90_sec = alternative.distribution.p90_sec - primary.distribution.p90_sec;
    let delta_toll_cents = alternative.total_toll_cents as i64 - primary.total_toll_cents as i64;
    let delta_energy_wh = alternative.total_energy_wh - primary.total_energy_wh;
    let delta_risk_prob =
        alternative.distribution.missed_arrival_prob - primary.distribution.missed_arrival_prob;

    let diverging_roads: Vec<String> = alternative
        .road_summary
        .iter()
        .filter(|r| !primary.road_summary.contains(r))
        .cloned()
        .collect();

    let narrative = format!(
        "Alternative {} ({}) differs by {:+.1} min P90, {:+.2} USD toll, {:+.2} kWh, and {:+.0}% missed-arrival risk via {}.",
        alternative.route_id,
        alternative.label,
        delta_p90_sec / 60.0,
        delta_toll_cents as f64 / 100.0,
        delta_energy_wh / 1000.0,
        delta_risk_prob * 100.0,
        if diverging_roads.is_empty() {
            "similar corridor".to_string()
        } else {
            diverging_roads.join(", ")
        }
    );

    RouteDiffSummary {
        primary_route_id: primary.route_id.clone(),
        alternative_route_id: alternative.route_id.clone(),
        delta_p50_sec,
        delta_p90_sec,
        delta_toll_cents,
        delta_energy_wh,
        delta_risk_prob,
        diverging_roads,
        narrative,
    }
}

/// Spoken/HUD maneuver instruction enriched with bridge, tunnel, toll, and accessibility cues.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnrichedManeuver {
    pub step_index: usize,
    pub edge_id: u32,
    pub instruction: String,
    pub cardinal: &'static str,
    pub distance_m: f64,
    pub grade_percent: f64,
    pub is_bridge: bool,
    pub is_tunnel: bool,
    pub toll_cents: u32,
}

pub fn synthesize_enriched_maneuvers(
    graph: &RoadGraph,
    route: &RouteAlternative,
) -> Vec<EnrichedManeuver> {
    let mut out = Vec::with_capacity(route.edge_ids.len());
    for (idx, &eid) in route.edge_ids.iter().enumerate() {
        let edge = &graph.edges[eid as usize];
        let cardinal = bearing_to_cardinal(edge.start_bearing_deg);
        let toll_cents = route
            .toll_breakdown
            .iter()
            .filter(|t| t.edge_id == eid)
            .map(|t| t.amount_cents)
            .sum();

        let action = if idx == 0 {
            format!("Head {cardinal} on {}", edge.name)
        } else {
            let prev = &graph.edges[route.edge_ids[idx - 1] as usize];
            let turn = signed_turn_angle_deg(prev.end_bearing_deg, edge.start_bearing_deg);
            if prev.name == edge.name {
                format!("Continue {cardinal} on {}", edge.name)
            } else if turn < -35.0 {
                format!("Turn left onto {}", edge.name)
            } else if turn > 35.0 {
                format!("Turn right onto {}", edge.name)
            } else {
                format!("Merge onto {}", edge.name)
            }
        };

        let mut suffix = Vec::new();
        if toll_cents > 0 {
            suffix.push(format!("toll ${:.2}", toll_cents as f64 / 100.0));
        }
        if edge.is_bridge {
            suffix.push("bridge crossing".to_string());
        }
        if edge.is_tunnel {
            suffix.push("tunnel".to_string());
        }
        if edge.access.school_window.is_some() {
            suffix.push("school zone check".to_string());
        }
        let instruction = if suffix.is_empty() {
            action
        } else {
            format!("{action} ({})", suffix.join(", "))
        };

        out.push(EnrichedManeuver {
            step_index: idx + 1,
            edge_id: eid,
            instruction,
            cardinal,
            distance_m: edge.length_m,
            grade_percent: edge.access.grade_percent,
            is_bridge: edge.is_bridge,
            is_tunnel: edge.is_tunnel,
            toll_cents,
        });
    }
    out
}

fn bearing_to_cardinal(deg: f64) -> &'static str {
    let norm = ((deg % 360.0) + 360.0) % 360.0;
    if !(22.5..337.5).contains(&norm) {
        "north"
    } else if norm < 67.5 {
        "northeast"
    } else if norm < 112.5 {
        "east"
    } else if norm < 157.5 {
        "southeast"
    } else if norm < 202.5 {
        "south"
    } else if norm < 247.5 {
        "southwest"
    } else if norm < 292.5 {
        "west"
    } else {
        "northwest"
    }
}
