use serde::{Deserialize, Serialize};

use df_core::{DfResult, EngineConfig, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_uncertainty::ScenarioEnsemble;

use crate::router::search_routes;

/// Single point on a toll-sensitivity / risk-elasticity sweep curve.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElasticityPoint {
    pub toll_weight: f64,
    pub chosen_route_id: String,
    pub primary_corridor: String,
    pub p50_sec: f64,
    pub p90_sec: f64,
    pub toll_cents: u32,
    pub energy_wh: f64,
    pub missed_arrival_prob: f64,
}

/// Complete sensitivity curve showing exact inflection weight where route choice switches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElasticitySweepReport {
    pub origin_node: u32,
    pub dest_node: u32,
    pub points: Vec<ElasticityPoint>,
    pub inflection_toll_weight: Option<f64>,
}

/// Sweeps `toll_weight` across `weights` to locate exact economic/risk tipping points.
#[allow(clippy::too_many_arguments)]
pub fn compute_toll_elasticity_curve(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    origin_node: u32,
    dest_node: u32,
    base_constraints: &TravelConstraints,
    weights: &[f64],
    config: &EngineConfig,
) -> DfResult<ElasticitySweepReport> {
    let mut points = Vec::with_capacity(weights.len());
    let mut inflection_toll_weight = None;
    let mut first_route_id: Option<String> = None;

    for &w in weights {
        let mut c = base_constraints.clone();
        c.toll_weight = w.max(0.0);
        if let Ok(plan) = search_routes(
            graph,
            overlays,
            ensemble,
            origin_node,
            dest_node,
            &c,
            config,
        ) {
            let best = &plan.alternatives[0];
            if let Some(ref fid) = first_route_id {
                if inflection_toll_weight.is_none() && best.route_id != *fid {
                    inflection_toll_weight = Some(w);
                }
            } else {
                first_route_id = Some(best.route_id.clone());
            }
            let corridor = best
                .road_summary
                .iter()
                .find(|r| r.contains("520") || r.contains("90") || r.contains("Ferry"))
                .cloned()
                .unwrap_or_else(|| best.road_summary.join(" -> "));
            points.push(ElasticityPoint {
                toll_weight: w,
                chosen_route_id: best.route_id.clone(),
                primary_corridor: corridor,
                p50_sec: best.distribution.p50_sec,
                p90_sec: best.distribution.p90_sec,
                toll_cents: best.total_toll_cents,
                energy_wh: best.total_energy_wh,
                missed_arrival_prob: best.distribution.missed_arrival_prob,
            });
        }
    }

    Ok(ElasticitySweepReport {
        origin_node,
        dest_node,
        points,
        inflection_toll_weight,
    })
}
