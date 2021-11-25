use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, canonical_sha256, sha256_bytes};

/// Domain-separated cryptographic commitment envelope for externally supplied lawful feeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalFeedEnvelope {
    pub envelope_version: u32,
    pub key_id: String,
    pub source_id: String,
    pub issued_epoch: EpochSec,
    pub payload_sha256: String,
    pub commitment_sha256: String,
}

impl CanonicalFeedEnvelope {
    pub fn seal(
        key_id: impl Into<String>,
        source_id: impl Into<String>,
        issued_epoch: EpochSec,
        payload: &[u8],
    ) -> DfResult<Self> {
        let key_id = key_id.into();
        let source_id = source_id.into();
        let payload_sha256 = sha256_bytes(payload);
        let commitment_sha256 = canonical_sha256(&(
            "detour-field-feed-envelope-v1",
            &key_id,
            &source_id,
            issued_epoch,
            &payload_sha256,
        ))?;
        Ok(Self {
            envelope_version: 1,
            key_id,
            source_id,
            issued_epoch,
            payload_sha256,
            commitment_sha256,
        })
    }

    pub fn verify(&self, payload: &[u8], eval_epoch: EpochSec, max_skew_sec: i64) -> DfResult<()> {
        if self.envelope_version != 1 {
            return Err(DfError::new(
                ErrorCode::UnsupportedVersion,
                format!(
                    "unsupported feed envelope version {}",
                    self.envelope_version
                ),
            ));
        }
        if self.issued_epoch > eval_epoch + max_skew_sec {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                "feed envelope issued_epoch lies in future beyond allowed skew",
            ));
        }
        let actual_payload_sha = sha256_bytes(payload);
        if actual_payload_sha != self.payload_sha256 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                "feed envelope payload SHA-256 mismatch",
            ));
        }
        let recomputed = canonical_sha256(&(
            "detour-field-feed-envelope-v1",
            &self.key_id,
            &self.source_id,
            self.issued_epoch,
            &self.payload_sha256,
        ))?;
        if recomputed != self.commitment_sha256 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                "feed envelope commitment digest invalid",
            ));
        }
        Ok(())
    }
}
