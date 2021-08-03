use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use df_core::{DfResult, EngineConfig, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_uncertainty::{ArrivalDistribution, ScenarioEnsemble};

use crate::router::search_routes;
use crate::state::{compute_utility_score, evaluate_edge_traversal, is_turn_arc_legal};

/// Result of comparing the edge-expanded search engine against an exhaustive brute-force oracle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleComparison {
    pub origin_node: u32,
    pub dest_node: u32,
    pub oracle_feasible_paths: usize,
    pub oracle_pareto_count: usize,
    pub oracle_best_score: f64,
    pub oracle_best_edge_ids: Vec<u32>,
    pub search_found_route: bool,
    pub search_best_score: Option<f64>,
    pub search_best_edge_ids: Option<Vec<u32>>,
    pub optimum_gap_score: f64,
    pub exact_match: bool,
}

#[derive(Debug, Clone)]
struct OraclePathEval {
    edge_ids: Vec<u32>,
    mean_sec: f64,
    p90_sec: f64,
    toll_cents: u32,
    energy_wh: f64,
    wait_sec: u64,
    score: f64,
}

/// Independent categorical exhaustive & multi-objective brute-force oracle for small graphs.
/// Enumerates all acyclic lawful directed-edge walks up to `max_hops`, checking turn restrictions,
/// signed access, time windows, non-FIFO waiting policies, and ordered tolls.
#[allow(clippy::too_many_arguments)]
pub fn run_exhaustive_oracle_check(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    origin_node: u32,
    dest_node: u32,
    constraints: &TravelConstraints,
    config: &EngineConfig,
    max_hops: usize,
) -> DfResult<OracleComparison> {
    constraints.validate()?;
    let budget_sec = constraints
        .desired_arrival_epoch
        .map(|d| (d - constraints.departure_epoch) as f64);

    let mut feasible: Vec<OraclePathEval> = Vec::new();
    let mut visited_edges = vec![false; graph.edges.len()];
    let mut current_edges = Vec::new();

    #[allow(clippy::too_many_arguments)]
    fn dfs(
        graph: &RoadGraph,
        overlays: &OverlayRevision,
        ensemble: &ScenarioEnsemble,
        constraints: &TravelConstraints,
        config: &EngineConfig,
        budget_sec: Option<f64>,
        dest_node: u32,
        max_hops: usize,
        cur_edge_id: u32,
        cur_scenarios: &[f64],
        cur_mean_sec: f64,
        cur_toll: u32,
        cur_energy: f64,
        cur_wait: u64,
        visited_edges: &mut [bool],
        current_edges: &mut Vec<u32>,
        feasible: &mut Vec<OraclePathEval>,
    ) {
        let cur_edge = &graph.edges[cur_edge_id as usize];
        if cur_edge.to_node == dest_node {
            let dist = ArrivalDistribution::from_samples(cur_scenarios, budget_sec);
            if let Some(max_p) = constraints.max_missed_arrival_prob
                && dist.missed_arrival_prob > max_p + 1e-6
            {
                return;
            }
            let score = compute_utility_score(&dist, cur_toll, cur_energy, constraints);
            feasible.push(OraclePathEval {
                edge_ids: current_edges.clone(),
                mean_sec: dist.mean_sec,
                p90_sec: dist.p90_sec,
                toll_cents: cur_toll,
                energy_wh: cur_energy,
                wait_sec: cur_wait,
                score,
            });
            return;
        }
        if current_edges.len() >= max_hops {
            return;
        }

        let arrival_epoch = constraints.departure_epoch + cur_mean_sec.round() as i64;
        for &arc_id in &graph.outgoing_turns[cur_edge_id as usize] {
            let arc = &graph.turn_arcs[arc_id as usize];
            if visited_edges[arc.to_edge as usize] {
                continue;
            }
            if !is_turn_arc_legal(arc, graph, constraints, arrival_epoch) {
                continue;
            }
            let next_edge = &graph.edges[arc.to_edge as usize];
            let Some(step) = evaluate_edge_traversal(
                graph,
                overlays,
                ensemble,
                next_edge,
                arc.base_turn_cost_sec,
                arrival_epoch,
                constraints,
                config.max_wait_budget_sec,
            ) else {
                continue;
            };
            let next_toll = cur_toll
                .saturating_add(step.toll_item.as_ref().map(|t| t.amount_cents).unwrap_or(0));
            if let Some(cap) = constraints.max_toll_cents
                && next_toll > cap
            {
                continue;
            }
            let next_wait = cur_wait.saturating_add(step.wait_sec);
            if next_wait > config.max_wait_budget_sec {
                continue;
            }
            let mut next_scenarios = Vec::with_capacity(cur_scenarios.len());
            for (a, b) in cur_scenarios.iter().zip(step.scenario_durations_sec.iter()) {
                next_scenarios.push(a + b);
            }
            let next_mean = cur_mean_sec + step.mean_duration_sec;

            visited_edges[arc.to_edge as usize] = true;
            current_edges.push(arc.to_edge);
            dfs(
                graph,
                overlays,
                ensemble,
                constraints,
                config,
                budget_sec,
                dest_node,
                max_hops,
                arc.to_edge,
                &next_scenarios,
                next_mean,
                next_toll,
                cur_energy + step.energy_wh,
                next_wait,
                visited_edges,
                current_edges,
                feasible,
            );
            current_edges.pop();
            visited_edges[arc.to_edge as usize] = false;
        }
    }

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
        visited_edges[eid as usize] = true;
        current_edges.push(eid);
        dfs(
            graph,
            overlays,
            ensemble,
            constraints,
            config,
            budget_sec,
            dest_node,
            max_hops,
            eid,
            &step.scenario_durations_sec,
            step.mean_duration_sec,
            toll,
            step.energy_wh,
            step.wait_sec,
            &mut visited_edges,
            &mut current_edges,
            &mut feasible,
        );
        current_edges.pop();
        visited_edges[eid as usize] = false;
    }

    feasible.sort_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(Ordering::Equal));

    // Compute exact multi-objective Pareto frontier count across (mean, p90, toll, energy, wait).
    let mut pareto_count = 0usize;
    for (i, cand) in feasible.iter().enumerate() {
        let dominated = feasible.iter().enumerate().any(|(j, other)| {
            i != j
                && other.mean_sec <= cand.mean_sec
                && other.p90_sec <= cand.p90_sec
                && other.toll_cents <= cand.toll_cents
                && other.energy_wh <= cand.energy_wh
                && other.wait_sec <= cand.wait_sec
                && (other.mean_sec < cand.mean_sec
                    || other.p90_sec < cand.p90_sec
                    || other.toll_cents < cand.toll_cents
                    || other.energy_wh < cand.energy_wh
                    || other.wait_sec < cand.wait_sec)
        });
        if !dominated {
            pareto_count += 1;
        }
    }

    let search_res = search_routes(
        graph,
        overlays,
        ensemble,
        origin_node,
        dest_node,
        constraints,
        config,
    );

    match (feasible.first(), search_res) {
        (Some(best_oracle), Ok(plan)) => {
            let best_search = &plan.alternatives[0];
            let gap = (best_search.utility_score - best_oracle.score).max(0.0);
            Ok(OracleComparison {
                origin_node,
                dest_node,
                oracle_feasible_paths: feasible.len(),
                oracle_pareto_count: pareto_count,
                oracle_best_score: best_oracle.score,
                oracle_best_edge_ids: best_oracle.edge_ids.clone(),
                search_found_route: true,
                search_best_score: Some(best_search.utility_score),
                search_best_edge_ids: Some(best_search.edge_ids.clone()),
                optimum_gap_score: gap,
                exact_match: gap <= 1e-3,
            })
        }
        (None, Err(_)) => Ok(OracleComparison {
            origin_node,
            dest_node,
            oracle_feasible_paths: 0,
            oracle_pareto_count: 0,
            oracle_best_score: 0.0,
            oracle_best_edge_ids: Vec::new(),
            search_found_route: false,
            search_best_score: None,
            search_best_edge_ids: None,
            optimum_gap_score: 0.0,
            exact_match: true,
        }),
        (Some(best_oracle), Err(_)) => Ok(OracleComparison {
            origin_node,
            dest_node,
            oracle_feasible_paths: feasible.len(),
            oracle_pareto_count: pareto_count,
            oracle_best_score: best_oracle.score,
            oracle_best_edge_ids: best_oracle.edge_ids.clone(),
            search_found_route: false,
            search_best_score: None,
            search_best_edge_ids: None,
            optimum_gap_score: f64::INFINITY,
            exact_match: false,
        }),
        (None, Ok(plan)) => Ok(OracleComparison {
            origin_node,
            dest_node,
            oracle_feasible_paths: 0,
            oracle_pareto_count: 0,
            oracle_best_score: 0.0,
            oracle_best_edge_ids: Vec::new(),
            search_found_route: true,
            search_best_score: Some(plan.alternatives[0].utility_score),
            search_best_edge_ids: Some(plan.alternatives[0].edge_ids.clone()),
            optimum_gap_score: f64::INFINITY,
            exact_match: false,
        }),
    }
}
