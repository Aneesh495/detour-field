pub mod accessibility_audit;
pub mod alt_landmarks;
pub mod bidirectional_isochrone;
pub mod cache;
pub mod corridor_corridor_hash;
pub mod departure_window_advisor;
pub mod detour_recovery_planner;
pub mod elasticity;
pub mod ev_charging_detour;
pub mod ev_charging_policy;
pub mod explain;
pub mod guidance_session;
pub mod isochrone;
pub mod maneuvers;
pub mod oracle;
pub mod pareto;
pub mod pareto_multi_label_stats;
pub mod pareto_robust;
pub mod reroute_explain_rich;
pub mod route_clustering;
pub mod route_similarity_matrix;
pub mod router;
pub mod state;
pub mod td_ch_query;
pub mod toll_cap_optimizer;
pub mod waypoints;
pub mod yen_k_shortest;

pub use accessibility_audit::{
    AccessibilityFinding, RouteAccessibilityAudit, audit_route_accessibility,
};
pub use alt_landmarks::AltLandmarkTable;
pub use bidirectional_isochrone::{
    MeetingZoneHub, RendezvousIsochroneReport, compute_rendezvous_isochrone,
};
pub use cache::{RevisionRouteCache, RouteCacheKey};
pub use corridor_corridor_hash::{
    CorridorCrossingSignature, compute_corridor_signature, deduplicate_corridor_families,
};
pub use departure_window_advisor::{
    DepartureAdvisorReport, DepartureWindowCandidate, advise_optimal_departure_window,
};
pub use detour_recovery_planner::{
    DiversionStagingPlan, RefugeStagingOption, plan_incident_diversion_staging,
};
pub use elasticity::{ElasticityPoint, ElasticitySweepReport, compute_toll_elasticity_curve};
pub use ev_charging_detour::{
    ChargingStopPlan, FastChargerSite, compute_charge_duration_sec, select_ev_charging_stop,
};
pub use ev_charging_policy::{EnergyReserveAudit, audit_route_energy_reserve};
pub use explain::{
    HysteresisController, OffRouteRecoveryStatus, RerouteDecision, attach_route_explanations,
    detect_off_route, is_route_still_legal,
};
pub use guidance_session::{GuidancePromptTier, GuidanceSession, GuidanceStepSnapshot};
pub use isochrone::{IsochroneResult, ReachableEdgeContour, compute_time_dependent_isochrone};
pub use maneuvers::{
    EnrichedManeuver, RouteDiffSummary, compare_route_alternatives, synthesize_enriched_maneuvers,
};
pub use oracle::{OracleComparison, run_exhaustive_oracle_check};
pub use pareto::{RouteObjectivePoint, pareto_non_dominated, select_knee_point_index};
pub use pareto_multi_label_stats::{
    MultiLabelPruningTelemetry, compress_label_frontier, pareto_weakly_dominates,
};
pub use pareto_robust::{MinimaxRegretEntry, RobustRegretReport, rank_routes_minimax_regret};
pub use reroute_explain_rich::{MultiFactorDetourBreakdown, attribute_detour_factors};
pub use route_clustering::{
    RouteSimilarityScore, compute_route_jaccard, select_diverse_corridor_set,
};
pub use route_similarity_matrix::{
    PairwiseRouteOverlap, RouteSimilarityMatrix, compute_route_similarity_matrix,
};
pub use router::{RoutePlanResult, search_routes};
pub use state::{
    RouteAlternative, RouteIncidentNote, TollChargeItem, WaitingStop, compute_utility_score,
};
pub use td_ch_query::{
    DepartureProfileEnvelope, compute_departure_profile_envelope, td_bidirectional_lower_bound,
};
pub use toll_cap_optimizer::{BudgetCapFrontierPoint, solve_budget_constrained_corridors};
pub use waypoints::{MultiLegRoutePlan, search_multi_stop_route};
pub use yen_k_shortest::{LooplessTurnPath, yen_k_shortest_turn_paths};

