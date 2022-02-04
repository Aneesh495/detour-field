use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};
use df_osm::RoadGraph;

use crate::ensemble::ScenarioEnsemble;

/// Decomposed variance contribution for a corridor route separating direct edge variances vs correlation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteVarianceDecomposition {
    pub route_edge_count: usize,
    pub sum_individual_variances_sec2: f64,
    pub total_empirical_variance_sec2: f64,
    pub covariance_synergy_sec2: f64,
    pub correlation_amplification_ratio: f64,
    pub top_variance_driver_edge_id: Option<u32>,
    pub top_variance_driver_share: f64,
}

/// Decomposes total route arrival-time variance across `edge_ids` into marginal variances
/// (`sum Var(X_i)`) and spatial covariance synergy (`2 * sum_{i<j} Cov(X_i, X_j)`), identifying
/// which corridor bottleneck dominates tail variance.
pub fn analyze_route_variance_decomposition(
    graph: &RoadGraph,
    ensemble: &ScenarioEnsemble,
    edge_ids: &[u32],
) -> DfResult<RouteVarianceDecomposition> {
    if edge_ids.is_empty() || ensemble.num_scenarios < 2 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "variance decomposition requires non-empty edges and >= 2 scenarios",
        ));
    }

    let s = ensemble.num_scenarios;
    let sf = s as f64;
    let mut sum_individual = 0.0;
    let mut route_totals = vec![0.0; s];
    let mut top_edge: Option<u32> = None;
    let mut top_var = -1.0_f64;

    for &eid in edge_ids {
        let base_sec = graph
            .edges
            .get(eid as usize)
            .map(|e| e.free_flow_sec)
            .unwrap_or(30.0);
        let samples: Vec<f64> = (0..s)
            .map(|sc| ensemble.edge_duration_sec(eid, base_sec, sc))
            .collect();
        for (sc, &v) in samples.iter().enumerate() {
            route_totals[sc] += v;
        }
        let mean = samples.iter().sum::<f64>() / sf;
        let var = samples.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (sf - 1.0);
        sum_individual += var;
        if var > top_var {
            top_var = var;
            top_edge = Some(eid);
        }
    }

    let tot_mean = route_totals.iter().sum::<f64>() / sf;
    let total_var = route_totals
        .iter()
        .map(|v| (v - tot_mean).powi(2))
        .sum::<f64>()
        / (sf - 1.0);
    let covariance_synergy = total_var - sum_individual;
    let correlation_amplification_ratio = if sum_individual > 1e-9 {
        (total_var / sum_individual).max(0.01)
    } else {
        1.0
    };
    let top_share = if sum_individual > 1e-9 && top_var > 0.0 {
        (top_var / sum_individual).clamp(0.0, 1.0)
    } else {
        0.0
    };

    Ok(RouteVarianceDecomposition {
        route_edge_count: edge_ids.len(),
        sum_individual_variances_sec2: sum_individual,
        total_empirical_variance_sec2: total_var,
        covariance_synergy_sec2: covariance_synergy,
        correlation_amplification_ratio,
        top_variance_driver_edge_id: top_edge,
        top_variance_driver_share: top_share,
    })
}
