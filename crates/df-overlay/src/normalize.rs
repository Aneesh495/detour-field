use df_core::{CoordFrame, DfResult, LatLon, signed_turn_angle_deg, snap_to_polyline};
use df_osm::{RoadEdge, RoadGraph};
use df_policy::{OverlaySanityCheck, validate_public_incident_text};

use crate::events::{RawOverlayInput, SnappedOverlay};

/// Normalizes coordinates from an external frame and snaps raw overlay geometry onto matching RoadEdges.
pub fn normalize_and_snap_overlay(
    graph: &RoadGraph,
    raw: &RawOverlayInput,
    source_frame: CoordFrame,
    max_snap_dist_m: f64,
) -> DfResult<Vec<SnappedOverlay>> {
    validate_public_incident_text(&raw.title, &raw.description)?;

    let proj = graph.projector();
    let mut normalized_coords = Vec::with_capacity(raw.coords.len());
    for pt in &raw.coords {
        let norm = match source_frame {
            CoordFrame::Wgs84 => *pt,
            CoordFrame::WebMercatorMeters | CoordFrame::LocalEnuMeters => {
                proj.normalize_coord(source_frame, pt.lon, pt.lat)?
            }
        };
        normalized_coords.push(norm);
    }

    if normalized_coords.is_empty() {
        return Ok(Vec::new());
    }

    let anchor = normalized_coords[0];
    let event_bearing = if normalized_coords.len() >= 2 {
        Some(normalized_coords[0].bearing_deg(*normalized_coords.last().unwrap()))
    } else {
        direction_hint_to_bearing(raw.direction_hint.as_deref())
    };

    let mut candidates: Vec<(&RoadEdge, f64, f64)> = Vec::new();
    let grid_ids = graph.spatial_grid.query_candidates(anchor, 3);
    let edge_iter: Vec<&RoadEdge> = if !grid_ids.is_empty() {
        grid_ids
            .iter()
            .filter_map(|&eid| graph.edges.get(eid as usize))
            .collect()
    } else {
        graph.edges.iter().collect()
    };

    for edge in edge_iter {
        let Some(snap) = snap_to_polyline(&proj, anchor, &edge.geometry) else {
            continue;
        };
        if snap.distance_m > max_snap_dist_m {
            continue;
        }
        let road_match = raw.road_names.is_empty()
            || raw.road_names.iter().any(|rn| {
                let r_low = rn.to_ascii_lowercase();
                let e_low = edge.name.to_ascii_lowercase();
                e_low.contains(&r_low) || r_low.contains(&e_low)
            });

        let bearing_agree = if let Some(eb) = event_bearing {
            let diff = signed_turn_angle_deg(eb, snap.segment_bearing_deg).abs();
            // If road names match and direction hint was explicit, require directional alignment <= 75 deg.
            if diff > 75.0 && raw.direction_hint.is_some() {
                continue;
            }
            (1.0 - (diff / 180.0)).clamp(0.1, 1.0)
        } else {
            0.75
        };

        let effective_dist = if road_match {
            snap.distance_m
        } else {
            snap.distance_m + 35.0
        };
        if effective_dist <= max_snap_dist_m {
            candidates.push((edge, snap.distance_m, bearing_agree));
        }
    }

    candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    // Keep up to top 2 matching directed edges (e.g., bidirectional or multi-segment junction).
    let mut snapped = Vec::new();
    for (edge, dist_m, bearing_agree) in candidates.into_iter().take(2) {
        let sanity = OverlaySanityCheck {
            event_id: raw.event_id.clone(),
            speed_multiplier: raw.effect.speed_multiplier,
            delay_seconds: raw.effect.extra_delay_mean_sec,
            toll_delta_cents: 0,
            confidence: (raw.confidence * bearing_agree).clamp(0.05, 1.0),
            coordinate_snap_m: dist_m,
        };
        sanity.validate()?;

        snapped.push(SnappedOverlay {
            event_id: raw.event_id.clone(),
            dedup_group_id: format!("edge:{}:kind:{:?}", edge.id, raw.kind),
            edge_id: edge.id,
            edge_name: edge.name.clone(),
            kind: raw.kind,
            title: raw.title.clone(),
            description: raw.description.clone(),
            start_epoch: raw.start_epoch,
            valid_until_epoch: raw.valid_until_epoch,
            known_at_epoch: raw.known_at_epoch,
            confidence: sanity.confidence,
            snap_distance_m: dist_m,
            bearing_agreement: bearing_agree,
            effect: raw.effect.clone(),
            source_id: raw.source.source_id.clone(),
            publisher: raw.source.publisher.clone(),
            license: format!("{:?}", raw.source.license),
            duplicate_sources_merged: Vec::new(),
        });
    }
    Ok(snapped)
}

fn direction_hint_to_bearing(hint: Option<&str>) -> Option<f64> {
    let h = hint?.trim().to_ascii_lowercase();
    if h.contains("north") || h == "nb" || h == "n" {
        Some(0.0)
    } else if h.contains("east") || h == "eb" || h == "e" {
        Some(90.0)
    } else if h.contains("south") || h == "sb" || h == "s" {
        Some(180.0)
    } else if h.contains("west") || h == "wb" || h == "w" {
        Some(270.0)
    } else {
        None
    }
}

/// Normalizes a point in an arbitrary frame into WGS84 relative to the graph projector.
pub fn normalize_external_point(
    graph: &RoadGraph,
    frame: CoordFrame,
    x: f64,
    y: f64,
) -> DfResult<LatLon> {
    graph.projector().normalize_coord(frame, x, y)
}
