use df_core::{EpochSec, RegionalCalendar, TimeWindow, TimeZoneRule};

use crate::access::{ConditionalAccessRule, parse_time_window};

/// Parses semicolon-delimited OSM conditional lists such as:
/// `yes @ (Mo-Fr 05:00-11:00; Mo-Fr 11:15-23:00; Sa-Su 08:00-13:30)`
pub fn parse_multi_conditional_rules(raw: &str) -> Vec<ConditionalAccessRule> {
    let mut out = Vec::new();
    for part in raw.split(';') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((lhs, rhs)) = trimmed.split_once('@') {
            let allow_entry = !lhs.trim().eq_ignore_ascii_case("no");
            let hov_only = lhs.to_ascii_lowercase().contains("hov");
            let inner = rhs.trim().trim_start_matches('(').trim_end_matches(')');
            for sub in inner.split(';') {
                if let Some(win) = parse_time_window(sub.trim()) {
                    out.push(ConditionalAccessRule {
                        window: win,
                        allow_entry,
                        hov_only,
                        speed_cap_mps: None,
                        reason: format!("OSM conditional: {trimmed}"),
                    });
                }
            }
        } else {
            // Continuation clause inside an `@ (...)` group that lost its prefix.
            let clean = trimmed.trim_start_matches('(').trim_end_matches(')');
            if let Some(win) = parse_time_window(clean) {
                out.push(ConditionalAccessRule {
                    window: win,
                    allow_entry: true,
                    hov_only: false,
                    speed_cap_mps: None,
                    reason: format!("OSM conditional window: {clean}"),
                });
            }
        }
    }
    out
}

/// Parses OSM `oneway:conditional` tags for reversible lanes (e.g., I-5 Express Lanes)
/// returning separate forward (`yes`) and reverse (`-1`) open windows.
pub fn parse_reversible_oneway_windows(raw: &str) -> (Vec<TimeWindow>, Vec<TimeWindow>) {
    let mut forward_windows = Vec::new();
    let mut reverse_windows = Vec::new();
    for clause in raw.split(')') {
        let c = clause.trim().trim_start_matches(';').trim();
        if c.is_empty() {
            continue;
        }
        if let Some((dir, rest)) = c.split_once('@') {
            let d = dir.trim();
            let inner = rest.trim().trim_start_matches('(');
            for win_str in inner.split(';') {
                if let Some(w) = parse_time_window(win_str.trim()) {
                    if d == "-1" {
                        reverse_windows.push(w);
                    } else if d.eq_ignore_ascii_case("yes") || d == "1" {
                        forward_windows.push(w);
                    }
                }
            }
        }
    }
    (forward_windows, reverse_windows)
}

/// Evaluates whether a school speed cap applies at `epoch_sec`, factoring in holidays and summer break.
pub fn is_school_zone_active(
    calendar: &RegionalCalendar,
    tz: TimeZoneRule,
    window: TimeWindow,
    epoch_sec: EpochSec,
) -> bool {
    if !calendar.is_school_session_day(tz, epoch_sec) {
        return false;
    }
    window.contains(tz.to_local(epoch_sec))
}
