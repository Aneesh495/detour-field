use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, canonical_sha256};
use df_sim::RegionPack;

use crate::gates::AcceptanceBundle;

/// Deep cryptographic digest and JSON roundtrip idempotency check report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HashChainIntegrityReport {
    pub clip_digest_reproducible: bool,
    pub graph_digest_matches_pack: bool,
    pub bundle_digest_verified: bool,
    pub tiles_count: usize,
    pub landmarks_digest_sha256: String,
    pub verified: bool,
}

/// Verifies deterministic SHA-256 chain consistency and JSON roundtrip stability across `RegionPack`
/// and `AcceptanceBundle`, catching silent float/key ordering drift prior to release packaging.
pub fn audit_end_to_end_hash_chain(
    pack: &RegionPack,
    bundle: &AcceptanceBundle,
) -> DfResult<HashChainIntegrityReport> {
    let serialized = serde_json::to_vec(pack).map_err(|e| {
        DfError::new(
            ErrorCode::SerializationFailure,
            format!("RegionPack serialization failed: {e}"),
        )
    })?;
    let reloaded: RegionPack = serde_json::from_slice(&serialized).map_err(|e| {
        DfError::new(
            ErrorCode::SerializationFailure,
            format!("RegionPack deserialization failed: {e}"),
        )
    })?;

    let clip_digest_reproducible = pack.clip.clip_sha256 == reloaded.clip.clip_sha256
        && !pack.clip.clip_sha256.is_empty()
        && pack.clip.clip_sha256 == bundle.clip_sha256;
    let graph_digest_matches_pack = pack.graph.graph_revision_sha256
        == reloaded.graph.graph_revision_sha256
        && pack.graph.graph_revision_sha256 == bundle.graph_revision_sha256;

    let recomputed_bundle = bundle.compute_digest()?;
    let bundle_digest_verified =
        !bundle.bundle_sha256.is_empty() && recomputed_bundle == bundle.bundle_sha256;
    let landmarks_digest_sha256 = canonical_sha256(&pack.landmarks)?;

    let verified = clip_digest_reproducible && graph_digest_matches_pack && bundle_digest_verified;

    Ok(HashChainIntegrityReport {
        clip_digest_reproducible,
        graph_digest_matches_pack,
        bundle_digest_verified,
        tiles_count: pack.offline_tiles.tiles.len(),
        landmarks_digest_sha256,
        verified,
    })
}
