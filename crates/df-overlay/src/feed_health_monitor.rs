use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{DegradedMode, EpochSec};

/// Per-feed health metrics tracking acceptance ratio, expiry frequency, and circuit breaker state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedHealthSnapshot {
    pub source_id: String,
    pub total_events_seen: u64,
    pub accepted_events: u64,
    pub rejected_events: u64,
    pub expired_events: u64,
    pub last_seen_epoch: Option<EpochSec>,
    pub circuit_open: bool,
    pub failure_streak: u32,
}

impl FeedHealthSnapshot {
    pub fn acceptance_rate(&self) -> f64 {
        if self.total_events_seen == 0 {
            1.0
        } else {
            (self.accepted_events as f64 / self.total_events_seen as f64).clamp(0.0, 1.0)
        }
    }
}

/// Circuit-breaker & SLO telemetry tracker across active agency and municipal feeds.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FeedHealthMonitor {
    pub max_failure_streak: u32,
    pub stale_threshold_sec: i64,
    pub feeds: HashMap<String, FeedHealthSnapshot>,
}

impl FeedHealthMonitor {
    pub fn new(max_failure_streak: u32, stale_threshold_sec: i64) -> Self {
        Self {
            max_failure_streak: max_failure_streak.max(2),
            stale_threshold_sec: stale_threshold_sec.max(60),
            feeds: HashMap::new(),
        }
    }

    pub fn record_success(&mut self, source_id: &str, epoch: EpochSec, accepted_count: u64) {
        let entry = self
            .feeds
            .entry(source_id.to_string())
            .or_insert_with(|| FeedHealthSnapshot {
                source_id: source_id.to_string(),
                total_events_seen: 0,
                accepted_events: 0,
                rejected_events: 0,
                expired_events: 0,
                last_seen_epoch: None,
                circuit_open: false,
                failure_streak: 0,
            });
        entry.total_events_seen += accepted_count.max(1);
        entry.accepted_events += accepted_count;
        entry.last_seen_epoch = Some(epoch);
        entry.failure_streak = 0;
        entry.circuit_open = false;
    }

    pub fn record_failure(
        &mut self,
        source_id: &str,
        epoch: EpochSec,
        expired_count: u64,
        rejected_count: u64,
    ) {
        let entry = self
            .feeds
            .entry(source_id.to_string())
            .or_insert_with(|| FeedHealthSnapshot {
                source_id: source_id.to_string(),
                total_events_seen: 0,
                accepted_events: 0,
                rejected_events: 0,
                expired_events: 0,
                last_seen_epoch: None,
                circuit_open: false,
                failure_streak: 0,
            });
        entry.total_events_seen += (expired_count + rejected_count).max(1);
        entry.expired_events += expired_count;
        entry.rejected_events += rejected_count;
        entry.last_seen_epoch = Some(epoch);
        entry.failure_streak += 1;
        if entry.failure_streak >= self.max_failure_streak {
            entry.circuit_open = true;
        }
    }

    /// Evaluates recommended operational `DegradedMode` given feed staleness and circuit state at `now_epoch`.
    pub fn recommended_mode(&self, now_epoch: EpochSec) -> DegradedMode {
        if self.feeds.is_empty() {
            return DegradedMode::Nominal;
        }
        let any_circuit_open = self.feeds.values().any(|f| f.circuit_open);
        let all_stale = self.feeds.values().all(|f| {
            f.last_seen_epoch
                .is_none_or(|t| now_epoch.saturating_sub(t) > self.stale_threshold_sec)
        });
        if any_circuit_open || all_stale {
            DegradedMode::ExpiredOverlaysFallback
        } else {
            DegradedMode::Nominal
        }
    }

    pub fn summary_rows(&self) -> Vec<FeedHealthSnapshot> {
        let mut rows: Vec<FeedHealthSnapshot> = self.feeds.values().cloned().collect();
        rows.sort_by(|a, b| a.source_id.cmp(&b.source_id));
        rows
    }
}
