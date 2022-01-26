use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Number, Value};

use crate::digest::sha256_bytes;
use crate::error::{DfError, DfResult, ErrorCode};

/// Recursively sorts JSON object keys lexicographically and normalizes finite floats
/// so cross-language SHA-256 digests match deterministically.
pub fn canonicalize_json_value(val: &Value) -> DfResult<Value> {
    match val {
        Value::Null | Value::Bool(_) | Value::String(_) => Ok(val.clone()),
        Value::Number(num) => {
            if let Some(i) = num.as_i64() {
                Ok(Value::Number(Number::from(i)))
            } else if let Some(u) = num.as_u64() {
                Ok(Value::Number(Number::from(u)))
            } else if let Some(f) = num.as_f64() {
                if !f.is_finite() {
                    return Err(DfError::new(
                        ErrorCode::SerializationFailure,
                        "cannot canonicalize non-finite JSON float",
                    ));
                }
                let rounded = if f.abs() < 1e-12 { 0.0 } else { f };
                Number::from_f64(rounded).map(Value::Number).ok_or_else(|| {
                    DfError::new(ErrorCode::SerializationFailure, "float encode error")
                })
            } else {
                Ok(val.clone())
            }
        }
        Value::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                out.push(canonicalize_json_value(item)?);
            }
            Ok(Value::Array(out))
        }
        Value::Object(map) => {
            let mut sorted = BTreeMap::new();
            for (k, v) in map {
                sorted.insert(k.clone(), canonicalize_json_value(v)?);
            }
            let mut ordered = Map::new();
            for (k, v) in sorted {
                ordered.insert(k, v);
            }
            Ok(Value::Object(ordered))
        }
    }
}

/// Serializes any `Serialize` value into compact deterministic JSON bytes with sorted keys.
pub fn to_canonical_json_bytes<T: Serialize>(value: &T) -> DfResult<Vec<u8>> {
    let raw = serde_json::to_value(value).map_err(|e| {
        DfError::new(
            ErrorCode::SerializationFailure,
            format!("canonical conversion error: {e}"),
        )
    })?;
    let canon = canonicalize_json_value(&raw)?;
    serde_json::to_vec(&canon).map_err(|e| {
        DfError::new(
            ErrorCode::SerializationFailure,
            format!("canonical serialization error: {e}"),
        )
    })
}

/// Computes canonical SHA-256 over key-sorted JSON encoding of `value`.
pub fn canonical_sorted_sha256<T: Serialize>(value: &T) -> DfResult<String> {
    let bytes = to_canonical_json_bytes(value)?;
    Ok(sha256_bytes(&bytes))
}

/// Verifies whether two distinct JSON payloads represent identical canonical semantic state.
pub fn canonical_json_equivalent(a: &Value, b: &Value) -> DfResult<bool> {
    let ba = serde_json::to_vec(&canonicalize_json_value(a)?)?;
    let bb = serde_json::to_vec(&canonicalize_json_value(b)?)?;
    Ok(ba == bb)
}
