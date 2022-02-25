pub mod adversarial_feed_suite;
pub mod audit_bundle_checks;
pub mod coverage_diagnostics;
pub mod cross_validation;
pub mod gates;
pub mod hash_chain_audit;
pub mod invariants;
pub mod neg_controls;
pub mod oracle_grid_suite;
pub mod performance_budgets;
pub mod release_bundle;
pub mod replay_invariants;
pub mod report_export;
pub mod stress_bench;
pub mod verifier;

pub use adversarial_feed_suite::{
    AdversarialFeedSuiteReport, AdversarialFeedVector, run_adversarial_feed_suite,
};
pub use audit_bundle_checks::{
    RegionPackStructuralAudit, audit_region_pack_structure, verify_no_closed_edge_in_bundle,
};
pub use coverage_diagnostics::{
    StratifiedCoverageReport, StratifiedOutcomeObs, StratumCoverageRow, compute_stratified_coverage,
};
pub use cross_validation::{
    TemporalCrossValidationReport, TemporalFoldMetrics, run_rolling_temporal_cv,
};
pub use gates::{
    AcceptanceBundle, Gate01Report, Gate02Report, Gate03Report, Gate04Report, Gate05Report,
    Gate06Report, run_full_acceptance_campaign, run_gate_01, run_gate_02, run_gate_03, run_gate_04,
    run_gate_05, run_gate_06,
};
pub use hash_chain_audit::{HashChainIntegrityReport, audit_end_to_end_hash_chain};
pub use invariants::{InvariantCheckResult, run_domain_invariants_suite};
pub use neg_controls::{
    NegativeControlCase, NegativeControlSuiteReport, run_semantic_negative_controls,
};
pub use oracle_grid_suite::{ProceduralOracleSuiteReport, run_procedural_grid_oracle_suite};
pub use performance_budgets::{PerformanceBudgetReport, evaluate_performance_budgets};
pub use release_bundle::write_release_evidence;
pub use replay_invariants::{ReplayAuditChecklist, audit_causal_replay_invariants};
pub use report_export::export_comparative_tables;
pub use stress_bench::{StressRecoveryReport, run_stress_and_recovery_checks};
pub use verifier::{
    VerificationCheck, VerificationReport, require_verified, verify_acceptance_bundle,
};

#[cfg(test)]
mod tests {
    use super::*;
    use df_core::EngineConfig;
    use df_sim::build_seattle_region_pack;

