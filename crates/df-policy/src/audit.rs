use serde::{Deserialize, Serialize};

use df_core::{DfResult, EpochSec, canonical_sha256};

/// Outcome of a policy gate or deadline update check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyVerdict {
    Accepted,
    Rejected,
    DegradedFallback,
}

/// Auditable record for feed ingestion, deadline adjustments, and routing policy evaluations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyAuditEntry {
    pub sequence: u64,
    pub epoch_sec: EpochSec,
    pub category: String,
    pub subject_id: String,
    pub verdict: PolicyVerdict,
    pub reason: String,
    pub prev_chain_sha256: String,
    pub entry_sha256: String,
}

/// Append-only hash-chained policy audit log.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PolicyAuditLog {
    entries: Vec<PolicyAuditEntry>,
    head_sha256: String,
}

impl PolicyAuditLog {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            head_sha256: "0".repeat(64),
        }
    }

    pub fn record(
        &mut self,
        epoch_sec: EpochSec,
        category: impl Into<String>,
        subject_id: impl Into<String>,
        verdict: PolicyVerdict,
        reason: impl Into<String>,
    ) -> DfResult<&PolicyAuditEntry> {
        let sequence = self.entries.len() as u64 + 1;
        let category = category.into();
        let subject_id = subject_id.into();
        let reason = reason.into();
        let prev_chain_sha256 = self.head_sha256.clone();

        #[derive(Serialize)]
        struct Preimage<'a> {
            sequence: u64,
            epoch_sec: EpochSec,
            category: &'a str,
            subject_id: &'a str,
            verdict: PolicyVerdict,
            reason: &'a str,
            prev_chain_sha256: &'a str,
        }

        let entry_sha256 = canonical_sha256(&Preimage {
            sequence,
            epoch_sec,
            category: &category,
            subject_id: &subject_id,
            verdict,
            reason: &reason,
            prev_chain_sha256: &prev_chain_sha256,
        })?;

        self.head_sha256 = entry_sha256.clone();
        self.entries.push(PolicyAuditEntry {
            sequence,
            epoch_sec,
            category,
            subject_id,
            verdict,
            reason,
            prev_chain_sha256,
            entry_sha256,
        });
        Ok(self.entries.last().expect("pushed entry"))
    }

    pub fn entries(&self) -> &[PolicyAuditEntry] {
        &self.entries
    }

    pub fn head_sha256(&self) -> &str {
        &self.head_sha256
    }

    /// Recomputes and verifies the entire audit hash chain.
    pub fn verify_chain(&self) -> DfResult<bool> {
        let mut expected_prev = "0".repeat(64);
        for (idx, entry) in self.entries.iter().enumerate() {
            if entry.sequence != idx as u64 + 1 || entry.prev_chain_sha256 != expected_prev {
                return Ok(false);
            }
            #[derive(Serialize)]
            struct Preimage<'a> {
                sequence: u64,
                epoch_sec: EpochSec,
                category: &'a str,
                subject_id: &'a str,
                verdict: PolicyVerdict,
                reason: &'a str,
                prev_chain_sha256: &'a str,
            }
            let recomputed = canonical_sha256(&Preimage {
                sequence: entry.sequence,
                epoch_sec: entry.epoch_sec,
                category: &entry.category,
                subject_id: &entry.subject_id,
                verdict: entry.verdict,
                reason: &entry.reason,
                prev_chain_sha256: &entry.prev_chain_sha256,
            })?;
            if recomputed != entry.entry_sha256 {
                return Ok(false);
            }
            expected_prev = recomputed;
        }
        Ok(expected_prev == self.head_sha256
            || (self.entries.is_empty() && self.head_sha256 == "0".repeat(64)))
    }
}
