use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use df_core::{DfResult, EngineConfig, LatLon, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_uncertainty::ScenarioEnsemble;

use crate::state::{evaluate_edge_traversal, is_turn_arc_legal};

/// Reachable road edge annotated with P50 and P90 arrival seconds from origin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReachableEdgeContour {
    pub edge_id: u32,
    pub edge_name: String,
    pub p50_arrival_sec: f64,
    pub p90_arrival_sec: f64,
    pub toll_cents_to_reach: u32,
    pub band_index: u8,
    pub geometry: Vec<LatLon>,
}

/// Time-dependent isochrone reachability map bounded by `max_budget_sec`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsochroneResult {
    pub origin_node: u32,
    pub max_budget_sec: f64,
    pub band_step_sec: f64,
    pub reachable_edges: Vec<ReachableEdgeContour>,
}

#[derive(Clone, Copy)]
struct IsoState {
    p50_sec: f64,
    p90_sec: f64,
    edge_id: u32,
    toll_cents: u32,
}

impl PartialEq for IsoState {
    fn eq(&self, other: &Self) -> bool {
        self.p90_sec == other.p90_sec && self.edge_id == other.edge_id
    }
}
impl Eq for IsoState {}
impl PartialOrd for IsoState {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for IsoState {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .p90_sec
            .partial_cmp(&self.p90_sec)
            .unwrap_or(Ordering::Equal)
            .then_with(|| self.edge_id.cmp(&other.edge_id))
    }
}

/// Computes time-dependent legal isochrone contours from `origin_node` respecting turn restrictions,
/// closures, vehicle limits, and `max_toll_cents`.
#[allow(clippy::too_many_arguments)]
pub fn compute_time_dependent_isochrone(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    origin_node: u32,
    max_budget_sec: f64,
    band_step_sec: f64,
    constraints: &TravelConstraints,
    config: &EngineConfig,
) -> DfResult<IsochroneResult> {
    constraints.validate()?;
    let n_edges = graph.edges.len();
    let mut best_p90 = vec![f64::INFINITY; n_edges];
    let mut best_p50 = vec![f64::INFINITY; n_edges];
    let mut best_toll = vec![0u32; n_edges];
    let mut pq = BinaryHeap::new();

    for &eid in &graph.outgoing_edges[origin_node as usize] {
        let edge = &graph.edges[eid as usize];
        let Some(step) = evaluate_edge_traversal(
            graph,
            overlays,
            ensemble,
            edge,
            0.0,
            constraints.departure_epoch,
            constraints,
            config.max_wait_budget_sec,
        ) else {
            continue;
        };
        let toll = step.toll_item.as_ref().map(|t| t.amount_cents).unwrap_or(0);
        if let Some(cap) = constraints.max_toll_cents
            && toll > cap
        {
            continue;
        }
        let dist =
            df_uncertainty::ArrivalDistribution::from_samples(&step.scenario_durations_sec, None);
        if dist.p90_sec <= max_budget_sec {
            best_p90[eid as usize] = dist.p90_sec;
            best_p50[eid as usize] = dist.p50_sec;
            best_toll[eid as usize] = toll;
            pq.push(IsoState {
                p50_sec: dist.p50_sec,
                p90_sec: dist.p90_sec,
                edge_id: eid,
                toll_cents: toll,
            });
        }
    }

    while let Some(cur) = pq.pop() {
        if cur.p90_sec > best_p90[cur.edge_id as usize] + 1e-6 {
            continue;
        }
        let arr_epoch = constraints.departure_epoch + cur.p50_sec.round() as i64;
        for &arc_id in &graph.outgoing_turns[cur.edge_id as usize] {
            let arc = &graph.turn_arcs[arc_id as usize];
            if !is_turn_arc_legal(arc, graph, constraints, arr_epoch) {
                continue;
            }
            let next_edge = &graph.edges[arc.to_edge as usize];
            let Some(step) = evaluate_edge_traversal(
                graph,
                overlays,
                ensemble,
                next_edge,
                arc.base_turn_cost_sec,
                arr_epoch,
                constraints,
                config.max_wait_budget_sec,
            ) else {
                continue;
            };
            let next_toll = cur
                .toll_cents
                .saturating_add(step.toll_item.as_ref().map(|t| t.amount_cents).unwrap_or(0));
            if let Some(cap) = constraints.max_toll_cents
                && next_toll > cap
            {
                continue;
            }
            let step_dist = df_uncertainty::ArrivalDistribution::from_samples(
                &step.scenario_durations_sec,
                None,
            );
            let next_p50 = cur.p50_sec + step_dist.p50_sec;
            let next_p90 = cur.p90_sec + step_dist.p90_sec;
            if next_p90 <= max_budget_sec && next_p90 < best_p90[arc.to_edge as usize] {
                best_p90[arc.to_edge as usize] = next_p90;
                best_p50[arc.to_edge as usize] = next_p50;
                best_toll[arc.to_edge as usize] = next_toll;
                pq.push(IsoState {
                    p50_sec: next_p50,
                    p90_sec: next_p90,
                    edge_id: arc.to_edge,
                    toll_cents: next_toll,
                });
            }
        }
    }

    let step = band_step_sec.max(60.0);
    let mut reachable_edges = Vec::new();
    for (eid, &p90) in best_p90.iter().enumerate() {
        if p90.is_finite() {
            let edge = &graph.edges[eid];
            let band = (p90 / step).floor().min(10.0) as u8;
            reachable_edges.push(ReachableEdgeContour {
                edge_id: eid as u32,
                edge_name: edge.name.clone(),
                p50_arrival_sec: best_p50[eid],
                p90_arrival_sec: p90,
                toll_cents_to_reach: best_toll[eid],
                band_index: band,
                geometry: edge.geometry.clone(),
            });
        }
    }

    Ok(IsochroneResult {
        origin_node,
        max_budget_sec,
        band_step_sec: step,
        reachable_edges,
    })
}
