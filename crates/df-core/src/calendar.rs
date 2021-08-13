use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

use crate::time::{EpochSec, LocalClock, TimeZoneRule};

/// Recognized public holiday classification affecting toll rates and school-zone schedules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HolidayKind {
    NewYearsDay,
    MartinLutherKingDay,
    MemorialDay,
    Juneteenth,
    IndependenceDay,
    LaborDay,
    VeteransDay,
    ThanksgivingDay,
    ChristmasDay,
}

/// Regional holiday and school-session calendar for tariff & speed-zone accuracy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionalCalendar {
    pub region_code: String,
    pub school_summer_break_months: Vec<u32>,
    pub weekend_toll_on_holidays: bool,
}

impl Default for RegionalCalendar {
    fn default() -> Self {
        Self {
            region_code: "US-WA".to_string(),
            school_summer_break_months: vec![7, 8],
            weekend_toll_on_holidays: true,
        }
    }
}

impl RegionalCalendar {
    /// Determines whether the local date of `epoch_sec` is a major US toll holiday.
    pub fn holiday_at(&self, tz: TimeZoneRule, epoch_sec: EpochSec) -> Option<HolidayKind> {
        let local = tz.to_local(epoch_sec);
        detect_us_holiday(local)
    }

    /// Returns true if weekend/holiday tariff schedules apply instead of weekday peak bands.
    pub fn uses_weekend_tariff(&self, tz: TimeZoneRule, epoch_sec: EpochSec) -> bool {
        let local = tz.to_local(epoch_sec);
        if local.is_weekend() {
            return true;
        }
        self.weekend_toll_on_holidays && detect_us_holiday(local).is_some()
    }

    /// Returns true if school-zone reduced speeds may be active on this calendar date.
    pub fn is_school_session_day(&self, tz: TimeZoneRule, epoch_sec: EpochSec) -> bool {
        let local = tz.to_local(epoch_sec);
        if local.is_weekend() {
            return false;
        }
        if self.school_summer_break_months.contains(&local.month) {
            return false;
        }
        detect_us_holiday(local).is_none()
    }
}

pub fn detect_us_holiday(local: LocalClock) -> Option<HolidayKind> {
    let date = NaiveDate::from_ymd_opt(local.year, local.month, local.day)?;
    match (local.month, local.day) {
        (1, 1) => return Some(HolidayKind::NewYearsDay),
        (6, 19) => return Some(HolidayKind::Juneteenth),
        (7, 4) => return Some(HolidayKind::IndependenceDay),
        (11, 11) => return Some(HolidayKind::VeteransDay),
        (12, 25) => return Some(HolidayKind::ChristmasDay),
        _ => {}
    }
    // 3rd Monday of Jan: MLK Day
    if local.month == 1 && date.weekday() == Weekday::Mon && (15..=21).contains(&local.day) {
        return Some(HolidayKind::MartinLutherKingDay);
    }
    // Last Monday of May: Memorial Day
    if local.month == 5 && date.weekday() == Weekday::Mon && local.day >= 25 {
        return Some(HolidayKind::MemorialDay);
    }
    // 1st Monday of Sep: Labor Day
    if local.month == 9 && date.weekday() == Weekday::Mon && local.day <= 7 {
        return Some(HolidayKind::LaborDay);
    }
    // 4th Thursday of Nov: Thanksgiving
    if local.month == 11 && date.weekday() == Weekday::Thu && (22..=28).contains(&local.day) {
        return Some(HolidayKind::ThanksgivingDay);
    }
    None
}