#[cfg(test)]
mod tests {
    use super::*;
    use df_core::{BoundingBox, CoordFrame, EngineConfig, TimeZoneRule, TravelConstraints};
    use df_osm::{ParsedOsmBundle, RoadGraph, SpatialClip, TollSchedule};
    use df_overlay::{OverlayKind, OverlayRevision, RawOverlayInput, TrafficEffect};
    use df_policy::{
        FeedPolicyRegistry, FeedSourceMetadata, LawfulFeedKind, PermittedLicense, PolicyAuditLog,
    };
    use df_uncertainty::ScenarioEnsemble;

    fn dual_bridge_graph() -> RoadGraph {
        let overpass = br#"{
          "elements": [
            {"type": "node", "id": 1, "lat": 47.620, "lon": -122.330},
            {"type": "node", "id": 2, "lat": 47.640, "lon": -122.300},
            {"type": "node", "id": 3, "lat": 47.640, "lon": -122.220},
            {"type": "node", "id": 4, "lat": 47.615, "lon": -122.200},
            {"type": "node", "id": 5, "lat": 47.590, "lon": -122.300},
            {"type": "node", "id": 6, "lat": 47.590, "lon": -122.220},
            {"type": "way", "id": 100, "nodes": [1, 2], "tags": {"highway": "motorway", "name": "I-5 to SR 520 Ramp", "oneway": "yes", "maxspeed": "50 mph"}},
            {"type": "way", "id": 101, "nodes": [2, 3], "tags": {"highway": "motorway", "name": "SR 520 Bridge", "oneway": "yes", "maxspeed": "50 mph", "toll": "yes", "toll:facility": "wsdot-sr520-bridge", "bridge": "yes"}},
            {"type": "way", "id": 102, "nodes": [3, 4], "tags": {"highway": "motorway", "name": "SR 520 Eastside", "oneway": "yes", "maxspeed": "55 mph"}},
            {"type": "way", "id": 200, "nodes": [1, 5], "tags": {"highway": "motorway", "name": "I-5 South", "oneway": "yes", "maxspeed": "55 mph"}},
            {"type": "way", "id": 201, "nodes": [5, 6], "tags": {"highway": "motorway", "name": "I-90 Floating Bridge", "oneway": "yes", "maxspeed": "60 mph", "bridge": "yes"}},
            {"type": "way", "id": 202, "nodes": [6, 4], "tags": {"highway": "motorway", "name": "I-405 North", "oneway": "yes", "maxspeed": "55 mph"}}
          ]
        }"#;
        let bundle = ParsedOsmBundle::from_overpass_json(overpass).unwrap();
        let bbox = BoundingBox::new(47.57, -122.36, 47.66, -122.18).unwrap();
        let clip =
            SpatialClip::build("dual", "Lake Washington Dual", "2026-12-29", bbox, bundle).unwrap();
        RoadGraph::compile(
            &clip,
            TimeZoneRule::UsPacific,
            vec![TollSchedule::wsdot_sr520_effective_2025()],
            vec![],
        )
        .unwrap()
    }

    #[test]
    fn search_matches_exhaustive_oracle_and_switches_on_bridge_closure() {
        let graph = dual_bridge_graph();
        let cfg = EngineConfig::default();
        let mut audit = PolicyAuditLog::new();
        let reg = FeedPolicyRegistry::default_public_registry();

        // 06:30 PST Thursday 2026-01-15 = 1_768_487_400
        let dep = 1_768_487_400;
        let rev_clear =
            OverlayRevision::compile(&graph, &reg, &[], dep, CoordFrame::Wgs84, 150.0, &mut audit)
                .unwrap();
        let ens_clear = ScenarioEnsemble::generate(&graph, &rev_clear, dep, 32, 7).unwrap();
        let constraints = TravelConstraints {
            departure_epoch: dep,
            desired_arrival_epoch: Some(dep + 1500),
            toll_weight: 0.05,
            ..Default::default()
        };

        let oracle = run_exhaustive_oracle_check(
            &graph,
            &rev_clear,
            &ens_clear,
            0,
            3,
            &constraints,
            &cfg,
            6,
        )
        .unwrap();
        assert!(
            oracle.exact_match,
            "oracle gap {}",
            oracle.optimum_gap_score
        );
        assert_eq!(oracle.oracle_feasible_paths, 2);

        // Now close SR 520 Bridge via lawful WZDX overlay and confirm closure is NEVER traversed!
        let closure_input = RawOverlayInput {
            event_id: "sr520-closure".to_string(),
            kind: OverlayKind::OfficialClosure,
            title: "SR 520 Full Closure".to_string(),
            description: "Official emergency bridge closure".to_string(),
            road_names: vec!["SR 520 Bridge".to_string()],
            direction_hint: Some("eastbound".to_string()),
            coords: vec![df_core::LatLon::new(47.640, -122.260).unwrap()],
            start_epoch: dep - 600,
            valid_until_epoch: dep + 3600,
            known_at_epoch: dep - 300,
            confidence: 0.98,
            effect: TrafficEffect::closed(),
            source: FeedSourceMetadata {
                source_id: "wsdot-closure".to_string(),
                publisher: "Washington State DOT IT".to_string(),
                kind: LawfulFeedKind::OfficialDotWzdx,
                license: PermittedLicense::Cc0_1_0,
                authoritative_epoch: dep - 300,
                known_at_epoch: dep - 300,
                valid_until_epoch: dep + 3600,
                max_allowed_age_sec: 7200,
                payload_sha256: df_core::sha256_bytes(b"closure"),
                independently_supplied: false,
            },
        };
        let rev_closed = OverlayRevision::compile(
            &graph,
            &reg,
            &[closure_input],
            dep,
            CoordFrame::Wgs84,
            150.0,
            &mut audit,
        )
        .unwrap();
        let ens_closed = ScenarioEnsemble::generate(&graph, &rev_closed, dep, 32, 7).unwrap();
        let plan_closed =
            search_routes(&graph, &rev_closed, &ens_closed, 0, 3, &constraints, &cfg).unwrap();
        assert_eq!(plan_closed.alternatives.len(), 1);
        assert_eq!(plan_closed.alternatives[0].total_toll_cents, 0);
        assert!(
            plan_closed.alternatives[0]
                .road_summary
                .iter()
                .any(|r| r.contains("I-90"))
        );

        let alt_table = AltLandmarkTable::build(&graph, 4);
        assert!(alt_table.lower_bound_sec(0, 3) > 0.0);

        let plan_clear =
            search_routes(&graph, &rev_clear, &ens_clear, 0, 3, &constraints, &cfg).unwrap();
        let frontier = pareto_non_dominated(&plan_clear.alternatives);
        assert!(!frontier.is_empty());
        assert!(select_knee_point_index(&frontier).is_some());

        let multi = search_multi_stop_route(
            &graph,
            &rev_clear,
            &ens_clear,
            &[0, 1, 3],
            &constraints,
            &cfg,
        )
        .unwrap();
        assert_eq!(multi.legs.len(), 2);

        let maneuvers = synthesize_enriched_maneuvers(&graph, &plan_clear.alternatives[0]);
        assert!(!maneuvers.is_empty());
        if plan_clear.alternatives.len() >= 2 {
            let diff = compare_route_alternatives(
                &plan_clear.alternatives[0],
                &plan_clear.alternatives[1],
            );
            assert!(!diff.narrative.is_empty());
        }

        let iso = compute_time_dependent_isochrone(
            &graph,
            &rev_clear,
            &ens_clear,
            0,
            1200.0,
            300.0,
            &constraints,
            &cfg,
        )
        .unwrap();
        assert!(!iso.reachable_edges.is_empty());

        let elast = compute_toll_elasticity_curve(
            &graph,
            &rev_clear,
            &ens_clear,
            0,
            3,
            &constraints,
            &[0.0, 0.5, 1.5],
            &cfg,
        )
        .unwrap();
        assert_eq!(elast.points.len(), 3);

        let reserve = audit_route_energy_reserve(
            &graph,
            &plan_clear.alternatives[0],
            &constraints.vehicle,
            60.0,
            10.0,
            df_core::AmbientConditions::default(),
        );
        assert!(reserve.reserve_margin_ok);

        let diverse = select_diverse_corridor_set(&plan_clear.alternatives, 3, 0.85);
        assert!(!diverse.is_empty());

        let mut sess =
            GuidanceSession::new("sess-1", plan_clear.alternatives[0].clone(), 120.0, 180);
        let snap = sess.update_position(
            &graph,
            &rev_clear,
            graph.nodes[0].pos,
            15.0,
            dep,
            &constraints,
        );
        assert!(snap.current_route_still_legal);

        let a11y =
            audit_route_accessibility(&graph, &plan_clear.alternatives[0], &constraints.vehicle);
        assert!(a11y.compliant_for_vehicle);

        let env = compute_departure_profile_envelope(
            &graph,
            &rev_clear,
            0,
            3,
            &constraints,
            dep,
            dep + 1800,
            900,
        )
        .unwrap();
        assert_eq!(env.sample_epochs.len(), 3);

        if plan_clear.alternatives.len() >= 2 {
            let breakdown = attribute_detour_factors(
                &plan_clear.alternatives[0],
                &plan_clear.alternatives[1],
                &constraints,
            );
            assert!(breakdown.utility_advantage >= 0.0);
        }

        let frontier = solve_budget_constrained_corridors(
            &graph,
            &rev_clear,
            &ens_clear,
            0,
            3,
            &constraints,
            &[0, 500, 1500],
            &cfg,
        )
        .unwrap();
        assert_eq!(frontier.len(), 3);

        let staging = plan_incident_diversion_staging(
            &graph,
            &rev_clear,
            &ens_clear,
            graph.nodes[0].pos,
            3,
            &constraints,
            &cfg,
            3,
        )
        .unwrap();
        assert!(staging.refuge_options_evaluated >= 1);

        let sig = compute_corridor_signature(&graph, &plan_clear.alternatives[0].edge_ids);
        assert!(!sig.signature_sha256.is_empty());

        let regret =
            rank_routes_minimax_regret(&graph, &ens_clear, &plan_clear.alternatives, &constraints)
                .unwrap();
        assert!(!regret.entries.is_empty());

        let kpaths = yen_k_shortest_turn_paths(&graph, &rev_clear, 0, 3, &constraints, 3).unwrap();
        assert!(!kpaths.is_empty());
        let (_added, sec) = compute_charge_duration_sec(75.0, 20.0, 80.0, 150.0).unwrap();
        assert!(sec > 600);
        let mut tel = MultiLabelPruningTelemetry::default();
        tel.record_generated(3);
        tel.record_pruned_dominance();
        assert!(tel.pruning_efficiency() > 0.3);
        let sim_mat = compute_route_similarity_matrix(&plan_clear.alternatives).unwrap();
        assert_eq!(sim_mat.route_count, plan_clear.alternatives.len());

        let rdv =
            compute_rendezvous_isochrone(&graph, &rev_clear, 0, 1, 1500.0, &constraints).unwrap();
        assert!(rdv.hubs_found >= 1);

        let adv = advise_optimal_departure_window(
            &graph,
            &[(dep, rev_clear.clone()), (dep + 600, rev_clear)],
            0,
            3,
            &constraints,
            0.25,
            &cfg,
        )
        .unwrap();
        assert!(!adv.candidates.is_empty());
    }
}
