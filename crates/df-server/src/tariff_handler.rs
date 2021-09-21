use std::sync::Arc;

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use df_core::{EpochSec, RegionalCalendar, VehicleProfile};
use df_osm::reconcile_tariff_cases;

use crate::handlers::ApiError;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct TariffCalcRequest {
    pub facility_id: String,
    pub epoch_sec: EpochSec,
    pub vehicle: VehicleProfile,
}

#[derive(Serialize)]
pub struct TariffCalcResponse {
    pub facility_id: String,
    pub toll_cents: u32,
    pub local_hhmm: String,
    pub is_weekend_or_holiday: bool,
    pub reconciliation_passed: bool,
    pub written_cases: Vec<df_osm::TariffReconciliationCase>,
}

pub async fn post_tariff_calculate(
    State(st): State<Arc<AppState>>,
    Json(req): Json<TariffCalcRequest>,
) -> Result<Json<TariffCalcResponse>, ApiError> {
    req.vehicle.validate()?;
    let cal = RegionalCalendar::default();
    let is_wknd = cal.uses_weekend_tariff(st.pack.graph.timezone, req.epoch_sec);
    let local = st.pack.graph.timezone.to_local(req.epoch_sec);

    let toll_cents = st
        .pack
        .graph
        .toll_schedule_for(&req.facility_id)
        .map(|s| s.compute_toll_cents(req.epoch_sec, &req.vehicle))
        .unwrap_or(0);

    let reconciliation_passed =
        reconcile_tariff_cases(&st.pack.graph.toll_schedules, &st.pack.tariff_cases).is_ok();

    Ok(Json(TariffCalcResponse {
        facility_id: req.facility_id,
        toll_cents,
        local_hhmm: format!("{:02}:{:02}", local.hour, local.minute),
        is_weekend_or_holiday: is_wknd,
        reconciliation_passed,
        written_cases: st.pack.tariff_cases.clone(),
    }))
}
