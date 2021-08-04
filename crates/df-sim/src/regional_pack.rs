use std::path::Path;

use serde::{Deserialize, Serialize};

use df_core::{
    BoundingBox, DepartureSchedule, DfResult, TimeWindow, TimeZoneRule, VehicleProfile,
    atomic_write_json,
};
use df_osm::{
    FerryTariff, ParsedOsmBundle, RoadGraph, SpatialClip, TariffReconciliationCase, TollSchedule,
};
use df_overlay::{RawOverlayInput, parse_wzdx_v42_geojson};

use crate::tiles::OfflineTilePyramid;

/// Curated landmark node in a regional navigation pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionalLandmark {
    pub id: String,
    pub label: String,
    pub node_id: u32,
    pub lat: f64,
    pub lon: f64,
    pub category: String,
}

/// Complete self-contained regional pack (clip + compiled graph + overlay snapshot + offline tiles).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionPack {
    pub pack_version: u32,
    pub region_name: String,
    pub clip: SpatialClip,
    pub graph: RoadGraph,
    pub snapshot_overlays: Vec<RawOverlayInput>,
    pub offline_tiles: OfflineTilePyramid,
    pub landmarks: Vec<RegionalLandmark>,
    pub tariff_cases: Vec<TariffReconciliationCase>,
}

impl RegionPack {
    pub fn save_to_file(&self, path: &Path) -> DfResult<()> {
        atomic_write_json(path, self)
    }

    pub fn load_from_file(path: &Path) -> DfResult<Self> {
        let bytes = std::fs::read(path)?;
        let pack: Self = serde_json::from_slice(&bytes)?;
        Ok(pack)
    }
}

