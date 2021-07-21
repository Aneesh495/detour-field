use serde::{Deserialize, Serialize};

use df_core::{TimeWindow, VehicleClass};

use crate::access::parse_time_window;
use crate::raw::OsmRawRelation;

/// OpenStreetMap restriction classification (`no_*` prohibitions and `only_*` mandates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnRestrictionKind {
    NoLeftTurn,
    NoRightTurn,
    NoUTurn,
    NoStraightOn,
    OnlyLeftTurn,
    OnlyRightTurn,
    OnlyStraightOn,
}

impl TurnRestrictionKind {
    pub fn from_osm_str(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase();
        match norm.as_str() {
            "no_left_turn" => Some(Self::NoLeftTurn),
            "no_right_turn" => Some(Self::NoRightTurn),
            "no_u_turn" => Some(Self::NoUTurn),
            "no_straight_on" => Some(Self::NoStraightOn),
            "only_left_turn" => Some(Self::OnlyLeftTurn),
            "only_right_turn" => Some(Self::OnlyRightTurn),
            "only_straight_on" => Some(Self::OnlyStraightOn),
            _ => None,
        }
    }

    pub fn is_mandatory_only(self) -> bool {
        matches!(
            self,
            Self::OnlyLeftTurn | Self::OnlyRightTurn | Self::OnlyStraightOn
        )
    }
}

/// Parsed OSM turn restriction relation bound to `from` way, `via` node/ways, and `to` way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnRestrictionRule {
    pub relation_id: i64,
    pub kind: TurnRestrictionKind,
    pub from_way_id: i64,
    pub to_way_id: i64,
    pub via_node_id: Option<i64>,
    pub via_way_ids: Vec<i64>,
    pub active_window: Option<TimeWindow>,
    pub except_hov: bool,
    pub except_transit: bool,
    pub description: String,
}

impl TurnRestrictionRule {
    pub fn from_osm_relation(rel: &OsmRawRelation) -> Option<Self> {
        if rel.tags.get("type").map(|s| s.as_str()) != Some("restriction") {
            return None;
        }
        let mut active_window = None;
        let raw_rest = if let Some(r) = rel.tags.get("restriction") {
            r.as_str()
        } else if let Some(cond) = rel.tags.get("restriction:conditional") {
            let (lhs, rhs) = cond.split_once('@')?;
            let clean = rhs.trim().trim_start_matches('(').trim_end_matches(')');
            active_window = parse_time_window(clean);
            lhs.trim()
        } else {
            return None;
        };

        let kind = TurnRestrictionKind::from_osm_str(raw_rest)?;
        let from_way_id = rel
            .members
            .iter()
            .find(|m| m.role == "from" && m.member_type == "way")?
            .ref_id;
        let to_way_id = rel
            .members
            .iter()
            .find(|m| m.role == "to" && m.member_type == "way")?
            .ref_id;
        let via_node_id = rel
            .members
            .iter()
            .find(|m| m.role == "via" && m.member_type == "node")
            .map(|m| m.ref_id);
        let via_way_ids: Vec<i64> = rel
            .members
            .iter()
            .filter(|m| m.role == "via" && m.member_type == "way")
            .map(|m| m.ref_id)
            .collect();

        if via_node_id.is_none() && via_way_ids.is_empty() {
            return None;
        }

        let except = rel
            .tags
            .get("except")
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        Some(Self {
            relation_id: rel.id,
            kind,
            from_way_id,
            to_way_id,
            via_node_id,
            via_way_ids,
            active_window,
            except_hov: except.contains("hov"),
            except_transit: except.contains("bus") || except.contains("psv"),
            description: format!("OSM restriction {} ({raw_rest})", rel.id),
        })
    }

    pub fn applies_to(&self, vehicle_class: VehicleClass, has_hov: bool) -> bool {
        if self.except_hov && has_hov {
            return false;
        }
        if self.except_transit && vehicle_class == VehicleClass::TransitBus {
            return false;
        }
        true
    }
}
