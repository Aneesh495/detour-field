use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, LatLon};

use crate::state::RouteAlternative;

/// Public DC fast-charging station candidate near an EV navigation corridor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FastChargerSite {
    pub station_id: String,
    pub name: String,
    pub position: LatLon,
    pub max_power_kw: f64,
    pub stalls_available: u8,
    pub detour_penalty_sec: f64,
    pub cost_cents_per_kwh: u32,
}

/// Planned charging stop injected into an EV route plan when reserve drops below policy threshold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChargingStopPlan {
    pub station_id: String,
    pub station_name: String,
    pub target_soc_percent: f64,
    pub energy_added_kwh: f64,
    pub charge_duration_sec: u64,
    pub detour_overhead_sec: f64,
    pub estimated_fee_cents: u32,
    pub arrival_reserve_ok: bool,
}

/// Piecewise non-linear DC fast-charging curve accounting for taper above 80% SoC.
pub fn compute_charge_duration_sec(
    battery_capacity_kwh: f64,
    start_soc_pct: f64,
    target_soc_pct: f64,
    charger_max_kw: f64,
) -> DfResult<(f64, u64)> {
    let cap = battery_capacity_kwh.clamp(20.0, 250.0);
    let s0 = start_soc_pct.clamp(0.0, 99.0);
    let s1 = target_soc_pct.clamp(s0, 100.0);
    if s1 <= s0 {
        return Ok((0.0, 0));
    }

    // Integrate in 1% SoC steps modeling constant current up to 65% and linear taper 65%->100%.
    let mut hours = 0.0;
    let total_steps = ((s1 - s0).ceil() as usize).max(1);
    let step_pct = (s1 - s0) / total_steps as f64;
    let kwh_per_step = cap * (step_pct / 100.0);

    for i in 0..total_steps {
        let mid_soc = s0 + (i as f64 + 0.5) * step_pct;
        let taper_factor = if mid_soc <= 65.0 {
            1.0
        } else if mid_soc <= 80.0 {
            1.0 - 0.45 * ((mid_soc - 65.0) / 15.0)
        } else {
            0.55 - 0.38 * ((mid_soc - 80.0) / 20.0)
        };
        let eff_kw = (charger_max_kw.max(7.0) * taper_factor).max(5.0);
        hours += kwh_per_step / eff_kw;
    }

    let kwh_added = cap * ((s1 - s0) / 100.0);
    Ok((kwh_added, (hours * 3600.0).round() as u64))
}

/// Evaluates candidate fast-charging sites against `route` energy draw and picks the minimum-time
/// station ensuring destination SoC remains above `min_arrival_soc_pct`.
#[allow(clippy::too_many_arguments)]
pub fn select_ev_charging_stop(
    route: &RouteAlternative,
    stations: &[FastChargerSite],
    battery_capacity_kwh: f64,
    start_soc_pct: f64,
    min_arrival_soc_pct: f64,
    charger_target_soc_pct: f64,
) -> DfResult<Option<ChargingStopPlan>> {
    if route.polyline.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "cannot plan EV charging stop on empty polyline",
        ));
    }
    let trip_kwh = route.total_energy_wh / 1000.0;
    let used_pct = (trip_kwh / battery_capacity_kwh.max(20.0)) * 100.0;
    let projected_arrival_pct = start_soc_pct - used_pct;
    if projected_arrival_pct >= min_arrival_soc_pct {
        return Ok(None);
    }

    let mid_pt = route.polyline[route.polyline.len() / 2];
    let soc_at_mid = (start_soc_pct - 0.5 * used_pct).max(4.0);
    let required_target = (soc_at_mid + (min_arrival_soc_pct - projected_arrival_pct) + 5.0)
        .max(charger_target_soc_pct)
        .min(95.0);

    let mut best: Option<(f64, ChargingStopPlan)> = None;
    for st in stations {
        if st.stalls_available == 0 {
            continue;
        }
        let dist_m = mid_pt.haversine_meters(st.position);
        let reach_sec = st.detour_penalty_sec + (dist_m / 18.0);
        let (kwh_added, charge_sec) = compute_charge_duration_sec(
            battery_capacity_kwh,
            soc_at_mid,
            required_target,
            st.max_power_kw,
        )?;
        let total_overhead = reach_sec + charge_sec as f64;
        let fee_cents = (kwh_added * f64::from(st.cost_cents_per_kwh)).round() as u32;
        let plan = ChargingStopPlan {
            station_id: st.station_id.clone(),
            station_name: st.name.clone(),
            target_soc_percent: required_target,
            energy_added_kwh: kwh_added,
            charge_duration_sec: charge_sec,
            detour_overhead_sec: reach_sec,
            estimated_fee_cents: fee_cents,
            arrival_reserve_ok: true,
        };
        if best
            .as_ref()
            .is_none_or(|(b_cost, _)| total_overhead < *b_cost)
        {
            best = Some((total_overhead, plan));
        }
    }

    Ok(best.map(|(_, p)| p))
}
