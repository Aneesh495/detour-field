use serde::{Deserialize, Serialize};

use df_core::{DfResult, EpochSec, LatLon, sha256_bytes};
use df_policy::{
    FeedSourceMetadata, LawfulFeedKind, PermittedLicense, validate_public_incident_text,
};

use crate::events::{OverlayKind, RawOverlayInput, TrafficEffect};

/// Road-weather hazard classification influencing floating bridges, steep hills, and low-lying arterials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherHazardType {
    HighWindBridgeRestriction,
    CoastalOrValleyFlood,
    BlackIceAdvisory,
    HeavyFogVisibility,
}

/// Structured weather/hazard advisory convertible into lawful `RawOverlayInput` road effects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherRoadAdvisory {
    pub advisory_id: String,
    pub hazard: WeatherHazardType,
    pub publisher: String,
    pub road_name: String,
    pub anchor: LatLon,
    pub wind_gust_mph: f64,
    pub standing_water_cm: f64,
    pub start_epoch: EpochSec,
    pub valid_until_epoch: EpochSec,
    pub known_at_epoch: EpochSec,
}

impl WeatherRoadAdvisory {
    pub fn to_raw_overlay(&self) -> DfResult<RawOverlayInput> {
        let (title, desc, effect) = match self.hazard {
            WeatherHazardType::HighWindBridgeRestriction => {
                let closed = self.wind_gust_mph >= 55.0;
                let eff = if closed {
                    TrafficEffect::closed()
                } else {
                    TrafficEffect::slowdown(0.68, 95.0, 75.0)
                };
                (
                    format!("High Wind Advisory: {}", self.road_name),
                    format!(
                        "Bridge deck gusts {:.0} mph; {}",
                        self.wind_gust_mph,
                        if closed {
                            "floating bridge closed for safety"
                        } else {
                            "reduced bridge crossing speed"
                        }
                    ),
                    eff,
                )
            }
            WeatherHazardType::CoastalOrValleyFlood => {
                let closed = self.standing_water_cm >= 15.0;
                let eff = if closed {
                    TrafficEffect::closed()
                } else {
                    TrafficEffect::slowdown(0.55, 180.0, 110.0)
                };
                (
                    format!("Flood Advisory: {}", self.road_name),
                    format!("Standing roadway water {:.0} cm", self.standing_water_cm),
                    eff,
                )
            }
            WeatherHazardType::BlackIceAdvisory => (
                format!("Black Ice Advisory: {}", self.road_name),
                "Freezing pavement reported on elevated/grade segment".to_string(),
                TrafficEffect::slowdown(0.60, 140.0, 95.0),
            ),
            WeatherHazardType::HeavyFogVisibility => (
                format!("Dense Fog Advisory: {}", self.road_name),
                "Low visibility speed reduction".to_string(),
                TrafficEffect::slowdown(0.74, 80.0, 50.0),
            ),
        };
        validate_public_incident_text(&title, &desc)?;
        let digest =
            sha256_bytes(format!("{}:{}", self.advisory_id, self.known_at_epoch).as_bytes());
        Ok(RawOverlayInput {
            event_id: self.advisory_id.clone(),
            kind: OverlayKind::FloodHazard,
            title,
            description: desc,
            road_names: vec![self.road_name.clone()],
            direction_hint: None,
            coords: vec![self.anchor],
            start_epoch: self.start_epoch,
            valid_until_epoch: self.valid_until_epoch,
            known_at_epoch: self.known_at_epoch,
            confidence: 0.88,
            effect,
            source: FeedSourceMetadata {
                source_id: format!("weather-{}", self.advisory_id),
                publisher: self.publisher.clone(),
                kind: LawfulFeedKind::HazardWeatherAdvisory,
                license: PermittedLicense::PublicDomain,
                authoritative_epoch: self.start_epoch.min(self.known_at_epoch),
                known_at_epoch: self.known_at_epoch,
                valid_until_epoch: self.valid_until_epoch,
                max_allowed_age_sec: 14_400,
                payload_sha256: digest,
                independently_supplied: true,
            },
        })
    }
}
