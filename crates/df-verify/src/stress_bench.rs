use std::fs;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use df_core::{DfResult, EngineConfig, TravelConstraints, atomic_write_json, sha256_file};
use df_search::{RevisionRouteCache, RouteCacheKey, search_routes};
use df_sim::{RegionPack, build_seattle_region_pack};
use df_uncertainty::ScenarioEnsemble;

/// Stress, restart, atomic persistence, and resource-bound test results.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressRecoveryReport {
    pub atomic_roundtrip_sha_match: bool,
    pub restart_reload_route_match: bool,
    pub cache_eviction_bounded: bool,
    pub invalid_config_rejected: bool,
    pub search_p95_latency_ms: f64,
    pub pack_size_bytes: u64,
    pub within_storage_budget: bool,
}

pub fn run_stress_and_recovery_checks(
    pack: &RegionPack,
    config: &EngineConfig,
) -> DfResult<StressRecoveryReport> {
    config.validate()?;

    // 1. Safe temp dir atomic write + reload restart check.
    let tmp_dir = std::env::temp_dir().join(format!("df_stress_{}", std::process::id()));
    fs::create_dir_all(&tmp_dir)?;
    let pack_path = tmp_dir.join("region_pack.json");
    atomic_write_json(&pack_path, pack)?;
    let sha_before = sha256_file(&pack_path)?;
    let pack_size_bytes = fs::metadata(&pack_path)?.len();
    let reloaded = RegionPack::load_from_file(&pack_path)?;
    let sha_after = sha256_file(&pack_path)?;
    let atomic_roundtrip_sha_match = sha_before == sha_after
        && reloaded.graph.graph_revision_sha256 == pack.graph.graph_revision_sha256;

    // 2. Compare route outcome pre/post restart reload.
    let reg = df_policy::FeedPolicyRegistry::default_public_registry();
    let mut audit = df_policy::PolicyAuditLog::new();
    let dep = 1_768_489_500;
    let rev1 = df_overlay::OverlayRevision::compile(
        &pack.graph,
        &reg,
        &pack.snapshot_overlays,
        dep,
        df_core::CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let rev2 = df_overlay::OverlayRevision::compile(
        &reloaded.graph,
        &reg,
        &reloaded.snapshot_overlays,
        dep,
        df_core::CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens1 = ScenarioEnsemble::generate(&pack.graph, &rev1, dep, 16, 42)?;
    let ens2 = ScenarioEnsemble::generate(&reloaded.graph, &rev2, dep, 16, 42)?;
    let origin = pack.landmarks[0].node_id;
    let dest = pack.landmarks[3].node_id;
    let c = TravelConstraints {
        departure_epoch: dep,
        ..Default::default()
    };

    let p1 = search_routes(&pack.graph, &rev1, &ens1, origin, dest, &c, config)?;
    let p2 = search_routes(&reloaded.graph, &rev2, &ens2, origin, dest, &c, config)?;
    let restart_reload_route_match = p1.alternatives[0].route_id == p2.alternatives[0].route_id;

    // 3. Cache bounded eviction check.
    let mut cache = RevisionRouteCache::new(4);
    for idx in 0..10 {
        let mut kc = c.clone();
        kc.departure_epoch = dep + idx * 120;
        let key = RouteCacheKey::build(
            &pack.graph.graph_revision_sha256,
            &rev1.overlay_revision_sha256,
            origin,
            dest,
            60,
            &kc,
        )?;
        cache.insert(key, p1.clone())?;
    }
    let cache_eviction_bounded = cache.len() == 4;

    // 4. Invalid config rejection before mutating state.
    let mut bad_cfg = config.clone();
    bad_cfg.config_version = 42;
    let invalid_config_rejected = bad_cfg.validate().is_err();

    // 5. Measure route latency across 20 queries.
    let mut lats = Vec::with_capacity(20);
    for idx in 0..20 {
        let mut qc = c.clone();
        qc.departure_epoch = dep + idx * 60;
        let t0 = Instant::now();
        let _ = search_routes(&pack.graph, &rev1, &ens1, origin, dest, &qc, config)?;
        lats.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    lats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let search_p95_latency_ms = lats[18];

    // Clean up temporary directory.
    let _ = fs::remove_dir_all(&tmp_dir);

    let _default_check = build_seattle_region_pack(None, None, dep)?;
    let within_storage_budget = pack_size_bytes < config.storage_budget_bytes;

    Ok(StressRecoveryReport {
        atomic_roundtrip_sha_match,
        restart_reload_route_match,
        cache_eviction_bounded,
        invalid_config_rejected,
        search_p95_latency_ms,
        pack_size_bytes,
        within_storage_budget,
    })
}
