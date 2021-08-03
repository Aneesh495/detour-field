use serde::{Deserialize, Serialize};

use df_core::{EpochSec, LatLon, TravelConstraints};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;

use crate::state::RouteAlternative;

/// Populates concise, plain-language human explanations for every route alternative.
pub fn attach_route_explanations(
    alternatives: &mut [RouteAlternative],
    constraints: &TravelConstraints,
) {
    if alternatives.is_empty() {
        return;
    }
    let best_p50 = alternatives[0].distribution.p50_sec;
    let best_p90 = alternatives[0].distribution.p90_sec;
    let best_toll = alternatives[0].total_toll_cents;

    for (idx, alt) in alternatives.iter_mut().enumerate() {
        let p50_min = alt.distribution.p50_sec / 60.0;
        let p90_min = alt.distribution.p90_sec / 60.0;
        let toll_dollars = alt.total_toll_cents as f64 / 100.0;
        let kwh = alt.total_energy_wh / 1000.0;
        let risk_pct = alt.distribution.missed_arrival_prob * 100.0;

        let corridor = alt
            .road_summary
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(" -> ");

        let mut parts = vec![format!(
            "Via {corridor}: expected {p50_min:.1} min (P90 {p90_min:.1} min), toll ${toll_dollars:.2}, energy {kwh:.2} kWh"
        )];

        if constraints.desired_arrival_epoch.is_some() {
            parts.push(format!("missed-arrival risk {risk_pct:.0}%"));
        }
        if !alt.incidents.is_empty() {
            let inc_titles: Vec<&str> = alt.incidents.iter().map(|i| i.title.as_str()).collect();
            parts.push(format!("active advisories: {}", inc_titles.join("; ")));
        }
        if !alt.waiting_stops.is_empty() {
            parts.push(format!(
                "includes {}s scheduled staging wait",
                alt.total_wait_sec
            ));
        }

        if idx > 0 {
            let dt_p90_min = (alt.distribution.p90_sec - best_p90) / 60.0;
            let dt_p50_min = (alt.distribution.p50_sec - best_p50) / 60.0;
            let toll_diff = (alt.total_toll_cents as i64 - best_toll as i64) as f64 / 100.0;
            parts.push(format!(
                "vs recommended: {dt_p50_min:+.1} min median, {dt_p90_min:+.1} min P90, {toll_diff:+.2} USD toll",
            ));
        }

        alt.explanation = parts.join(". ");
    }
}

/// Decision returned by the anti-churn driving hysteresis controller.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RerouteDecision {
    pub switch_route: bool,
    pub mandatory_legal_reroute: bool,
    pub active_route_id: String,
    pub score_gain: f64,
    pub time_gain_sec: f64,
    pub reason: String,
}

/// Prevents rapid oscillation ("churn") while driving unless the current route becomes illegal/closed
/// or an alternative beats the current route beyond hysteresis time/utility margins.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HysteresisController {
    pub min_gain_sec: f64,
    pub hold_sec: u64,
    pub last_switch_epoch: Option<EpochSec>,
}

impl HysteresisController {
    pub fn new(min_gain_sec: f64, hold_sec: u64) -> Self {
        Self {
            min_gain_sec,
            hold_sec,
            last_switch_epoch: None,
        }
    }

