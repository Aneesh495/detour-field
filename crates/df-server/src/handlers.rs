use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use df_core::{
    DegradedMode, DfError, EpochSec, ErrorCode, LatLon, TravelConstraints, TypedErrorPayload,
};
use df_overlay::{OverlayRevision, parse_wzdx_v42_geojson};
use df_policy::{LocalTimelineEntry, PolicyVerdict, reject_arbitrary_enforcement_json};
use df_search::{RouteCacheKey, RoutePlanResult, detect_off_route, search_routes};
use df_sim::{
    BoundaryAlternationDemo, CausalReplayReport, NavCueBundle, OfflineVectorTile, build_nav_cues,
    run_boundary_alternation_demo, run_causal_trip_replay,
};
use df_uncertainty::ScenarioEnsemble;

use crate::state::AppState;

/// Converts `DfError` into a structured HTTP JSON response with typed `ErrorCode`.
pub struct ApiError(pub DfError);

impl From<DfError> for ApiError {
    fn from(err: DfError) -> Self {
        Self(err)
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(err: serde_json::Error) -> Self {
        Self(DfError::from(err))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let payload = TypedErrorPayload::from(&self.0);
        let status =
            StatusCode::from_u16(payload.http_status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, Json(payload)).into_response()
    }
}

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub region_name: String,
    pub clip_sha256: String,
    pub graph_revision_sha256: String,
    pub offline_mode: bool,
    pub degraded_mode: DegradedMode,
    pub cache_entries: usize,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub gps_ring_len: usize,
    pub gps_ring_capacity: usize,
    pub gps_evicted: u64,
    pub timeline_entries: usize,
}

pub async fn get_health(State(st): State<Arc<AppState>>) -> Json<HealthResponse> {
    let cache = st.route_cache.lock().unwrap();
    let ring = st.gps_ring.lock().unwrap();
    let tl = st.timeline.lock().unwrap();
    let offline = *st.offline_mode.lock().unwrap();
    Json(HealthResponse {
        status: "ok",
        region_name: st.pack.region_name.clone(),
        clip_sha256: st.pack.clip.clip_sha256.clone(),
        graph_revision_sha256: st.pack.graph.graph_revision_sha256.clone(),
        offline_mode: offline,
        degraded_mode: if offline {
            DegradedMode::OfflineTilesOnly
        } else {
            DegradedMode::Nominal
        },
        cache_entries: cache.len(),
        cache_hits: cache.hits,
        cache_misses: cache.misses,
        gps_ring_len: ring.len(),
        gps_ring_capacity: ring.capacity(),
        gps_evicted: ring.total_evicted(),
        timeline_entries: tl.entries.len(),
    })
}

#[derive(Serialize)]
pub struct RegionSummaryResponse {
    pub region_name: String,
    pub attribution: String,
    pub license: String,
    pub bbox: df_core::BoundingBox,
    pub clip_sha256: String,
    pub graph_revision_sha256: String,
    pub landmarks: Vec<df_sim::RegionalLandmark>,
    pub nodes: Vec<df_osm::RoadNode>,
    pub edges: Vec<df_osm::RoadEdge>,
    pub toll_schedules: Vec<df_osm::TollSchedule>,
    pub tariff_cases: Vec<df_osm::TariffReconciliationCase>,
}

pub async fn get_region(State(st): State<Arc<AppState>>) -> Json<RegionSummaryResponse> {
    Json(RegionSummaryResponse {
        region_name: st.pack.region_name.clone(),
        attribution: st.pack.clip.attribution.clone(),
        license: st.pack.clip.license.clone(),
        bbox: st.pack.clip.bbox,
        clip_sha256: st.pack.clip.clip_sha256.clone(),
        graph_revision_sha256: st.pack.graph.graph_revision_sha256.clone(),
        landmarks: st.pack.landmarks.clone(),
        nodes: st.pack.graph.nodes.clone(),
        edges: st.pack.graph.edges.clone(),
        toll_schedules: st.pack.graph.toll_schedules.clone(),
        tariff_cases: st.pack.tariff_cases.clone(),
    })
}

