use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, LatLon, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;

/// Candidate rendezvous hub reachable from two independent origin travelers under travel budgets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeetingZoneHub {
    pub node_id: u32,
    pub position: LatLon,
    pub travel_a_sec: f64,
    pub travel_b_sec: f64,
    pub max_wait_imbalance_sec: f64,
    pub combined_time_sec: f64,
    pub safe_waiting_allowed: bool,
}

/// Complete dual-origin rendezvous isochrone intersection report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RendezvousIsochroneReport {
    pub origin_a: u32,
    pub origin_b: u32,
    pub budget_per_traveler_sec: f64,
    pub hubs_found: usize,
    pub optimal_hub: Option<MeetingZoneHub>,
    pub hubs: Vec<MeetingZoneHub>,
}

#[derive(Clone, Copy)]
struct DjNode {
    node: u32,
    cost_sec: f64,
}

impl PartialEq for DjNode {
    fn eq(&self, other: &Self) -> bool {
        self.cost_sec == other.cost_sec && self.node == other.node
    }
}
impl Eq for DjNode {}
impl PartialOrd for DjNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for DjNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other.cost_sec.total_cmp(&self.cost_sec)
    }
}

fn single_source_reach_sec(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    start: u32,
    budget_sec: f64,
    constraints: &TravelConstraints,
) -> Vec<f64> {
    let n = graph.nodes.len();
    let mut dist = vec![f64::INFINITY; n];
    let mut pq = BinaryHeap::new();
    dist[start as usize] = 0.0;
    pq.push(DjNode {
        node: start,
        cost_sec: 0.0,
    });

    while let Some(cur) = pq.pop() {
        if cur.cost_sec > dist[cur.node as usize] + 1e-9 || cur.cost_sec > budget_sec {
            continue;
        }
        let eval_epoch = constraints.departure_epoch + cur.cost_sec.round() as i64;
        for &eid in &graph.outgoing_edges[cur.node as usize] {
            let e = &graph.edges[eid as usize];
            if !e
                .access
                .supports_vehicle(&constraints.vehicle, constraints.avoid_unpaved)
            {
                continue;
            }
            if constraints.avoid_ferries && e.ferry_route_id.is_some() {
                continue;
            }
            let closed = overlays.active_overlays.iter().any(|ov| {
                ov.edge_id == eid
                    && ov.effect.is_closed
                    && eval_epoch >= ov.start_epoch
                    && eval_epoch <= ov.valid_until_epoch
            });
            if closed {
                continue;
            }
            let speed_mult = overlays
                .active_overlays
                .iter()
                .filter(|ov| {
                    ov.edge_id == eid
                        && eval_epoch >= ov.start_epoch
                        && eval_epoch <= ov.valid_until_epoch
                })
                .fold(1.0_f64, |acc, ov| acc.min(ov.effect.speed_multiplier));
            let extra: f64 = overlays
                .active_overlays
                .iter()
                .filter(|ov| {
                    ov.edge_id == eid
                        && eval_epoch >= ov.start_epoch
                        && eval_epoch <= ov.valid_until_epoch
                })
                .map(|ov| ov.effect.extra_delay_mean_sec)
                .sum();
            let step = e.free_flow_sec / speed_mult.clamp(0.1, 1.0) + extra;
            let cand = cur.cost_sec + step;
            let v = e.to_node as usize;
            if cand <= budget_sec && cand + 1e-9 < dist[v] {
                dist[v] = cand;
                pq.push(DjNode {
                    node: v as u32,
                    cost_sec: cand,
                });
            }
        }
    }
    dist
}

/// Evaluates mutual reachability hubs within `budget_per_traveler_sec` for two origins
/// (`origin_a`, `origin_b`), minimizing combined arrival time plus wait imbalance.
pub fn compute_rendezvous_isochrone(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    origin_a: u32,
    origin_b: u32,
    budget_per_traveler_sec: f64,
    constraints: &TravelConstraints,
) -> DfResult<RendezvousIsochroneReport> {
    if origin_a as usize >= graph.nodes.len() || origin_b as usize >= graph.nodes.len() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "rendezvous origin node out of bounds",
        ));
    }
    let budget = budget_per_traveler_sec.clamp(60.0, 14_400.0);
    let da = single_source_reach_sec(graph, overlays, origin_a, budget, constraints);
    let db = single_source_reach_sec(graph, overlays, origin_b, budget, constraints);

    let mut hubs = Vec::new();
    for node in &graph.nodes {
        let i = node.id as usize;
        if da[i].is_finite() && db[i].is_finite() {
            hubs.push(MeetingZoneHub {
                node_id: node.id,
                position: node.pos,
                travel_a_sec: da[i],
                travel_b_sec: db[i],
                max_wait_imbalance_sec: (da[i] - db[i]).abs(),
                combined_time_sec: da[i] + db[i],
                safe_waiting_allowed: node.safe_waiting_allowed,
            });
        }
    }

    hubs.sort_by(|a, b| {
        let sa = a.combined_time_sec + 0.5 * a.max_wait_imbalance_sec;
        let sb = b.combined_time_sec + 0.5 * b.max_wait_imbalance_sec;
        sa.total_cmp(&sb)
    });

    Ok(RendezvousIsochroneReport {
        origin_a,
        origin_b,
        budget_per_traveler_sec: budget,
        hubs_found: hubs.len(),
        optimal_hub: hubs.first().cloned(),
        hubs,
    })
}
