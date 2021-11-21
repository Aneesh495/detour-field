use serde::{Deserialize, Serialize};

use df_core::{EpochSec, LatLon};
use df_osm::RoadGraph;
use df_overlay::OverlayRevision;

use crate::explain::{HysteresisController, detect_off_route, is_route_still_legal};
use crate::state::RouteAlternative;

/// Active turn-by-turn guidance urgency tier based on remaining distance to next maneuver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuidancePromptTier {
    Cruise,
    Prepare500m,
    TurnSoon150m,
    TurnNow50m,
    Arrived,
    OffRouteRecovery,
    HighSpeedSimplified,
}

/// Snapshot emitted on every guidance step update.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuidanceStepSnapshot {
    pub epoch_sec: EpochSec,
    pub tier: GuidancePromptTier,
    pub active_edge_idx: usize,
    pub distance_to_next_turn_m: f64,
    pub primary_instruction: String,
    pub off_route_debounce_count: u8,
    pub current_route_still_legal: bool,
    pub high_speed_hud_active: bool,
}

/// Stateful navigation session managing approach alerts, off-route debouncing, and anti-churn stability.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuidanceSession {
    pub session_id: String,
    pub active_route: RouteAlternative,
    pub current_edge_cursor: usize,
    pub off_route_consecutive_pings: u8,
    pub hysteresis: HysteresisController,
}

impl GuidanceSession {
    pub fn new(
        session_id: impl Into<String>,
        initial_route: RouteAlternative,
        min_gain_sec: f64,
        hold_sec: u64,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            active_route: initial_route,
            current_edge_cursor: 0,
            off_route_consecutive_pings: 0,
            hysteresis: HysteresisController::new(min_gain_sec, hold_sec),
        }
    }

    pub fn update_position(
        &mut self,
        graph: &RoadGraph,
        overlays: &OverlayRevision,
        pos: LatLon,
        speed_mps: f64,
        epoch_sec: EpochSec,
        constraints: &df_core::TravelConstraints,
    ) -> GuidanceStepSnapshot {
        let off = detect_off_route(graph, &self.active_route, pos, 120.0);
        if off.off_route_detected {
            self.off_route_consecutive_pings = self.off_route_consecutive_pings.saturating_add(1);
        } else {
            self.off_route_consecutive_pings = 0;
        }

        // Advance cursor to nearest edge along active route.
        let mut best_idx = self.current_edge_cursor;
        let mut best_d = f64::INFINITY;
        for (idx, &eid) in self
            .active_route
            .edge_ids
            .iter()
            .enumerate()
            .skip(self.current_edge_cursor)
        {
            let edge = &graph.edges[eid as usize];
            let mid = edge.geometry[edge.geometry.len() / 2];
            let d = pos.haversine_meters(mid);
            if d < best_d {
                best_d = d;
                best_idx = idx;
            }
        }
        self.current_edge_cursor = best_idx;

        let cur_eid = self.active_route.edge_ids[self.current_edge_cursor];
        let cur_edge = &graph.edges[cur_eid as usize];
        let end_pt = *cur_edge.geometry.last().unwrap_or(&pos);
        let dist_to_turn = pos.haversine_meters(end_pt);
        let is_last = self.current_edge_cursor + 1 >= self.active_route.edge_ids.len();
        let legal =
            is_route_still_legal(graph, overlays, &self.active_route, epoch_sec, constraints);

        let high_speed_hud_active = speed_mps >= 24.0;
        let tier = if self.off_route_consecutive_pings >= 2 {
            GuidancePromptTier::OffRouteRecovery
        } else if is_last && dist_to_turn <= 45.0 {
            GuidancePromptTier::Arrived
        } else if high_speed_hud_active {
            GuidancePromptTier::HighSpeedSimplified
        } else if dist_to_turn <= 50.0 {
            GuidancePromptTier::TurnNow50m
        } else if dist_to_turn <= 150.0 {
            GuidancePromptTier::TurnSoon150m
        } else if dist_to_turn <= 500.0 {
            GuidancePromptTier::Prepare500m
        } else {
            GuidancePromptTier::Cruise
        };

        let next_name = self
            .active_route
            .edge_ids
            .get(self.current_edge_cursor + 1)
            .map(|&eid| graph.edges[eid as usize].name.as_str())
            .unwrap_or("Destination");
        let primary_instruction = match tier {
            GuidancePromptTier::Arrived => "Arriving at destination".to_string(),
            GuidancePromptTier::OffRouteRecovery => {
                "Off route; recomputing lawful recovery".to_string()
            }
            GuidancePromptTier::HighSpeedSimplified => {
                format!(
                    "Continue on {} ({:.0} m to {next_name})",
                    cur_edge.name, dist_to_turn
                )
            }
            _ => format!(
                "Continue on {}, then {next_name} ({:.0} m)",
                cur_edge.name, dist_to_turn
            ),
        };

        GuidanceStepSnapshot {
            epoch_sec,
            tier,
            active_edge_idx: self.current_edge_cursor,
            distance_to_next_turn_m: dist_to_turn,
            primary_instruction,
            off_route_debounce_count: self.off_route_consecutive_pings,
            current_route_still_legal: legal,
            high_speed_hud_active,
        }
    }
}
