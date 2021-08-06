use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EngineConfig, ErrorCode, canonical_sha256};
use df_sim::RegionPack;

use crate::gates::AcceptanceBundle;
use crate::verifier::verify_acceptance_bundle;

/// Single semantic negative control outcome.
/// Mutates meaningful evidence AND recomputes ordinary `bundle_sha256` to prove the verifier
/// rejects semantic violations rather than relying solely on file-integrity hashes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NegativeControlCase {
    pub control_id: String,
    pub description: String,
    pub mutated_bundle_sha256: String,
    pub verifier_rejected: bool,
    pub rejection_reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NegativeControlSuiteReport {
    pub all_controls_rejected: bool,
    pub controls_count: usize,
    pub cases: Vec<NegativeControlCase>,
    pub suite_sha256: String,
}

/// Runs 6 semantic negative controls against a valid `AcceptanceBundle`.
pub fn run_semantic_negative_controls(
    valid_bundle: &AcceptanceBundle,
    pack: &RegionPack,
    config: &EngineConfig,
) -> DfResult<NegativeControlSuiteReport> {
    let mut cases = Vec::new();

    // Helper closure that recomputes ordinary hash and runs verifier.
    let mut run_case = |id: &str, desc: &str, mut mutated: AcceptanceBundle| -> DfResult<()> {
        mutated.bundle_sha256 = mutated.compute_digest()?;
        let rep = verify_acceptance_bundle(&mutated, pack, config)?;
        cases.push(NegativeControlCase {
            control_id: id.to_string(),
            description: desc.to_string(),
            mutated_bundle_sha256: mutated.bundle_sha256,
            verifier_rejected: !rep.verified,
            rejection_reasons: rep.failure_reasons,
        });
        Ok(())
    };

    // NC01: Closure traversed / safety invariant violated while recomputing hash.
    {
        let mut b = valid_bundle.clone();
        b.g03.closure_never_traversed = false;
        run_case(
            "NC01_ClosureTraversal",
            "Marks g03.closure_never_traversed = false with recomputed bundle_sha256",
            b,
        )?;
    }

    // NC02: Under-sampled G01 oracle count below 50,000 while recomputing hash.
    {
        let mut b = valid_bundle.clone();
        b.g01.total_requests = 1_500;
        b.g01.exact_matches = 1_500;
        run_case(
            "NC02_UnderfundedOracleCount",
            "Drops g01.total_requests from 50,000 to 1,500 with recomputed bundle_sha256",
            b,
        )?;
    }

    // NC03: Private enforcement attribute injected into G03 evidence while recomputing hash.
    {
        let mut b = valid_bundle.clone();
        if let Some(alt) = b.g03.demo.after_plan.alternatives.first_mut() {
            alt.explanation
                .push_str(" Note: hidden speed_trap spotted near MP 12.");
        }
        run_case(
            "NC03_EnforcementAttributeLeak",
            "Injects forbidden speed_trap marker into route explanation with recomputed bundle_sha256",
            b,
        )?;
    }

    // NC04: Forged two-route alternation (setting after_route_id = before_route_id) with recomputed hash.
    {
        let mut b = valid_bundle.clone();
        b.g03.after_route_id = b.g03.before_route_id.clone();
        run_case(
            "NC04_ForgedAlternationOutcome",
            "Falsifies G03 after_route_id to match before_route_id with recomputed bundle_sha256",
            b,
        )?;
    }

    // NC05: Silent illegal fallback instead of NoLegalRoute on blocked crossings.
    {
        let mut b = valid_bundle.clone();
        b.g03.blocked_all_crossings_error_code = Some("SilentIllegalFallback".to_string());
        run_case(
            "NC05_SilentIllegalFallback",
            "Replaces NoLegalRoute blocked error code with SilentIllegalFallback and recomputes hash",
            b,
        )?;
    }

    // NC06: Unverified / dropped G02 illegal traversal failure count with recomputed hash.
    {
        let mut b = valid_bundle.clone();
        b.g02.illegal_traversal_failures = 3;
        run_case(
            "NC06_IllegalReplayTraversal",
            "Sets g02.illegal_traversal_failures = 3 with recomputed bundle_sha256",
            b,
        )?;
    }

    let all_controls_rejected = cases.iter().all(|c| c.verifier_rejected);
    if !all_controls_rejected {
        return Err(DfError::new(
            ErrorCode::VerificationFailed,
            "one or more semantic negative controls were not rejected by verifier",
        ));
    }

    let suite_sha256 = canonical_sha256(&cases)?;
    Ok(NegativeControlSuiteReport {
        all_controls_rejected,
        controls_count: cases.len(),
        cases,
        suite_sha256,
    })
}
