use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EngineConfig, EpochSec, LatLon, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::{OverlayRevision, RawOverlayInput};
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::{
    HysteresisController, RerouteDecision, RouteAlternative, is_route_still_legal, search_routes,
};
use df_uncertainty::ScenarioEnsemble;

/// Single causal step observed during trip replay.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayTick {
    pub tick_index: usize,
    pub epoch_sec: EpochSec,
    pub current_node: u32,
    pub position: LatLon,
    pub speed_mps: f64,
    pub active_overlay_count: usize,
    pub overlay_revision_sha256: String,
    pub decision: RerouteDecision,
    pub cumulative_elapsed_sec: f64,
    pub cumulative_toll_cents: u32,
}

/// Complete causal replay transcript comparing Detour Field against single-objective baselines
/// over the exact same `known_at` observation stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CausalReplayReport {
    pub trip_id: String,
    pub origin_node: u32,
    pub dest_node: u32,
    pub departure_epoch: EpochSec,
    pub desired_arrival_epoch: Option<EpochSec>,
    pub ticks: Vec<ReplayTick>,
    pub final_route_edges: Vec<u32>,
    pub realized_duration_sec: f64,
    pub predicted_p10_sec: f64,
    pub predicted_p50_sec: f64,
    pub predicted_p90_sec: f64,
    pub realized_within_p10_p90: bool,
    pub realized_toll_cents: u32,
    pub missed_deadline: bool,
    pub reroute_count: usize,
    pub mandatory_closure_reroutes: usize,
    pub point_baseline_duration_sec: Option<f64>,
    pub point_baseline_missed_deadline: Option<bool>,
    pub toll_only_duration_sec: Option<f64>,
    pub toll_only_toll_cents: Option<u32>,
}

