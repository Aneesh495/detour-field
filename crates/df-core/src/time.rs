use chrono::{Datelike, NaiveDate, TimeZone, Timelike, Utc, Weekday};
use serde::{Deserialize, Serialize};

/// UNIX epoch timestamp in whole seconds.
pub type EpochSec = i64;

/// Local wall-clock decomposition used for tariff windows, school zones, and daylight transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalClock {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub weekday: u8, // 0 = Monday .. 6 = Sunday
    pub is_dst: bool,
    pub utc_offset_sec: i32,
}

impl LocalClock {
    /// Minutes since midnight [0, 1439].
    pub fn minute_of_day(self) -> u16 {
        (self.hour * 60 + self.minute) as u16
    }

    pub fn is_weekend(self) -> bool {
        self.weekday >= 5
    }

    /// Date key in YYYYMMDD integer format for fast effective-date comparisons.
    pub fn yyyymmdd(self) -> u32 {
        (self.year as u32) * 10_000 + self.month * 100 + self.day
    }
}

/// Timezone policy supporting US Pacific daylight saving transitions and fixed offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeZoneRule {
    Utc,
    UsPacific,
    FixedOffsetSeconds(i32),
}

impl TimeZoneRule {
    /// Converts a UNIX epoch second into local wall clock time, accurately handling US DST transitions.
    pub fn to_local(self, epoch_sec: EpochSec) -> LocalClock {
        let (offset_sec, is_dst) = match self {
            Self::Utc => (0, false),
            Self::FixedOffsetSeconds(s) => (s, false),
            Self::UsPacific => us_pacific_offset(epoch_sec),
        };
        let shifted = epoch_sec + i64::from(offset_sec);
        let dt = Utc
            .timestamp_opt(shifted, 0)
            .single()
            .unwrap_or_else(|| Utc.timestamp_opt(0, 0).unwrap());
        let weekday = match dt.weekday() {
            Weekday::Mon => 0,
            Weekday::Tue => 1,
            Weekday::Wed => 2,
            Weekday::Thu => 3,
            Weekday::Fri => 4,
            Weekday::Sat => 5,
            Weekday::Sun => 6,
        };
        LocalClock {
            year: dt.year(),
            month: dt.month(),
            day: dt.day(),
            hour: dt.hour(),
            minute: dt.minute(),
            second: dt.second(),
            weekday,
            is_dst,
            utc_offset_sec: offset_sec,
        }
    }
}

fn nth_sunday_of_month(year: i32, month: u32, nth: u32) -> NaiveDate {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let days_until_sun = (7 - first.weekday().num_days_from_sunday()) % 7;
    let day = 1 + days_until_sun + (nth - 1) * 7;
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

/// Computes exact US Pacific UTC offset (-28800 PST or -25200 PDT) for an epoch timestamp.
pub fn us_pacific_offset(epoch_sec: EpochSec) -> (i32, bool) {
    let dt = Utc
        .timestamp_opt(epoch_sec, 0)
        .single()
        .unwrap_or_else(|| Utc.timestamp_opt(0, 0).unwrap());
    let year = dt.year();
    // DST starts 2nd Sunday of March at 02:00 PST (10:00 UTC)
    let dst_start_date = nth_sunday_of_month(year, 3, 2);
    let dst_start_utc = dst_start_date
        .and_hms_opt(10, 0, 0)
        .unwrap()
        .and_utc()
        .timestamp();
    // DST ends 1st Sunday of November at 02:00 PDT (09:00 UTC)
    let dst_end_date = nth_sunday_of_month(year, 11, 1);
    let dst_end_utc = dst_end_date
        .and_hms_opt(9, 0, 0)
        .unwrap()
        .and_utc()
        .timestamp();
    if epoch_sec >= dst_start_utc && epoch_sec < dst_end_utc {
        (-7 * 3600, true)
    } else {
        (-8 * 3600, false)
    }
}

/// Recurring weekly time window in local wall-clock minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeWindow {
    /// Bitmask of days: bit 0 = Mon .. bit 6 = Sun.
    pub weekday_mask: u8,
    pub start_minute: u16,
    pub end_minute: u16,
}

impl TimeWindow {
    pub const ALL_DAYS: u8 = 0b0111_1111;
    pub const WEEKDAYS: u8 = 0b0001_1111;
    pub const WEEKENDS: u8 = 0b0110_0000;

    pub fn contains(&self, local: LocalClock) -> bool {
        let day_bit = 1u8 << local.weekday;
        if (self.weekday_mask & day_bit) == 0 {
            return false;
        }
        let m = local.minute_of_day();
        if self.start_minute <= self.end_minute {
            m >= self.start_minute && m < self.end_minute
        } else {
            m >= self.start_minute || m < self.end_minute
        }
    }

    /// Seconds until the window opens if currently closed; 0 if already open.
    pub fn seconds_until_open(
        &self,
        tz: TimeZoneRule,
        epoch_sec: EpochSec,
        max_lookahead_sec: u64,
    ) -> Option<u64> {
        let local = tz.to_local(epoch_sec);
        if self.contains(local) {
            return Some(0);
        }
        // Step forward at 60-second granularity aligned to minute boundary.
        let step = 60i64;
        let first_min = ((epoch_sec / 60) + 1) * 60;
        let mut cursor = first_min;
        let limit = epoch_sec + max_lookahead_sec as i64;
        while cursor <= limit {
            if self.contains(tz.to_local(cursor)) {
                return Some((cursor - epoch_sec) as u64);
            }
            cursor += step;
        }
        None
    }
}

/// Waiting and traversal policy for non-FIFO or time-gated edges (ferries, gates, tidal lanes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitingPolicy {
    /// Traversal allowed immediately; standard FIFO or continuous edge.
    NoWaitRequired,
    /// Waiting permitted at safe staging node before entry up to `max_wait_sec`.
    WaitAtSafeNode { max_wait_sec: u64 },
    /// Waiting prohibited (e.g., highway ramp / bridge approach); must arrive during open window.
    WaitForbidden,
}

/// Scheduled discrete departure table (e.g. ferry crossings) generating non-FIFO arrival times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartureSchedule {
    /// Departure minutes after midnight in local timezone, sorted ascending.
    pub departure_minutes: Vec<u16>,
    pub weekday_mask: u8,
    pub crossing_duration_sec: u64,
    pub boarding_cutoff_sec: u64,
}

impl DepartureSchedule {
    /// Computes wait duration in seconds before the next valid departure, if within `max_wait_sec`.
    pub fn next_departure_wait(
        &self,
        tz: TimeZoneRule,
        arrival_epoch: EpochSec,
        max_wait_sec: u64,
    ) -> Option<u64> {
        let cutoff = arrival_epoch + self.boarding_cutoff_sec as i64;
        let local = tz.to_local(cutoff);
        let day_sec = (local.hour * 3600 + local.minute * 60 + local.second) as i64;
        let today_midnight = cutoff - day_sec;

        for day_offset in 0..=1i64 {
            let candidate_base = today_midnight + day_offset * 86_400;
            let day_clock = tz.to_local(candidate_base + 43_200);
            if (self.weekday_mask & (1u8 << day_clock.weekday)) == 0 {
                continue;
            }
            for &dep_min in &self.departure_minutes {
                let dep_epoch = candidate_base + i64::from(dep_min) * 60;
                if dep_epoch >= cutoff {
                    let wait = (dep_epoch - arrival_epoch) as u64;
                    if wait <= max_wait_sec {
                        return Some(wait);
                    }
                    return None;
                }
            }
        }
        None
    }
}
