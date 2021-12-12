use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, LatLon, PackedStrRTree, RTreeItem};

use crate::access::RoadClass;
use crate::compiler::{RoadEdge, RoadGraph, RoadNode};

/// Summary metrics for connected components and topological robustness of a compiled `RoadGraph`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetroTopologySummary {
    pub total_nodes: usize,
    pub total_edges: usize,
    pub total_turn_arcs: usize,
    pub scc_count: usize,
    pub largest_scc_nodes: usize,
    pub isolated_nodes: usize,
    pub bridge_edges: usize,
    pub tunnel_edges: usize,
    pub tolled_edges: usize,
    pub restricted_turn_arcs: usize,
}

/// Snapped corridor landmark tied deterministically to a strongly connected graph node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetroLandmarkAnchor {
    pub landmark_id: String,
    pub label: String,
    pub requested_pos: LatLon,
    pub snapped_node_id: u32,
    pub snap_distance_m: f64,
}

/// Computes exact Tarjan Strongly Connected Components (SCCs) over directed edges of `RoadGraph`.
pub fn compute_strongly_connected_components(graph: &RoadGraph) -> Vec<Vec<u32>> {
    let n = graph.nodes.len();
    let mut index_counter = 0usize;
    let mut indices = vec![None::<usize>; n];
    let mut lowlink = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut sccs = Vec::new();

    // Iterative Tarjan DFS to avoid stack overflow on large metro graphs (10k+ nodes).
    enum Frame {
        Enter(usize),
        Step(usize, usize),
        Finish(usize),
    }

    for start in 0..n {
        if indices[start].is_some() {
            continue;
        }
        let mut call_stack = vec![Frame::Enter(start)];
        while let Some(frame) = call_stack.pop() {
            match frame {
                Frame::Enter(v) => {
                    if indices[v].is_some() {
                        continue;
                    }
                    indices[v] = Some(index_counter);
                    lowlink[v] = index_counter;
                    index_counter += 1;
                    stack.push(v);
                    on_stack[v] = true;
                    call_stack.push(Frame::Finish(v));
                    call_stack.push(Frame::Step(v, 0));
                }
                Frame::Step(v, edge_pos) => {
                    let out_eids = &graph.outgoing_edges[v];
                    if edge_pos < out_eids.len() {
                        let w = graph.edges[out_eids[edge_pos] as usize].to_node as usize;
                        call_stack.push(Frame::Step(v, edge_pos + 1));
                        if indices[w].is_none() {
                            call_stack.push(Frame::Enter(w));
                        } else if on_stack[w]
                            && let Some(idx_w) = indices[w]
                        {
                            lowlink[v] = lowlink[v].min(idx_w);
                        }
                    }
                    // Propagate lowlink back from visited child on rewind via Finish.
                }
                Frame::Finish(v) => {
                    for &eid in &graph.outgoing_edges[v] {
                        let w = graph.edges[eid as usize].to_node as usize;
                        if on_stack[w]
                            && let (Some(idx_v), Some(idx_w)) = (indices[v], indices[w])
                            && idx_w > idx_v
                        {
                            lowlink[v] = lowlink[v].min(lowlink[w]);
                        }
                    }
                    if Some(lowlink[v]) == indices[v] {
                        let mut comp = Vec::new();
                        while let Some(w) = stack.pop() {
                            on_stack[w] = false;
                            comp.push(w as u32);
                            if w == v {
                                break;
                            }
                        }
                        sccs.push(comp);
                    }
                }
            }
        }
    }

    sccs.sort_by_key(|b| std::cmp::Reverse(b.len()));
    sccs
}

/// Computes high-level topological statistics over a compiled `RoadGraph`.
pub fn summarize_metro_topology(graph: &RoadGraph) -> MetroTopologySummary {
    let sccs = compute_strongly_connected_components(graph);
    let largest_scc_nodes = sccs.first().map(Vec::len).unwrap_or(0);
    let isolated_nodes = graph
        .nodes
        .iter()
        .enumerate()
        .filter(|(i, _)| graph.outgoing_edges[*i].is_empty() && graph.incoming_edges[*i].is_empty())
        .count();
    let bridge_edges = graph.edges.iter().filter(|e| e.is_bridge).count();
    let tunnel_edges = graph.edges.iter().filter(|e| e.is_tunnel).count();
    let tolled_edges = graph
        .edges
        .iter()
        .filter(|e| e.toll_facility_id.is_some())
        .count();
    let restricted_turn_arcs = graph
        .turn_arcs
        .iter()
        .filter(|t| t.conditional_block_window.is_some() || t.restriction_note.is_some())
        .count();

    MetroTopologySummary {
        total_nodes: graph.nodes.len(),
        total_edges: graph.edges.len(),
        total_turn_arcs: graph.turn_arcs.len(),
        scc_count: sccs.len(),
        largest_scc_nodes,
        isolated_nodes,
        bridge_edges,
        tunnel_edges,
        tolled_edges,
        restricted_turn_arcs,
    }
}

