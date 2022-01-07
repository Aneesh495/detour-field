use serde::{Deserialize, Serialize};

use df_core::canonical_sha256;
use df_osm::RoadGraph;

use crate::state::RouteAlternative;

/// Compact structural signature classifying major water/expressway crossings along a route
/// so minor local-ramp variants group together while genuinely distinct corridors remain surfaced.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CorridorCrossingSignature {
    pub uses_sr520: bool,
    pub uses_i90: bool,
    pub uses_i5_express: bool,
    pub uses_ferry: bool,
    pub bridge_edge_count: usize,
    pub major_roads: Vec<String>,
    pub signature_sha256: String,
}

/// Extracts canonical corridor signature for a sequence of `RoadEdge` IDs.
pub fn compute_corridor_signature(
    graph: &RoadGraph,
    edge_ids: &[u32],
) -> CorridorCrossingSignature {
    let mut uses_sr520 = false;
    let mut uses_i90 = false;
    let mut uses_i5_express = false;
    let mut uses_ferry = false;
    let mut bridge_edge_count = 0usize;
    let mut major_roads = Vec::new();

    for &eid in edge_ids {
        let Some(edge) = graph.edges.get(eid as usize) else {
            continue;
        };
        let low = edge.name.to_ascii_lowercase();
        if low.contains("520") {
            uses_sr520 = true;
        }
        if low.contains("i-90") || low.contains("i 90") {
            uses_i90 = true;
        }
        if low.contains("i-5 express") || low.contains("i 5 express") {
            uses_i5_express = true;
        }
        if edge.ferry_route_id.is_some() {
            uses_ferry = true;
        }
        if edge.is_bridge {
            bridge_edge_count += 1;
        }
        if !edge.name.is_empty() && !major_roads.contains(&edge.name) && major_roads.len() < 6 {
            major_roads.push(edge.name.clone());
        }
    }

    let sig_payload = (
        uses_sr520,
        uses_i90,
        uses_i5_express,
        uses_ferry,
        bridge_edge_count,
        &major_roads,
    );
    let signature_sha256 = canonical_sha256(&sig_payload).unwrap_or_default();

    CorridorCrossingSignature {
        uses_sr520,
        uses_i90,
        uses_i5_express,
        uses_ferry,
        bridge_edge_count,
        major_roads,
        signature_sha256,
    }
}

/// Filters candidate `RouteAlternative` entries to keep at most one best-utility representative
/// per crossing class unless total candidates would drop below `min_keep`.
pub fn deduplicate_corridor_families(
    graph: &RoadGraph,
    alternatives: &[RouteAlternative],
    min_keep: usize,
) -> Vec<RouteAlternative> {
    if alternatives.len() <= min_keep {
        return alternatives.to_vec();
    }

    let mut kept = Vec::new();
    let mut deferred = Vec::new();
    let mut seen_crossings = std::collections::HashSet::new();

    for alt in alternatives {
        let sig = compute_corridor_signature(graph, &alt.edge_ids);
        let key = (
            sig.uses_sr520,
            sig.uses_i90,
            sig.uses_i5_express,
            sig.uses_ferry,
        );
        if seen_crossings.insert(key) {
            kept.push(alt.clone());
        } else {
            deferred.push(alt.clone());
        }
    }

    for alt in deferred {
        if kept.len() >= min_keep {
            break;
        }
        kept.push(alt);
    }
    kept
}
