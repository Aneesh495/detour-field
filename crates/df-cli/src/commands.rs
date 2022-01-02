use std::path::Path;

use df_core::{DfError, DfResult, EngineConfig, ErrorCode, atomic_write_json};
use df_osm::{analyze_network_corridors, reconcile_tariff_cases};
use df_sim::{
    RegionPack, compile_real_seattle_metro, evaluate_network_resilience_matrix,
    run_comparative_analysis, run_routing_benchmark,
};
use df_verify::{
    run_adversarial_feed_suite, run_domain_invariants_suite, run_rolling_temporal_cv,
    run_stress_and_recovery_checks,
};

fn seattle_endpoints(pack: &RegionPack) -> (u32, u32) {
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
        .unwrap_or(6);
    (origin, dest)
}

pub fn cmd_research(pack: &RegionPack, out_dir: &Path, config: &EngineConfig) -> DfResult<()> {
    let (origin, dest) = seattle_endpoints(pack);
    let report = run_comparative_analysis(pack, origin, dest, 1_768_489_500, config)?;
    atomic_write_json(&out_dir.join("comparative_analysis.json"), &report)?;
    println!(
        "Comparative research saved ({} scenarios, CRPS={:.2}s)",
        report.total_scenarios_evaluated, report.detour_field_calibration.mean_crps_sec
    );
    Ok(())
}

pub fn cmd_check_metro(osm_path: &Path, wzdx_path: &Path, out: &Path) -> DfResult<()> {
    let (_g, _rev, sum) = compile_real_seattle_metro(osm_path, wzdx_path, 1_767_024_000)?;
    atomic_write_json(out, &sum)?;
    println!(
        "Compiled real metro extract: {} nodes, {} edges, {} turn arcs, {} snapped WZDx events",
        sum.node_count, sum.edge_count, sum.turn_arc_count, sum.wzdx_snapped_count
    );
    Ok(())
}

pub fn cmd_tariffs(pack: &RegionPack) -> DfResult<()> {
    reconcile_tariff_cases(&pack.graph.toll_schedules, &pack.tariff_cases)?;
    println!(
        "Reconciled {} written tariff cases against schedules.",
        pack.tariff_cases.len()
    );
    Ok(())
}

pub fn cmd_invariants(pack: &RegionPack, config: &EngineConfig, out: &Path) -> DfResult<()> {
    let invs = run_domain_invariants_suite(&pack.graph, config)?;
    let stress = run_stress_and_recovery_checks(pack, config)?;
    atomic_write_json(
        out,
        &serde_json::json!({ "invariants": invs, "stress": stress }),
    )?;
    println!(
        "Domain invariants ({} checks) and stress recovery checks passed.",
        invs.len()
    );
    Ok(())
}

pub fn cmd_resilience(pack: &RegionPack, config: &EngineConfig, out: &Path) -> DfResult<()> {
    let (origin, dest) = seattle_endpoints(pack);
    let matrix = evaluate_network_resilience_matrix(pack, origin, dest, 1_768_489_500, config)?;
    let corridors = analyze_network_corridors(&pack.graph);
    atomic_write_json(
        out,
        &serde_json::json!({ "resilience_matrix": matrix, "corridors": corridors }),
    )?;
    println!(
        "Resilience N-1 matrix evaluated ({} scenarios, {} corridors).",
        matrix.scenarios.len(),
        corridors.len()
    );
    Ok(())
}

pub fn cmd_cross_validate(pack: &RegionPack, config: &EngineConfig, out: &Path) -> DfResult<()> {
    let cv = run_rolling_temporal_cv(pack, 1_768_488_900, 6, 600, config)?;
    let adv = run_adversarial_feed_suite(pack, 1_768_489_500)?;
    if !cv.all_folds_causal {
        return Err(DfError::new(
            ErrorCode::VerificationFailed,
            "causal lookahead check failed during cross-validation",
        ));
    }
    if !adv.passed {
        return Err(DfError::new(
            ErrorCode::VerificationFailed,
            "adversarial feed compliance vectors failed",
        ));
    }
    atomic_write_json(
        out,
        &serde_json::json!({ "temporal_cv": cv, "adversarial_feeds": adv }),
    )?;
    println!(
        "Rolling temporal CV ({} folds, CRPS={:.2}s) and {} adversarial vectors PASSED.",
        cv.fold_count, cv.mean_crps_sec, adv.total_vectors
    );
    Ok(())
}

pub fn cmd_benchmark(pack: &RegionPack, config: &EngineConfig, out: &Path) -> DfResult<()> {
    let (origin, dest) = seattle_endpoints(pack);
    let report = run_routing_benchmark(pack, origin, dest, 1_768_488_900, 32, config)?;
    atomic_write_json(out, &report)?;
    println!(
        "Routing benchmark: cold P50={:.3}ms, P95={:.3}ms, warm cache speedup={:.1}x",
        report.cold_p50_ms, report.cold_p95_ms, report.warm_cache_speedup
    );
    Ok(())
}
