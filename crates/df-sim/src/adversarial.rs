use serde::{Deserialize, Serialize};

use df_core::{
    CoordFrame, DfResult, EngineConfig, EpochSec, LatLon, TravelConstraints, sha256_bytes,
};
use df_osm::RoadGraph;
use df_overlay::{OverlayKind, OverlayRevision, RawOverlayInput, TrafficEffect};
use df_policy::{
    FeedPolicyRegistry, FeedSourceMetadata, LawfulFeedKind, PermittedLicense, PolicyAuditLog,
};
use df_search::{RoutePlanResult, search_routes};
use df_uncertainty::ScenarioEnsemble;

/// Result of the required two-route alternation demonstration across a toll + lane-closure boundary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundaryAlternationDemo {
    pub before_departure_epoch: EpochSec,
    pub after_departure_epoch: EpochSec,
    pub before_plan: RoutePlanResult,
    pub after_plan: RoutePlanResult,
    pub before_chosen_route_id: String,
    pub after_chosen_route_id: String,
    pub before_corridor: Vec<String>,
    pub after_corridor: Vec<String>,
    pub closure_never_traversed: bool,
    pub blocked_all_crossings_error_code: Option<String>,
}

/// Executes the signature Detour Field two-route boundary alternation experiment:
/// 1. Before 07:00 PST (shoulder toll $2.45, SR 520 clear), SR 520 Bridge is rational.
/// 2. At 07:05 PST (peak toll $4.50 + WSDOT WZDX right-lane closure on SR 520), I-90 Floating Bridge
///    alternates cleanly as the rational lawful choice.
/// 3. Under full SR 520 closure, SR 520 edges are never traversed; under full dual-bridge closure,
///    no illegal fallback occurs (`NoLegalRoute` returned).
pub fn run_boundary_alternation_demo(
    graph: &RoadGraph,
    origin_node: u32,
    dest_node: u32,
    sr520_mid_coord: LatLon,
    i90_mid_coord: LatLon,
    config: &EngineConfig,
) -> DfResult<BoundaryAlternationDemo> {
    let registry = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();

    // 2026-01-15 06:40:00 PST = 14:40:00 UTC = 1_768_488_000
    let before_epoch = 1_768_488_000;
    // 2026-01-15 07:05:00 PST = 15:05:00 UTC = 1_768_489_500
    let after_epoch = 1_768_489_500;

    let before_constraints = TravelConstraints {
        departure_epoch: before_epoch,
        desired_arrival_epoch: Some(before_epoch + 1100),
        toll_weight: 0.35,
        risk_weight: 1.8,
        ..Default::default()
    };

    let rev_before = OverlayRevision::compile(
        graph,
        &registry,
        &[],
        before_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens_before = ScenarioEnsemble::generate(
        graph,
        &rev_before,
        before_epoch,
        config.max_scenario_samples,
        77,
    )?;
    let before_plan = search_routes(
        graph,
        &rev_before,
        &ens_before,
        origin_node,
        dest_node,
        &before_constraints,
        config,
    )?;

    // Official WSDOT WZDX lane closure starting at 07:00 PST on SR 520 Bridge.
    let sr520_lane_wzdx = RawOverlayInput {
        event_id: "wsdot-wzdx-sr520-eb-lane1".to_string(),
        kind: OverlayKind::RoadWorks,
        title: "WZDX Work Zone: SR 520 Bridge Eastbound Right Lane Closed".to_string(),
        description: "Official WSDOT bridge deck work zone; right lane closed with queue delay."
            .to_string(),
        road_names: vec!["SR 520".to_string()],
        direction_hint: Some("eastbound".to_string()),
        coords: vec![sr520_mid_coord],
        start_epoch: after_epoch - 300,
        valid_until_epoch: after_epoch + 7200,
        known_at_epoch: after_epoch - 300,
        confidence: 0.95,
        effect: TrafficEffect::slowdown(0.42, 420.0, 260.0),
        source: FeedSourceMetadata {
            source_id: "wsdot-wzdx-v4.2".to_string(),
            publisher: "Washington State DOT IT".to_string(),
            kind: LawfulFeedKind::OfficialDotWzdx,
            license: PermittedLicense::Cc0_1_0,
            authoritative_epoch: after_epoch - 300,
            known_at_epoch: after_epoch - 300,
            valid_until_epoch: after_epoch + 7200,
            max_allowed_age_sec: 14_400,
            payload_sha256: sha256_bytes(b"wsdot-wzdx-sr520-eb-lane1"),
            independently_supplied: false,
        },
    };

    let after_constraints = TravelConstraints {
        departure_epoch: after_epoch,
        desired_arrival_epoch: Some(after_epoch + 1100),
        toll_weight: 0.35,
        risk_weight: 1.8,
        ..Default::default()
    };
    let rev_after = OverlayRevision::compile(
        graph,
        &registry,
        std::slice::from_ref(&sr520_lane_wzdx),
        after_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens_after = ScenarioEnsemble::generate(
        graph,
        &rev_after,
        after_epoch,
        config.max_scenario_samples,
        77,
    )?;
    let after_plan = search_routes(
        graph,
        &rev_after,
        &ens_after,
        origin_node,
        dest_node,
        &after_constraints,
        config,
    )?;

    // Also test full closure non-traversal and dual-bridge blocked error behavior.
    let mut sr520_full_close = sr520_lane_wzdx.clone();
    sr520_full_close.event_id = "wsdot-sr520-full-close".to_string();
    sr520_full_close.kind = OverlayKind::OfficialClosure;
    sr520_full_close.effect = TrafficEffect::closed();

    let rev_one_closed = OverlayRevision::compile(
        graph,
        &registry,
        std::slice::from_ref(&sr520_full_close),
        after_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens_one_closed = ScenarioEnsemble::generate(
        graph,
        &rev_one_closed,
        after_epoch,
        config.max_scenario_samples,
        77,
    )?;
    let plan_one_closed = search_routes(
        graph,
        &rev_one_closed,
        &ens_one_closed,
        origin_node,
        dest_node,
        &after_constraints,
        config,
    )?;
    let closed_edge_ids: Vec<u32> = rev_one_closed
        .active_overlays
        .iter()
        .filter(|o| o.effect.is_closed)
        .map(|o| o.edge_id)
        .collect();
    let closure_never_traversed = plan_one_closed.alternatives.iter().all(|alt| {
        alt.edge_ids
            .iter()
            .all(|eid| !closed_edge_ids.contains(eid))
    });

    // Now block I-90 as well -> verify search rejects with NoLegalRoute rather than traversing closed bridges.
    let mut i90_full_close = sr520_full_close.clone();
    i90_full_close.event_id = "wsdot-i90-full-close".to_string();
    i90_full_close.road_names = vec!["I-90".to_string()];
    i90_full_close.coords = vec![i90_mid_coord];
    let rev_both_closed = OverlayRevision::compile(
        graph,
        &registry,
        &[sr520_full_close, i90_full_close],
        after_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens_both_closed = ScenarioEnsemble::generate(
        graph,
        &rev_both_closed,
        after_epoch,
        config.max_scenario_samples,
        77,
    )?;
    let blocked_res = search_routes(
        graph,
        &rev_both_closed,
        &ens_both_closed,
        origin_node,
        dest_node,
        &after_constraints,
        config,
    );
    let blocked_all_crossings_error_code = blocked_res.err().map(|e| format!("{:?}", e.code));

    Ok(BoundaryAlternationDemo {
        before_departure_epoch: before_epoch,
        after_departure_epoch: after_epoch,
        before_chosen_route_id: before_plan.alternatives[0].route_id.clone(),
        after_chosen_route_id: after_plan.alternatives[0].route_id.clone(),
        before_corridor: before_plan.alternatives[0].road_summary.clone(),
        after_corridor: after_plan.alternatives[0].road_summary.clone(),
        before_plan,
        after_plan,
        closure_never_traversed,
        blocked_all_crossings_error_code,
    })
}
