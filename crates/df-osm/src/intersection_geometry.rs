use serde::{Deserialize, Serialize};

use df_core::{LatLon, VehicleProfile, signed_turn_angle_deg};

use crate::access::RoadClass;
use crate::compiler::RoadGraph;

/// Physical intersection geometry audit assessing swept-path truck feasibility and ADA crossings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JunctionGeometryReport {
    pub node_id: u32,
    pub position: LatLon,
    pub incoming_degree: usize,
    pub outgoing_degree: usize,
    pub min_curb_radius_m: f64,
    pub sharp_turn_pairs: usize,
    pub truck_swept_path_ok: bool,
    pub accessible_crossing_ready: bool,
    pub signalized: bool,
}

/// Summary counts across all multi-degree junctions in `RoadGraph`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetworkJunctionSummary {
    pub evaluated_junctions: usize,
    pub signalized_junctions: usize,
    pub sharp_geometry_warnings: usize,
    pub ada_ready_junctions: usize,
    pub mean_curb_radius_m: f64,
    pub junctions: Vec<JunctionGeometryReport>,
}

fn estimate_curb_radius_m(in_class: RoadClass, out_class: RoadClass, abs_angle_deg: f64) -> f64 {
    let base_r = match (in_class, out_class) {
        (RoadClass::Motorway | RoadClass::MotorwayLink, _)
        | (_, RoadClass::Motorway | RoadClass::MotorwayLink) => 22.0,
        (RoadClass::Trunk | RoadClass::Primary, _) | (_, RoadClass::Trunk | RoadClass::Primary) => {
            12.5
        }
        (RoadClass::Secondary | RoadClass::Tertiary, _)
        | (_, RoadClass::Secondary | RoadClass::Tertiary) => 9.0,
        _ => 6.0,
    };
    // Very acute turns (>105 deg deflection) tighten effective curb fillet radius.
    if abs_angle_deg > 105.0 {
        base_r * 0.65
    } else if abs_angle_deg < 35.0 {
        base_r * 1.4
    } else {
        base_r
    }
}

/// Evaluates intersection turning radii, swept-path compliance for `vehicle`, and ADA staging readiness.
pub fn audit_network_junctions(
    graph: &RoadGraph,
    vehicle: &VehicleProfile,
) -> NetworkJunctionSummary {
    let mut reports = Vec::new();
    let mut signalized_junctions = 0usize;
    let mut sharp_geometry_warnings = 0usize;
    let mut ada_ready_junctions = 0usize;
    let mut radius_sum = 0.0;

    for node in &graph.nodes {
        let idx = node.id as usize;
        let inc = &graph.incoming_edges[idx];
        let out = &graph.outgoing_edges[idx];
        if inc.is_empty() && out.is_empty() {
            continue;
        }
        if node.is_signalized {
            signalized_junctions += 1;
        }
        if node.safe_waiting_allowed {
            ada_ready_junctions += 1;
        }

        let mut min_radius = 30.0_f64;
        let mut sharp_pairs = 0usize;
        for &eid_in in inc {
            let e_in = &graph.edges[eid_in as usize];
            for &eid_out in out {
                let e_out = &graph.edges[eid_out as usize];
                if e_in.from_node == e_out.to_node {
                    continue;
                }
                let ang =
                    signed_turn_angle_deg(e_in.end_bearing_deg, e_out.start_bearing_deg).abs();
                if ang > 105.0 {
                    sharp_pairs += 1;
                }
                let r = estimate_curb_radius_m(e_in.class, e_out.class, ang);
                if r < min_radius {
                    min_radius = r;
                }
            }
        }

        let required_r = if vehicle.class.is_heavy() { 10.5 } else { 5.0 };
        let truck_swept_path_ok = min_radius >= required_r;
        if !truck_swept_path_ok || sharp_pairs > 0 {
            sharp_geometry_warnings += 1;
        }
        radius_sum += min_radius;

        reports.push(JunctionGeometryReport {
            node_id: node.id,
            position: node.pos,
            incoming_degree: inc.len(),
            outgoing_degree: out.len(),
            min_curb_radius_m: min_radius,
            sharp_turn_pairs: sharp_pairs,
            truck_swept_path_ok,
            accessible_crossing_ready: node.safe_waiting_allowed,
            signalized: node.is_signalized,
        });
    }

    let evaluated = reports.len().max(1);
    NetworkJunctionSummary {
        evaluated_junctions: reports.len(),
        signalized_junctions,
        sharp_geometry_warnings,
        ada_ready_junctions,
        mean_curb_radius_m: radius_sum / evaluated as f64,
        junctions: reports,
    }
}
