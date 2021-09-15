use std::path::Path;

use serde::{Deserialize, Serialize};

use df_core::{BoundingBox, CoordFrame, DfResult, TimeZoneRule};
use df_core::{DepartureSchedule, TimeWindow};
use df_osm::{FerryTariff, ParsedOsmBundle, RoadGraph, SpatialClip, TollSchedule};
use df_overlay::{OverlayRevision, parse_wzdx_v42_geojson};
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};

/// Compilation summary for the full real-world Seattle OSM Overpass + WSDOT WZDx extract.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RealMetroCompileSummary {
    pub clip_id: String,
    pub node_count: usize,
    pub edge_count: usize,
    pub turn_arc_count: usize,
    pub populated_spatial_cells: usize,
    pub wzdx_parsed_count: usize,
    pub wzdx_snapped_count: usize,
    pub graph_revision_sha256: String,
    pub overlay_revision_sha256: String,
}

/// Compiles the full real-world Seattle Overpass JSON and WSDOT WZDx JSON files on disk
/// into a verified RoadGraph and OverlayRevision.
pub fn compile_real_seattle_metro(
    osm_overpass_path: &Path,
    wzdx_path: &Path,
    eval_epoch: i64,
) -> DfResult<(RoadGraph, OverlayRevision, RealMetroCompileSummary)> {
    let osm_bytes = std::fs::read(osm_overpass_path)?;
    let wzdx_bytes = std::fs::read(wzdx_path)?;

    let bundle = ParsedOsmBundle::from_overpass_json(&osm_bytes)?;
    let bbox = BoundingBox::new(47.55, -122.43, 47.68, -122.14)?;
    let clip = SpatialClip::build(
        "seattle-real-overpass",
        "Seattle / Lake Washington Real OSM Extract",
        "2026-12-29",
        bbox,
        bundle,
    )?;

    let ferry = FerryTariff {
        route_id: "wsf-bainbridge".to_string(),
        route_name: "WSF Seattle - Bainbridge".to_string(),
        source_reference: "WSF Schedule 2025".to_string(),
        schedule: DepartureSchedule {
            departure_minutes: vec![420, 480, 540, 600, 720, 840, 960, 1080],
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
        vec![TollSchedule::wsdot_sr520_effective_2025()],
        vec![ferry],
    )?;

    let wzdx_inputs =
        parse_wzdx_v42_geojson(&wzdx_bytes, "wsdot-wzdx-live", eval_epoch, 86_400 * 365)?;
    let wzdx_parsed_count = wzdx_inputs.len();
    let registry = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let rev = OverlayRevision::compile(
        &graph,
        &registry,
        &wzdx_inputs,
        eval_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;

    let summary = RealMetroCompileSummary {
        clip_id: clip.clip_id,
        node_count: graph.nodes.len(),
        edge_count: graph.edges.len(),
        turn_arc_count: graph.turn_arcs.len(),
        populated_spatial_cells: graph.spatial_grid.populated_cells(),
        wzdx_parsed_count,
        wzdx_snapped_count: rev.active_overlays.len(),
        graph_revision_sha256: graph.graph_revision_sha256.clone(),
        overlay_revision_sha256: rev.overlay_revision_sha256.clone(),
    };

    Ok((graph, rev, summary))
}
