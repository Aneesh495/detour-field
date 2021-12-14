use serde::{Deserialize, Serialize};

use df_core::EpochSec;

use crate::events::{OverlayKind, SnappedOverlay, TrafficEffect};

/// Temporal intersection-over-union ratio in `[0.0, 1.0]` between two active windows.
pub fn temporal_overlap_iou(
    a_start: EpochSec,
    a_end: EpochSec,
    b_start: EpochSec,
    b_end: EpochSec,
) -> f64 {
    let i_start = a_start.max(b_start);
    let i_end = a_end.min(b_end);
    if i_end <= i_start {
        return 0.0;
    }
    let inter = (i_end - i_start) as f64;
    let union = (a_end.max(b_end) - a_start.min(b_start)).max(1) as f64;
    (inter / union).clamp(0.0, 1.0)
}

/// Summary cluster merging corroborating incident reports targeting the same edge and window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IncidentClusterSummary {
    pub cluster_id: String,
    pub edge_id: u32,
    pub edge_name: String,
    pub dominant_kind: OverlayKind,
    pub member_event_ids: Vec<String>,
    pub publishers: Vec<String>,
    pub fused_confidence: f64,
    pub earliest_start_epoch: EpochSec,
    pub latest_valid_until_epoch: EpochSec,
    pub conservative_effect: TrafficEffect,
}

fn decay_weight(age_sec: f64, half_life_sec: f64) -> f64 {
    if age_sec <= 0.0 {
        1.0
    } else {
        0.5_f64.powf(age_sec / half_life_sec.max(60.0))
    }
}

fn combine_conservative_effect(a: &TrafficEffect, b: &TrafficEffect) -> TrafficEffect {
    let lanes_override = match (a.lanes_open_override, b.lanes_open_override) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    };
    TrafficEffect {
        is_closed: a.is_closed || b.is_closed,
        speed_multiplier: a.speed_multiplier.min(b.speed_multiplier),
        extra_delay_mean_sec: a.extra_delay_mean_sec.max(b.extra_delay_mean_sec),
        extra_delay_std_sec: a.extra_delay_std_sec.max(b.extra_delay_std_sec),
        lanes_open_override: lanes_override,
        stop_factor_delta: a.stop_factor_delta.max(b.stop_factor_delta),
    }
}

/// Clusters snapped overlays sharing an edge and overlapping time windows (`iou >= min_iou`),
/// fusing multi-source confidence via noisy-OR with freshness half-life decay.
pub fn cluster_corroborating_incidents(
    overlays: &[SnappedOverlay],
    eval_epoch: EpochSec,
    min_iou: f64,
    freshness_half_life_sec: f64,
) -> Vec<IncidentClusterSummary> {
    let mut assigned = vec![false; overlays.len()];
    let mut clusters = Vec::new();

    for i in 0..overlays.len() {
        if assigned[i] {
            continue;
        }
        assigned[i] = true;
        let anchor = &overlays[i];
        let mut members = vec![anchor];

        for j in (i + 1)..overlays.len() {
            if assigned[j] {
                continue;
            }
            let cand = &overlays[j];
            if cand.edge_id != anchor.edge_id {
                continue;
            }
            let iou = temporal_overlap_iou(
                anchor.start_epoch,
                anchor.valid_until_epoch,
                cand.start_epoch,
                cand.valid_until_epoch,
            );
            if iou >= min_iou {
                assigned[j] = true;
                members.push(cand);
            }
        }

        // Noisy-OR fused confidence with temporal freshness weighting.
        let mut complement_prob = 1.0;
        let mut dominant_kind = anchor.kind;
        let mut effect = anchor.effect.clone();
        let mut earliest_start = anchor.start_epoch;
        let mut latest_valid = anchor.valid_until_epoch;
        let mut event_ids = Vec::new();
        let mut publishers = Vec::new();

        for m in &members {
            let age = (eval_epoch - m.known_at_epoch).max(0) as f64;
            let eff_conf =
                (m.confidence * decay_weight(age, freshness_half_life_sec)).clamp(0.0, 0.99);
            complement_prob *= 1.0 - eff_conf;
            if m.kind.authority_rank() > dominant_kind.authority_rank() {
                dominant_kind = m.kind;
            }
            effect = combine_conservative_effect(&effect, &m.effect);
            earliest_start = earliest_start.min(m.start_epoch);
            latest_valid = latest_valid.max(m.valid_until_epoch);
            event_ids.push(m.event_id.clone());
            if !publishers.contains(&m.publisher) {
                publishers.push(m.publisher.clone());
            }
        }

        clusters.push(IncidentClusterSummary {
            cluster_id: format!("cluster-{}-{}", anchor.edge_id, anchor.event_id),
            edge_id: anchor.edge_id,
            edge_name: anchor.edge_name.clone(),
            dominant_kind,
            member_event_ids: event_ids,
            publishers,
            fused_confidence: (1.0 - complement_prob).clamp(0.0, 1.0),
            earliest_start_epoch: earliest_start,
            latest_valid_until_epoch: latest_valid,
            conservative_effect: effect,
        });
    }

    clusters.sort_by(|a, b| {
        b.fused_confidence
            .total_cmp(&a.fused_confidence)
            .then_with(|| a.cluster_id.cmp(&b.cluster_id))
    });
    clusters
}
