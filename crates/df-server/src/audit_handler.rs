use std::sync::Arc;

use axum::{Json, extract::State};
use serde::Serialize;

use df_policy::{PolicyAuditEntry, PrivacyComplianceSnapshot};

use crate::handlers::ApiError;
use crate::state::AppState;

#[derive(Serialize)]
pub struct AuditAndPrivacyResponse {
    pub audit_chain_valid: bool,
    pub audit_head_sha256: String,
    pub audit_entries: Vec<PolicyAuditEntry>,
    pub privacy_compliance: PrivacyComplianceSnapshot,
    pub gps_samples_minimized: Vec<df_policy::MinimizedGpsSample>,
}

pub async fn get_audit_and_privacy(
    State(st): State<Arc<AppState>>,
) -> Result<Json<AuditAndPrivacyResponse>, ApiError> {
    let audit = st.audit_log.lock().unwrap();
    let chain_valid = audit.verify_chain()?;
    let head = audit.head_sha256().to_string();
    let entries = audit.entries().to_vec();
    drop(audit);

    let ring = st.gps_ring.lock().unwrap();
    let tl = st.timeline.lock().unwrap();
    let snap = PrivacyComplianceSnapshot::audit(0, &ring, &tl);
    let samples = ring.snapshot();

    Ok(Json(AuditAndPrivacyResponse {
        audit_chain_valid: chain_valid,
        audit_head_sha256: head,
        audit_entries: entries,
        privacy_compliance: snap,
        gps_samples_minimized: samples,
    }))
}
