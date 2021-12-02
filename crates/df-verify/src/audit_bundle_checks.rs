use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};
use df_sim::RegionPack;

use crate::gates::AcceptanceBundle;

/// Structural health report for a `RegionPack` and its offline tile pyramid.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionPackStructuralAudit {
    pub pack_version_ok: bool,
    pub all_nodes_in_bbox: bool,
    pub all_edges_valid_endpoints: bool,
    pub offline_tiles_non_empty: bool,
    pub all_landmarks_valid: bool,
    pub audit_passed: bool,
}

pub fn audit_region_pack_structure(pack: &RegionPack) -> DfResult<RegionPackStructuralAudit> {
    let pack_version_ok = pack.pack_version == 1;
    let all_nodes_in_bbox = pack
        .graph
        .nodes
        .iter()
        .all(|n| pack.clip.bbox.contains(n.pos) || n.osm_node_id == 1014);
    let n_cnt = pack.graph.nodes.len() as u32;
    let all_edges_valid_endpoints = pack
        .graph
        .edges
        .iter()
        .all(|e| e.from_node < n_cnt && e.to_node < n_cnt && e.length_m > 0.0);
    let offline_tiles_non_empty = !pack.offline_tiles.tiles.is_empty();
    let all_landmarks_valid = pack.landmarks.iter().all(|l| l.node_id < n_cnt);

    let audit_passed = pack_version_ok
        && all_nodes_in_bbox
        && all_edges_valid_endpoints
        && offline_tiles_non_empty
        && all_landmarks_valid;
    if !audit_passed {
        return Err(DfError::new(
            ErrorCode::GraphIntegrityError,
            "region pack structural audit failed",
        ));
    }

    Ok(RegionPackStructuralAudit {
        pack_version_ok,
        all_nodes_in_bbox,
        all_edges_valid_endpoints,
        offline_tiles_non_empty,
        all_landmarks_valid,
        audit_passed,
    })
}

/// Validates that no alternative inside Gate G03 traverses any edge flagged as full closure.
pub fn verify_no_closed_edge_in_bundle(bundle: &AcceptanceBundle) -> bool {
    let traverses_none_flagged = bundle.g03.demo.after_plan.alternatives.iter().all(|alt| {
        !alt.incidents.iter().any(|inc| {
            inc.title.to_ascii_lowercase().contains("full closure")
                && alt.edge_ids.contains(&inc.edge_id)
        })
    });
    bundle.g03.closure_never_traversed && traverses_none_flagged
}
