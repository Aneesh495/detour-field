use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, canonical_sha256};

/// Artifact role participating in the causal build & verification lineage DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineageArtifactKind {
    SpatialClip,
    RoadGraph,
    OverlayRevision,
    SearchPlan,
    AcceptanceBundle,
    ReleaseManifest,
}

/// Immutable signed-digest vertex in the provenance DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineageNode {
    pub node_id: String,
    pub kind: LineageArtifactKind,
    pub revision_sha256: String,
    pub created_epoch: EpochSec,
    pub parent_ids: Vec<String>,
    pub source_note: String,
}

/// Summary verifying acyclic causality and digest linkage across the provenance graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineageAuditReport {
    pub valid: bool,
    pub node_count: usize,
    pub root_sha256: String,
    pub acyclic: bool,
    pub missing_parents: Vec<String>,
    pub non_monotonic_epochs: Vec<String>,
}

/// Verifiable lineage DAG binding `SpatialClip -> RoadGraph -> OverlayRevision -> SearchPlan`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProvenanceLineageDag {
    pub nodes: Vec<LineageNode>,
}

impl ProvenanceLineageDag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, node: LineageNode) -> DfResult<()> {
        if node.node_id.trim().is_empty() || node.revision_sha256.len() != 64 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                format!("invalid lineage node metadata for '{}'", node.node_id),
            ));
        }
        if self.nodes.iter().any(|n| n.node_id == node.node_id) {
            return Err(DfError::policy_rejected(
                ErrorCode::InvalidInput,
                format!("duplicate lineage node '{}'", node.node_id),
            ));
        }
        self.nodes.push(node);
        Ok(())
    }

    /// Validates that every parent reference exists, no cycles exist, and timestamps move monotonically forward.
    pub fn audit(&self) -> DfResult<LineageAuditReport> {
        let mut by_id = std::collections::HashMap::new();
        for n in &self.nodes {
            by_id.insert(n.node_id.as_str(), n);
        }

        let mut missing_parents = Vec::new();
        let mut non_monotonic_epochs = Vec::new();

        for node in &self.nodes {
            for pid in &node.parent_ids {
                match by_id.get(pid.as_str()) {
                    None => missing_parents.push(format!("{} -> missing {}", node.node_id, pid)),
                    Some(parent) => {
                        if node.created_epoch < parent.created_epoch {
                            non_monotonic_epochs.push(format!(
                                "{} ({}) predates parent {} ({})",
                                node.node_id,
                                node.created_epoch,
                                parent.node_id,
                                parent.created_epoch
                            ));
                        }
                    }
                }
            }
        }

        // Cycle check via iterative DFS three-color marking.
        let mut visited = HashSet::new();
        let mut active = HashSet::new();
        let mut acyclic = true;

        for node in &self.nodes {
            if !detect_cycle_dfs(node.node_id.as_str(), &by_id, &mut visited, &mut active) {
                acyclic = false;
                break;
            }
        }

        let root_sha256 = canonical_sha256(&self.nodes)?;
        let valid = missing_parents.is_empty() && non_monotonic_epochs.is_empty() && acyclic;

        Ok(LineageAuditReport {
            valid,
            node_count: self.nodes.len(),
            root_sha256,
            acyclic,
            missing_parents,
            non_monotonic_epochs,
        })
    }
}

fn detect_cycle_dfs<'a>(
    id: &'a str,
    by_id: &std::collections::HashMap<&'a str, &'a LineageNode>,
    visited: &mut HashSet<&'a str>,
    active: &mut HashSet<&'a str>,
) -> bool {
    if visited.contains(id) {
        return true;
    }
    if active.contains(id) {
        return false;
    }
    active.insert(id);
    if let Some(node) = by_id.get(id) {
        for p in &node.parent_ids {
            if !detect_cycle_dfs(p.as_str(), by_id, visited, active) {
                return false;
            }
        }
    }
    active.remove(id);
    visited.insert(id);
    true
}
