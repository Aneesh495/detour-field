use serde::{Deserialize, Serialize};

use crate::calendar::{RegionalCalendar, detect_us_holiday};
use crate::time::{EpochSec, LocalClock, TimeWindow, TimeZoneRule};

/// Parsed weekday selector aligned with `LocalClock::weekday` (0 = Monday .. 6 = Sunday).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayMask {
    pub mon_to_sun: [bool; 7],
    pub include_public_holiday: bool,
    pub exclude_public_holiday: bool,
}

impl DayMask {
    pub fn every_day() -> Self {
        Self {
            mon_to_sun: [true; 7],
            include_public_holiday: true,
            exclude_public_holiday: false,
        }
    }

    pub fn weekday_bitmask(&self) -> u8 {
        let mut mask = 0u8;
        for (i, &on) in self.mon_to_sun.iter().enumerate() {
            if on {
                mask |= 1u8 << i;
            }
        }
        mask
    }

    pub fn matches_local(&self, local: LocalClock, calendar: &RegionalCalendar) -> bool {
        let holiday = calendar.region_code.starts_with("US") && detect_us_holiday(local).is_some();
        if holiday && self.exclude_public_holiday {
            return false;
        }
        if holiday && self.include_public_holiday {
            return true;
        }
        let idx = (local.weekday as usize).min(6);
        self.mon_to_sun[idx]
    }
}

/// Single OSM `opening_hours` rule clause evaluated in left-to-right override order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningHoursClause {
    pub months: Option<(u8, u8)>,
    pub days: DayMask,
    pub spans: Vec<TimeWindow>,
    pub is_closed_override: bool,
    pub raw_clause: String,
}

/// Compiled multi-clause OSM `opening_hours` expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledOpeningHours {
    pub always_open: bool,
    pub always_closed: bool,
    pub clauses: Vec<OpeningHoursClause>,
}

fn weekday_token_to_idx(tok: &str) -> Option<usize> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "mo" | "mon" | "monday" => Some(0),
        "tu" | "tue" | "tuesday" => Some(1),
        "we" | "wed" | "wednesday" => Some(2),
        "th" | "thu" | "thursday" => Some(3),
        "fr" | "fri" | "friday" => Some(4),
        "sa" | "sat" | "saturday" => Some(5),
        "su" | "sun" | "sunday" => Some(6),
        _ => None,
    }
}

fn month_token_to_num(tok: &str) -> Option<u8> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

fn parse_hm_minute(tok: &str) -> Option<u16> {
    let clean = tok.trim();
    let (h_s, m_s) = clean.split_once(':')?;
    let h: u16 = h_s.trim().parse().ok()?;
    let m: u16 = m_s.trim().parse().ok()?;
    if h <= 24 && m < 60 {
        Some((h * 60 + m).min(1439))
    } else {
        None
    }
}

fn parse_day_token_list(spec: &str) -> Option<DayMask> {
    let mut mask = DayMask {
        mon_to_sun: [false; 7],
        include_public_holiday: false,
        exclude_public_holiday: false,
    };
    let mut any = false;
    for part in spec.split(',') {
        let trimmed = part.trim();
        if trimmed.eq_ignore_ascii_case("PH") {
            mask.include_public_holiday = true;
            any = true;
            continue;
        }
        if let Some((start_s, end_s)) = trimmed.split_once('-') {
            let s = weekday_token_to_idx(start_s)?;
            let e = weekday_token_to_idx(end_s)?;
            let mut cur = s;
            loop {
                mask.mon_to_sun[cur] = true;
                any = true;
                if cur == e {
                    break;
                }
                cur = (cur + 1) % 7;
            }
        } else if let Some(idx) = weekday_token_to_idx(trimmed) {
            mask.mon_to_sun[idx] = true;
            any = true;
        } else {
            return None;
        }
    }
    if any { Some(mask) } else { None }
}

fn month_in_range(month: u8, range: (u8, u8)) -> bool {
    let (start, end) = range;
    if start <= end {
        month >= start && month <= end
    } else {
        month >= start || month <= end
    }
}

