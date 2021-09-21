use std::sync::Arc;

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use df_core::{EpochSec, TravelConstraints};
use df_search::{
    EnrichedManeuver, MultiLegRoutePlan, RouteDiffSummary, compare_route_alternatives,
    search_multi_stop_route, synthesize_enriched_maneuvers,
};
use df_uncertainty::{EdgeVarianceContribution, ScenarioEnsemble, attribute_route_variance};

use crate::handlers::ApiError;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct MultiStopRequest {
    pub stops: Vec<u32>,
    pub constraints: TravelConstraints,
}

#[derive(Serialize)]
pub struct MultiStopResponse {
    pub multi_leg: MultiLegRoutePlan,
    pub primary_maneuvers: Vec<EnrichedManeuver>,
    pub variance_attribution: Vec<EdgeVarianceContribution>,
    pub route_diffs: Vec<RouteDiffSummary>,
}

pub async fn post_waypoints(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MultiStopRequest>,
) -> Result<Json<MultiStopResponse>, ApiError> {
    req.constraints.validate()?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        st.config.max_scenario_samples,
        77,
    )?;
    let multi_leg = search_multi_stop_route(
        &st.pack.graph,
        &rev,
        &ens,
        &req.stops,
        &req.constraints,
        &st.config,
    )?;

    let mut primary_maneuvers = Vec::new();
    let mut all_edges = Vec::new();
    let mut route_diffs = Vec::new();

    for leg in &multi_leg.legs {
        if let Some(first) = leg.alternatives.first() {
            primary_maneuvers.extend(synthesize_enriched_maneuvers(&st.pack.graph, first));
            all_edges.extend_from_slice(&first.edge_ids);
            for alt in leg.alternatives.iter().skip(1) {
                route_diffs.push(compare_route_alternatives(first, alt));
            }
        }
    }

    let variance_attribution = attribute_route_variance(&st.pack.graph, &ens, &all_edges);

    Ok(Json(MultiStopResponse {
        multi_leg,
        primary_maneuvers,
        variance_attribution,
        route_diffs,
    }))
}

#[derive(Deserialize)]
pub struct SensitivityRequest {
    pub edge_ids: Vec<u32>,
    pub eval_epoch: EpochSec,
}

#[derive(Serialize)]
pub struct SensitivityResponse {
    pub contributions: Vec<EdgeVarianceContribution>,
}

pub async fn post_sensitivity(
    State(st): State<Arc<AppState>>,
    Json(req): Json<SensitivityRequest>,
) -> Result<Json<SensitivityResponse>, ApiError> {
    let rev = st.compile_overlays_at(req.eval_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.eval_epoch,
        st.config.max_scenario_samples,
        77,
    )?;
    let contributions = attribute_route_variance(&st.pack.graph, &ens, &req.edge_ids);
    Ok(Json(SensitivityResponse { contributions }))
}
