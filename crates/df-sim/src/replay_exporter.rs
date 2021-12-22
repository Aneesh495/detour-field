use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use df_core::{DfError, DfResult, ErrorCode, LatLon, TimeZoneRule};
use df_search::RouteAlternative;

use crate::replay::CausalReplayReport;

/// Privacy-minimized GPX XML / GeoJSON summary metadata for trip verification & map export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportSummaryMetadata {
    pub export_id: String,
    pub quantized_precision_m: f64,
    pub waypoint_count: usize,
    pub feature_count: usize,
    pub total_distance_m: f64,
    pub p50_duration_sec: f64,
    pub p90_duration_sec: f64,
    pub total_toll_cents: u32,
}

fn format_iso8601_utc(epoch_sec: i64) -> String {
    let utc = TimeZoneRule::Utc.to_local(epoch_sec);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        utc.year, utc.month, utc.day, utc.hour, utc.minute, utc.second
    )
}

/// Exports candidate `RouteAlternative` trajectories as an RFC-7946 GeoJSON `FeatureCollection`
/// with coordinates snapped to privacy quantization grid if `quantize_m > 0.0`.
pub fn export_routes_to_geojson(routes: &[RouteAlternative], quantize_m: f64) -> DfResult<Value> {
    if routes.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "cannot export empty route list to GeoJSON",
        ));
    }

    let mut features = Vec::with_capacity(routes.len());
    for (idx, r) in routes.iter().enumerate() {
        let coords: Vec<[f64; 2]> = r
            .polyline
            .iter()
            .map(|p| {
                let pt = if quantize_m > 0.0 {
                    p.quantize(quantize_m)
                } else {
                    *p
                };
                [pt.lon, pt.lat]
            })
            .collect();

        features.push(json!({
            "type": "Feature",
            "id": r.route_id,
            "properties": {
                "rank": idx + 1,
                "label": r.label,
                "distance_m": (r.distance_m * 10.0).round() / 10.0,
                "p10_sec": (r.distribution.p10_sec * 10.0).round() / 10.0,
                "p50_sec": (r.distribution.p50_sec * 10.0).round() / 10.0,
                "p90_sec": (r.distribution.p90_sec * 10.0).round() / 10.0,
                "cvar_90_sec": (r.distribution.cvar_90_sec * 10.0).round() / 10.0,
                "missed_arrival_prob": (r.distribution.missed_arrival_prob * 1000.0).round() / 1000.0,
                "total_toll_cents": r.total_toll_cents,
                "total_energy_wh": r.total_energy_wh.round(),
                "total_wait_sec": r.total_wait_sec,
                "utility_score": (r.utility_score * 10.0).round() / 10.0,
                "explanation": r.explanation,
                "incident_count": r.incidents.len()
            },
            "geometry": {
                "type": "LineString",
                "coordinates": coords
            }
        }));
    }

    Ok(json!({
        "type": "FeatureCollection",
        "properties": {
            "exporter": "detour-field",
            "quantized_meters": quantize_m,
            "route_count": features.len()
        },
        "features": features
    }))
}

/// Exports a single `RouteAlternative` polyline into standard GPX 1.1 XML string with timestamps
/// spaced proportionally by `p50_sec`.
pub fn export_route_to_gpx_xml(
    route: &RouteAlternative,
    departure_epoch: i64,
    quantize_m: f64,
) -> DfResult<(String, ExportSummaryMetadata)> {
    if route.polyline.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "route polyline is empty",
        ));
    }

    let n = route.polyline.len();
    let total_dur = route.distribution.p50_sec.max(1.0);
    let mut xml = String::with_capacity(n * 96 + 512);
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<gpx version=\"1.1\" creator=\"DetourField\" xmlns=\"http://www.topografix.com/GPX/1/1\">\n");
    xml.push_str("  <metadata>\n");
    xml.push_str(&format!("    <name>{}</name>\n", escape_xml(&route.label)));
    xml.push_str(&format!(
        "    <time>{}</time>\n",
        format_iso8601_utc(departure_epoch)
    ));
    xml.push_str("  </metadata>\n  <trk>\n");
    xml.push_str(&format!(
        "    <name>{}</name>\n    <trkseg>\n",
        escape_xml(&route.label)
    ));

    for (i, pt) in route.polyline.iter().enumerate() {
        let qpt: LatLon = if quantize_m > 0.0 {
            pt.quantize(quantize_m)
        } else {
            *pt
        };
        let frac = if n <= 1 {
            0.0
        } else {
            (i as f64) / ((n - 1) as f64)
        };
        let t_epoch = departure_epoch + (frac * total_dur).round() as i64;
        xml.push_str(&format!(
            "      <trkpt lat=\"{:.6}\" lon=\"{:.6}\"><time>{}</time></trkpt>\n",
            qpt.lat,
            qpt.lon,
            format_iso8601_utc(t_epoch)
        ));
    }
    xml.push_str("    </trkseg>\n  </trk>\n</gpx>\n");

    let meta = ExportSummaryMetadata {
        export_id: route.route_id.clone(),
        quantized_precision_m: quantize_m,
        waypoint_count: n,
        feature_count: 1,
        total_distance_m: route.distance_m,
        p50_duration_sec: route.distribution.p50_sec,
        p90_duration_sec: route.distribution.p90_sec,
        total_toll_cents: route.total_toll_cents,
    };
    Ok((xml, meta))
}

fn escape_xml(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Summarizes a causal replay sequence into compact checkpoint telemetry rows without raw GPS retention.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayTimelineSummary {
    pub tick_count: usize,
    pub switch_count: usize,
    pub realized_total_sec: f64,
    pub realized_toll_cents: u32,
    pub local_start_label: String,
    pub final_active_corridor: String,
    pub reroute_events: Vec<String>,
}

pub fn summarize_causal_replay_timeline(
    report: &CausalReplayReport,
    tz: TimeZoneRule,
) -> ReplayTimelineSummary {
    let mut reroute_events = Vec::new();
    let mut prev_label: Option<String> = None;

    for tick in &report.ticks {
        let local = tz.to_local(tick.epoch_sec);
        let stamp = format!("{:02}:{:02}", local.hour, local.minute);
        if let Some(ref p) = prev_label
            && p != &tick.decision.active_route_id
        {
            reroute_events.push(format!(
                "{} -> switched from {} to {} ({})",
                stamp, p, tick.decision.active_route_id, tick.decision.reason
            ));
        }
        prev_label = Some(tick.decision.active_route_id.clone());
    }

    let start_epoch = report.ticks.first().map(|t| t.epoch_sec).unwrap_or(0);
    let local_start = tz.to_local(start_epoch);
    let local_start_label = format!(
        "{:04}-{:02}-{:02} {:02}:{:02} {}",
        local_start.year,
        local_start.month,
        local_start.day,
        local_start.hour,
        local_start.minute,
        if local_start.is_dst { "PDT" } else { "PST" }
    );

    ReplayTimelineSummary {
        tick_count: report.ticks.len(),
        switch_count: report.reroute_count,
        realized_total_sec: report.realized_duration_sec,
        realized_toll_cents: report.realized_toll_cents,
        local_start_label,
        final_active_corridor: report
            .ticks
            .last()
            .map(|t| t.decision.active_route_id.clone())
            .unwrap_or_default(),
        reroute_events,
    }
}
