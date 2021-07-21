use serde::{Deserialize, Serialize};

use df_core::{
    DepartureSchedule, DfError, DfResult, EpochSec, LocalClock, TimeWindow, TimeZoneRule,
    VehicleClass, VehicleProfile,
};

/// Time-of-day toll band within a facility tariff schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TollBand {
    pub label: String,
    pub window: TimeWindow,
    pub passenger_transponder_cents: u32,
    pub pay_by_mail_surcharge_cents: u32,
}

/// Official toll schedule with effective date bounds and vehicle class multipliers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TollSchedule {
    pub facility_id: String,
    pub facility_name: String,
    pub source_reference: String,
    pub effective_from_yyyymmdd: u32,
    pub effective_until_yyyymmdd: Option<u32>,
    pub timezone: TimeZoneRule,
    pub hov_exempt: bool,
    pub bands: Vec<TollBand>,
    pub default_off_peak_cents: u32,
}

impl TollSchedule {
    /// Checks if the schedule is effective on the local date of `epoch_sec`.
    pub fn is_effective_at(&self, epoch_sec: EpochSec) -> bool {
        let local = self.timezone.to_local(epoch_sec);
        let ymd = local.yyyymmdd();
        if ymd < self.effective_from_yyyymmdd {
            return false;
        }
        if let Some(until) = self.effective_until_yyyymmdd
            && ymd > until
        {
            return false;
        }
        true
    }

    /// Computes exact toll in cents for a vehicle crossing at `epoch_sec`.
    pub fn compute_toll_cents(&self, epoch_sec: EpochSec, vehicle: &VehicleProfile) -> u32 {
        if !self.is_effective_at(epoch_sec) {
            return 0;
        }
        if self.hov_exempt && vehicle.has_hov_eligibility {
            return 0;
        }
        let local: LocalClock = self.timezone.to_local(epoch_sec);
        let (base_cents, mail_surcharge) = self
            .bands
            .iter()
            .find(|b| b.window.contains(local))
            .map(|b| (b.passenger_transponder_cents, b.pay_by_mail_surcharge_cents))
            .unwrap_or((self.default_off_peak_cents, 200));

        let class_mult_num = match vehicle.class {
            VehicleClass::Passenger2Axle | VehicleClass::WheelchairAccessibleVan => 2,
            VehicleClass::Motorcycle => 1,
            VehicleClass::LightTruck3Axle | VehicleClass::TransitBus => 3,
            VehicleClass::Heavy5Axle => 5,
        };
        // Base schedule is quoted for 2 axles; scale linearly by axle factor / 2.
        let scaled = (base_cents as u64 * class_mult_num) / 2;
        let mail = if vehicle.has_toll_transponder {
            0
        } else {
            mail_surcharge as u64
        };
        (scaled + mail) as u32
    }

