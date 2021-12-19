use serde::{Deserialize, Serialize};

use df_core::VehicleProfile;
use df_osm::{RoadClass, RoadGraph, seattle_bridge_and_tunnel_catalog};

use crate::state::RouteAlternative;

/// Per-segment hazard or clearance observation surfaced during accessibility & commercial audit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccessibilityFinding {
    pub edge_id: u32,
    pub edge_name: String,
    pub severity: String,
    pub category: String,
    pub detail: String,
}

/// Complete accessibility and physical envelope audit report for a candidate `RouteAlternative`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteAccessibilityAudit {
    pub route_id: String,
    pub compliant_for_vehicle: bool,
    pub max_grade_percent: f64,
    pub steepest_edge_name: String,
    pub bridge_crossings_checked: usize,
    pub safe_wait_nodes_verified: usize,
    pub hazard_count: usize,
    pub clearance_warnings: usize,
    pub findings: Vec<AccessibilityFinding>,
}

/// Audits a route against wheelchair slope caps, vehicle height/weight envelopes, bridge restrictions,
/// and accessible safe-waiting infrastructure.
pub fn audit_route_accessibility(
    graph: &RoadGraph,
    route: &RouteAlternative,
    vehicle: &VehicleProfile,
) -> RouteAccessibilityAudit {
    let mut findings = Vec::new();
    let mut max_grade = 0.0_f64;
    let mut steepest_edge_name = String::from("None");
    let mut bridge_crossings_checked = 0usize;
    let mut clearance_warnings = 0usize;
    let mut compliant = true;
    let catalog = seattle_bridge_and_tunnel_catalog();

    for &eid in &route.edge_ids {
        let Some(edge) = graph.edges.get(eid as usize) else {
            continue;
        };

        let abs_grade = edge.access.grade_percent.abs();
        if abs_grade >= max_grade {
            max_grade = abs_grade;
            steepest_edge_name = edge.name.clone();
        }

        let wheelchair_mode =
            vehicle.wheelchair_accessible_required || vehicle.class.requires_accessible_curb();
        if wheelchair_mode && abs_grade > vehicle.max_grade_percent.min(8.33) {
            compliant = false;
            clearance_warnings += 1;
            findings.push(AccessibilityFinding {
                edge_id: eid,
                edge_name: edge.name.clone(),
                severity: "warning".to_string(),
                category: "wheelchair_grade".to_string(),
                detail: format!("Grade {abs_grade:.1}% exceeds accessible continuous ramp limit"),
            });
        } else if abs_grade > 7.5 {
            findings.push(AccessibilityFinding {
                edge_id: eid,
                edge_name: edge.name.clone(),
                severity: "advisory".to_string(),
                category: "steep_grade".to_string(),
                detail: format!("Steep segment grade {abs_grade:.1}% affects energy and braking"),
            });
        }

        if let Some(h_lim) = edge.access.max_height_m
            && vehicle.height_m > h_lim
        {
            compliant = false;
            clearance_warnings += 1;
            findings.push(AccessibilityFinding {
                edge_id: eid,
                edge_name: edge.name.clone(),
                severity: "critical".to_string(),
                category: "height_clearance".to_string(),
                detail: format!(
                    "Vehicle height {:.2}m exceeds posted limit {:.2}m",
                    vehicle.height_m, h_lim
                ),
            });
        }

        if let Some(w_lim) = edge.access.max_weight_tons
            && vehicle.weight_tons > w_lim
        {
            compliant = false;
            clearance_warnings += 1;
            findings.push(AccessibilityFinding {
                edge_id: eid,
                edge_name: edge.name.clone(),
                severity: "critical".to_string(),
                category: "weight_limit".to_string(),
                detail: format!(
                    "Vehicle weight {:.1}t exceeds posted bridge limit {:.1}t",
                    vehicle.weight_tons, w_lim
                ),
            });
        }

        if edge.is_bridge || edge.is_tunnel {
            bridge_crossings_checked += 1;
            let lower_name = edge.name.to_ascii_lowercase();
            for item in &catalog {
                let prefix = item
                    .display_name
                    .to_ascii_lowercase()
                    .chars()
                    .take(5)
                    .collect::<String>();
                if lower_name.contains(&prefix) {
                    let (ok, reason) = item.permits_vehicle(vehicle, 0.0);
                    if !ok {
                        compliant = false;
                        clearance_warnings += 1;
                        findings.push(AccessibilityFinding {
                            edge_id: eid,
                            edge_name: edge.name.clone(),
                            severity: "critical".to_string(),
                            category: "structure_restriction".to_string(),
                            detail: reason.unwrap_or_else(|| {
                                format!("Restricted by {} envelope", item.display_name)
                            }),
                        });
                    }
                }
            }
        }

        if edge.class == RoadClass::Ferry && wheelchair_mode {
            findings.push(AccessibilityFinding {
                edge_id: eid,
                edge_name: edge.name.clone(),
                severity: "info".to_string(),
                category: "ferry_accessibility".to_string(),
                detail: "Confirm ADA elevator boarding lane 20 minutes prior to ferry sailing"
                    .to_string(),
            });
        }
    }

    let safe_wait_nodes_verified = route
        .waiting_stops
        .iter()
        .filter(|ws| {
            graph
                .nodes
                .get(ws.node_id as usize)
                .is_some_and(|n| n.safe_waiting_allowed)
        })
        .count();

    if route.waiting_stops.len() > safe_wait_nodes_verified {
        compliant = false;
        clearance_warnings += route.waiting_stops.len() - safe_wait_nodes_verified;
        findings.push(AccessibilityFinding {
            edge_id: 0,
            edge_name: "Waiting Staging".to_string(),
            severity: "critical".to_string(),
            category: "non_fifo_wait".to_string(),
            detail: "Waiting stop selected at node without verified safe staging refuge"
                .to_string(),
        });
    }

    RouteAccessibilityAudit {
        route_id: route.route_id.clone(),
        compliant_for_vehicle: compliant,
        max_grade_percent: max_grade,
        steepest_edge_name,
        bridge_crossings_checked,
        safe_wait_nodes_verified,
        hazard_count: findings.len(),
        clearance_warnings,
        findings,
    }
}
