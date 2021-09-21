use std::sync::Arc;

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use df_core::EpochSec;
use df_sim::{ComparativeAnalysisReport, PugetSoundStormScenario, run_comparative_analysis};

use crate::handlers::ApiError;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct CalibrationRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub departure_epoch: EpochSec,
}

pub async fn post_calibration(
    State(st): State<Arc<AppState>>,
    Json(req): Json<CalibrationRequest>,
) -> Result<Json<ComparativeAnalysisReport>, ApiError> {
    let report = run_comparative_analysis(
        &st.pack,
        req.origin_node,
        req.dest_node,
        req.departure_epoch,
        &st.config,
    )?;
    Ok(Json(report))
}

#[derive(Deserialize)]
pub struct StormSimRequest {
    pub scenario_id: String,
    pub wind_gust_mph: f64,
    pub rainfall_mm_hr: f64,
    pub start_epoch: EpochSec,
    pub duration_sec: u64,
}

#[derive(Serialize)]
pub struct StormSimResponse {
    pub injected_events: usize,
    pub active_overlays: usize,
    pub overlay_revision_sha256: String,
}

pub async fn post_storm_sim(
    State(st): State<Arc<AppState>>,
    Json(req): Json<StormSimRequest>,
) -> Result<Json<StormSimResponse>, ApiError> {
    let storm = PugetSoundStormScenario {
        scenario_id: req.scenario_id,
        wind_gust_mph: req.wind_gust_mph,
        rainfall_mm_hr: req.rainfall_mm_hr,
        start_epoch: req.start_epoch,
        duration_sec: req.duration_sec,
    };
    let generated = storm.generate_overlays()?;
    let injected_events = generated.len();
    {
        let mut dyn_ov = st.dynamic_overlays.lock().unwrap();
        dyn_ov.extend(generated);
    }
    let rev = st.compile_overlays_at(req.start_epoch + 60)?;
    Ok(Json(StormSimResponse {
        injected_events,
        active_overlays: rev.active_overlays.len(),
        overlay_revision_sha256: rev.overlay_revision_sha256,
    }))
}
