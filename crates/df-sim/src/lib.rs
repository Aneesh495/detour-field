pub mod adversarial;
pub mod benchmark_harness;
pub mod calibration_runner;
pub mod corridor_load_sim;
pub mod corridor_scenarios;
pub mod disturbance_replay_batch;
pub mod ev_corridor_sim;
pub mod incident_injector;
pub mod monte_carlo_evaluator;
pub mod multi_day_eval;
pub mod network_resilience;
pub mod real_metro;
pub mod regional_pack;
pub mod replay;
pub mod replay_exporter;
pub mod svg_snapshot;
pub mod synthetic_corridor_gen;
pub mod tariff_audit_matrix;
pub mod tile_mvt_encoder;
pub mod tiles;
pub mod travel_time_table_export;
pub mod weather_storm;

pub use adversarial::{BoundaryAlternationDemo, run_boundary_alternation_demo};
pub use benchmark_harness::{RoutingBenchmarkReport, run_routing_benchmark};
pub use calibration_runner::{
    ComparativeAnalysisReport, PolicyComparisonRow, run_comparative_analysis,
};
pub use corridor_load_sim::{CtmCellSpec, CtmSimulationSummary, run_ctm_corridor_simulation};
pub use corridor_scenarios::{RegionalScenarioPreset, seattle_scenario_presets};
pub use disturbance_replay_batch::{
    SeasonalDisturbanceBatchReport, SeasonalDisturbanceRow, run_seasonal_disturbance_cohort,
};
pub use ev_corridor_sim::{
    EvCorridorEnergyMission, evaluate_ev_corridor_mission, puget_sound_fast_chargers,
};
pub use incident_injector::{FaultInjectionReport, run_fault_injection_suite};
pub use monte_carlo_evaluator::{AntitheticPolicyComparison, run_antithetic_policy_evaluation};
pub use multi_day_eval::{
    MultiDaySlotResult, MultiDaySweepReport, run_multi_day_longitudinal_eval,
};
pub use network_resilience::{
    ContingencyScenarioRow, NetworkResilienceMatrix, evaluate_network_resilience_matrix,
};
pub use real_metro::{RealMetroCompileSummary, compile_real_seattle_metro};
pub use regional_pack::{
    EMBEDDED_SEATTLE_CORRIDOR_OSM, EMBEDDED_SEATTLE_WZDX, RegionPack, RegionalLandmark,
    build_seattle_region_pack,
};
pub use replay::{CausalReplayReport, ReplayTick, run_causal_trip_replay};
pub use replay_exporter::{
    ExportSummaryMetadata, ReplayTimelineSummary, export_route_to_gpx_xml,
    export_routes_to_geojson, summarize_causal_replay_timeline,
};
pub use svg_snapshot::render_route_map_svg;
pub use synthetic_corridor_gen::build_synthetic_grid_graph;
pub use tariff_audit_matrix::{HourlyTariffAuditRow, build_24h_tariff_audit_matrix};
pub use tile_mvt_encoder::{EncodedCompactTile, encode_offline_tile_commands};
pub use tiles::{
    NavCue, NavCueBundle, OfflineTilePyramid, OfflineTileRoad, OfflineVectorTile, build_nav_cues,
    latlon_to_tile,
};
pub use travel_time_table_export::{OdTravelTimeRow, build_landmark_od_table, format_od_table_csv};
pub use weather_storm::PugetSoundStormScenario;

#[cfg(test)]
mod tests {
    use super::*;
    use df_core::{EngineConfig, LatLon, TravelConstraints};
    use df_policy::PolicyAuditLog;