/// Snaps a catalog of landmark coordinates onto nodes belonging to the largest SCC of `graph`
/// using an STR-packed R-tree so origin/destination queries remain mutually reachable.
pub fn snap_landmarks_to_largest_scc(
    graph: &RoadGraph,
    requests: &[(&str, &str, LatLon)],
    max_snap_m: f64,
) -> DfResult<Vec<MetroLandmarkAnchor>> {
    let sccs = compute_strongly_connected_components(graph);
    let core_nodes: HashSet<u32> = sccs
        .into_iter()
        .next()
        .unwrap_or_default()
        .into_iter()
        .collect();
    if core_nodes.is_empty() {
        return Err(DfError::new(
            ErrorCode::GraphIntegrityError,
            "road graph has no strongly connected nodes",
        ));
    }

    let mut rtree_items = Vec::with_capacity(core_nodes.len());
    for node in &graph.nodes {
        if core_nodes.contains(&node.id) {
            rtree_items.push(RTreeItem::from_point(node.id, node.pos)?);
        }
    }
    let tree = PackedStrRTree::build(rtree_items, 16)?;
    let mut anchors = Vec::with_capacity(requests.len());

    for &(id, label, pos) in requests {
        let nearest = tree.nearest_k(pos, 1);
        let (nid, dist_m) = nearest.first().copied().ok_or_else(|| {
            DfError::new(
                ErrorCode::GraphIntegrityError,
                format!("no reachable landmark candidate near {label}"),
            )
        })?;
        if dist_m > max_snap_m {
            return Err(DfError::new(
                ErrorCode::CoordinateOutOfBounds,
                format!(
                    "landmark {label} is {dist_m:.1}m from nearest connected node (limit {max_snap_m:.1}m)"
                ),
            ));
        }
        anchors.push(MetroLandmarkAnchor {
            landmark_id: id.to_string(),
            label: label.to_string(),
            requested_pos: pos,
            snapped_node_id: nid,
            snap_distance_m: dist_m,
        });
    }
    Ok(anchors)
}

/// Groups directed road edges by road class and computes aggregate length and speed metrics.
pub fn aggregate_edge_metrics_by_class(graph: &RoadGraph) -> HashMap<RoadClass, (usize, f64, f64)> {
    let mut by_class: HashMap<RoadClass, (usize, f64, f64)> = HashMap::new();
    for e in &graph.edges {
        let entry = by_class.entry(e.class).or_insert((0, 0.0, 0.0));
        entry.0 += 1;
        entry.1 += e.length_m;
        entry.2 += e.base_speed_mps;
    }
    for val in by_class.values_mut() {
        if val.0 > 0 {
            val.2 /= val.0 as f64;
        }
    }
    by_class
}

/// Returns candidate node pairs connected on different sides of major water/corridor crossings.
pub fn identify_corridor_chokepoints<'a>(graph: &'a RoadGraph) -> Vec<&'a RoadEdge> {
    let mut bridges_or_tunnels: Vec<&'a RoadEdge> = graph
        .edges
        .iter()
        .filter(|e| e.is_bridge || e.is_tunnel || e.toll_facility_id.is_some())
        .collect();
    bridges_or_tunnels.sort_by(|a, b| b.length_m.total_cmp(&a.length_m));
    bridges_or_tunnels
}

/// Evaluates whether all `RoadNode` coordinates and elevations remain finite and non-corrupt.
pub fn validate_graph_geometry_integrity(graph: &RoadGraph) -> DfResult<()> {
    for node in &graph.nodes {
        if !node.pos.lat.is_finite()
            || !node.pos.lon.is_finite()
            || !node.elevation_m.is_finite()
            || node.elevation_m < -500.0
            || node.elevation_m > 9000.0
        {
            return Err(DfError::new(
                ErrorCode::GraphIntegrityError,
                format!("corrupt node geometry or elevation on node {}", node.id),
            ));
        }
    }
    let n_count = graph.nodes.len() as u32;
    for edge in &graph.edges {
        if edge.from_node >= n_count || edge.to_node >= n_count || edge.geometry.len() < 2 {
            return Err(DfError::new(
                ErrorCode::GraphIntegrityError,
                format!("corrupt endpoints or geometry on edge {}", edge.id),
            ));
        }
        if !edge.length_m.is_finite() || edge.length_m <= 0.0 {
            return Err(DfError::new(
                ErrorCode::GraphIntegrityError,
                format!("non-positive edge length on edge {}", edge.id),
            ));
        }
    }
    let _touch_node_type: Option<&RoadNode> = graph.nodes.first();
    Ok(())
}
