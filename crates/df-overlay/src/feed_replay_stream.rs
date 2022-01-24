use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EpochSec};
use df_osm::RoadGraph;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};

use crate::events::RawOverlayInput;
use crate::revision::OverlayRevision;

/// Recorded timeline state step emitted when replaying chronological feed arrivals.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineFeedFrame {
    pub eval_epoch: EpochSec,
    pub revision_sha256: String,
    pub active_count: usize,
    pub closed_edge_count: usize,
}

/// Deterministic chronological player iterating a sorted feed queue across `[start, end]`
/// enforcing causal visibility (`known_at_epoch <= eval_epoch`) and deduplication at every tick.
pub struct EventTimelinePlayer {
    events: Vec<RawOverlayInput>,
    registry: FeedPolicyRegistry,
    max_snap_dist_m: f64,
}

impl EventTimelinePlayer {
    pub fn new(
        mut events: Vec<RawOverlayInput>,
        registry: FeedPolicyRegistry,
        max_snap_dist_m: f64,
    ) -> Self {
        events.sort_by_key(|e| (e.known_at_epoch, e.start_epoch));
        Self {
            events,
            registry,
            max_snap_dist_m: max_snap_dist_m.clamp(25.0, 2000.0),
        }
    }

    pub fn compile_frame(
        &self,
        graph: &RoadGraph,
        eval_epoch: EpochSec,
        audit: &mut PolicyAuditLog,
    ) -> DfResult<OverlayRevision> {
        OverlayRevision::compile(
            graph,
            &self.registry,
            &self.events,
            eval_epoch,
            CoordFrame::Wgs84,
            self.max_snap_dist_m,
            audit,
        )
    }

    /// Generates causal frames across `[start_epoch, end_epoch]` stepped every `step_sec`.
    pub fn step_window(
        &self,
        graph: &RoadGraph,
        start_epoch: EpochSec,
        end_epoch: EpochSec,
        step_sec: i64,
        audit: &mut PolicyAuditLog,
    ) -> DfResult<Vec<TimelineFeedFrame>> {
        let dt = step_sec.max(30);
        let mut frames = Vec::new();
        let mut t = start_epoch;
        while t <= end_epoch {
            let rev = self.compile_frame(graph, t, audit)?;
            let closed_edge_count = rev
                .active_overlays
                .iter()
                .filter(|o| o.effect.is_closed)
                .count();
            frames.push(TimelineFeedFrame {
                eval_epoch: t,
                revision_sha256: rev.overlay_revision_sha256,
                active_count: rev.active_overlays.len(),
                closed_edge_count,
            });
            t += dt;
        }
        Ok(frames)
    }
}