    /// Creates a schedule modeled on WSDOT SR 520 Bridge official rates (effective 2025-2026).
    pub fn wsdot_sr520_effective_2025() -> Self {
        Self {
            facility_id: "wsdot-sr520-bridge".to_string(),
            facility_name: "SR 520 Evergreen Point Floating Bridge".to_string(),
            source_reference: "WSDOT SR 520 Toll Rates Schedule (2025-07-01 effective)".to_string(),
            effective_from_yyyymmdd: 20_250_701,
            effective_until_yyyymmdd: None,
            timezone: TimeZoneRule::UsPacific,
            hov_exempt: false,
            bands: vec![
                TollBand {
                    label: "Weekday Morning Peak (07:00-09:00)".to_string(),
                    window: TimeWindow {
                        weekday_mask: TimeWindow::WEEKDAYS,
                        start_minute: 7 * 60,
                        end_minute: 9 * 60,
                    },
                    passenger_transponder_cents: 450,
                    pay_by_mail_surcharge_cents: 200,
                },
                TollBand {
                    label: "Weekday Shoulder AM (05:00-07:00)".to_string(),
                    window: TimeWindow {
                        weekday_mask: TimeWindow::WEEKDAYS,
                        start_minute: 5 * 60,
                        end_minute: 7 * 60,
                    },
                    passenger_transponder_cents: 245,
                    pay_by_mail_surcharge_cents: 200,
                },
                TollBand {
                    label: "Weekday Midday (09:00-15:00)".to_string(),
                    window: TimeWindow {
                        weekday_mask: TimeWindow::WEEKDAYS,
                        start_minute: 9 * 60,
                        end_minute: 15 * 60,
                    },
                    passenger_transponder_cents: 365,
                    pay_by_mail_surcharge_cents: 200,
                },
                TollBand {
                    label: "Weekday PM Peak (15:00-18:00)".to_string(),
                    window: TimeWindow {
                        weekday_mask: TimeWindow::WEEKDAYS,
                        start_minute: 15 * 60,
                        end_minute: 18 * 60,
                    },
                    passenger_transponder_cents: 450,
                    pay_by_mail_surcharge_cents: 200,
                },
                TollBand {
                    label: "Weekday Evening (18:00-23:00)".to_string(),
                    window: TimeWindow {
                        weekday_mask: TimeWindow::WEEKDAYS,
                        start_minute: 18 * 60,
                        end_minute: 23 * 60,
                    },
                    passenger_transponder_cents: 255,
                    pay_by_mail_surcharge_cents: 200,
                },
                TollBand {
                    label: "Weekend Daytime (08:00-21:00)".to_string(),
                    window: TimeWindow {
                        weekday_mask: TimeWindow::WEEKENDS,
                        start_minute: 8 * 60,
                        end_minute: 21 * 60,
                    },
                    passenger_transponder_cents: 280,
                    pay_by_mail_surcharge_cents: 200,
                },
            ],
            default_off_peak_cents: 135,
        }
    }
}

/// Scheduled ferry crossing with vehicle-class fares and non-FIFO departure timetable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FerryTariff {
    pub route_id: String,
    pub route_name: String,
    pub source_reference: String,
    pub schedule: DepartureSchedule,
    pub timezone: TimeZoneRule,
    pub passenger_fare_cents: u32,
    pub truck_fare_cents: u32,
    pub wheelchair_discount_cents: u32,
}

impl FerryTariff {
    pub fn fare_cents(&self, vehicle: &VehicleProfile) -> u32 {
        match vehicle.class {
            VehicleClass::WheelchairAccessibleVan => self
                .passenger_fare_cents
                .saturating_sub(self.wheelchair_discount_cents),
            VehicleClass::LightTruck3Axle | VehicleClass::Heavy5Axle | VehicleClass::TransitBus => {
                self.truck_fare_cents
            }
            VehicleClass::Motorcycle => self.passenger_fare_cents / 2,
            VehicleClass::Passenger2Axle => self.passenger_fare_cents,
        }
    }
}

/// Written tariff reconciliation test case verifying calculated tolls against published examples.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TariffReconciliationCase {
    pub case_id: String,
    pub facility_id: String,
    pub epoch_sec: EpochSec,
    pub vehicle: VehicleProfile,
    pub expected_cents: u32,
    pub written_source_quote: String,
}

pub fn reconcile_tariff_cases(
    schedules: &[TollSchedule],
    cases: &[TariffReconciliationCase],
) -> DfResult<()> {
    for case in cases {
        let sched = schedules
            .iter()
            .find(|s| s.facility_id == case.facility_id)
            .ok_or_else(|| {
                DfError::invalid_input(format!("missing toll schedule '{}'", case.facility_id))
            })?;
        let actual = sched.compute_toll_cents(case.epoch_sec, &case.vehicle);
        if actual != case.expected_cents {
            return Err(DfError::verification(format!(
                "tariff reconciliation failed for {}: expected {} cents, got {} cents",
                case.case_id, case.expected_cents, actual
            )));
        }
    }
    Ok(())
}
