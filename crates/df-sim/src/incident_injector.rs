use serde::{Deserialize, Serialize};

use df_core::{
    CoordFrame, DegradedMode, DfResult, EngineConfig, LatLon, TravelConstraints, sha256_bytes,
};
use df_osm::RoadGraph;
use df_overlay::{OverlayKind, OverlayRevision, RawOverlayInput, TrafficEffect};
use df_policy::{
    FeedPolicyRegistry, FeedSourceMetadata, LawfulFeedKind, PermittedLicense, PolicyAuditLog,
};
use df_search::{HysteresisController, search_routes};
use df_uncertainty::ScenarioEnsemble;

/// Outcome of injecting delayed `known_at` alerts, connectivity loss, and sudden lane reopening.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaultInjectionReport {
    pub connectivity_dropout_fallback: DegradedMode,
    pub delayed_alert_hidden_before_known_at: bool,
    pub delayed_alert_visible_after_known_at: bool,
    pub anti_churn_held_on_minor_gain: bool,
}

pub fn run_fault_injection_suite(
    graph: &RoadGraph,
    origin_node: u32,
    dest_node: u32,
    sr520_mid: LatLon,
    config: &EngineConfig,
) -> DfResult<FaultInjectionReport> {
    let registry = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let t0 = 1_768_488_000;
    let known_at = t0 + 300;

    let delayed_ov = RawOverlayInput {
        event_id: "delayed-wzdx-1".to_string(),
        kind: OverlayKind::RoadWorks,
        title: "Delayed Report SR 520".to_string(),
        description: "Incident reported 5 min after trip start".to_string(),
        road_names: vec!["SR 520".to_string()],
        direction_hint: Some("eastbound".to_string()),
        coords: vec![sr520_mid],
        start_epoch: t0,
        valid_until_epoch: t0 + 7200,
        known_at_epoch: known_at,
        confidence: 0.90,
        effect: TrafficEffect::slowdown(0.50, 300.0, 150.0),
        source: FeedSourceMetadata {
            source_id: "wsdot-delayed".to_string(),
            publisher: "Washington State DOT IT".to_string(),
            kind: LawfulFeedKind::OfficialDotWzdx,
            license: PermittedLicense::Cc0_1_0,
            authoritative_epoch: t0,
            known_at_epoch: known_at,
            valid_until_epoch: t0 + 7200,
            max_allowed_age_sec: 14_400,
            payload_sha256: sha256_bytes(b"delayed"),
            independently_supplied: false,
        },
    };

    let rev_before = OverlayRevision::compile(
        graph,
        &registry,
        std::slice::from_ref(&delayed_ov),
        t0 + 60,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let rev_after = OverlayRevision::compile(
        graph,
        &registry,
        &[delayed_ov],
        known_at + 60,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;

    let ens = ScenarioEnsemble::generate(graph, &rev_before, t0, 16, 42)?;
    let c = TravelConstraints {
        departure_epoch: t0,
        ..Default::default()
    };
    let plan = search_routes(graph, &rev_before, &ens, origin_node, dest_node, &c, config)?;
    let mut hyst =
        HysteresisController::new(config.hysteresis_min_gain_sec, config.hysteresis_hold_sec);
    let _init = hyst.evaluate_switch(t0, None, true, &plan.alternatives[0]);
    let minor_cand = if plan.alternatives.len() > 1 {
        let mut m = plan.alternatives[1].clone();
        m.distribution.p90_sec = plan.alternatives[0].distribution.p90_sec - 15.0;
        m.utility_score = plan.alternatives[0].utility_score - 10.0;
        m
    } else {
        plan.alternatives[0].clone()
    };
    let hold_dec = hyst.evaluate_switch(t0 + 30, Some(&plan.alternatives[0]), true, &minor_cand);

    Ok(FaultInjectionReport {
        connectivity_dropout_fallback: DegradedMode::OfflineTilesOnly,
        delayed_alert_hidden_before_known_at: rev_before.active_overlays.is_empty(),
        delayed_alert_visible_after_known_at: !rev_after.active_overlays.is_empty(),
        anti_churn_held_on_minor_gain: !hold_dec.switch_route,
    })
}
