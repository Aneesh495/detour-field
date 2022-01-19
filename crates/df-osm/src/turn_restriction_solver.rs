use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use df_core::{DfResult, signed_turn_angle_deg};

use crate::compiler::RoadGraph;
use crate::restrictions::TurnRestrictionRule;

/// Structural integrity summary validating how OSM turn restrictions map onto compiled `TurnArc` edges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnRestrictionAuditReport {
    pub total_turn_arcs: usize,
    pub total_restriction_rules: usize,
    pub blocked_turn_arcs: usize,
    pub conditional_turn_arcs: usize,
    pub hov_exempt_turns: usize,
    pub transit_exempt_turns: usize,
    pub uturn_arcs_detected: usize,
    pub isolated_trap_edges: Vec<u32>,
}

/// Audits turn restriction coverage, divided-highway U-turns, and single-exit dead-end traps
/// created when turn bans block all outgoing turns from an edge.
pub fn audit_turn_restrictions_on_graph(
    graph: &RoadGraph,
    rules: &[TurnRestrictionRule],
) -> DfResult<TurnRestrictionAuditReport> {
    let mut conditional_turn_arcs = 0usize;
    let mut hov_exempt_turns = 0usize;
    let mut transit_exempt_turns = 0usize;
    let mut uturn_arcs_detected = 0usize;
    let mut isolated_trap_edges = Vec::new();

    for arc in &graph.turn_arcs {
        if arc.conditional_block_window.is_some() {
            conditional_turn_arcs += 1;
        }
        if arc.except_hov {
            hov_exempt_turns += 1;
        }
        if arc.except_transit {
            transit_exempt_turns += 1;
        }
        if arc.turn_angle_deg.abs() >= 155.0 {
            uturn_arcs_detected += 1;
        }
    }

    // Compare theoretical raw connections vs actual compiled TurnArcs to count permanently banned maneuvers.
    let mut outgoing_raw_count = 0usize;
    for e in &graph.edges {
        let to_n = e.to_node as usize;
        for &next_eid in &graph.outgoing_edges[to_n] {
            let next_e = &graph.edges[next_eid as usize];
            if next_e.to_node != e.from_node || graph.outgoing_edges[to_n].len() == 1 {
                let _ang = signed_turn_angle_deg(e.end_bearing_deg, next_e.start_bearing_deg);
                outgoing_raw_count += 1;
            }
        }
    }
    let blocked_turn_arcs = outgoing_raw_count.saturating_sub(graph.turn_arcs.len());

    // Identify edges with outgoing geometric roads at their destination node yet zero compiled TurnArcs.
    let mut has_turn: HashSet<u32> = HashSet::new();
    for arc in &graph.turn_arcs {
        has_turn.insert(arc.from_edge);
    }
    for e in &graph.edges {
        if !graph.outgoing_edges[e.to_node as usize].is_empty() && !has_turn.contains(&e.id) {
            isolated_trap_edges.push(e.id);
        }
    }

    let mut way_map: HashMap<i64, usize> = HashMap::new();
    for r in rules {
        *way_map.entry(r.from_way_id).or_insert(0) += 1;
    }
    let _unique_restricted_ways = way_map.len();

    Ok(TurnRestrictionAuditReport {
        total_turn_arcs: graph.turn_arcs.len(),
        total_restriction_rules: rules.len(),
        blocked_turn_arcs,
        conditional_turn_arcs,
        hov_exempt_turns,
        transit_exempt_turns,
        uturn_arcs_detected,
        isolated_trap_edges,
    })
}
