use std::sync::Arc;

use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::Value;

use df_core::{EpochSec, TravelConstraints};
use df_search::{
    MultiFactorDetourBreakdown, RouteAccessibilityAudit, attribute_detour_factors,
    audit_route_accessibility, search_routes,
};
use df_sim::{
    NetworkResilienceMatrix, evaluate_network_resilience_matrix, export_routes_to_geojson,
};
use df_uncertainty::ScenarioEnsemble;

use crate::handlers::ApiError;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct ResilienceMatrixRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub eval_epoch: EpochSec,
}

pub async fn post_resilience_matrix(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ResilienceMatrixRequest>,
) -> Result<Json<NetworkResilienceMatrix>, ApiError> {
    let report = evaluate_network_resilience_matrix(
        &st.pack,
        req.origin_node,
        req.dest_node,
        req.eval_epoch,
        &st.config,
    )?;
    Ok(Json(report))
}

#[derive(Deserialize)]
pub struct AccessibilityAuditRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
}

pub async fn post_accessibility_audit(
    State(st): State<Arc<AppState>>,
    Json(req): Json<AccessibilityAuditRequest>,
) -> Result<Json<Vec<RouteAccessibilityAudit>>, ApiError> {
    req.constraints.validate()?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        st.config.max_scenario_samples.min(64),
        42,
    )?;
    let plan = search_routes(
        &st.pack.graph,
        &rev,
        &ens,
        req.origin_node,
        req.dest_node,
        &req.constraints,
        &st.config,
    )?;
    let audits = plan
        .alternatives
        .iter()
        .map(|alt| audit_route_accessibility(&st.pack.graph, alt, &req.constraints.vehicle))
        .collect();
    Ok(Json(audits))
}

#[derive(Deserialize)]
pub struct ExplainFactorsRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
}

pub async fn post_explain_factors(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ExplainFactorsRequest>,
) -> Result<Json<Vec<MultiFactorDetourBreakdown>>, ApiError> {
    req.constraints.validate()?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        st.config.max_scenario_samples.min(64),
        42,
    )?;
    let plan = search_routes(
        &st.pack.graph,
        &rev,
        &ens,
        req.origin_node,
        req.dest_node,
        &req.constraints,
        &st.config,
    )?;
    if plan.alternatives.len() < 2 {
        return Ok(Json(Vec::new()));
    }
    let primary = &plan.alternatives[0];
    let comparisons = plan.alternatives[1..]
        .iter()
        .map(|alt| attribute_detour_factors(primary, alt, &req.constraints))
        .collect();
    Ok(Json(comparisons))
}

#[derive(Deserialize)]
pub struct ExportGeoJsonRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
    pub quantize_m: Option<f64>,
}

pub async fn post_export_geojson(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ExportGeoJsonRequest>,
) -> Result<Json<Value>, ApiError> {
    req.constraints.validate()?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        st.config.max_scenario_samples.min(64),
        42,
    )?;
    let plan = search_routes(
        &st.pack.graph,
        &rev,
        &ens,
        req.origin_node,
        req.dest_node,
        &req.constraints,
        &st.config,
    )?;
    let q = req.quantize_m.unwrap_or(st.config.gps_quantize_meters);
    let gj = export_routes_to_geojson(&plan.alternatives, q)?;
    Ok(Json(gj))
}
