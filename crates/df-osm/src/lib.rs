pub mod access;
pub mod bridge_profiles;
pub mod bridge_wind_envelope;
pub mod clip;
pub mod compiler;
pub mod corridor_metrics;
pub mod elevation;
pub mod ferry_gtfs;
pub mod graph_diagnostics;
pub mod gtfs_transit_bridge;
pub mod intersection_geometry;
pub mod metro_pack_builder;
pub mod osm_xml;
pub mod pavement_and_weather;
pub mod raw;
pub mod restrictions;
pub mod roundabout_physics;
pub mod route_relations;
pub mod school_zones;
pub mod signal_timing;
pub mod spatial_index;
pub mod speed_profiles;
pub mod tariffs;
pub mod turn_geometry;
pub mod turn_lanes;
pub mod turn_restriction_solver;

pub use access::{
    ConditionalAccessRule, EdgeAccessPolicy, RoadClass, SurfaceKind, parse_conditional_rule,
    parse_maxspeed_mps, parse_time_window,
};
pub use bridge_profiles::{StructureOperationalProfile, seattle_bridge_and_tunnel_catalog};
pub use bridge_wind_envelope::{
    BridgeWindStatus, evaluate_bridge_wind_envelope, evaluate_region_storm_crossings,
};
pub use clip::SpatialClip;
pub use compiler::{RoadEdge, RoadGraph, RoadNode, TidalDirectionRule, TurnArc};
pub use corridor_metrics::{
    CorridorTelemetryMetrics, LevelOfServiceGrade, analyze_network_corridors,
};
pub use elevation::{compute_clamped_grade_percent, fallback_elevation_m};
pub use ferry_gtfs::{FerrySailingRecord, default_puget_sound_ferries};
pub use graph_diagnostics::{GraphDiagnosticsReport, diagnose_road_graph};
pub use gtfs_transit_bridge::{
    GtfsStopRecord, GtfsStopTimeEntry, ScheduledTransferChoice, next_scheduled_transfer,
    parse_gtfs_stop_times_csv, parse_gtfs_stops_csv,
};
pub use intersection_geometry::{
    JunctionGeometryReport, NetworkJunctionSummary, audit_network_junctions,
};
pub use metro_pack_builder::{
    MetroLandmarkAnchor, MetroTopologySummary, aggregate_edge_metrics_by_class,
    compute_strongly_connected_components, identify_corridor_chokepoints,
    snap_landmarks_to_largest_scc, summarize_metro_topology, validate_graph_geometry_integrity,
};
pub use osm_xml::parse_osm_xml;
pub use pavement_and_weather::{
    RoadSurfaceCondition, SegmentSurfacePhysics, evaluate_corridor_weather_exposure,
    evaluate_segment_surface_physics,
};
pub use raw::{OsmRawNode, OsmRawRelation, OsmRawWay, OsmRelationMember, ParsedOsmBundle};
pub use restrictions::{TurnRestrictionKind, TurnRestrictionRule};
pub use roundabout_physics::{
    RoundaboutEntryDelay, estimate_corridor_merge_delays, evaluate_roundabout_entry_delay,
};
pub use route_relations::{
    CardinalDirection, RouteNetworkKind, RouteRelationProfile, RouteShieldIndex,
    build_route_shield_index,
};
pub use school_zones::{
    is_school_zone_active, parse_multi_conditional_rules, parse_reversible_oneway_windows,
};
pub use signal_timing::{SignalPhasePlan, intersection_signal_delay};
pub use spatial_index::SpatialEdgeGrid;
pub use speed_profiles::{DiurnalSpeedProfile, class_diurnal_speed_factor};
pub use tariffs::{
    FerryTariff, TariffReconciliationCase, TollBand, TollSchedule, reconcile_tariff_cases,
};
pub use turn_geometry::{TurnGeometryAudit, audit_turn_geometry};
pub use turn_lanes::{LaneConnectivityProfile, LaneDirection};
pub use turn_restriction_solver::{TurnRestrictionAuditReport, audit_turn_restrictions_on_graph};

#[cfg(test)]
mod tests {
    use super::*;
    use df_core::{BoundingBox, TimeZoneRule, VehicleProfile};

    #[test]
    fn compiles_osm_turn_restriction_and_reconciles_sr520_tolls() {
        let overpass = br#"{
          "elements": [
            {"type": "node", "id": 1, "lat": 47.620, "lon": -122.320},
            {"type": "node", "id": 2, "lat": 47.620, "lon": -122.310, "tags": {"highway": "traffic_signals"}},
            {"type": "node", "id": 3, "lat": 47.630, "lon": -122.310},
            {"type": "node", "id": 4, "lat": 47.620, "lon": -122.300},
            {"type": "way", "id": 10, "nodes": [1, 2], "tags": {"highway": "primary", "name": "Olive Way", "maxspeed": "30 mph"}},
            {"type": "way", "id": 11, "nodes": [2, 3], "tags": {"highway": "secondary", "name": "Northbound Ave", "maxspeed": "25 mph"}},
            {"type": "way", "id": 12, "nodes": [2, 4], "tags": {"highway": "primary", "name": "Madison St", "maxspeed": "30 mph"}},
            {"type": "relation", "id": 99, "members": [
              {"type": "way", "ref": 10, "role": "from"},
              {"type": "node", "ref": 2, "role": "via"},
              {"type": "way", "ref": 11, "role": "to"}
            ], "tags": {"type": "restriction", "restriction": "no_left_turn"}}
          ]
        }"#;
        let bundle = ParsedOsmBundle::from_overpass_json(overpass).unwrap();
        let bbox = BoundingBox::new(47.60, -122.35, 47.65, -122.25).unwrap();
        let clip =
            SpatialClip::build("test-clip", "Seattle Mini", "2026-12-29", bbox, bundle).unwrap();
        let sched = TollSchedule::wsdot_sr520_effective_2025();
        let graph = RoadGraph::compile(&clip, TimeZoneRule::UsPacific, vec![sched.clone()], vec![])
            .unwrap();

