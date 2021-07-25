use chrono::DateTime;
use serde_json::Value;

use df_core::{DfError, DfResult, EpochSec, ErrorCode, LatLon, sha256_bytes};
use df_policy::{
    FeedSourceMetadata, LawfulFeedKind, PermittedLicense, reject_arbitrary_enforcement_json,
    validate_public_incident_text,
};

use crate::events::{OverlayKind, RawOverlayInput, TrafficEffect};

/// Parses a US DOT WZDx v4.2 GeoJSON feed into lawful `RawOverlayInput` items.
/// Rejects any feature containing forbidden enforcement or personal tracking attributes.
pub fn parse_wzdx_v42_geojson(
    raw_bytes: &[u8],
    source_id: &str,
    known_at_epoch: EpochSec,
    default_ttl_sec: u64,
) -> DfResult<Vec<RawOverlayInput>> {
    let payload_sha256 = sha256_bytes(raw_bytes);
    let doc: Value = serde_json::from_slice(raw_bytes)?;
    reject_arbitrary_enforcement_json(&doc, "wzdx_v42_document")?;

    let feed_info = doc
        .get("road_event_feed_info")
        .or_else(|| doc.get("feed_info"))
        .ok_or_else(|| {
            DfError::new(
                ErrorCode::InvalidInput,
                "WZDx document missing road_event_feed_info",
            )
        })?;

    let publisher = feed_info
        .get("publisher")
        .and_then(|v| v.as_str())
        .unwrap_or("US DOT WZDx")
        .to_string();
    let update_date_str = feed_info
        .get("update_date")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let auth_epoch = parse_iso8601_epoch(update_date_str).unwrap_or(known_at_epoch);

    let features = doc
        .get("features")
        .and_then(|v| v.as_array())
        .ok_or_else(|| DfError::new(ErrorCode::InvalidInput, "WZDx document missing features"))?;

    let mut events = Vec::new();
    for feat in features {
        let props = match feat.get("properties") {
            Some(p) => p,
            None => continue,
        };
        let core = props.get("core_details").unwrap_or(props);
        let event_id = feat
            .get("id")
            .and_then(|v| v.as_str())
            .or_else(|| core.get("name").and_then(|v| v.as_str()))
            .unwrap_or("wzdx-event")
            .to_string();
        let event_type = core
            .get("event_type")
            .and_then(|v| v.as_str())
            .unwrap_or("work-zone");
        let desc = core
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("Official work zone")
            .to_string();
        let road_names: Vec<String> = core
            .get("road_names")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let direction_hint = core
            .get("direction")
            .and_then(|v| v.as_str())
            .map(ToString::to_string);

        let title = format!("{}: {}", event_type, road_names.join(" / "));
        validate_public_incident_text(&title, &desc)?;

        let vehicle_impact = props
            .get("vehicle_impact")
            .and_then(|v| v.as_str())
            .unwrap_or("some-lanes-closed");
        let (kind, effect) = match vehicle_impact {
            "all-lanes-closed" => (OverlayKind::OfficialClosure, TrafficEffect::closed()),
            "some-lanes-closed" => (
                OverlayKind::RoadWorks,
                TrafficEffect::slowdown(0.55, 240.0, 140.0),
            ),
            "all-lanes-open" => (
                OverlayKind::RoadWorks,
                TrafficEffect::slowdown(0.88, 35.0, 25.0),
            ),
            _ => (
                OverlayKind::LaneBlockage,
                TrafficEffect::slowdown(0.65, 160.0, 95.0),
            ),
        };

        let start_epoch = props
            .get("start_date")
            .and_then(|v| v.as_str())
            .and_then(parse_iso8601_epoch)
            .unwrap_or(auth_epoch);
        let valid_until_epoch = props
            .get("end_date")
            .and_then(|v| v.as_str())
            .and_then(parse_iso8601_epoch)
            .unwrap_or_else(|| auth_epoch + default_ttl_sec as i64)
            .max(auth_epoch + 60);

        let coords = extract_geojson_coords(feat.get("geometry"))?;
        if coords.is_empty() {
            continue;
        }

        let source = FeedSourceMetadata {
            source_id: source_id.to_string(),
            publisher: publisher.clone(),
            kind: LawfulFeedKind::OfficialDotWzdx,
            license: PermittedLicense::Cc0_1_0,
            authoritative_epoch: auth_epoch,
            known_at_epoch,
            valid_until_epoch,
            max_allowed_age_sec: default_ttl_sec.max(3600),
            payload_sha256: payload_sha256.clone(),
            independently_supplied: false,
        };

        events.push(RawOverlayInput {
            event_id,
            kind,
            title,
            description: desc,
            road_names,
            direction_hint,
            coords,
            start_epoch,
            valid_until_epoch,
            known_at_epoch,
            confidence: 0.92,
            effect,
            source,
        });
    }
    Ok(events)
}

fn parse_iso8601_epoch(raw: &str) -> Option<EpochSec> {
    if raw.trim().is_empty() {
        return None;
    }
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.timestamp())
}

fn extract_geojson_coords(geom: Option<&Value>) -> DfResult<Vec<LatLon>> {
    let Some(g) = geom else {
        return Ok(Vec::new());
    };
    let g_type = g.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let coords_val = g.get("coordinates");
    let mut out = Vec::new();
    match (g_type, coords_val) {
        ("Point", Some(Value::Array(pair))) => {
            if let Some(pt) = parse_lon_lat_pair(pair)? {
                out.push(pt);
            }
        }
        ("LineString" | "MultiPoint", Some(Value::Array(items))) => {
            for item in items {
                if let Value::Array(pair) = item
                    && let Some(pt) = parse_lon_lat_pair(pair)?
                {
                    out.push(pt);
                }
            }
        }
        _ => {}
    }
    Ok(out)
}

fn parse_lon_lat_pair(pair: &[Value]) -> DfResult<Option<LatLon>> {
    if pair.len() < 2 {
        return Ok(None);
    }
    let Some(lon) = pair[0].as_f64() else {
        return Ok(None);
    };
    let Some(lat) = pair[1].as_f64() else {
        return Ok(None);
    };
    Ok(Some(LatLon::new(lat, lon)?))
}
