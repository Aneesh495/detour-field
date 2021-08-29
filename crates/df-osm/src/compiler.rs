use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use df_core::{
    DfError, DfResult, ErrorCode, LatLon, TangentProjector, TimeWindow, TimeZoneRule,
    WaitingPolicy, canonical_sha256, signed_turn_angle_deg, snap_to_polyline,
};

use crate::access::{EdgeAccessPolicy, RoadClass, parse_maxspeed_mps};
use crate::clip::SpatialClip;
use crate::elevation::fallback_elevation_m;
use crate::restrictions::{TurnRestrictionKind, TurnRestrictionRule};
use crate::school_zones::parse_reversible_oneway_windows;
use crate::spatial_index::SpatialEdgeGrid;
use crate::tariffs::{FerryTariff, TollSchedule};

/// Compiled junction node in the road network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadNode {
    pub id: u32,
    pub osm_node_id: i64,
    pub pos: LatLon,
    pub elevation_m: f64,
    pub safe_waiting_allowed: bool,
    pub is_signalized: bool,
}

/// Reversible / tidal lane direction schedule attached to an edge when applicable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TidalDirectionRule {
    pub open_window: TimeWindow,
    pub label: String,
}

/// Directed road segment (one traversal direction of an OSM way between junctions).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadEdge {
    pub id: u32,
    pub osm_way_id: i64,
    pub name: String,
    pub class: RoadClass,
    pub from_node: u32,
    pub to_node: u32,
    pub geometry: Vec<LatLon>,
    pub length_m: f64,
    pub base_speed_mps: f64,
    pub free_flow_sec: f64,
    pub lanes: u8,
    pub is_bridge: bool,
    pub is_tunnel: bool,
    pub start_bearing_deg: f64,
    pub end_bearing_deg: f64,
    pub access: EdgeAccessPolicy,
    pub toll_facility_id: Option<String>,
    pub ferry_route_id: Option<String>,
    pub tidal_rule: Option<TidalDirectionRule>,
    pub waiting_policy: WaitingPolicy,
}

/// Legal directed turn edge `(from_edge -> to_edge)` in the edge-expanded search graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnArc {
    pub id: u32,
    pub from_edge: u32,
    pub to_edge: u32,
    pub via_node: u32,
    pub turn_angle_deg: f64,
    pub base_turn_cost_sec: f64,
    pub conditional_block_window: Option<TimeWindow>,
    pub restriction_note: Option<String>,
    pub except_hov: bool,
    pub except_transit: bool,
}

/// Immutable compiled edge-expanded road graph revision separated from spatial clip & overlays.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadGraph {
    pub clip_id: String,
    pub clip_sha256: String,
    pub timezone: TimeZoneRule,
    pub origin: LatLon,
    pub nodes: Vec<RoadNode>,
    pub edges: Vec<RoadEdge>,
    pub turn_arcs: Vec<TurnArc>,
    pub outgoing_edges: Vec<Vec<u32>>,
    pub incoming_edges: Vec<Vec<u32>>,
    pub outgoing_turns: Vec<Vec<u32>>,
    pub toll_schedules: Vec<TollSchedule>,
    pub ferry_tariffs: Vec<FerryTariff>,
    pub spatial_grid: SpatialEdgeGrid,
    pub graph_revision_sha256: String,
}

impl RoadGraph {
    pub fn projector(&self) -> TangentProjector {
        TangentProjector::new(self.origin)
    }

    pub fn toll_schedule_for(&self, facility_id: &str) -> Option<&TollSchedule> {
        self.toll_schedules
            .iter()
            .find(|t| t.facility_id == facility_id)
    }

    pub fn ferry_tariff_for(&self, route_id: &str) -> Option<&FerryTariff> {
        self.ferry_tariffs.iter().find(|f| f.route_id == route_id)
    }