        // From way 10 (node 1->2), turn onto way 11 (node 2->3) must be excluded by no_left_turn.
        let edge_10 = graph
            .edges
            .iter()
            .find(|e| e.osm_way_id == 10 && e.to_node == 1)
            .unwrap();
        let outgoing_ways: Vec<i64> = graph.outgoing_turns[edge_10.id as usize]
            .iter()
            .map(|&tid| graph.edges[graph.turn_arcs[tid as usize].to_edge as usize].osm_way_id)
            .collect();
        assert!(!outgoing_ways.contains(&11));
        assert!(outgoing_ways.contains(&12));

        // Verify SR 520 toll at 08:00 PST on Thursday 2026-01-15 (1_768_492_800).
        let mut ev = VehicleProfile::passenger_ev();
        let peak_toll = sched.compute_toll_cents(1_768_492_800, &ev);
        assert_eq!(peak_toll, 450);
        ev.has_toll_transponder = false;
        assert_eq!(sched.compute_toll_cents(1_768_492_800, &ev), 650);
    }

    #[test]
    fn parses_osm_xml_reversible_windows_and_turn_lanes() {
        let xml = r#"
        <osm version="0.6">
          <node id="1" lat="47.61" lon="-122.33"/>
          <node id="2" lat="47.62" lon="-122.32"/>
          <way id="50">
            <nd ref="1"/>
            <nd ref="2"/>
            <tag k="highway" v="motorway"/>
            <tag k="name" v="I 5 Express"/>
            <tag k="oneway" v="reversible"/>
            <tag k="oneway:conditional" v="-1 @ (Mo-Fr 05:00-11:00); yes @ (Mo-Fr 11:15-23:00)"/>
            <tag k="access" v="no"/>
            <tag k="access:conditional" v="yes @ (Mo-Fr 05:00-11:00; Mo-Fr 11:15-23:00)"/>
          </way>
        </osm>"#;
        let bundle = parse_osm_xml(xml).unwrap();
        assert_eq!(bundle.nodes.len(), 2);
        assert_eq!(bundle.ways.len(), 1);
        let bbox = BoundingBox::new(47.60, -122.35, 47.65, -122.30).unwrap();
        let clip = SpatialClip::build("xml", "I5 Express", "2026-12-29", bbox, bundle).unwrap();
        let graph = RoadGraph::compile(&clip, TimeZoneRule::UsPacific, vec![], vec![]).unwrap();
        assert!(!graph.edges.is_empty());
        assert!(graph.edges[0].access.motor_vehicle_allowed);
        assert!(graph.edges[0].tidal_rule.is_some());

        let lanes = LaneConnectivityProfile::from_osm_tags(
            Some("left|through|through;right"),
            Some("designated||"),
            3,
        );
        assert_eq!(lanes.lane_count, 3);
        assert!(lanes.weave_penalty_sec(45.0, false) >= 2.0);

        let ferries = default_puget_sound_ferries().unwrap();
        assert_eq!(ferries.len(), 2);
        let bridges = seattle_bridge_and_tunnel_catalog();
        assert_eq!(bridges.len(), 4);
        let diag = diagnose_road_graph(&graph);
        assert!(diag.scc_count >= 1);

        let sig =
            intersection_signal_delay(RoadClass::Primary, RoadClass::Primary, -90.0, true, true);
        assert!(sig > 10.0);
        let f_peak =
            class_diurnal_speed_factor(RoadClass::Motorway, TimeZoneRule::UsPacific, 1_768_492_800);
        assert!(f_peak < 0.85);
        let geom_audit = audit_turn_geometry(
            &graph.edges[0],
            &graph.edges[0],
            &VehicleProfile::freight_box_truck(),
        );
        assert_eq!(geom_audit.from_edge, 0);

        let topo = summarize_metro_topology(&graph);
        assert_eq!(topo.total_nodes, graph.nodes.len());
        assert!(validate_graph_geometry_integrity(&graph).is_ok());
        assert!(!analyze_network_corridors(&graph).is_empty());

        let rdelay =
            evaluate_roundabout_entry_delay(850.0, 320.0, &VehicleProfile::passenger_ev(), 1.5);
        assert!(rdelay.expected_control_delay_sec > 1.0);

        let stops = parse_gtfs_stops_csv(
            "stop_id,stop_name,lat,lon,wheelchair_boarding\nCOL,Colman Dock,47.6026,-122.3385,1",
        )
        .unwrap();
        assert_eq!(stops.len(), 1);

        let phys =
            evaluate_segment_surface_physics(&graph.edges[0], RoadSurfaceCondition::Wet, 1.5);
        assert!(phys.stopping_distance_m > 10.0);

        let tr_audit = audit_turn_restrictions_on_graph(&graph, &[]).unwrap();
        assert_eq!(tr_audit.total_turn_arcs, graph.turn_arcs.len());
        let j_sum = audit_network_junctions(&graph, &VehicleProfile::freight_box_truck());
        assert_eq!(j_sum.evaluated_junctions, j_sum.junctions.len());

        let storm =
            evaluate_region_storm_crossings(&VehicleProfile::freight_box_truck(), 45.0, 58.0);
        assert_eq!(storm.len(), 4);
    }
}
