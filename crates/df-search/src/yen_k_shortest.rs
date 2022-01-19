use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;

use crate::state::is_turn_arc_legal;

/// Deterministic loop-free corridor candidate emitted by Yen's K-Shortest Turn-Legal Search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LooplessTurnPath {
    pub rank: usize,
    pub edge_ids: Vec<u32>,
    pub node_ids: Vec<u32>,
    pub estimated_cost_sec: f64,
    pub distance_m: f64,
    pub toll_cents: u32,
}

#[derive(Clone)]
struct QueueNode {
    cost_sec: f64,
    edge_id: u32,
    node_id: u32,
}

impl PartialEq for QueueNode {
    fn eq(&self, other: &Self) -> bool {
        self.cost_sec == other.cost_sec && self.edge_id == other.edge_id
    }
}
impl Eq for QueueNode {}
impl PartialOrd for QueueNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for QueueNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost_sec
            .total_cmp(&self.cost_sec)
            .then_with(|| other.edge_id.cmp(&self.edge_id))
    }
}

#[allow(clippy::too_many_arguments)]
fn dijkstra_loopless_from_edge_prefix(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    start_node: u32,
    dest_node: u32,
    prefix_edges: &[u32],
    banned_edges: &HashSet<u32>,
    banned_nodes: &HashSet<u32>,
    constraints: &TravelConstraints,
) -> Option<(Vec<u32>, Vec<u32>, f64)> {
    let e_cnt = graph.edges.len();
    let mut best_edge_cost = vec![f64::INFINITY; e_cnt];
    let mut prev_edge: Vec<Option<u32>> = vec![None; e_cnt];
    let mut heap = BinaryHeap::new();

    let edge_legal = |eid: u32, eval_epoch: EpochSec| -> Option<f64> {
        if banned_edges.contains(&eid) {
            return None;
        }
        let e = &graph.edges[eid as usize];
        if banned_nodes.contains(&e.to_node) {
            return None;
        }
        if !e
            .access
            .supports_vehicle(&constraints.vehicle, constraints.avoid_unpaved)
        {
            return None;
        }
        if constraints.avoid_ferries && e.ferry_route_id.is_some() {
            return None;
        }
        let closed = overlays.active_overlays.iter().any(|ov| {
            ov.edge_id == eid
                && ov.effect.is_closed
                && eval_epoch >= ov.start_epoch
                && eval_epoch <= ov.valid_until_epoch
        });
        if closed {
            return None;
        }
        let delay_mult = overlays
            .active_overlays
            .iter()
            .filter(|ov| {
                ov.edge_id == eid
                    && eval_epoch >= ov.start_epoch
                    && eval_epoch <= ov.valid_until_epoch
            })
            .fold(1.0_f64, |acc, ov| acc.min(ov.effect.speed_multiplier));
        let extra_delay: f64 = overlays
            .active_overlays
            .iter()
            .filter(|ov| {
                ov.edge_id == eid
                    && eval_epoch >= ov.start_epoch
                    && eval_epoch <= ov.valid_until_epoch
            })
            .map(|ov| ov.effect.extra_delay_mean_sec)
            .sum();
        Some(e.free_flow_sec / delay_mult.clamp(0.1, 1.0) + extra_delay)
    };

    if let Some(&last_prefix_edge) = prefix_edges.last() {
        let mut prefix_cost = 0.0;
        for &eid in prefix_edges {
            let step = edge_legal(eid, constraints.departure_epoch)?;
            prefix_cost += step;
        }
        best_edge_cost[last_prefix_edge as usize] = prefix_cost;
        heap.push(QueueNode {
            cost_sec: prefix_cost,
            edge_id: last_prefix_edge,
            node_id: graph.edges[last_prefix_edge as usize].to_node,
        });
    } else {
        for &eid in &graph.outgoing_edges[start_node as usize] {
            if let Some(c) = edge_legal(eid, constraints.departure_epoch) {
                best_edge_cost[eid as usize] = c;
                heap.push(QueueNode {
                    cost_sec: c,
                    edge_id: eid,
                    node_id: graph.edges[eid as usize].to_node,
                });
            }
        }
    }

    let mut goal_edge: Option<u32> = None;
    while let Some(cur) = heap.pop() {
        if cur.cost_sec > best_edge_cost[cur.edge_id as usize] + 1e-9 {
            continue;
        }
        if cur.node_id == dest_node {
            goal_edge = Some(cur.edge_id);
            break;
        }
        let arr_epoch = constraints.departure_epoch + cur.cost_sec.round() as i64;
        for &tid in &graph.outgoing_turns[cur.edge_id as usize] {
            let arc = &graph.turn_arcs[tid as usize];
            if !is_turn_arc_legal(arc, graph, constraints, arr_epoch) {
                continue;
            }
            let next_e = arc.to_edge;
            if let Some(step_c) = edge_legal(next_e, arr_epoch) {
                let cand = cur.cost_sec + arc.base_turn_cost_sec + step_c;
                if cand + 1e-9 < best_edge_cost[next_e as usize] {
                    best_edge_cost[next_e as usize] = cand;
                    prev_edge[next_e as usize] = Some(cur.edge_id);
                    heap.push(QueueNode {
                        cost_sec: cand,
                        edge_id: next_e,
                        node_id: graph.edges[next_e as usize].to_node,
                    });
                }
            }
        }
    }

    let end_edge = goal_edge?;
    let mut rev_suffix = Vec::new();
    let mut cursor = Some(end_edge);
    let stop_at = prefix_edges.last().copied();
    let mut safety = 0usize;
    while let Some(eid) = cursor {
        if Some(eid) == stop_at && !prefix_edges.is_empty() {
            break;
        }
        rev_suffix.push(eid);
        cursor = prev_edge[eid as usize];
        safety += 1;
        if safety > e_cnt {
            return None;
        }
    }
    rev_suffix.reverse();

    let mut full_edges = Vec::with_capacity(prefix_edges.len() + rev_suffix.len());
    full_edges.extend_from_slice(prefix_edges);
    full_edges.extend(rev_suffix);

    let mut nodes = Vec::with_capacity(full_edges.len() + 1);
    if let Some(&first_e) = full_edges.first() {
        nodes.push(graph.edges[first_e as usize].from_node);
        for &eid in &full_edges {
            nodes.push(graph.edges[eid as usize].to_node);
        }
    }
    let unique_nodes: HashSet<u32> = nodes.iter().copied().collect();
    if unique_nodes.len() != nodes.len() {
        return None;
    }

    Some((full_edges, nodes, best_edge_cost[end_edge as usize]))
}

