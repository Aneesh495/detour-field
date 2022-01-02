use serde::{Deserialize, Serialize};

use df_core::{DfResult, EngineConfig, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_uncertainty::ScenarioEnsemble;

use crate::router::search_routes;
use crate::state::RouteAlternative;

/// Optimal route summary achievable under a strict maximum toll expenditure cap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BudgetCapFrontierPoint {
    pub max_toll_cents: u32,
    pub feasible: bool,
    pub best_route_id: Option<String>,
    pub best_route_label: Option<String>,
    pub p50_sec: f64,
    pub p90_sec: f64,
    pub toll_cents: u32,
    pub missed_arrival_prob: f64,
    pub marginal_time_saved_sec_per_dollar: f64,
}

/// Evaluates how increasing allowable toll expenditure improves median, tail (P90),
/// and deadline reliability across a specified ladder of budget caps.
#[allow(clippy::too_many_arguments)]
pub fn solve_budget_constrained_corridors(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    origin_node: u32,
    dest_node: u32,
    base_constraints: &TravelConstraints,
    budget_caps_cents: &[u32],
    cfg: &EngineConfig,
) -> DfResult<Vec<BudgetCapFrontierPoint>> {
    let mut caps = budget_caps_cents.to_vec();
    caps.sort_unstable();
    caps.dedup();

    let mut frontier = Vec::with_capacity(caps.len());
    let mut prev_p50: Option<f64> = None;
    let mut prev_toll: Option<u32> = None;

    for cap in caps {
        let mut c = base_constraints.clone();
        c.max_toll_cents = Some(cap);
        match search_routes(graph, overlays, ensemble, origin_node, dest_node, &c, cfg) {
            Ok(plan) => {
                let best: &RouteAlternative = &plan.alternatives[0];
                let marginal = match (prev_p50, prev_toll) {
                    (Some(p_prev), Some(t_prev)) if best.total_toll_cents > t_prev => {
                        let dt_saved = p_prev - best.distribution.p50_sec;
                        let d_dollars = (best.total_toll_cents - t_prev) as f64 / 100.0;
                        dt_saved / d_dollars.max(0.01)
                    }
                    _ => 0.0,
                };
                prev_p50 = Some(best.distribution.p50_sec);
                prev_toll = Some(best.total_toll_cents);
                frontier.push(BudgetCapFrontierPoint {
                    max_toll_cents: cap,
                    feasible: true,
                    best_route_id: Some(best.route_id.clone()),
                    best_route_label: Some(best.label.clone()),
                    p50_sec: best.distribution.p50_sec,
                    p90_sec: best.distribution.p90_sec,
                    toll_cents: best.total_toll_cents,
                    missed_arrival_prob: best.distribution.missed_arrival_prob,
                    marginal_time_saved_sec_per_dollar: marginal,
                });
            }
            Err(_) => {
                frontier.push(BudgetCapFrontierPoint {
                    max_toll_cents: cap,
                    feasible: false,
                    best_route_id: None,
                    best_route_label: None,
                    p50_sec: f64::INFINITY,
                    p90_sec: f64::INFINITY,
                    toll_cents: 0,
                    missed_arrival_prob: 1.0,
                    marginal_time_saved_sec_per_dollar: 0.0,
                });
            }
        }
    }

    Ok(frontier)
}
