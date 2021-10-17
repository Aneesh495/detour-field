use serde::{Deserialize, Serialize};

use df_core::{DepartureSchedule, DfError, DfResult, ErrorCode, TimeWindow, TimeZoneRule};

use crate::tariffs::FerryTariff;

/// Structured GTFS-style ferry sailing specification for Puget Sound and municipal crossings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FerrySailingRecord {
    pub route_id: String,
    pub route_name: String,
    pub departure_terminal: String,
    pub arrival_terminal: String,
    pub vessel_height_limit_m_tenths: u16,
    pub wheelchair_lift_available: bool,
    pub crossing_duration_sec: u64,
    pub boarding_cutoff_sec: u64,
    pub departure_hhmm_list: Vec<String>,
    pub weekday_mask: u8,
    pub passenger_fare_cents: u32,
    pub truck_fare_cents: u32,
}

impl FerrySailingRecord {
    pub fn to_ferry_tariff(
        &self,
        tz: TimeZoneRule,
        source_ref: impl Into<String>,
    ) -> DfResult<FerryTariff> {
        let mut mins = Vec::with_capacity(self.departure_hhmm_list.len());
        for s in &self.departure_hhmm_list {
            let (hh_s, mm_s) = s.trim().split_once(':').ok_or_else(|| {
                DfError::new(
                    ErrorCode::InvalidInput,
                    format!("invalid ferry departure time '{s}'"),
                )
            })?;
            let hh = hh_s
                .parse::<u16>()
                .map_err(|_| DfError::invalid_input("bad ferry departure hour"))?;
            let mm = mm_s
                .parse::<u16>()
                .map_err(|_| DfError::invalid_input("bad ferry departure minute"))?;
            if hh >= 24 || mm >= 60 {
                return Err(DfError::invalid_input("ferry time out of 24h range"));
            }
            mins.push(hh * 60 + mm);
        }
        mins.sort_unstable();
        mins.dedup();

        Ok(FerryTariff {
            route_id: self.route_id.clone(),
            route_name: self.route_name.clone(),
            source_reference: source_ref.into(),
            schedule: DepartureSchedule {
                departure_minutes: mins,
                weekday_mask: self.weekday_mask,
                crossing_duration_sec: self.crossing_duration_sec,
                boarding_cutoff_sec: self.boarding_cutoff_sec,
            },
            timezone: tz,
            passenger_fare_cents: self.passenger_fare_cents,
            truck_fare_cents: self.truck_fare_cents,
            wheelchair_discount_cents: if self.wheelchair_lift_available {
                450
            } else {
                0
            },
        })
    }
}

/// Default Puget Sound ferry catalog modeled on Washington State Ferries routes.
pub fn default_puget_sound_ferries() -> DfResult<Vec<FerryTariff>> {
    let records = [
        FerrySailingRecord {
            route_id: "wsf-bainbridge".to_string(),
            route_name: "WSF Seattle (Colman Dock) - Bainbridge Island".to_string(),
            departure_terminal: "Colman Dock Pier 52".to_string(),
            arrival_terminal: "Bainbridge Island".to_string(),
            vessel_height_limit_m_tenths: 44,
            wheelchair_lift_available: true,
            crossing_duration_sec: 2100,
            boarding_cutoff_sec: 300,
            departure_hhmm_list: vec![
                "05:30".into(),
                "06:20".into(),
                "07:10".into(),
                "08:05".into(),
                "09:00".into(),
                "10:15".into(),
                "11:30".into(),
                "13:00".into(),
                "14:30".into(),
                "16:00".into(),
                "17:20".into(),
                "18:45".into(),
                "20:10".into(),
                "21:40".into(),
            ],
            weekday_mask: TimeWindow::ALL_DAYS,
            passenger_fare_cents: 1965,
            truck_fare_cents: 4250,
        },
        FerrySailingRecord {
            route_id: "wsf-bremerton".to_string(),
            route_name: "WSF Seattle (Colman Dock) - Bremerton".to_string(),
            departure_terminal: "Colman Dock Pier 52".to_string(),
            arrival_terminal: "Bremerton".to_string(),
            vessel_height_limit_m_tenths: 44,
            wheelchair_lift_available: true,
            crossing_duration_sec: 3600,
            boarding_cutoff_sec: 300,
            departure_hhmm_list: vec![
                "06:00".into(),
                "07:30".into(),
                "09:15".into(),
                "11:00".into(),
                "13:15".into(),
                "15:10".into(),
                "17:00".into(),
                "19:00".into(),
            ],
            weekday_mask: TimeWindow::ALL_DAYS,
            passenger_fare_cents: 1965,
            truck_fare_cents: 4250,
        },
    ];
    records
        .iter()
        .map(|r| r.to_ferry_tariff(TimeZoneRule::UsPacific, "WSF Published Schedule 2025"))
        .collect()
}
