use serde::{Deserialize, Serialize};

use df_core::{AmbientConditions, Drivetrain, VehicleProfile, estimate_detailed_segment_energy};
use df_osm::RoadGraph;

use crate::state::RouteAlternative;

/// Battery / fuel reserve check along a candidate route under ambient thermal conditions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnergyReserveAudit {
    pub route_id: String,
    pub drivetrain: Drivetrain,
    pub net_energy_kwh: f64,
    pub total_regen_kwh: f64,
    pub total_hvac_kwh: f64,
    pub total_co2_kg: f64,
    pub starting_battery_kwh: f64,
    pub ending_battery_kwh: f64,
    pub reserve_margin_ok: bool,
}

pub fn audit_route_energy_reserve(
    graph: &RoadGraph,
    route: &RouteAlternative,
    vehicle: &VehicleProfile,
    starting_kwh: f64,
    min_reserve_kwh: f64,
    ambient: AmbientConditions,
) -> EnergyReserveAudit {
    let mut net_wh = 0.0;
    let mut regen_wh = 0.0;
    let mut hvac_wh = 0.0;
    let mut co2_g = 0.0;

    for &eid in &route.edge_ids {
        if let Some(edge) = graph.edges.get(eid as usize) {
            let est = estimate_detailed_segment_energy(
                vehicle,
                edge.length_m,
                edge.base_speed_mps * 0.85,
                edge.access.grade_percent,
                edge.class.base_stop_factor(),
                ambient,
            );
            net_wh += est.total_wh.0;
            regen_wh += est.regen_recovered_wh;
            hvac_wh += est.hvac_aux_wh;
            co2_g += est.co2_grams.0;
        }
    }

    let net_kwh = net_wh / 1000.0;
    let ending_kwh = (starting_kwh - net_kwh).max(0.0);
    EnergyReserveAudit {
        route_id: route.route_id.clone(),
        drivetrain: vehicle.drivetrain,
        net_energy_kwh: net_kwh,
        total_regen_kwh: regen_wh / 1000.0,
        total_hvac_kwh: hvac_wh / 1000.0,
        total_co2_kg: co2_g / 1000.0,
        starting_battery_kwh: starting_kwh,
        ending_battery_kwh: ending_kwh,
        reserve_margin_ok: ending_kwh >= min_reserve_kwh,
    }
}
