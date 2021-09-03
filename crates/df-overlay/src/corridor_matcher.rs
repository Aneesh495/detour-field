use std::collections::HashSet;

use df_core::{DfResult, signed_turn_angle_deg, snap_to_polyline};
use df_osm::RoadGraph;
use df_policy::OverlaySanityCheck;

use crate::events::{RawOverlayInput, SnappedOverlay};

/// Multi-point spatial-grid corridor matcher for linear WZDX / Open511 work zones.
/// Samples evenly spaced vertices along the input polyline and binds all matching directed
/// edges using the graph's `SpatialEdgeGrid`.
pub fn match_corridor_polyline(
    graph: &RoadGraph,
    raw: &RawOverlayInput,
    max_snap_dist_m: f64,
    max_matched_edges: usize,
) -> DfResult<Vec<SnappedOverlay>> {
    if raw.coords.is_empty() {
        return Ok(Vec::new());
    }
    let proj = graph.projector();
    let overall_bearing = if raw.coords.len() >= 2 {
        Some(raw.coords[0].bearing_deg(*raw.coords.last().unwrap()))
    } else {
        None
    };

    let mut matched_edges: Vec<(u32, f64, f64)> = Vec::new();
    let mut seen_eids: HashSet<u32> = HashSet::new();

    for pt in &raw.coords {
        let candidates = graph.spatial_grid.query_candidates(*pt, 2);
        for eid in candidates {
            if seen_eids.contains(&eid) {
                continue;
            }
            let edge = &graph.edges[eid as usize];
            let Some(snap) = snap_to_polyline(&proj, *pt, &edge.geometry) else {
                continue;
            };
            if snap.distance_m > max_snap_dist_m {
                continue;
            }
            let name_match = raw.road_names.is_empty()
                || raw.road_names.iter().any(|rn| {
                    let r_low = rn.to_ascii_lowercase();
                    edge.name.to_ascii_lowercase().contains(&r_low)
                });
            if !name_match && snap.distance_m > max_snap_dist_m * 0.4 {
                continue;
            }
            let bearing_agree = if let Some(b) = overall_bearing {
                let diff = signed_turn_angle_deg(b, snap.segment_bearing_deg).abs();
                if diff > 80.0 {
                    continue;
                }
                (1.0 - diff / 180.0).clamp(0.15, 1.0)
            } else {
                0.80
            };

            seen_eids.insert(eid);
            matched_edges.push((eid, snap.distance_m, bearing_agree));
        }
    }

    matched_edges.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    for (eid, dist_m, agree) in matched_edges.into_iter().take(max_matched_edges.max(1)) {
        let sanity = OverlaySanityCheck {
            event_id: raw.event_id.clone(),
            speed_multiplier: raw.effect.speed_multiplier,
            delay_seconds: raw.effect.extra_delay_mean_sec,
            toll_delta_cents: 0,
            confidence: (raw.confidence * agree).clamp(0.05, 1.0),
            coordinate_snap_m: dist_m,
        };
        sanity.validate()?;
        let edge = &graph.edges[eid as usize];
        out.push(SnappedOverlay {
            event_id: raw.event_id.clone(),
            dedup_group_id: format!("edge:{eid}:kind:{:?}", raw.kind),
            edge_id: eid,
            edge_name: edge.name.clone(),
            kind: raw.kind,
            title: raw.title.clone(),
            description: raw.description.clone(),
            start_epoch: raw.start_epoch,
            valid_until_epoch: raw.valid_until_epoch,
            known_at_epoch: raw.known_at_epoch,
            confidence: sanity.confidence,
            snap_distance_m: dist_m,
            bearing_agreement: agree,
            effect: raw.effect.clone(),
            source_id: raw.source.source_id.clone(),
            publisher: raw.source.publisher.clone(),
            license: format!("{:?}", raw.source.license),
            duplicate_sources_merged: Vec::new(),
        });
    }
    Ok(out)
}
