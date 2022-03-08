pub mod corridor_matcher;
pub mod detour_zone_matcher;
pub mod events;
pub mod feed_aggregator;
pub mod feed_health_monitor;
pub mod feed_replay_stream;
pub mod geojson_validator;
pub mod incident_clustering;
pub mod normalize;
pub mod open511;
pub mod revision;
pub mod severity_scoring;
pub mod snapshot_diff;
pub mod tidal_control;
pub mod weather_hazard;
pub mod wzdx;

pub use corridor_matcher::match_corridor_polyline;
pub use detour_zone_matcher::{SpilloverArterialImpact, find_spillover_candidates};
pub use events::{OverlayKind, RawOverlayInput, SnappedOverlay, TrafficEffect};
pub use feed_aggregator::{MultiFeedAggregator, MultiFeedIngestionSummary};
pub use feed_health_monitor::{FeedHealthMonitor, FeedHealthSnapshot};
pub use feed_replay_stream::{EventTimelinePlayer, TimelineFeedFrame};
pub use geojson_validator::{GeoJsonValidationReport, validate_geojson_feature_collection};
pub use incident_clustering::{
    IncidentClusterSummary, cluster_corroborating_incidents, temporal_overlap_iou,
};
pub use normalize::{normalize_and_snap_overlay, normalize_external_point};
pub use open511::parse_open511_json;
pub use revision::OverlayRevision;
pub use severity_scoring::{
    DisruptionSeverityTier, ScoredIncidentSeverity, score_overlay_severities,
};
pub use snapshot_diff::{
    OverlayChangeKind, OverlayDiffItem, OverlayRevisionDiff, diff_overlay_revisions,
};
pub use tidal_control::TidalControlBulletin;
pub use weather_hazard::{WeatherHazardType, WeatherRoadAdvisory};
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

    #[test]
    fn parses_open511_weather_and_corridor_matcher() {
        let graph = sample_graph();
        let o511 = br#"{
          "events": [{
            "id": "seattle-511-9",
            "status": "ACTIVE",
            "headline": "SR 520 eastbound lane closure",
            "event_type": "CONSTRUCTION",
            "severity": "MAJOR",
            "roads": [{"name": "SR 520", "direction": "EB", "state": "SOME_LANES_CLOSED"}],
            "schedule": {"intervals": ["2026-01-15T14:00:00Z/2026-01-15T18:00:00Z"]},
            "geography": {"type": "LineString", "coordinates": [[-122.285, 47.640], [-122.255, 47.640]]}
          }]
        }"#;
        let parsed =
            parse_open511_json(o511, "seattle-511", "Seattle DOT", 1_768_487_400, 7200).unwrap();
        assert_eq!(parsed.len(), 1);
        let matched = match_corridor_polyline(&graph, &parsed[0], 250.0, 4).unwrap();
        assert_eq!(matched.len(), 1);

        let wx = WeatherRoadAdvisory {
            advisory_id: "nws-wind-1".to_string(),
            hazard: WeatherHazardType::HighWindBridgeRestriction,
            publisher: "NWS Seattle".to_string(),
            road_name: "SR 520".to_string(),
            anchor: df_core::LatLon::new(47.640, -122.270).unwrap(),
            wind_gust_mph: 62.0,
            standing_water_cm: 0.0,
            start_epoch: 1_768_487_000,
            valid_until_epoch: 1_768_495_000,
            known_at_epoch: 1_768_487_000,
        };
        let wx_raw = wx.to_raw_overlay().unwrap();
        assert!(wx_raw.effect.is_closed);

        let mut agg = MultiFeedAggregator::default();
        let mut audit = PolicyAuditLog::new();
        let (rev_a, sum_a) = agg
            .compile_unified_revision(
                &graph,
                &[],
                &[("seattle-511", "Seattle DOT", o511)],
                &[],
                1_768_487_400,
                &mut audit,
            )
            .unwrap();
        assert_eq!(sum_a.open511_events, 1);
        let (rev_b, _) = agg
            .compile_unified_revision(
                &graph,
                &[],
                &[],
                std::slice::from_ref(&wx_raw),
                1_768_487_400,
                &mut audit,
            )
            .unwrap();
        let diff = diff_overlay_revisions(&rev_a, &rev_b);
        assert!(!diff.changes.is_empty());

        let clustered =
            cluster_corroborating_incidents(&rev_b.active_overlays, 1_768_487_500, 0.2, 3600.0);
        assert_eq!(clustered.len(), rev_b.active_overlays.len());
        let _spillover = find_spillover_candidates(&graph, &rev_b.active_overlays, 2500.0);

        let mut mon = FeedHealthMonitor::new(2, 3600);
        mon.record_success("wsdot-wzdx", 1_768_487_500, 3);
        assert_eq!(mon.summary_rows().len(), 1);

        let player = EventTimelinePlayer::new(
            vec![wx_raw],
            FeedPolicyRegistry::default_public_registry(),
            500.0,
        );
        let frames = player
            .step_window(&graph, 1_768_487_000, 1_768_487_600, 300, &mut audit)
            .unwrap();
        assert_eq!(frames.len(), 3);

        let scored = score_overlay_severities(&graph.edges, &rev_b.active_overlays);
        assert!(!scored.is_empty());
    }
}
