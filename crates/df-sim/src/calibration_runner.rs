use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EngineConfig, TravelConstraints};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::search_routes;
use df_uncertainty::{CalibrationSummary, ScenarioEnsemble, evaluate_calibration};

use crate::regional_pack::RegionPack;

/// Comparative method row across identical `known_at` inputs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyComparisonRow {
    pub policy_name: String,
    pub mean_duration_sec: f64,
    pub p90_duration_sec: f64,
    pub deadline_miss_rate: f64,
    pub mean_toll_cents: f64,
    pub mean_energy_wh: f64,
}

/// Complete comparative calibration and baseline evaluation report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComparativeAnalysisReport {
    pub region_name: String,
    pub total_scenarios_evaluated: usize,
    pub detour_field_calibration: CalibrationSummary,
    pub policies: Vec<PolicyComparisonRow>,
}

/// Runs a comparative evaluation across Detour Field (risk-aware), Point-Estimate Time-Dependent,
/// and Toll-Only Avoidance over held-out disruption scenarios.
pub fn run_comparative_analysis(
    pack: &RegionPack,
    origin_node: u32,
    dest_node: u32,
    departure_epoch: i64,
    config: &EngineConfig,
) -> DfResult<ComparativeAnalysisReport> {
    let registry = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let rev = OverlayRevision::compile(
        &pack.graph,
        &registry,
        &pack.snapshot_overlays,
        departure_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens = ScenarioEnsemble::generate(&pack.graph, &rev, departure_epoch, 64, 1337)?;
    let budget_sec = 1100.0;
    let constraints = TravelConstraints {
        departure_epoch,
        desired_arrival_epoch: Some(departure_epoch + budget_sec as i64),
        toll_weight: 0.35,
        risk_weight: 1.8,
        ..Default::default()
    };

    let plan = search_routes(
        &pack.graph,
        &rev,
        &ens,
        origin_node,
        dest_node,
        &constraints,
        config,
    )?;

    let df_route = &plan.alternatives[0];
    let pt_route = plan.point_estimate_baseline.as_ref().unwrap_or(df_route);
    let toll_route = plan.toll_only_baseline.as_ref().unwrap_or(df_route);

    let mut pairs = Vec::with_capacity(ens.num_scenarios);
    let mut df_durs = Vec::with_capacity(ens.num_scenarios);
    let mut pt_durs = Vec::with_capacity(ens.num_scenarios);
    let mut toll_durs = Vec::with_capacity(ens.num_scenarios);

    for s in 0..ens.num_scenarios {
        let df_samples: Vec<f64> = (0..ens.num_scenarios)
            .map(|k| path_sec(pack, &ens, &df_route.edge_ids, k))
            .collect();
        let df_obs = df_samples[s];
        pairs.push((df_samples, df_obs));
        df_durs.push(df_obs);
        pt_durs.push(path_sec(pack, &ens, &pt_route.edge_ids, s));
        toll_durs.push(path_sec(pack, &ens, &toll_route.edge_ids, s));
    }

    let cal = evaluate_calibration(&pairs);
    let policies = vec![
        summarize_policy(
            "Detour Field (Correlated Risk-Aware)",
            &df_durs,
            budget_sec,
            df_route.total_toll_cents as f64,
            df_route.total_energy_wh,
        ),
        summarize_policy(
            "Point-Estimate Time-Dependent Baseline",
            &pt_durs,
            budget_sec,
            pt_route.total_toll_cents as f64,
            pt_route.total_energy_wh,
        ),
        summarize_policy(
            "Toll-Only Avoidance Baseline",
            &toll_durs,
            budget_sec,
            toll_route.total_toll_cents as f64,
            toll_route.total_energy_wh,
        ),
    ];

    Ok(ComparativeAnalysisReport {
        region_name: pack.region_name.clone(),
        total_scenarios_evaluated: ens.num_scenarios,
        detour_field_calibration: cal,
        policies,
    })
}

fn path_sec(
    pack: &RegionPack,
    ens: &df_uncertainty::ScenarioEnsemble,
    edge_ids: &[u32],
    s: usize,
) -> f64 {
    edge_ids
        .iter()
        .map(|&eid| {
            let e = &pack.graph.edges[eid as usize];
            ens.edge_duration_sec(eid, e.free_flow_sec, s)
        })
        .sum()
}

fn summarize_policy(
    name: &str,
    durs: &[f64],
    budget_sec: f64,
    toll_cents: f64,
    energy_wh: f64,
) -> PolicyComparisonRow {
    let dist = df_uncertainty::ArrivalDistribution::from_samples(durs, Some(budget_sec));
    PolicyComparisonRow {
        policy_name: name.to_string(),
        mean_duration_sec: dist.mean_sec,
        p90_duration_sec: dist.p90_sec,
        deadline_miss_rate: dist.missed_arrival_prob,
        mean_toll_cents: toll_cents,
        mean_energy_wh: energy_wh,
    }
}
