use chrono::DateTime;
use serde_json::Value;

use df_core::{DfError, DfResult, EpochSec, ErrorCode, LatLon, sha256_bytes};
use df_policy::{
    FeedSourceMetadata, LawfulFeedKind, PermittedLicense, reject_arbitrary_enforcement_json,
    validate_public_incident_text,
};

use crate::events::{OverlayKind, RawOverlayInput, TrafficEffect};

/// Parses an Open511 v1.1 JSON road-event payload into lawful `RawOverlayInput` items.
pub fn parse_open511_json(
    raw_bytes: &[u8],
    source_id: &str,
    publisher: &str,
    known_at_epoch: EpochSec,
    default_ttl_sec: u64,
) -> DfResult<Vec<RawOverlayInput>> {
    let payload_sha256 = sha256_bytes(raw_bytes);
    let doc: Value = serde_json::from_slice(raw_bytes)?;
    reject_arbitrary_enforcement_json(&doc, "open511_document")?;

    let events = doc
        .get("events")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            DfError::new(ErrorCode::InvalidInput, "Open511 JSON missing events array")
        })?;

    let mut out = Vec::new();
    for ev in events {
        let status = ev
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("ACTIVE");
        if !status.eq_ignore_ascii_case("ACTIVE") {
            continue;
        }
        let id = ev
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("open511-ev")
            .to_string();
        let headline = ev
            .get("headline")
            .and_then(|v| v.as_str())
            .unwrap_or("Municipal traffic event")
            .to_string();
        let description = ev
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or(&headline)
            .to_string();
        validate_public_incident_text(&headline, &description)?;

        let ev_type = ev
            .get("event_type")
            .and_then(|v| v.as_str())
            .unwrap_or("INCIDENT");
        let severity = ev
            .get("severity")
            .and_then(|v| v.as_str())
            .unwrap_or("MODERATE");

        let mut road_names = Vec::new();
        let mut direction_hint = None;
        let mut is_closed = false;
        if let Some(roads) = ev.get("roads").and_then(|v| v.as_array()) {
            for r in roads {
                if let Some(name) = r.get("name").and_then(|v| v.as_str()) {
                    road_names.push(name.to_string());
                }
                if direction_hint.is_none() {
                    direction_hint = r
                        .get("direction")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                }
                if let Some(state) = r.get("state").and_then(|v| v.as_str())
                    && state.eq_ignore_ascii_case("CLOSED")
                {
                    is_closed = true;
                }
            }
        }

        let kind = if is_closed {
            OverlayKind::OfficialClosure
        } else {
            match ev_type {
                "CONSTRUCTION" => OverlayKind::RoadWorks,
                "WEATHER_CONDITION" => OverlayKind::FloodHazard,
                "SPECIAL_EVENT" => LawfulFeedKind::VerifiedTrafficControl.into(),
                _ => OverlayKind::LaneBlockage,
            }
        };

        let effect = if is_closed {
            TrafficEffect::closed()
        } else if severity.eq_ignore_ascii_case("MAJOR") || severity.eq_ignore_ascii_case("SEVERE")
        {
            TrafficEffect::slowdown(0.45, 320.0, 180.0)
        } else {
            TrafficEffect::slowdown(0.72, 110.0, 65.0)
        };

        let (start_epoch, valid_until_epoch) =
            extract_open511_interval(ev, known_at_epoch, default_ttl_sec);
        let coords = extract_open511_coords(ev.get("geography"))?;
        if coords.is_empty() {
            continue;
        }

        out.push(RawOverlayInput {
            event_id: id,
            kind,
            title: headline,
            description,
            road_names,
            direction_hint,
            coords,
            start_epoch,
            valid_until_epoch,
            known_at_epoch,
            confidence: 0.90,
            effect,
            source: FeedSourceMetadata {
                source_id: source_id.to_string(),
                publisher: publisher.to_string(),
                kind: LawfulFeedKind::OfficialMunicipalClosure,
                license: PermittedLicense::Open511Permitted,
                authoritative_epoch: start_epoch.min(known_at_epoch),
                known_at_epoch,
                valid_until_epoch,
                max_allowed_age_sec: default_ttl_sec.max(3600),
                payload_sha256: payload_sha256.clone(),
                independently_supplied: false,
            },
        });
    }
    Ok(out)
}

impl From<LawfulFeedKind> for OverlayKind {
    fn from(k: LawfulFeedKind) -> Self {
        OverlayKind::from_feed_kind(k, false)
    }
}

fn extract_open511_interval(ev: &Value, known_at: EpochSec, ttl: u64) -> (EpochSec, EpochSec) {
    if let Some(intervals) = ev
        .get("schedule")
        .and_then(|s| s.get("intervals"))
        .and_then(|i| i.as_array())
        && let Some(first) = intervals.first().and_then(|v| v.as_str())
        && let Some((a, b)) = first.split_once('/')
    {
        let start = DateTime::parse_from_rfc3339(a)
            .ok()
            .map(|dt| dt.timestamp())
            .unwrap_or(known_at);
        let end = DateTime::parse_from_rfc3339(b)
            .ok()
            .map(|dt| dt.timestamp())
            .unwrap_or(known_at + ttl as i64);
        return (start, end.max(start + 60));
    }
    (known_at, known_at + ttl as i64)
}

fn extract_open511_coords(geom: Option<&Value>) -> DfResult<Vec<LatLon>> {
    let Some(g) = geom else {
        return Ok(Vec::new());
    };
    let gtype = g.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let coords = g.get("coordinates");
    let mut out = Vec::new();
    match (gtype, coords) {
        ("Point", Some(Value::Array(pair))) if pair.len() >= 2 => {
            if let (Some(lon), Some(lat)) = (pair[0].as_f64(), pair[1].as_f64()) {
                out.push(LatLon::new(lat, lon)?);
            }
        }
        ("LineString", Some(Value::Array(pts))) => {
            for p in pts {
                if let Value::Array(pair) = p
                    && pair.len() >= 2
                    && let (Some(lon), Some(lat)) = (pair[0].as_f64(), pair[1].as_f64())
                {
                    out.push(LatLon::new(lat, lon)?);
                }
            }
        }
        _ => {}
    }
    Ok(out)
}
