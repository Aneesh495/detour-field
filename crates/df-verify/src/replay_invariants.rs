use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};
use df_osm::RoadGraph;
use df_sim::CausalReplayReport;

/// Granular per-tick audit verification over a completed causal trip replay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayAuditChecklist {
    pub trip_id: String,
    pub timestamps_strictly_increasing: bool,
    pub cumulative_time_monotonic: bool,
    pub cumulative_toll_monotonic: bool,
    pub final_edges_valid_in_graph: bool,
    pub edge_connectivity_continuous: bool,
    pub zero_negative_speeds: bool,
    pub passed: bool,
}

/// Validates conservation, continuity, and monotonicity invariants across all ticks in a `CausalReplayReport`.
pub fn audit_causal_replay_invariants(
    graph: &RoadGraph,
    report: &CausalReplayReport,
) -> DfResult<ReplayAuditChecklist> {
    if report.ticks.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "cannot audit empty CausalReplayReport",
        ));
    }

    let mut timestamps_strictly_increasing = true;
    let mut cumulative_time_monotonic = true;
    let mut cumulative_toll_monotonic = true;
    let mut zero_negative_speeds = true;

    for i in 0..report.ticks.len() {
        let cur = &report.ticks[i];
        if !cur.speed_mps.is_finite() || cur.speed_mps < 0.0 {
            zero_negative_speeds = false;
        }
        if i > 0 {
            let prev = &report.ticks[i - 1];
            if cur.epoch_sec <= prev.epoch_sec {
                timestamps_strictly_increasing = false;
            }
            if cur.cumulative_elapsed_sec < prev.cumulative_elapsed_sec {
                cumulative_time_monotonic = false;
            }
            if cur.cumulative_toll_cents < prev.cumulative_toll_cents {
                cumulative_toll_monotonic = false;
            }
        }
    }

    let mut final_edges_valid_in_graph = !report.final_route_edges.is_empty();
    let mut edge_connectivity_continuous = true;
    for (idx, &eid) in report.final_route_edges.iter().enumerate() {
        let Some(edge) = graph.edges.get(eid as usize) else {
            final_edges_valid_in_graph = false;
            edge_connectivity_continuous = false;
            break;
        };
        if idx > 0 {
            let prev_edge = &graph.edges[report.final_route_edges[idx - 1] as usize];
            if prev_edge.to_node != edge.from_node {
                edge_connectivity_continuous = false;
            }
        }
    }

    let passed = timestamps_strictly_increasing
        && cumulative_time_monotonic
        && cumulative_toll_monotonic
        && final_edges_valid_in_graph
        && edge_connectivity_continuous
        && zero_negative_speeds;

    Ok(ReplayAuditChecklist {
        trip_id: report.trip_id.clone(),
        timestamps_strictly_increasing,
        cumulative_time_monotonic,
        cumulative_toll_monotonic,
        final_edges_valid_in_graph,
        edge_connectivity_continuous,
        zero_negative_speeds,
        passed,
    })
}
