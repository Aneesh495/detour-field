pub mod adversarial;
pub mod regional_pack;
pub mod replay;
pub mod tiles;

pub use adversarial::{BoundaryAlternationDemo, run_boundary_alternation_demo};
pub use regional_pack::{
    EMBEDDED_SEATTLE_CORRIDOR_OSM, EMBEDDED_SEATTLE_WZDX, RegionPack, RegionalLandmark,
    build_seattle_region_pack,
};
pub use replay::{CausalReplayReport, ReplayTick, run_causal_trip_replay};
pub use tiles::{
    NavCue, NavCueBundle, OfflineTilePyramid, OfflineTileRoad, OfflineVectorTile, build_nav_cues,
    latlon_to_tile,
};

#[cfg(test)]
mod tests {
    use super::*;
    use df_core::{EngineConfig, LatLon, TravelConstraints};
    use df_policy::PolicyAuditLog;

    #[test]
    fn regional_pack_runs_boundary_alternation_and_causal_replay() {
        // 2026-01-15 06:55 PST = 14:55 UTC = 1_768_488_900
        let pack = build_seattle_region_pack(None, None, 1_768_488_900).unwrap();
        let origin = pack
            .landmarks
            .iter()
            .find(|l| l.id == "downtown-seattle")
            .unwrap()
            .node_id;
        let dest = pack
            .landmarks
            .iter()
            .find(|l| l.id == "bellevue-dt")
            .unwrap()
            .node_id;
        let cfg = EngineConfig::default();

        let demo = run_boundary_alternation_demo(
            &pack.graph,
            origin,
            dest,
            LatLon::new(47.6410, -122.2560).unwrap(),
            LatLon::new(47.5865, -122.2385).unwrap(),
            &cfg,
        )
        .unwrap();

        assert_ne!(demo.before_chosen_route_id, demo.after_chosen_route_id);
        assert!(demo.before_corridor.iter().any(|r| r.contains("SR 520")));
        assert!(demo.after_corridor.iter().any(|r| r.contains("I-90")));
        assert!(demo.closure_never_traversed);
        assert_eq!(
            demo.blocked_all_crossings_error_code.as_deref(),
            Some("NoLegalRoute")
        );

        let mut audit = PolicyAuditLog::new();
        let constraints = TravelConstraints {
            departure_epoch: 1_768_489_500,
            desired_arrival_epoch: Some(1_768_489_500 + 1800),
            ..Default::default()
        };
        let replay = run_causal_trip_replay(
            "seattle-test-trip",
            &pack.graph,
            &pack.snapshot_overlays,
            origin,
            dest,
            &constraints,
            &cfg,
            0,
            &mut audit,
        )
        .unwrap();
        assert!(!replay.ticks.is_empty());
        assert!(replay.realized_duration_sec > 0.0);
    }
}
