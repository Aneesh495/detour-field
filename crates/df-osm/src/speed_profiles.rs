use serde::{Deserialize, Serialize};

use df_core::{EpochSec, TimeZoneRule};

use crate::access::RoadClass;

/// Diurnal 24-hour speed multiplier curve (24 hourly factors) capturing commute peaking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiurnalSpeedProfile {
    pub profile_id: String,
    pub weekday_hourly_factors: [f64; 24],
    pub weekend_hourly_factors: [f64; 24],
}

impl DiurnalSpeedProfile {
    pub fn puget_sound_highway_default() -> Self {
        Self {
            profile_id: "puget-highway-24h".to_string(),
            weekday_hourly_factors: [
                1.00, 1.00, 1.00, 1.00, 0.99, 0.95, 0.86, 0.68, 0.64, 0.78, 0.88, 0.90, 0.89, 0.88,
                0.82, 0.67, 0.59, 0.62, 0.76, 0.88, 0.94, 0.97, 0.99, 1.00,
            ],
            weekend_hourly_factors: [
                1.00, 1.00, 1.00, 1.00, 1.00, 0.99, 0.98, 0.95, 0.92, 0.88, 0.84, 0.81, 0.79, 0.79,
                0.80, 0.81, 0.83, 0.86, 0.90, 0.93, 0.96, 0.98, 0.99, 1.00,
            ],
        }
    }

    pub fn urban_arterial_default() -> Self {
        Self {
            profile_id: "urban-arterial-24h".to_string(),
            weekday_hourly_factors: [
                1.00, 1.00, 1.00, 1.00, 0.98, 0.94, 0.88, 0.74, 0.70, 0.80, 0.85, 0.84, 0.81, 0.82,
                0.79, 0.70, 0.64, 0.66, 0.77, 0.86, 0.92, 0.96, 0.98, 1.00,
            ],
            weekend_hourly_factors: [
                1.00, 1.00, 1.00, 1.00, 1.00, 0.99, 0.97, 0.94, 0.90, 0.86, 0.83, 0.80, 0.78, 0.78,
                0.79, 0.80, 0.82, 0.85, 0.88, 0.91, 0.95, 0.97, 0.99, 1.00,
            ],
        }
    }

    /// Interpolates smooth speed multiplier at `epoch_sec` in local wall-clock time.
    pub fn factor_at(&self, tz: TimeZoneRule, epoch_sec: EpochSec) -> f64 {
        let local = tz.to_local(epoch_sec);
        let table = if local.is_weekend() {
            &self.weekend_hourly_factors
        } else {
            &self.weekday_hourly_factors
        };
        let h0 = (local.hour as usize) % 24;
        let h1 = (h0 + 1) % 24;
        let frac = (local.minute as f64 * 60.0 + local.second as f64) / 3600.0;
        let v = table[h0] * (1.0 - frac) + table[h1] * frac;
        v.clamp(0.25, 1.05)
    }
}

/// Computes time-of-day speed factor for a given `RoadClass` and local epoch.
pub fn class_diurnal_speed_factor(class: RoadClass, tz: TimeZoneRule, epoch_sec: EpochSec) -> f64 {
    match class {
        RoadClass::Ferry => 1.0,
        RoadClass::Motorway | RoadClass::MotorwayLink | RoadClass::Trunk => {
            DiurnalSpeedProfile::puget_sound_highway_default().factor_at(tz, epoch_sec)
        }
        _ => DiurnalSpeedProfile::urban_arterial_default().factor_at(tz, epoch_sec),
    }
}