    pub fn evaluate_switch(
        &mut self,
        now_epoch: EpochSec,
        current_route: Option<&RouteAlternative>,
        current_still_legal: bool,
        best_candidate: &RouteAlternative,
    ) -> RerouteDecision {
        let Some(cur) = current_route else {
            self.last_switch_epoch = Some(now_epoch);
            return RerouteDecision {
                switch_route: true,
                mandatory_legal_reroute: false,
                active_route_id: best_candidate.route_id.clone(),
                score_gain: 0.0,
                time_gain_sec: 0.0,
                reason: "Initial lawful route selected.".to_string(),
            };
        };

        if !current_still_legal {
            self.last_switch_epoch = Some(now_epoch);
            return RerouteDecision {
                switch_route: true,
                mandatory_legal_reroute: true,
                active_route_id: best_candidate.route_id.clone(),
                score_gain: (cur.utility_score - best_candidate.utility_score).max(0.0),
                time_gain_sec: cur.distribution.p90_sec - best_candidate.distribution.p90_sec,
                reason: "Mandatory lawful reroute: current corridor became closed or restricted."
                    .to_string(),
            };
        }

        if cur.route_id == best_candidate.route_id {
            return RerouteDecision {
                switch_route: false,
                mandatory_legal_reroute: false,
                active_route_id: cur.route_id.clone(),
                score_gain: 0.0,
                time_gain_sec: 0.0,
                reason: "Staying on current route; it remains top-ranked.".to_string(),
            };
        }

        let time_gain_sec = cur.distribution.p90_sec - best_candidate.distribution.p90_sec;
        let score_gain = cur.utility_score - best_candidate.utility_score;

        if let Some(last) = self.last_switch_epoch
            && (now_epoch - last) < self.hold_sec as i64
        {
            return RerouteDecision {
                switch_route: false,
                mandatory_legal_reroute: false,
                active_route_id: cur.route_id.clone(),
                score_gain,
                time_gain_sec,
                reason: format!(
                    "Holding current route for anti-churn stability ({}s remaining in hold window).",
                    self.hold_sec as i64 - (now_epoch - last)
                ),
            };
        }

        if score_gain >= self.min_gain_sec * 0.8 || time_gain_sec >= self.min_gain_sec {
            self.last_switch_epoch = Some(now_epoch);
            RerouteDecision {
                switch_route: true,
                mandatory_legal_reroute: false,
                active_route_id: best_candidate.route_id.clone(),
                score_gain,
                time_gain_sec,
                reason: format!(
                    "Detour exceeds hysteresis threshold (saves {:.1} min P90 / {:.1} utility).",
                    time_gain_sec / 60.0,
                    score_gain
                ),
            }
        } else {
            RerouteDecision {
                switch_route: false,
                mandatory_legal_reroute: false,
                active_route_id: cur.route_id.clone(),
                score_gain,
                time_gain_sec,
                reason: format!(
                    "Holding current route; alternative gain ({:.0}s) is below {:.0}s hysteresis margin.",
                    time_gain_sec, self.min_gain_sec
                ),
            }
        }
    }
}

/// Checks whether all remaining edges in `route` are still legal and unclosed at `at_epoch`.
pub fn is_route_still_legal(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    route: &RouteAlternative,
    at_epoch: EpochSec,
    constraints: &TravelConstraints,
) -> bool {
    for &eid in &route.edge_ids {
        let Some(edge) = graph.edges.get(eid as usize) else {
            return false;
        };
        if !edge
            .access
            .supports_vehicle(&constraints.vehicle, constraints.avoid_unpaved)
        {
            return false;
        }
        if let Some(eff) = overlays.effect_for_edge(eid, at_epoch)
            && eff.is_closed
        {
            return false;
        }
    }
    true
}

/// Off-route recovery probe: maps a deviated vehicle position onto the nearest legal graph node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OffRouteRecoveryStatus {
    pub off_route_detected: bool,
    pub deviation_meters: f64,
    pub snapped_edge_id: Option<u32>,
    pub recovery_origin_node: Option<u32>,
}

pub fn detect_off_route(
    graph: &RoadGraph,
    route: &RouteAlternative,
    current_pos: LatLon,
    threshold_m: f64,
) -> OffRouteRecoveryStatus {
    let mut min_route_dist = f64::INFINITY;
    for pt in &route.polyline {
        let d = current_pos.haversine_meters(*pt);
        if d < min_route_dist {
            min_route_dist = d;
        }
    }
    if min_route_dist <= threshold_m {
        return OffRouteRecoveryStatus {
            off_route_detected: false,
            deviation_meters: min_route_dist,
            snapped_edge_id: None,
            recovery_origin_node: None,
        };
    }

    let snapped = graph.snap_nearest_edge(current_pos, 500.0);
    let recovery_node = snapped
        .map(|(eid, _)| graph.edges[eid as usize].to_node)
        .or_else(|| graph.snap_nearest_node(current_pos).map(|(nid, _)| nid));

    OffRouteRecoveryStatus {
        off_route_detected: true,
        deviation_meters: min_route_dist,
        snapped_edge_id: snapped.map(|(eid, _)| eid),
        recovery_origin_node: recovery_node,
    }
}
