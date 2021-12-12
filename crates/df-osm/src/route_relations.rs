use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::raw::{OsmRawRelation, ParsedOsmBundle};

/// Normalized route shield classification parsed from OSM `type=route` relations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteNetworkKind {
    Interstate,
    UsHighway,
    StateRoute,
    CountyOrLocal,
    FerryRoute,
    BicycleCorridor,
}

/// Cardinal highway travel orientation encoded on directional `route=road` relations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardinalDirection {
    North,
    South,
    East,
    West,
    Bidirectional,
}

impl CardinalDirection {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "n" | "north" | "northbound" | "nb" => Self::North,
            "s" | "south" | "southbound" | "sb" => Self::South,
            "e" | "east" | "eastbound" | "eb" => Self::East,
            "w" | "west" | "westbound" | "wb" => Self::West,
            _ => Self::Bidirectional,
        }
    }
}

/// Compiled highway / ferry shield relation anchored onto constituent OSM way IDs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteRelationProfile {
    pub relation_id: i64,
    pub network_kind: RouteNetworkKind,
    pub ref_code: String,
    pub display_name: String,
    pub direction: CardinalDirection,
    pub way_ids: Vec<i64>,
    pub has_hov_express_lanes: bool,
    pub is_tolled_corridor: bool,
}

/// Way-to-shield lookup index built from OSM relations.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RouteShieldIndex {
    pub profiles: Vec<RouteRelationProfile>,
    pub way_to_shields: HashMap<i64, Vec<String>>,
}

impl RouteShieldIndex {
    pub fn shields_for_way(&self, way_id: i64) -> &[String] {
        self.way_to_shields
            .get(&way_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

fn classify_network(tags: &HashMap<String, String>) -> Option<RouteNetworkKind> {
    let rtype = tags.get("type").map(String::as_str)?;
    if rtype != "route" {
        return None;
    }
    let route = tags.get("route").map(String::as_str).unwrap_or("");
    let network = tags
        .get("network")
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_default();

    match route {
        "ferry" => Some(RouteNetworkKind::FerryRoute),
        "bicycle" | "mtb" => Some(RouteNetworkKind::BicycleCorridor),
        "road" | "highway" => {
            if network.contains("US:I") {
                Some(RouteNetworkKind::Interstate)
            } else if network.contains("US:US") {
                Some(RouteNetworkKind::UsHighway)
            } else if network.contains("US:WA") || network.starts_with("US:") {
                Some(RouteNetworkKind::StateRoute)
            } else {
                Some(RouteNetworkKind::CountyOrLocal)
            }
        }
        _ => None,
    }
}

fn format_shield_label(kind: RouteNetworkKind, ref_code: &str, name: &str) -> String {
    let r = ref_code.trim();
    if r.is_empty() {
        return if name.is_empty() {
            "Unnamed Route".to_string()
        } else {
            name.to_string()
        };
    }
    match kind {
        RouteNetworkKind::Interstate => {
            if r.to_ascii_uppercase().starts_with('I') {
                r.to_string()
            } else {
                format!("I-{r}")
            }
        }
        RouteNetworkKind::UsHighway => {
            if r.to_ascii_uppercase().starts_with("US") {
                r.to_string()
            } else {
                format!("US {r}")
            }
        }
        RouteNetworkKind::StateRoute => {
            if r.to_ascii_uppercase().starts_with("SR") {
                r.to_string()
            } else {
                format!("SR {r}")
            }
        }
        _ => r.to_string(),
    }
}

fn parse_single_relation(rel: &OsmRawRelation) -> Option<RouteRelationProfile> {
    let kind = classify_network(&rel.tags)?;
    let ref_code = rel.tags.get("ref").cloned().unwrap_or_default();
    let name = rel.tags.get("name").cloned().unwrap_or_default();
    let dir_raw = rel
        .tags
        .get("direction")
        .map(String::as_str)
        .unwrap_or("bidirectional");
    let direction = CardinalDirection::parse(dir_raw);

    let way_ids: Vec<i64> = rel
        .members
        .iter()
        .filter(|m| m.member_type == "way")
        .map(|m| m.ref_id)
        .collect();

    if way_ids.is_empty() {
        return None;
    }

    let way_set: HashMap<i64, usize> = HashMap::with_capacity(way_ids.len());
    let _ = way_set;

    let display_name = if !name.is_empty() {
        name.clone()
    } else {
        format_shield_label(kind, &ref_code, &name)
    };
    let lower_desc = format!(
        "{} {} {}",
        name.to_ascii_lowercase(),
        ref_code.to_ascii_lowercase(),
        rel.tags
            .get("description")
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default()
    );
    let has_hov_express_lanes = lower_desc.contains("express")
        || lower_desc.contains("hov")
        || rel.tags.contains_key("hov");
    let is_tolled_corridor = rel.tags.get("toll").is_some_and(|v| v == "yes")
        || ref_code == "520"
        || ref_code == "SR 520"
        || lower_desc.contains("520")
        || lower_desc.contains("toll");

    Some(RouteRelationProfile {
        relation_id: rel.id,
        network_kind: kind,
        ref_code,
        display_name,
        direction,
        way_ids,
        has_hov_express_lanes,
        is_tolled_corridor,
    })
}

/// Extracts all structured road/ferry/bike route relations from an OSM bundle.
pub fn build_route_shield_index(bundle: &ParsedOsmBundle) -> RouteShieldIndex {
    let mut index = RouteShieldIndex::default();
    let mut way_lookup: HashMap<i64, Vec<String>> = HashMap::new();

    for rel in &bundle.relations {
        if let Some(profile) = parse_single_relation(rel) {
            let label = format_shield_label(
                profile.network_kind,
                &profile.ref_code,
                &profile.display_name,
            );
            for &wid in &profile.way_ids {
                let entry = way_lookup.entry(wid).or_default();
                if !entry.contains(&label) {
                    entry.push(label.clone());
                }
            }
            index.profiles.push(profile);
        }
    }
    index.way_to_shields = way_lookup;
    index
}