/// Executes a deterministic causal trip replay from `origin_node` to `dest_node`.
/// At each decision step `t`, only overlay feeds with `known_at <= t` are visible.
#[allow(clippy::too_many_arguments)]
pub fn run_causal_trip_replay(
    trip_id: impl Into<String>,
    graph: &RoadGraph,
    all_overlays: &[RawOverlayInput],
    origin_node: u32,
    dest_node: u32,
    constraints: &TravelConstraints,
    config: &EngineConfig,
    ground_truth_scenario_idx: usize,
    audit: &mut PolicyAuditLog,
) -> DfResult<CausalReplayReport> {
    let trip_id = trip_id.into();
    let registry = FeedPolicyRegistry::default_public_registry();
    let mut hysteresis =
        HysteresisController::new(config.hysteresis_min_gain_sec, config.hysteresis_hold_sec);

    let mut cur_node = origin_node;
    let mut cur_epoch = constraints.departure_epoch;
    let mut elapsed_sec = 0.0;
    let mut total_toll_cents = 0u32;
    let mut traversed_edges: Vec<u32> = Vec::new();
    let mut ticks: Vec<ReplayTick> = Vec::new();
    let mut active_route: Option<RouteAlternative> = None;
    let mut reroute_count = 0usize;
    let mut mandatory_closure_reroutes = 0usize;

    // Initial prediction at departure for calibration tracking.
    let init_rev = OverlayRevision::compile(
        graph,
        &registry,
        all_overlays,
        cur_epoch,
        CoordFrame::Wgs84,
        250.0,
        audit,
    )?;
    let init_ens = ScenarioEnsemble::generate(
        graph,
        &init_rev,
        cur_epoch,
        config.max_scenario_samples,
        101,
    )?;
    let init_plan = search_routes(
        graph,
        &init_rev,
        &init_ens,
        origin_node,
        dest_node,
        constraints,
        config,
    )?;
    let init_best = init_plan.alternatives[0].clone();
    let predicted_p10_sec = init_best.distribution.p10_sec;
    let predicted_p50_sec = init_best.distribution.p50_sec;
    let predicted_p90_sec = init_best.distribution.p90_sec;
    let point_baseline_duration_sec = init_plan.point_estimate_baseline.as_ref().map(|b| {
        // Evaluate baseline under the exact ground-truth scenario.
        evaluate_path_realized_sec(
            graph,
            &init_rev,
            &init_ens,
            &b.edge_ids,
            ground_truth_scenario_idx,
        )
    });
    let point_baseline_missed_deadline = match (
        point_baseline_duration_sec,
        constraints.desired_arrival_epoch,
    ) {
        (Some(d), Some(deadline)) => {
            Some((constraints.departure_epoch as f64 + d) > deadline as f64)
        }
        _ => None,
    };
    let toll_only_duration_sec = init_plan.toll_only_baseline.as_ref().map(|b| {
        evaluate_path_realized_sec(
            graph,
            &init_rev,
            &init_ens,
            &b.edge_ids,
            ground_truth_scenario_idx,
        )
    });
    let toll_only_toll_cents = init_plan
        .toll_only_baseline
        .as_ref()
        .map(|b| b.total_toll_cents);

    let max_steps = graph.edges.len().max(16) * 2;
    for step_idx in 0..max_steps {
        if cur_node == dest_node {
            break;
        }
        let rev = OverlayRevision::compile(
            graph,
            &registry,
            all_overlays,
            cur_epoch,
            CoordFrame::Wgs84,
            250.0,
            audit,
        )?;
        let ens = ScenarioEnsemble::generate(
            graph,
            &rev,
            cur_epoch,
            config.max_scenario_samples,
            101 + step_idx as u64,
        )?;
        let mut step_constraints = constraints.clone();
        step_constraints.departure_epoch = cur_epoch;
        if let Some(cap) = constraints.max_toll_cents {
            step_constraints.max_toll_cents = Some(cap.saturating_sub(total_toll_cents));
        }

        let plan = search_routes(
            graph,
            &rev,
            &ens,
            cur_node,
            dest_node,
            &step_constraints,
            config,
        )?;
        let best_cand = &plan.alternatives[0];
        let still_legal = active_route
            .as_ref()
            .map(|r| is_route_still_legal(graph, &rev, r, cur_epoch, &step_constraints))
            .unwrap_or(false);

        let decision =
            hysteresis.evaluate_switch(cur_epoch, active_route.as_ref(), still_legal, best_cand);
        if decision.switch_route {
            if active_route.is_some() {
                reroute_count += 1;
            }
            if decision.mandatory_legal_reroute {
                mandatory_closure_reroutes += 1;
            }
            active_route = Some(best_cand.clone());
        }

        // Advance along the next edge of `active_route`.
        let chosen_route = active_route.as_ref().unwrap();
        let next_eid = chosen_route
            .edge_ids
            .iter()
            .copied()
            .find(|&eid| graph.edges[eid as usize].from_node == cur_node)
            .unwrap_or(best_cand.edge_ids[0]);
        let edge = &graph.edges[next_eid as usize];

        let edge_sec =
            ens.edge_duration_sec(edge.id, edge.free_flow_sec, ground_truth_scenario_idx);
        let speed_mps = (edge.length_m / edge_sec.max(1.0)).clamp(0.5, 40.0);
        let toll_here = edge
            .toll_facility_id
            .as_deref()
            .and_then(|f| graph.toll_schedule_for(f))
            .map(|s| s.compute_toll_cents(cur_epoch, &constraints.vehicle))
            .unwrap_or(0);

        traversed_edges.push(edge.id);
        total_toll_cents = total_toll_cents.saturating_add(toll_here);
        elapsed_sec += edge_sec;
        cur_epoch += edge_sec.round() as i64;
        cur_node = edge.to_node;

        ticks.push(ReplayTick {
            tick_index: step_idx,
            epoch_sec: cur_epoch,
            current_node: cur_node,
            position: graph.nodes[cur_node as usize].pos,
            speed_mps,
            active_overlay_count: rev.active_overlays.len(),
            overlay_revision_sha256: rev.overlay_revision_sha256,
            decision,
            cumulative_elapsed_sec: elapsed_sec,
            cumulative_toll_cents: total_toll_cents,
        });
    }

    let realized_within_p10_p90 =
        elapsed_sec >= predicted_p10_sec * 0.90 && elapsed_sec <= predicted_p90_sec * 1.10;
    let missed_deadline = match constraints.desired_arrival_epoch {
        Some(deadline) => cur_epoch > deadline,
        None => false,
    };

    Ok(CausalReplayReport {
        trip_id,
        origin_node,
        dest_node,
        departure_epoch: constraints.departure_epoch,
        desired_arrival_epoch: constraints.desired_arrival_epoch,
        ticks,
        final_route_edges: traversed_edges,
        realized_duration_sec: elapsed_sec,
        predicted_p10_sec,
        predicted_p50_sec,
        predicted_p90_sec,
        realized_within_p10_p90,
        realized_toll_cents: total_toll_cents,
        missed_deadline,
        reroute_count,
        mandatory_closure_reroutes,
        point_baseline_duration_sec,
        point_baseline_missed_deadline,
        toll_only_duration_sec,
        toll_only_toll_cents,
    })
}

fn evaluate_path_realized_sec(
    graph: &RoadGraph,
    _rev: &OverlayRevision,
    ens: &ScenarioEnsemble,
    edge_ids: &[u32],
    scenario_idx: usize,
) -> f64 {
    edge_ids
        .iter()
        .map(|&eid| {
            let e = &graph.edges[eid as usize];
            ens.edge_duration_sec(eid, e.free_flow_sec, scenario_idx)
        })
        .sum()
}
