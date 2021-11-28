use serde::{Deserialize, Serialize};

use df_core::{EpochSec, TravelConstraints, VehicleProfile};

/// Curated regional demonstration scenario preset illustrating Detour Field's distinct capabilities.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionalScenarioPreset {
    pub preset_id: String,
    pub title: String,
    pub summary: String,
    pub origin_landmark_id: String,
    pub dest_landmark_id: String,
    pub constraints: TravelConstraints,
}

pub fn seattle_scenario_presets() -> Vec<RegionalScenarioPreset> {
    let base_dep: EpochSec = 1_768_488_000; // Thu 2026-01-15 06:40 PST

    let mut hazmat_truck = VehicleProfile::freight_box_truck();
    hazmat_truck.carries_hazmat = true;

    let mut no_tag = VehicleProfile::passenger_ev();
    no_tag.has_toll_transponder = false;

    vec![
        RegionalScenarioPreset {
            preset_id: "sr520-before-boundary".to_string(),
            title: "SR 520 Shoulder Toll (06:40 PST Clear)".to_string(),
            summary: "Before 07:00 peak tariff and WZDX lane closure, SR 520 Bridge ($2.45) is the rational choice.".to_string(),
            origin_landmark_id: "downtown-seattle".to_string(),
            dest_landmark_id: "bellevue-dt".to_string(),
            constraints: TravelConstraints {
                departure_epoch: base_dep,
                desired_arrival_epoch: Some(base_dep + 1100),
                toll_weight: 0.35,
                risk_weight: 1.8,
                ..Default::default()
            },
        },
        RegionalScenarioPreset {
            preset_id: "sr520-after-boundary".to_string(),
            title: "07:05 PST Peak Toll + WZDX Detour".to_string(),
            summary: "SR 520 peak toll ($4.50) plus official WZDX right-lane closure flips optimal route to I-90 Floating Bridge.".to_string(),
            origin_landmark_id: "downtown-seattle".to_string(),
            dest_landmark_id: "bellevue-dt".to_string(),
            constraints: TravelConstraints {
                departure_epoch: base_dep + 1500,
                desired_arrival_epoch: Some(base_dep + 2600),
                toll_weight: 0.35,
                risk_weight: 1.8,
                ..Default::default()
            },
        },
        RegionalScenarioPreset {
            preset_id: "wheelchair-accessible-grade".to_string(),
            title: "Wheelchair Van (8.5% Max Grade)".to_string(),
            summary: "Filters steep hill approaches and prioritizes accessible curb-friendly arterials.".to_string(),
            origin_landmark_id: "downtown-seattle".to_string(),
            dest_landmark_id: "uw-montlake".to_string(),
            constraints: TravelConstraints {
                departure_epoch: base_dep + 1500,
                desired_arrival_epoch: Some(base_dep + 2700),
                vehicle: VehicleProfile::wheelchair_van(),
                ..Default::default()
            },
        },
        RegionalScenarioPreset {
            preset_id: "pay-by-mail-toll-cap".to_string(),
            title: "Zero-Toll Cap (Pay-By-Mail Avoided)".to_string(),
            summary: "Strict max_toll_cents=0 enforces zero-toll legal path even when SR 520 is clear.".to_string(),
            origin_landmark_id: "downtown-seattle".to_string(),
            dest_landmark_id: "bellevue-dt".to_string(),
            constraints: TravelConstraints {
                departure_epoch: base_dep,
                desired_arrival_epoch: Some(base_dep + 1500),
                max_toll_cents: Some(0),
                vehicle: no_tag,
                ..Default::default()
            },
        },
        RegionalScenarioPreset {
            preset_id: "ferry-nonfifo-staging".to_string(),
            title: "Colman Dock -> Bainbridge Ferry (Non-FIFO)".to_string(),
            summary: "Models discrete sailing departure table, 300s boarding cutoff, and safe terminal staging wait.".to_string(),
            origin_landmark_id: "colman-dock".to_string(),
            dest_landmark_id: "bainbridge".to_string(),
            constraints: TravelConstraints {
                departure_epoch: base_dep,
                desired_arrival_epoch: Some(base_dep + 5400),
                avoid_ferries: false,
                ..Default::default()
            },
        },
        RegionalScenarioPreset {
            preset_id: "freight-hazmat-clearance".to_string(),
            title: "Freight 3-Axle Hazmat Compliance".to_string(),
            summary: "Applies 3.85m vertical clearance, 14.5t axle weight, and commercial toll multiplier.".to_string(),
            origin_landmark_id: "downtown-seattle".to_string(),
            dest_landmark_id: "bellevue-dt".to_string(),
            constraints: TravelConstraints {
                departure_epoch: base_dep + 1500,
                desired_arrival_epoch: Some(base_dep + 2900),
                vehicle: hazmat_truck,
                ..Default::default()
            },
        },
    ]
}
