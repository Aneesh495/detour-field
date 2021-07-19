use serde::{Deserialize, Serialize};
use serde_json::Value;

use df_core::{DfError, DfResult, ErrorCode};

/// Forbidden attribute keys or narrative markers associated with private enforcement evasion
/// or personal surveillance/tracking. Kept strictly outside the data model.
const FORBIDDEN_ENFORCEMENT_TOKENS: &[&str] = &[
    "speed_trap",
    "speedtrap",
    "police_location",
    "officer_location",
    "cop_spotted",
    "hidden_radar",
    "laser_trap",
    "alpr_evasion",
    "plate_reader_bypass",
    "dui_checkpoint",
    "sobriety_checkpoint",
    "enforcement_pin",
    "patrol_unit_gps",
    "unmarked_cruiser",
    "driver_tracking_id",
    "device_imei",
    "vin_tracker",
    "private_stalker",
];

/// Validates raw JSON feed entries or overlay metadata to ensure no private/individual
/// enforcement locations or tracking attributes enter the engine.
pub fn reject_arbitrary_enforcement_json(value: &Value, context: &str) -> DfResult<()> {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let k_low = k.to_ascii_lowercase();
                for token in FORBIDDEN_ENFORCEMENT_TOKENS {
                    if k_low.contains(token) {
                        return Err(DfError::policy_rejected(
                            ErrorCode::PolicyRejectedEnforcement,
                            format!(
                                "rejected forbidden enforcement/tracking key '{k}' in {context}"
                            ),
                        )
                        .with_hint("Only public road closures, verified traffic control, and road hazards are permitted."));
                    }
                }
                reject_arbitrary_enforcement_json(v, context)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                reject_arbitrary_enforcement_json(item, context)?;
            }
        }
        Value::String(s) => {
            let s_low = s.to_ascii_lowercase();
            for token in FORBIDDEN_ENFORCEMENT_TOKENS {
                if s_low.contains(token) {
                    return Err(DfError::policy_rejected(
                        ErrorCode::PolicyRejectedEnforcement,
                        format!(
                            "rejected forbidden enforcement/tracking token '{token}' in {context}"
                        ),
                    ));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Validates textual tags/descriptions on overlays or road edges against enforcement evasion.
pub fn validate_public_incident_text(label: &str, description: &str) -> DfResult<()> {
    let combined = format!(
        "{} {}",
        label.to_ascii_lowercase(),
        description.to_ascii_lowercase()
    );
    for token in FORBIDDEN_ENFORCEMENT_TOKENS {
        if combined.contains(token) {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyRejectedEnforcement,
                format!(
                    "incident description contains disallowed enforcement/tracking marker '{token}'"
                ),
            ));
        }
    }
    // Also catch spaced natural-language variants.
    let spaced_variants = [
        "speed trap",
        "police hiding",
        "hidden patrol",
        "evade checkpoint",
        "avoid radar",
        "personal gps tracker",
    ];
    for phrase in spaced_variants {
        if combined.contains(phrase) {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyRejectedEnforcement,
                format!("incident description contains disallowed enforcement phrase '{phrase}'"),
            ));
        }
    }
    Ok(())
}

/// Candidate traffic/cost modification check catching fabricated hazards or impossible improvements.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlaySanityCheck {
    pub event_id: String,
    pub speed_multiplier: f64,
    pub delay_seconds: f64,
    pub toll_delta_cents: i32,
    pub confidence: f64,
    pub coordinate_snap_m: f64,
}

impl OverlaySanityCheck {
    pub fn validate(&self) -> DfResult<()> {
        if !self.speed_multiplier.is_finite()
            || self.speed_multiplier < 0.0
            || self.speed_multiplier > 1.05
        {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyFabricatedHazard,
                format!(
                    "event '{}' claims invalid speed_multiplier {} (cannot artificially boost speed beyond lawful limit)",
                    self.event_id, self.speed_multiplier
                ),
            ));
        }
        if !self.delay_seconds.is_finite()
            || self.delay_seconds < 0.0
            || self.delay_seconds > 43_200.0
        {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyFabricatedHazard,
                format!(
                    "event '{}' claims implausible delay_seconds {}",
                    self.event_id, self.delay_seconds
                ),
            ));
        }
        if self.toll_delta_cents < 0 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyFabricatedHazard,
                format!(
                    "event '{}' claims negative toll_delta_cents {} (edited expense improvement rejected)",
                    self.event_id, self.toll_delta_cents
                ),
            ));
        }
        if !self.confidence.is_finite() || !(0.05..=1.0).contains(&self.confidence) {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyFabricatedHazard,
                format!(
                    "event '{}' confidence {} outside [0.05, 1.0]",
                    self.event_id, self.confidence
                ),
            ));
        }
        if !self.coordinate_snap_m.is_finite() || self.coordinate_snap_m > 500.0 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyFabricatedHazard,
                format!(
                    "event '{}' snap distance {}m exceeds 500m road alignment tolerance",
                    self.event_id, self.coordinate_snap_m
                ),
            ));
        }
        Ok(())
    }
}
