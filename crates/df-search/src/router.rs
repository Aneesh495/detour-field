use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use df_core::{
    DfError, DfResult, EngineConfig, EpochSec, ErrorCode, LatLon, TravelConstraints,
    canonical_sha256,
};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_uncertainty::{ArrivalDistribution, ScenarioEnsemble, point_estimate_edge_sec};

use crate::explain::attach_route_explanations;
use crate::state::{
    RouteAlternative, RouteIncidentNote, TollChargeItem, WaitingStop, compute_utility_score,
    evaluate_edge_traversal, is_turn_arc_legal,
};

#[derive(Debug, Clone)]
struct SearchLabel {
    edge_id: u32,
    scenario_durations: Vec<f64>,
    mean_sec: f64,
    p90_sec: f64,
    toll_cents: u32,
    energy_wh: f64,
    wait_sec: u64,
    score: f64,
    parent_label_idx: Option<usize>,
    waiting_stop: Option<WaitingStop>,
    toll_item: Option<TollChargeItem>,
    incident_note: Option<RouteIncidentNote>,
}

#[derive(Debug, Clone)]
struct HeapItem {
    score_est: f64,
    label_idx: usize,
}

impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.score_est == other.score_est && self.label_idx == other.label_idx
    }
}
impl Eq for HeapItem {}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .score_est
            .partial_cmp(&self.score_est)
            .unwrap_or(Ordering::Equal)
            .then_with(|| self.label_idx.cmp(&other.label_idx))
    }
}

/// Complete response from a route planning query.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutePlanResult {
    pub graph_revision_sha256: String,
    pub overlay_revision_sha256: String,
    pub origin_node: u32,
    pub dest_node: u32,
    pub departure_epoch: EpochSec,
    pub alternatives: Vec<RouteAlternative>,
    pub point_estimate_baseline: Option<RouteAlternative>,
    pub toll_only_baseline: Option<RouteAlternative>,
    pub expansions_used: usize,
}

