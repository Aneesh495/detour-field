use std::sync::Arc;

use axum::{Json, extract::State};
use serde::Deserialize;

use df_core::{EpochSec, TravelConstraints};
use df_osm::{NetworkJunctionSummary, audit_network_junctions};
use df_policy::{GovernanceComplianceAttestation, build_governance_attestation};
use df_search::{RouteSimilarityMatrix, compute_route_similarity_matrix, search_routes};
use df_sim::{
    CtmCellSpec, CtmSimulationSummary, OdTravelTimeRow, build_landmark_od_table,
    run_ctm_corridor_simulation,
};
use df_uncertainty::ScenarioEnsemble;

use crate::handlers::ApiError;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct OdTableRequest {
    pub departure_epoch: EpochSec,
}

pub async fn post_od_table(
    State(st): State<Arc<AppState>>,
    Json(req): Json<OdTableRequest>,
) -> Result<Json<Vec<OdTravelTimeRow>>, ApiError> {
    let rows = build_landmark_od_table(&st.pack, req.departure_epoch, &st.config)?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
pub struct CtmSimRequest {
    pub inflow_demand_vph: f64,
    pub incident_capacity_factor: f64,
    pub incident_steps: Option<usize>,
}

pub async fn post_ctm_sim(
    Json(req): Json<CtmSimRequest>,
) -> Result<Json<CtmSimulationSummary>, ApiError> {
    let cells = vec![
        CtmCellSpec {
            cell_name: "Montlake Approach".to_string(),
            length_km: 1.6,
            free_flow_kph: 88.0,
            backward_wave_kph: 20.0,
            jam_density_vpkm: 140.0,
            capacity_vph: 4200.0,
            lane_open_fraction: 1.0,
        },
        CtmCellSpec {
            cell_name: "SR 520 Floating Span".to_string(),
            length_km: 2.3,
            free_flow_kph: 88.0,
            backward_wave_kph: 18.0,
            jam_density_vpkm: 140.0,
            capacity_vph: 4000.0,
            lane_open_fraction: 1.0,
        },
        CtmCellSpec {
            cell_name: "Bellevue Way Merge".to_string(),
            length_km: 1.5,
            free_flow_kph: 92.0,
            backward_wave_kph: 20.0,
            jam_density_vpkm: 140.0,
            capacity_vph: 4400.0,
            lane_open_fraction: 1.0,
        },
    ];
    let dur_steps = req.incident_steps.unwrap_or(10).clamp(2, 24);
    let summary = run_ctm_corridor_simulation(
        &cells,
        req.inflow_demand_vph.clamp(400.0, 5000.0),
        28,
        30.0,
        Some(1),
        4,
        4 + dur_steps,
        req.incident_capacity_factor.clamp(0.1, 1.0),
    )?;
    Ok(Json(summary))
}

#[derive(Deserialize)]
pub struct JunctionAuditRequest {
    pub heavy_vehicle: Option<bool>,
}

pub async fn post_junction_audit(
    State(st): State<Arc<AppState>>,
    Json(req): Json<JunctionAuditRequest>,
) -> Json<NetworkJunctionSummary> {
    let vehicle = if req.heavy_vehicle.unwrap_or(false) {
        df_core::VehicleProfile::freight_box_truck()
    } else {
        df_core::VehicleProfile::passenger_ev()
    };
    Json(audit_network_junctions(&st.pack.graph, &vehicle))
}

#[derive(Deserialize)]
pub struct RouteDiversityRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
}

pub async fn post_route_diversity(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RouteDiversityRequest>,
) -> Result<Json<RouteSimilarityMatrix>, ApiError> {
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
    Ok(Json(compute_route_similarity_matrix(&plan.alternatives)?))
}

pub async fn get_compliance_attestation(
    State(st): State<Arc<AppState>>,
) -> Result<Json<GovernanceComplianceAttestation>, ApiError> {
    let audit = st.audit_log.lock().unwrap();
    let gps = st.gps_ring.lock().unwrap();
    let tl = st.timeline.lock().unwrap();
    let att = build_governance_attestation(1_768_489_500, &audit, &gps, &tl)?;
    Ok(Json(att))
}