    /// Snaps a geographic coordinate onto the nearest road edge within `max_dist_m` using the spatial grid index.
    pub fn snap_nearest_edge(&self, point: LatLon, max_dist_m: f64) -> Option<(u32, f64)> {
        let proj = self.projector();
        let candidates = self.spatial_grid.query_candidates(point, 2);
        let mut best: Option<(u32, f64)> = None;
        for eid in candidates {
            if let Some(edge) = self.edges.get(eid as usize)
                && let Some(snap) = snap_to_polyline(&proj, point, &edge.geometry)
                && snap.distance_m <= max_dist_m
            {
                match best {
                    Some((_, d)) if snap.distance_m >= d => {}
                    _ => best = Some((edge.id, snap.distance_m)),
                }
            }
        }
        if best.is_some() {
            return best;
        }
        for edge in &self.edges {
            if let Some(snap) = snap_to_polyline(&proj, point, &edge.geometry)
                && snap.distance_m <= max_dist_m
            {
                match best {
                    Some((_, d)) if snap.distance_m >= d => {}
                    _ => best = Some((edge.id, snap.distance_m)),
                }
            }
        }
        best
    }

    /// Snaps a geographic coordinate onto the nearest graph node.
    pub fn snap_nearest_node(&self, point: LatLon) -> Option<(u32, f64)> {
        let mut best: Option<(u32, f64)> = None;
        for node in &self.nodes {
            let d = point.haversine_meters(node.pos);
            match best {
                Some((_, best_d)) if d >= best_d => {}
                _ => best = Some((node.id, d)),
            }
        }
        best
    }

