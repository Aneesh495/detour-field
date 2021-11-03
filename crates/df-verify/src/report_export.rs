use std::path::Path;

use df_core::{DfResult, atomic_write_bytes};
use df_sim::ComparativeAnalysisReport;

use crate::gates::AcceptanceBundle;
use crate::invariants::InvariantCheckResult;
use crate::stress_bench::StressRecoveryReport;

/// Writes comparative evaluation tables in CSV and Markdown alongside invariant diagnostics.
pub fn export_comparative_tables(
    out_dir: &Path,
    comp: &ComparativeAnalysisReport,
    invariants: &[InvariantCheckResult],
    stress: &StressRecoveryReport,
    bundle: &AcceptanceBundle,
) -> DfResult<()> {
    let mut csv = String::from(
        "policy_name,mean_duration_sec,p90_duration_sec,deadline_miss_rate,mean_toll_cents,mean_energy_wh\n",
    );
    for row in &comp.policies {
        csv.push_str(&format!(
            "\"{}\",{:.2},{:.2},{:.4},{:.2},{:.2}\n",
            row.policy_name,
            row.mean_duration_sec,
            row.p90_duration_sec,
            row.deadline_miss_rate,
            row.mean_toll_cents,
            row.mean_energy_wh
        ));
    }
    atomic_write_bytes(&out_dir.join("policy_comparison.csv"), csv.as_bytes())?;

    let mut md = format!(
        "# Comparative Research and Verification Summary\n\n\
         - Region: {}\n\
         - Source Revision: `{}`\n\
         - Calibration 80% Coverage: {:.1}%\n\
         - Mean CRPS: {:.2}s\n\
         - Search P95 Latency: {:.2} ms\n\
         - Atomic Reload Match: {}\n\n\
         ## Policy Comparison\n\n\
         | Policy | Mean (s) | P90 (s) | Miss Rate | Mean Toll (cents) | Energy (Wh) |\n\
         | :--- | ---: | ---: | ---: | ---: | ---: |\n",
        comp.region_name,
        bundle.source_revision,
        comp.detour_field_calibration.coverage_80_pct * 100.0,
        comp.detour_field_calibration.mean_crps_sec,
        stress.search_p95_latency_ms,
        stress.restart_reload_route_match,
    );
    for row in &comp.policies {
        md.push_str(&format!(
            "| {} | {:.1} | {:.1} | {:.1}% | {:.0} | {:.0} |\n",
            row.policy_name,
            row.mean_duration_sec,
            row.p90_duration_sec,
            row.deadline_miss_rate * 100.0,
            row.mean_toll_cents,
            row.mean_energy_wh,
        ));
    }

    md.push_str("\n## Domain Invariants\n\n");
    for inv in invariants {
        md.push_str(&format!(
            "- `{}`: {} ({})\n",
            inv.invariant_id,
            if inv.passed { "PASS" } else { "FAIL" },
            inv.detail
        ));
    }
    atomic_write_bytes(&out_dir.join("comparative_report.md"), md.as_bytes())?;
    Ok(())
}