#[derive(Deserialize)]
pub struct RouteQueryRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
    #[serde(default)]
    pub current_speed_mps: f64,
    #[serde(default)]
    pub offline_mode: Option<bool>,
}

#[derive(Serialize)]
pub struct RouteQueryResponse {
    pub cache_hit: bool,
    pub degraded_mode: DegradedMode,
    pub overlay_revision: OverlayRevision,
    pub plan: RoutePlanResult,
    pub nav_cues: NavCueBundle,
}

pub async fn post_route(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RouteQueryRequest>,
) -> Result<Json<RouteQueryResponse>, ApiError> {
    req.constraints.validate()?;
    if let Some(off) = req.offline_mode {
        *st.offline_mode.lock().unwrap() = off;
    }
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let key = RouteCacheKey::build(
        &st.pack.graph.graph_revision_sha256,
        &rev.overlay_revision_sha256,
        req.origin_node,
        req.dest_node,
        st.config.default_departure_bucket_sec,
        &req.constraints,
    )?;

    let cached = st.route_cache.lock().unwrap().get(&key)?;
    let (plan, cache_hit) = if let Some(hit) = cached {
        (hit, true)
    } else {
        let ens = ScenarioEnsemble::generate(
            &st.pack.graph,
            &rev,
            req.constraints.departure_epoch,
            st.config.max_scenario_samples,
            77,
        )?;
        let res = search_routes(
            &st.pack.graph,
            &rev,
            &ens,
            req.origin_node,
            req.dest_node,
            &req.constraints,
            &st.config,
        )?;
        st.route_cache.lock().unwrap().insert(key, res.clone())?;
        (res, false)
    };

    let offline = *st.offline_mode.lock().unwrap();
    let speed = if req.current_speed_mps > 0.0 {
        req.current_speed_mps
    } else {
        16.0
    };
    let mut degraded_mode = rev.degraded_mode;
    if speed >= 24.0 {
        degraded_mode = DegradedMode::HighSpeedSimplifiedHud;
    }
    let nav_cues = build_nav_cues(&st.pack.graph, &plan.alternatives[0], speed, offline);

    // Record local-only summary entry without raw GPS traces.
    let mut tl = st.timeline.lock().unwrap();
    let _ = tl.record(LocalTimelineEntry {
        entry_id: format!("q-{}", req.constraints.departure_epoch),
        departure_bucket_epoch: req.constraints.departure_epoch,
        chosen_route_id: plan.alternatives[0].route_id.clone(),
        estimated_toll_cents: plan.alternatives[0].total_toll_cents,
        estimated_p50_sec: plan.alternatives[0].distribution.p50_sec.round() as u64,
        local_only: true,
    });

    Ok(Json(RouteQueryResponse {
        cache_hit,
        degraded_mode,
        overlay_revision: rev,
        plan,
        nav_cues,
    }))
}

#[derive(Deserialize)]
pub struct WhatIfSweepRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub base_constraints: TravelConstraints,
    pub start_epoch: EpochSec,
    pub end_epoch: EpochSec,
    pub step_sec: u64,
}

#[derive(Serialize)]
pub struct WhatIfPoint {
    pub departure_epoch: EpochSec,
    pub local_hhmm: String,
    pub chosen_route_id: String,
    pub primary_corridor: String,
    pub p50_sec: f64,
    pub p90_sec: f64,
    pub toll_cents: u32,
    pub energy_wh: f64,
    pub missed_arrival_prob: f64,
    pub explanation: String,
}

#[derive(Serialize)]
pub struct WhatIfSweepResponse {
    pub points: Vec<WhatIfPoint>,
}