    /// Compiles an immutable edge-expanded RoadGraph from a SpatialClip and external tariff tables.
    pub fn compile(
        clip: &SpatialClip,
        timezone: TimeZoneRule,
        toll_schedules: Vec<TollSchedule>,
        ferry_tariffs: Vec<FerryTariff>,
    ) -> DfResult<Self> {
        let mut raw_node_map: HashMap<i64, (LatLon, f64, bool)> = HashMap::new();
        for n in &clip.nodes {
            let pos = LatLon::new(n.lat, n.lon)?;
            let elev = n.elevation_m.unwrap_or_else(|| {
                n.tags
                    .get("ele")
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or_else(|| fallback_elevation_m(pos, false, false))
            });
            let sig = n
                .tags
                .get("highway")
                .map(|s| s == "traffic_signals")
                .unwrap_or(false);
            raw_node_map.insert(n.id, (pos, elev, sig));
        }

        // Count node incidences across routable ways so only true intersections/endpoints become graph nodes.
        let mut way_incidence: HashMap<i64, usize> = HashMap::new();
        let mut routable_ways = Vec::new();
        for w in &clip.ways {
            let class = w
                .tags
                .get("highway")
                .and_then(|h| RoadClass::from_osm_tag(h))
                .or_else(|| {
                    if w.tags.get("route").map(|s| s.as_str()) == Some("ferry") {
                        Some(RoadClass::Ferry)
                    } else {
                        None
                    }
                });
            if let Some(c) = class {
                for &nid in &w.nodes {
                    if raw_node_map.contains_key(&nid) {
                        *way_incidence.entry(nid).or_insert(0) += 1;
                    }
                }
                if let Some(&first) = w.nodes.first() {
                    *way_incidence.entry(first).or_insert(0) += 1;
                }
                if let Some(&last) = w.nodes.last() {
                    *way_incidence.entry(last).or_insert(0) += 1;
                }
                routable_ways.push((w, c));
            }
        }

        let mut osm_to_graph_node: HashMap<i64, u32> = HashMap::new();
        let mut nodes: Vec<RoadNode> = Vec::new();
        let mut ensure_node = |osm_id: i64, safe_wait: bool| -> DfResult<u32> {
            if let Some(&id) = osm_to_graph_node.get(&osm_id) {
                if !safe_wait {
                    nodes[id as usize].safe_waiting_allowed = false;
                }
                return Ok(id);
            }
            let (pos, elev, sig) = raw_node_map.get(&osm_id).copied().ok_or_else(|| {
                DfError::new(
                    ErrorCode::GraphIntegrityError,
                    format!("OSM way references missing node {osm_id}"),
                )
            })?;
            let id = nodes.len() as u32;
            nodes.push(RoadNode {
                id,
                osm_node_id: osm_id,
                pos,
                elevation_m: elev,
                safe_waiting_allowed: safe_wait,
                is_signalized: sig,
            });
            osm_to_graph_node.insert(osm_id, id);
            Ok(id)
        };

        let mut edges: Vec<RoadEdge> = Vec::new();
        for (way, class) in &routable_ways {
            let oneway = matches!(
                way.tags.get("oneway").map(|s| s.as_str()),
                Some("yes" | "true" | "1")
            ) || matches!(class, RoadClass::Motorway | RoadClass::MotorwayLink);
            let reverse_oneway = way.tags.get("oneway").map(|s| s.as_str()) == Some("-1");
            let name = way
                .tags
                .get("name")
                .or_else(|| way.tags.get("ref"))
                .cloned()
                .unwrap_or_else(|| format!("Way {}", way.id));
            let base_speed_mps = way
                .tags
                .get("maxspeed")
                .and_then(|s| parse_maxspeed_mps(s))
                .unwrap_or_else(|| class.default_speed_mps())
                .clamp(2.0, 36.0);
            let lanes = way
                .tags
                .get("lanes")
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(2)
                .max(1);
            let is_bridge = way.tags.get("bridge").map(|s| s == "yes").unwrap_or(false);
            let is_tunnel = way.tags.get("tunnel").map(|s| s == "yes").unwrap_or(false);
            let toll_facility_id = way.tags.get("toll:facility").cloned().or_else(|| {
                let is_sr520_bridge =
                    way.tags.get("ref").map(|r| r == "SR 520").unwrap_or(false) && is_bridge;
                if way.tags.get("toll").map(|s| s == "yes").unwrap_or(false) || is_sr520_bridge {
                    Some("wsdot-sr520-bridge".to_string())
                } else {
                    None
                }
            });
            let ferry_route_id = way.tags.get("ferry:route_id").cloned().or_else(|| {
                if *class == RoadClass::Ferry {
                    Some("wsf-bainbridge".to_string())
                } else {
                    None
                }
            });
            let mut access = EdgeAccessPolicy::from_osm_tags(&way.tags, *class);
            let safe_wait = class.allows_safe_staging_wait();

            let tidal_rule = way
                .tags
                .get("reversible:window")
                .and_then(|s| crate::access::parse_time_window(s))
                .or_else(|| {
                    way.tags
                        .get("oneway:conditional")
                        .and_then(|s| parse_reversible_oneway_windows(s).0.into_iter().next())
                })
                .map(|w| TidalDirectionRule {
                    open_window: w,
                    label: way
                        .tags
                        .get("reversible:label")
                        .cloned()
                        .unwrap_or_else(|| "Reversible express lane".to_string()),
                });

            let waiting_policy = if *class == RoadClass::Ferry {
                WaitingPolicy::WaitAtSafeNode { max_wait_sec: 3600 }
            } else if tidal_rule.is_some() || !access.conditional_rules.is_empty() {
                if safe_wait {
                    WaitingPolicy::WaitAtSafeNode { max_wait_sec: 1200 }
                } else {
                    WaitingPolicy::WaitForbidden
                }
            } else {
                WaitingPolicy::NoWaitRequired
            };

            // Split way at intermediate intersection nodes into segment chains.
            let mut seg_start_idx = 0usize;
            for i in 1..way.nodes.len() {
                let nid = way.nodes[i];
                let is_junction =
                    i == way.nodes.len() - 1 || way_incidence.get(&nid).copied().unwrap_or(0) > 1;
                if !is_junction {
                    continue;
                }
                let slice = &way.nodes[seg_start_idx..=i];
                let mut geom = Vec::with_capacity(slice.len());
                let mut first_elev = 0.0;
                let mut last_elev = 0.0;
                for (k, &node_osm_id) in slice.iter().enumerate() {
                    if let Some((pt, elev, _)) = raw_node_map.get(&node_osm_id) {
                        geom.push(*pt);
                        if k == 0 {
                            first_elev = *elev;
                        }
                        last_elev = *elev;
                    }
                }
                if geom.len() >= 2 {
                    let length_m: f64 = geom
                        .windows(2)
                        .map(|w| w[0].haversine_meters(w[1]))
                        .sum::<f64>()
                        .max(1.0);
                    let computed_grade = ((last_elev - first_elev) / length_m) * 100.0;
                    if access.grade_percent == 0.0 && computed_grade.abs() > 0.1 {
                        access.grade_percent = computed_grade.clamp(-18.0, 18.0);
                    }
                    let u_osm = slice[0];
                    let v_osm = *slice.last().unwrap();
                    let u = ensure_node(u_osm, safe_wait)?;
                    let v = ensure_node(v_osm, safe_wait)?;

                    if !reverse_oneway {
                        let start_bearing = geom[0].bearing_deg(geom[1]);
                        let end_bearing = geom[geom.len() - 2].bearing_deg(geom[geom.len() - 1]);
                        edges.push(RoadEdge {
                            id: edges.len() as u32,
                            osm_way_id: way.id,
                            name: name.clone(),
                            class: *class,
                            from_node: u,
                            to_node: v,
                            geometry: geom.clone(),
                            length_m,
                            base_speed_mps,
                            free_flow_sec: length_m / base_speed_mps,
                            lanes,
                            is_bridge,
                            is_tunnel,
                            start_bearing_deg: start_bearing,
                            end_bearing_deg: end_bearing,
                            access: access.clone(),
                            toll_facility_id: toll_facility_id.clone(),
                            ferry_route_id: ferry_route_id.clone(),
                            tidal_rule: tidal_rule.clone(),
                            waiting_policy,
                        });
                    }
                    if !oneway || reverse_oneway {
                        let mut rev_geom = geom;
                        rev_geom.reverse();
                        let mut rev_access = access.clone();
                        rev_access.grade_percent = -rev_access.grade_percent;
                        let start_bearing = rev_geom[0].bearing_deg(rev_geom[1]);
                        let end_bearing =
                            rev_geom[rev_geom.len() - 2].bearing_deg(rev_geom[rev_geom.len() - 1]);
                        edges.push(RoadEdge {
                            id: edges.len() as u32,
                            osm_way_id: way.id,
                            name: name.clone(),
                            class: *class,
                            from_node: v,
                            to_node: u,
                            geometry: rev_geom,
                            length_m,
                            base_speed_mps,
                            free_flow_sec: length_m / base_speed_mps,
                            lanes,
                            is_bridge,
                            is_tunnel,
                            start_bearing_deg: start_bearing,
                            end_bearing_deg: end_bearing,
                            access: rev_access,
                            toll_facility_id: toll_facility_id.clone(),
                            ferry_route_id: ferry_route_id.clone(),
                            tidal_rule: tidal_rule.clone(),
                            waiting_policy,
                        });
                    }
                }
                seg_start_idx = i;
            }
        }

        let mut outgoing_edges = vec![Vec::new(); nodes.len()];
        let mut incoming_edges = vec![Vec::new(); nodes.len()];
        for e in &edges {
            outgoing_edges[e.from_node as usize].push(e.id);
            incoming_edges[e.to_node as usize].push(e.id);
        }

        let restrictions: Vec<TurnRestrictionRule> = clip
            .relations
            .iter()
            .filter_map(TurnRestrictionRule::from_osm_relation)
            .collect();

        // Build legal turn arcs across every junction `(from_edge -> to_edge)` with turn costs
        // and OSM restriction enforcement (including conditional lifted/restricted hours).
        let mut turn_arcs: Vec<TurnArc> = Vec::new();
        let mut outgoing_turns = vec![Vec::new(); edges.len()];

        for from_e in &edges {
            let via_node_id = from_e.to_node;
            let via_osm = nodes[via_node_id as usize].osm_node_id;
            let sig = nodes[via_node_id as usize].is_signalized;
            let candidates = &outgoing_edges[via_node_id as usize];

            // Collect any mandatory `only_*` restrictions starting at `(from_e.osm_way_id, via_osm)`.
            let mandatory_targets: HashSet<i64> = restrictions
                .iter()
                .filter(|r| {
                    r.kind.is_mandatory_only()
                        && r.from_way_id == from_e.osm_way_id
                        && r.via_node_id.map(|vn| vn == via_osm).unwrap_or(true)
                        && r.active_window.is_none()
                })
                .map(|r| r.to_way_id)
                .collect();

            for &to_eid in candidates {
                let to_e = &edges[to_eid as usize];
                let angle = signed_turn_angle_deg(from_e.end_bearing_deg, to_e.start_bearing_deg);

                // Disallow immediate same-way hairpin U-turns unless explicitly permitted.
                let is_immediate_uturn =
                    from_e.osm_way_id == to_e.osm_way_id && angle.abs() > 155.0;
                if is_immediate_uturn {
                    continue;
                }

                if !mandatory_targets.is_empty() && !mandatory_targets.contains(&to_e.osm_way_id) {
                    continue;
                }

                // Check unconditional and conditional prohibitions.
                let mut unconditional_blocked = false;
                let mut conditional_block_window = None;
                let mut restriction_note = None;
                let mut except_hov = false;
                let mut except_transit = false;

                for r in &restrictions {
                    if r.from_way_id != from_e.osm_way_id {
                        continue;
                    }
                    if let Some(vn) = r.via_node_id
                        && vn != via_osm
                    {
                        continue;
                    }
                    let matches_turn = match r.kind {
                        TurnRestrictionKind::NoLeftTurn
                        | TurnRestrictionKind::NoRightTurn
                        | TurnRestrictionKind::NoUTurn
                        | TurnRestrictionKind::NoStraightOn => r.to_way_id == to_e.osm_way_id,
                        TurnRestrictionKind::OnlyLeftTurn
                        | TurnRestrictionKind::OnlyRightTurn
                        | TurnRestrictionKind::OnlyStraightOn => r.to_way_id != to_e.osm_way_id,
                    };
                    if matches_turn {
                        if let Some(win) = r.active_window {
                            conditional_block_window = Some(win);
                            restriction_note = Some(r.description.clone());
                            except_hov = r.except_hov;
                            except_transit = r.except_transit;
                        } else if !r.except_hov && !r.except_transit {
                            unconditional_blocked = true;
                            break;
                        } else {
                            conditional_block_window = Some(TimeWindow {
                                weekday_mask: TimeWindow::ALL_DAYS,
                                start_minute: 0,
                                end_minute: 24 * 60,
                            });
                            restriction_note = Some(r.description.clone());
                            except_hov = r.except_hov;
                            except_transit = r.except_transit;
                        }
                    }
                }

                if unconditional_blocked {
                    continue;
                }

                let turn_cost = compute_turn_cost_sec(angle, sig, from_e.class, to_e.class);
                let arc_id = turn_arcs.len() as u32;
                turn_arcs.push(TurnArc {
                    id: arc_id,
                    from_edge: from_e.id,
                    to_edge: to_e.id,
                    via_node: via_node_id,
                    turn_angle_deg: angle,
                    base_turn_cost_sec: turn_cost,
                    conditional_block_window,
                    restriction_note,
                    except_hov,
                    except_transit,
                });
                outgoing_turns[from_e.id as usize].push(arc_id);
            }
        }

        let spatial_grid = SpatialEdgeGrid::build(clip.bbox, &edges, 64, 64);

        let mut graph = Self {
            clip_id: clip.clip_id.clone(),
            clip_sha256: clip.clip_sha256.clone(),
            timezone,
            origin: clip.origin,
            nodes,
            edges,
            turn_arcs,
            outgoing_edges,
            incoming_edges,
            outgoing_turns,
            toll_schedules,
            ferry_tariffs,
            spatial_grid,
            graph_revision_sha256: String::new(),
        };
        graph.graph_revision_sha256 = graph.compute_revision_sha256()?;
        Ok(graph)
    }

