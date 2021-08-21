use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, sha256_bytes};

use crate::lawful_feed::FeedSourceMetadata;

/// Replay-attack and stale-feed guard tracking monotonic authoritative timestamps per feed source.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FeedMonotonicityTracker {
    last_seen_authoritative: HashMap<String, EpochSec>,
    last_seen_payload_hash: HashMap<String, String>,
    pub max_payload_bytes: usize,
}

impl FeedMonotonicityTracker {
    pub fn new(max_payload_bytes: usize) -> Self {
        Self {
            last_seen_authoritative: HashMap::new(),
            last_seen_payload_hash: HashMap::new(),
            max_payload_bytes: max_payload_bytes.max(1024),
        }
    }

    /// Validates payload size, exact SHA-256 match against metadata, and monotonic authoritative clock.
    pub fn verify_and_record(
        &mut self,
        meta: &FeedSourceMetadata,
        raw_payload: &[u8],
    ) -> DfResult<()> {
        if raw_payload.len() > self.max_payload_bytes {
            return Err(DfError::policy_rejected(
                ErrorCode::InvalidInput,
                format!(
                    "feed '{}' payload {} bytes exceeds bounded limit {} bytes",
                    meta.source_id,
                    raw_payload.len(),
                    self.max_payload_bytes
                ),
            ));
        }

        let actual_sha = sha256_bytes(raw_payload);
        if actual_sha != meta.payload_sha256 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                format!(
                    "feed '{}' payload SHA-256 mismatch: expected {}, got {}",
                    meta.source_id, meta.payload_sha256, actual_sha
                ),
            ));
        }

        if let Some(&prev_epoch) = self.last_seen_authoritative.get(&meta.source_id)
            && meta.authoritative_epoch < prev_epoch
        {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                format!(
                    "feed '{}' authoritative_epoch {} regressed below previous {}",
                    meta.source_id, meta.authoritative_epoch, prev_epoch
                ),
            ));
        }

        self.last_seen_authoritative
            .insert(meta.source_id.clone(), meta.authoritative_epoch);
        self.last_seen_payload_hash
            .insert(meta.source_id.clone(), actual_sha);
        Ok(())
    }

    pub fn last_epoch_for(&self, source_id: &str) -> Option<EpochSec> {
        self.last_seen_authoritative.get(source_id).copied()
    }
}
