pub mod audit;
pub mod compliance;
pub mod compliance_report;
pub mod deadline_audit;
pub mod disclosure_manifest;
pub mod enforcement_filter;
pub mod feed_signatures;
pub mod feed_trust;
pub mod lawful_feed;
pub mod privacy;
pub mod provenance_graph;
pub mod rate_budget_ledger;
pub mod rate_limiter;
pub mod retention;
pub mod telemetry_redactor;

pub use audit::{PolicyAuditEntry, PolicyAuditLog, PolicyVerdict};
pub use compliance::{
    ComplianceVerdict, CorridorComplianceRule, audit_corridor_compliance,
    enforce_corridor_compliance,
};
pub use compliance_report::{GovernanceComplianceAttestation, build_governance_attestation};
pub use deadline_audit::{DeadlineAuditLedger, DeadlineUpdateRecord};
pub use disclosure_manifest::{
    DatasetDisclosureBundle, LicenseDisclosureEntry, build_standard_disclosure_bundle,
    verify_disclosure_attributions,
};
pub use enforcement_filter::{
    OverlaySanityCheck, reject_arbitrary_enforcement_json, validate_public_incident_text,
};
pub use feed_signatures::CanonicalFeedEnvelope;
pub use feed_trust::FeedMonotonicityTracker;
pub use lawful_feed::{FeedPolicyRegistry, FeedSourceMetadata, LawfulFeedKind, PermittedLicense};
pub use privacy::{
    GpsPrivacyRingBuffer, LocalTimelineEntry, LocalTimelineStore, MinimizedGpsSample,
};
pub use provenance_graph::{
    LineageArtifactKind, LineageAuditReport, LineageNode, ProvenanceLineageDag,
};
pub use rate_budget_ledger::{FeedQuotaLedger, SourceQuotaState};
pub use rate_limiter::FeedRateLimiter;
pub use retention::{PrivacyComplianceSnapshot, scrub_and_verify_no_pii};
pub use telemetry_redactor::{
    SanitizedDiagnosticRecord, redact_diagnostic_message, sanitize_diagnostic_json,
};

#[cfg(test)]
mod tests {
    use super::*;
    use df_core::{ErrorCode, LatLon, sha256_bytes};
    use serde_json::json;

    #[test]
    fn rejects_enforcement_and_tracking_attributes() {
        let payload = json!({
            "type": "Feature",
            "properties": {
                "road_name": "I-5",
                "speed_trap_alert": true
            }
        });
        let err = reject_arbitrary_enforcement_json(&payload, "test-feed").unwrap_err();
        assert_eq!(err.code, ErrorCode::PolicyRejectedEnforcement);

        let err2 = validate_public_incident_text("AdHoc", "Avoid hidden patrol ahead").unwrap_err();
        assert_eq!(err2.code, ErrorCode::PolicyRejectedEnforcement);
    }

    #[test]
    fn rejects_expired_feed_and_fabricated_speedups() {
        let registry = FeedPolicyRegistry::default_public_registry();
        let meta = FeedSourceMetadata {
            source_id: "wsdot-wzdx-1".to_string(),
            publisher: "Washington State DOT IT".to_string(),
            kind: LawfulFeedKind::OfficialDotWzdx,
            license: PermittedLicense::Cc0_1_0,
            authoritative_epoch: 1_767_000_000,
            known_at_epoch: 1_767_000_060,
            valid_until_epoch: 1_767_003_600,
            max_allowed_age_sec: 3600,
            payload_sha256: sha256_bytes(b"ok"),
            independently_supplied: false,
        };
        assert!(registry.authorize(&meta, 1_767_001_000, true).is_ok());
        let expired = registry.authorize(&meta, 1_767_004_000, true).unwrap_err();
        assert_eq!(expired.code, ErrorCode::PolicyExpiredFeed);

        let fake_boost = OverlaySanityCheck {
            event_id: "fake-1".to_string(),
            speed_multiplier: 1.8,
            delay_seconds: 0.0,
            toll_delta_cents: 0,
            confidence: 0.9,
            coordinate_snap_m: 5.0,
        };
        assert_eq!(
            fake_boost.validate().unwrap_err().code,
            ErrorCode::PolicyFabricatedHazard
        );

        let fake_toll_rebate = OverlaySanityCheck {
            event_id: "fake-2".to_string(),
            speed_multiplier: 0.8,
            delay_seconds: 10.0,
            toll_delta_cents: -200,
            confidence: 0.9,
            coordinate_snap_m: 5.0,
        };
        assert_eq!(
            fake_toll_rebate.validate().unwrap_err().code,
            ErrorCode::PolicyFabricatedHazard
        );
    }