    pub fn compute_revision_sha256(&self) -> DfResult<String> {
        #[derive(Serialize)]
        struct Preimage<'a> {
            clip_id: &'a str,
            clip_sha256: &'a str,
            nodes: &'a [RoadNode],
            edges: &'a [RoadEdge],
            turn_arcs: &'a [TurnArc],
            toll_schedules: &'a [TollSchedule],
            ferry_tariffs: &'a [FerryTariff],
        }
        canonical_sha256(&Preimage {
            clip_id: &self.clip_id,
            clip_sha256: &self.clip_sha256,
            nodes: &self.nodes,
            edges: &self.edges,
            turn_arcs: &self.turn_arcs,
            toll_schedules: &self.toll_schedules,
            ferry_tariffs: &self.ferry_tariffs,
        })
    }
}

fn compute_turn_cost_sec(
    angle_deg: f64,
    signalized: bool,
    from_c: RoadClass,
    to_c: RoadClass,
) -> f64 {
    let abs_a = angle_deg.abs();
    let mut cost = if abs_a < 25.0 {
        0.5
    } else if angle_deg < -25.0 && abs_a <= 135.0 {
        // Left turn across opposing lanes incurs higher delay.
        11.0
    } else if angle_deg > 25.0 && abs_a <= 135.0 {
        // Right turn.
        5.5
    } else {
        // Sharp / U-turn.
        18.0
    };
    if signalized && !matches!(from_c, RoadClass::Motorway) {
        cost += if angle_deg < -25.0 { 14.0 } else { 7.5 };
    }
    if from_c == RoadClass::MotorwayLink || to_c == RoadClass::MotorwayLink {
        cost += 2.0;
    }
    cost
}
