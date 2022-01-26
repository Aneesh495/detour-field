pub mod calendar;
pub mod canonical_json;
pub mod config;
pub mod crc32_and_varint;
pub mod digest;
pub mod energy;
pub mod error;
pub mod geo;
pub mod geohash;
pub mod hashing_manifest;
pub mod polyline_ops;
pub mod quantile_sketch;
pub mod route_metrics_matrix;
pub mod scenario_algebra;
pub mod schedule_parser;
pub mod spatial_rtree;
pub mod telemetry;
pub mod time;
pub mod trajectory_stats;
pub mod unit_conversions;
pub mod units;
pub mod vehicle;
pub mod wkt_geometry;

pub use calendar::{HolidayKind, RegionalCalendar, detect_us_holiday};
pub use canonical_json::{
    canonical_json_equivalent, canonical_sorted_sha256, canonicalize_json_value,
    to_canonical_json_bytes,
};
pub use config::{CURRENT_CONFIG_VERSION, DegradedMode, EngineConfig};
pub use crc32_and_varint::{
    crc32_ieee, decode_signed_delta_stream, decode_varint_u64, encode_signed_delta_stream,
    encode_varint_u64, zigzag_decode_i64, zigzag_encode_i64,
};
pub use digest::{
    atomic_write_bytes, atomic_write_json, canonical_sha256, sha256_bytes, sha256_file,
};
pub use energy::{AmbientConditions, SegmentEnergyEstimate, estimate_detailed_segment_energy};
pub use error::{DfError, DfResult, ErrorCode, TypedErrorPayload};
pub use geo::{
    BoundingBox, CoordFrame, LatLon, LocalEnu, SnapResult, TangentProjector, signed_turn_angle_deg,
    snap_to_polyline,
};
pub use geohash::{
    GeohashCell, decode_geohash, encode_geohash, geohash_cover_bbox, geohash_neighbors_3x3,
};
pub use hashing_manifest::{DirectoryManifest, ManifestDriftReport, ManifestFileEntry};
pub use polyline_ops::{
    clip_segment_to_bbox, interpolate_polyline_at_fraction, polyline_length_m,
    simplify_polyline_rdp,
};
pub use quantile_sketch::DdSketch;
pub use route_metrics_matrix::DistanceTimeMatrix;
pub use scenario_algebra::{
    WeightedDistributionSummary, WeightedOutcome, convolve_independent_legs,
    first_order_dominates_lower_cost, normalize_weighted_atoms, reduce_scenarios_kantorovich,
    summarize_weighted_distribution, wasserstein_1_distance, weighted_cvar, weighted_quantile,
};
pub use schedule_parser::{CompiledOpeningHours, DayMask, OpeningHoursClause};
pub use spatial_rtree::{PackedStrRTree, RTreeItem, point_to_bbox_distance_m};
pub use telemetry::{LatencyTracker, ResourceQuotaSnapshot};
pub use time::{DepartureSchedule, EpochSec, LocalClock, TimeWindow, TimeZoneRule, WaitingPolicy};
pub use trajectory_stats::{
    PolylineGeometryMetrics, analyze_polyline_geometry, directed_hausdorff_m,
    discrete_frechet_distance_m, resample_polyline_uniform, symmetric_hausdorff_m,
};
pub use unit_conversions::{
    feet_and_inches_to_meters, kph_to_mps, mph_to_mps, mps_to_mph, parse_clearance_height_m,
    short_tons_to_metric_tonnes, wh_to_gasoline_co2_grams,
};
pub use units::{Cents, GramsCo2, Meters, MetersPerSecond, Seconds, WattHours};
pub use vehicle::{Drivetrain, TravelConstraints, VehicleClass, VehicleProfile};
pub use wkt_geometry::WktGeometry;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_rejects_unsupported_version_and_excess_storage() {
        let mut cfg = EngineConfig::default();
        assert!(cfg.validate().is_ok());

        cfg.config_version = 99;
        let err = cfg.validate().unwrap_err();
        assert_eq!(err.code, ErrorCode::UnsupportedVersion);

        cfg.config_version = CURRENT_CONFIG_VERSION;
        cfg.storage_budget_bytes = 6_000_000_000;
        assert_eq!(cfg.validate().unwrap_err().code, ErrorCode::InvalidConfig);
    }

    #[test]
    fn pacific_dst_transitions_are_exact() {
        // 2026-03-08 09:59:59 UTC = 01:59:59 PST (-8h)
        let before_spring = 1_772_963_999;
        let c1 = TimeZoneRule::UsPacific.to_local(before_spring);
        assert!(!c1.is_dst);
        assert_eq!(c1.hour, 1);
        assert_eq!(c1.minute, 59);

        // 2026-03-08 10:00:00 UTC = 03:00:00 PDT (-7h)
        let after_spring = 1_772_964_000;
        let c2 = TimeZoneRule::UsPacific.to_local(after_spring);
        assert!(c2.is_dst);
        assert_eq!(c2.hour, 3);
        assert_eq!(c2.minute, 0);
    }

    #[test]
    fn coordinate_normalization_and_snap_work() {
        let origin = LatLon::new(47.62, -122.30).unwrap();
        let proj = TangentProjector::new(origin);
        let target = LatLon::new(47.64, -122.25).unwrap();
        let enu = proj.to_enu(target, 15.0);
        let back = proj.to_latlon(enu).unwrap();
        assert!(target.haversine_meters(back) < 0.5);

        let snap = snap_to_polyline(
            &proj,
            LatLon::new(47.63, -122.275).unwrap(),
            &[origin, target],
        )
        .unwrap();
        assert!(snap.distance_m < 100.0);
    }

    #[test]
    fn ferry_schedule_computes_non_fifo_wait() {
        let sched = DepartureSchedule {
            departure_minutes: vec![420, 480, 540], // 07:00, 08:00, 09:00
            weekday_mask: TimeWindow::ALL_DAYS,
            crossing_duration_sec: 1800,
            boarding_cutoff_sec: 300,
        };
        // 2026-01-15 06:56:00 PST (within 5 min cutoff of 07:00, so misses 07:00 -> waits for 08:00)
        // 2026-01-15 14:56:00 UTC = 06:56:00 PST
        let epoch = 1_768_488_960;
        let wait = sched
            .next_departure_wait(TimeZoneRule::UsPacific, epoch, 7200)
            .unwrap();
        assert_eq!(wait, 3840); // 64 minutes until 08:00
    }

    #[test]
    fn holiday_calendar_and_detailed_energy_work() {
        let cal = RegionalCalendar::default();
        // 2026-01-01 18:00 UTC = 10:00 PST New Year's Day
        let ny = 1_767_290_400;
        assert_eq!(
            cal.holiday_at(TimeZoneRule::UsPacific, ny),
            Some(HolidayKind::NewYearsDay)
        );
        assert!(cal.uses_weekend_tariff(TimeZoneRule::UsPacific, ny));
        assert!(!cal.is_school_session_day(TimeZoneRule::UsPacific, ny));

        let ev = VehicleProfile::passenger_ev();
        let uphill = estimate_detailed_segment_energy(
            &ev,
            1000.0,
            20.0,
            6.0,
            0.2,
            AmbientConditions::default(),
        );
        let downhill = estimate_detailed_segment_energy(
            &ev,
            1000.0,
            20.0,
            -6.0,
            0.0,
            AmbientConditions::default(),
        );
        assert!(uphill.total_wh.0 > downhill.total_wh.0);
        assert!(downhill.regen_recovered_wh > 0.0);
    }

    #[test]
    fn polyline_ops_and_manifest_work() {
        let p0 = LatLon::new(47.60, -122.33).unwrap();
        let p1 = LatLon::new(47.605, -122.325).unwrap();
        let p2 = LatLon::new(47.61, -122.32).unwrap();
        let proj = TangentProjector::new(p0);
        let simp = simplify_polyline_rdp(&proj, &[p0, p1, p2], 200.0);
        assert_eq!(simp.len(), 2);
        assert!(interpolate_polyline_at_fraction(&[p0, p2], 0.5).is_some());
        let bbox = BoundingBox::new(47.59, -122.34, 47.62, -122.31).unwrap();
        assert!(clip_segment_to_bbox(p0, p2, bbox).is_some());

        let rtree = PackedStrRTree::build(
            vec![
                RTreeItem::from_point(1, p0).unwrap(),
                RTreeItem::from_point(2, p1).unwrap(),
                RTreeItem::from_point(3, p2).unwrap(),
            ],
            4,
        )
        .unwrap();
        assert_eq!(rtree.nearest_k(p1, 1)[0].0, 2);

        let atoms = vec![
            WeightedOutcome {
                value: 600.0,
                probability: 0.4,
            },
            WeightedOutcome {
                value: 900.0,
                probability: 0.4,
            },
            WeightedOutcome {
                value: 1500.0,
                probability: 0.2,
            },
        ];
        let summary = summarize_weighted_distribution(&atoms).unwrap();
        assert!(summary.cvar_90 >= summary.p90);
        let reduced = reduce_scenarios_kantorovich(&atoms, 2).unwrap();
        assert_eq!(reduced.len(), 2);

        let oh = CompiledOpeningHours::parse("Mo-Fr 06:00-18:00; PH off").unwrap();
        assert!(!oh.is_open_at(
            1_767_290_400,
            TimeZoneRule::UsPacific,
            &RegionalCalendar::default()
        ));

        let gh = encode_geohash(p1, 7).unwrap();
        let dec = decode_geohash(&gh).unwrap();
        assert_eq!(dec.code, gh);
        assert_eq!(geohash_neighbors_3x3(&gh).unwrap().len(), 9);
        assert!(discrete_frechet_distance_m(&[p0, p1, p2], &[p0, p2]).unwrap() >= 0.0);
        assert!(
            analyze_polyline_geometry(&[p0, p1, p2])
                .unwrap()
                .total_length_m
                > 100.0
        );

        let mut sk = DdSketch::new(0.02).unwrap();
        for v in [10.0, 20.0, 40.0, 80.0, 160.0] {
            sk.add(v).unwrap();
        }
        assert!(sk.quantile(0.50).unwrap() >= 35.0);

        let wkt = WktGeometry::parse("LINESTRING(-122.33 47.60, -122.32 47.61)").unwrap();
        assert!(wkt.to_wkt().starts_with("LINESTRING("));
        assert!((parse_clearance_height_m("14'6\"").unwrap() - 4.4196).abs() < 0.01);

        let mat = DistanceTimeMatrix::from_points(&[p0, p1, p2], 15.0, 1.25).unwrap();
        let best_order = mat.optimize_stop_order().unwrap();
        assert_eq!(best_order, vec![0, 1, 2]);

        let raw_deltas = vec![(12, -4), (0, 128), (-255, 7)];
        let enc = encode_signed_delta_stream(&raw_deltas);
        assert_eq!(decode_signed_delta_stream(&enc).unwrap(), raw_deltas);
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
        let v1 = serde_json::json!({"b": 2, "a": 1});
        let v2 = serde_json::json!({"a": 1, "b": 2});
        assert!(canonical_json_equivalent(&v1, &v2).unwrap());
    }
}
