use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, TimeZoneRule, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;
use df_uncertainty::ScenarioEnsemble;

use crate::router::search_routes;

/// Candidate departure slot evaluated during optimal-departure search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepartureWindowCandidate {
    pub departure_epoch: EpochSec,
    pub local_hhmm: String,
    pub chosen_route_id: String,
    pub chosen_label: String,
    pub p50_sec: f64,
    pub p90_sec: f64,
    pub toll_cents: u32,
    pub missed_arrival_prob: f64,
    pub composite_utility: f64,
    pub meets_sla: bool,
}

/// Complete optimal-departure recommendation quantifying savings over nominal departure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepartureAdvisorReport {
    pub nominal_departure_epoch: EpochSec,
    pub recommended_departure_epoch: EpochSec,
    pub recommended_hhmm: String,
    pub toll_saved_cents: i32,
    pub p90_time_saved_sec: f64,
    pub sla_threshold_prob: f64,
    pub recommendation_reason: String,
    pub candidates: Vec<DepartureWindowCandidate>,
}

/// Evaluates departure slots across `slot_revisions` `(departure_epoch, OverlayRevision)` pairs
/// against `sla_max_miss_prob`, finding the lowest-utility departure meeting reliability bounds.
#[allow(clippy::too_many_arguments)]
pub fn advise_optimal_departure_window(
    graph: &RoadGraph,
    slot_revisions: &[(EpochSec, OverlayRevision)],
    origin_node: u32,
    dest_node: u32,
    base_constraints: &TravelConstraints,
    sla_max_miss_prob: f64,
    cfg: &df_core::EngineConfig,
) -> DfResult<DepartureAdvisorReport> {
    if slot_revisions.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "departure advisor requires at least one candidate slot",
        ));
    }

    let sla = sla_max_miss_prob.clamp(0.01, 0.50);
    let mut candidates = Vec::with_capacity(slot_revisions.len());

    for (t, rev) in slot_revisions {
        let ens = ScenarioEnsemble::generate(graph, rev, *t, cfg.max_scenario_samples.min(32), 42)?;
        let shift = *t - base_constraints.departure_epoch;
        let mut c = base_constraints.clone();
        c.departure_epoch = *t;
        c.desired_arrival_epoch = base_constraints.desired_arrival_epoch.map(|d| d + shift);

        if let Ok(plan) = search_routes(graph, rev, &ens, origin_node, dest_node, &c, cfg)
            && let Some(best) = plan.alternatives.first()
        {
            let local = TimeZoneRule::UsPacific.to_local(*t);
            candidates.push(DepartureWindowCandidate {
                departure_epoch: *t,
                local_hhmm: format!("{:02}:{:02}", local.hour, local.minute),
                chosen_route_id: best.route_id.clone(),
                chosen_label: best.label.clone(),
                p50_sec: best.distribution.p50_sec,
                p90_sec: best.distribution.p90_sec,
                toll_cents: best.total_toll_cents,
                missed_arrival_prob: best.distribution.missed_arrival_prob,
                composite_utility: best.utility_score,
                meets_sla: best.distribution.missed_arrival_prob <= sla,
            });
        }
    }

    if candidates.is_empty() {
        return Err(DfError::no_legal_route(
            "no legal route found across requested departure advisor window",
        ));
    }

    let nominal = candidates
        .iter()
        .min_by_key(|c| (c.departure_epoch - base_constraints.departure_epoch).abs())
        .unwrap();

    let best_sla = candidates
        .iter()
        .filter(|c| c.meets_sla)
        .min_by(|a, b| a.composite_utility.total_cmp(&b.composite_utility))
        .unwrap_or_else(|| {
            candidates
                .iter()
                .min_by(|a, b| a.composite_utility.total_cmp(&b.composite_utility))
                .unwrap()
        });

    let toll_saved = nominal.toll_cents as i32 - best_sla.toll_cents as i32;
    let p90_saved = nominal.p90_sec - best_sla.p90_sec;
    let reason = format!(
        "Departing at {} via {} yields {:.0}s lower P90 and {:+.2} USD toll change vs nominal {}.",
        best_sla.local_hhmm,
        best_sla.chosen_label,
        p90_saved,
        toll_saved as f64 / 100.0,
        nominal.local_hhmm
    );

    Ok(DepartureAdvisorReport {
        nominal_departure_epoch: base_constraints.departure_epoch,
        recommended_departure_epoch: best_sla.departure_epoch,
        recommended_hhmm: best_sla.local_hhmm.clone(),
        toll_saved_cents: toll_saved,
        p90_time_saved_sec: p90_saved,
        sla_threshold_prob: sla,
        recommendation_reason: reason,
        candidates,
    })
}
