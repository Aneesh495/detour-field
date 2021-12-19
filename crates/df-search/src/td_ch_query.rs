use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;

use crate::alt_landmarks::AltLandmarkTable;

/// Tight lower-bound travel-time corridor envelope computed over multiple departure intervals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepartureProfileEnvelope {
    pub origin_node: u32,
    pub dest_node: u32,
    pub sample_epochs: Vec<EpochSec>,
    pub lower_bound_sec: Vec<f64>,
    pub tightest_epoch: EpochSec,
    pub tightest_bound_sec: f64,
    pub min_possible_free_flow_sec: f64,
}

#[derive(Clone, Copy)]
struct HeapItem {
    node: u32,
    f_cost: f64,
    g_cost: f64,
}

impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.f_cost == other.f_cost && self.node == other.node
    }
}
impl Eq for HeapItem {}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.f_cost.total_cmp(&self.f_cost)
    }
}

/// Computes an admissible bidirectional A* / ALT lower bound under current closures
/// in order to accelerate multi-departure sweep pruning and infeasible-corridor detection.
pub fn td_bidirectional_lower_bound(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    landmarks: Option<&AltLandmarkTable>,
    origin_node: u32,
    dest_node: u32,
    constraints: &TravelConstraints,
) -> DfResult<Option<f64>> {
    let n = graph.nodes.len();
    if origin_node as usize >= n || dest_node as usize >= n {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "origin or destination node index out of range",
        ));
    }
    if origin_node == dest_node {
        return Ok(Some(0.0));
    }

    let edge_allowed_min_sec = |eid: u32| -> Option<f64> {
        let e = &graph.edges[eid as usize];
        if !e
            .access
            .supports_vehicle(&constraints.vehicle, constraints.avoid_unpaved)
        {
            return None;
        }
        if constraints.max_toll_cents == Some(0) && e.toll_facility_id.is_some() {
            return None;
        }
        if constraints.avoid_ferries && e.ferry_route_id.is_some() {
            return None;
        }
        let closed = overlays.active_overlays.iter().any(|ov| {
            ov.edge_id == eid
                && ov.effect.is_closed
                && constraints.departure_epoch >= ov.start_epoch
                && constraints.departure_epoch <= ov.valid_until_epoch
        });
        if closed {
            return None;
        }
        let max_v = e.base_speed_mps.max(1.0);
        Some(e.length_m / max_v)
    };

    let mut g_fwd = vec![f64::INFINITY; n];
    let mut g_bwd = vec![f64::INFINITY; n];
    let mut vis_fwd = vec![false; n];
    let mut vis_bwd = vec![false; n];

    let mut q_fwd = BinaryHeap::new();
    let mut q_bwd = BinaryHeap::new();

    g_fwd[origin_node as usize] = 0.0;
    g_bwd[dest_node as usize] = 0.0;
    let h0 = landmarks
        .map(|lm| lm.lower_bound_sec(origin_node, dest_node))
        .unwrap_or(0.0);
    q_fwd.push(HeapItem {
        node: origin_node,
        f_cost: h0,
        g_cost: 0.0,
    });
    q_bwd.push(HeapItem {
        node: dest_node,
        f_cost: h0,
        g_cost: 0.0,
    });

    let mut best_mu = f64::INFINITY;

    while let (Some(tf), Some(tb)) = (q_fwd.peek().copied(), q_bwd.peek().copied()) {
        if tf.g_cost + tb.g_cost >= best_mu {
            break;
        }

        if tf.f_cost <= tb.f_cost {
            let cur = q_fwd.pop().unwrap();
            let u = cur.node as usize;
            if vis_fwd[u] {
                continue;
            }
            vis_fwd[u] = true;
            if vis_bwd[u] {
                best_mu = best_mu.min(g_fwd[u] + g_bwd[u]);
            }
            for &eid in &graph.outgoing_edges[u] {
                if let Some(w) = edge_allowed_min_sec(eid) {
                    let v = graph.edges[eid as usize].to_node as usize;
                    let alt = g_fwd[u] + w;
                    if alt < g_fwd[v] {
                        g_fwd[v] = alt;
                        if vis_bwd[v] || g_bwd[v].is_finite() {
                            best_mu = best_mu.min(alt + g_bwd[v]);
                        }
                        let h = landmarks
                            .map(|lm| lm.lower_bound_sec(v as u32, dest_node))
                            .unwrap_or(0.0);
                        q_fwd.push(HeapItem {
                            node: v as u32,
                            f_cost: alt + h,
                            g_cost: alt,
                        });
                    }
                }
            }
        } else {
            let cur = q_bwd.pop().unwrap();
            let u = cur.node as usize;
            if vis_bwd[u] {
                continue;
            }
            vis_bwd[u] = true;
            if vis_fwd[u] {
                best_mu = best_mu.min(g_fwd[u] + g_bwd[u]);
            }
            for &eid in &graph.incoming_edges[u] {
                if let Some(w) = edge_allowed_min_sec(eid) {
                    let v = graph.edges[eid as usize].from_node as usize;
                    let alt = g_bwd[u] + w;
                    if alt < g_bwd[v] {
                        g_bwd[v] = alt;
                        if vis_fwd[v] || g_fwd[v].is_finite() {
                            best_mu = best_mu.min(g_fwd[v] + alt);
                        }
                        let h = landmarks
                            .map(|lm| lm.lower_bound_sec(origin_node, v as u32))
                            .unwrap_or(0.0);
                        q_bwd.push(HeapItem {
                            node: v as u32,
                            f_cost: alt + h,
                            g_cost: alt,
                        });
                    }
                }
            }
        }
    }

    if best_mu.is_finite() {
        Ok(Some(best_mu))
    } else {
        Ok(None)
    }
}

/// Evaluates minimum travel-time envelope over a window `[start_epoch, end_epoch]` at `step_sec` increments.
#[allow(clippy::too_many_arguments)]
pub fn compute_departure_profile_envelope(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    origin_node: u32,
    dest_node: u32,
    base_constraints: &TravelConstraints,
    start_epoch: EpochSec,
    end_epoch: EpochSec,
    step_sec: i64,
) -> DfResult<DepartureProfileEnvelope> {
    if step_sec <= 0 || end_epoch < start_epoch {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "invalid departure profile sweep bounds",
        ));
    }
    let landmarks = AltLandmarkTable::build(graph, 4);
    let mut sample_epochs = Vec::new();
    let mut lower_bound_sec = Vec::new();
    let mut tightest_epoch = start_epoch;
    let mut tightest_bound_sec = f64::INFINITY;
    let mut min_possible_free_flow_sec = f64::INFINITY;

    let mut t = start_epoch;
    while t <= end_epoch {
        let mut c = base_constraints.clone();
        c.departure_epoch = t;
        let lb = td_bidirectional_lower_bound(
            graph,
            overlays,
            Some(&landmarks),
            origin_node,
            dest_node,
            &c,
        )?
        .unwrap_or(f64::INFINITY);
        if lb < tightest_bound_sec {
            tightest_bound_sec = lb;
            tightest_epoch = t;
        }
        if lb.is_finite() {
            min_possible_free_flow_sec = min_possible_free_flow_sec.min(lb);
        }
        sample_epochs.push(t);
        lower_bound_sec.push(lb);
        t += step_sec;
    }

    Ok(DepartureProfileEnvelope {
        origin_node,
        dest_node,
        sample_epochs,
        lower_bound_sec,
        tightest_epoch,
        tightest_bound_sec,
        min_possible_free_flow_sec,
    })
}
