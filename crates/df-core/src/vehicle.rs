use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult};
use crate::time::EpochSec;

/// Vehicle toll & legal access classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VehicleClass {
    Passenger2Axle,
    Motorcycle,
    LightTruck3Axle,
    Heavy5Axle,
    TransitBus,
    WheelchairAccessibleVan,
}

impl VehicleClass {
    pub fn axle_count(self) -> u8 {
        match self {
            Self::Passenger2Axle | Self::Motorcycle | Self::WheelchairAccessibleVan => 2,
            Self::LightTruck3Axle | Self::TransitBus => 3,
            Self::Heavy5Axle => 5,
        }
    }

    pub fn is_heavy(self) -> bool {
        matches!(
            self,
            Self::LightTruck3Axle | Self::Heavy5Axle | Self::TransitBus
        )
    }

    pub fn requires_accessible_curb(self) -> bool {
        matches!(self, Self::WheelchairAccessibleVan)
    }
}

/// Propulsion type governing fuel/energy estimation and grade regeneration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Drivetrain {
    IceGasoline,
    Hybrid,
    BatteryEv,
}

/// Physical dimensions and legal constraints of a vehicle profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VehicleProfile {
    pub id: String,
    pub class: VehicleClass,
    pub drivetrain: Drivetrain,
    pub height_m: f64,
    pub width_m: f64,
    pub weight_tons: f64,
    pub mass_kg: f64,
    pub drag_area_m2: f64,
    pub rolling_coeff: f64,
    pub powertrain_efficiency: f64,
    pub regen_efficiency: f64,
    pub has_toll_transponder: bool,
    pub has_hov_eligibility: bool,
    pub carries_hazmat: bool,
    pub wheelchair_accessible_required: bool,
    pub max_grade_percent: f64,
}

impl Default for VehicleProfile {
    fn default() -> Self {
        Self::passenger_ev()
    }
}

impl VehicleProfile {
    pub fn passenger_ev() -> Self {
        Self {
            id: "passenger-ev-default".to_string(),
            class: VehicleClass::Passenger2Axle,
            drivetrain: Drivetrain::BatteryEv,
            height_m: 1.55,
            width_m: 1.90,
            weight_tons: 2.1,
            mass_kg: 1950.0,
            drag_area_m2: 0.68,
            rolling_coeff: 0.011,
            powertrain_efficiency: 0.88,
            regen_efficiency: 0.62,
            has_toll_transponder: true,
            has_hov_eligibility: false,
            carries_hazmat: false,
            wheelchair_accessible_required: false,
            max_grade_percent: 20.0,
        }
    }

    pub fn wheelchair_van() -> Self {
        Self {
            id: "wheelchair-accessible-van".to_string(),
            class: VehicleClass::WheelchairAccessibleVan,
            drivetrain: Drivetrain::Hybrid,
            height_m: 2.45,
            width_m: 2.15,
            weight_tons: 3.1,
            mass_kg: 2800.0,
            drag_area_m2: 0.98,
            rolling_coeff: 0.013,
            powertrain_efficiency: 0.48,
            regen_efficiency: 0.35,
            has_toll_transponder: true,
            has_hov_eligibility: false,
            carries_hazmat: false,
            wheelchair_accessible_required: true,
            max_grade_percent: 8.5,
        }
    }

    pub fn freight_box_truck() -> Self {
        Self {
            id: "freight-3axle".to_string(),
            class: VehicleClass::LightTruck3Axle,
            drivetrain: Drivetrain::IceGasoline,
            height_m: 3.85,
            width_m: 2.50,
            weight_tons: 14.5,
            mass_kg: 13_150.0,
            drag_area_m2: 3.40,
            rolling_coeff: 0.015,
            powertrain_efficiency: 0.34,
            regen_efficiency: 0.0,
            has_toll_transponder: true,
            has_hov_eligibility: false,
            carries_hazmat: false,
            wheelchair_accessible_required: false,
            max_grade_percent: 10.0,
        }
    }

    pub fn validate(&self) -> DfResult<()> {
        if self.height_m <= 0.0
            || self.width_m <= 0.0
            || self.weight_tons <= 0.0
            || self.mass_kg <= 0.0
        {
            return Err(DfError::invalid_input(
                "vehicle dimensions and mass must be positive",
            ));
        }
        if !(0.05..=1.0).contains(&self.powertrain_efficiency) {
            return Err(DfError::invalid_input(
                "powertrain_efficiency must be in 0.05..=1.0",
            ));
        }
        if !(0.0..=0.95).contains(&self.regen_efficiency) {
            return Err(DfError::invalid_input(
                "regen_efficiency must be in 0.0..=0.95",
            ));
        }
        if !self.max_grade_percent.is_finite() || self.max_grade_percent <= 0.0 {
            return Err(DfError::invalid_input("max_grade_percent must be positive"));
        }
        Ok(())
    }

