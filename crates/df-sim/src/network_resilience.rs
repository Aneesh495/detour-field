use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EngineConfig, EpochSec, TravelConstraints};
use df_overlay::{OverlayKind, OverlayRevision, RawOverlayInput, TrafficEffect};
use df_policy::{
    FeedPolicyRegistry, FeedSourceMetadata, LawfulFeedKind, PermittedLicense, PolicyAuditLog,
};
use df_search::search_routes;
use df_uncertainty::ScenarioEnsemble;

use crate::regional_pack::RegionPack;

/// Result of disabling one major bridge/tunnel/ferry corridor under `N-1` contingency analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContingencyScenarioRow {
    pub scenario_name: String,
    pub disabled_keyword: String,
    pub legal_route_found: bool,
    pub primary_route_label: String,
    pub p50_sec: f64,
    pub p90_sec: f64,
    pub total_toll_cents: u32,
    pub utility_delta_vs_nominal: f64,
    pub alternatives_count: usize,
}

/// Matrix evaluating corridor redundancy across single and coupled infrastructure outages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetworkResilienceMatrix {
    pub origin_node: u32,
    pub dest_node: u32,
    pub nominal_route_label: String,
    pub nominal_p50_sec: f64,
    pub scenarios: Vec<ContingencyScenarioRow>,
    pub all_single_failures_survivable: bool,
}

fn synthetic_closure_for_keyword(
    pack: &RegionPack,
    keyword: &str,
    eval_epoch: EpochSec,
) -> Vec<RawOverlayInput> {
    let source = FeedSourceMetadata {
        source_id: format!("contingency-{keyword}"),
        publisher: "DetourField Resilience Probe".to_string(),
        kind: LawfulFeedKind::OfficialDotWzdx,
        license: PermittedLicense::Cc0_1_0,
        authoritative_epoch: eval_epoch - 600,
        known_at_epoch: eval_epoch - 600,
        valid_until_epoch: eval_epoch + 14_400,
        max_allowed_age_sec: 14_400,
        payload_sha256: "0".repeat(64),
        independently_supplied: true,
    };
    let lower = keyword.to_ascii_lowercase();
    pack.graph
        .edges
        .iter()
        .filter(|e| e.name.to_ascii_lowercase().contains(&lower))
        .map(|e| RawOverlayInput {
            event_id: format!("probe-{}-{}", keyword, e.id),
            kind: OverlayKind::OfficialClosure,
            title: format!("Simulated closure on {}", e.name),
            description: "Resilience contingency closure".to_string(),
            road_names: vec![e.name.clone()],
            direction_hint: None,
            coords: e.geometry.clone(),
            start_epoch: eval_epoch - 600,
            valid_until_epoch: eval_epoch + 7200,
            known_at_epoch: eval_epoch - 600,
            confidence: 0.99,
            effect: TrafficEffect::closed(),
            source: source.clone(),
        })
        .collect()
}

/// Runs an `N-1` and `N-2` infrastructure outage stress matrix between `origin_node` and `dest_node`.
pub fn evaluate_network_resilience_matrix(
    pack: &RegionPack,
    origin_node: u32,
    dest_node: u32,
    eval_epoch: EpochSec,
    cfg: &EngineConfig,
) -> DfResult<NetworkResilienceMatrix> {
    let registry = FeedPolicyRegistry::default_public_registry();
    let constraints = TravelConstraints {
        departure_epoch: eval_epoch,
        desired_arrival_epoch: Some(eval_epoch + 1_800),
        ..Default::default()
    };

    let mut audit = PolicyAuditLog::new();
    let rev_nom = OverlayRevision::compile(
        &pack.graph,
        &registry,
        &[],
        eval_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens_nom = ScenarioEnsemble::generate(&pack.graph, &rev_nom, eval_epoch, 32, 7)?;
    let plan_nom = search_routes(
        &pack.graph,
        &rev_nom,
        &ens_nom,
        origin_node,
        dest_node,
        &constraints,
        cfg,
    )?;
    let nom_best = &plan_nom.alternatives[0];

    let specs = [
        ("SR 520 Full Closure", vec!["520"]),
        ("I-90 Floating Bridge Closure", vec!["I-90"]),
        ("North Corridor I-5 Closure", vec!["I-5 Express"]),
        ("Dual Lake Washington Failure", vec!["520", "I-90"]),
    ];

    let mut scenarios = Vec::new();
    let mut all_single_failures_survivable = true;

    for (label, keywords) in &specs {
        let mut inputs = Vec::new();
        for kw in keywords {
            inputs.extend(synthetic_closure_for_keyword(pack, kw, eval_epoch));
        }
        let rev = OverlayRevision::compile(
            &pack.graph,
            &registry,
            &inputs,
            eval_epoch,
            CoordFrame::Wgs84,
            250.0,
            &mut audit,
        )?;
        let ens = ScenarioEnsemble::generate(&pack.graph, &rev, eval_epoch, 32, 7)?;
        match search_routes(
            &pack.graph,
            &rev,
            &ens,
            origin_node,
            dest_node,
            &constraints,
            cfg,
        ) {
            Ok(plan) => {
                let best = &plan.alternatives[0];
                scenarios.push(ContingencyScenarioRow {
                    scenario_name: (*label).to_string(),
                    disabled_keyword: keywords.join(" + "),
                    legal_route_found: true,
                    primary_route_label: best.label.clone(),
                    p50_sec: best.distribution.p50_sec,
                    p90_sec: best.distribution.p90_sec,
                    total_toll_cents: best.total_toll_cents,
                    utility_delta_vs_nominal: best.utility_score - nom_best.utility_score,
                    alternatives_count: plan.alternatives.len(),
                });
            }
            Err(_) => {
                if keywords.len() == 1 {
                    all_single_failures_survivable = false;
                }
                scenarios.push(ContingencyScenarioRow {
                    scenario_name: (*label).to_string(),
                    disabled_keyword: keywords.join(" + "),
                    legal_route_found: false,
                    primary_route_label: "NoLegalRoute".to_string(),
                    p50_sec: f64::INFINITY,
                    p90_sec: f64::INFINITY,
                    total_toll_cents: 0,
                    utility_delta_vs_nominal: f64::INFINITY,
                    alternatives_count: 0,
                });
            }
        }
    }

    Ok(NetworkResilienceMatrix {
        origin_node,
        dest_node,
        nominal_route_label: nom_best.label.clone(),
        nominal_p50_sec: nom_best.distribution.p50_sec,
        scenarios,
        all_single_failures_survivable,
    })
}
