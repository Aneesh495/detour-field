use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EpochSec};
use df_osm::RoadGraph;
use df_policy::{FeedPolicyRegistry, FeedRateLimiter, PolicyAuditLog};

use crate::events::RawOverlayInput;
use crate::open511::parse_open511_json;
use crate::revision::OverlayRevision;
use crate::wzdx::parse_wzdx_v42_geojson;

/// Multi-source feed orchestrator combining WZDX v4.2, Open511, weather advisories,
/// and rate-limited ingestion into a unified causal `OverlayRevision`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiFeedIngestionSummary {
    pub wzdx_events: usize,
    pub open511_events: usize,
    pub advisory_events: usize,
    pub active_snapped_overlays: usize,
    pub deduplicated_merged: usize,
    pub overlay_revision_sha256: String,
}

pub struct MultiFeedAggregator {
    pub registry: FeedPolicyRegistry,
    pub rate_limiter: FeedRateLimiter,
}

impl Default for MultiFeedAggregator {
    fn default() -> Self {
        Self {
            registry: FeedPolicyRegistry::default_public_registry(),
            rate_limiter: FeedRateLimiter::new(16.0, 1.0),
        }
    }
}

impl MultiFeedAggregator {
    #[allow(clippy::too_many_arguments)]
    pub fn compile_unified_revision(
        &mut self,
        graph: &RoadGraph,
        wzdx_payloads: &[(&str, &[u8])],
        open511_payloads: &[(&str, &str, &[u8])],
        extra_inputs: &[RawOverlayInput],
        eval_epoch: EpochSec,
        audit: &mut PolicyAuditLog,
    ) -> DfResult<(OverlayRevision, MultiFeedIngestionSummary)> {
        let mut combined = Vec::new();
        let mut wzdx_events = 0usize;
        let mut open511_events = 0usize;

        for &(src_id, bytes) in wzdx_payloads {
            self.rate_limiter.check_and_consume(src_id, eval_epoch)?;
            let mut parsed = parse_wzdx_v42_geojson(bytes, src_id, eval_epoch, 14_400)?;
            wzdx_events += parsed.len();
            combined.append(&mut parsed);
        }

        for &(src_id, pub_name, bytes) in open511_payloads {
            self.rate_limiter.check_and_consume(src_id, eval_epoch)?;
            let mut parsed = parse_open511_json(bytes, src_id, pub_name, eval_epoch, 14_400)?;
            open511_events += parsed.len();
            combined.append(&mut parsed);
        }

        let advisory_events = extra_inputs.len();
        combined.extend_from_slice(extra_inputs);

        let rev = OverlayRevision::compile(
            graph,
            &self.registry,
            &combined,
            eval_epoch,
            CoordFrame::Wgs84,
            250.0,
            audit,
        )?;

        let summary = MultiFeedIngestionSummary {
            wzdx_events,
            open511_events,
            advisory_events,
            active_snapped_overlays: rev.active_overlays.len(),
            deduplicated_merged: rev.deduplicated_merged_count,
            overlay_revision_sha256: rev.overlay_revision_sha256.clone(),
        };

        Ok((rev, summary))
    }
}