    #[test]
    fn gps_privacy_ring_buffer_bounds_retention_and_quantizes() {
        let mut ring = GpsPrivacyRingBuffer::new(4, 50.0).unwrap();
        let raw = LatLon::new(47.6205123, -122.3492817).unwrap();
        for i in 0..10 {
            ring.push_minimized(raw, 15.0, 90.0, 1_767_000_000 + i * 5);
        }
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.total_evicted(), 6);
        let latest = ring.latest().unwrap();
        assert_ne!(latest.quantized_pos.lat, raw.lat);
        ring.purge();
        assert!(ring.is_empty());
    }

    #[test]
    fn audit_log_chain_verifies_and_detects_tampering() {
        let mut log = PolicyAuditLog::new();
        log.record(100, "feed", "wzdx-1", PolicyVerdict::Accepted, "valid")
            .unwrap();
        log.record(
            200,
            "deadline",
            "trip-1",
            PolicyVerdict::Accepted,
            "updated",
        )
        .unwrap();
        assert!(log.verify_chain().unwrap());
    }

    #[test]
    fn feed_monotonicity_and_corridor_compliance_enforce_boundaries() {
        let mut tracker = FeedMonotonicityTracker::new(65_536);
        let payload = b"wzdx-v1";
        let meta = FeedSourceMetadata {
            source_id: "wsdot".to_string(),
            publisher: "WSDOT".to_string(),
            kind: LawfulFeedKind::OfficialDotWzdx,
            license: PermittedLicense::Cc0_1_0,
            authoritative_epoch: 1000,
            known_at_epoch: 1005,
            valid_until_epoch: 2000,
            max_allowed_age_sec: 1200,
            payload_sha256: sha256_bytes(payload),
            independently_supplied: false,
        };
        assert!(tracker.verify_and_record(&meta, payload).is_ok());

        let mut stale = meta.clone();
        stale.authoritative_epoch = 900;
        assert_eq!(
            tracker.verify_and_record(&stale, payload).unwrap_err().code,
            ErrorCode::PolicyUntrustedSource
        );

        let tunnel_rule = CorridorComplianceRule {
            corridor_name: "Mount Baker Tunnel".to_string(),
            is_tunnel: true,
            is_bridge: false,
            max_height_m: Some(4.2),
            max_weight_tons: Some(40.0),
            max_width_m: Some(2.6),
            hazmat_explosive_allowed: false,
            max_grade_percent: 3.0,
            wheelchair_curb_accessible: false,
        };
        let mut truck = df_core::VehicleProfile::freight_box_truck();
        truck.carries_hazmat = true;
        assert!(enforce_corridor_compliance(&truck, &tunnel_rule).is_err());

        let mut limiter = FeedRateLimiter::new(2.0, 0.1);
        assert!(limiter.check_and_consume("wsdot", 1000).is_ok());
        assert!(limiter.check_and_consume("wsdot", 1000).is_ok());
        assert!(limiter.check_and_consume("wsdot", 1000).is_err());

        let mut ledger = DeadlineAuditLedger::default();
        ledger
            .record_update(
                "trip-9",
                1000,
                None,
                Some(2200),
                "traveler",
                "Added 20-min arrival target",
            )
            .unwrap();
        assert_eq!(ledger.records_for_trip("trip-9").len(), 1);

        let env = CanonicalFeedEnvelope::seal("k1", "wsdot", 1000, b"wzdx-data").unwrap();
        assert!(env.verify(b"wzdx-data", 1010, 60).is_ok());
        assert!(env.verify(b"tampered", 1010, 60).is_err());

        let mut dag = ProvenanceLineageDag::new();
        dag.add_node(LineageNode {
            node_id: "clip-1".to_string(),
            kind: LineageArtifactKind::SpatialClip,
            revision_sha256: "a".repeat(64),
            created_epoch: 1000,
            parent_ids: vec![],
            source_note: "Seattle Overpass".to_string(),
        })
        .unwrap();
        dag.add_node(LineageNode {
            node_id: "graph-1".to_string(),
            kind: LineageArtifactKind::RoadGraph,
            revision_sha256: "b".repeat(64),
            created_epoch: 1010,
            parent_ids: vec!["clip-1".to_string()],
            source_note: "Compiled road graph".to_string(),
        })
        .unwrap();
        assert!(dag.audit().unwrap().valid);

        let att = build_governance_attestation(
            1050,
            &PolicyAuditLog::new(),
            &GpsPrivacyRingBuffer::new(16, 25.0).unwrap(),
            &LocalTimelineStore::default(),
        )
        .unwrap();
        assert!(att.audit_chain_intact);

        let mut ql = FeedQuotaLedger::default();
        ql.register_source("wsdot-wzdx", 10);
        assert!(ql.try_consume_poll("wsdot-wzdx", 1000).is_ok());
        let disc = build_standard_disclosure_bundle().unwrap();
        assert!(verify_disclosure_attributions(&disc).is_ok());

        let dirty = json!({"email": "user@example.com", "lat": 47.62051, "lon": -122.33012, "note": "ping from 10.0.1.5"});
        let (clean, count) = sanitize_diagnostic_json(&dirty, 25.0).unwrap();
        assert!(count >= 2);
        assert_eq!(clean.get("email").unwrap(), "[REDACTED]");
    }
}
