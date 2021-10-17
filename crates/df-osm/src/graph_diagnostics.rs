use serde::{Deserialize, Serialize};

use crate::compiler::RoadGraph;

/// Topological health report for a compiled `RoadGraph`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphDiagnosticsReport {
    pub node_count: usize,
    pub edge_count: usize,
    pub turn_arc_count: usize,
    pub scc_count: usize,
    pub largest_scc_nodes: usize,
    pub dead_end_nodes: usize,
    pub isolated_nodes: usize,
    pub conditional_turn_arcs: usize,
    pub tolled_edges: usize,
    pub ferry_edges: usize,
    pub reversible_edges: usize,
}

/// Runs Tarjan's strongly-connected-components algorithm and structural diagnostics on `graph`.
pub fn diagnose_road_graph(graph: &RoadGraph) -> GraphDiagnosticsReport {
    let n = graph.nodes.len();
    let dead_end_nodes = graph
        .outgoing_edges
        .iter()
        .filter(|outs| outs.is_empty())
        .count();
    let isolated_nodes = (0..n)
        .filter(|&i| graph.outgoing_edges[i].is_empty() && graph.incoming_edges[i].is_empty())
        .count();
    let conditional_turn_arcs = graph
        .turn_arcs
        .iter()
        .filter(|a| a.conditional_block_window.is_some())
        .count();
    let tolled_edges = graph
        .edges
        .iter()
        .filter(|e| e.toll_facility_id.is_some())
        .count();
    let ferry_edges = graph
        .edges
        .iter()
        .filter(|e| e.ferry_route_id.is_some())
        .count();
    let reversible_edges = graph
        .edges
        .iter()
        .filter(|e| e.tidal_rule.is_some())
        .count();

    // Iterative Tarjan SCC so large real-world OSM graphs never risk stack overflow.
    let mut index_counter = 0usize;
    let mut indices = vec![usize::MAX; n];
    let mut lowlink = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut tarjan_stack = Vec::new();
    let mut sccs = Vec::new();

    for start in 0..n {
        if indices[start] != usize::MAX {
            continue;
        }
        let mut call_stack: Vec<(usize, usize)> = vec![(start, 0)];
        indices[start] = index_counter;
        lowlink[start] = index_counter;
        index_counter += 1;
        on_stack[start] = true;
        tarjan_stack.push(start);

        while let Some((v, adj_pos)) = call_stack.pop() {
            let outs = &graph.outgoing_edges[v];
            if adj_pos < outs.len() {
                call_stack.push((v, adj_pos + 1));
                let w = graph.edges[outs[adj_pos] as usize].to_node as usize;
                if indices[w] == usize::MAX {
                    indices[w] = index_counter;
                    lowlink[w] = index_counter;
                    index_counter += 1;
                    on_stack[w] = true;
                    tarjan_stack.push(w);
                    call_stack.push((w, 0));
                } else if on_stack[w] {
                    lowlink[v] = lowlink[v].min(indices[w]);
                }
            } else {
                if let Some(&(parent, _)) = call_stack.last() {
                    lowlink[parent] = lowlink[parent].min(lowlink[v]);
                }
                if lowlink[v] == indices[v] {
                    let mut size = 0usize;
                    while let Some(w) = tarjan_stack.pop() {
                        on_stack[w] = false;
                        size += 1;
                        if w == v {
                            break;
                        }
                    }
                    sccs.push(size);
                }
            }
        }
    }

    let largest_scc_nodes = sccs.iter().copied().max().unwrap_or(0);
    GraphDiagnosticsReport {
        node_count: n,
        edge_count: graph.edges.len(),
        turn_arc_count: graph.turn_arcs.len(),
        scc_count: sccs.len(),
        largest_scc_nodes,
        dead_end_nodes,
        isolated_nodes,
        conditional_turn_arcs,
        tolled_edges,
        ferry_edges,
        reversible_edges,
    }
}
