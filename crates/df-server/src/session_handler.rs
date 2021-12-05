use std::sync::Arc;

use axum::{
    Json,
    extract::State,
    http::header,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use df_core::{EpochSec, LatLon, TravelConstraints};
use df_overlay::diff_overlay_revisions;
use df_search::{GuidanceSession, GuidanceStepSnapshot, search_routes};
use df_sim::{RegionalScenarioPreset, render_route_map_svg, seattle_scenario_presets};
use df_uncertainty::{BrierAndRocReport, ScenarioEnsemble, evaluate_brier_and_roc};

use crate::handlers::ApiError;
use crate::state::AppState;

pub async fn get_presets() -> Json<Vec<RegionalScenarioPreset>> {
    Json(seattle_scenario_presets())
}

#[derive(Deserialize)]
pub struct GuidanceStepRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
    pub lat: f64,
    pub lon: f64,
    pub speed_mps: f64,
}

pub async fn post_guidance_step(
    State(st): State<Arc<AppState>>,
    Json(req): Json<GuidanceStepRequest>,
) -> Result<Json<GuidanceStepSnapshot>, ApiError> {
    req.constraints.validate()?;
    let pos = LatLon::new(req.lat, req.lon)?;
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
    let mut sess = GuidanceSession::new(
        "http-session",
        plan.alternatives[0].clone(),
        st.config.hysteresis_min_gain_sec,
        st.config.hysteresis_hold_sec,
    );
    let snap = sess.update_position(
        &st.pack.graph,
        &rev,
        pos,
        req.speed_mps,
        req.constraints.departure_epoch,
        &req.constraints,
    );
    Ok(Json(snap))
}

#[derive(Deserialize)]
pub struct SvgSnapshotRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
}

pub async fn post_svg_snapshot(
    State(st): State<Arc<AppState>>,
    Json(req): Json<SvgSnapshotRequest>,
) -> Result<Response, ApiError> {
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
    let svg = render_route_map_svg(
        &st.pack.graph,
        &rev,
        &plan.alternatives,
        st.pack.clip.bbox,
        960,
        560,
    );
    Ok(([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response())
}

#[derive(Deserialize)]
pub struct OverlayDiffRequest {
    pub from_epoch: EpochSec,
    pub to_epoch: EpochSec,
}

pub async fn post_overlay_diff(
    State(st): State<Arc<AppState>>,
    Json(req): Json<OverlayDiffRequest>,
) -> Result<Json<df_overlay::OverlayRevisionDiff>, ApiError> {
    let rev_a = st.compile_overlays_at(req.from_epoch)?;
    let rev_b = st.compile_overlays_at(req.to_epoch)?;
    Ok(Json(diff_overlay_revisions(&rev_a, &rev_b)))
}

#[derive(Serialize)]
pub struct BrierDiagnosticsResponse {
    pub report: BrierAndRocReport,
}

pub async fn get_brier_diagnostics(
    State(st): State<Arc<AppState>>,
) -> Result<Json<BrierDiagnosticsResponse>, ApiError> {
    let dep = 1_768_489_500;
    let rev = st.compile_overlays_at(dep)?;
    let ens = ScenarioEnsemble::generate(&st.pack.graph, &rev, dep, 64, 909)?;
    let origin = st.pack.landmarks[0].node_id;
    let dest = st.pack.landmarks[3].node_id;
    let c = TravelConstraints {
        departure_epoch: dep,
        desired_arrival_epoch: Some(dep + 1100),
        ..Default::default()
    };
    let plan = search_routes(&st.pack.graph, &rev, &ens, origin, dest, &c, &st.config)?;
    let best = &plan.alternatives[0];
    let mut pairs = Vec::with_capacity(ens.num_scenarios);
    for s in 0..ens.num_scenarios {
        let dur: f64 = best
            .edge_ids
            .iter()
            .map(|&eid| {
                let e = &st.pack.graph.edges[eid as usize];
                ens.edge_duration_sec(eid, e.free_flow_sec, s)
            })
            .sum();
        pairs.push((best.distribution.missed_arrival_prob, dur > 1100.0));
    }
    Ok(Json(BrierDiagnosticsResponse {
        report: evaluate_brier_and_roc(&pairs),
    }))
}
