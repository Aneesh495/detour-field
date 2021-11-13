use serde::{Deserialize, Serialize};

use df_core::{VehicleClass, VehicleProfile, signed_turn_angle_deg};

use crate::access::RoadClass;
use crate::compiler::RoadEdge;

/// Swept-path and intersection clearance audit for turning vehicles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnGeometryAudit {
    pub from_edge: u32,
    pub to_edge: u32,
    pub turn_angle_deg: f64,
    pub swept_clearance_ok: bool,
    pub geometric_delay_sec: f64,
    pub advisory_note: Option<String>,
}

/// Evaluates whether `vehicle` can safely negotiate the turn from `from_edge` onto `to_edge`
/// given lane counts, road hierarchy, and turn sharpness.
pub fn audit_turn_geometry(
    from_edge: &RoadEdge,
    to_edge: &RoadEdge,
    vehicle: &VehicleProfile,
) -> TurnGeometryAudit {
    let angle = signed_turn_angle_deg(from_edge.end_bearing_deg, to_edge.start_bearing_deg);
    let abs_a = angle.abs();

    let min_width_lanes = from_edge.lanes.min(to_edge.lanes);
    let tight_corner = abs_a > 105.0 && min_width_lanes <= 1;
    let sharp_uturn_heavy = abs_a > 145.0 && vehicle.class.is_heavy();
    let onto_narrow_local = matches!(to_edge.class, RoadClass::Service | RoadClass::Residential)
        && vehicle.class == VehicleClass::Heavy5Axle
        && abs_a > 75.0;

    let swept_clearance_ok = !(sharp_uturn_heavy || onto_narrow_local);

    let mut delay = if abs_a < 20.0 {
        0.5
    } else if angle < -20.0 && abs_a <= 135.0 {
        9.0
    } else if angle > 20.0 && abs_a <= 135.0 {
        4.5
    } else {
        16.0
    };

    if tight_corner && vehicle.class.is_heavy() {
        delay += 6.0;
    }

    let advisory_note = if !swept_clearance_ok {
        Some(format!(
            "Swept turning radius insufficient for {:?} onto {}",
            vehicle.class, to_edge.name
        ))
    } else if tight_corner {
        Some(format!(
            "Tight corner ({abs_a:.0} deg) onto {}",
            to_edge.name
        ))
    } else {
        None
    };

    TurnGeometryAudit {
        from_edge: from_edge.id,
        to_edge: to_edge.id,
        turn_angle_deg: angle,
        swept_clearance_ok,
        geometric_delay_sec: delay,
        advisory_note,
    }
}
