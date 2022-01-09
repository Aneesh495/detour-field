use crate::error::{DfError, DfResult, ErrorCode};

pub const MPS_PER_MPH: f64 = 0.447_04;
pub const MPS_PER_KPH: f64 = 1.0 / 3.6;
pub const METERS_PER_FOOT: f64 = 0.304_8;
pub const METERS_PER_MILE: f64 = 1_609.344;
pub const KG_PER_SHORT_TON: f64 = 907.184_74;
pub const KG_PER_METRIC_TONNE: f64 = 1_000.0;
pub const WH_PER_GALLON_GASOLINE: f64 = 33_700.0;
pub const GRAMS_CO2_PER_GALLON_GASOLINE: f64 = 8_887.0;

pub fn mph_to_mps(mph: f64) -> DfResult<f64> {
    if !mph.is_finite() || !(0.0..=250.0).contains(&mph) {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            format!("invalid speed in mph: {mph}"),
        ));
    }
    Ok(mph * MPS_PER_MPH)
}

pub fn mps_to_mph(mps: f64) -> DfResult<f64> {
    if !mps.is_finite() || !(0.0..=120.0).contains(&mps) {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            format!("invalid speed in m/s: {mps}"),
        ));
    }
    Ok(mps / MPS_PER_MPH)
}

pub fn kph_to_mps(kph: f64) -> DfResult<f64> {
    if !kph.is_finite() || !(0.0..=400.0).contains(&kph) {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            format!("invalid speed in km/h: {kph}"),
        ));
    }
    Ok(kph * MPS_PER_KPH)
}

pub fn feet_and_inches_to_meters(feet: f64, inches: f64) -> DfResult<f64> {
    if !feet.is_finite() || !inches.is_finite() || feet < 0.0 || inches < 0.0 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "negative or non-finite height clearance",
        ));
    }
    Ok((feet + inches / 12.0) * METERS_PER_FOOT)
}

/// Parses imperial height tag formats such as `"14'6\""`, `"14 ft 6 in"`, or `"4.4 m"`.
pub fn parse_clearance_height_m(raw: &str) -> Option<f64> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((ft_part, in_part)) = trimmed.split_once('\'') {
        let feet: f64 = ft_part.trim().parse().ok()?;
        let clean_in = in_part.trim().trim_end_matches('"').trim();
        let inches: f64 = if clean_in.is_empty() {
            0.0
        } else {
            clean_in.parse().ok()?
        };
        return feet_and_inches_to_meters(feet, inches).ok();
    }
    let clean_m = trimmed.trim_end_matches('m').trim();
    clean_m
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.5)
}

pub fn short_tons_to_metric_tonnes(short_tons: f64) -> DfResult<f64> {
    if !short_tons.is_finite() || short_tons < 0.0 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "invalid weight in short tons",
        ));
    }
    Ok((short_tons * KG_PER_SHORT_TON) / KG_PER_METRIC_TONNE)
}

pub fn wh_to_gasoline_co2_grams(wh: f64) -> f64 {
    if !wh.is_finite() || wh <= 0.0 {
        0.0
    } else {
        (wh / WH_PER_GALLON_GASOLINE) * GRAMS_CO2_PER_GALLON_GASOLINE
    }
}
