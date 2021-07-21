use serde::{Deserialize, Serialize};

use df_core::{BoundingBox, DfResult, LatLon, TangentProjector, canonical_sha256};

use crate::raw::{OsmRawNode, OsmRawRelation, OsmRawWay, ParsedOsmBundle};

/// Separate immutable spatial clip boundary + attribution metadata.
/// Strictly decoupled from compiled graph topology and overlay revisions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialClip {
    pub clip_id: String,
    pub region_name: String,
    pub attribution: String,
    pub license: String,
    pub source_snapshot_date: String,
    pub bbox: BoundingBox,
    pub origin: LatLon,
    pub nodes: Vec<OsmRawNode>,
    pub ways: Vec<OsmRawWay>,
    pub relations: Vec<OsmRawRelation>,
    pub clip_sha256: String,
}

impl SpatialClip {
    pub fn build(
        clip_id: impl Into<String>,
        region_name: impl Into<String>,
        source_snapshot_date: impl Into<String>,
        bbox: BoundingBox,
        bundle: ParsedOsmBundle,
    ) -> DfResult<Self> {
        let origin = bbox.center();
        let mut clip = Self {
            clip_id: clip_id.into(),
            region_name: region_name.into(),
            attribution: "Map data copyright OpenStreetMap contributors".to_string(),
            license: "ODbL-1.0".to_string(),
            source_snapshot_date: source_snapshot_date.into(),
            bbox,
            origin,
            nodes: bundle.nodes,
            ways: bundle.ways,
            relations: bundle.relations,
            clip_sha256: String::new(),
        };
        clip.clip_sha256 = clip.compute_digest()?;
        Ok(clip)
    }

    pub fn projector(&self) -> TangentProjector {
        TangentProjector::new(self.origin)
    }

    pub fn compute_digest(&self) -> DfResult<String> {
        #[derive(Serialize)]
        struct Preimage<'a> {
            clip_id: &'a str,
            region_name: &'a str,
            attribution: &'a str,
            license: &'a str,
            source_snapshot_date: &'a str,
            bbox: &'a BoundingBox,
            nodes: &'a [OsmRawNode],
            ways: &'a [OsmRawWay],
            relations: &'a [OsmRawRelation],
        }
        canonical_sha256(&Preimage {
            clip_id: &self.clip_id,
            region_name: &self.region_name,
            attribution: &self.attribution,
            license: &self.license,
            source_snapshot_date: &self.source_snapshot_date,
            bbox: &self.bbox,
            nodes: &self.nodes,
            ways: &self.ways,
            relations: &self.relations,
        })
    }
}
