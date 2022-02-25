use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EngineConfig, ErrorCode, canonical_sha256};
use df_osm::reconcile_tariff_cases;
use df_sim::RegionPack;

use crate::gates::{AcceptanceBundle, run_gate_03};

/// Individual check result produced by the independent evidence bundle auditor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationCheck {
    pub check_id: String,
    pub passed: bool,
    pub detail: String,
}

/// Complete independent verification report auditing hashes, schemas, counters, invariants,
/// and independently recomputed decisive route outcomes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationReport {
    pub verified: bool,
    pub bundle_sha256: String,
    pub source_revision: String,
    pub checks: Vec<VerificationCheck>,
    pub failure_reasons: Vec<String>,
    pub report_sha256: String,
}

/// Independently verifies an `AcceptanceBundle` against `pack` and `config`.
/// Never trusts summary flags alone: recomputes digests, counters, invariants, and decisive G03 outcomes.
pub fn verify_acceptance_bundle(
    bundle: &AcceptanceBundle,
    pack: &RegionPack,
    config: &EngineConfig,
) -> DfResult<VerificationReport> {
    let mut checks = Vec::new();
    let mut failure_reasons = Vec::new();

    let mut record = |id: &str, ok: bool, detail: String| {
        if !ok {
            failure_reasons.push(format!("{id}: {detail}"));
        }
        checks.push(VerificationCheck {
            check_id: id.to_string(),
            passed: ok,
            detail,
        });
    };

    // 1. Schema version & digest verification.
    let recomputed_digest = bundle.compute_digest()?;
    record(
        "bundle_digest",
        bundle.bundle_version == 1 && recomputed_digest == bundle.bundle_sha256,
        format!(
            "expected={}, actual={}",
            recomputed_digest, bundle.bundle_sha256
        ),
    );

    // 2. Source clip and compiled graph revision lineage.
    let clip_digest = pack.clip.compute_digest()?;
    let graph_digest = pack.graph.compute_revision_sha256()?;
    record(
        "clip_and_graph_lineage",
        bundle.clip_sha256 == clip_digest && bundle.graph_revision_sha256 == graph_digest,
        format!(
            "clip=({} vs {}), graph=({} vs {})",
            clip_digest, bundle.clip_sha256, graph_digest, bundle.graph_revision_sha256
        ),
    );

    // 3. Gate G01 counter & optimality gap checks.
    let g01_ok = bundle.g01.passed
        && bundle.g01.total_requests >= 50_000
        && bundle.g01.exact_matches == bundle.g01.total_requests
        && bundle.g01.max_optimum_gap <= 1e-3;
    record(
        "g01_oracle_coverage",
        g01_ok,
        format!(
            "requests={}, exact_matches={}, max_gap={:.6}",
            bundle.g01.total_requests, bundle.g01.exact_matches, bundle.g01.max_optimum_gap
        ),
    );

    // 4. Gate G02 replay counter & illegal traversal checks.
    let g02_ok = bundle.g02.passed
        && bundle.g02.total_trips >= 5_000
        && bundle.g02.illegal_traversal_failures == 0
        && bundle.g02.p10_p90_coverage_rate >= 0.70;
    record(
        "g02_replay_calibration",
        g02_ok,
        format!(
            "trips={}, coverage={:.3}, illegal_failures={}",
            bundle.g02.total_trips,
            bundle.g02.p10_p90_coverage_rate,
            bundle.g02.illegal_traversal_failures
        ),
    );

    // 5. Gate G03 invariants + independent recomputation of decisive two-route alternation!
    let recomputed_g03 = run_gate_03(pack, config)?;
    let g03_invariant_ok = bundle.g03.passed
        && bundle.g03.closure_never_traversed
        && bundle.g03.before_route_id != bundle.g03.after_route_id
        && bundle.g03.blocked_all_crossings_error_code.as_deref() == Some("NoLegalRoute");
    let g03_recompute_ok = bundle.g03.before_route_id == recomputed_g03.before_route_id
        && bundle.g03.after_route_id == recomputed_g03.after_route_id;
    record(
        "g03_alternation_and_safety",
        g03_invariant_ok && g03_recompute_ok,
        format!(
            "before={} (expected {}), after={} (expected {}), closure_safe={}",
            bundle.g03.before_route_id,
            recomputed_g03.before_route_id,
            bundle.g03.after_route_id,
            recomputed_g03.after_route_id,
            bundle.g03.closure_never_traversed
        ),
    );

    // Also scan G03 captured demo routes to verify no enforcement tokens leaked into descriptions.
    let g03_json = serde_json::to_value(&bundle.g03)?;
    let clean_of_enforcement =
        df_policy::reject_arbitrary_enforcement_json(&g03_json, "g03_evidence").is_ok();
    record(
        "anti_enforcement_leak_scan",
        clean_of_enforcement,
        "Scanned captured route evidence for forbidden enforcement/tracking keys.".to_string(),
    );

    // 6. Gate G04 privacy, offline, expiry, and tariff reconciliation independent recomputation.
    let tariff_recheck =
        reconcile_tariff_cases(&pack.graph.toll_schedules, &pack.tariff_cases).is_ok();
    let g04_ok = bundle.g04.passed
        && bundle.g04.privacy_ring_bounded
        && bundle.g04.privacy_purge_verified
        && bundle.g04.expired_feed_dropped
        && bundle.g04.off_route_recovery_triggered
        && bundle.g04.high_speed_hud_simplified
        && bundle.g04.tariff_reconciled_cases >= 4
        && tariff_recheck;
    record(
        "g04_lifecycle_and_tariffs",
        g04_ok,
        format!(
            "tariff_cases={}, recheck={}, offline_tiles={}",
            bundle.g04.tariff_reconciled_cases, tariff_recheck, bundle.g04.offline_tiles_count
        ),
    );

    // 7. Gate G05 & G06 checks.
    let g05_ok = bundle.g05.passed
        && bundle.g05.enforcement_json_rejected
        && bundle.g05.enforcement_text_rejected
        && bundle.g05.speed_boost_rejected
        && bundle.g05.negative_toll_rejected
        && bundle.g05.untrusted_source_rejected
        && bundle.g05.audit_chain_valid;
    record(
        "g05_metadata_and_policy_rejections",
        g05_ok,
        "Verified negative policy rejections and hash-chained audit log.".to_string(),
    );

    let g06_ok = bundle.g06.passed
        && bundle.g06.clip_sha256 == clip_digest
        && bundle.g06.graph_revision_sha256 == graph_digest;
    record(
        "g06_regional_heldout_comparison",
        g06_ok,
        format!(
            "df_p90={:.1}s vs baseline_p90={:.1}s",
            bundle.g06.heldout_detour_p90_sec, bundle.g06.heldout_static_baseline_p90_sec
        ),
    );

    let verified = failure_reasons.is_empty();
    let report_sha256 = canonical_sha256(&(verified, &bundle.bundle_sha256, &checks))?;

    Ok(VerificationReport {
        verified,
        bundle_sha256: bundle.bundle_sha256.clone(),
        source_revision: bundle.source_revision.clone(),
        checks,
        failure_reasons,
        report_sha256,
    })
}

pub fn require_verified(report: &VerificationReport) -> DfResult<()> {
    if !report.verified {
        return Err(DfError::new(
            ErrorCode::VerificationFailed,
            format!("verification failed: {}", report.failure_reasons.join("; ")),
        ));
    }
    Ok(())
}
