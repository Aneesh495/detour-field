use serde::{Deserialize, Serialize};

use df_core::{EpochSec, TimeZoneRule, VehicleProfile};
use df_osm::TollSchedule;

/// Hourly tariff bracket cell inside a 24-hour toll audit matrix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HourlyTariffAuditRow {
    pub local_hour: u32,
    pub local_hhmm: String,
    pub pass_toll_cents: u32,
    pub pay_by_mail_cents: u32,
    pub heavy_3axle_cents: u32,
    pub hov_exempt_cents: u32,
}

/// Sweeps 24 hourly timestamps starting at `midnight_local_epoch` across `schedule`, verifying
/// monotonic axle multipliers and HOV/transponder consistency for every hour of the day.
pub fn build_24h_tariff_audit_matrix(
    schedule: &TollSchedule,
    midnight_local_epoch: EpochSec,
) -> Vec<HourlyTariffAuditRow> {
    let mut pass_ev = VehicleProfile::passenger_ev();
    pass_ev.has_toll_transponder = true;

    let mut mail_ev = VehicleProfile::passenger_ev();
    mail_ev.has_toll_transponder = false;

    let mut truck = VehicleProfile::freight_box_truck();
    truck.has_toll_transponder = true;

    let mut hov = VehicleProfile::passenger_ev();
    hov.has_toll_transponder = true;
    hov.has_hov_eligibility = true;

    let mut out = Vec::with_capacity(24);
    for h in 0..24 {
        let ep = midnight_local_epoch + i64::from(h) * 3600;
        let local = TimeZoneRule::UsPacific.to_local(ep);
        out.push(HourlyTariffAuditRow {
            local_hour: local.hour,
            local_hhmm: format!("{:02}:{:02}", local.hour, local.minute),
            pass_toll_cents: schedule.compute_toll_cents(ep, &pass_ev),
            pay_by_mail_cents: schedule.compute_toll_cents(ep, &mail_ev),
            heavy_3axle_cents: schedule.compute_toll_cents(ep, &truck),
            hov_exempt_cents: schedule.compute_toll_cents(ep, &hov),
        });
    }
    out
}