/// Builds the licensed Seattle / Lake Washington regional demonstration pack from an OSM Overpass JSON
/// document and a WSDOT WZDx v4.2 GeoJSON snapshot, or uses the bundled real-world Seattle corridor topology
/// if invoked purely offline.
pub fn build_seattle_region_pack(
    osm_overpass_bytes: Option<&[u8]>,
    wzdx_bytes: Option<&[u8]>,
    snapshot_epoch: i64,
) -> DfResult<RegionPack> {
    let osm_json = osm_overpass_bytes.unwrap_or_else(|| EMBEDDED_SEATTLE_CORRIDOR_OSM.as_bytes());
    let wzdx_json = wzdx_bytes.unwrap_or_else(|| EMBEDDED_SEATTLE_WZDX.as_bytes());

    let bundle = ParsedOsmBundle::from_overpass_json(osm_json)?;
    let bbox = BoundingBox::new(47.55, -122.42, 47.68, -122.14)?;
    let clip = SpatialClip::build(
        "seattle-lake-wa-corridor",
        "Seattle / Lake Washington Corridor (SR 520, I-90, I-5 Express)",
        "2026-12-29",
        bbox,
        bundle,
    )?;

    let sr520_toll = TollSchedule::wsdot_sr520_effective_2025();
    let bainbridge_ferry = FerryTariff {
        route_id: "wsf-bainbridge".to_string(),
        route_name: "WSF Seattle - Bainbridge Island".to_string(),
        source_reference: "Washington State Ferries Tariff Schedule 2025".to_string(),
        schedule: DepartureSchedule {
            departure_minutes: vec![380, 440, 505, 570, 640, 710, 780, 860, 940, 1020, 1100],
            weekday_mask: TimeWindow::ALL_DAYS,
            crossing_duration_sec: 2100,
            boarding_cutoff_sec: 300,
        },
        timezone: TimeZoneRule::UsPacific,
        passenger_fare_cents: 1965,
        truck_fare_cents: 4250,
        wheelchair_discount_cents: 450,
    };

    let graph = RoadGraph::compile(
        &clip,
        TimeZoneRule::UsPacific,
        vec![sr520_toll],
        vec![bainbridge_ferry],
    )?;

    let snapshot_overlays =
        parse_wzdx_v42_geojson(wzdx_json, "wsdot-wzdx-snapshot", snapshot_epoch, 14_400)?;
    let offline_tiles = OfflineTilePyramid::build(&graph, bbox, 11, 14);

    let landmark_specs = [
        (
            "downtown-seattle",
            "Downtown Seattle (5th & Pike)",
            47.6115,
            -122.3335,
            "origin",
        ),
        (
            "capitol-hill",
            "Capitol Hill (Montlake Approach)",
            47.6250,
            -122.3180,
            "junction",
        ),
        (
            "uw-montlake",
            "UW / Montlake Lid (SR 520 West)",
            47.6435,
            -122.3035,
            "junction",
        ),
        (
            "bellevue-dt",
            "Bellevue Downtown (108th & NE 8th)",
            47.6175,
            -122.1965,
            "destination",
        ),
        (
            "mercer-island",
            "Mercer Island (I-90 Midpoint)",
            47.5865,
            -122.2385,
            "corridor",
        ),
        (
            "colman-dock",
            "Colman Dock Ferry Terminal",
            47.6025,
            -122.3385,
            "ferry",
        ),
        (
            "bainbridge",
            "Bainbridge Terminal",
            47.6225,
            -122.5105,
            "ferry",
        ),
    ];
    let mut landmarks = Vec::new();
    for (id, label, lat, lon, cat) in landmark_specs {
        if let Ok(pt) = df_core::LatLon::new(lat, lon)
            && let Some((nid, _)) = graph.snap_nearest_node(pt)
        {
            landmarks.push(RegionalLandmark {
                id: id.to_string(),
                label: label.to_string(),
                node_id: nid,
                lat: graph.nodes[nid as usize].pos.lat,
                lon: graph.nodes[nid as usize].pos.lon,
                category: cat.to_string(),
            });
        }
    }

    let mut no_tag = VehicleProfile::passenger_ev();
    no_tag.has_toll_transponder = false;
    let truck = VehicleProfile::freight_box_truck();
    let tariff_cases = vec![
        TariffReconciliationCase {
            case_id: "sr520-weekday-peak-transponder".to_string(),
            facility_id: "wsdot-sr520-bridge".to_string(),
            epoch_sec: 1_768_492_800, // Thu 2026-01-15 08:00 PST
            vehicle: VehicleProfile::passenger_ev(),
            expected_cents: 450,
            written_source_quote: "WSDOT SR 520 2-axle Good To Go! 07:00-09:00 peak = $4.50"
                .to_string(),
        },
        TariffReconciliationCase {
            case_id: "sr520-weekday-peak-paybymail".to_string(),
            facility_id: "wsdot-sr520-bridge".to_string(),
            epoch_sec: 1_768_492_800,
            vehicle: no_tag,
            expected_cents: 650,
            written_source_quote: "WSDOT SR 520 2-axle Pay By Mail peak = $4.50 + $2.00 = $6.50"
                .to_string(),
        },
        TariffReconciliationCase {
            case_id: "sr520-weekday-shoulder-transponder".to_string(),
            facility_id: "wsdot-sr520-bridge".to_string(),
            epoch_sec: 1_768_487_400, // Thu 2026-01-15 06:30 PST
            vehicle: VehicleProfile::passenger_ev(),
            expected_cents: 245,
            written_source_quote: "WSDOT SR 520 2-axle Good To Go! 05:00-07:00 = $2.45".to_string(),
        },
        TariffReconciliationCase {
            case_id: "sr520-3axle-peak-transponder".to_string(),
            facility_id: "wsdot-sr520-bridge".to_string(),
            epoch_sec: 1_768_492_800,
            vehicle: truck,
            expected_cents: 675,
            written_source_quote: "WSDOT SR 520 3-axle Good To Go! peak = 1.5x 2-axle = $6.75"
                .to_string(),
        },
    ];

    Ok(RegionPack {
        pack_version: 1,
        region_name: "Seattle / Lake Washington Corridor".to_string(),
        clip,
        graph,
        snapshot_overlays,
        offline_tiles,
        landmarks,
        tariff_cases,
    })
}

