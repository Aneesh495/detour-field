pub mod access;
pub mod clip;
pub mod compiler;
pub mod raw;
pub mod restrictions;
pub mod tariffs;

pub use access::{
    ConditionalAccessRule, EdgeAccessPolicy, RoadClass, SurfaceKind, parse_conditional_rule,
    parse_maxspeed_mps, parse_time_window,
};
pub use clip::SpatialClip;
pub use compiler::{RoadEdge, RoadGraph, RoadNode, TidalDirectionRule, TurnArc};
pub use raw::{OsmRawNode, OsmRawRelation, OsmRawWay, OsmRelationMember, ParsedOsmBundle};
pub use restrictions::{TurnRestrictionKind, TurnRestrictionRule};
pub use tariffs::{
    FerryTariff, TariffReconciliationCase, TollBand, TollSchedule, reconcile_tariff_cases,
};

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
}
