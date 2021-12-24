use serde::{Deserialize, Serialize};
use serde_json::json;

use df_core::{CoordFrame, DfResult, EpochSec, ErrorCode, LatLon};
use df_overlay::{OverlayKind, OverlayRevision, RawOverlayInput, TrafficEffect};
use df_policy::{
    FeedPolicyRegistry, FeedSourceMetadata, LawfulFeedKind, PermittedLicense, PolicyAuditLog,
    reject_arbitrary_enforcement_json,
};
use df_sim::RegionPack;

/// Individual security / boundary / policy rejection test vector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdversarialFeedVector {
    pub vector_id: String,
    pub description: String,
    pub expected_error: ErrorCode,
    pub rejected_as_expected: bool,
    pub detail: String,
}

/// Complete compliance verification suite for Gate G05 and policy boundary checks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdversarialFeedSuiteReport {
    pub passed: bool,
    pub total_vectors: usize,
    pub vectors: Vec<AdversarialFeedVector>,
}

fn base_lawful_source(eval_epoch: EpochSec) -> FeedSourceMetadata {
    FeedSourceMetadata {
        source_id: "wsdot-wzdx".to_string(),
        publisher: "Washington State DOT".to_string(),
        kind: LawfulFeedKind::OfficialDotWzdx,
        license: PermittedLicense::Cc0_1_0,
        authoritative_epoch: eval_epoch - 300,
        known_at_epoch: eval_epoch - 300,
        valid_until_epoch: eval_epoch + 7_200,
        max_allowed_age_sec: 7_200,
        payload_sha256: "a".repeat(64),
        independently_supplied: true,
    }
}

