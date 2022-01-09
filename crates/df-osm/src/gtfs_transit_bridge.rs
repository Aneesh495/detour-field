use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, LatLon, TimeWindow, TimeZoneRule};

/// Simplified transit / ferry stop parsed from tabular GTFS-style CSV rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GtfsStopRecord {
    pub stop_id: String,
    pub stop_name: String,
    pub position: LatLon,
    pub wheelchair_boarding: bool,
}

/// Departure stop-time entry used to construct deterministic non-FIFO waiting calendars.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GtfsStopTimeEntry {
    pub trip_id: String,
    pub route_short_name: String,
    pub stop_id: String,
    pub departure_minute_of_day: u16,
    pub travel_duration_min: u16,
    pub service_window: TimeWindow,
}

/// Evaluated next scheduled boarding opportunity along a scheduled ferry/shuttle edge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledTransferChoice {
    pub trip_id: String,
    pub route_short_name: String,
    pub wait_sec: u64,
    pub riding_sec: u64,
    pub departs_minute_of_day: u16,
}

fn parse_hms_minute(hms: &str) -> Option<u16> {
    let mut parts = hms.trim().split(':');
    let h: u16 = parts.next()?.parse().ok()?;
    let m: u16 = parts.next()?.parse().ok()?;
    let _s: u16 = parts.next().unwrap_or("0").parse().ok()?;
    if m >= 60 || h >= 30 {
        return None;
    }
    Some((h * 60 + m) % 1440)
}

/// Parses CSV lines of `stop_id,stop_name,lat,lon,wheelchair_boarding` (skipping optional header).
pub fn parse_gtfs_stops_csv(csv_text: &str) -> DfResult<Vec<GtfsStopRecord>> {
    let mut out = Vec::new();
    for (line_idx, raw_line) in csv_text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || (line_idx == 0 && line.to_ascii_lowercase().starts_with("stop_id")) {
            continue;
        }
        let cols: Vec<&str> = line.split(',').map(str::trim).collect();
        if cols.len() < 4 {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                format!("invalid GTFS stop row at line {}", line_idx + 1),
            ));
        }
        let lat: f64 = cols[2].parse().map_err(|_| {
            DfError::new(
                ErrorCode::CoordinateOutOfBounds,
                format!("invalid lat on GTFS stop row {}", line_idx + 1),
            )
        })?;
        let lon: f64 = cols[3].parse().map_err(|_| {
            DfError::new(
                ErrorCode::CoordinateOutOfBounds,
                format!("invalid lon on GTFS stop row {}", line_idx + 1),
            )
        })?;
        let wheelchair_boarding = cols
            .get(4)
            .is_some_and(|v| *v == "1" || v.eq_ignore_ascii_case("true"));
        out.push(GtfsStopRecord {
            stop_id: cols[0].to_string(),
            stop_name: cols[1].to_string(),
            position: LatLon::new(lat, lon)?,
            wheelchair_boarding,
        });
    }
    Ok(out)
}

/// Parses CSV lines of `trip_id,route_short_name,stop_id,departure_hms,duration_min,weekday_only`.
pub fn parse_gtfs_stop_times_csv(csv_text: &str) -> DfResult<Vec<GtfsStopTimeEntry>> {
    let mut out = Vec::new();
    for (line_idx, raw_line) in csv_text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || (line_idx == 0 && line.to_ascii_lowercase().starts_with("trip_id")) {
            continue;
        }
        let cols: Vec<&str> = line.split(',').map(str::trim).collect();
        if cols.len() < 5 {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                format!("invalid GTFS stop_times row at line {}", line_idx + 1),
            ));
        }
        let dep_min = parse_hms_minute(cols[3]).ok_or_else(|| {
            DfError::new(
                ErrorCode::InvalidInput,
                format!(
                    "invalid departure HH:MM:SS '{}' at line {}",
                    cols[3],
                    line_idx + 1
                ),
            )
        })?;
        let dur_min: u16 = cols[4].parse().map_err(|_| {
            DfError::new(
                ErrorCode::InvalidInput,
                format!("invalid duration_min at line {}", line_idx + 1),
            )
        })?;
        let weekdays_only = cols
            .get(5)
            .is_some_and(|v| *v == "1" || v.eq_ignore_ascii_case("weekdays"));
        let mask = if weekdays_only {
            TimeWindow::WEEKDAYS
        } else {
            TimeWindow::ALL_DAYS
        };
        out.push(GtfsStopTimeEntry {
            trip_id: cols[0].to_string(),
            route_short_name: cols[1].to_string(),
            stop_id: cols[2].to_string(),
            departure_minute_of_day: dep_min,
            travel_duration_min: dur_min,
            service_window: TimeWindow {
                weekday_mask: mask,
                start_minute: 0,
                end_minute: 1439,
            },
        });
    }
    Ok(out)
}

/// Finds the earliest feasible scheduled boarding at `stop_id` after arrival `arrival_epoch`
/// subject to `max_wait_sec`.
pub fn next_scheduled_transfer(
    entries: &[GtfsStopTimeEntry],
    stop_id: &str,
    tz: TimeZoneRule,
    arrival_epoch: EpochSec,
    max_wait_sec: u64,
) -> Option<ScheduledTransferChoice> {
    let local = tz.to_local(arrival_epoch);
    let arr_min = local.minute_of_day();
    let day_bit = 1u8 << local.weekday;

    let mut best: Option<ScheduledTransferChoice> = None;
    for entry in entries {
        if entry.stop_id != stop_id {
            continue;
        }
        if (entry.service_window.weekday_mask & day_bit) == 0 {
            continue;
        }
        let wait_min = if entry.departure_minute_of_day >= arr_min {
            entry.departure_minute_of_day - arr_min
        } else {
            (1440 - arr_min) + entry.departure_minute_of_day
        };
        let wait_sec = u64::from(wait_min) * 60;
        if wait_sec > max_wait_sec {
            continue;
        }
        let better = best.as_ref().is_none_or(|cur| wait_sec < cur.wait_sec);
        if better {
            best = Some(ScheduledTransferChoice {
                trip_id: entry.trip_id.clone(),
                route_short_name: entry.route_short_name.clone(),
                wait_sec,
                riding_sec: u64::from(entry.travel_duration_min) * 60,
                departs_minute_of_day: entry.departure_minute_of_day,
            });
        }
    }
    best
}
