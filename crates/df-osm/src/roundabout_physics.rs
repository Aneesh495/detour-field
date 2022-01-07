use serde::{Deserialize, Serialize};

use df_core::VehicleProfile;

use crate::access::RoadClass;
use crate::compiler::{RoadEdge, RoadGraph};

/// Highway Capacity Manual (HCM 7th ed.) gap-acceptance roundabout & unsignalized merge delay result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoundaboutEntryDelay {
    pub circulating_flow_vph: f64,
    pub critical_headway_sec: f64,
    pub follow_up_headway_sec: f64,
    pub entry_capacity_vph: f64,
    pub expected_control_delay_sec: f64,
    pub queue_95th_vehicles: f64,
}

/// Evaluates unsignalized roundabout / ramp-merge control delay via Siegloch / HCM Ch. 22 exponential
/// gap-acceptance model scaled for heavy vehicles and grade penalties.
pub fn evaluate_roundabout_entry_delay(
    circulating_flow_vph: f64,
    approach_demand_vph: f64,
    vehicle: &VehicleProfile,
    approach_grade_percent: f64,
) -> RoundaboutEntryDelay {
    let vc = circulating_flow_vph.clamp(50.0, 2600.0);
    let ve = approach_demand_vph.clamp(20.0, 1800.0);

    let heavy_factor = if vehicle.class.is_heavy() { 1.35 } else { 1.0 };
    let grade_extra = if approach_grade_percent > 2.0 {
        (approach_grade_percent - 2.0) * 0.12
    } else {
        0.0
    };

    // Standard single-lane HCM critical headway t_c = 4.98s, follow-up t_f = 2.61s adjusted.
    let tc = (4.98 * heavy_factor + grade_extra).clamp(4.0, 8.5);
    let tf = (2.61 * heavy_factor).clamp(2.2, 5.0);

    // Siegloch exponential capacity curve: c = A * exp(-B * vc) in veh/h.
    let b = (tc - 0.5 * tf) / 3600.0;
    let entry_capacity_vph = ((3600.0 / tf) * (-b * vc).exp()).max(40.0);

    let x = (ve / entry_capacity_vph).clamp(0.02, 1.35);
    let d1 = (3600.0 / entry_capacity_vph)
        + 900.0
            * 0.25
            * ((x - 1.0) + ((x - 1.0).powi(2) + (3600.0 / entry_capacity_vph) * x / 225.0).sqrt());
    let expected_control_delay_sec = d1.clamp(1.5, 180.0);
    let queue_95th_vehicles = ((ve / 3600.0) * expected_control_delay_sec * 1.9).clamp(0.1, 45.0);

    RoundaboutEntryDelay {
        circulating_flow_vph: vc,
        critical_headway_sec: tc,
        follow_up_headway_sec: tf,
        entry_capacity_vph,
        expected_control_delay_sec,
        queue_95th_vehicles,
    }
}

/// Counts intersection merge / roundabout delay proxies along an entire directed `RoadEdge` path.
pub fn estimate_corridor_merge_delays(
    graph: &RoadGraph,
    edge_ids: &[u32],
    vehicle: &VehicleProfile,
    is_peak_hour: bool,
) -> f64 {
    let base_circ = if is_peak_hour { 1150.0 } else { 420.0 };
    let mut sum_sec = 0.0;
    for &eid in edge_ids {
        let Some(e): Option<&RoadEdge> = graph.edges.get(eid as usize) else {
            continue;
        };
        if matches!(
            e.class,
            RoadClass::Secondary | RoadClass::Tertiary | RoadClass::MotorwayLink
        ) && !graph.nodes[e.to_node as usize].is_signalized
            && graph.incoming_edges[e.to_node as usize].len() >= 2
        {
            let est =
                evaluate_roundabout_entry_delay(base_circ, 380.0, vehicle, e.access.grade_percent);
            sum_sec += est.expected_control_delay_sec * 0.35;
        }
    }
    sum_sec
}
