use serde::{Deserialize, Serialize};

use df_core::{
    AmbientConditions, DfResult, LatLon, VehicleProfile, estimate_detailed_segment_energy,
};
use df_search::{ChargingStopPlan, FastChargerSite, RouteAlternative, select_ev_charging_stop};

/// Detailed EV corridor mission energy + charging feasibility breakdown across ambient temperatures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvCorridorEnergyMission {
    pub route_id: String,
    pub temperature_c: f64,
    pub total_kwh: f64,
    pub regen_recovered_kwh: f64,
    pub hvac_overhead_kwh: f64,
    pub start_soc_percent: f64,
    pub projected_arrival_soc_percent: f64,
    pub charging_stop: Option<ChargingStopPlan>,
}

/// Curated Puget Sound regional public DC fast-charging hubs (neutral public corridor catalog).
pub fn puget_sound_fast_chargers() -> Vec<FastChargerSite> {
    vec![
        FastChargerSite {
            station_id: "chg-seattle-core".to_string(),
            name: "Seattle Waterfront DC Hub".to_string(),
            position: LatLon {
                lat: 47.6102,
                lon: -122.3410,
            },
            max_power_kw: 250.0,
            stalls_available: 6,
            detour_penalty_sec: 140.0,
            cost_cents_per_kwh: 42,
        },
        FastChargerSite {
            station_id: "chg-bellevue-dt".to_string(),
            name: "Bellevue Transit Fast Charge".to_string(),
            position: LatLon {
                lat: 47.6168,
                lon: -122.1965,
            },
            max_power_kw: 350.0,
            stalls_available: 8,
            detour_penalty_sec: 120.0,
            cost_cents_per_kwh: 39,
        },
        FastChargerSite {
            station_id: "chg-mercer-island".to_string(),
            name: "Mercer Island Park & Charge".to_string(),
            position: LatLon {
                lat: 47.5865,
                lon: -122.2385,
            },
            max_power_kw: 150.0,
            stalls_available: 4,
            detour_penalty_sec: 95.0,
            cost_cents_per_kwh: 36,
        },
    ]
}

/// Simulates cold/warm weather HVAC drain + grade regen across `route` and inserts an optimal
/// DC fast-charging stop if destination SoC falls below `min_arrival_soc_pct`.
pub fn evaluate_ev_corridor_mission(
    route: &RouteAlternative,
    vehicle: &VehicleProfile,
    ambient_temp_c: f64,
    battery_capacity_kwh: f64,
    start_soc_percent: f64,
    min_arrival_soc_pct: f64,
) -> DfResult<EvCorridorEnergyMission> {
    let cond = AmbientConditions {
        temperature_c: ambient_temp_c,
        headwind_mps: 3.0,
        wet_pavement_rolling_mult: 1.0,
    };
    let est = estimate_detailed_segment_energy(
        vehicle,
        route.distance_m,
        (route.distance_m / route.distribution.p50_sec.max(1.0)).clamp(5.0, 32.0),
        0.5,
        0.25,
        cond,
    );
    let total_kwh = est.total_wh.0 / 1000.0;
    let regen_kwh = est.regen_recovered_wh / 1000.0;
    let hvac_kwh = est.hvac_aux_wh / 1000.0;
    let used_pct = (total_kwh / battery_capacity_kwh.max(20.0)) * 100.0;
    let projected_arrival = (start_soc_percent - used_pct).max(0.0);

    let charging_stop = select_ev_charging_stop(
        route,
        &puget_sound_fast_chargers(),
        battery_capacity_kwh,
        start_soc_percent,
        min_arrival_soc_pct,
        80.0,
    )?;

    Ok(EvCorridorEnergyMission {
        route_id: route.route_id.clone(),
        temperature_c: ambient_temp_c,
        total_kwh,
        regen_recovered_kwh: regen_kwh,
        hvac_overhead_kwh: hvac_kwh,
        start_soc_percent,
        projected_arrival_soc_percent: projected_arrival,
        charging_stop,
    })
}
