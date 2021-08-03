use serde::{Deserialize, Serialize};

use df_core::{EpochSec, LatLon, TravelConstraints, VehicleClass, WaitingPolicy};
use df_osm::{RoadClass, RoadEdge, RoadGraph, TurnArc};
use df_overlay::OverlayRevision;
use df_uncertainty::{ArrivalDistribution, ScenarioEnsemble};

/// Itemized toll or ferry fare incurred on a single edge traversal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TollChargeItem {
    pub edge_id: u32,
    pub facility_id: String,
    pub facility_name: String,
    pub amount_cents: u32,
    pub charged_at_epoch: EpochSec,
    pub source_reference: String,
}

/// Non-FIFO waiting stop recorded on a route (e.g., ferry terminal or timed gate).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingStop {
    pub node_id: u32,
    pub edge_id: u32,
    pub edge_name: String,
    pub wait_sec: u64,
    pub reason: String,
}

/// Active incident or advisory affecting a traversed edge on a route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteIncidentNote {
    pub event_id: String,
    pub edge_id: u32,
    pub edge_name: String,
    pub title: String,
    pub description: String,
    pub publisher: String,
    pub confidence: f64,
    pub extra_delay_mean_sec: f64,
}

/// Evaluated traversal of one edge + incoming turn arc under time-dependent rules.
#[derive(Debug, Clone)]
pub struct EdgeStepEval {
    pub scenario_durations_sec: Vec<f64>,
    pub mean_duration_sec: f64,
    pub wait_sec: u64,
    pub wait_reason: Option<String>,
    pub toll_item: Option<TollChargeItem>,
    pub energy_wh: f64,
    pub incident_note: Option<RouteIncidentNote>,
}

/// Evaluates whether `arc` is legal for `vehicle` at `arrival_epoch`.
pub fn is_turn_arc_legal(
    arc: &TurnArc,
    graph: &RoadGraph,
    constraints: &TravelConstraints,
    arrival_epoch: EpochSec,
) -> bool {
    if let Some(win) = arc.conditional_block_window {
        if arc.except_hov && constraints.vehicle.has_hov_eligibility {
            return true;
        }
        if arc.except_transit && constraints.vehicle.class == VehicleClass::TransitBus {
            return true;
        }
        let local = graph.timezone.to_local(arrival_epoch);
        if win.contains(local) {
            return false;
        }
    }
    true
}

