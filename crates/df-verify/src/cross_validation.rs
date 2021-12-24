use serde::{Deserialize, Serialize};

use df_core::{
    CoordFrame, DfError, DfResult, EngineConfig, EpochSec, ErrorCode, TravelConstraints,
};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::search_routes;
use df_sim::RegionPack;
use df_uncertainty::{ArrivalDistribution, ScenarioEnsemble, crps_empirical, pinball_loss};

/// Out-of-sample rolling temporal fold verifying calibration without lookahead leakage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemporalFoldMetrics {
    pub fold_index: usize,
    pub eval_epoch: EpochSec,
    pub trips_evaluated: usize,
    pub p10_p90_coverage: f64,
    pub mean_crps_sec: f64,
    pub mean_pinball_p90: f64,
    pub zero_lookahead_verified: bool,
    pub deadline_miss_rate: f64,
}

/// Complete rolling-origin temporal cross-validation audit report across `k` folds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemporalCrossValidationReport {
    pub fold_count: usize,
    pub total_trips: usize,
    pub mean_coverage_rate: f64,
    pub mean_crps_sec: f64,
    pub max_fold_miss_rate: f64,
    pub all_folds_causal: bool,
    pub folds: Vec<TemporalFoldMetrics>,
}

/// Executes rolling-origin out-of-sample evaluation ensuring every overlay visible at fold
/// timestamp `t` satisfies `known_at_epoch <= t` and evaluating calibration via CRPS & pinball loss.
pub fn run_rolling_temporal_cv(
    pack: &RegionPack,
    start_epoch: EpochSec,
    fold_count: usize,
    fold_step_sec: i64,
    cfg: &EngineConfig,
) -> DfResult<TemporalCrossValidationReport> {
    let k = fold_count.clamp(2, 12);
    if fold_step_sec <= 60 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "temporal CV fold step must exceed 60 seconds",
        ));
    }

    let origin_node = pack
        .landmarks
        .iter()
        .find(|l| l.id == "downtown-seattle")
        .map(|l| l.node_id)
        .unwrap_or(0);
    let dest_node = pack
        .landmarks
        .iter()
        .find(|l| l.id == "bellevue-dt")
        .map(|l| l.node_id)
        .unwrap_or_else(|| (pack.graph.nodes.len() - 1) as u32);

    let registry = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let mut folds = Vec::with_capacity(k);
    let mut total_trips = 0usize;
    let mut cov_sum = 0.0;
    let mut crps_sum = 0.0;
    let mut max_miss = 0.0_f64;
    let mut all_folds_causal = true;

    for f_idx in 0..k {
        let eval_epoch = start_epoch + (f_idx as i64) * fold_step_sec;
        let rev = OverlayRevision::compile(
            &pack.graph,
            &registry,
            &pack.snapshot_overlays,
            eval_epoch,
            CoordFrame::Wgs84,
            250.0,
            &mut audit,
        )?;
        let zero_lookahead_verified = rev
            .active_overlays
            .iter()
            .all(|ov| ov.known_at_epoch <= eval_epoch);
        if !zero_lookahead_verified {
            all_folds_causal = false;
        }

        let ensemble = ScenarioEnsemble::generate(
            &pack.graph,
            &rev,
            eval_epoch,
            cfg.max_scenario_samples.min(64),
            100 + f_idx as u64,
        )?;

        let constraints = TravelConstraints {
            departure_epoch: eval_epoch,
            desired_arrival_epoch: Some(eval_epoch + 1_200),
            ..Default::default()
        };

        let plan = search_routes(
            &pack.graph,
            &rev,
            &ensemble,
            origin_node,
            dest_node,
            &constraints,
            cfg,
        )?;
        let best = &plan.alternatives[0];

        // Evaluate held-out out-of-sample realization ensemble using disjoint seed.
        let heldout_ens =
            ScenarioEnsemble::generate(&pack.graph, &rev, eval_epoch, 32, 900 + f_idx as u64)?;
        let mut covered = 0usize;
        let mut missed = 0usize;
        let mut fold_crps = 0.0;
        let mut fold_pin = 0.0;

        for s in 0..32usize {
            let mut realized_dur = 0.0;
            for &eid in &best.edge_ids {
                let base_edge_sec = pack.graph.edges[eid as usize].free_flow_sec;
                realized_dur += heldout_ens.edge_duration_sec(eid, base_edge_sec, s);
            }
            if realized_dur >= best.distribution.p10_sec
                && realized_dur <= best.distribution.p90_sec
            {
                covered += 1;
            }
            if realized_dur > 1_200.0 {
                missed += 1;
            }
            // Approximate predictive scenario samples scaled around best route P50.
            let samples: Vec<f64> = (0..16)
                .map(|m| {
                    let spread = (best.distribution.p90_sec - best.distribution.p10_sec).max(15.0);
                    best.distribution.p50_sec + ((m as f64 / 15.0) - 0.5) * spread
                })
                .collect();
            let dist_check = ArrivalDistribution::from_samples(&samples, Some(1_200.0));
            let _ = dist_check.mean_sec;
            fold_crps += crps_empirical(&samples, realized_dur);
            fold_pin += pinball_loss(realized_dur, best.distribution.p90_sec, 0.90);
        }

        let cov_rate = covered as f64 / 32.0;
        let miss_rate = missed as f64 / 32.0;
        let mean_crps = fold_crps / 32.0;
        let mean_pin = fold_pin / 32.0;

        total_trips += 32;
        cov_sum += cov_rate;
        crps_sum += mean_crps;
        max_miss = max_miss.max(miss_rate);

        folds.push(TemporalFoldMetrics {
            fold_index: f_idx,
            eval_epoch,
            trips_evaluated: 32,
            p10_p90_coverage: cov_rate,
            mean_crps_sec: mean_crps,
            mean_pinball_p90: mean_pin,
            zero_lookahead_verified,
            deadline_miss_rate: miss_rate,
        });
    }

    Ok(TemporalCrossValidationReport {
        fold_count: folds.len(),
        total_trips,
        mean_coverage_rate: cov_sum / folds.len() as f64,
        mean_crps_sec: crps_sum / folds.len() as f64,
        max_fold_miss_rate: max_miss,
        all_folds_causal,
        folds,
    })
}
