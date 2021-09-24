use std::path::Path;

use df_core::{DfResult, EngineConfig, atomic_write_json};
use df_osm::reconcile_tariff_cases;
use df_sim::{RegionPack, compile_real_seattle_metro, run_comparative_analysis};
use df_verify::{run_domain_invariants_suite, run_stress_and_recovery_checks};

pub fn cmd_research(pack: &RegionPack, out_dir: &Path, config: &EngineConfig) -> DfResult<()> {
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