/// Evaluates legality, waiting policy, toll, energy, and scenario durations for traversing `edge`
/// starting at `entry_epoch` (after any turn cost `turn_cost_sec`).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_edge_traversal(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    ensemble: &ScenarioEnsemble,
    edge: &RoadEdge,
    turn_cost_sec: f64,
    entry_epoch: EpochSec,
    constraints: &TravelConstraints,
    max_wait_budget_sec: u64,
) -> Option<EdgeStepEval> {
    if constraints.avoid_ferries && edge.class == RoadClass::Ferry {
        return None;
    }
    if !edge
        .access
        .supports_vehicle(&constraints.vehicle, constraints.avoid_unpaved)
    {
        return None;
    }

    let arrival_at_edge = entry_epoch + turn_cost_sec.round() as i64;

    // Evaluate non-FIFO waiting policy for tidal lanes, conditional access, and ferries.
    let mut wait_sec = 0u64;
    let mut wait_reason: Option<String> = None;

    // 1. Check ferry schedule first if ferry edge.
    if let Some(ref ferry_id) = edge.ferry_route_id
        && let Some(ferry) = graph.ferry_tariff_for(ferry_id)
    {
        let allowed_wait = match edge.waiting_policy {
            WaitingPolicy::WaitAtSafeNode { max_wait_sec } => max_wait_sec.min(max_wait_budget_sec),
            WaitingPolicy::WaitForbidden | WaitingPolicy::NoWaitRequired => 0,
        };
        let w =
            ferry
                .schedule
                .next_departure_wait(ferry.timezone, arrival_at_edge, allowed_wait)?;
        wait_sec = wait_sec.saturating_add(w);
        if w > 0 {
            wait_reason = Some(format!(
                "Wait {}s at {} ferry terminal",
                w, ferry.route_name
            ));
        }
    }

    // 2. Check tidal reversible lane window.
    if let Some(ref tidal) = edge.tidal_rule {
        let cur_epoch = arrival_at_edge + wait_sec as i64;
        let local = graph.timezone.to_local(cur_epoch);
        if !tidal.open_window.contains(local) {
            match edge.waiting_policy {
                WaitingPolicy::WaitAtSafeNode { max_wait_sec } => {
                    let from_node = &graph.nodes[edge.from_node as usize];
                    if !from_node.safe_waiting_allowed {
                        return None;
                    }
                    let budget = max_wait_sec
                        .min(max_wait_budget_sec)
                        .saturating_sub(wait_sec);
                    let w =
                        tidal
                            .open_window
                            .seconds_until_open(graph.timezone, cur_epoch, budget)?;
                    wait_sec = wait_sec.saturating_add(w);
                    wait_reason = Some(format!("Safe staging wait {}s for {}", w, tidal.label));
                }
                WaitingPolicy::WaitForbidden | WaitingPolicy::NoWaitRequired => return None,
            }
        }
    }

    // 3. Check conditional access rules (lifted / restricted hours).
    for rule in &edge.access.conditional_rules {
        let cur_epoch = arrival_at_edge + wait_sec as i64;
        let local = graph.timezone.to_local(cur_epoch);
        if rule.window.contains(local) {
            if !rule.allow_entry {
                match edge.waiting_policy {
                    WaitingPolicy::WaitAtSafeNode { max_wait_sec } => {
                        let from_node = &graph.nodes[edge.from_node as usize];
                        if !from_node.safe_waiting_allowed {
                            return None;
                        }
                        let budget = max_wait_sec
                            .min(max_wait_budget_sec)
                            .saturating_sub(wait_sec);
                        let mut found_open = None;
                        let mut probe = cur_epoch + 60;
                        let limit = cur_epoch + budget as i64;
                        while probe <= limit {
                            if !rule.window.contains(graph.timezone.to_local(probe)) {
                                found_open = Some((probe - cur_epoch) as u64);
                                break;
                            }
                            probe += 60;
                        }
                        let w = found_open?;
                        wait_sec = wait_sec.saturating_add(w);
                        wait_reason = Some(format!(
                            "Wait {}s until restriction lifted ({})",
                            w, rule.reason
                        ));
                    }
                    WaitingPolicy::WaitForbidden | WaitingPolicy::NoWaitRequired => return None,
                }
            } else if rule.hov_only && !constraints.vehicle.has_hov_eligibility {
                return None;
            }
        }
    }

    let depart_edge_epoch = arrival_at_edge + wait_sec as i64;

    // Check active event-time overlay at traversal time (closures must NEVER be traversed).
    let overlay_eff = overlays.effect_for_edge(edge.id, depart_edge_epoch);
    if let Some(ref eff) = overlay_eff
        && eff.is_closed
    {
        return None;
    }

    // Compute base duration considering school zone speed caps and ferry crossing time.
    let mut eff_speed_mps = edge.base_speed_mps;
    let local_dep = graph.timezone.to_local(depart_edge_epoch);
    if let (Some(sw), Some(cap)) = (edge.access.school_window, edge.access.school_speed_mps)
        && sw.contains(local_dep)
    {
        eff_speed_mps = eff_speed_mps.min(cap);
    }

    let base_traverse_sec = if let Some(ref ferry_id) = edge.ferry_route_id
        && let Some(ferry) = graph.ferry_tariff_for(ferry_id)
    {
        ferry.schedule.crossing_duration_sec as f64
    } else {
        edge.length_m / eff_speed_mps.max(1.0)
    };

    // Scenario travel-time vector (turn cost + wait + correlated edge traversal).
    let s_count = ensemble.num_scenarios.max(1);
    let mut scenario_durations_sec = Vec::with_capacity(s_count);
    let mut mean_acc = 0.0;
    for s in 0..s_count {
        let edge_dur = if edge.class == RoadClass::Ferry {
            base_traverse_sec
        } else {
            ensemble.edge_duration_sec(edge.id, base_traverse_sec, s)
        };
        let step_total = turn_cost_sec + wait_sec as f64 + edge_dur;
        scenario_durations_sec.push(step_total);
        mean_acc += step_total;
    }
    let mean_duration_sec = mean_acc / (s_count as f64);

    // Toll or ferry fare evaluated at exact departure epoch across the toll gantry / ferry.
    let toll_item = if let Some(ref fac_id) = edge.toll_facility_id
        && let Some(sched) = graph.toll_schedule_for(fac_id)
    {
        let cents = sched.compute_toll_cents(depart_edge_epoch, &constraints.vehicle);
        if cents > 0 {
            Some(TollChargeItem {
                edge_id: edge.id,
                facility_id: sched.facility_id.clone(),
                facility_name: sched.facility_name.clone(),
                amount_cents: cents,
                charged_at_epoch: depart_edge_epoch,
                source_reference: sched.source_reference.clone(),
            })
        } else {
            None
        }
    } else if let Some(ref ferry_id) = edge.ferry_route_id
        && let Some(ferry) = graph.ferry_tariff_for(ferry_id)
    {
        let cents = ferry.fare_cents(&constraints.vehicle);
        if cents > 0 {
            Some(TollChargeItem {
                edge_id: edge.id,
                facility_id: ferry.route_id.clone(),
                facility_name: ferry.route_name.clone(),
                amount_cents: cents,
                charged_at_epoch: depart_edge_epoch,
                source_reference: ferry.source_reference.clone(),
            })
        } else {
            None
        }
    } else {
        None
    };

    // Energy/fuel consumption in Wh.
    let stop_factor = edge.class.base_stop_factor()
        + overlay_eff
            .as_ref()
            .map(|e| e.stop_factor_delta)
            .unwrap_or(0.0);
    let actual_speed_mps =
        (edge.length_m / (mean_duration_sec - wait_sec as f64).max(1.0)).clamp(1.0, 40.0);
    let energy_wh = constraints.vehicle.estimate_segment_wh(
        edge.length_m,
        actual_speed_mps,
        edge.access.grade_percent,
        stop_factor,
    );

    let incident_note = overlays
        .active_overlays
        .iter()
        .find(|ov| {
            ov.edge_id == edge.id
                && depart_edge_epoch >= ov.start_epoch
                && depart_edge_epoch <= ov.valid_until_epoch
        })
        .map(|ov| RouteIncidentNote {
            event_id: ov.event_id.clone(),
            edge_id: edge.id,
            edge_name: edge.name.clone(),
            title: ov.title.clone(),
            description: ov.description.clone(),
            publisher: ov.publisher.clone(),
            confidence: ov.confidence,
            extra_delay_mean_sec: ov.effect.extra_delay_mean_sec,
        });

    Some(EdgeStepEval {
        scenario_durations_sec,
        mean_duration_sec,
        wait_sec,
        wait_reason,
        toll_item,
        energy_wh,
        incident_note,
    })
}