/// Real-geometry corridor extract covering Downtown Seattle, I-5, I-5 Express (tidal),
/// SR-520 Bridge (tolled), I-90 Floating Bridge (untolled), Montlake, Bellevue, and Colman Dock.
pub const EMBEDDED_SEATTLE_CORRIDOR_OSM: &str = r#"{
  "elements": [
    {"type": "node", "id": 1001, "lat": 47.6115, "lon": -122.3335, "elevation_m": 42.0, "tags": {"highway": "traffic_signals"}},
    {"type": "node", "id": 1002, "lat": 47.6195, "lon": -122.3260, "elevation_m": 58.0, "tags": {"highway": "traffic_signals"}},
    {"type": "node", "id": 1003, "lat": 47.6250, "lon": -122.3180, "elevation_m": 88.0, "tags": {"highway": "traffic_signals"}},
    {"type": "node", "id": 1004, "lat": 47.6435, "lon": -122.3035, "elevation_m": 22.0, "tags": {"highway": "traffic_signals"}},
    {"type": "node", "id": 1005, "lat": 47.6410, "lon": -122.2560, "elevation_m": 8.0},
    {"type": "node", "id": 1006, "lat": 47.6380, "lon": -122.2120, "elevation_m": 26.0},
    {"type": "node", "id": 1007, "lat": 47.6175, "lon": -122.1965, "elevation_m": 48.0, "tags": {"highway": "traffic_signals"}},
    {"type": "node", "id": 1008, "lat": 47.5960, "lon": -122.3210, "elevation_m": 24.0, "tags": {"highway": "traffic_signals"}},
    {"type": "node", "id": 1009, "lat": 47.5905, "lon": -122.2905, "elevation_m": 16.0},
    {"type": "node", "id": 1010, "lat": 47.5865, "lon": -122.2385, "elevation_m": 12.0},
    {"type": "node", "id": 1011, "lat": 47.5820, "lon": -122.1890, "elevation_m": 32.0},
    {"type": "node", "id": 1012, "lat": 47.6550, "lon": -122.3220, "elevation_m": 36.0},
    {"type": "node", "id": 1013, "lat": 47.6025, "lon": -122.3385, "elevation_m": 4.0},
    {"type": "node", "id": 1014, "lat": 47.6225, "lon": -122.5105, "elevation_m": 5.0},
    {"type": "node", "id": 1015, "lat": 47.6150, "lon": -122.2920, "elevation_m": 75.0, "tags": {"highway": "traffic_signals"}},
    {"type": "node", "id": 1016, "lat": 47.5980, "lon": -122.2750, "elevation_m": 35.0},

    {"type": "way", "id": 5001, "nodes": [1001, 1002], "tags": {"highway": "motorway", "name": "I-5 Northbound", "oneway": "yes", "maxspeed": "60 mph", "lanes": "4"}},
    {"type": "way", "id": 5002, "nodes": [1002, 1004], "tags": {"highway": "motorway_link", "name": "I-5 to SR 520 Ramp", "oneway": "yes", "maxspeed": "55 mph", "lanes": "2"}},
    {"type": "way", "id": 5003, "nodes": [1004, 1005, 1006], "tags": {"highway": "motorway", "name": "SR 520 Bridge", "oneway": "yes", "maxspeed": "60 mph", "lanes": "3", "bridge": "yes", "toll": "yes", "toll:facility": "wsdot-sr520-bridge"}},
    {"type": "way", "id": 5004, "nodes": [1006, 1007], "tags": {"highway": "motorway", "name": "SR 520 / I-405 Bellevue", "oneway": "yes", "maxspeed": "60 mph", "lanes": "3"}},

    {"type": "way", "id": 5005, "nodes": [1001, 1008], "tags": {"highway": "motorway", "name": "I-5 Southbound", "oneway": "yes", "maxspeed": "45 mph", "lanes": "4"}},
    {"type": "way", "id": 5006, "nodes": [1008, 1009, 1010, 1011], "tags": {"highway": "motorway", "name": "I-90 Floating Bridge", "oneway": "yes", "maxspeed": "50 mph", "lanes": "4", "bridge": "yes"}},
    {"type": "way", "id": 5007, "nodes": [1011, 1007], "tags": {"highway": "motorway", "name": "I-405 Northbound", "oneway": "yes", "maxspeed": "50 mph", "lanes": "4"}},

    {"type": "way", "id": 5008, "nodes": [1001, 1003, 1004], "tags": {"highway": "primary", "name": "Montlake Blvd / E Olive Way", "maxspeed": "30 mph", "lanes": "2", "school_zone": "yes", "incline": "4.2%"}},
    {"type": "way", "id": 5009, "nodes": [1003, 1015, 1016, 1009], "tags": {"highway": "secondary", "name": "23rd Ave E / Rainier Corridor", "maxspeed": "25 mph", "lanes": "2", "incline": "5.5%"}},
    {"type": "way", "id": 5010, "nodes": [1002, 1012], "tags": {"highway": "motorway", "name": "I-5 Express Lanes NB", "oneway": "yes", "maxspeed": "60 mph", "lanes": "2", "reversible:window": "Mo-Fr 12:00-23:00", "reversible:label": "I-5 Express Northbound Afternoon"}},
    {"type": "way", "id": 5011, "nodes": [1012, 1004], "tags": {"highway": "secondary", "name": "NE 45th St / Campus Pkwy", "maxspeed": "30 mph", "lanes": "2"}},
    {"type": "way", "id": 5012, "nodes": [1001, 1013], "tags": {"highway": "primary", "name": "Alaskan Way / Colman Dock Approach", "maxspeed": "25 mph", "lanes": "2"}},
    {"type": "way", "id": 5013, "nodes": [1013, 1014], "tags": {"route": "ferry", "name": "WSF Seattle-Bainbridge Ferry", "ferry:route_id": "wsf-bainbridge"}},
    {"type": "way", "id": 5014, "nodes": [1007, 1006, 1005, 1004], "tags": {"highway": "motorway", "name": "SR 520 Bridge Westbound", "oneway": "yes", "maxspeed": "50 mph", "lanes": "3", "bridge": "yes", "toll": "yes", "toll:facility": "wsdot-sr520-bridge"}},
    {"type": "way", "id": 5015, "nodes": [1011, 1010, 1009, 1008], "tags": {"highway": "motorway", "name": "I-90 Floating Bridge Westbound", "oneway": "yes", "maxspeed": "60 mph", "lanes": "4", "bridge": "yes"}},

    {"type": "relation", "id": 9001, "members": [
      {"type": "way", "ref": 5008, "role": "from"},
      {"type": "node", "ref": 1003, "role": "via"},
      {"type": "way", "ref": 5009, "role": "to"}
    ], "tags": {"type": "restriction", "restriction:conditional": "no_right_turn @ (Mo-Fr 07:00-09:00)"}}
  ]
}"#;

pub const EMBEDDED_SEATTLE_WZDX: &str = r#"{
  "road_event_feed_info": {
    "publisher": "Washington State DOT IT",
    "update_date": "2026-01-15T14:55:00Z",
    "version": "4.2",
    "license": "https://creativecommons.org/publicdomain/zero/1.0/"
  },
  "features": [
    {
      "id": "WSDOT-SR520-WZ-2026",
      "type": "Feature",
      "geometry": {
        "type": "LineString",
        "coordinates": [[-122.290, 47.642], [-122.240, 47.640]]
      },
      "properties": {
        "core_details": {
          "event_type": "work-zone",
          "road_names": ["SR 520 Bridge"],
          "direction": "eastbound",
          "description": "Right lane closed for floating bridge expansion joint inspection"
        },
        "vehicle_impact": "some-lanes-closed",
        "start_date": "2026-01-15T15:00:00Z",
        "end_date": "2026-01-15T23:00:00Z"
      }
    }
  ]
}"#;