    /// Estimates energy consumed in Watt-hours along a segment of given length, speed, grade, and congestion stops.
    pub fn estimate_segment_wh(
        &self,
        length_m: f64,
        speed_mps: f64,
        grade_percent: f64,
        stop_factor: f64,
    ) -> f64 {
        let len = length_m.max(0.0);
        let v = speed_mps.clamp(1.0, 45.0);
        let g = 9.80665;
        let air_density = 1.225;
        let slope = (grade_percent / 100.0).clamp(-0.25, 0.25);

        let f_roll = self.mass_kg * g * self.rolling_coeff;
        let f_aero = 0.5 * air_density * self.drag_area_m2 * v * v;
        let f_grade = self.mass_kg * g * slope;
        let mech_j = (f_roll + f_aero + f_grade) * len;

        // Stop-and-go congestion penalty accounts for repeated kinetic energy acceleration.
        let accel_loss_j = stop_factor.clamp(0.0, 3.0) * 0.5 * self.mass_kg * v * v * (len / 400.0);

        let total_j = if mech_j >= 0.0 {
            (mech_j + accel_loss_j) / self.powertrain_efficiency
        } else {
            let recovered = (-mech_j) * self.regen_efficiency;
            (accel_loss_j / self.powertrain_efficiency) - recovered
        };

        // Clamp regeneration credit so net energy remains realistic over auxiliary draw.
        let aux_wh = (len / v) * 0.35; // ~1.26 kW HVAC/electronics
        ((total_j / 3600.0) + aux_wh).max(-0.5 * aux_wh)
    }
}

/// Traveler preferences and hard constraints governing multi-objective route choice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TravelConstraints {
    pub departure_epoch: EpochSec,
    pub desired_arrival_epoch: Option<EpochSec>,
    pub max_toll_cents: Option<u32>,
    pub avoid_ferries: bool,
    pub avoid_unpaved: bool,
    pub time_weight: f64,
    pub toll_weight: f64,
    pub risk_weight: f64,
    pub energy_weight: f64,
    pub risk_quantile: f64,
    pub max_missed_arrival_prob: Option<f64>,
    pub vehicle: VehicleProfile,
}

impl Default for TravelConstraints {
    fn default() -> Self {
        Self {
            departure_epoch: 1_767_024_000,
            desired_arrival_epoch: None,
            max_toll_cents: None,
            avoid_ferries: false,
            avoid_unpaved: true,
            time_weight: 1.0,
            toll_weight: 0.45,
            risk_weight: 1.6,
            energy_weight: 0.08,
            risk_quantile: 0.90,
            max_missed_arrival_prob: None,
            vehicle: VehicleProfile::default(),
        }
    }
}

impl TravelConstraints {
    pub fn validate(&self) -> DfResult<()> {
        self.vehicle.validate()?;
        if let Some(deadline) = self.desired_arrival_epoch
            && deadline <= self.departure_epoch
        {
            return Err(DfError::invalid_input(
                "desired_arrival_epoch must be strictly after departure_epoch",
            ));
        }
        if !self.time_weight.is_finite()
            || !self.toll_weight.is_finite()
            || !self.risk_weight.is_finite()
            || !self.energy_weight.is_finite()
            || self.time_weight < 0.0
            || self.toll_weight < 0.0
            || self.risk_weight < 0.0
            || self.energy_weight < 0.0
        {
            return Err(DfError::invalid_input(
                "objective weights must be finite and non-negative",
            ));
        }
        if !self.risk_quantile.is_finite() || !(0.50..=0.99).contains(&self.risk_quantile) {
            return Err(DfError::invalid_input(
                "risk_quantile must be in 0.50..=0.99",
            ));
        }
        if let Some(max_p) = self.max_missed_arrival_prob
            && (!max_p.is_finite() || !(0.0..=1.0).contains(&max_p))
        {
            return Err(DfError::invalid_input(
                "max_missed_arrival_prob must be in 0.0..=1.0",
            ));
        }
        Ok(())
    }
}
