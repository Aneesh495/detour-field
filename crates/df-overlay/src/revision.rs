use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DegradedMode, DfResult, EpochSec, canonical_sha256};
use df_osm::RoadGraph;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog, PolicyVerdict};

use crate::events::{RawOverlayInput, SnappedOverlay, TrafficEffect};
use crate::normalize::normalize_and_snap_overlay;

/// Immutable compiled overlay revision decoupled from SpatialClip and RoadGraphRevision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayRevision {
    pub graph_revision_sha256: String,
    pub eval_epoch: EpochSec,
    pub active_overlays: Vec<SnappedOverlay>,
    pub dropped_expired_count: usize,
    pub dropped_future_count: usize,
    pub deduplicated_merged_count: usize,
    pub rejected_policy_count: usize,
    pub degraded_mode: DegradedMode,
    pub overlay_revision_sha256: String,
}

impl OverlayRevision {
    /// Builds an immutable causal OverlayRevision at `eval_epoch` (`known_at <= eval_epoch`),
    /// enforcing feed policy, expiration TTL, and duplicate overlay merging.
    pub fn compile(
        graph: &RoadGraph,
        registry: &FeedPolicyRegistry,
        inputs: &[RawOverlayInput],
        eval_epoch: EpochSec,
        source_frame: CoordFrame,
        max_snap_dist_m: f64,
        audit: &mut PolicyAuditLog,
    ) -> DfResult<Self> {
        let mut dropped_expired_count = 0usize;
        let mut dropped_future_count = 0usize;
        let mut rejected_policy_count = 0usize;
        let mut snapped_all: Vec<SnappedOverlay> = Vec::new();

        for raw in inputs {
            // Causal boundary: future observations are never visible at eval_epoch.
            if raw.known_at_epoch > eval_epoch {
                dropped_future_count += 1;
                continue;
            }
            // Enforce feed expiration and source authorization.
            if eval_epoch > raw.valid_until_epoch {
                dropped_expired_count += 1;
                audit.record(
                    eval_epoch,
                    "overlay_expiry",
                    &raw.event_id,
                    PolicyVerdict::DegradedFallback,
                    format!(
                        "dropped expired overlay (valid_until={}, eval={})",
                        raw.valid_until_epoch, eval_epoch
                    ),
                )?;
                continue;
            }
            if let Err(err) = registry.authorize(&raw.source, eval_epoch, true) {
                if err.code == df_core::ErrorCode::PolicyExpiredFeed {
                    dropped_expired_count += 1;
                } else {
                    rejected_policy_count += 1;
                }
                audit.record(
                    eval_epoch,
                    "overlay_policy",
                    &raw.event_id,
                    PolicyVerdict::Rejected,
                    err.to_string(),
                )?;
                continue;
            }

            match normalize_and_snap_overlay(graph, raw, source_frame, max_snap_dist_m) {
                Ok(mut items) => {
                    audit.record(
                        eval_epoch,
                        "overlay_ingest",
                        &raw.event_id,
                        PolicyVerdict::Accepted,
                        format!("snapped to {} directed edge(s)", items.len()),
                    )?;
                    snapped_all.append(&mut items);
                }
                Err(err) => {
                    rejected_policy_count += 1;
                    audit.record(
                        eval_epoch,
                        "overlay_sanity",
                        &raw.event_id,
                        PolicyVerdict::Rejected,
                        err.to_string(),
                    )?;
                }
            }
        }

        // Deduplicate overlapping overlays on the same edge whose active windows overlap.
        let mut dedup_map: HashMap<u32, Vec<SnappedOverlay>> = HashMap::new();
        let mut deduplicated_merged_count = 0usize;

        for item in snapped_all {
            let bucket = dedup_map.entry(item.edge_id).or_default();
            if let Some(existing) = bucket.iter_mut().find(|ex| {
                ex.start_epoch <= item.valid_until_epoch && item.start_epoch <= ex.valid_until_epoch
            }) {
                deduplicated_merged_count += 1;
                existing
                    .duplicate_sources_merged
                    .push(format!("{}:{}", item.source_id, item.event_id));
                // Keep the stricter closure/delay and higher-authority classification.
                if item.effect.is_closed && !existing.effect.is_closed {
                    existing.effect.is_closed = true;
                    existing.effect.speed_multiplier = 0.0;
                    existing.effect.lanes_open_override = Some(0);
                } else {
                    existing.effect.speed_multiplier = existing
                        .effect
                        .speed_multiplier
                        .min(item.effect.speed_multiplier);
                    existing.effect.extra_delay_mean_sec = existing
                        .effect
                        .extra_delay_mean_sec
                        .max(item.effect.extra_delay_mean_sec);
                    existing.effect.extra_delay_std_sec = existing
                        .effect
                        .extra_delay_std_sec
                        .max(item.effect.extra_delay_std_sec);
                }
                if item.kind.authority_rank() > existing.kind.authority_rank() {
                    existing.kind = item.kind;
                    existing.title = item.title;
                }
                existing.confidence = existing.confidence.max(item.confidence);
            } else {
                bucket.push(item);
            }
        }

        let mut active_overlays: Vec<SnappedOverlay> = dedup_map.into_values().flatten().collect();
        active_overlays.sort_by_key(|o| (o.edge_id, o.start_epoch));

        let degraded_mode = if dropped_expired_count > 0 && active_overlays.is_empty() {
            DegradedMode::ExpiredOverlaysFallback
        } else {
            DegradedMode::Nominal
        };

        let mut rev = Self {
            graph_revision_sha256: graph.graph_revision_sha256.clone(),
            eval_epoch,
            active_overlays,
            dropped_expired_count,
            dropped_future_count,
            deduplicated_merged_count,
            rejected_policy_count,
            degraded_mode,
            overlay_revision_sha256: String::new(),
        };
        rev.overlay_revision_sha256 = rev.compute_digest()?;
        Ok(rev)
    }

    /// Aggregates active traffic effect for a given directed edge at arrival epoch `at_epoch`.
    pub fn effect_for_edge(&self, edge_id: u32, at_epoch: EpochSec) -> Option<TrafficEffect> {
        let mut combined: Option<TrafficEffect> = None;
        for ov in &self.active_overlays {
            if ov.edge_id != edge_id {
                continue;
            }
            if at_epoch < ov.start_epoch || at_epoch > ov.valid_until_epoch {
                continue;
            }
            combined = Some(match combined {
                None => ov.effect.clone(),
                Some(mut prev) => {
                    if ov.effect.is_closed {
                        prev.is_closed = true;
                        prev.speed_multiplier = 0.0;
                    } else {
                        prev.speed_multiplier =
                            prev.speed_multiplier.min(ov.effect.speed_multiplier);
                        prev.extra_delay_mean_sec += ov.effect.extra_delay_mean_sec * 0.5;
                        prev.extra_delay_std_sec = (prev.extra_delay_std_sec.powi(2)
                            + ov.effect.extra_delay_std_sec.powi(2))
                        .sqrt();
                    }
                    prev
                }
            });
        }
        combined
    }

    pub fn compute_digest(&self) -> DfResult<String> {
        #[derive(Serialize)]
        struct Preimage<'a> {
            graph_revision_sha256: &'a str,
            eval_epoch: EpochSec,
            active_overlays: &'a [SnappedOverlay],
            degraded_mode: DegradedMode,
        }
        canonical_sha256(&Preimage {
            graph_revision_sha256: &self.graph_revision_sha256,
            eval_epoch: self.eval_epoch,
            active_overlays: &self.active_overlays,
            degraded_mode: self.degraded_mode,
        })
    }
}