    #[test]
    fn acceptance_gates_verifier_and_negative_controls_work() {
        let pack = build_seattle_region_pack(None, None, 1_768_488_900).unwrap();
        let cfg = EngineConfig::default();

        // Quick unit-scale check on G01..G06 and full negative control suite (full 50k/5k runs in acceptance CLI).
        let g03 = run_gate_03(&pack, &cfg).unwrap();
        assert!(g03.passed);
        let g04 = run_gate_04(&pack, &cfg).unwrap();
        assert!(g04.passed);
        let g05 = run_gate_05().unwrap();
        assert!(g05.passed);
        let g06 = run_gate_06(&pack, &cfg).unwrap();
        assert!(g06.passed);

        let g01 = run_gate_01(120, &cfg).unwrap();
        assert_eq!(g01.exact_matches, 120);
        let g02 = run_gate_02(&pack, 60, &cfg).unwrap();
        assert_eq!(g02.illegal_traversal_failures, 0);

        let mut bundle = AcceptanceBundle {
            bundle_version: 1,
            source_revision: "unit-test".to_string(),
            clip_sha256: pack.clip.clip_sha256.clone(),
            graph_revision_sha256: pack.graph.graph_revision_sha256.clone(),
            g01: Gate01Report {
                passed: true,
                total_requests: 50_000,
                exact_matches: 50_000,
                ..g01
            },
            g02: Gate02Report {
                passed: true,
                total_trips: 5_000,
                ..g02
            },
            g03,
            g04,
            g05,
            g06,
            bundle_sha256: String::new(),
        };
        bundle.bundle_sha256 = bundle.compute_digest().unwrap();
        let ver = verify_acceptance_bundle(&bundle, &pack, &cfg).unwrap();
        assert!(
            ver.verified,
            "verification failed: {:?}",
            ver.failure_reasons
        );
        let ncs = run_semantic_negative_controls(&bundle, &pack, &cfg).unwrap();
        assert!(ncs.all_controls_rejected);
        assert_eq!(ncs.controls_count, 6);

        let invs = run_domain_invariants_suite(&pack.graph, &cfg).unwrap();
        assert!(invs.iter().all(|i| i.passed));
        let stress = run_stress_and_recovery_checks(&pack, &cfg).unwrap();
        assert!(stress.atomic_roundtrip_sha_match);
        assert!(stress.restart_reload_route_match);
        assert!(stress.cache_eviction_bounded);
        assert!(stress.invalid_config_rejected);
        assert!(stress.within_storage_budget);

        let structural = audit_region_pack_structure(&pack).unwrap();
        assert!(structural.audit_passed);
        assert!(verify_no_closed_edge_in_bundle(&bundle));

        let cv = run_rolling_temporal_cv(&pack, 1_768_488_900, 3, 600, &cfg).unwrap();
        assert!(cv.all_folds_causal);
        let adv = run_adversarial_feed_suite(&pack, 1_768_488_900).unwrap();
        assert!(adv.passed, "adversarial vectors failed: {:?}", adv.vectors);

        let mut audit = df_policy::PolicyAuditLog::new();
        let replay = df_sim::run_causal_trip_replay(
            "inv-check",
            &pack.graph,
            &pack.snapshot_overlays,
            0,
            pack.landmarks[1].node_id,
            &df_core::TravelConstraints {
                departure_epoch: 1_768_488_900,
                ..Default::default()
            },
            &cfg,
            0,
            &mut audit,
        )
        .unwrap();
        let checklist = audit_causal_replay_invariants(&pack.graph, &replay).unwrap();
        assert!(checklist.passed);

        let chain = audit_end_to_end_hash_chain(&pack, &bundle).unwrap();
        assert!(chain.verified);

        let obs = vec![
            StratifiedOutcomeObs {
                stratum: "07:00-09:00".to_string(),
                pred_p10_sec: 550.0,
                pred_p50_sec: 680.0,
                pred_p90_sec: 850.0,
                realized_sec: 700.0,
            },
            StratifiedOutcomeObs {
                stratum: "07:00-09:00".to_string(),
                pred_p10_sec: 550.0,
                pred_p50_sec: 680.0,
                pred_p90_sec: 850.0,
                realized_sec: 810.0,
            },
        ];
        let cov_rep = compute_stratified_coverage(&obs).unwrap();
        assert!((cov_rep.overall_p10_p90_coverage - 1.0).abs() < 1e-9);

        let proc_oracle = run_procedural_grid_oracle_suite(&cfg).unwrap();
        assert!(proc_oracle.passed);

        let perf = evaluate_performance_budgets(&pack, &cfg, 500.0).unwrap();
        assert!(perf.passed);
    }

    #[test]
    fn json_roundtrip_preserves_pack_and_bundle_digests() {
        let pack = df_sim::build_seattle_region_pack(None, None, 1_768_488_900).unwrap();
        let json = serde_json::to_vec_pretty(&pack).unwrap();
        let pack2: df_sim::RegionPack = serde_json::from_slice(&json).unwrap();
        assert_eq!(
            pack.clip.compute_digest().unwrap(),
            pack2.clip.compute_digest().unwrap()
        );
        assert_eq!(
            pack.graph.compute_revision_sha256().unwrap(),
            pack2.graph.compute_revision_sha256().unwrap()
        );
    }
}
