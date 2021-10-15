use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode};

/// Per-source token bucket guarding feed ingestion against burst floods or malformed payload spam.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SourceBucket {
    tokens: f64,
    last_refill_epoch: EpochSec,
    rejected_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedRateLimiter {
    pub capacity: f64,
    pub refill_per_sec: f64,
    buckets: HashMap<String, SourceBucket>,
}

impl FeedRateLimiter {
    pub fn new(capacity: f64, refill_per_sec: f64) -> Self {
        Self {
            capacity: capacity.max(1.0),
            refill_per_sec: refill_per_sec.max(0.01),
            buckets: HashMap::new(),
        }
    }

    /// Attempts to consume 1 ingestion token for `source_id` at `now_epoch`.
    pub fn check_and_consume(&mut self, source_id: &str, now_epoch: EpochSec) -> DfResult<()> {
        let bucket = self
            .buckets
            .entry(source_id.to_string())
            .or_insert(SourceBucket {
                tokens: self.capacity,
                last_refill_epoch: now_epoch,
                rejected_count: 0,
            });

        let dt = (now_epoch - bucket.last_refill_epoch).max(0) as f64;
        bucket.tokens = (bucket.tokens + dt * self.refill_per_sec).min(self.capacity);
        bucket.last_refill_epoch = now_epoch;

        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            Ok(())
        } else {
            bucket.rejected_count += 1;
            Err(DfError::policy_rejected(
                ErrorCode::InvalidInput,
                format!("feed source '{source_id}' exceeded ingestion rate limit"),
            ))
        }
    }

    pub fn rejected_count_for(&self, source_id: &str) -> u64 {
        self.buckets
            .get(source_id)
            .map(|b| b.rejected_count)
            .unwrap_or(0)
    }
}
