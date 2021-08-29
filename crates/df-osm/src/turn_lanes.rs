use serde::{Deserialize, Serialize};

/// Parsed directional intent of a single road lane from OSM `turn:lanes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaneDirection {
    Left,
    SlightLeft,
    Through,
    SlightRight,
    Right,
    Reverse,
    MergeLeft,
    MergeRight,
    Any,
}

impl LaneDirection {
    pub fn parse_token(tok: &str) -> Self {
        match tok.trim().to_ascii_lowercase().as_str() {
            "left" => Self::Left,
            "slight_left" | "sharp_left" => Self::SlightLeft,
            "through" => Self::Through,
            "slight_right" | "sharp_right" => Self::SlightRight,
            "right" => Self::Right,
            "reverse" => Self::Reverse,
            "merge_to_left" => Self::MergeLeft,
            "merge_to_right" => Self::MergeRight,
            _ => Self::Any,
        }
    }
}

/// Lane connectivity summary parsed from `turn:lanes` and `hov:lanes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneConnectivityProfile {
    pub lane_count: usize,
    pub lane_directions: Vec<Vec<LaneDirection>>,
    pub hov_designated_lanes: Vec<bool>,
}

impl LaneConnectivityProfile {
    pub fn from_osm_tags(
        turn_lanes: Option<&str>,
        hov_lanes: Option<&str>,
        lanes_fallback: u8,
    ) -> Self {
        let mut lane_directions = Vec::new();
        if let Some(raw) = turn_lanes {
            for lane_spec in raw.split('|') {
                let dirs = lane_spec
                    .split(';')
                    .filter(|s| !s.trim().is_empty())
                    .map(LaneDirection::parse_token)
                    .collect::<Vec<_>>();
                lane_directions.push(if dirs.is_empty() {
                    vec![LaneDirection::Any]
                } else {
                    dirs
                });
            }
        }
        let mut hov_designated_lanes = Vec::new();
        if let Some(hov_raw) = hov_lanes {
            for cell in hov_raw.split('|') {
                let low = cell.trim().to_ascii_lowercase();
                hov_designated_lanes.push(low == "designated" || low == "yes");
            }
        }
        let lane_count = lane_directions
            .len()
            .max(hov_designated_lanes.len())
            .max(lanes_fallback as usize);
        Self {
            lane_count,
            lane_directions,
            hov_designated_lanes,
        }
    }

    /// Estimates additional lane-change / weave delay penalty in seconds when turning at `angle_deg`.
    pub fn weave_penalty_sec(&self, angle_deg: f64, has_hov: bool) -> f64 {
        if self.lane_count <= 1 {
            return 0.0;
        }
        let want_left = angle_deg < -30.0;
        let want_right = angle_deg > 30.0;
        let mut matching_lanes = 0usize;
        for (idx, dirs) in self.lane_directions.iter().enumerate() {
            let is_hov_only = self.hov_designated_lanes.get(idx).copied().unwrap_or(false);
            if is_hov_only && !has_hov {
                continue;
            }
            let ok = dirs.iter().any(|d| match d {
                LaneDirection::Left | LaneDirection::SlightLeft => want_left,
                LaneDirection::Right | LaneDirection::SlightRight => want_right,
                LaneDirection::Through => !want_left && !want_right,
                LaneDirection::Any => true,
                _ => false,
            });
            if ok {
                matching_lanes += 1;
            }
        }
        if matching_lanes == 0 && !self.lane_directions.is_empty() {
            // Forced late merge across lanes.
            4.5
        } else if matching_lanes == 1 && self.lane_count >= 3 {
            2.0
        } else {
            0.0
        }
    }
}
