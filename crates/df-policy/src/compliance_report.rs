use serde::{Deserialize, Serialize};

use df_core::{DfResult, EpochSec, canonical_sha256};

use crate::audit::{PolicyAuditLog, PolicyVerdict};
use crate::privacy::{GpsPrivacyRingBuffer, LocalTimelineStore};

/// Signed compliance attestation confirming privacy, lawful-feed, and non-tracking boundaries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GovernanceComplianceAttestation {
    pub generated_epoch: EpochSec,
    pub audit_chain_intact: bool,
    pub total_audit_entries: usize,
    pub rejected_enforcement_count: usize,
    pub accepted_overlay_count: usize,
    pub gps_ring_capacity: usize,
    pub gps_ring_occupied: usize,
    pub gps_quantize_meters: f64,
    pub retained_personal_timeline_entries: usize,
    pub data_attributions: Vec<String>,
    pub attestation_sha256: String,
}

/// Evaluates policy ledger, volatile GPS buffer, and timeline storage, issuing a sealed attestation.
pub fn build_governance_attestation(
    generated_epoch: EpochSec,
    audit_log: &PolicyAuditLog,
    gps_ring: &GpsPrivacyRingBuffer,
    timeline: &LocalTimelineStore,
) -> DfResult<GovernanceComplianceAttestation> {
    let audit_chain_intact = audit_log.verify_chain()?;
    let entries = audit_log.entries();
    let rejected_enforcement_count = entries
        .iter()
        .filter(|e| {
            e.verdict == PolicyVerdict::Rejected
                && (e.reason.to_ascii_lowercase().contains("enforcement")
                    || e.reason.to_ascii_lowercase().contains("speed_trap")
                    || e.reason.to_ascii_lowercase().contains("tracking"))
        })
        .count();
    let accepted_overlay_count = entries
        .iter()
        .filter(|e| e.verdict == PolicyVerdict::Accepted && e.category.contains("overlay"))
        .count();

    let att_without_digest = (
        generated_epoch,
        audit_chain_intact,
        entries.len(),
        rejected_enforcement_count,
        accepted_overlay_count,
        gps_ring.capacity(),
        gps_ring.len(),
        timeline.entries.len(),
    );
    let attestation_sha256 = canonical_sha256(&att_without_digest)?;

    Ok(GovernanceComplianceAttestation {
        generated_epoch,
        audit_chain_intact,
        total_audit_entries: entries.len(),
        rejected_enforcement_count,
        accepted_overlay_count,
        gps_ring_capacity: gps_ring.capacity(),
        gps_ring_occupied: gps_ring.len(),
        gps_quantize_meters: gps_ring.quantize_meters(),
        retained_personal_timeline_entries: timeline.entries.len(),
        data_attributions: vec![
            "OpenStreetMap road topology (ODbL 1.0)".to_string(),
            "Washington State DOT WZDx v4.2 live work zones (CC0 1.0)".to_string(),
            "WSDOT Good To Go! written bridge toll schedules".to_string(),
        ],
        attestation_sha256,
    })
}
