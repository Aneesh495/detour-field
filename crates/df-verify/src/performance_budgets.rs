use std::time::Instant;

use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EngineConfig, TravelConstraints};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::search_routes;
use df_sim::RegionPack;
use df_uncertainty::ScenarioEnsemble;

/// Hardware, latency, and serialized footprint compliance check report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerformanceBudgetReport {
    pub serialized_pack_bytes: u64,
    pub within_memory_budget: bool,
    pub single_route_query_ms: f64,
    pub within_latency_slo_ms: bool,
    pub ensemble_scenario_count: usize,
    pub offline_tiles_count: usize,
    pub passed: bool,
}

/// Validates that `pack` serialized size and runtime route computation fit comfortably within
/// configured memory, storage, and real-time latency budgets (`< 250ms` per single cold OD search).
pub fn evaluate_performance_budgets(
    pack: &RegionPack,
    config: &EngineConfig,
    latency_slo_ms: f64,
) -> DfResult<PerformanceBudgetReport> {
    let serialized = serde_json::to_vec(pack)?;
    let serialized_pack_bytes = serialized.len() as u64;
    let within_memory_budget = serialized_pack_bytes <= config.memory_budget_bytes
        && serialized_pack_bytes <= config.storage_budget_bytes;

    let origin = pack
        .landmarks
        .iter()
        .find(|l| l.id == "downtown-seattle")
        .map(|l| l.node_id)
        .unwrap_or(0);
    let dest = pack
        .landmarks
        .iter()
        .find(|l| l.id == "bellevue-dt")
        .map(|l| l.node_id)
        .unwrap_or_else(|| (pack.graph.nodes.len() - 1) as u32);

    let dep = 1_768_488_900;
    let reg = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let rev = OverlayRevision::compile(
        &pack.graph,
        &reg,
        &pack.snapshot_overlays,
        dep,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens = ScenarioEnsemble::generate(
        &pack.graph,
        &rev,
        dep,
        config.max_scenario_samples.min(64),
        42,
    )?;
    let constraints = TravelConstraints {
        departure_epoch: dep,
        desired_arrival_epoch: Some(dep + 1_100),
        ..Default::default()
    };

    let t0 = Instant::now();
    let _ = search_routes(&pack.graph, &rev, &ens, origin, dest, &constraints, config)?;
    let single_route_query_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let within_latency_slo_ms = single_route_query_ms <= latency_slo_ms.max(10.0);

    let passed = within_memory_budget && within_latency_slo_ms;

    Ok(PerformanceBudgetReport {
        serialized_pack_bytes,
        within_memory_budget,
        single_route_query_ms,
        within_latency_slo_ms,
        ensemble_scenario_count: ens.num_scenarios,
        offline_tiles_count: pack.offline_tiles.tiles.len(),
        passed,
    })
}
