use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{BoundingBox, LatLon};
use df_osm::{RoadClass, RoadGraph};
use df_search::RouteAlternative;

/// Compact offline vector road feature encoded in a `z/x/y` tile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineTileRoad {
    pub edge_id: u32,
    pub name: String,
    pub class: RoadClass,
    pub is_tolled: bool,
    pub is_bridge: bool,
    pub coords: Vec<[f64; 2]>, // [lat, lon]
}

/// Offline map tile covering a `(z, x, y)` Web Mercator slippy-map cell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineVectorTile {
    pub z: u8,
    pub x: u32,
    pub y: u32,
    pub roads: Vec<OfflineTileRoad>,
}

/// Complete offline vector tile pyramid for zero-connectivity map rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineTilePyramid {
    pub bbox: BoundingBox,
    pub min_zoom: u8,
    pub max_zoom: u8,
    pub tiles: HashMap<String, OfflineVectorTile>,
}

impl OfflineTilePyramid {
    pub fn build(graph: &RoadGraph, bbox: BoundingBox, min_zoom: u8, max_zoom: u8) -> Self {
        let mut tiles: HashMap<String, OfflineVectorTile> = HashMap::new();
        for z in min_zoom..=max_zoom {
            for edge in &graph.edges {
                if !edge_visible_at_zoom(edge.class, z) {
                    continue;
                }
                let coords: Vec<[f64; 2]> = edge.geometry.iter().map(|p| [p.lat, p.lon]).collect();
                let road = OfflineTileRoad {
                    edge_id: edge.id,
                    name: edge.name.clone(),
                    class: edge.class,
                    is_tolled: edge.toll_facility_id.is_some(),
                    is_bridge: edge.is_bridge,
                    coords,
                };
                // Assign to tile(s) touched by endpoints and midpoint.
                let mut seen_keys = Vec::new();
                for pt in [
                    edge.geometry[0],
                    edge.geometry[edge.geometry.len() / 2],
                    *edge.geometry.last().unwrap(),
                ] {
                    let (tx, ty) = latlon_to_tile(pt, z);
                    let key = format!("{z}/{tx}/{ty}");
                    if !seen_keys.contains(&key) {
                        seen_keys.push(key.clone());
                        let tile = tiles.entry(key).or_insert_with(|| OfflineVectorTile {
                            z,
                            x: tx,
                            y: ty,
                            roads: Vec::new(),
                        });
                        tile.roads.push(road.clone());
                    }
                }
            }
        }
        Self {
            bbox,
            min_zoom,
            max_zoom,
            tiles,
        }
    }

    pub fn get_tile(&self, z: u8, x: u32, y: u32) -> Option<&OfflineVectorTile> {
        self.tiles.get(&format!("{z}/{x}/{y}"))
    }
}

fn edge_visible_at_zoom(class: RoadClass, z: u8) -> bool {
    if z <= 11 {
        matches!(
            class,
            RoadClass::Motorway | RoadClass::Trunk | RoadClass::Primary | RoadClass::Ferry
        )
    } else if z == 12 {
        !matches!(class, RoadClass::Service | RoadClass::Residential)
    } else {
        true
    }
}

pub fn latlon_to_tile(pt: LatLon, z: u8) -> (u32, u32) {
    let n = (1u64 << z) as f64;
    let x = ((pt.lon + 180.0) / 360.0 * n).floor().clamp(0.0, n - 1.0) as u32;
    let lat_rad = pt.lat.to_radians();
    let y_norm = (1.0 - (lat_rad.tan() + 1.0 / lat_rad.cos()).ln() / std::f64::consts::PI) / 2.0;
    let y = (y_norm * n).floor().clamp(0.0, n - 1.0) as u32;
    (x, y)
}

/// Offline turn-by-turn navigation cue with high-speed glance-safety simplification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavCue {
    pub step_index: usize,
    pub road_name: String,
    pub maneuver: String,
    pub distance_m: f64,
    pub expected_sec: f64,
    pub toll_cents: u32,
    pub advisory_flag: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavCueBundle {
    pub route_id: String,
    pub high_speed_hud_mode: bool,
    pub offline_fallback_active: bool,
    pub primary_cue_text: String,
    pub cues: Vec<NavCue>,
}

/// Builds turn-by-turn navigation cues; simplifies complex density when vehicle speed > 24.0 m/s (~54 mph).
pub fn build_nav_cues(
    graph: &RoadGraph,
    route: &RouteAlternative,
    current_speed_mps: f64,
    offline_fallback_active: bool,
) -> NavCueBundle {
    let high_speed_hud_mode = current_speed_mps >= 24.0;
    let mut cues: Vec<NavCue> = Vec::new();
    for (idx, &eid) in route.edge_ids.iter().enumerate() {
        let edge = &graph.edges[eid as usize];
        let toll = route
            .toll_breakdown
            .iter()
            .filter(|t| t.edge_id == eid)
            .map(|t| t.amount_cents)
            .sum();
        let advisory_flag = route.incidents.iter().any(|i| i.edge_id == eid);
        let maneuver = if idx == 0 {
            format!("Proceed onto {}", edge.name)
        } else {
            let prev = &graph.edges[route.edge_ids[idx - 1] as usize];
            if prev.name == edge.name {
                format!("Continue on {}", edge.name)
            } else {
                let turn =
                    df_core::signed_turn_angle_deg(prev.end_bearing_deg, edge.start_bearing_deg);
                let dir = if turn < -30.0 {
                    "Turn left onto"
                } else if turn > 30.0 {
                    "Turn right onto"
                } else {
                    "Keep straight onto"
                };
                format!("{dir} {}", edge.name)
            }
        };
        cues.push(NavCue {
            step_index: idx + 1,
            road_name: edge.name.clone(),
            maneuver,
            distance_m: edge.length_m,
            expected_sec: edge.free_flow_sec,
            toll_cents: toll,
            advisory_flag,
        });
    }

    // In high-speed HUD mode, limit displayed list to the next 2 decisive maneuvers.
    let displayed_cues = if high_speed_hud_mode && cues.len() > 2 {
        cues[..2].to_vec()
    } else {
        cues
    };

    let primary_cue_text = displayed_cues
        .first()
        .map(|c| format!("{} ({:.0} m)", c.maneuver, c.distance_m))
        .unwrap_or_else(|| "Arrive at destination".to_string());

    NavCueBundle {
        route_id: route.route_id.clone(),
        high_speed_hud_mode,
        offline_fallback_active,
        primary_cue_text,
        cues: displayed_cues,
    }
}
