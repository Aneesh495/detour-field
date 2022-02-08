use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, LatLon};

/// Policy-enforced sanitized telemetry event safe for local operator diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SanitizedDiagnosticRecord {
    pub category: String,
    pub approximate_pos: Option<LatLon>,
    pub quantized_meters: f64,
    pub redacted_fields: usize,
    pub message: String,
}

const SENSITIVE_FIELD_KEYS: &[&str] = &[
    "vin",
    "license_plate",
    "imei",
    "imsi",
    "phone",
    "email",
    "ssn",
    "ip_address",
    "driver_id",
    "device_id",
];

fn contains_ipv4_like_token(text: &str) -> bool {
    for tok in text.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
        let parts: Vec<&str> = clean.split('.').collect();
        if parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
            return true;
        }
    }
    false
}

/// Sanitizes an arbitrary narrative log string, stripping IPv4 addresses or `@` email-like substrings
/// and ensuring bounded message length (`<= 512` chars).
pub fn redact_diagnostic_message(raw: &str) -> (String, usize) {
    let mut redactions = 0usize;
    let mut words = Vec::new();
    for tok in raw.split_whitespace() {
        if tok.contains('@') && tok.contains('.') {
            words.push("[REDACTED_EMAIL]".to_string());
            redactions += 1;
        } else if contains_ipv4_like_token(tok) {
            words.push("[REDACTED_IP]".to_string());
            redactions += 1;
        } else {
            words.push(tok.to_string());
        }
    }
    let mut joined = words.join(" ");
    if joined.len() > 512 {
        joined.truncate(512);
    }
    (joined, redactions)
}

/// Recursively strips private identifier keys from diagnostic JSON payloads and coarsens
/// raw lat/lon fields to at least `quantize_m` resolution.
pub fn sanitize_diagnostic_json(
    val: &serde_json::Value,
    quantize_m: f64,
) -> DfResult<(serde_json::Value, usize)> {
    if !quantize_m.is_finite() || quantize_m < 10.0 {
        return Err(DfError::policy_rejected(
            ErrorCode::PolicyPrivacyViolation,
            "diagnostic sanitization quantize_m must be >= 10.0m",
        ));
    }
    let mut count = 0usize;
    let out = sanitize_inner(val, quantize_m, &mut count);
    Ok((out, count))
}

fn sanitize_inner(
    val: &serde_json::Value,
    quantize_m: f64,
    redactions: &mut usize,
) -> serde_json::Value {
    match val {
        serde_json::Value::Object(map) => {
            let mut next = serde_json::Map::new();
            for (k, v) in map {
                let kl = k.to_ascii_lowercase();
                if SENSITIVE_FIELD_KEYS.iter().any(|bad| kl.contains(bad)) {
                    *redactions += 1;
                    next.insert(
                        k.clone(),
                        serde_json::Value::String("[REDACTED]".to_string()),
                    );
                } else {
                    next.insert(k.clone(), sanitize_inner(v, quantize_m, redactions));
                }
            }
            if let (Some(lat), Some(lon)) = (
                next.get("lat").and_then(serde_json::Value::as_f64),
                next.get("lon").and_then(serde_json::Value::as_f64),
            ) && let Ok(pt) = LatLon::new(lat, lon)
            {
                let q = pt.quantize(quantize_m);
                next.insert("lat".to_string(), serde_json::json!(q.lat));
                next.insert("lon".to_string(), serde_json::json!(q.lon));
            }
            serde_json::Value::Object(next)
        }
        serde_json::Value::Array(arr) => serde_json::Value::Array(
            arr.iter()
                .map(|v| sanitize_inner(v, quantize_m, redactions))
                .collect(),
        ),
        serde_json::Value::String(s) => {
            let (clean, c) = redact_diagnostic_message(s);
            *redactions += c;
            serde_json::Value::String(clean)
        }
        _ => val.clone(),
    }
}
