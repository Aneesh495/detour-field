use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, TravelConstraints};
use df_osm::RoadGraph;
use df_uncertainty::ScenarioEnsemble;

use crate::state::RouteAlternative;

/// Per-alternative scenario minimax regret evaluation across the scenario ensemble.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MinimaxRegretEntry {
    pub route_id: String,
    pub label: String,
    pub mean_regret_sec: f64,
    pub max_regret_sec: f64,
    pub worst_case_scenario_idx: usize,
    pub worst_case_duration_sec: f64,
    pub win_frequency: f64,
}

/// Complete minimax-regret ranking comparing a candidate set across correlated delay scenarios.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RobustRegretReport {
    pub scenario_count: usize,
    pub minimax_winner_route_id: String,
    pub minimax_winner_label: String,
    pub entries: Vec<MinimaxRegretEntry>,
}

/// Evaluates pairwise regret `duration(route, s) - min_{r} duration(r, s)` across all scenarios `s`,
/// identifying the route with minimum worst-case time regret (`Minimax Regret`) plus win frequencies.
pub fn rank_routes_minimax_regret(
    graph: &RoadGraph,
    ensemble: &ScenarioEnsemble,
    alternatives: &[RouteAlternative],
    constraints: &TravelConstraints,
) -> DfResult<RobustRegretReport> {
    if alternatives.is_empty() {
        return Err(DfError::new(
            ErrorCode::NoLegalRoute,
            "cannot rank empty route list under minimax regret",
        ));
    }

    let s_count = ensemble.num_scenarios.max(1);
    let r_count = alternatives.len();
    let mut matrix = vec![vec![0.0_f64; s_count]; r_count];

    for (r_idx, alt) in alternatives.iter().enumerate() {
        for (s, cell) in matrix[r_idx].iter_mut().enumerate() {
            let mut dur = alt.total_wait_sec as f64;
            for &eid in &alt.edge_ids {
                if let Some(edge) = graph.edges.get(eid as usize) {
                    dur += ensemble.edge_duration_sec(eid, edge.free_flow_sec, s);
                }
            }
            // Add linearized toll equivalent so toll avoidance tradeoffs reflect utility weights.
            dur += constraints.toll_weight * (alt.total_toll_cents as f64) * 0.4;
            *cell = dur;
        }
    }

    let mut per_scenario_best = vec![f64::INFINITY; s_count];
    for (s, best) in per_scenario_best.iter_mut().enumerate() {
        for row in &matrix {
            *best = best.min(row[s]);
        }
    }

    let mut entries = Vec::with_capacity(r_count);
    for (r_idx, alt) in alternatives.iter().enumerate() {
        let mut sum_regret = 0.0;
        let mut max_regret = -1.0_f64;
        let mut worst_s = 0usize;
        let mut worst_dur = 0.0_f64;
        let mut wins = 0usize;

        for (s, &best_s) in per_scenario_best.iter().enumerate().take(s_count) {
            let d = matrix[r_idx][s];
            let reg = (d - best_s).max(0.0);
            sum_regret += reg;
            if reg <= 1e-6 {
                wins += 1;
            }
            if reg > max_regret {
                max_regret = reg;
                worst_s = s;
                worst_dur = d;
            }
        }

        entries.push(MinimaxRegretEntry {
            route_id: alt.route_id.clone(),
            label: alt.label.clone(),
            mean_regret_sec: sum_regret / s_count as f64,
            max_regret_sec: max_regret.max(0.0),
            worst_case_scenario_idx: worst_s,
            worst_case_duration_sec: worst_dur,
            win_frequency: wins as f64 / s_count as f64,
        });
    }

    entries.sort_by(|a, b| {
        a.max_regret_sec
            .total_cmp(&b.max_regret_sec)
            .then_with(|| a.mean_regret_sec.total_cmp(&b.mean_regret_sec))
    });

    Ok(RobustRegretReport {
        scenario_count: s_count,
        minimax_winner_route_id: entries[0].route_id.clone(),
        minimax_winner_label: entries[0].label.clone(),
        entries,
    })
}
