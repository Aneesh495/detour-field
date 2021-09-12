use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use df_osm::RoadGraph;

/// Precomputed ALT (A*, Landmarks, Triangle Inequality) lower-bound table in seconds
/// using free-flow travel times to accelerate exact admissible A* pruning on larger OSM clips.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AltLandmarkTable {
    pub landmark_nodes: Vec<u32>,
    /// `dist_from[k][node]` = shortest free-flow seconds from landmark `k` to `node`.
    pub dist_from: Vec<Vec<f64>>,
    /// `dist_to[k][node]` = shortest free-flow seconds from `node` to landmark `k`.
    pub dist_to: Vec<Vec<f64>>,
}

#[derive(Clone, Copy)]
struct NodeDist {
    cost: f64,
    node: u32,
}

impl PartialEq for NodeDist {
    fn eq(&self, other: &Self) -> bool {
        self.cost == other.cost && self.node == other.node
    }
}
impl Eq for NodeDist {}
impl PartialOrd for NodeDist {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for NodeDist {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .partial_cmp(&self.cost)
            .unwrap_or(Ordering::Equal)
            .then_with(|| self.node.cmp(&other.node))
    }
}

impl AltLandmarkTable {
    pub fn build(graph: &RoadGraph, max_landmarks: usize) -> Self {
        let n = graph.nodes.len();
        if n == 0 {
            return Self {
                landmark_nodes: Vec::new(),
                dist_from: Vec::new(),
                dist_to: Vec::new(),
            };
        }

        // Farthest-node greedy landmark selection starting from node 0.
        let k_target = max_landmarks.clamp(1, 8).min(n);
        let mut landmarks = vec![0u32];
        let mut min_dist_to_set = dijkstra_nodes(graph, 0, true);

        for _ in 1..k_target {
            let mut farthest_node = 0u32;
            let mut farthest_val = -1.0f64;
            for (nid, &d) in min_dist_to_set.iter().enumerate() {
                if d.is_finite() && d > farthest_val {
                    farthest_val = d;
                    farthest_node = nid as u32;
                }
            }
            if landmarks.contains(&farthest_node) {
                break;
            }
            landmarks.push(farthest_node);
            let d_new = dijkstra_nodes(graph, farthest_node, true);
            for (slot, &dv) in min_dist_to_set.iter_mut().zip(d_new.iter()) {
                if dv < *slot {
                    *slot = dv;
                }
            }
        }

        let mut dist_from = Vec::with_capacity(landmarks.len());
        let mut dist_to = Vec::with_capacity(landmarks.len());
        for &lm in &landmarks {
            dist_from.push(dijkstra_nodes(graph, lm, true));
            dist_to.push(dijkstra_nodes(graph, lm, false));
        }

        Self {
            landmark_nodes: landmarks,
            dist_from,
            dist_to,
        }
    }

    /// Admissible lower bound in seconds from `u` to `target` via triangle inequality.
    pub fn lower_bound_sec(&self, u: u32, target: u32) -> f64 {
        let ui = u as usize;
        let ti = target as usize;
        let mut best = 0.0f64;
        for k in 0..self.landmark_nodes.len() {
            let df_t = self.dist_from[k].get(ti).copied().unwrap_or(f64::INFINITY);
            let df_u = self.dist_from[k].get(ui).copied().unwrap_or(f64::INFINITY);
            if df_t.is_finite() && df_u.is_finite() {
                best = best.max(df_t - df_u);
            }
            let dt_u = self.dist_to[k].get(ui).copied().unwrap_or(f64::INFINITY);
            let dt_t = self.dist_to[k].get(ti).copied().unwrap_or(f64::INFINITY);
            if dt_u.is_finite() && dt_t.is_finite() {
                best = best.max(dt_u - dt_t);
            }
        }
        best.max(0.0)
    }
}

fn dijkstra_nodes(graph: &RoadGraph, start: u32, forward: bool) -> Vec<f64> {
    let n = graph.nodes.len();
    let mut dist = vec![f64::INFINITY; n];
    dist[start as usize] = 0.0;
    let mut pq = BinaryHeap::new();
    pq.push(NodeDist {
        cost: 0.0,
        node: start,
    });

    while let Some(NodeDist { cost, node }) = pq.pop() {
        if cost > dist[node as usize] + 1e-9 {
            continue;
        }
        let adj = if forward {
            &graph.outgoing_edges[node as usize]
        } else {
            &graph.incoming_edges[node as usize]
        };
        for &eid in adj {
            let e = &graph.edges[eid as usize];
            let next_node = if forward { e.to_node } else { e.from_node };
            let next_cost = cost + e.free_flow_sec;
            if next_cost < dist[next_node as usize] {
                dist[next_node as usize] = next_cost;
                pq.push(NodeDist {
                    cost: next_cost,
                    node: next_node,
                });
            }
        }
    }
    dist
}