/// Computes up to `k` loop-free, turn-restriction-compliant shortest paths via Yen's algorithm.
pub fn yen_k_shortest_turn_paths(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    origin_node: u32,
    dest_node: u32,
    constraints: &TravelConstraints,
    k: usize,
) -> DfResult<Vec<LooplessTurnPath>> {
    if origin_node as usize >= graph.nodes.len() || dest_node as usize >= graph.nodes.len() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "Yen search node index out of bounds",
        ));
    }
    let target_k = k.clamp(1, 10);
    let mut accepted: Vec<(Vec<u32>, Vec<u32>, f64)> = Vec::new();
    let mut candidates: Vec<(Vec<u32>, Vec<u32>, f64)> = Vec::new();

    let first = dijkstra_loopless_from_edge_prefix(
        graph,
        overlays,
        origin_node,
        dest_node,
        &[],
        &HashSet::new(),
        &HashSet::new(),
        constraints,
    )
    .ok_or_else(|| DfError::no_legal_route("no legal loopless path found in Yen search"))?;
    accepted.push(first);

    for _ in 1..target_k {
        let prev = accepted.last().unwrap().clone();
        for spur_idx in 0..prev.0.len() {
            let root_edges = &prev.0[..spur_idx];
            let mut banned_edges = HashSet::new();
            let mut banned_nodes = HashSet::new();

            for &n in &prev.1[..spur_idx] {
                banned_nodes.insert(n);
            }
            for acc in &accepted {
                if acc.0.len() > spur_idx && acc.0[..spur_idx] == *root_edges {
                    banned_edges.insert(acc.0[spur_idx]);
                }
            }

            if let Some(spur_path) = dijkstra_loopless_from_edge_prefix(
                graph,
                overlays,
                origin_node,
                dest_node,
                root_edges,
                &banned_edges,
                &banned_nodes,
                constraints,
            ) && !accepted.iter().any(|a| a.0 == spur_path.0)
                && !candidates.iter().any(|c| c.0 == spur_path.0)
            {
                candidates.push(spur_path);
            }
        }

        if candidates.is_empty() {
            break;
        }
        candidates.sort_by(|a, b| a.2.total_cmp(&b.2));
        let next_best = candidates.remove(0);
        accepted.push(next_best);
    }

    let out = accepted
        .into_iter()
        .enumerate()
        .map(|(idx, (edge_ids, node_ids, cost))| {
            let distance_m: f64 = edge_ids
                .iter()
                .map(|&eid| graph.edges[eid as usize].length_m)
                .sum();
            let mut toll_cents = 0u32;
            for &eid in &edge_ids {
                if let Some(ref fid) = graph.edges[eid as usize].toll_facility_id
                    && let Some(sched) = graph.toll_schedule_for(fid)
                {
                    toll_cents = toll_cents.saturating_add(
                        sched.compute_toll_cents(constraints.departure_epoch, &constraints.vehicle),
                    );
                }
            }
            LooplessTurnPath {
                rank: idx + 1,
                edge_ids,
                node_ids,
                estimated_cost_sec: cost,
                distance_m,
                toll_cents,
            }
        })
        .collect();
    Ok(out)
}
