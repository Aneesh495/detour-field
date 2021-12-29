use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};
use crate::geo::{BoundingBox, LatLon};

const BASE32_ALPHABET: &[u8; 32] = b"0123456789bcdefghjkmnpqrstuvwxyz";

/// Decoded WGS84 geohash cell bounds and center point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeohashCell {
    pub code: String,
    pub precision: usize,
    pub center: LatLon,
    pub bounds: BoundingBox,
}

fn char_to_bits(ch: char) -> DfResult<u8> {
    let b = ch as u8;
    for (idx, &cand) in BASE32_ALPHABET.iter().enumerate() {
        if cand == b {
            return Ok(idx as u8);
        }
    }
    Err(DfError::new(
        ErrorCode::InvalidInput,
        format!("invalid base32 geohash character '{ch}'"),
    ))
}

/// Encodes `pos` into a deterministic standard base-32 Geohash string of length `precision` (1..=12).
pub fn encode_geohash(pos: LatLon, precision: usize) -> DfResult<String> {
    let prec = precision.clamp(1, 12);
    let mut lat_min = -90.0_f64;
    let mut lat_max = 90.0_f64;
    let mut lon_min = -180.0_f64;
    let mut lon_max = 180.0_f64;

    let mut is_lon = true;
    let mut bit = 0u8;
    let mut ch_idx = 0usize;
    let mut out = String::with_capacity(prec);

    while out.len() < prec {
        if is_lon {
            let mid = 0.5 * (lon_min + lon_max);
            if pos.lon >= mid {
                ch_idx = (ch_idx << 1) | 1;
                lon_min = mid;
            } else {
                ch_idx <<= 1;
                lon_max = mid;
            }
        } else {
            let mid = 0.5 * (lat_min + lat_max);
            if pos.lat >= mid {
                ch_idx = (ch_idx << 1) | 1;
                lat_min = mid;
            } else {
                ch_idx <<= 1;
                lat_max = mid;
            }
        }
        is_lon = !is_lon;
        bit += 1;
        if bit == 5 {
            out.push(BASE32_ALPHABET[ch_idx] as char);
            bit = 0;
            ch_idx = 0;
        }
    }
    Ok(out)
}

/// Decodes a standard base-32 Geohash string into its exact WGS84 bounding box and center.
pub fn decode_geohash(code: &str) -> DfResult<GeohashCell> {
    if code.is_empty() || code.len() > 12 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "geohash length must be 1..=12",
        ));
    }
    let mut lat_min = -90.0_f64;
    let mut lat_max = 90.0_f64;
    let mut lon_min = -180.0_f64;
    let mut lon_max = 180.0_f64;
    let mut is_lon = true;

    for ch in code.chars() {
        let bits = char_to_bits(ch)?;
        for shift in (0..5).rev() {
            let bit = (bits >> shift) & 1;
            if is_lon {
                let mid = 0.5 * (lon_min + lon_max);
                if bit == 1 {
                    lon_min = mid;
                } else {
                    lon_max = mid;
                }
            } else {
                let mid = 0.5 * (lat_min + lat_max);
                if bit == 1 {
                    lat_min = mid;
                } else {
                    lat_max = mid;
                }
            }
            is_lon = !is_lon;
        }
    }

    let bounds = BoundingBox::new(lat_min, lon_min, lat_max, lon_max)?;
    let center = LatLon::new(0.5 * (lat_min + lat_max), 0.5 * (lon_min + lon_max))?;
    Ok(GeohashCell {
        code: code.to_string(),
        precision: code.len(),
        center,
        bounds,
    })
}

/// Computes the 8 surrounding Moore neighbors + self for spatial overlay cache lookup.
pub fn geohash_neighbors_3x3(code: &str) -> DfResult<Vec<String>> {
    let cell = decode_geohash(code)?;
    let d_lat = (cell.bounds.max_lat - cell.bounds.min_lat).max(1e-7);
    let d_lon = (cell.bounds.max_lon - cell.bounds.min_lon).max(1e-7);

    let mut out = Vec::with_capacity(9);
    for dy in [-1_i32, 0, 1] {
        for dx in [-1_i32, 0, 1] {
            let n_lat = (cell.center.lat + (dy as f64) * d_lat).clamp(-89.9999, 89.9999);
            let mut n_lon = cell.center.lon + (dx as f64) * d_lon;
            if n_lon > 180.0 {
                n_lon -= 360.0;
            } else if n_lon < -180.0 {
                n_lon += 360.0;
            }
            let neighbor = encode_geohash(LatLon::new(n_lat, n_lon)?, cell.precision)?;
            if !out.contains(&neighbor) {
                out.push(neighbor);
            }
        }
    }
    Ok(out)
}

/// Returns a deterministic list of Geohash prefix cells covering `bbox` at `precision`.
pub fn geohash_cover_bbox(
    bbox: BoundingBox,
    precision: usize,
    max_cells: usize,
) -> DfResult<Vec<String>> {
    let prec = precision.clamp(1, 9);
    let seed = encode_geohash(bbox.center(), prec)?;
    let sample = decode_geohash(&seed)?;
    let step_lat = (sample.bounds.max_lat - sample.bounds.min_lat).max(1e-6);
    let step_lon = (sample.bounds.max_lon - sample.bounds.min_lon).max(1e-6);

    let mut set = Vec::new();
    let mut lat = bbox.min_lat;
    while lat <= bbox.max_lat + 1e-9 && set.len() < max_cells {
        let mut lon = bbox.min_lon;
        while lon <= bbox.max_lon + 1e-9 && set.len() < max_cells {
            let code = encode_geohash(
                LatLon::new(lat.clamp(-89.999, 89.999), lon.clamp(-179.999, 179.999))?,
                prec,
            )?;
            if !set.contains(&code) {
                set.push(code);
            }
            lon += step_lon;
        }
        lat += step_lat;
    }
    Ok(set)
}
