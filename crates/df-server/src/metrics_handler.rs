use std::sync::Arc;

use axum::{Json, extract::State};
use serde::Deserialize;

use df_core::{LatLon, TravelConstraints};
use df_osm::{CorridorTelemetryMetrics, analyze_network_corridors};
use df_search::{
    BudgetCapFrontierPoint, DiversionStagingPlan, plan_incident_diversion_staging,
    solve_budget_constrained_corridors,
};
use df_sim::{RoutingBenchmarkReport, run_routing_benchmark};
use df_uncertainty::ScenarioEnsemble;

use crate::handlers::ApiError;
use crate::state::AppState;

pub async fn get_corridor_los(
    State(st): State<Arc<AppState>>,
) -> Json<Vec<CorridorTelemetryMetrics>> {
    Json(analyze_network_corridors(&st.pack.graph))
}

#[derive(Deserialize)]
pub struct BudgetSweepRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
    pub caps_cents: Vec<u32>,
}

pub async fn post_toll_budget_sweep(
    State(st): State<Arc<AppState>>,
    Json(req): Json<BudgetSweepRequest>,
) -> Result<Json<Vec<BudgetCapFrontierPoint>>, ApiError> {
    req.constraints.validate()?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        st.config.max_scenario_samples.min(64),
        42,
    )?;
    let caps = if req.caps_cents.is_empty() {
        vec![0, 250, 500, 1000, 1500]
    } else {
        req.caps_cents
    };
    let frontier = solve_budget_constrained_corridors(
        &st.pack.graph,
        &rev,
        &ens,
        req.origin_node,
        req.dest_node,
        &req.constraints,
        &caps,
        &st.config,
    )?;
    Ok(Json(frontier))
}

pub async fn get_routing_benchmark(
    State(st): State<Arc<AppState>>,
) -> Result<Json<RoutingBenchmarkReport>, ApiError> {
    let origin = st
        .pack
        .landmarks
        .iter()
        .find(|l| l.id == "downtown-seattle")
        .map(|l| l.node_id)
        .unwrap_or(0);
    let dest = st
        .pack
        .landmarks
        .iter()
        .find(|l| l.id == "bellevue-dt")
        .map(|l| l.node_id)
        .unwrap_or(6);
    let report = run_routing_benchmark(&st.pack, origin, dest, 1_768_488_900, 12, &st.config)?;
    Ok(Json(report))
}

#[derive(Deserialize)]
pub struct RecoveryStagingRequest {
    pub lat: f64,
    pub lon: f64,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
    pub max_refuges: Option<usize>,
}

pub async fn post_recovery_staging(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RecoveryStagingRequest>,
) -> Result<Json<DiversionStagingPlan>, ApiError> {
    req.constraints.validate()?;
    let driver_pos = LatLon::new(req.lat, req.lon)?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        st.config.max_scenario_samples.min(64),
        42,
    )?;
    let plan = plan_incident_diversion_staging(
        &st.pack.graph,
        &rev,
        &ens,
        driver_pos,
        req.dest_node,
        &req.constraints,
        &st.config,
        req.max_refuges.unwrap_or(4),
    )?;
    Ok(Json(plan))
}
