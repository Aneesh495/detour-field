use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error::DfResult;

/// Computes lowercase hex SHA-256 over arbitrary bytes.
pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Computes canonical key-sorted JSON SHA-256 digest of a serializable value
/// so digests remain invariant across processes and hash-map seeds.
pub fn canonical_sha256<T: Serialize>(value: &T) -> DfResult<String> {
    crate::canonical_json::canonical_sorted_sha256(value)
}

/// Computes SHA-256 of an existing file on disk.
pub fn sha256_file(path: &Path) -> DfResult<String> {
    let bytes = fs::read(path)?;
    Ok(sha256_bytes(&bytes))
}

/// Atomically writes bytes via a sibling temporary file, fsync, and rename,
/// cleaning up the staging file on error so interrupted writes cannot corrupt state.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> DfResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let pid = std::process::id();
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let tmp_path = path.with_file_name(format!(".{file_name}.{pid}.tmp"));

    let write_res = (|| -> DfResult<()> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if write_res.is_err() && tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}

/// Atomically writes a JSON value with deterministic pretty formatting.
pub fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> DfResult<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    atomic_write_bytes(path, &bytes)
}
