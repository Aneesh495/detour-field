use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::access::RoadClass;
use crate::compiler::{RoadEdge, RoadGraph};

/// Highway Capacity Manual style Level-of-Service grade (`A` free-flow to `F` forced queue).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LevelOfServiceGrade {
    A,
    B,
    C,
    D,
    E,
    F,
}

impl LevelOfServiceGrade {
    pub fn from_vc_ratio(vc_ratio: f64) -> Self {
        if vc_ratio < 0.35 {
            Self::A
        } else if vc_ratio < 0.55 {
            Self::B
        } else if vc_ratio < 0.75 {
            Self::C
        } else if vc_ratio < 0.90 {
            Self::D
        } else if vc_ratio < 1.00 {
            Self::E
        } else {
            Self::F
        }
    }
}

/// Aggregated structural and congestion-resilience metrics for a named corridor in `RoadGraph`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CorridorTelemetryMetrics {
    pub corridor_name: String,
    pub directed_edge_count: usize,
    pub total_length_km: f64,
    pub min_lanes: u8,
    pub max_lanes: u8,
    pub lane_drop_bottlenecks: usize,
    pub bridge_segments: usize,
    pub tolled_segments: usize,
    pub signal_density_per_km: f64,
    pub estimated_peak_los: LevelOfServiceGrade,
}

fn canonical_corridor_key(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "Unnamed Local".to_string();
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains("520") {
        "SR 520 Corridor".to_string()
    } else if low.contains("i-90") || low.contains("i 90") {
        "I-90 Floating Bridge".to_string()
    } else if low.contains("i-5") || low.contains("i 5") {
        "I-5 Express & Mainline".to_string()
    } else if low.contains("405") {
        "I-405 Eastside".to_string()
    } else {
        trimmed.to_string()
    }
}

fn peak_vc_proxy(edges: &[&RoadEdge], lane_drops: usize) -> f64 {
    let mut base = 0.45_f64;
    if edges.iter().any(|e| e.class == RoadClass::Motorway) {
        base += 0.25;
    }
    if edges.iter().any(|e| e.is_bridge) {
        base += 0.12;
    }
    if lane_drops > 0 {
        base += 0.14;
    }
    base.clamp(0.1, 1.15)
}

/// Evaluates bottleneck lane drops, signal density, and peak level-of-service per corridor.
pub fn analyze_network_corridors(graph: &RoadGraph) -> Vec<CorridorTelemetryMetrics> {
    let mut groups: HashMap<String, Vec<&RoadEdge>> = HashMap::new();
    for edge in &graph.edges {
        groups
            .entry(canonical_corridor_key(&edge.name))
            .or_default()
            .push(edge);
    }

    let mut out = Vec::with_capacity(groups.len());
    for (corridor_name, edges) in groups {
        let total_m: f64 = edges.iter().map(|e| e.length_m).sum();
        let total_km = (total_m / 1000.0).max(0.01);
        let min_lanes = edges.iter().map(|e| e.lanes).min().unwrap_or(1);
        let max_lanes = edges.iter().map(|e| e.lanes).max().unwrap_or(1);

        let mut lane_drop_bottlenecks = 0usize;
        for e in &edges {
            for &turn_id in &graph.outgoing_turns[e.id as usize] {
                let next_eid = graph.turn_arcs[turn_id as usize].to_edge as usize;
                let next_e = &graph.edges[next_eid];
                if next_e.lanes < e.lanes {
                    lane_drop_bottlenecks += 1;
                }
            }
        }

        let bridge_segments = edges.iter().filter(|e| e.is_bridge).count();
        let tolled_segments = edges
            .iter()
            .filter(|e| e.toll_facility_id.is_some())
            .count();
        let signal_nodes = edges
            .iter()
            .filter(|e| graph.nodes[e.to_node as usize].is_signalized)
            .count();
        let signal_density_per_km = signal_nodes as f64 / total_km;
        let vc = peak_vc_proxy(&edges, lane_drop_bottlenecks);

        out.push(CorridorTelemetryMetrics {
            corridor_name,
            directed_edge_count: edges.len(),
            total_length_km: total_km,
            min_lanes,
            max_lanes,
            lane_drop_bottlenecks,
            bridge_segments,
            tolled_segments,
            signal_density_per_km,
            estimated_peak_los: LevelOfServiceGrade::from_vc_ratio(vc),
        });
    }

    out.sort_by(|a, b| {
        b.total_length_km
            .total_cmp(&a.total_length_km)
            .then_with(|| a.corridor_name.cmp(&b.corridor_name))
    });
    out
}
