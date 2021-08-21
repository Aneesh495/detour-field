use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, VehicleClass, VehicleProfile};

/// Legal corridor restriction profile evaluated during compliance auditing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CorridorComplianceRule {
    pub corridor_name: String,
    pub is_tunnel: bool,
    pub is_bridge: bool,
    pub max_height_m: Option<f64>,
    pub max_weight_tons: Option<f64>,
    pub max_width_m: Option<f64>,
    pub hazmat_explosive_allowed: bool,
    pub max_grade_percent: f64,
    pub wheelchair_curb_accessible: bool,
}

/// Result of auditing a vehicle profile against a road corridor's physical & legal rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplianceVerdict {
    pub permitted: bool,
    pub violations: Vec<String>,
}

/// Audits vehicle physical dimensions, hazmat rules, and accessibility constraints.
pub fn audit_corridor_compliance(
    vehicle: &VehicleProfile,
    rule: &CorridorComplianceRule,
) -> ComplianceVerdict {
    let mut violations = Vec::new();
    if let Some(mh) = rule.max_height_m
        && vehicle.height_m > mh
    {
        violations.push(format!(
            "vehicle height {:.2}m exceeds {} clearance {:.2}m",
            vehicle.height_m, rule.corridor_name, mh
        ));
    }
    if let Some(mw) = rule.max_weight_tons
        && vehicle.weight_tons > mw
    {
        violations.push(format!(
            "vehicle weight {:.1}t exceeds {} limit {:.1}t",
            vehicle.weight_tons, rule.corridor_name, mw
        ));
    }
    if let Some(mwid) = rule.max_width_m
        && vehicle.width_m > mwid
    {
        violations.push(format!(
            "vehicle width {:.2}m exceeds {} limit {:.2}m",
            vehicle.width_m, rule.corridor_name, mwid
        ));
    }
    if vehicle.carries_hazmat && !rule.hazmat_explosive_allowed {
        violations.push(format!(
            "hazmat cargo prohibited on {} (tunnel/bridge restriction)",
            rule.corridor_name
        ));
    }
    if rule.max_grade_percent.abs() > vehicle.max_grade_percent {
        violations.push(format!(
            "grade {:.1}% on {} exceeds vehicle grade limit {:.1}%",
            rule.max_grade_percent, rule.corridor_name, vehicle.max_grade_percent
        ));
    }
    if vehicle.wheelchair_accessible_required && !rule.wheelchair_curb_accessible {
        violations.push(format!(
            "{} lacks accessible curb/boarding support",
            rule.corridor_name
        ));
    }
    if vehicle.class == VehicleClass::Heavy5Axle && rule.is_tunnel && vehicle.carries_hazmat {
        violations.push("5-axle hazmat strictly prohibited in enclosed tunnel".to_string());
    }
    ComplianceVerdict {
        permitted: violations.is_empty(),
        violations,
    }
}

/// Validates that a chosen route does not violate any mandatory compliance constraints.
pub fn enforce_corridor_compliance(
    vehicle: &VehicleProfile,
    rule: &CorridorComplianceRule,
) -> DfResult<()> {
    let verdict = audit_corridor_compliance(vehicle, rule);
    if !verdict.permitted {
        return Err(DfError::policy_rejected(
            ErrorCode::NoLegalRoute,
            verdict.violations.join("; "),
        ));
    }
    Ok(())
}
