use serde::{Deserialize, Serialize};

use crate::units::{GramsCo2, WattHours};
use crate::vehicle::{Drivetrain, VehicleProfile};

/// Ambient temperature and road-weather modifiers affecting energy consumption and EV range.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AmbientConditions {
    pub temperature_c: f64,
    pub headwind_mps: f64,
    pub wet_pavement_rolling_mult: f64,
}

impl Default for AmbientConditions {
    fn default() -> Self {
        Self {
            temperature_c: 12.0,
            headwind_mps: 0.0,
            wet_pavement_rolling_mult: 1.0,
        }
    }
}

/// Detailed energy, fuel, and CO2 breakdown for a road segment traversal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SegmentEnergyEstimate {
    pub total_wh: WattHours,
    pub propulsion_wh: f64,
    pub regen_recovered_wh: f64,
    pub hvac_aux_wh: f64,
    pub co2_grams: GramsCo2,
}

/// Computes multi-regime energy and emissions breakdown across EV, Hybrid, and ICE drivetrains.
pub fn estimate_detailed_segment_energy(
    vehicle: &VehicleProfile,
    length_m: f64,
    speed_mps: f64,
    grade_percent: f64,
    stop_factor: f64,
    ambient: AmbientConditions,
) -> SegmentEnergyEstimate {
    let len = length_m.max(0.0);
    let v = speed_mps.clamp(1.0, 45.0);
    let duration_hr = (len / v) / 3600.0;
    let air_v = (v + ambient.headwind_mps).max(0.5);

    let g = 9.80665;
    let air_density = 1.225;
    let slope = (grade_percent / 100.0).clamp(-0.25, 0.25);

    let f_roll = vehicle.mass_kg * g * vehicle.rolling_coeff * ambient.wet_pavement_rolling_mult;
    let f_aero = 0.5 * air_density * vehicle.drag_area_m2 * air_v * air_v;
    let f_grade = vehicle.mass_kg * g * slope;
    let mech_j = (f_roll + f_aero + f_grade) * len;

    let kinetic_j = 0.5 * vehicle.mass_kg * v * v;
    let accel_j = stop_factor.clamp(0.0, 3.0) * kinetic_j * (len / 400.0);

    // Cold-weather battery internal resistance and cabin heating factor.
    let thermal_aux_watts = if ambient.temperature_c < 8.0 {
        1_800.0 + (8.0 - ambient.temperature_c) * 95.0
    } else if ambient.temperature_c > 26.0 {
        1_400.0 + (ambient.temperature_c - 26.0) * 80.0
    } else {
        450.0
    };
    let hvac_aux_wh = thermal_aux_watts * duration_hr;

    let (propulsion_wh, regen_recovered_wh) = if mech_j >= 0.0 {
        let prop = ((mech_j + accel_j) / vehicle.powertrain_efficiency) / 3600.0;
        (prop, 0.0)
    } else {
        // Regenerative braking saturates at ~45 kW continuous downhill capture.
        let raw_rec_wh = ((-mech_j) * vehicle.regen_efficiency) / 3600.0;
        let max_rec_wh = 45_000.0 * duration_hr;
        let rec_wh = raw_rec_wh.min(max_rec_wh);
        let stop_wh = (accel_j / vehicle.powertrain_efficiency) / 3600.0;
        (stop_wh, rec_wh)
    };

    let net_wh = (propulsion_wh - regen_recovered_wh + hvac_aux_wh).max(-0.4 * hvac_aux_wh);
    let co2_per_wh = match vehicle.drivetrain {
        // WA Puget Sound hydro-heavy grid intensity (~0.095 kg CO2 / kWh = 0.095 g/Wh).
        Drivetrain::BatteryEv => 0.095,
        Drivetrain::Hybrid => 0.165,
        Drivetrain::IceGasoline => 0.255,
    };

    SegmentEnergyEstimate {
        total_wh: WattHours(net_wh),
        propulsion_wh,
        regen_recovered_wh,
        hvac_aux_wh,
        co2_grams: GramsCo2((net_wh.max(0.0)) * co2_per_wh),
    }
}
