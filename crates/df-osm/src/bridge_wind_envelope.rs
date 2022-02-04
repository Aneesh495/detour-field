use serde::{Deserialize, Serialize};

use df_core::VehicleProfile;

use crate::bridge_profiles::{StructureOperationalProfile, seattle_bridge_and_tunnel_catalog};

/// Evaluated wind restriction status across one bridge crossing under gust conditions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BridgeWindStatus {
    pub structure_id: String,
    pub display_name: String,
    pub wind_gust_mph: f64,
    pub open_to_vehicle: bool,
    pub advisory_speed_cap_mph: Option<f64>,
    pub restriction_reason: Option<String>,
}

/// Evaluates progressive wind gust speed caps & closures on Seattle floating/suspension structures.
pub fn evaluate_bridge_wind_envelope(
    profile: &StructureOperationalProfile,
    vehicle: &VehicleProfile,
    sustained_wind_mph: f64,
    gust_wind_mph: f64,
) -> BridgeWindStatus {
    let eff_wind = sustained_wind_mph.max(gust_wind_mph * 0.92).max(0.0);
    let (permitted, base_reason) = profile.permits_vehicle(vehicle, eff_wind);

    // High-profile freight vehicles face earlier progressive wind speed caps before full closure.
    let high_profile = vehicle.height_m > 2.6 || vehicle.class.is_heavy();
    let advisory_speed_cap_mph = if !permitted {
        Some(0.0)
    } else if profile.is_floating_bridge && eff_wind >= 40.0 && high_profile {
        Some(35.0)
    } else if profile.is_floating_bridge && eff_wind >= 35.0 {
        Some(45.0)
    } else {
        None
    };

    BridgeWindStatus {
        structure_id: profile.structure_id.clone(),
        display_name: profile.display_name.clone(),
        wind_gust_mph: gust_wind_mph,
        open_to_vehicle: permitted,
        advisory_speed_cap_mph,
        restriction_reason: base_reason,
    }
}

/// Evaluates all Seattle catalog bridges/tunnels simultaneously under storm gust telemetry.
pub fn evaluate_region_storm_crossings(
    vehicle: &VehicleProfile,
    sustained_wind_mph: f64,
    gust_wind_mph: f64,
) -> Vec<BridgeWindStatus> {
    seattle_bridge_and_tunnel_catalog()
        .into_iter()
        .map(|s| evaluate_bridge_wind_envelope(&s, vehicle, sustained_wind_mph, gust_wind_mph))
        .collect()
}
