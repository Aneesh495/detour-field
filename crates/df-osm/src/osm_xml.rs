use std::collections::HashMap;

use df_core::{DfError, DfResult, ErrorCode};
use df_policy::validate_public_incident_text;

use crate::raw::{OsmRawNode, OsmRawRelation, OsmRawWay, OsmRelationMember, ParsedOsmBundle};

/// Lightweight deterministic parser for standard `.osm` XML documents without external XML crates.
/// Extracts `<node>`, `<way>`, and `<relation>` elements while checking tag attributes against policy.
pub fn parse_osm_xml(xml_text: &str) -> DfResult<ParsedOsmBundle> {
    let mut bundle = ParsedOsmBundle::default();
    let mut cur_node: Option<OsmRawNode> = None;
    let mut cur_way: Option<OsmRawWay> = None;
    let mut cur_rel: Option<OsmRawRelation> = None;

    for raw_line in xml_text.lines() {
        let line = raw_line.trim();
        if line.starts_with("<node ") {
            let attrs = parse_xml_attrs(line);
            let id = attrs
                .get("id")
                .and_then(|s| s.parse::<i64>().ok())
                .ok_or_else(|| DfError::new(ErrorCode::InvalidInput, "OSM XML node missing id"))?;
            let lat = attrs
                .get("lat")
                .and_then(|s| s.parse::<f64>().ok())
                .ok_or_else(|| DfError::new(ErrorCode::InvalidInput, "OSM XML node missing lat"))?;
            let lon = attrs
                .get("lon")
                .and_then(|s| s.parse::<f64>().ok())
                .ok_or_else(|| DfError::new(ErrorCode::InvalidInput, "OSM XML node missing lon"))?;
            let node = OsmRawNode {
                id,
                lat,
                lon,
                elevation_m: attrs.get("ele").and_then(|s| s.parse::<f64>().ok()),
                tags: HashMap::new(),
            };
            if line.ends_with("/>") {
                bundle.nodes.push(node);
            } else {
                cur_node = Some(node);
            }
        } else if line.starts_with("</node>") {
            if let Some(n) = cur_node.take() {
                bundle.nodes.push(n);
            }
        } else if line.starts_with("<way ") {
            let attrs = parse_xml_attrs(line);
            let id = attrs
                .get("id")
                .and_then(|s| s.parse::<i64>().ok())
                .ok_or_else(|| DfError::new(ErrorCode::InvalidInput, "OSM XML way missing id"))?;
            let way = OsmRawWay {
                id,
                nodes: Vec::new(),
                tags: HashMap::new(),
            };
            if line.ends_with("/>") {
                if way.nodes.len() >= 2 {
                    bundle.ways.push(way);
                }
            } else {
                cur_way = Some(way);
            }
        } else if line.starts_with("</way>") {
            if let Some(w) = cur_way.take()
                && w.nodes.len() >= 2
            {
                bundle.ways.push(w);
            }
        } else if line.starts_with("<relation ") {
            let attrs = parse_xml_attrs(line);
            let id = attrs
                .get("id")
                .and_then(|s| s.parse::<i64>().ok())
                .ok_or_else(|| {
                    DfError::new(ErrorCode::InvalidInput, "OSM XML relation missing id")
                })?;
            let rel = OsmRawRelation {
                id,
                members: Vec::new(),
                tags: HashMap::new(),
            };
            if line.ends_with("/>") {
                bundle.relations.push(rel);
            } else {
                cur_rel = Some(rel);
            }
        } else if line.starts_with("</relation>") {
            if let Some(r) = cur_rel.take() {
                bundle.relations.push(r);
            }
        } else if line.starts_with("<nd ") {
            let attrs = parse_xml_attrs(line);
            if let Some(ref mut w) = cur_way
                && let Some(r) = attrs.get("ref").and_then(|s| s.parse::<i64>().ok())
            {
                w.nodes.push(r);
            }
        } else if line.starts_with("<member ") {
            let attrs = parse_xml_attrs(line);
            if let Some(ref mut rel) = cur_rel
                && let (Some(t), Some(r)) = (
                    attrs.get("type"),
                    attrs.get("ref").and_then(|s| s.parse::<i64>().ok()),
                )
            {
                rel.members.push(OsmRelationMember {
                    member_type: t.clone(),
                    ref_id: r,
                    role: attrs.get("role").cloned().unwrap_or_default(),
                });
            }
        } else if line.starts_with("<tag ") {
            let attrs = parse_xml_attrs(line);
            if let (Some(k), Some(v)) = (attrs.get("k"), attrs.get("v")) {
                validate_public_incident_text(k, v)?;
                if let Some(ref mut n) = cur_node {
                    n.tags.insert(k.clone(), v.clone());
                } else if let Some(ref mut w) = cur_way {
                    w.tags.insert(k.clone(), v.clone());
                } else if let Some(ref mut r) = cur_rel {
                    r.tags.insert(k.clone(), v.clone());
                }
            }
        }
    }

    Ok(bundle)
}

fn parse_xml_attrs(line: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && !bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let k_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b':')
        {
            i += 1;
        }
        let key = &line[k_start..i];
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i] == b' ' {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let val = &line[v_start..i];
                if !key.is_empty() {
                    map.insert(key.to_string(), val.to_string());
                }
                i += 1;
            }
        }
    }
    map
}
