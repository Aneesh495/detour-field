use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use df_core::{BoundingBox, DfError, DfResult, ErrorCode, LatLon};

const MAX_VERTICES_PER_FEATURE: usize = 20_000;

/// Strict structural validation report for incoming RFC-7946 GeoJSON hazard/work-zone feeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoJsonValidationReport {
    pub feature_count: usize,
    pub total_vertices: usize,
    pub features_within_clip: usize,
    pub features_outside_clip: usize,
    pub duplicate_ids_found: usize,
    pub warnings: Vec<String>,
}

fn validate_coord_pair(coord: &Value) -> DfResult<LatLon> {
    let arr = coord.as_array().ok_or_else(|| {
        DfError::new(
            ErrorCode::InvalidInput,
            "GeoJSON position must be a [lon, lat] JSON array",
        )
    })?;
    if arr.len() < 2 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "GeoJSON position must have at least [lon, lat]",
        ));
    }
    let lon = arr[0].as_f64().ok_or_else(|| {
        DfError::new(
            ErrorCode::CoordinateOutOfBounds,
            "GeoJSON longitude is not numeric",
        )
    })?;
    let lat = arr[1].as_f64().ok_or_else(|| {
        DfError::new(
            ErrorCode::CoordinateOutOfBounds,
            "GeoJSON latitude is not numeric",
        )
    })?;
    LatLon::new(lat, lon)
}

fn extract_geometry_vertices(geom: &Value) -> DfResult<Vec<LatLon>> {
    let gtype = geom
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| DfError::new(ErrorCode::InvalidInput, "GeoJSON geometry missing 'type'"))?;
    let coords = geom.get("coordinates").ok_or_else(|| {
        DfError::new(
            ErrorCode::InvalidInput,
            "GeoJSON geometry missing 'coordinates'",
        )
    })?;

    let mut out = Vec::new();
    match gtype {
        "Point" => {
            out.push(validate_coord_pair(coords)?);
        }
        "LineString" | "MultiPoint" => {
            let arr = coords.as_array().ok_or_else(|| {
                DfError::new(ErrorCode::InvalidInput, "expected array of coordinates")
            })?;
            for c in arr {
                out.push(validate_coord_pair(c)?);
            }
        }
        "Polygon" | "MultiLineString" => {
            let rings = coords.as_array().ok_or_else(|| {
                DfError::new(
                    ErrorCode::InvalidInput,
                    "expected array of coordinate rings",
                )
            })?;
            for ring in rings {
                let pts = ring.as_array().ok_or_else(|| {
                    DfError::new(ErrorCode::InvalidInput, "ring coordinates must be an array")
                })?;
                for c in pts {
                    out.push(validate_coord_pair(c)?);
                }
            }
        }
        "MultiPolygon" => {
            let polys = coords.as_array().ok_or_else(|| {
                DfError::new(ErrorCode::InvalidInput, "expected array of polygons")
            })?;
            for poly in polys {
                let rings = poly.as_array().ok_or_else(|| {
                    DfError::new(ErrorCode::InvalidInput, "polygon must be an array")
                })?;
                for ring in rings {
                    let pts = ring.as_array().ok_or_else(|| {
                        DfError::new(ErrorCode::InvalidInput, "ring must be an array")
                    })?;
                    for c in pts {
                        out.push(validate_coord_pair(c)?);
                    }
                }
            }
        }
        other => {
            return Err(DfError::new(
                ErrorCode::UnsupportedVersion,
                format!("unsupported GeoJSON geometry type: {other}"),
            ));
        }
    }

    if out.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "GeoJSON geometry contains zero coordinates",
        ));
    }
    if out.len() > MAX_VERTICES_PER_FEATURE {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            format!(
                "GeoJSON feature vertex count {} exceeds safety cap {MAX_VERTICES_PER_FEATURE}",
                out.len()
            ),
        ));
    }
    Ok(out)
}

/// Validates RFC-7946 `FeatureCollection` bytes strictly against coordinate bounds,
/// cardinality limits, and optional spatial clip containment.
pub fn validate_geojson_feature_collection(
    raw_bytes: &[u8],
    clip_bbox: Option<BoundingBox>,
) -> DfResult<GeoJsonValidationReport> {
    let val: Value = serde_json::from_slice(raw_bytes).map_err(|e| {
        DfError::new(
            ErrorCode::SerializationFailure,
            format!("invalid JSON in GeoJSON feed: {e}"),
        )
    })?;

    let root_type = val.get("type").and_then(Value::as_str).unwrap_or("");
    if !root_type.is_empty() && root_type != "FeatureCollection" {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            format!("expected FeatureCollection, got {root_type}"),
        ));
    }

    let features = val
        .get("features")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            DfError::new(
                ErrorCode::InvalidInput,
                "GeoJSON feed missing 'features' array",
            )
        })?;

    let mut seen_ids = HashSet::new();
    let mut duplicate_ids_found = 0usize;
    let mut total_vertices = 0usize;
    let mut features_within_clip = 0usize;
    let mut features_outside_clip = 0usize;
    let mut warnings = Vec::new();

    for (idx, feat) in features.iter().enumerate() {
        let fid = feat
            .get("id")
            .and_then(Value::as_str)
            .map(String::from)
            .or_else(|| {
                feat.get("id")
                    .and_then(Value::as_i64)
                    .map(|n| n.to_string())
            })
            .unwrap_or_else(|| format!("anon-{idx}"));
        if !seen_ids.insert(fid.clone()) {
            duplicate_ids_found += 1;
            warnings.push(format!("duplicate feature id: {fid}"));
        }

        let geom = feat.get("geometry").ok_or_else(|| {
            DfError::new(
                ErrorCode::InvalidInput,
                format!("feature {fid} missing geometry"),
            )
        })?;
        if geom.is_null() {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                format!("feature {fid} has null geometry"),
            ));
        }

        let verts = extract_geometry_vertices(geom)?;
        total_vertices += verts.len();

        if let Some(bbox) = clip_bbox {
            if verts.iter().any(|v| bbox.contains(*v)) {
                features_within_clip += 1;
            } else {
                features_outside_clip += 1;
            }
        }
    }

    Ok(GeoJsonValidationReport {
        feature_count: features.len(),
        total_vertices,
        features_within_clip,
        features_outside_clip,
        duplicate_ids_found,
        warnings,
    })
}
