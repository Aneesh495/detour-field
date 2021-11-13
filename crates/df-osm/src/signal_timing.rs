use serde::{Deserialize, Serialize};

use crate::access::RoadClass;

/// Signalized intersection timing plan for Webster uniform + incremental queue delay estimation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SignalPhasePlan {
    pub cycle_length_sec: f64,
    pub green_through_sec: f64,
    pub green_left_sec: f64,
    pub saturation_flow_vphpl: f64,
    pub progression_factor: f64,
}

impl SignalPhasePlan {
    pub fn urban_arterial_default() -> Self {
        Self {
            cycle_length_sec: 90.0,
            green_through_sec: 42.0,
            green_left_sec: 14.0,
            saturation_flow_vphpl: 1850.0,
            progression_factor: 0.90,
        }
    }

    pub fn downtown_grid_default() -> Self {
        Self {
            cycle_length_sec: 75.0,
            green_through_sec: 32.0,
            green_left_sec: 10.0,
            saturation_flow_vphpl: 1700.0,
            progression_factor: 0.85,
        }
    }

    /// Computes expected control delay in seconds using the HCM / Webster formulation
    /// for a given turn angle `angle_deg` and volume-to-capacity saturation ratio `vc_ratio`.
    pub fn estimate_control_delay_sec(&self, angle_deg: f64, vc_ratio: f64) -> f64 {
        let c = self.cycle_length_sec.max(30.0);
        let vc = vc_ratio.clamp(0.05, 1.15);
        let abs_a = angle_deg.abs();

        let effective_green = if angle_deg < -30.0 && abs_a <= 135.0 {
            self.green_left_sec.clamp(6.0, c * 0.45)
        } else if angle_deg > 30.0 && abs_a <= 135.0 {
            // Right turns often benefit from right-turn-on-red or shared phase.
            (self.green_through_sec * 1.15).min(c * 0.8)
        } else if abs_a > 135.0 {
            self.green_left_sec * 0.85
        } else {
            self.green_through_sec.clamp(10.0, c * 0.85)
        };

        let g_over_c = (effective_green / c).clamp(0.08, 0.90);
        let uniform_num = 0.5 * c * (1.0 - g_over_c).powi(2);
        let uniform_den = (1.0 - (vc.min(1.0) * g_over_c)).max(0.1);
        let d1 = (uniform_num / uniform_den) * self.progression_factor;

        // Incremental overflow delay term (HCM d2) scaled for 15-min analysis period (T = 0.25 hr).
        let cap_vph = (self.saturation_flow_vphpl * g_over_c).max(120.0);
        let t_hr = 0.25;
        let x_minus_1 = vc - 1.0;
        let disc = (x_minus_1 * x_minus_1 + (8.0 * 0.5 * vc) / (cap_vph * t_hr)).max(0.0);
        let d2 = 900.0 * t_hr * (x_minus_1 + disc.sqrt());

        let right_turn_credit = if angle_deg > 30.0 && abs_a <= 135.0 {
            0.72
        } else {
            1.0
        };
        ((d1 + d2) * right_turn_credit).clamp(1.0, 180.0)
    }
}

/// Selects an appropriate signal timing plan and nominal saturation ratio for an intersection transition.
pub fn intersection_signal_delay(
    from_class: RoadClass,
    to_class: RoadClass,
    angle_deg: f64,
    is_signalized: bool,
    is_peak_hour: bool,
) -> f64 {
    if !is_signalized || matches!(from_class, RoadClass::Motorway | RoadClass::Ferry) {
        return 0.0;
    }
    let plan = if matches!(to_class, RoadClass::Residential | RoadClass::Service) {
        SignalPhasePlan::downtown_grid_default()
    } else {
        SignalPhasePlan::urban_arterial_default()
    };
    let vc = if is_peak_hour { 0.88 } else { 0.48 };
    plan.estimate_control_delay_sec(angle_deg, vc)
}
