use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};
use df_policy::reject_arbitrary_enforcement_json;

/// Raw OSM node from Overpass JSON or fixture snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OsmRawNode {
    pub id: i64,
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub elevation_m: Option<f64>,
    #[serde(default)]
    pub tags: HashMap<String, String>,
}

/// Raw OSM way from Overpass JSON or fixture snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OsmRawWay {
    pub id: i64,
    pub nodes: Vec<i64>,
    #[serde(default)]
    pub tags: HashMap<String, String>,
}

/// Member role inside an OSM relation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsmRelationMember {
    #[serde(rename = "type")]
    pub member_type: String,
    #[serde(rename = "ref")]
    pub ref_id: i64,
    pub role: String,
}

/// Raw OSM relation (primarily turn restrictions and route/ferry relations).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OsmRawRelation {
    pub id: i64,
    #[serde(default)]
    pub members: Vec<OsmRelationMember>,
    #[serde(default)]
    pub tags: HashMap<String, String>,
}

/// Raw Overpass API JSON document.
#[derive(Debug, Clone, Deserialize)]
struct OverpassDocument {
    #[serde(default)]
    elements: Vec<serde_json::Value>,
}

/// Parsed OSM raw element collections after anti-enforcement screening.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedOsmBundle {
    pub nodes: Vec<OsmRawNode>,
    pub ways: Vec<OsmRawWay>,
    pub relations: Vec<OsmRawRelation>,
}

impl ParsedOsmBundle {
    /// Parses Overpass JSON bytes while rejecting any forbidden enforcement/tracking attributes.
    pub fn from_overpass_json(bytes: &[u8]) -> DfResult<Self> {
        let doc: OverpassDocument = serde_json::from_slice(bytes)?;
        let mut bundle = Self::default();
        for elem in doc.elements {
            reject_arbitrary_enforcement_json(&elem, "osm_overpass_element")?;
            let kind = elem
                .get("type")
                .and_then(|v| v.as_str())
                .ok_or_else(|| DfError::new(ErrorCode::InvalidInput, "OSM element missing type"))?;
            match kind {
                "node" => {
                    let node: OsmRawNode = serde_json::from_value(elem)?;
                    bundle.nodes.push(node);
                }
                "way" => {
                    let way: OsmRawWay = serde_json::from_value(elem)?;
                    if way.nodes.len() >= 2 {
                        bundle.ways.push(way);
                    }
                }
                "relation" => {
                    let rel: OsmRawRelation = serde_json::from_value(elem)?;
                    bundle.relations.push(rel);
                }
                _ => {}
            }
        }
        Ok(bundle)
    }
}