/// Executes time-dependent edge-expanded multi-label search from `origin_node` to `dest_node`.
pub fn search_routes(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    origin_node: u32,
    dest_node: u32,
    constraints: &TravelConstraints,
    config: &EngineConfig,
) -> DfResult<RoutePlanResult> {
    constraints.validate()?;
    config.validate()?;

    if origin_node as usize >= graph.nodes.len() || dest_node as usize >= graph.nodes.len() {
        return Err(DfError::invalid_input(
            "origin_node or dest_node out of bounds",
        ));
    }
    if origin_node == dest_node {
        return Err(DfError::invalid_input(
            "origin_node and dest_node must be distinct",
        ));
    }

    let budget_sec = constraints
        .desired_arrival_epoch
        .map(|d| (d - constraints.departure_epoch) as f64);
    let dest_pos = graph.nodes[dest_node as usize].pos;
    let max_speed_mps = 33.5;

    let mut all_labels: Vec<SearchLabel> = Vec::new();
    let mut edge_labels: Vec<Vec<usize>> = vec![Vec::new(); graph.edges.len()];
    let mut goal_label_indices: Vec<usize> = Vec::new();
    let mut heap: BinaryHeap<HeapItem> = BinaryHeap::new();

    // Seed outgoing edges from origin_node.
    for &eid in &graph.outgoing_edges[origin_node as usize] {
        let edge = &graph.edges[eid as usize];
        let Some(eval) = evaluate_edge_traversal(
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
        let toll_cents = eval.toll_item.as_ref().map(|t| t.amount_cents).unwrap_or(0);
        if let Some(cap) = constraints.max_toll_cents
            && toll_cents > cap
        {
            continue;
        }
        let dist = ArrivalDistribution::from_samples(&eval.scenario_durations_sec, budget_sec);
        let score = compute_utility_score(&dist, toll_cents, eval.energy_wh, constraints);
        let wait_stop = eval.wait_reason.map(|reason| WaitingStop {
            node_id: edge.from_node,
            edge_id: edge.id,
            edge_name: edge.name.clone(),
            wait_sec: eval.wait_sec,
            reason,
        });
        let lbl_idx = all_labels.len();
        all_labels.push(SearchLabel {
            edge_id: eid,
            scenario_durations: eval.scenario_durations_sec,
            mean_sec: dist.mean_sec,
            p90_sec: dist.p90_sec,
            toll_cents,
            energy_wh: eval.energy_wh,
            wait_sec: eval.wait_sec,
            score,
            parent_label_idx: None,
            waiting_stop: wait_stop,
            toll_item: eval.toll_item,
            incident_note: eval.incident_note,
        });
        edge_labels[eid as usize].push(lbl_idx);
        if edge.to_node == dest_node {
            goal_label_indices.push(lbl_idx);
        } else {
            let h = (graph.nodes[edge.to_node as usize]
                .pos
                .haversine_meters(dest_pos)
                / max_speed_mps)
                * constraints.time_weight;
            heap.push(HeapItem {
                score_est: score + h,
                label_idx: lbl_idx,
            });
        }
    }

    let mut expansions = 0usize;
    let max_labels_per_edge = config.max_labels_per_state;

    while let Some(HeapItem { label_idx, .. }) = heap.pop() {
        if expansions >= config.max_search_expansions {
            break;
        }
        expansions += 1;

        let cur = all_labels[label_idx].clone();
        let cur_edge = &graph.edges[cur.edge_id as usize];
        if cur_edge.to_node == dest_node {
            continue;
        }

        // Prevent cycles by scanning ancestor edges of this label.
        let arrival_epoch = constraints.departure_epoch + cur.mean_sec.round() as i64;
        for &arc_id in &graph.outgoing_turns[cur.edge_id as usize] {
            let arc = &graph.turn_arcs[arc_id as usize];
            if !is_turn_arc_legal(arc, graph, constraints, arrival_epoch) {
                continue;
            }
            if label_contains_edge(&all_labels, label_idx, arc.to_edge) {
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

            let next_toll = cur
                .toll_cents
                .saturating_add(step.toll_item.as_ref().map(|t| t.amount_cents).unwrap_or(0));
            if let Some(cap) = constraints.max_toll_cents
                && next_toll > cap
            {
                continue;
            }

            let next_wait = cur.wait_sec.saturating_add(step.wait_sec);
            if next_wait > config.max_wait_budget_sec {
                continue;
            }

            let mut next_scenarios = Vec::with_capacity(cur.scenario_durations.len());
            for (a, b) in cur
                .scenario_durations
                .iter()
                .zip(step.scenario_durations_sec.iter())
            {
                next_scenarios.push(a + b);
            }
            let dist = ArrivalDistribution::from_samples(&next_scenarios, budget_sec);
            if let Some(max_p) = constraints.max_missed_arrival_prob
                && dist.missed_arrival_prob > max_p + 1e-6
                && next_edge.to_node == dest_node
            {
                continue;
            }

            let next_energy = cur.energy_wh + step.energy_wh;
            let next_score = compute_utility_score(&dist, next_toll, next_energy, constraints);

            // Pareto dominance check on `next_edge`.
            let existing = &edge_labels[arc.to_edge as usize];
            let dominated = existing.iter().any(|&ex_idx| {
                let ex = &all_labels[ex_idx];
                ex.mean_sec <= dist.mean_sec + 1.0
                    && ex.p90_sec <= dist.p90_sec + 1.0
                    && ex.toll_cents <= next_toll
                    && ex.energy_wh <= next_energy + 5.0
                    && ex.wait_sec <= next_wait
            });
            if dominated {
                continue;
            }
            if existing.len() >= max_labels_per_edge {
                let worst_score = existing
                    .iter()
                    .map(|&i| all_labels[i].score)
                    .fold(f64::NEG_INFINITY, f64::max);
                if next_score >= worst_score {
                    continue;
                }
            }

            let wait_stop = step.wait_reason.map(|reason| WaitingStop {
                node_id: next_edge.from_node,
                edge_id: next_edge.id,
                edge_name: next_edge.name.clone(),
                wait_sec: step.wait_sec,
                reason,
            });
            let new_idx = all_labels.len();
            all_labels.push(SearchLabel {
                edge_id: arc.to_edge,
                scenario_durations: next_scenarios,
                mean_sec: dist.mean_sec,
                p90_sec: dist.p90_sec,
                toll_cents: next_toll,
                energy_wh: next_energy,
                wait_sec: next_wait,
                score: next_score,
                parent_label_idx: Some(label_idx),
                waiting_stop: wait_stop,
                toll_item: step.toll_item,
                incident_note: step.incident_note,
            });
            edge_labels[arc.to_edge as usize].push(new_idx);
            if next_edge.to_node == dest_node {
                goal_label_indices.push(new_idx);
            } else {
                let h = (graph.nodes[next_edge.to_node as usize]
                    .pos
                    .haversine_meters(dest_pos)
                    / max_speed_mps)
                    * constraints.time_weight;
                heap.push(HeapItem {
                    score_est: next_score + h,
                    label_idx: new_idx,
                });
            }
        }
    }

    if goal_label_indices.is_empty() {
        return Err(DfError::new(
            ErrorCode::NoLegalRoute,
            format!(
                "no lawful route from node {origin_node} to node {dest_node} under active closures, turn restrictions, and vehicle/toll limits",
            ),
        )
        .with_hint("Relax toll cap, adjust vehicle restrictions, or inspect active closures."));
    }

    // Reconstruct candidate routes and select diverse alternatives (Recommended, Low-Toll, Energy-Optimal, Backup).
    let mut candidates: Vec<RouteAlternative> = goal_label_indices
        .into_iter()
        .map(|idx| reconstruct_route(graph, &all_labels, idx, budget_sec, constraints))
        .collect::<DfResult<Vec<_>>>()?;

    candidates.sort_by(|a, b| {
        a.utility_score
            .partial_cmp(&b.utility_score)
            .unwrap_or(Ordering::Equal)
    });

    let mut alternatives = select_diverse_alternatives(candidates);
    attach_route_explanations(&mut alternatives, constraints);

    // Compute fair baselines on identical `known_at` inputs.
    let point_estimate_baseline = compute_single_objective_baseline(
        graph,
        overlays,
        ensemble,
        origin_node,
        dest_node,
        constraints,
        config,
        false,
    )?;
    let toll_only_baseline = compute_single_objective_baseline(
        graph,
        overlays,
        ensemble,
        origin_node,
        dest_node,
        constraints,
        config,
        true,
    )?;

    Ok(RoutePlanResult {
        graph_revision_sha256: graph.graph_revision_sha256.clone(),
        overlay_revision_sha256: overlays.overlay_revision_sha256.clone(),
        origin_node,
        dest_node,
        departure_epoch: constraints.departure_epoch,
        alternatives,
        point_estimate_baseline,
        toll_only_baseline,
        expansions_used: expansions,
    })
}

fn label_contains_edge(labels: &[SearchLabel], mut idx: usize, target_edge: u32) -> bool {
    loop {
        if labels[idx].edge_id == target_edge {
            return true;
        }
        match labels[idx].parent_label_idx {
            Some(p) => idx = p,
            None => return false,
        }
    }
}

fn reconstruct_route(
    graph: &RoadGraph,
    labels: &[SearchLabel],
    goal_idx: usize,
    budget_sec: Option<f64>,
    constraints: &TravelConstraints,
) -> DfResult<RouteAlternative> {
    let mut chain = Vec::new();
    let mut cursor = Some(goal_idx);
    while let Some(i) = cursor {
        chain.push(&labels[i]);
        cursor = labels[i].parent_label_idx;
    }
    chain.reverse();

    let mut edge_ids = Vec::with_capacity(chain.len());
    let mut node_ids = Vec::new();
    let mut polyline: Vec<LatLon> = Vec::new();
    let mut toll_breakdown = Vec::new();
    let mut waiting_stops = Vec::new();
    let mut incidents = Vec::new();
    let mut road_summary = Vec::new();
    let mut distance_m = 0.0;

    for (pos_i, lbl) in chain.iter().enumerate() {
        let edge = &graph.edges[lbl.edge_id as usize];
        edge_ids.push(edge.id);
        if pos_i == 0 {
            node_ids.push(edge.from_node);
            polyline.extend_from_slice(&edge.geometry);
        } else if edge.geometry.len() > 1 {
            polyline.extend_from_slice(&edge.geometry[1..]);
        }
        node_ids.push(edge.to_node);
        distance_m += edge.length_m;
        if road_summary
            .last()
            .map(|s: &String| s != &edge.name)
            .unwrap_or(true)
        {
            road_summary.push(edge.name.clone());
        }
        if let Some(ref ti) = lbl.toll_item {
            toll_breakdown.push(ti.clone());
        }
        if let Some(ref ws) = lbl.waiting_stop {
            waiting_stops.push(ws.clone());
        }
        if let Some(ref inc) = lbl.incident_note {
            incidents.push(inc.clone());
        }
    }

    let last = chain.last().unwrap();
    let distribution = ArrivalDistribution::from_samples(&last.scenario_durations, budget_sec);
    let utility_score =
        compute_utility_score(&distribution, last.toll_cents, last.energy_wh, constraints);
    let route_id = canonical_sha256(&edge_ids)?.chars().take(12).collect();

    Ok(RouteAlternative {
        route_id,
        label: "Candidate".to_string(),
        edge_ids,
        node_ids,
        polyline,
        distance_m,
        distribution,
        total_toll_cents: last.toll_cents,
        toll_breakdown,
        total_energy_wh: last.energy_wh,
        total_wait_sec: last.wait_sec,
        waiting_stops,
        incidents,
        utility_score,
        road_summary,
        explanation: String::new(),
    })
}

fn select_diverse_alternatives(candidates: Vec<RouteAlternative>) -> Vec<RouteAlternative> {
    let mut selected: Vec<RouteAlternative> = Vec::new();
    for mut cand in candidates {
        // Avoid exact duplicate edge sets or >85% edge overlap with already chosen route.
        let overlaps_existing = selected.iter().any(|s| {
            if s.edge_ids == cand.edge_ids {
                return true;
            }
            let common = cand
                .edge_ids
                .iter()
                .filter(|eid| s.edge_ids.contains(eid))
                .count();
            let denom = cand.edge_ids.len().max(s.edge_ids.len()).max(1);
            (common as f64 / denom as f64) > 0.85 && s.total_toll_cents == cand.total_toll_cents
        });
        if overlaps_existing {
            continue;
        }
        let idx = selected.len();
        cand.label = match idx {
            0 => "Recommended (Risk-Aware)".to_string(),
            1 => {
                if cand.total_toll_cents < selected[0].total_toll_cents {
                    "Toll-Saving Alternative".to_string()
                } else {
                    "Fast Alternative".to_string()
                }
            }
            2 => "Energy-Conscious Alternative".to_string(),
            _ => format!("Alternative {}", idx + 1),
        };
        selected.push(cand);
        if selected.len() >= 4 {
            break;
        }
    }
    selected
}

/// Evaluates a simple point-estimate or toll-only baseline router on the exact same legal graph
/// and `known_at` overlay revision, without uncertainty risk weighting.
#[allow(clippy::too_many_arguments)]
fn compute_single_objective_baseline(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    origin_node: u32,
    dest_node: u32,
    constraints: &TravelConstraints,
    config: &EngineConfig,
    toll_avoid_only: bool,
) -> DfResult<Option<RouteAlternative>> {
    let mut base_constraints = constraints.clone();
    if toll_avoid_only {
        base_constraints.max_toll_cents = Some(0);
        base_constraints.risk_weight = 0.0;
        base_constraints.energy_weight = 0.0;
        base_constraints.time_weight = 1.0;
    } else {
        base_constraints.risk_weight = 0.0;
        base_constraints.toll_weight = 0.1;
        base_constraints.energy_weight = 0.0;
        base_constraints.time_weight = 1.0;
    }

    // Use point-estimate shortest path using Dijkstra over edge-expanded graph.
    let mut dist_arr = vec![f64::INFINITY; graph.edges.len()];
    let mut parent: Vec<Option<u32>> = vec![None; graph.edges.len()];
    let mut pq: BinaryHeap<HeapItem> = BinaryHeap::new();
    let mut best_goal_edge: Option<u32> = None;
    let mut best_goal_cost = f64::INFINITY;

    for &eid in &graph.outgoing_edges[origin_node as usize] {
        let edge = &graph.edges[eid as usize];
        if !edge
            .access
            .supports_vehicle(&base_constraints.vehicle, base_constraints.avoid_unpaved)
        {
            continue;
        }
        if base_constraints.avoid_ferries && edge.class == df_osm::RoadClass::Ferry {
            continue;
        }
        let Some(pt_sec) =
            point_estimate_edge_sec(graph, overlays, eid, constraints.departure_epoch)
        else {
            continue;
        };
        let toll = edge
            .toll_facility_id
            .as_deref()
            .and_then(|f| graph.toll_schedule_for(f))
            .map(|s| s.compute_toll_cents(constraints.departure_epoch, &base_constraints.vehicle))
            .unwrap_or(0);
        if toll_avoid_only && toll > 0 {
            continue;
        }
        let cost = pt_sec
            + if toll_avoid_only {
                (toll as f64) * 100.0
            } else {
                0.0
            };
        dist_arr[eid as usize] = cost;
        if edge.to_node == dest_node && cost < best_goal_cost {
            best_goal_cost = cost;
            best_goal_edge = Some(eid);
        }
        pq.push(HeapItem {
            score_est: cost,
            label_idx: eid as usize,
        });
    }

    while let Some(HeapItem {
        score_est,
        label_idx,
    }) = pq.pop()
    {
        let eid = label_idx as u32;
        if score_est > dist_arr[eid as usize] + 1e-6 {
            continue;
        }
        let cur_edge = &graph.edges[eid as usize];
        if cur_edge.to_node == dest_node {
            continue;
        }
        let arr_epoch = constraints.departure_epoch + score_est.round() as i64;
        for &arc_id in &graph.outgoing_turns[eid as usize] {
            let arc = &graph.turn_arcs[arc_id as usize];
            if !is_turn_arc_legal(arc, graph, &base_constraints, arr_epoch) {
                continue;
            }
            let ne = &graph.edges[arc.to_edge as usize];
            if !ne
                .access
                .supports_vehicle(&base_constraints.vehicle, base_constraints.avoid_unpaved)
            {
                continue;
            }
            if base_constraints.avoid_ferries && ne.class == df_osm::RoadClass::Ferry {
                continue;
            }
            let Some(pt_sec) = point_estimate_edge_sec(graph, overlays, ne.id, arr_epoch) else {
                continue;
            };
            let toll = ne
                .toll_facility_id
                .as_deref()
                .and_then(|f| graph.toll_schedule_for(f))
                .map(|s| s.compute_toll_cents(arr_epoch, &base_constraints.vehicle))
                .unwrap_or(0);
            if toll_avoid_only && toll > 0 {
                continue;
            }
            let next_cost = score_est + arc.base_turn_cost_sec + pt_sec;
            if next_cost < dist_arr[ne.id as usize] {
                dist_arr[ne.id as usize] = next_cost;
                parent[ne.id as usize] = Some(eid);
                if ne.to_node == dest_node && next_cost < best_goal_cost {
                    best_goal_cost = next_cost;
                    best_goal_edge = Some(ne.id);
                }
                pq.push(HeapItem {
                    score_est: next_cost,
                    label_idx: ne.id as usize,
                });
            }
        }
    }

    let Some(goal_eid) = best_goal_edge else {
        return Ok(None);
    };

    // Reconstruct path and evaluate its true correlated scenario distribution!
    let mut rev_edges = Vec::new();
    let mut cur = Some(goal_eid);
    while let Some(e) = cur {
        rev_edges.push(e);
        cur = parent[e as usize];
        if rev_edges.len() > graph.edges.len() {
            return Ok(None);
        }
    }
    rev_edges.reverse();

    let s_count = ensemble.num_scenarios.max(1);
    let mut total_scenarios = vec![0.0; s_count];
    let mut total_toll = 0u32;
    let mut total_energy = 0.0;
    let mut total_wait = 0u64;
    let mut distance_m = 0.0;
    let mut toll_breakdown = Vec::new();
    let mut waiting_stops = Vec::new();
    let mut incidents = Vec::new();
    let mut polyline = Vec::new();
    let mut node_ids = Vec::new();
    let mut road_summary = Vec::new();
    let mut running_epoch = constraints.departure_epoch;

    for (idx, &eid) in rev_edges.iter().enumerate() {
        let edge = &graph.edges[eid as usize];
        let turn_cost = if idx == 0 {
            0.0
        } else {
            let prev_e = rev_edges[idx - 1];
            graph.outgoing_turns[prev_e as usize]
                .iter()
                .map(|&tid| &graph.turn_arcs[tid as usize])
                .find(|a| a.to_edge == eid)
                .map(|a| a.base_turn_cost_sec)
                .unwrap_or(0.0)
        };
        let Some(step) = evaluate_edge_traversal(
            graph,
            overlays,
            ensemble,
            edge,
            turn_cost,
            running_epoch,
            constraints,
            config.max_wait_budget_sec,
        ) else {
            return Ok(None);
        };
        for (acc, s_val) in total_scenarios
            .iter_mut()
            .zip(step.scenario_durations_sec.iter())
        {
            *acc += s_val;
        }
        running_epoch += step.mean_duration_sec.round() as i64;
        if let Some(ti) = step.toll_item {
            total_toll = total_toll.saturating_add(ti.amount_cents);
            toll_breakdown.push(ti);
        }
        if let Some(reason) = step.wait_reason {
            waiting_stops.push(WaitingStop {
                node_id: edge.from_node,
                edge_id: edge.id,
                edge_name: edge.name.clone(),
                wait_sec: step.wait_sec,
                reason,
            });
        }
        if let Some(inc) = step.incident_note {
            incidents.push(inc);
        }
        total_energy += step.energy_wh;
        total_wait += step.wait_sec;
        distance_m += edge.length_m;
        if idx == 0 {
            node_ids.push(edge.from_node);
            polyline.extend_from_slice(&edge.geometry);
        } else if edge.geometry.len() > 1 {
            polyline.extend_from_slice(&edge.geometry[1..]);
        }
        node_ids.push(edge.to_node);
        if road_summary
            .last()
            .map(|s: &String| s != &edge.name)
            .unwrap_or(true)
        {
            road_summary.push(edge.name.clone());
        }
    }

    let budget_sec = constraints
        .desired_arrival_epoch
        .map(|d| (d - constraints.departure_epoch) as f64);
    let dist = ArrivalDistribution::from_samples(&total_scenarios, budget_sec);
    let utility_score = compute_utility_score(&dist, total_toll, total_energy, constraints);
    let route_id = canonical_sha256(&rev_edges)?.chars().take(12).collect();

    Ok(Some(RouteAlternative {
        route_id,
        label: if toll_avoid_only {
            "Baseline: Toll-Only Avoidance".to_string()
        } else {
            "Baseline: Point-Estimate Time-Dependent".to_string()
        },
        edge_ids: rev_edges,
        node_ids,
        polyline,
        distance_m,
        distribution: dist,
        total_toll_cents: total_toll,
        toll_breakdown,
        total_energy_wh: total_energy,
        total_wait_sec: total_wait,
        waiting_stops,
        incidents,
        utility_score,
        road_summary,
        explanation: "Single-objective baseline without correlated arrival-risk weighting."
            .to_string(),
    }))
}
