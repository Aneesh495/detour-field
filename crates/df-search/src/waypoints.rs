use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EngineConfig, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_uncertainty::ScenarioEnsemble;

use crate::router::{RoutePlanResult, search_routes};
use crate::state::RouteAlternative;

/// Multi-stop route evaluation chaining `origin -> wp_1 -> ... -> dest`
/// with monotonic departure-epoch propagation and remaining toll-cap tracking.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiLegRoutePlan {
    pub legs: Vec<RoutePlanResult>,
    pub total_mean_sec: f64,
    pub total_p90_sec: f64,
    pub total_toll_cents: u32,
    pub total_energy_wh: f64,
    pub total_distance_m: f64,
    pub merged_polyline: Vec<df_core::LatLon>,
}

pub fn search_multi_stop_route(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    stops: &[u32],
    constraints: &TravelConstraints,
    config: &EngineConfig,
) -> DfResult<MultiLegRoutePlan> {
    if stops.len() < 2 {
        return Err(DfError::invalid_input(
            "multi-stop route requires at least 2 stop node IDs",
        ));
    }

    let mut legs = Vec::with_capacity(stops.len() - 1);
    let mut cur_epoch = constraints.departure_epoch;
    let mut remaining_toll = constraints.max_toll_cents;

    let mut total_mean_sec = 0.0;
    let mut total_p90_sec = 0.0;
    let mut total_toll_cents = 0u32;
    let mut total_energy_wh = 0.0;
    let mut total_distance_m = 0.0;
    let mut merged_polyline = Vec::new();

    for win in stops.windows(2) {
        let mut leg_c = constraints.clone();
        leg_c.departure_epoch = cur_epoch;
        leg_c.max_toll_cents = remaining_toll;

        let plan = search_routes(graph, overlays, ensemble, win[0], win[1], &leg_c, config)?;
        let best: &RouteAlternative = &plan.alternatives[0];
        total_mean_sec += best.distribution.mean_sec;
        total_p90_sec += best.distribution.p90_sec;
        total_toll_cents = total_toll_cents.saturating_add(best.total_toll_cents);
        total_energy_wh += best.total_energy_wh;
        total_distance_m += best.distance_m;
        if let Some(cap) = remaining_toll {
            remaining_toll = Some(cap.saturating_sub(best.total_toll_cents));
        }
        cur_epoch += best.distribution.mean_sec.round() as i64;
        if merged_polyline.is_empty() {
            merged_polyline.extend_from_slice(&best.polyline);
        } else if best.polyline.len() > 1 {
            merged_polyline.extend_from_slice(&best.polyline[1..]);
        }
        legs.push(plan);
    }

    Ok(MultiLegRoutePlan {
        legs,
        total_mean_sec,
        total_p90_sec,
        total_toll_cents,
        total_energy_wh,
        total_distance_m,
        merged_polyline,
    })
}
