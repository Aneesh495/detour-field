use serde::{Deserialize, Serialize};

use crate::state::RouteAlternative;

/// Objective summary vector for multi-objective Pareto filtering and regret ranking.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RouteObjectivePoint {
    pub mean_sec: f64,
    pub p90_sec: f64,
    pub toll_cents: u32,
    pub energy_wh: f64,
    pub wait_sec: u64,
}

impl From<&RouteAlternative> for RouteObjectivePoint {
    fn from(r: &RouteAlternative) -> Self {
        Self {
            mean_sec: r.distribution.mean_sec,
            p90_sec: r.distribution.p90_sec,
            toll_cents: r.total_toll_cents,
            energy_wh: r.total_energy_wh,
            wait_sec: r.total_wait_sec,
        }
    }
}

/// Filters `candidates` down to the non-dominated 5D Pareto frontier.
pub fn pareto_non_dominated(candidates: &[RouteAlternative]) -> Vec<RouteAlternative> {
    let pts: Vec<RouteObjectivePoint> = candidates.iter().map(RouteObjectivePoint::from).collect();
    let mut out = Vec::new();
    for (i, p) in pts.iter().enumerate() {
        let dominated = pts.iter().enumerate().any(|(j, q)| {
            i != j
                && q.mean_sec <= p.mean_sec + 0.5
                && q.p90_sec <= p.p90_sec + 0.5
                && q.toll_cents <= p.toll_cents
                && q.energy_wh <= p.energy_wh + 1.0
                && q.wait_sec <= p.wait_sec
                && (q.mean_sec < p.mean_sec - 0.5
                    || q.p90_sec < p.p90_sec - 0.5
                    || q.toll_cents < p.toll_cents
                    || q.energy_wh < p.energy_wh - 1.0
                    || q.wait_sec < p.wait_sec)
        });
        if !dominated {
            out.push(candidates[i].clone());
        }
    }
    out
}

/// Selects the minimax-regret route index across normalized objective dimensions.
pub fn select_knee_point_index(frontier: &[RouteAlternative]) -> Option<usize> {
    if frontier.is_empty() {
        return None;
    }
    let min_p90 = frontier
        .iter()
        .map(|r| r.distribution.p90_sec)
        .fold(f64::INFINITY, f64::min);
    let max_p90 = frontier
        .iter()
        .map(|r| r.distribution.p90_sec)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_toll = frontier
        .iter()
        .map(|r| r.total_toll_cents as f64)
        .fold(f64::INFINITY, f64::min);
    let max_toll = frontier
        .iter()
        .map(|r| r.total_toll_cents as f64)
        .fold(f64::NEG_INFINITY, f64::max);

    let span_p90 = (max_p90 - min_p90).max(1.0);
    let span_toll = (max_toll - min_toll).max(1.0);

    let mut best_idx = 0usize;
    let mut best_regret = f64::INFINITY;
    for (idx, r) in frontier.iter().enumerate() {
        let norm_t = (r.distribution.p90_sec - min_p90) / span_p90;
        let norm_c = (r.total_toll_cents as f64 - min_toll) / span_toll;
        let max_regret = norm_t.max(norm_c) + 0.1 * (norm_t + norm_c);
        if max_regret < best_regret {
            best_regret = max_regret;
            best_idx = idx;
        }
    }
    Some(best_idx)
}
