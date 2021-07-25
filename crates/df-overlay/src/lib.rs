pub mod events;
pub mod normalize;
pub mod revision;
pub mod wzdx;

pub use events::{OverlayKind, RawOverlayInput, SnappedOverlay, TrafficEffect};
pub use normalize::{normalize_and_snap_overlay, normalize_external_point};
pub use revision::OverlayRevision;
pub use wzdx::parse_wzdx_v42_geojson;

#[cfg(test)]
mod tests {
    use super::*;
    use df_core::{BoundingBox, CoordFrame, TimeZoneRule};
    use df_osm::{ParsedOsmBundle, RoadGraph, SpatialClip};
    use df_policy::{FeedPolicyRegistry, PolicyAuditLog};

    fn sample_graph() -> RoadGraph {
        let overpass = br#"{
          "elements": [
            {"type": "node", "id": 1, "lat": 47.640, "lon": -122.290},
            {"type": "node", "id": 2, "lat": 47.640, "lon": -122.250},
            {"type": "way", "id": 100, "nodes": [1, 2], "tags": {"highway": "motorway", "name": "SR 520", "oneway": "yes", "maxspeed": "50 mph"}}
          ]
        }"#;
        let bundle = ParsedOsmBundle::from_overpass_json(overpass).unwrap();
        let bbox = BoundingBox::new(47.60, -122.35, 47.68, -122.20).unwrap();
        let clip = SpatialClip::build("c1", "SR520", "2026-12-29", bbox, bundle).unwrap();
        RoadGraph::compile(&clip, TimeZoneRule::UsPacific, vec![], vec![]).unwrap()
    }

    #[test]
    fn parses_wzdx_deduplicates_and_drops_expired_overlays() {
        let graph = sample_graph();
        let wzdx = br#"{
          "road_event_feed_info": {
            "publisher": "Washington State DOT IT",
            "update_date": "2026-01-15T14:00:00Z",
            "version": "4.2"
          },
          "features": [
            {
              "id": "wsdot-lane-1",
              "type": "Feature",
              "geometry": {"type": "LineString", "coordinates": [[-122.285, 47.640], [-122.260, 47.640]]},
              "properties": {
                "core_details": {
                  "event_type": "work-zone",
                  "road_names": ["SR 520"],
                  "direction": "eastbound",
                  "description": "Right lane closed for bridge deck maintenance"
                },
                "vehicle_impact": "some-lanes-closed",
                "start_date": "2026-01-15T14:00:00Z",
                "end_date": "2026-01-15T18:00:00Z"
              }
            }
          ]
        }"#;
        let eval_epoch = 1_768_487_400; // 2026-01-15T14:30:00Z
        let mut inputs = parse_wzdx_v42_geojson(wzdx, "wsdot-feed", eval_epoch, 7200).unwrap();
        assert_eq!(inputs.len(), 1);
        // Add a duplicate closure event on the same corridor.
        let mut dup = inputs[0].clone();
        dup.event_id = "municipal-dup-1".to_string();
        dup.kind = OverlayKind::OfficialClosure;
        dup.effect = TrafficEffect::closed();
        inputs.push(dup);

        let registry = FeedPolicyRegistry::default_public_registry();
        let mut audit = PolicyAuditLog::new();
        let rev = OverlayRevision::compile(
            &graph,
            &registry,
            &inputs,
            eval_epoch,
            CoordFrame::Wgs84,
            150.0,
            &mut audit,
        )
        .unwrap();
        assert_eq!(rev.active_overlays.len(), 1);
        assert_eq!(rev.deduplicated_merged_count, 1);
        assert!(rev.active_overlays[0].effect.is_closed);

        // Evaluating after valid_until drops expired overlays cleanly.
        let expired_rev = OverlayRevision::compile(
            &graph,
            &registry,
            &inputs,
            1_768_510_000,
            CoordFrame::Wgs84,
            150.0,
            &mut audit,
        )
        .unwrap();
        assert!(expired_rev.active_overlays.is_empty());
        assert_eq!(expired_rev.dropped_expired_count, 2);
    }
}