    #[test]
    fn regional_pack_runs_boundary_alternation_and_causal_replay() {
        // 2026-01-15 06:55 PST = 14:55 UTC = 1_768_488_900
        let pack = build_seattle_region_pack(None, None, 1_768_488_900).unwrap();
        let origin = pack
            .landmarks
            .iter()
            .find(|l| l.id == "downtown-seattle")
            .unwrap()
            .node_id;
        let dest = pack
            .landmarks
            .iter()
            .find(|l| l.id == "bellevue-dt")
            .unwrap()
            .node_id;
        let cfg = EngineConfig::default();

        let demo = run_boundary_alternation_demo(
            &pack.graph,
            origin,
            dest,
            LatLon::new(47.6410, -122.2560).unwrap(),
            LatLon::new(47.5865, -122.2385).unwrap(),
            &cfg,
        )
        .unwrap();

        assert_ne!(demo.before_chosen_route_id, demo.after_chosen_route_id);
        assert!(demo.before_corridor.iter().any(|r| r.contains("SR 520")));
        assert!(demo.after_corridor.iter().any(|r| r.contains("I-90")));
        assert!(demo.closure_never_traversed);
        assert_eq!(
            demo.blocked_all_crossings_error_code.as_deref(),
            Some("NoLegalRoute")
        );

        let mut audit = PolicyAuditLog::new();
        let constraints = TravelConstraints {
            departure_epoch: 1_768_489_500,
            desired_arrival_epoch: Some(1_768_489_500 + 1800),
            ..Default::default()
        };
        let replay = run_causal_trip_replay(
            "seattle-test-trip",
            &pack.graph,
            &pack.snapshot_overlays,
            origin,
            dest,
            &constraints,
            &cfg,
            0,
            &mut audit,
        )
        .unwrap();
        assert!(!replay.ticks.is_empty());
        assert!(replay.realized_duration_sec > 0.0);

        let storm = PugetSoundStormScenario {
            scenario_id: "storm-1".to_string(),
            wind_gust_mph: 60.0,
            rainfall_mm_hr: 28.0,
            start_epoch: 1_768_489_500,
            duration_sec: 7200,
        };
        let storm_ov = storm.generate_overlays().unwrap();
        assert_eq!(storm_ov.len(), 2);

        let comp = run_comparative_analysis(&pack, origin, dest, 1_768_489_500, &cfg).unwrap();
        assert_eq!(comp.policies.len(), 3);

        let osm_raw = std::path::Path::new("../../data/seattle-pack/raw/seattle_overpass.json");
        let wz_raw = std::path::Path::new("../../data/seattle-pack/raw/wsdot_wzdx_live.json");
        if osm_raw.exists() && wz_raw.exists() {
            let (_g, _rev, sum) =
                compile_real_seattle_metro(osm_raw, wz_raw, 1_767_024_000).unwrap();
            assert!(sum.edge_count > 1000);
            assert!(sum.turn_arc_count > 1000);
        }

        let sweep =
            run_multi_day_longitudinal_eval(&pack, origin, dest, 1_768_491_000, 3, &cfg).unwrap();
        assert_eq!(sweep.slots.len(), 6);
        let faults = run_fault_injection_suite(
            &pack.graph,
            origin,
            dest,
            LatLon::new(47.6410, -122.2560).unwrap(),
            &cfg,
        )
        .unwrap();
        assert!(faults.delayed_alert_hidden_before_known_at);
        assert!(faults.delayed_alert_visible_after_known_at);
        assert!(faults.anti_churn_held_on_minor_gain);

        let presets = seattle_scenario_presets();
        assert_eq!(presets.len(), 6);
        let svg = render_route_map_svg(
            &pack.graph,
            &df_overlay::OverlayRevision::compile(
                &pack.graph,
                &df_policy::FeedPolicyRegistry::default_public_registry(),
                &pack.snapshot_overlays,
                1_768_489_500,
                df_core::CoordFrame::Wgs84,
                250.0,
                &mut audit,
            )
            .unwrap(),
            &demo.after_plan.alternatives,
            pack.clip.bbox,
            800,
            600,
        );
        assert!(svg.contains("<svg"));
        if let Some(first_tile) = pack.offline_tiles.tiles.values().next() {
            let encoded = encode_offline_tile_commands(first_tile, pack.clip.bbox, 4096);
            assert!(!encoded.command_bytes.is_empty());
        }

        let gj = export_routes_to_geojson(&demo.after_plan.alternatives, 50.0).unwrap();
        assert!(gj.get("features").is_some());
        let (gpx, meta) =
            export_route_to_gpx_xml(&demo.after_plan.alternatives[0], 1_768_489_500, 50.0).unwrap();
        assert!(gpx.contains("<gpx"));
        assert!(meta.waypoint_count >= 2);
        let bench = run_routing_benchmark(&pack, origin, dest, 1_768_488_900, 6, &cfg).unwrap();
        assert!(bench.warm_cache_speedup > 1.0);
        let matrix =
            evaluate_network_resilience_matrix(&pack, origin, dest, 1_768_488_900, &cfg).unwrap();
        assert!(matrix.all_single_failures_survivable);

        let cells = vec![
            CtmCellSpec {
                cell_name: "Approach".to_string(),
                length_km: 1.5,
                free_flow_kph: 90.0,
                backward_wave_kph: 20.0,
                jam_density_vpkm: 140.0,
                capacity_vph: 4000.0,
                lane_open_fraction: 1.0,
            },
            CtmCellSpec {
                cell_name: "Bridge Span".to_string(),
                length_km: 1.5,
                free_flow_kph: 90.0,
                backward_wave_kph: 20.0,
                jam_density_vpkm: 140.0,
                capacity_vph: 4000.0,
                lane_open_fraction: 1.0,
            },
        ];
        let ctm =
            run_ctm_corridor_simulation(&cells, 3000.0, 20, 30.0, Some(1), 4, 12, 0.45).unwrap();
        assert!(ctm.corridor_traversal_sec_peak >= ctm.corridor_traversal_sec_t0);

        let mc =
            run_antithetic_policy_evaluation(64, 5.2, 0.25, 300.0, 5.5, 0.35, 320.0, 9).unwrap();
        assert!(mc.policy_a_statistically_faster);

        let grid = build_synthetic_grid_graph(3, 3, 0.004, 0.005).unwrap();
        assert_eq!(grid.nodes.len(), 9);
        let cohort = run_seasonal_disturbance_cohort(&pack, origin, dest, &cfg).unwrap();
        assert_eq!(cohort.episodes_evaluated, 4);

        let od_rows = build_landmark_od_table(&pack, 1_768_488_900, &cfg).unwrap();
        assert!(!od_rows.is_empty());
        assert!(format_od_table_csv(&od_rows).contains("origin_id,dest_id"));

        let ev_mission = evaluate_ev_corridor_mission(
            &demo.after_plan.alternatives[0],
            &df_core::VehicleProfile::passenger_ev(),
            -2.0,
            24.0,
            18.0,
            15.0,
        )
        .unwrap();
        assert!(ev_mission.total_kwh > 0.0);

        let mat_24h = build_24h_tariff_audit_matrix(&pack.graph.toll_schedules[0], 1_768_464_000);
        assert_eq!(mat_24h.len(), 24);
    }
}
