use serde::{Deserialize, Serialize};

use df_core::TravelConstraints;

use crate::state::RouteAlternative;

/// Additive utility and metric delta between `chosen` and `alternative` routes across every cost factor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MultiFactorDetourBreakdown {
    pub chosen_id: String,
    pub chosen_label: String,
    pub alternative_id: String,
    pub alternative_label: String,
    pub utility_advantage: f64,
    pub mean_time_delta_sec: f64,
    pub p90_tail_delta_sec: f64,
    pub incident_delay_delta_sec: f64,
    pub toll_delta_cents: i32,
    pub toll_utility_delta: f64,
    pub risk_prob_delta: f64,
    pub risk_utility_delta: f64,
    pub energy_wh_delta: f64,
    pub wait_sec_delta: i64,
    pub primary_driver: String,
    pub summary_sentence: String,
}

/// Decomposes the exact scalarized trade-off explaining why `chosen` outranks `alternative`.
pub fn attribute_detour_factors(
    chosen: &RouteAlternative,
    alternative: &RouteAlternative,
    constraints: &TravelConstraints,
) -> MultiFactorDetourBreakdown {
    // Negative delta means `chosen` is smaller/better on that component than `alternative`.
    let q_c = chosen.distribution.quantile(constraints.risk_quantile);
    let q_a = alternative.distribution.quantile(constraints.risk_quantile);

    let time_u_c = constraints.time_weight * (0.45 * chosen.distribution.mean_sec + 0.55 * q_c);
    let time_u_a =
        constraints.time_weight * (0.45 * alternative.distribution.mean_sec + 0.55 * q_a);
    let time_u_delta = time_u_c - time_u_a;

    let toll_delta_cents = chosen.total_toll_cents as i32 - alternative.total_toll_cents as i32;
    let toll_u_delta = constraints.toll_weight * (toll_delta_cents as f64) * 1.2;

    let risk_prob_delta =
        chosen.distribution.missed_arrival_prob - alternative.distribution.missed_arrival_prob;
    let risk_u_delta = constraints.risk_weight * risk_prob_delta * 1_800.0;

    let energy_wh_delta = chosen.total_energy_wh - alternative.total_energy_wh;
    let energy_u_delta = constraints.energy_weight * (energy_wh_delta / 25.0);

    let inc_c: f64 = chosen
        .incidents
        .iter()
        .map(|i| i.extra_delay_mean_sec)
        .sum();
    let inc_a: f64 = alternative
        .incidents
        .iter()
        .map(|i| i.extra_delay_mean_sec)
        .sum();
    let incident_delay_delta_sec = inc_c - inc_a;

    let utility_advantage = alternative.utility_score - chosen.utility_score;
    let mean_time_delta_sec = chosen.distribution.mean_sec - alternative.distribution.mean_sec;
    let p90_tail_delta_sec = chosen.distribution.p90_sec - alternative.distribution.p90_sec;
    let wait_sec_delta = chosen.total_wait_sec as i64 - alternative.total_wait_sec as i64;

    let drivers = [
        ("lower expected & quantile travel time", time_u_delta),
        ("lower official toll cost", toll_u_delta),
        ("lower missed-arrival tail risk", risk_u_delta),
        ("lower propulsion energy", energy_u_delta),
    ];
    let primary_driver = drivers
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|x| x.0.to_string())
        .unwrap_or_else(|| "overall composite utility".to_string());

    let toll_diff_dollars = (toll_delta_cents as f64) / 100.0;
    let summary_sentence = format!(
        "{} beats {} primarily via {} (utility gain {:.1} units; time delta {:+.0}s mean / {:+.0}s P90, toll delta {:+.2}, missed-arrival prob {:+.1}%).",
        chosen.label,
        alternative.label,
        primary_driver,
        utility_advantage,
        mean_time_delta_sec,
        p90_tail_delta_sec,
        toll_diff_dollars,
        risk_prob_delta * 100.0,
    );

    MultiFactorDetourBreakdown {
        chosen_id: chosen.route_id.clone(),
        chosen_label: chosen.label.clone(),
        alternative_id: alternative.route_id.clone(),
        alternative_label: alternative.label.clone(),
        utility_advantage,
        mean_time_delta_sec,
        p90_tail_delta_sec,
        incident_delay_delta_sec,
        toll_delta_cents,
        toll_utility_delta: toll_u_delta,
        risk_prob_delta,
        risk_utility_delta: risk_u_delta,
        energy_wh_delta,
        wait_sec_delta,
        primary_driver,
        summary_sentence,
    }
}