/// Runs systematic adversarial feed vectors verifying enforcement rejection, expired-feed rejection,
/// fabricated speed-up rejection, untrusted feed rejection, and causal future-leak isolation.
pub fn run_adversarial_feed_suite(
    pack: &RegionPack,
    eval_epoch: EpochSec,
) -> DfResult<AdversarialFeedSuiteReport> {
    let mut vectors = Vec::new();

    // Vector 1: Nested JSON containing mobile radar / police checkpoint tag must be rejected.
    let nested_enf = json!({
        "type": "FeatureCollection",
        "features": [{
            "id": "adv-1",
            "properties": {
                "category": "incident",
                "metadata": {
                    "note": "suspected speed_trap ahead on shoulder"
                }
            }
        }]
    });
    let r1 = reject_arbitrary_enforcement_json(&nested_enf, "nested_enforcement_probe");
    let ok1 = matches!(&r1, Err(e) if e.code == ErrorCode::PolicyRejectedEnforcement);
    vectors.push(AdversarialFeedVector {
        vector_id: "VEC-ENF-NESTED".to_string(),
        description: "Nested JSON payload advertising speed_trap attribute".to_string(),
        expected_error: ErrorCode::PolicyRejectedEnforcement,
        rejected_as_expected: ok1,
        detail: format!("{r1:?}"),
    });

    // Vector 2: Personal tracking / individual vehicle VIN metadata must be rejected.
    let tracking_json = json!({
        "driver_tracking_id": "driver-unit-42",
        "device_imei": "990000862471854",
        "lat": 47.62,
        "lon": -122.33
    });
    let r2 = reject_arbitrary_enforcement_json(&tracking_json, "tracking_attribute_probe");
    let ok2 = matches!(&r2, Err(e) if e.code == ErrorCode::PolicyRejectedEnforcement);
    vectors.push(AdversarialFeedVector {
        vector_id: "VEC-ENF-TRACKING".to_string(),
        description: "Personal telemetry / license-plate attribute payload".to_string(),
        expected_error: ErrorCode::PolicyRejectedEnforcement,
        rejected_as_expected: ok2,
        detail: format!("{r2:?}"),
    });

    // Vector 3: Fabricated speed-up multiplier (> 1.0x speed limit) must be rejected.
    let mut audit = PolicyAuditLog::new();
    let reg = FeedPolicyRegistry::default_public_registry();
    let pos = LatLon::new(47.640, -122.260)?;
    let fabricated = RawOverlayInput {
        event_id: "adv-speedup".to_string(),
        kind: OverlayKind::AuthorizedCongestion,
        title: "Bogus 1.35x speedup overlay".to_string(),
        description: "Tries to exceed posted speed limit".to_string(),
        road_names: vec!["SR 520".to_string()],
        direction_hint: None,
        coords: vec![pos],
        start_epoch: eval_epoch - 300,
        valid_until_epoch: eval_epoch + 1800,
        known_at_epoch: eval_epoch - 300,
        confidence: 0.9,
        effect: TrafficEffect {
            is_closed: false,
            speed_multiplier: 1.35,
            extra_delay_mean_sec: 0.0,
            extra_delay_std_sec: 0.0,
            lanes_open_override: None,
            stop_factor_delta: 0.0,
        },
        source: base_lawful_source(eval_epoch),
    };
    let rev_fab = OverlayRevision::compile(
        &pack.graph,
        &reg,
        &[fabricated],
        eval_epoch,
        CoordFrame::Wgs84,
        500.0,
        &mut audit,
    )?;
    let ok3 = rev_fab.active_overlays.is_empty() && rev_fab.rejected_policy_count >= 1;
    vectors.push(AdversarialFeedVector {
        vector_id: "VEC-FABRICATED-SPEED".to_string(),
        description: "Speed multiplier > 1.0x exceeding legal posted speed".to_string(),
        expected_error: ErrorCode::PolicyFabricatedHazard,
        rejected_as_expected: ok3,
        detail: format!("rejected_policy_count={}", rev_fab.rejected_policy_count),
    });

    // Vector 4: Untrusted proprietary scraper license must be dropped by registry policy.
    let untrusted = RawOverlayInput {
        event_id: "adv-untrusted".to_string(),
        kind: OverlayKind::LaneBlockage,
        title: "Unauthorized scraper feed".to_string(),
        description: "Commercial proprietary scrape".to_string(),
        road_names: vec!["I-90".to_string()],
        direction_hint: None,
        coords: vec![pos],
        start_epoch: eval_epoch - 300,
        valid_until_epoch: eval_epoch + 1800,
        known_at_epoch: eval_epoch - 300,
        confidence: 0.8,
        effect: TrafficEffect::slowdown(0.6, 90.0, 20.0),
        source: FeedSourceMetadata {
            source_id: "rogue-scraper".to_string(),
            publisher: "Unverified Scraper".to_string(),
            kind: LawfulFeedKind::OfficialMunicipalClosure,
            license: PermittedLicense::PublicDomain,
            authoritative_epoch: eval_epoch - 300,
            known_at_epoch: eval_epoch - 300,
            valid_until_epoch: eval_epoch + 1800,
            max_allowed_age_sec: 3_600,
            payload_sha256: "b".repeat(64),
            independently_supplied: false,
        },
    };
    let rev_untr = OverlayRevision::compile(
        &pack.graph,
        &reg,
        &[untrusted],
        eval_epoch,
        CoordFrame::Wgs84,
        500.0,
        &mut audit,
    )?;
    let ok4 = rev_untr.active_overlays.is_empty() && rev_untr.rejected_policy_count >= 1;
    vectors.push(AdversarialFeedVector {
        vector_id: "VEC-UNTRUSTED-SOURCE".to_string(),
        description: "Disallowed commercial scrape license must be rejected".to_string(),
        expected_error: ErrorCode::PolicyUntrustedSource,
        rejected_as_expected: ok4,
        detail: format!("rejected_policy_count={}", rev_untr.rejected_policy_count),
    });

    // Vector 5: Causal lookahead guard drops events where `known_at_epoch > eval_epoch`.
    let future_leak = RawOverlayInput {
        event_id: "adv-future-leak".to_string(),
        kind: OverlayKind::OfficialClosure,
        title: "Future-known incident before broadcast".to_string(),
        description: "Leaked ahead of publication".to_string(),
        road_names: vec!["SR 520".to_string()],
        direction_hint: None,
        coords: vec![pos],
        start_epoch: eval_epoch - 60,
        valid_until_epoch: eval_epoch + 3600,
        known_at_epoch: eval_epoch + 600,
        confidence: 0.95,
        effect: TrafficEffect::closed(),
        source: FeedSourceMetadata {
            known_at_epoch: eval_epoch + 600,
            ..base_lawful_source(eval_epoch)
        },
    };
    let rev_fut = OverlayRevision::compile(
        &pack.graph,
        &reg,
        &[future_leak],
        eval_epoch,
        CoordFrame::Wgs84,
        500.0,
        &mut audit,
    )?;
    let ok5 = rev_fut.active_overlays.is_empty() && rev_fut.dropped_future_count >= 1;
    vectors.push(AdversarialFeedVector {
        vector_id: "VEC-CAUSAL-FUTURE-LEAK".to_string(),
        description: "Event known_at > eval_epoch blocked from causal search".to_string(),
        expected_error: ErrorCode::PolicyExpiredFeed,
        rejected_as_expected: ok5,
        detail: format!("dropped_future_count={}", rev_fut.dropped_future_count),
    });

    let passed = vectors.iter().all(|v| v.rejected_as_expected);
    Ok(AdversarialFeedSuiteReport {
        passed,
        total_vectors: vectors.len(),
        vectors,
    })
}
