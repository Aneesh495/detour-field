use std::sync::Arc;

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use df_core::{AmbientConditions, EpochSec, TravelConstraints};
use df_osm::{
    GraphDiagnosticsReport, StructureOperationalProfile, diagnose_road_graph,
    seattle_bridge_and_tunnel_catalog,
};
use df_search::{
    ElasticitySweepReport, EnergyReserveAudit, IsochroneResult, audit_route_energy_reserve,
    compute_time_dependent_isochrone, compute_toll_elasticity_curve, search_routes,
};
use df_sim::{MultiDaySweepReport, run_multi_day_longitudinal_eval};
use df_uncertainty::ScenarioEnsemble;

use crate::handlers::ApiError;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct IsochroneRequest {
    pub origin_node: u32,
    pub max_budget_sec: f64,
    pub band_step_sec: f64,
    pub constraints: TravelConstraints,
}

pub async fn post_isochrone(
    State(st): State<Arc<AppState>>,
    Json(req): Json<IsochroneRequest>,
) -> Result<Json<IsochroneResult>, ApiError> {
    req.constraints.validate()?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        24,
        77,
    )?;
    let res = compute_time_dependent_isochrone(
        &st.pack.graph,
        &rev,
        &ens,
        req.origin_node,
        req.max_budget_sec.clamp(120.0, 7200.0),
        req.band_step_sec.clamp(60.0, 1200.0),
        &req.constraints,
        &st.config,
    )?;
    Ok(Json(res))
}

#[derive(Deserialize)]
pub struct ElasticityRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub base_constraints: TravelConstraints,
}

pub async fn post_elasticity(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ElasticityRequest>,
) -> Result<Json<ElasticitySweepReport>, ApiError> {
    req.base_constraints.validate()?;
    let rev = st.compile_overlays_at(req.base_constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.base_constraints.departure_epoch,
        24,
        77,
    )?;
    let weights = [0.0, 0.15, 0.3, 0.45, 0.6, 0.8, 1.0, 1.3, 1.6, 2.0];
    let rep = compute_toll_elasticity_curve(
        &st.pack.graph,
        &rev,
        &ens,
        req.origin_node,
        req.dest_node,
        &req.base_constraints,
        &weights,
        &st.config,
    )?;
    Ok(Json(rep))
}

#[derive(Serialize)]
pub struct GraphAndBridgeCatalogResponse {
    pub diagnostics: GraphDiagnosticsReport,
    pub structures: Vec<StructureOperationalProfile>,
}

pub async fn get_graph_diagnostics(
    State(st): State<Arc<AppState>>,
) -> Json<GraphAndBridgeCatalogResponse> {
    let diagnostics = diagnose_road_graph(&st.pack.graph);
    let structures = seattle_bridge_and_tunnel_catalog();
    Json(GraphAndBridgeCatalogResponse {
        diagnostics,
        structures,
    })
}

#[derive(Deserialize)]
pub struct EnergyReserveRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
    pub starting_kwh: f64,
    pub min_reserve_kwh: f64,
    pub temperature_c: f64,
}

pub async fn post_energy_reserve(
    State(st): State<Arc<AppState>>,
    Json(req): Json<EnergyReserveRequest>,
) -> Result<Json<EnergyReserveAudit>, ApiError> {
    req.constraints.validate()?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        24,
        77,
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
    let ambient = AmbientConditions {
        temperature_c: req.temperature_c,
        ..Default::default()
    };
    let audit = audit_route_energy_reserve(
        &st.pack.graph,
        &plan.alternatives[0],
        &req.constraints.vehicle,
        req.starting_kwh,
        req.min_reserve_kwh,
        ambient,
    );
    Ok(Json(audit))
}

#[derive(Deserialize)]
pub struct MultiDayRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub start_epoch: EpochSec,
    pub days: usize,
}

pub async fn post_multiday_eval(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MultiDayRequest>,
) -> Result<Json<MultiDaySweepReport>, ApiError> {
    let rep = run_multi_day_longitudinal_eval(
        &st.pack,
        req.origin_node,
        req.dest_node,
        req.start_epoch,
        req.days,
        &st.config,
    )?;
    Ok(Json(rep))
}
