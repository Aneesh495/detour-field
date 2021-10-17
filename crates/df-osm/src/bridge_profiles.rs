use serde::{Deserialize, Serialize};

use df_core::VehicleProfile;

/// Structural clearance and operational wind/hazmat policy for a major bridge or tunnel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructureOperationalProfile {
    pub structure_id: String,
    pub display_name: String,
    pub is_floating_bridge: bool,
    pub is_tunnel: bool,
    pub vertical_clearance_m: f64,
    pub max_gross_weight_tons: f64,
    pub wind_closure_threshold_mph: Option<f64>,
    pub hazmat_permitted: bool,
    pub tolled_facility_id: Option<String>,
}

impl StructureOperationalProfile {
    pub fn permits_vehicle(
        &self,
        vehicle: &VehicleProfile,
        wind_mph: f64,
    ) -> (bool, Option<String>) {
        if vehicle.height_m > self.vertical_clearance_m {
            return (
                false,
                Some(format!(
                    "height {:.2}m exceeds {} clearance {:.2}m",
                    vehicle.height_m, self.display_name, self.vertical_clearance_m
                )),
            );
        }
        if vehicle.weight_tons > self.max_gross_weight_tons {
            return (
                false,
                Some(format!(
                    "weight {:.1}t exceeds {} cap {:.1}t",
                    vehicle.weight_tons, self.display_name, self.max_gross_weight_tons
                )),
            );
        }
        if vehicle.carries_hazmat && !self.hazmat_permitted {
            return (
                false,
                Some(format!("hazmat prohibited through {}", self.display_name)),
            );
        }
        if let Some(thresh) = self.wind_closure_threshold_mph
            && wind_mph >= thresh
        {
            return (
                false,
                Some(format!(
                    "wind gust {:.0} mph exceeds {} threshold {:.0} mph",
                    wind_mph, self.display_name, thresh
                )),
            );
        }
        (true, None)
    }
}

/// Returns the catalog of major Puget Sound crossings and tunnels.
pub fn seattle_bridge_and_tunnel_catalog() -> Vec<StructureOperationalProfile> {
    vec![
        StructureOperationalProfile {
            structure_id: "sr520-floating-bridge".to_string(),
            display_name: "SR 520 Evergreen Point Floating Bridge".to_string(),
            is_floating_bridge: true,
            is_tunnel: false,
            vertical_clearance_m: 4.9,
            max_gross_weight_tons: 45.0,
            wind_closure_threshold_mph: Some(55.0),
            hazmat_permitted: true,
            tolled_facility_id: Some("wsdot-sr520-bridge".to_string()),
        },
        StructureOperationalProfile {
            structure_id: "i90-floating-bridge-tunnel".to_string(),
            display_name: "I-90 Lacey V. Murrow Bridge & Mount Baker Tunnel".to_string(),
            is_floating_bridge: true,
            is_tunnel: true,
            vertical_clearance_m: 4.45,
            max_gross_weight_tons: 45.0,
            wind_closure_threshold_mph: Some(60.0),
            hazmat_permitted: false,
            tolled_facility_id: None,
        },
        StructureOperationalProfile {
            structure_id: "i5-ship-canal-bridge".to_string(),
            display_name: "I-5 Ship Canal Bridge & Express Deck".to_string(),
            is_floating_bridge: false,
            is_tunnel: false,
            vertical_clearance_m: 4.75,
            max_gross_weight_tons: 45.0,
            wind_closure_threshold_mph: None,
            hazmat_permitted: true,
            tolled_facility_id: None,
        },
        StructureOperationalProfile {
            structure_id: "sr99-tunnel".to_string(),
            display_name: "SR 99 Alaskan Way Viaduct Replacement Tunnel".to_string(),
            is_floating_bridge: false,
            is_tunnel: true,
            vertical_clearance_m: 4.42,
            max_gross_weight_tons: 40.0,
            wind_closure_threshold_mph: None,
            hazmat_permitted: false,
            tolled_facility_id: Some("wsdot-sr99-tunnel".to_string()),
        },
    ]
}
