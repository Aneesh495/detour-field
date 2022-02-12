use std::sync::Arc;

use axum::{Json, extract::State};
use serde::Deserialize;

use df_core::{EpochSec, TravelConstraints};
use df_search::{DepartureAdvisorReport, advise_optimal_departure_window};

use crate::handlers::ApiError;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct DepartureAdvisorRequest {
    pub origin_node: u32,
    pub dest_node: u32,
    pub constraints: TravelConstraints,
    pub window_start_epoch: EpochSec,
    pub window_end_epoch: EpochSec,
    pub step_sec: Option<i64>,
    pub sla_max_miss_prob: Option<f64>,
}

pub async fn post_advise_departure(
    State(st): State<Arc<AppState>>,
    Json(req): Json<DepartureAdvisorRequest>,
) -> Result<Json<DepartureAdvisorReport>, ApiError> {
    req.constraints.validate()?;
    let step = req.step_sec.unwrap_or(600).max(60);
    let mut slots = Vec::new();
    let mut t = req.window_start_epoch;
    while t <= req.window_end_epoch && slots.len() < 24 {
        let rev = st.compile_overlays_at(t)?;
        slots.push((t, rev));
        t += step;
    }

    let report = advise_optimal_departure_window(
        &st.pack.graph,
        &slots,
        req.origin_node,
        req.dest_node,
        &req.constraints,
        req.sla_max_miss_prob.unwrap_or(0.15),
        &st.config,
    )?;
    Ok(Json(report))
}
