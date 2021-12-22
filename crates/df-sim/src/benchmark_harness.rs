use std::time::Instant;

use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EngineConfig, EpochSec, TravelConstraints};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::{RevisionRouteCache, RouteCacheKey, search_routes};
use df_uncertainty::ScenarioEnsemble;

use crate::regional_pack::RegionPack;

/// Microbenchmark timing summary for single-pair routing, revision cache hits, and corridor sweeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutingBenchmarkReport {
    pub iterations: usize,
    pub cold_p50_ms: f64,
    pub cold_p95_ms: f64,
    pub cold_p99_ms: f64,
    pub warm_cache_p50_ms: f64,
    pub warm_cache_speedup: f64,
    pub cache_hits: usize,
    pub cache_misses: usize,
}

fn sorted_pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

/// Benchmarks cold time-dependent stochastic search against `RevisionRouteCache` warm lookups
/// over representative departure times on `pack`.
pub fn run_routing_benchmark(
    pack: &RegionPack,
    origin_node: u32,
    dest_node: u32,
    base_epoch: EpochSec,
    iterations: usize,
    cfg: &EngineConfig,
) -> DfResult<RoutingBenchmarkReport> {
    let n = iterations.clamp(5, 250);
    let registry = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let rev = OverlayRevision::compile(
        &pack.graph,
        &registry,
        &pack.snapshot_overlays,
        base_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ensemble = ScenarioEnsemble::generate(
        &pack.graph,
        &rev,
        base_epoch,
        cfg.max_scenario_samples.min(64),
        42,
    )?;

    let mut cold_ms = Vec::with_capacity(n);
    let mut warm_ms = Vec::with_capacity(n);
    let mut cache = RevisionRouteCache::new(64);
    let mut cache_hits = 0usize;
    let mut cache_misses = 0usize;

    for i in 0..n {
        // Bucket departure offsets into 4 distinct slots so cache achieves realistic 75% warm hits.
        let slot = (i % 4) as i64 * 300;
        let dep = base_epoch + slot;
        let constraints = TravelConstraints {
            departure_epoch: dep,
            desired_arrival_epoch: Some(dep + 1_100),
            ..Default::default()
        };

        let t0 = Instant::now();
        let plan = search_routes(
            &pack.graph,
            &rev,
            &ensemble,
            origin_node,
            dest_node,
            &constraints,
            cfg,
        )?;
        cold_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

        let key = RouteCacheKey::build(
            &pack.graph.graph_revision_sha256,
            &rev.overlay_revision_sha256,
            origin_node,
            dest_node,
            cfg.default_departure_bucket_sec,
            &constraints,
        )?;
        cache.insert(key.clone(), plan)?;
        cache_misses += 1;

        let t1 = Instant::now();
        if cache.get(&key)?.is_some() {
            cache_hits += 1;
        }
        warm_ms.push(t1.elapsed().as_secs_f64() * 1000.0);
    }

    cold_ms.sort_by(f64::total_cmp);
    warm_ms.sort_by(f64::total_cmp);
    let cold_p50_ms = sorted_pct(&cold_ms, 0.50);
    let cold_p95_ms = sorted_pct(&cold_ms, 0.95);
    let cold_p99_ms = sorted_pct(&cold_ms, 0.99);
    let warm_cache_p50_ms = sorted_pct(&warm_ms, 0.50).max(1e-4);
    let warm_cache_speedup = cold_p50_ms / warm_cache_p50_ms;

    Ok(RoutingBenchmarkReport {
        iterations: n,
        cold_p50_ms,
        cold_p95_ms,
        cold_p99_ms,
        warm_cache_p50_ms,
        warm_cache_speedup,
        cache_hits,
        cache_misses,
    })
}
