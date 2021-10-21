use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::EpochSec;

use crate::events::SnappedOverlay;
use crate::revision::OverlayRevision;

/// Structural transition category between two consecutive `OverlayRevision` snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayChangeKind {
    Added,
    RemovedOrExpired,
    EscalatedToClosure,
    RelaxedFromClosure,
    SeverityAdjusted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayDiffItem {
    pub edge_id: u32,
    pub edge_name: String,
    pub change: OverlayChangeKind,
    pub event_id: String,
    pub summary: String,
}

/// Complete deterministic diff between two `OverlayRevision` instances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayRevisionDiff {
    pub from_revision_sha256: String,
    pub to_revision_sha256: String,
    pub from_eval_epoch: EpochSec,
    pub to_eval_epoch: EpochSec,
    pub changes: Vec<OverlayDiffItem>,
    pub narrative: String,
}

pub fn diff_overlay_revisions(
    prev: &OverlayRevision,
    next: &OverlayRevision,
) -> OverlayRevisionDiff {
    let prev_map: HashMap<u32, &SnappedOverlay> = prev
        .active_overlays
        .iter()
        .map(|o| (o.edge_id, o))
        .collect();
    let next_map: HashMap<u32, &SnappedOverlay> = next
        .active_overlays
        .iter()
        .map(|o| (o.edge_id, o))
        .collect();

    let mut changes = Vec::new();
    for (&eid, n_ov) in &next_map {
        match prev_map.get(&eid) {
            None => changes.push(OverlayDiffItem {
                edge_id: eid,
                edge_name: n_ov.edge_name.clone(),
                change: OverlayChangeKind::Added,
                event_id: n_ov.event_id.clone(),
                summary: format!("New {}: {}", n_ov.title, n_ov.description),
            }),
            Some(p_ov) => {
                if !p_ov.effect.is_closed && n_ov.effect.is_closed {
                    changes.push(OverlayDiffItem {
                        edge_id: eid,
                        edge_name: n_ov.edge_name.clone(),
                        change: OverlayChangeKind::EscalatedToClosure,
                        event_id: n_ov.event_id.clone(),
                        summary: format!("Corridor {} escalated to full closure", n_ov.edge_name),
                    });
                } else if p_ov.effect.is_closed && !n_ov.effect.is_closed {
                    changes.push(OverlayDiffItem {
                        edge_id: eid,
                        edge_name: n_ov.edge_name.clone(),
                        change: OverlayChangeKind::RelaxedFromClosure,
                        event_id: n_ov.event_id.clone(),
                        summary: format!(
                            "Full closure lifted on {} (work zone active)",
                            n_ov.edge_name
                        ),
                    });
                } else if (p_ov.effect.speed_multiplier - n_ov.effect.speed_multiplier).abs() > 0.05
                {
                    changes.push(OverlayDiffItem {
                        edge_id: eid,
                        edge_name: n_ov.edge_name.clone(),
                        change: OverlayChangeKind::SeverityAdjusted,
                        event_id: n_ov.event_id.clone(),
                        summary: format!(
                            "Speed multiplier changed {:.2} -> {:.2}",
                            p_ov.effect.speed_multiplier, n_ov.effect.speed_multiplier
                        ),
                    });
                }
            }
        }
    }

    for (&eid, p_ov) in &prev_map {
        if !next_map.contains_key(&eid) {
            changes.push(OverlayDiffItem {
                edge_id: eid,
                edge_name: p_ov.edge_name.clone(),
                change: OverlayChangeKind::RemovedOrExpired,
                event_id: p_ov.event_id.clone(),
                summary: format!(
                    "Overlay {} cleared or expired on {}",
                    p_ov.event_id, p_ov.edge_name
                ),
            });
        }
    }

    changes.sort_by_key(|c| c.edge_id);
    let narrative = if changes.is_empty() {
        "No active overlay changes between revisions.".to_string()
    } else {
        format!(
            "{} overlay change(s) detected across corridor.",
            changes.len()
        )
    };

    OverlayRevisionDiff {
        from_revision_sha256: prev.overlay_revision_sha256.clone(),
        to_revision_sha256: next.overlay_revision_sha256.clone(),
        from_eval_epoch: prev.eval_epoch,
        to_eval_epoch: next.eval_epoch,
        changes,
        narrative,
    }
}
