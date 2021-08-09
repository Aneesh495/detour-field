use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use df_core::{CoordFrame, DegradedMode, DfResult, EngineConfig, EpochSec};
use df_overlay::{OverlayRevision, RawOverlayInput};
use df_policy::{FeedPolicyRegistry, GpsPrivacyRingBuffer, LocalTimelineStore, PolicyAuditLog};
use df_search::RevisionRouteCache;
use df_sim::RegionPack;

/// Shared mutable server state guarded behind fine-grained mutexes.
pub struct AppState {
    pub config: EngineConfig,
    pub pack: RegionPack,
    pub web_dist_dir: Option<PathBuf>,
    pub registry: FeedPolicyRegistry,
    pub dynamic_overlays: Mutex<Vec<RawOverlayInput>>,
    pub route_cache: Mutex<RevisionRouteCache>,
    pub gps_ring: Mutex<GpsPrivacyRingBuffer>,
    pub timeline: Mutex<LocalTimelineStore>,
    pub audit_log: Mutex<PolicyAuditLog>,
    pub offline_mode: Mutex<bool>,
}

impl AppState {
    pub fn new(
        pack: RegionPack,
        config: EngineConfig,
        web_dist_dir: Option<PathBuf>,
    ) -> DfResult<Arc<Self>> {
        config.validate()?;
        let gps_ring =
            GpsPrivacyRingBuffer::new(config.gps_ring_capacity, config.gps_quantize_meters)?;
        let cache = RevisionRouteCache::new(config.max_cache_entries);
        let dynamic_overlays = pack.snapshot_overlays.clone();
        Ok(Arc::new(Self {
            config,
            pack,
            web_dist_dir,
            registry: FeedPolicyRegistry::default_public_registry(),
            dynamic_overlays: Mutex::new(dynamic_overlays),
            route_cache: Mutex::new(cache),
            gps_ring: Mutex::new(gps_ring),
            timeline: Mutex::new(LocalTimelineStore::default()),
            audit_log: Mutex::new(PolicyAuditLog::new()),
            offline_mode: Mutex::new(false),
        }))
    }

    pub fn compile_overlays_at(&self, eval_epoch: EpochSec) -> DfResult<OverlayRevision> {
        let inputs = self.dynamic_overlays.lock().unwrap().clone();
        let mut audit = self.audit_log.lock().unwrap();
        let mut rev = OverlayRevision::compile(
            &self.pack.graph,
            &self.registry,
            &inputs,
            eval_epoch,
            CoordFrame::Wgs84,
            250.0,
            &mut audit,
        )?;
        if *self.offline_mode.lock().unwrap() {
            rev.degraded_mode = DegradedMode::OfflineTilesOnly;
        }
        Ok(rev)
    }
}
