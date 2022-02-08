use serde::{Deserialize, Serialize};

use df_osm::{RoadClass, RoadEdge};

use crate::events::{OverlayKind, SnappedOverlay};

/// Standardized qualitative disruption severity tier surfaced in CLI/UI badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisruptionSeverityTier {
    Low,
    Moderate,
    High,
    CriticalClosure,
}

/// Quantitative severity score (`0..=100`) integrating closure state, lane drop, delay, and road class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoredIncidentSeverity {
    pub event_id: String,
    pub edge_id: u32,
    pub edge_name: String,
    pub score_0_to_100: f64,
    pub tier: DisruptionSeverityTier,
}

fn road_importance_weight(edge: Option<&RoadEdge>) -> f64 {
    let Some(e) = edge else {
        return 1.0;
    };
    let class_w = match e.class {
        RoadClass::Motorway | RoadClass::Trunk => 1.35,
        RoadClass::Primary | RoadClass::MotorwayLink => 1.15,
        RoadClass::Secondary => 1.0,
        RoadClass::Ferry => 1.4,
        _ => 0.85,
    };
    if e.is_bridge || e.is_tunnel {
        class_w * 1.15
    } else {
        class_w
    }
}

/// Computes normalized `0..=100` roadway disruption severity scores sorted descending.
pub fn score_overlay_severities(
    edges: &[RoadEdge],
    overlays: &[SnappedOverlay],
) -> Vec<ScoredIncidentSeverity> {
    let mut scored: Vec<ScoredIncidentSeverity> = overlays
        .iter()
        .map(|ov| {
            let edge = edges.get(ov.edge_id as usize);
            let w = road_importance_weight(edge);

            let base_raw = if ov.effect.is_closed {
                88.0
            } else {
                let speed_loss = (1.0 - ov.effect.speed_multiplier).clamp(0.0, 1.0) * 55.0;
                let delay_term = (ov.effect.extra_delay_mean_sec / 600.0).min(1.0) * 35.0;
                let kind_bonus = match ov.kind {
                    OverlayKind::PoliceReportedClosure | OverlayKind::OfficialClosure => 18.0,
                    OverlayKind::FloodHazard => 15.0,
                    OverlayKind::RoadWorks | OverlayKind::LaneBlockage => 8.0,
                    _ => 3.0,
                };
                speed_loss + delay_term + kind_bonus
            };

            let score = (base_raw * w * ov.confidence.clamp(0.3, 1.0)).clamp(0.0, 100.0);
            let tier = if ov.effect.is_closed || score >= 82.0 {
                DisruptionSeverityTier::CriticalClosure
            } else if score >= 55.0 {
                DisruptionSeverityTier::High
            } else if score >= 28.0 {
                DisruptionSeverityTier::Moderate
            } else {
                DisruptionSeverityTier::Low
            };

            ScoredIncidentSeverity {
                event_id: ov.event_id.clone(),
                edge_id: ov.edge_id,
                edge_name: ov.edge_name.clone(),
                score_0_to_100: score,
                tier,
            }
        })
        .collect();

    scored.sort_by(|a, b| {
        b.score_0_to_100
            .total_cmp(&a.score_0_to_100)
            .then_with(|| a.event_id.cmp(&b.event_id))
    });
    scored
}
