use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::state::RouteAlternative;

/// Pairwise path-overlap and geometric diversity metrics between route alternatives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteSimilarityScore {
    pub route_a: String,
    pub route_b: String,
    pub edge_jaccard: f64,
    pub distinct_corridors: bool,
}

pub fn compute_route_jaccard(a: &RouteAlternative, b: &RouteAlternative) -> RouteSimilarityScore {
    let set_a: HashSet<u32> = a.edge_ids.iter().copied().collect();
    let set_b: HashSet<u32> = b.edge_ids.iter().copied().collect();
    let inter = set_a.intersection(&set_b).count();
    let union = set_a.union(&set_b).count().max(1);
    let jaccard = inter as f64 / union as f64;
    RouteSimilarityScore {
        route_a: a.route_id.clone(),
        route_b: b.route_id.clone(),
        edge_jaccard: jaccard,
        distinct_corridors: jaccard < 0.72 || a.total_toll_cents != b.total_toll_cents,
    }
}

/// Filters `candidates` using greedy max-diversity selection so presented alternatives
/// represent genuinely distinct corridors rather than near-identical ramp variations.
pub fn select_diverse_corridor_set(
    candidates: &[RouteAlternative],
    max_routes: usize,
    max_jaccard: f64,
) -> Vec<RouteAlternative> {
    let mut selected: Vec<RouteAlternative> = Vec::new();
    for cand in candidates {
        let too_similar = selected.iter().any(|existing| {
            let sim = compute_route_jaccard(existing, cand);
            sim.edge_jaccard > max_jaccard && existing.total_toll_cents == cand.total_toll_cents
        });
        if !too_similar {
            selected.push(cand.clone());
            if selected.len() >= max_routes.max(1) {
                break;
            }
        }
    }
    selected
}
