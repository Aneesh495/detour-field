use serde::{Deserialize, Serialize};

use df_core::{EpochSec, LatLon};
use df_policy::{FeedSourceMetadata, LawfulFeedKind};

/// Lawful event-time overlay categories permitted in Detour Field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayKind {
    AuthorizedCongestion,
    OfficialClosure,
    RoadWorks,
    FloodHazard,
    LaneBlockage,
    PoliceReportedClosure,
    ReversibleLaneOverride,
}

impl OverlayKind {
    pub fn from_feed_kind(kind: LawfulFeedKind, closed: bool) -> Self {
        if closed {
            match kind {
                LawfulFeedKind::PoliceReportedClosure => Self::PoliceReportedClosure,
                LawfulFeedKind::HazardWeatherAdvisory => Self::FloodHazard,
                LawfulFeedKind::OfficialDotWzdx => Self::RoadWorks,
                _ => Self::OfficialClosure,
            }
        } else {
            match kind {
                LawfulFeedKind::OfficialDotWzdx => Self::RoadWorks,
                LawfulFeedKind::HazardWeatherAdvisory => Self::FloodHazard,
                LawfulFeedKind::VerifiedTrafficControl => Self::AuthorizedCongestion,
                _ => Self::LaneBlockage,
            }
        }
    }

    pub fn authority_rank(self) -> u8 {
        match self {
            Self::PoliceReportedClosure => 7,
            Self::OfficialClosure => 6,
            Self::FloodHazard => 5,
            Self::RoadWorks => 4,
            Self::ReversibleLaneOverride => 3,
            Self::LaneBlockage => 2,
            Self::AuthorizedCongestion => 1,
        }
    }
}

/// Quantitative traffic & legality effect produced by an active overlay event on a road edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrafficEffect {
    pub is_closed: bool,
    pub speed_multiplier: f64,
    pub extra_delay_mean_sec: f64,
    pub extra_delay_std_sec: f64,
    pub lanes_open_override: Option<u8>,
    pub stop_factor_delta: f64,
}

impl TrafficEffect {
    pub fn closed() -> Self {
        Self {
            is_closed: true,
            speed_multiplier: 0.0,
            extra_delay_mean_sec: 0.0,
            extra_delay_std_sec: 0.0,
            lanes_open_override: Some(0),
            stop_factor_delta: 0.0,
        }
    }

    pub fn slowdown(
        speed_multiplier: f64,
        extra_delay_mean_sec: f64,
        extra_delay_std_sec: f64,
    ) -> Self {
        Self {
            is_closed: false,
            speed_multiplier: speed_multiplier.clamp(0.05, 1.0),
            extra_delay_mean_sec: extra_delay_mean_sec.max(0.0),
            extra_delay_std_sec: extra_delay_std_sec.max(0.0),
            lanes_open_override: None,
            stop_factor_delta: 0.5,
        }
    }
}

/// Raw normalized incident/control candidate prior to road-graph snapping & deduplication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawOverlayInput {
    pub event_id: String,
    pub kind: OverlayKind,
    pub title: String,
    pub description: String,
    pub road_names: Vec<String>,
    pub direction_hint: Option<String>,
    pub coords: Vec<LatLon>,
    pub start_epoch: EpochSec,
    pub valid_until_epoch: EpochSec,
    pub known_at_epoch: EpochSec,
    pub confidence: f64,
    pub effect: TrafficEffect,
    pub source: FeedSourceMetadata,
}

/// Road-snapped overlay bound to one directed `RoadEdge` inside an `OverlayRevision`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnappedOverlay {
    pub event_id: String,
    pub dedup_group_id: String,
    pub edge_id: u32,
    pub edge_name: String,
    pub kind: OverlayKind,
    pub title: String,
    pub description: String,
    pub start_epoch: EpochSec,
    pub valid_until_epoch: EpochSec,
    pub known_at_epoch: EpochSec,
    pub confidence: f64,
    pub snap_distance_m: f64,
    pub bearing_agreement: f64,
    pub effect: TrafficEffect,
    pub source_id: String,
    pub publisher: String,
    pub license: String,
    pub duplicate_sources_merged: Vec<String>,
}