pub async fn post_whatif_sweep(
    State(st): State<Arc<AppState>>,
    Json(req): Json<WhatIfSweepRequest>,
) -> Result<Json<WhatIfSweepResponse>, ApiError> {
    if req.end_epoch <= req.start_epoch || req.step_sec < 60 {
        return Err(DfError::invalid_input("invalid sweep range or step_sec < 60").into());
    }
    let mut points = Vec::new();
    let mut t = req.start_epoch;
    let budget_offset = req
        .base_constraints
        .desired_arrival_epoch
        .map(|d| (d - req.base_constraints.departure_epoch).max(300));

    while t <= req.end_epoch && points.len() < 48 {
        let mut c = req.base_constraints.clone();
        c.departure_epoch = t;
        c.desired_arrival_epoch = budget_offset.map(|b| t + b);
        let rev = st.compile_overlays_at(t)?;
        let ens = ScenarioEnsemble::generate(&st.pack.graph, &rev, t, 32, 77)?;
        if let Ok(plan) = search_routes(
            &st.pack.graph,
            &rev,
            &ens,
            req.origin_node,
            req.dest_node,
            &c,
            &st.config,
        ) {
            let best = &plan.alternatives[0];
            let clock = st.pack.graph.timezone.to_local(t);
            let corridor = best
                .road_summary
                .iter()
                .find(|r| r.contains("520") || r.contains("90") || r.contains("Ferry"))
                .cloned()
                .unwrap_or_else(|| best.road_summary.join(" -> "));
            points.push(WhatIfPoint {
                departure_epoch: t,
                local_hhmm: format!("{:02}:{:02}", clock.hour, clock.minute),
                chosen_route_id: best.route_id.clone(),
                primary_corridor: corridor,
                p50_sec: best.distribution.p50_sec,
                p90_sec: best.distribution.p90_sec,
                toll_cents: best.total_toll_cents,
                energy_wh: best.total_energy_wh,
                missed_arrival_prob: best.distribution.missed_arrival_prob,
                explanation: best.explanation.clone(),
            });
        }
        t += req.step_sec as i64;
    }

    Ok(Json(WhatIfSweepResponse { points }))
}

pub async fn get_alternation_demo(
    State(st): State<Arc<AppState>>,
) -> Result<Json<BoundaryAlternationDemo>, ApiError> {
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
    let demo = run_boundary_alternation_demo(
        &st.pack.graph,
        origin,
        dest,
        LatLon::new(47.6410, -122.2560)?,
        LatLon::new(47.5865, -122.2385)?,
        &st.config,
    )?;
    Ok(Json(demo))
}

#[derive(Deserialize)]
pub struct ReplayRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
    #[serde(default)]
    pub scenario_idx: usize,
}

pub async fn post_replay(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ReplayRequest>,
) -> Result<Json<CausalReplayReport>, ApiError> {
    req.constraints.validate()?;
    let inputs = st.dynamic_overlays.lock().unwrap().clone();
    let mut audit = st.audit_log.lock().unwrap();
    let report = run_causal_trip_replay(
        "ui-replay",
        &st.pack.graph,
        &inputs,
        req.origin_node,
        req.dest_node,
        &req.constraints,
        &st.config,
        req.scenario_idx,
        &mut audit,
    )?;
    Ok(Json(report))
}

#[derive(Deserialize)]
pub struct IngestFeedRequest {
    pub source_id: String,
    pub eval_epoch: EpochSec,
    pub wzdx_geojson: Value,
}

#[derive(Serialize)]
pub struct IngestFeedResponse {
    pub accepted_events: usize,
    pub overlay_revision: OverlayRevision,
}

pub async fn post_ingest_feed(
    State(st): State<Arc<AppState>>,
    Json(req): Json<IngestFeedRequest>,
) -> Result<Json<IngestFeedResponse>, ApiError> {
    reject_arbitrary_enforcement_json(&req.wzdx_geojson, "api_feed_ingest")?;
    let bytes = serde_json::to_vec(&req.wzdx_geojson)?;
    let parsed = parse_wzdx_v42_geojson(&bytes, &req.source_id, req.eval_epoch, 14_400)?;
    let count = parsed.len();
    {
        let mut dyn_ov = st.dynamic_overlays.lock().unwrap();
        dyn_ov.extend(parsed);
    }
    let rev = st.compile_overlays_at(req.eval_epoch)?;
    Ok(Json(IngestFeedResponse {
        accepted_events: count,
        overlay_revision: rev,
    }))
}

