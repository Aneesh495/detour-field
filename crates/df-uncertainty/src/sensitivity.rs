use serde::{Deserialize, Serialize};

use df_osm::RoadGraph;

use crate::ensemble::ScenarioEnsemble;

/// Variance attribution for one edge along a route, quantifying its contribution to tail risk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeVarianceContribution {
    pub edge_id: u32,
    pub edge_name: String,
    pub mean_sec: f64,
    pub std_dev_sec: f64,
    pub covariance_share: f64,
}

/// Decomposes total route travel-time variance `Var(sum_i T_i) = sum_i Cov(T_i, T_total)`
/// across all edges in `edge_ids`, returning sorted variance shares summing to ~1.0.
pub fn attribute_route_variance(
    graph: &RoadGraph,
    ensemble: &ScenarioEnsemble,
    edge_ids: &[u32],
) -> Vec<EdgeVarianceContribution> {
    let s_count = ensemble.num_scenarios.max(1);
    let mut edge_series: Vec<Vec<f64>> = Vec::with_capacity(edge_ids.len());
    let mut total_series = vec![0.0; s_count];

    for &eid in edge_ids {
        let base = graph
            .edges
            .get(eid as usize)
            .map(|e| e.free_flow_sec)
            .unwrap_or(10.0);
        let mut vals = Vec::with_capacity(s_count);
        for (s, tot) in total_series.iter_mut().enumerate() {
            let v = ensemble.edge_duration_sec(eid, base, s);
            vals.push(v);
            *tot += v;
        }
        edge_series.push(vals);
    }

    let nf = s_count as f64;
    let total_mean = total_series.iter().sum::<f64>() / nf;
    let total_var = total_series
        .iter()
        .map(|&t| {
            let d = t - total_mean;
            d * d
        })
        .sum::<f64>()
        / nf;

    let mut contributions = Vec::with_capacity(edge_ids.len());
    for (idx, &eid) in edge_ids.iter().enumerate() {
        let series = &edge_series[idx];
        let mean_e = series.iter().sum::<f64>() / nf;
        let var_e = series
            .iter()
            .map(|&x| {
                let d = x - mean_e;
                d * d
            })
            .sum::<f64>()
            / nf;
        let cov_with_total = series
            .iter()
            .zip(total_series.iter())
            .map(|(&x, &t)| (x - mean_e) * (t - total_mean))
            .sum::<f64>()
            / nf;
        let share = if total_var > 1e-9 {
            (cov_with_total / total_var).clamp(0.0, 1.0)
        } else {
            1.0 / (edge_ids.len().max(1) as f64)
        };
        let name = graph
            .edges
            .get(eid as usize)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| format!("Edge {eid}"));
        contributions.push(EdgeVarianceContribution {
            edge_id: eid,
            edge_name: name,
            mean_sec: mean_e,
            std_dev_sec: var_e.sqrt(),
            covariance_share: share,
        });
    }

    contributions.sort_by(|a, b| {
        b.covariance_share
            .partial_cmp(&a.covariance_share)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    contributions
}
