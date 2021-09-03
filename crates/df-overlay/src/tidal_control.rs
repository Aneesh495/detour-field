use serde::{Deserialize, Serialize};

use df_core::{DfResult, EpochSec, LatLon, sha256_bytes};
use df_policy::{FeedSourceMetadata, LawfulFeedKind, PermittedLicense};

use crate::events::{OverlayKind, RawOverlayInput, TrafficEffect};

/// Dynamic reversible lane or ramp-meter control event issued by a DOT traffic management center.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TidalControlBulletin {
    pub bulletin_id: String,
    pub corridor_name: String,
    pub anchor: LatLon,
    pub direction_hint: String,
    pub reversed_closed_to_this_direction: bool,
    pub ramp_meter_delay_sec: f64,
    pub effective_start: EpochSec,
    pub effective_end: EpochSec,
    pub known_at_epoch: EpochSec,
}

impl TidalControlBulletin {
    pub fn to_raw_overlay(&self) -> DfResult<RawOverlayInput> {
        let effect = if self.reversed_closed_to_this_direction {
            TrafficEffect::closed()
        } else {
            TrafficEffect::slowdown(0.85, self.ramp_meter_delay_sec.max(0.0), 30.0)
        };
        let digest = sha256_bytes(self.bulletin_id.as_bytes());
        Ok(RawOverlayInput {
            event_id: self.bulletin_id.clone(),
            kind: OverlayKind::ReversibleLaneOverride,
            title: format!("Traffic Control: {}", self.corridor_name),
            description: if self.reversed_closed_to_this_direction {
                "Reversible express lanes closed to current direction during tidal transition"
                    .to_string()
            } else {
                format!(
                    "Active ramp meter control ({:.0}s nominal queue)",
                    self.ramp_meter_delay_sec
                )
            },
            road_names: vec![self.corridor_name.clone()],
            direction_hint: Some(self.direction_hint.clone()),
            coords: vec![self.anchor],
            start_epoch: self.effective_start,
            valid_until_epoch: self.effective_end,
            known_at_epoch: self.known_at_epoch,
            confidence: 0.96,
            effect,
            source: FeedSourceMetadata {
                source_id: format!("tmc-{}", self.bulletin_id),
                publisher: "Washington State DOT IT".to_string(),
                kind: LawfulFeedKind::VerifiedTrafficControl,
                license: PermittedLicense::PublicDomain,
                authoritative_epoch: self.effective_start.min(self.known_at_epoch),
                known_at_epoch: self.known_at_epoch,
                valid_until_epoch: self.effective_end,
                max_allowed_age_sec: 14_400,
                payload_sha256: digest,
                independently_supplied: false,
            },
        })
    }
}
