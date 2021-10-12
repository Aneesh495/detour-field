use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::digest::{atomic_write_json, sha256_file};
use crate::error::{DfError, DfResult, ErrorCode};

/// Single file entry inside a verified directory manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFileEntry {
    pub relative_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// Deterministic SHA-256 manifest covering a directory tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryManifest {
    pub manifest_version: u32,
    pub root_label: String,
    pub total_bytes: u64,
    pub files: Vec<ManifestFileEntry>,
}

/// Drift report comparing an expected manifest against actual disk contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestDriftReport {
    pub matches: bool,
    pub missing_files: Vec<String>,
    pub unexpected_files: Vec<String>,
    pub hash_mismatches: Vec<String>,
}

impl DirectoryManifest {
    /// Walks `root` deterministically and hashes every regular file.
    pub fn build(root: &Path, root_label: impl Into<String>) -> DfResult<Self> {
        if !root.exists() || !root.is_dir() {
            return Err(DfError::invalid_input(format!(
                "manifest root '{}' does not exist or is not a directory",
                root.display()
            )));
        }
        let mut rel_paths = Vec::new();
        collect_files_sorted(root, root, &mut rel_paths)?;
        rel_paths.sort();

        let mut files = Vec::with_capacity(rel_paths.len());
        let mut total_bytes = 0u64;
        for rel in rel_paths {
            let full = root.join(&rel);
            let meta = fs::metadata(&full)?;
            let sz = meta.len();
            total_bytes = total_bytes.saturating_add(sz);
            let sha = sha256_file(&full)?;
            files.push(ManifestFileEntry {
                relative_path: rel,
                size_bytes: sz,
                sha256: sha,
            });
        }

        Ok(Self {
            manifest_version: 1,
            root_label: root_label.into(),
            total_bytes,
            files,
        })
    }

    pub fn save_json(&self, path: &Path) -> DfResult<()> {
        atomic_write_json(path, self)
    }

    /// Compares this expected manifest against actual files present under `root`.
    pub fn verify_against_dir(&self, root: &Path) -> DfResult<ManifestDriftReport> {
        let actual = Self::build(root, &self.root_label)?;
        let expected_map: BTreeMap<&str, &ManifestFileEntry> = self
            .files
            .iter()
            .map(|f| (f.relative_path.as_str(), f))
            .collect();
        let actual_map: BTreeMap<&str, &ManifestFileEntry> = actual
            .files
            .iter()
            .map(|f| (f.relative_path.as_str(), f))
            .collect();

        let mut missing_files = Vec::new();
        let mut unexpected_files = Vec::new();
        let mut hash_mismatches = Vec::new();

        for (rel, exp) in &expected_map {
            match actual_map.get(rel) {
                None => missing_files.push((*rel).to_string()),
                Some(act) => {
                    if act.sha256 != exp.sha256 || act.size_bytes != exp.size_bytes {
                        hash_mismatches.push(format!(
                            "{rel}: expected {} ({}B), got {} ({}B)",
                            exp.sha256, exp.size_bytes, act.sha256, act.size_bytes
                        ));
                    }
                }
            }
        }

        for rel in actual_map.keys() {
            if !expected_map.contains_key(rel) {
                unexpected_files.push((*rel).to_string());
            }
        }

        let matches =
            missing_files.is_empty() && unexpected_files.is_empty() && hash_mismatches.is_empty();
        Ok(ManifestDriftReport {
            matches,
            missing_files,
            unexpected_files,
            hash_mismatches,
        })
    }

    pub fn require_clean_match(&self, root: &Path) -> DfResult<()> {
        let drift = self.verify_against_dir(root)?;
        if !drift.matches {
            return Err(DfError::new(
                ErrorCode::VerificationFailed,
                format!(
                    "manifest drift detected: missing={}, unexpected={}, mismatches={}",
                    drift.missing_files.len(),
                    drift.unexpected_files.len(),
                    drift.hash_mismatches.len()
                ),
            ));
        }
        Ok(())
    }
}

fn collect_files_sorted(base: &Path, dir: &Path, out: &mut Vec<String>) -> DfResult<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|res| res.ok().map(|e| e.path()))
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            collect_files_sorted(base, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(base)
                .map_err(|e| DfError::io(e.to_string()))?;
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            out.push(rel_str);
        }
    }
    Ok(())
}
