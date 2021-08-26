use serde::{Deserialize, Serialize};
use serde_json::Value;

use df_core::{DfError, DfResult, EpochSec, ErrorCode};

use crate::privacy::{GpsPrivacyRingBuffer, LocalTimelineStore};

/// PII keys that must never appear in exported local timeline summaries or audit telemetry.
const FORBIDDEN_PII_KEYS: &[&str] = &[
    "device_id",
    "imei",
    "imsi",
    "vin",
    "license_plate",
    "user_email",
    "phone_number",
    "raw_gps_history",
    "home_address",
    "work_address",
];

/// Verifies that an arbitrary JSON payload contains no personal tracking or PII fields.
pub fn scrub_and_verify_no_pii(value: &Value, context: &str) -> DfResult<()> {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let k_low = k.to_ascii_lowercase();
                for forbidden in FORBIDDEN_PII_KEYS {
                    if k_low.contains(forbidden) {
                        return Err(DfError::policy_rejected(
                            ErrorCode::PolicyPrivacyViolation,
                            format!("disallowed PII key '{k}' detected in {context}"),
                        ));
                    }
                }
                scrub_and_verify_no_pii(v, context)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                scrub_and_verify_no_pii(item, context)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// Redacted privacy compliance report summarizing retention bounds without exposing locations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyComplianceSnapshot {
    pub evaluated_at_epoch: EpochSec,
    pub gps_ring_len: usize,
    pub gps_ring_capacity: usize,
    pub gps_samples_evicted: u64,
    pub timeline_entries_local_only: usize,
    pub timeline_persistence_disabled: bool,
    pub purge_count: u64,
    pub compliant: bool,
}

impl PrivacyComplianceSnapshot {
    pub fn audit(
        epoch_sec: EpochSec,
        ring: &GpsPrivacyRingBuffer,
        timeline: &LocalTimelineStore,
    ) -> Self {
        let all_local = timeline.entries.iter().all(|e| e.local_only);
        let compliant = ring.len() <= ring.capacity()
            && ring.capacity() <= 256
            && all_local
            && !timeline.persist_enabled;
        Self {
            evaluated_at_epoch: epoch_sec,
            gps_ring_len: ring.len(),
            gps_ring_capacity: ring.capacity(),
            gps_samples_evicted: ring.total_evicted(),
            timeline_entries_local_only: timeline.entries.len(),
            timeline_persistence_disabled: !timeline.persist_enabled,
            purge_count: timeline.purge_count,
            compliant,
        }
    }
}
