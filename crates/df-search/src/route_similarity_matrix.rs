use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use df_core::{DfResult, symmetric_hausdorff_m};

use crate::state::RouteAlternative;

/// Pairwise similarity entry contrasting two candidate routes across topology and geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PairwiseRouteOverlap {
    pub route_a_id: String,
    pub route_b_id: String,
    pub edge_jaccard: f64,
    pub node_jaccard: f64,
    pub symmetric_hausdorff_m: f64,
}

/// Matrix measuring topological and geometric diversity across returned alternatives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteSimilarityMatrix {
    pub route_count: usize,
    pub min_pairwise_diversity: f64,
    pub mean_edge_jaccard: f64,
    pub pairs: Vec<PairwiseRouteOverlap>,
}

fn jaccard_u32(a: &[u32], b: &[u32]) -> f64 {
    let sa: HashSet<u32> = a.iter().copied().collect();
    let sb: HashSet<u32> = b.iter().copied().collect();
    let inter = sa.intersection(&sb).count();
    let uni = sa.union(&sb).count();
    if uni == 0 {
        1.0
    } else {
        inter as f64 / uni as f64
    }
}

/// Computes all-pairs edge Jaccard, node Jaccard, and symmetric Hausdorff distances across candidates.
pub fn compute_route_similarity_matrix(
    alternatives: &[RouteAlternative],
) -> DfResult<RouteSimilarityMatrix> {
    let n = alternatives.len();
    if n < 2 {
        return Ok(RouteSimilarityMatrix {
            route_count: n,
            min_pairwise_diversity: 0.0,
            mean_edge_jaccard: 0.0,
            pairs: Vec::new(),
        });
    }

    let mut pairs = Vec::new();
    let mut jac_sum = 0.0;
    let mut max_jac = 0.0_f64;

    for i in 0..n {
        for j in (i + 1)..n {
            let a = &alternatives[i];
            let b = &alternatives[j];
            let ej = jaccard_u32(&a.edge_ids, &b.edge_ids);
            let nj = jaccard_u32(&a.node_ids, &b.node_ids);
            let hd = if !a.polyline.is_empty() && !b.polyline.is_empty() {
                symmetric_hausdorff_m(&a.polyline, &b.polyline)?
            } else {
                0.0
            };
            jac_sum += ej;
            if ej > max_jac {
                max_jac = ej;
            }
            pairs.push(PairwiseRouteOverlap {
                route_a_id: a.route_id.clone(),
                route_b_id: b.route_id.clone(),
                edge_jaccard: ej,
                node_jaccard: nj,
                symmetric_hausdorff_m: hd,
            });
        }
    }

    let cnt = pairs.len().max(1) as f64;
    Ok(RouteSimilarityMatrix {
        route_count: n,
        min_pairwise_diversity: (1.0 - max_jac).clamp(0.0, 1.0),
        mean_edge_jaccard: jac_sum / cnt,
        pairs,
    })
}