#[derive(Deserialize)]
pub struct OffRouteRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub lat: f64,
    pub lon: f64,
    pub constraints: TravelConstraints,
}

#[derive(Serialize)]
pub struct OffRouteResponse {
    pub status: df_search::OffRouteRecoveryStatus,
    pub recovery_plan: Option<RoutePlanResult>,
}

pub async fn post_offroute(
    State(st): State<Arc<AppState>>,
    Json(req): Json<OffRouteRequest>,
) -> Result<Json<OffRouteResponse>, ApiError> {
    let pos = LatLon::new(req.lat, req.lon)?;
    let rev = st.compile_overlays_at(req.constraints.departure_epoch)?;
    let ens = ScenarioEnsemble::generate(
        &st.pack.graph,
        &rev,
        req.constraints.departure_epoch,
        32,
        77,
    )?;
    let current_plan = search_routes(
        &st.pack.graph,
        &rev,
        &ens,
        req.origin_node,
        req.dest_node,
        &req.constraints,
        &st.config,
    )?;
    let status = detect_off_route(&st.pack.graph, &current_plan.alternatives[0], pos, 150.0);
    let recovery_plan = if let Some(rec_node) = status.recovery_origin_node
        && rec_node != req.dest_node
    {
        search_routes(
            &st.pack.graph,
            &rev,
            &ens,
            rec_node,
            req.dest_node,
            &req.constraints,
            &st.config,
        )
        .ok()
    } else {
        None
    };

    Ok(Json(OffRouteResponse {
        status,
        recovery_plan,
    }))
}

pub async fn get_tile(
    State(st): State<Arc<AppState>>,
    Path((z, x, y)): Path<(u8, u32, u32)>,
) -> Result<Json<OfflineVectorTile>, ApiError> {
    st.pack
        .offline_tiles
        .get_tile(z, x, y)
        .cloned()
        .map(Json)
        .ok_or_else(|| {
            DfError::new(
                ErrorCode::OfflineUnavailable,
                format!("offline vector tile {z}/{x}/{y} not in clip"),
            )
            .into()
        })
}

#[derive(Deserialize)]
pub struct GpsPingRequest {
    pub lat: f64,
    pub lon: f64,
    pub speed_mps: f64,
    pub heading_deg: f64,
    pub epoch_sec: EpochSec,
}

pub async fn post_gps_ping(
    State(st): State<Arc<AppState>>,
    Json(req): Json<GpsPingRequest>,
) -> Result<Json<df_policy::MinimizedGpsSample>, ApiError> {
    let pos = LatLon::new(req.lat, req.lon)?;
    let mut ring = st.gps_ring.lock().unwrap();
    let sample = ring.push_minimized(pos, req.speed_mps, req.heading_deg, req.epoch_sec);
    Ok(Json(sample))
}

#[derive(Serialize)]
pub struct PurgeResponse {
    pub purged_timeline_entries: usize,
    pub gps_ring_len_after: usize,
    pub total_purges: u64,
}

pub async fn post_privacy_purge(State(st): State<Arc<AppState>>) -> Json<PurgeResponse> {
    let mut ring = st.gps_ring.lock().unwrap();
    ring.purge();
    let mut tl = st.timeline.lock().unwrap();
    let purged = tl.purge_all();
    let mut audit = st.audit_log.lock().unwrap();
    let _ = audit.record(
        0,
        "privacy_purge",
        "local_user",
        PolicyVerdict::Accepted,
        format!("purged {purged} timeline entries and cleared GPS ring"),
    );
    Json(PurgeResponse {
        purged_timeline_entries: purged,
        gps_ring_len_after: ring.len(),
        total_purges: tl.purge_count,
    })
}
