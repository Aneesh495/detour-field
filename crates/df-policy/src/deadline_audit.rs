use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, canonical_sha256};

/// Auditable record of any change to a trip's arrival deadline or approach constraints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadlineUpdateRecord {
    pub sequence: u64,
    pub trip_id: String,
    pub updated_at_epoch: EpochSec,
    pub previous_deadline_epoch: Option<EpochSec>,
    pub new_deadline_epoch: Option<EpochSec>,
    pub initiator: String,
    pub justification: String,
    pub record_sha256: String,
}

/// Append-only ledger ensuring every road approach and deadline update remains auditable.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeadlineAuditLedger {
    records: Vec<DeadlineUpdateRecord>,
}

impl DeadlineAuditLedger {
    pub fn record_update(
        &mut self,
        trip_id: impl Into<String>,
        updated_at_epoch: EpochSec,
        previous_deadline_epoch: Option<EpochSec>,
        new_deadline_epoch: Option<EpochSec>,
        initiator: impl Into<String>,
        justification: impl Into<String>,
    ) -> DfResult<&DeadlineUpdateRecord> {
        let trip_id = trip_id.into();
        let initiator = initiator.into();
        let justification = justification.into();
        if justification.trim().is_empty() {
            return Err(DfError::policy_rejected(
                ErrorCode::InvalidInput,
                "deadline update requires a non-empty auditable justification",
            ));
        }
        if let Some(d) = new_deadline_epoch
            && d <= updated_at_epoch
        {
            return Err(DfError::policy_rejected(
                ErrorCode::DeadlineInfeasible,
                format!("new deadline {d} is not after update time {updated_at_epoch}"),
            ));
        }
        let seq = self.records.len() as u64 + 1;
        let record_sha256 = canonical_sha256(&(
            seq,
            &trip_id,
            updated_at_epoch,
            previous_deadline_epoch,
            new_deadline_epoch,
            &initiator,
            &justification,
        ))?;

        self.records.push(DeadlineUpdateRecord {
            sequence: seq,
            trip_id,
            updated_at_epoch,
            previous_deadline_epoch,
            new_deadline_epoch,
            initiator,
            justification,
            record_sha256,
        });
        Ok(self.records.last().expect("pushed record"))
    }

    pub fn records_for_trip(&self, trip_id: &str) -> Vec<&DeadlineUpdateRecord> {
        self.records
            .iter()
            .filter(|r| r.trip_id == trip_id)
            .collect()
    }

    pub fn all_records(&self) -> &[DeadlineUpdateRecord] {
        &self.records
    }
}
