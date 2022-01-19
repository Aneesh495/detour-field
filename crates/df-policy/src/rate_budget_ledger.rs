use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{DegradedMode, DfError, DfResult, EpochSec, ErrorCode};

/// Per-source API polling budget & exponential backoff tracker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceQuotaState {
    pub source_id: String,
    pub daily_limit: u32,
    pub used_today: u32,
    pub window_day_index: i64,
    pub consecutive_failures: u32,
    pub next_retry_after_epoch: EpochSec,
}

impl SourceQuotaState {
    pub fn remaining(&self) -> u32 {
        self.daily_limit.saturating_sub(self.used_today)
    }
}

/// Manages outbound feed fetch budgets and enforces backoff + offline fallback when throttled.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FeedQuotaLedger {
    pub sources: HashMap<String, SourceQuotaState>,
}

impl FeedQuotaLedger {
    pub fn register_source(&mut self, source_id: impl Into<String>, daily_limit: u32) {
        let sid = source_id.into();
        self.sources.entry(sid.clone()).or_insert(SourceQuotaState {
            source_id: sid,
            daily_limit: daily_limit.max(1),
            used_today: 0,
            window_day_index: 0,
            consecutive_failures: 0,
            next_retry_after_epoch: 0,
        });
    }

    pub fn try_consume_poll(&mut self, source_id: &str, now_epoch: EpochSec) -> DfResult<()> {
        let day_idx = now_epoch.div_euclid(86_400);
        let entry = self
            .sources
            .entry(source_id.to_string())
            .or_insert_with(|| SourceQuotaState {
                source_id: source_id.to_string(),
                daily_limit: 1_440,
                used_today: 0,
                window_day_index: day_idx,
                consecutive_failures: 0,
                next_retry_after_epoch: 0,
            });

        if entry.window_day_index != day_idx {
            entry.window_day_index = day_idx;
            entry.used_today = 0;
        }
        if now_epoch < entry.next_retry_after_epoch {
            return Err(DfError::policy_rejected(
                ErrorCode::OfflineUnavailable,
                format!(
                    "feed '{source_id}' in backoff until {} (now={now_epoch})",
                    entry.next_retry_after_epoch
                ),
            ));
        }
        if entry.used_today >= entry.daily_limit {
            return Err(DfError::policy_rejected(
                ErrorCode::OfflineUnavailable,
                format!(
                    "feed '{source_id}' exhausted daily poll quota ({})",
                    entry.daily_limit
                ),
            ));
        }
        entry.used_today += 1;
        Ok(())
    }

    pub fn record_poll_outcome(&mut self, source_id: &str, now_epoch: EpochSec, ok: bool) {
        if let Some(entry) = self.sources.get_mut(source_id) {
            if ok {
                entry.consecutive_failures = 0;
                entry.next_retry_after_epoch = 0;
            } else {
                entry.consecutive_failures += 1;
                let shift = entry.consecutive_failures.min(6);
                let backoff_sec = 30_i64 * (1_i64 << shift);
                entry.next_retry_after_epoch = now_epoch + backoff_sec;
            }
        }
    }

    pub fn degraded_recommendation(&self, now_epoch: EpochSec) -> DegradedMode {
        let all_blocked = !self.sources.is_empty()
            && self
                .sources
                .values()
                .all(|s| s.next_retry_after_epoch > now_epoch || s.used_today >= s.daily_limit);
        if all_blocked {
            DegradedMode::OfflineTilesOnly
        } else {
            DegradedMode::Nominal
        }
    }
}