/// Complete evaluated route alternative returned to CLI, API, UI, and verifier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteAlternative {
    pub route_id: String,
    pub label: String,
    pub edge_ids: Vec<u32>,
    pub node_ids: Vec<u32>,
    pub polyline: Vec<LatLon>,
    pub distance_m: f64,
    pub distribution: ArrivalDistribution,
    pub total_toll_cents: u32,
    pub toll_breakdown: Vec<TollChargeItem>,
    pub total_energy_wh: f64,
    pub total_wait_sec: u64,
    pub waiting_stops: Vec<WaitingStop>,
    pub incidents: Vec<RouteIncidentNote>,
    pub utility_score: f64,
    pub road_summary: Vec<String>,
    pub explanation: String,
}

/// Computes scalarized utility score consistent across search, oracle, and explanations.
pub fn compute_utility_score(
    dist: &ArrivalDistribution,
    toll_cents: u32,
    energy_wh: f64,
    constraints: &TravelConstraints,
) -> f64 {
    let q_sec = dist.quantile(constraints.risk_quantile);
    let time_term = constraints.time_weight * (0.45 * dist.mean_sec + 0.55 * q_sec);
    // Convert toll cents into equivalent seconds (~$0.50/min = 60 sec / 50 cents = 1.2 sec/cent).
    let toll_term = constraints.toll_weight * (toll_cents as f64) * 1.2;
    let risk_term = constraints.risk_weight * dist.missed_arrival_prob * 1_800.0;
    let energy_term = constraints.energy_weight * (energy_wh / 25.0);
    time_term + toll_term + risk_term + energy_term
}
