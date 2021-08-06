use std::path::Path;

use df_core::{DfResult, EngineConfig, atomic_write_bytes, atomic_write_json};
use df_sim::RegionPack;

use crate::gates::AcceptanceBundle;
use crate::neg_controls::NegativeControlSuiteReport;
use crate::verifier::VerificationReport;

/// Writes acceptance evidence, verification report, negative controls, and release summary markdown
/// for release archiving and verification.
pub fn write_release_evidence(
    out_dir: &Path,
    tag: &str,
    pack: &RegionPack,
    bundle: &AcceptanceBundle,
    verification: &VerificationReport,
    neg_controls: &NegativeControlSuiteReport,
    _config: &EngineConfig,
) -> DfResult<()> {
    let ev_dir = out_dir.join("evidence");
    atomic_write_json(&ev_dir.join("acceptance_bundle.json"), bundle)?;
    atomic_write_json(&ev_dir.join("verification_report.json"), verification)?;
    atomic_write_json(&ev_dir.join("negative_controls.json"), neg_controls)?;
    atomic_write_json(&ev_dir.join("g03_boundary_demo.json"), &bundle.g03.demo)?;

    let summary_md = format!(
        "# Detour Field Acceptance Summary ({tag})

- Source Revision: `{rev}`
- Clip SHA-256: `{clip}`
- Graph Revision SHA-256: `{graph}`
- Bundle SHA-256: `{bundle_sha}`
- Independent Verification: `{verified}`

## Gate Results

| Gate | Status | Key Measured Metric |
| :--- | :--- | :--- |
| G01 Small-Graph Oracle | {g01_s} | {g01_n} requests, {g01_m} exact matches, max gap {g01_g:.6} |
| G02 Lawful Trip Replay | {g02_s} | {g02_n} trips, P10-P90 coverage {g02_c:.3}, miss rate {g02_df:.3} vs {g02_pt:.3} point baseline |
| G03 Two-Route Alternation | {g03_s} | `{g03_b}` -> `{g03_a}`, closure_never_traversed={g03_cl}, blocked={g03_blk:?} |
| G04 Lifecycle & Tariffs | {g04_s} | {g04_t} tariff cases reconciled, {g04_tiles} offline tiles, {g04_dup} duplicate merges |
| G05 Metadata & Policy | {g05_s} | Enforcement/fabricated speed-boost/negative-toll rejected, audit chain valid |
| G06 Regional Comparison | {g06_s} | Detour P90 {g06_df:.1}s vs baseline {g06_base:.1}s ({g06_rr:.1}% risk reduction) |

## Semantic Negative Controls

- Controls Executed: {nc_cnt}
- All Controls Rejected by Verifier: {nc_ok}
- Negative Control Suite SHA-256: `{nc_sha}`
",
        rev = bundle.source_revision,
        clip = bundle.clip_sha256,
        graph = bundle.graph_revision_sha256,
        bundle_sha = bundle.bundle_sha256,
        verified = verification.verified,
        g01_s = if bundle.g01.passed { "PASS" } else { "FAIL" },
        g01_n = bundle.g01.total_requests,
        g01_m = bundle.g01.exact_matches,
        g01_g = bundle.g01.max_optimum_gap,
        g02_s = if bundle.g02.passed { "PASS" } else { "FAIL" },
        g02_n = bundle.g02.total_trips,
        g02_c = bundle.g02.p10_p90_coverage_rate,
        g02_df = bundle.g02.detour_field_deadline_miss_rate,
        g02_pt = bundle.g02.point_baseline_deadline_miss_rate,
        g03_s = if bundle.g03.passed { "PASS" } else { "FAIL" },
        g03_b = bundle.g03.before_route_id,
        g03_a = bundle.g03.after_route_id,
        g03_cl = bundle.g03.closure_never_traversed,
        g03_blk = bundle.g03.blocked_all_crossings_error_code,
        g04_s = if bundle.g04.passed { "PASS" } else { "FAIL" },
        g04_t = bundle.g04.tariff_reconciled_cases,
        g04_tiles = bundle.g04.offline_tiles_count,
        g04_dup = bundle.g04.duplicate_overlays_merged,
        g05_s = if bundle.g05.passed { "PASS" } else { "FAIL" },
        g06_s = if bundle.g06.passed { "PASS" } else { "FAIL" },
        g06_df = bundle.g06.heldout_detour_p90_sec,
        g06_base = bundle.g06.heldout_static_baseline_p90_sec,
        g06_rr = bundle.g06.heldout_risk_reduction_pct,
        nc_cnt = neg_controls.controls_count,
        nc_ok = neg_controls.all_controls_rejected,
        nc_sha = neg_controls.suite_sha256,
    );

    atomic_write_bytes(&ev_dir.join("acceptance_summary.md"), summary_md.as_bytes())?;

    let release_md = format!(
        "# Detour Field Release Evidence ({tag})

## Region Pack Provenance

- Region: {region}
- Attribution: {attr}
- License: {lic}
- Snapshot Date: {date}
- Landmarks: {lm}
- Offline Vector Tiles: {tiles}

{summary_md}
",
        region = pack.region_name,
        attr = pack.clip.attribution,
        lic = pack.clip.license,
        date = pack.clip.source_snapshot_date,
        lm = pack.landmarks.len(),
        tiles = pack.offline_tiles.tiles.len(),
    );

    atomic_write_bytes(&out_dir.join("RELEASE_EVIDENCE.md"), release_md.as_bytes())?;
    Ok(())
}
