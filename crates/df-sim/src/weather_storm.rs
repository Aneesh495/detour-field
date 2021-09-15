use serde::{Deserialize, Serialize};

use df_core::{DfResult, EpochSec, LatLon};
use df_overlay::{RawOverlayInput, WeatherHazardType, WeatherRoadAdvisory};

/// Adversarial Puget Sound storm regime generating correlated bridge wind & valley flood hazards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PugetSoundStormScenario {
    pub scenario_id: String,
    pub wind_gust_mph: f64,
    pub rainfall_mm_hr: f64,
    pub start_epoch: EpochSec,
    pub duration_sec: u64,
}

impl PugetSoundStormScenario {
    pub fn generate_overlays(&self) -> DfResult<Vec<RawOverlayInput>> {
        let valid_until = self.start_epoch + self.duration_sec as i64;
        let known_at = self.start_epoch - 300;
        let mut out = Vec::new();

        // SR 520 floating bridge wind advisory.
        out.push(
            WeatherRoadAdvisory {
                advisory_id: format!("{}-sr520-wind", self.scenario_id),
                hazard: WeatherHazardType::HighWindBridgeRestriction,
                publisher: "NWS Seattle".to_string(),
                road_name: "SR 520 Bridge".to_string(),
                anchor: LatLon::new(47.6410, -122.2560)?,
                wind_gust_mph: self.wind_gust_mph,
                standing_water_cm: 0.0,
                start_epoch: self.start_epoch,
                valid_until_epoch: valid_until,
                known_at_epoch: known_at,
            }
            .to_raw_overlay()?,
        );

        // I-5 Ship Canal / Montlake rain-flood drainage advisory when rainfall > 20 mm/hr.
        if self.rainfall_mm_hr >= 20.0 {
            out.push(
                WeatherRoadAdvisory {
                    advisory_id: format!("{}-montlake-flood", self.scenario_id),
                    hazard: WeatherHazardType::CoastalOrValleyFlood,
                    publisher: "Seattle DOT".to_string(),
                    road_name: "Montlake".to_string(),
                    anchor: LatLon::new(47.6435, -122.3035)?,
                    wind_gust_mph: self.wind_gust_mph,
                    standing_water_cm: (self.rainfall_mm_hr - 10.0).max(5.0),
                    start_epoch: self.start_epoch,
                    valid_until_epoch: valid_until,
                    known_at_epoch: known_at,
                }
                .to_raw_overlay()?,
            );
        }

        Ok(out)
    }
}