impl CompiledOpeningHours {
    /// Parses standard OSM `opening_hours` strings such as:
    /// - `"24/7"`
    /// - `"Mo-Fr 06:00-09:00,15:00-19:00; PH off"`
    /// - `"Nov-Mar Mo-Su 22:00-05:00; Sa-Su 08:00-20:00"`
    pub fn parse(expr: &str) -> Option<Self> {
        let trimmed = expr.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed == "24/7" {
            return Some(Self {
                always_open: true,
                always_closed: false,
                clauses: Vec::new(),
            });
        }
        if trimmed.eq_ignore_ascii_case("off") || trimmed.eq_ignore_ascii_case("closed") {
            return Some(Self {
                always_open: false,
                always_closed: true,
                clauses: Vec::new(),
            });
        }

        let mut clauses = Vec::new();
        for raw_clause in trimmed.split(';') {
            let c = raw_clause.trim();
            if c.is_empty() {
                continue;
            }
            let lower = c.to_ascii_lowercase();
            let is_closed_override = lower.ends_with(" off")
                || lower == "off"
                || lower.ends_with(" closed")
                || lower == "closed";

            let body = if is_closed_override {
                c.trim_end_matches(|ch: char| ch.is_alphabetic() || ch.is_whitespace())
                    .trim()
            } else {
                c
            };

            let tokens: Vec<&str> = body.split_whitespace().collect();
            let mut idx = 0usize;
            let mut months = None;
            let mut days = DayMask::every_day();

            if let Some(first) = tokens.get(idx) {
                if let Some((m1, m2)) = first.split_once('-') {
                    if let (Some(sm), Some(em)) = (month_token_to_num(m1), month_token_to_num(m2)) {
                        months = Some((sm, em));
                        idx += 1;
                    }
                } else if let Some(sm) = month_token_to_num(first) {
                    months = Some((sm, sm));
                    idx += 1;
                }
            }

            if let Some(tok) = tokens.get(idx)
                && !tok.contains(':')
            {
                if let Some(parsed_days) = parse_day_token_list(tok) {
                    days = parsed_days;
                    idx += 1;
                } else if tok.eq_ignore_ascii_case("PH") {
                    days = DayMask {
                        mon_to_sun: [false; 7],
                        include_public_holiday: true,
                        exclude_public_holiday: false,
                    };
                    idx += 1;
                }
            }

            let wmask = if days.mon_to_sun.iter().any(|&v| v) {
                days.weekday_bitmask()
            } else {
                TimeWindow::ALL_DAYS
            };

            let mut spans = Vec::new();
            for t in tokens.iter().skip(idx) {
                for sub in t.split(',') {
                    if let Some((s_str, e_str)) = sub.split_once('-')
                        && let (Some(s_min), Some(e_min)) =
                            (parse_hm_minute(s_str), parse_hm_minute(e_str))
                    {
                        spans.push(TimeWindow {
                            weekday_mask: wmask,
                            start_minute: s_min,
                            end_minute: e_min,
                        });
                    }
                }
            }

            if spans.is_empty() && is_closed_override {
                spans.push(TimeWindow {
                    weekday_mask: wmask,
                    start_minute: 0,
                    end_minute: 1439,
                });
            }

            clauses.push(OpeningHoursClause {
                months,
                days,
                spans,
                is_closed_override,
                raw_clause: c.to_string(),
            });
        }

        if clauses.is_empty() {
            return None;
        }
        Some(Self {
            always_open: false,
            always_closed: false,
            clauses,
        })
    }

    /// Evaluates whether the rule is open at `epoch_sec` in the given timezone and holiday calendar.
    pub fn is_open_at(
        &self,
        epoch_sec: EpochSec,
        tz: TimeZoneRule,
        calendar: &RegionalCalendar,
    ) -> bool {
        if self.always_open {
            return true;
        }
        if self.always_closed {
            return false;
        }

        let local = tz.to_local(epoch_sec);
        let minute = local.minute_of_day();
        let mut status = false;
        for clause in &self.clauses {
            if let Some(m_range) = clause.months
                && !month_in_range(local.month as u8, m_range)
            {
                continue;
            }
            if !clause.days.matches_local(local, calendar) {
                continue;
            }
            let in_span = if clause.spans.is_empty() {
                true
            } else {
                clause.spans.iter().any(|w| {
                    if w.start_minute <= w.end_minute {
                        minute >= w.start_minute && minute < w.end_minute
                    } else {
                        // Overnight span (e.g. 22:00-05:00)
                        minute >= w.start_minute || minute < w.end_minute
                    }
                })
            };
            if in_span {
                status = !clause.is_closed_override;
            }
        }
        status
    }
}
