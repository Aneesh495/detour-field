use df_core::EpochSec;
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;

/// Deterministic point-estimate edge travel time ignoring correlation and tail disruption variance.
/// Used as a fair baseline against uncertainty-aware routing on identical `known_at` inputs.
pub fn point_estimate_edge_sec(
    graph: &RoadGraph,
    overlays: &OverlayRevision,
    edge_id: u32,
    at_epoch: EpochSec,
) -> Option<f64> {
    let edge = graph.edges.get(edge_id as usize)?;
    if let Some(eff) = overlays.effect_for_edge(edge_id, at_epoch) {
        if eff.is_closed {
            return None;
        }
        return Some(
            (edge.free_flow_sec / eff.speed_multiplier.max(0.05)) + eff.extra_delay_mean_sec,
        );
    }
    Some(edge.free_flow_sec)
}
