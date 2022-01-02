use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EngineConfig, ErrorCode, LatLon, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_uncertainty::ScenarioEnsemble;

use crate::router::search_routes;
use crate::state::RouteAlternative;

/// Diversion staging option when sudden bridge/tunnel closure forces off-corridor buffering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefugeStagingOption {
    pub staging_node_id: u32,
    pub position: LatLon,
    pub distance_from_driver_m: f64,
    pub legal_recovery_found: bool,
    pub recovery_route: Option<RouteAlternative>,
}

/// Complete diversion staging report identifying nearby safe nodes and legal detour continuity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiversionStagingPlan {
    pub driver_position: LatLon,
    pub dest_node: u32,
    pub refuge_options_evaluated: usize,
    pub best_recovery: Option<RefugeStagingOption>,
    pub options: Vec<RefugeStagingOption>,
}

/// Evaluates up to `max_refuges` nearby safe-waiting nodes as intermediate diversion waypoints
/// toward `dest_node` when a corridor is suddenly disrupted.
#[allow(clippy::too_many_arguments)]
pub fn plan_incident_diversion_staging(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    driver_pos: LatLon,
    dest_node: u32,
    constraints: &TravelConstraints,
    cfg: &EngineConfig,
    max_refuges: usize,
) -> DfResult<DiversionStagingPlan> {
    if dest_node as usize >= graph.nodes.len() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "destination node out of bounds",
        ));
    }

    let mut safe_nodes: Vec<(u32, LatLon, f64)> = graph
        .nodes
        .iter()
        .filter(|n| n.safe_waiting_allowed && n.id != dest_node)
        .map(|n| (n.id, n.pos, driver_pos.haversine_meters(n.pos)))
        .collect();
    if safe_nodes.is_empty() {
        safe_nodes = graph
            .nodes
            .iter()
            .filter(|n| n.id != dest_node && !graph.outgoing_edges[n.id as usize].is_empty())
            .map(|n| (n.id, n.pos, driver_pos.haversine_meters(n.pos)))
            .collect();
    }
    safe_nodes.sort_by(|a, b| a.2.total_cmp(&b.2));

    let k = max_refuges.clamp(1, 8);
    let mut options = Vec::new();
    for (nid, pos, dist_m) in safe_nodes.into_iter().take(k) {
        if nid == dest_node {
            continue;
        }
        let recovery_route =
            search_routes(graph, overlays, ensemble, nid, dest_node, constraints, cfg)
                .ok()
                .and_then(|plan| plan.alternatives.into_iter().next());
        options.push(RefugeStagingOption {
            staging_node_id: nid,
            position: pos,
            distance_from_driver_m: dist_m,
            legal_recovery_found: recovery_route.is_some(),
            recovery_route,
        });
    }

    let best_recovery = options
        .iter()
        .filter(|o| o.legal_recovery_found)
        .min_by(|a, b| {
            let ua = a
                .recovery_route
                .as_ref()
                .map(|r| r.utility_score)
                .unwrap_or(f64::INFINITY)
                + a.distance_from_driver_m * 0.05;
            let ub = b
                .recovery_route
                .as_ref()
                .map(|r| r.utility_score)
                .unwrap_or(f64::INFINITY)
                + b.distance_from_driver_m * 0.05;
            ua.total_cmp(&ub)
        })
        .cloned();

    Ok(DiversionStagingPlan {
        driver_position: driver_pos,
        dest_node,
        refuge_options_evaluated: options.len(),
        best_recovery,
        options,
    })
}
