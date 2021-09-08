use std::collections::VecDeque;

use df_osm::RoadGraph;
use df_overlay::OverlayRevision;

/// Computes upstream bottleneck queue-spillback intensity (additional delay seconds and std-dev)
/// propagating backward up to `max_hops` edges from active lane closures.
pub fn compute_upstream_spillback(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    max_hops: usize,
) -> Vec<(f64, f64)> {
    let n = graph.edges.len();
    let mut spill = vec![(0.0f64, 0.0f64); n];
    let mut queue: VecDeque<(u32, usize, f64, f64)> = VecDeque::new();

    for ov in &overlays.active_overlays {
        let eid = ov.edge_id;
        if (eid as usize) >= n {
            continue;
        }
        let seed_mean = if ov.effect.is_closed {
            240.0
        } else {
            ov.effect.extra_delay_mean_sec * 0.45
        };
        let seed_std = if ov.effect.is_closed {
            150.0
        } else {
            ov.effect.extra_delay_std_sec * 0.45
        };
        queue.push_back((eid, 0, seed_mean, seed_std));
    }

    while let Some((eid, hop, mean_d, std_d)) = queue.pop_front() {
        if hop >= max_hops {
            continue;
        }
        let edge = &graph.edges[eid as usize];
        for &up_eid in &graph.incoming_edges[edge.from_node as usize] {
            let decay = 0.55f64.powi(hop as i32 + 1);
            let add_mean = mean_d * decay;
            let add_std = std_d * decay;
            if add_mean < 5.0 {
                continue;
            }
            let slot = &mut spill[up_eid as usize];
            if add_mean > slot.0 {
                slot.0 = add_mean;
                slot.1 = add_std;
                queue.push_back((up_eid, hop + 1, mean_d, std_d));
            }
        }
    }
    spill
}
