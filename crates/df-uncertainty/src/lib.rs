pub mod baseline;
pub mod bootstrap_ci;
pub mod brier_and_roc;
pub mod calibration;
pub mod conformal_intervals;
pub mod copula;
pub mod correlation;
pub mod covariance_shrinkage;
pub mod ensemble;
pub mod extreme_value;
pub mod metrics;
pub mod moment_matching;
pub mod regime_markov;
pub mod reliability_diagram;
pub mod scenario_clustering_medoids;
pub mod sensitivity;
pub mod spatiotemporal_ar1;
pub mod spillback;
pub mod variance_decomposition;

pub use baseline::point_estimate_edge_sec;
pub use bootstrap_ci::{BootstrapInterval, bootstrap_mean_ci, bootstrap_paired_diff_ci};
pub use brier_and_roc::{BrierAndRocReport, evaluate_brier_and_roc};
pub use calibration::{CalibrationSummary, crps_empirical, evaluate_calibration};
pub use conformal_intervals::{
    ConformalArrivalInterval, ConformalQuantileCalibrator, calibrate_cqr_intervals,
};
pub use copula::{PairwiseCorrelationStats, measure_pairwise_correlation, sample_student_t_copula};
pub use correlation::{cholesky_lower, normal_from_uniform, spatial_correlation_matrix};
pub use covariance_shrinkage::{
    ShrunkCovarianceResult, covariance_to_correlation, ledoit_wolf_shrinkage,
    sample_covariance_matrix,
};
pub use ensemble::ScenarioEnsemble;
pub use extreme_value::{GeneralizedParetoFit, TailReturnProfile, analyze_extreme_delay_tail};
pub use metrics::{ArrivalDistribution, pinball_loss};
pub use moment_matching::{ShiftedLogNormalFit, sample_first_three_moments};
pub use regime_markov::{RegimeMarkovChain, TrafficRegime};
pub use reliability_diagram::{
    EnsembleReliabilityReport, ReliabilityBin, evaluate_reliability_and_pit,
};
pub use scenario_clustering_medoids::{
    MedoidReductionReport, ScenarioMedoid, reduce_scenarios_k_medoids,
};
pub use sensitivity::{EdgeVarianceContribution, attribute_route_variance};
pub use spatiotemporal_ar1::{SpatiotemporalCongestionField, simulate_spatiotemporal_ar1_field};
pub use spillback::compute_upstream_spillback;
pub use variance_decomposition::{
    RouteVarianceDecomposition, analyze_route_variance_decomposition,
};

#[cfg(test)]
mod tests {
    use super::*;
    use df_core::{BoundingBox, CoordFrame, LatLon, TimeZoneRule};
    use df_osm::{ParsedOsmBundle, RoadGraph, SpatialClip};
    use df_policy::{FeedPolicyRegistry, PolicyAuditLog};

    #[test]
    fn spatial_correlation_and_ensemble_preserve_positive_correlation() {
        let p1 = LatLon::new(47.640, -122.300).unwrap();
        let p2 = LatLon::new(47.641, -122.299).unwrap();
        let p3 = LatLon::new(47.550, -122.200).unwrap();
        let cov = spatial_correlation_matrix(&[p1, p2, p3], 2000.0, 0.85);
        assert!(cov[0][1] > cov[0][2]);
        let chol = cholesky_lower(&cov).unwrap();
        assert_eq!(chol.len(), 3);

        let overpass = br#"{
          "elements": [
            {"type": "node", "id": 1, "lat": 47.640, "lon": -122.300},
            {"type": "node", "id": 2, "lat": 47.640, "lon": -122.280},
            {"type": "node", "id": 3, "lat": 47.640, "lon": -122.260},
            {"type": "way", "id": 10, "nodes": [1, 2], "tags": {"highway": "motorway", "name": "SR 520 W"}},
            {"type": "way", "id": 11, "nodes": [2, 3], "tags": {"highway": "motorway", "name": "SR 520 E"}}
          ]
        }"#;
        let bundle = ParsedOsmBundle::from_overpass_json(overpass).unwrap();
        let bbox = BoundingBox::new(47.60, -122.35, 47.68, -122.20).unwrap();
        let clip = SpatialClip::build("c", "test", "2026-12-29", bbox, bundle).unwrap();
        let graph = RoadGraph::compile(&clip, TimeZoneRule::UsPacific, vec![], vec![]).unwrap();
        let mut audit = PolicyAuditLog::new();
        let rev = df_overlay::OverlayRevision::compile(
            &graph,
            &FeedPolicyRegistry::default_public_registry(),
            &[],
            1_768_492_800,
            CoordFrame::Wgs84,
            100.0,
            &mut audit,
        )
        .unwrap();
        let ens = ScenarioEnsemble::generate(&graph, &rev, 1_768_492_800, 64, 42).unwrap();
        let samples_0: Vec<f64> = (0..64).map(|s| ens.edge_duration_sec(0, 60.0, s)).collect();
        let dist = ArrivalDistribution::from_samples(&samples_0, Some(75.0));
        assert!(dist.p90_sec >= dist.p50_sec);
        assert!(dist.cvar_90_sec >= dist.p90_sec);

        let samples_1: Vec<f64> = (0..64).map(|s| ens.edge_duration_sec(1, 60.0, s)).collect();
        let pair_corr = measure_pairwise_correlation(&samples_0, &samples_1);
        assert!(pair_corr.pearson_r > 0.35);

        let t_samples = sample_student_t_copula(&cov, 5.0, 32, 99).unwrap();
        assert_eq!(t_samples.len(), 32);

        let cal = evaluate_calibration(&[(samples_0.clone(), dist.p50_sec)]);
        assert_eq!(cal.observations, 1);
        assert!(cal.mean_crps_sec >= 0.0);

        let attrib = attribute_route_variance(&graph, &ens, &[0, 1]);
        assert_eq!(attrib.len(), 2);
        let _spill = compute_upstream_spillback(&graph, &rev, 2);

        let chain = RegimeMarkovChain::peak_corridor_default();
        let path = chain.simulate_path(TrafficRegime::FreeFlow, 12, 7);
        assert_eq!(path.len(), 12);

        let ci = bootstrap_mean_ci(&samples_0, 200, 13);
        assert!(ci.ci_low_95 <= ci.point_estimate && ci.point_estimate <= ci.ci_high_95);

        let (m, s, sk) = sample_first_three_moments(&samples_0);
        let fit = ShiftedLogNormalFit::fit_moments(m, s, sk);
        assert!(fit.quantile_for_z(1.2816) > m);

        let brier =
            evaluate_brier_and_roc(&[(0.1, false), (0.85, true), (0.2, false), (0.9, true)]);
        assert!(brier.roc_auc > 0.8);

        let gpd_samples: Vec<f64> = (0..40).map(|i| 400.0 + (i as f64) * 12.0).collect();
        let tail = analyze_extreme_delay_tail(&gpd_samples).unwrap();
        assert!(tail.expected_shortfall_p99 >= tail.return_p99);

        let matrix_obs: Vec<Vec<f64>> = (0..16)
            .map(|k| vec![samples_0[k], samples_1[k], samples_0[k] + 5.0])
            .collect();
        let shrunk = ledoit_wolf_shrinkage(&matrix_obs).unwrap();
        assert_eq!(shrunk.covariance.len(), 3);
        let corr = covariance_to_correlation(&shrunk.covariance).unwrap();
        assert!((corr[0][0] - 1.0).abs() < 1e-6);

        let rel = evaluate_reliability_and_pit(
            &[(0.1, false), (0.2, false), (0.8, true), (0.9, true)],
            &[0.12, 0.38, 0.62, 0.88],
            4,
        )
        .unwrap();
        assert!(rel.ece_expected_calibration_error < 0.35);

        let field =
            simulate_spatiotemporal_ar1_field(&[p1, p2, p3], 8, 0.75, 2500.0, 0.15, 11).unwrap();
        assert_eq!(field.delay_factors.len(), 8);

        let mats: Vec<Vec<f64>> = (0..12)
            .map(|i| vec![1.0 + i as f64 * 0.05, 1.2 + (i % 3) as f64 * 0.1])
            .collect();
        let red = reduce_scenarios_k_medoids(&mats, 3).unwrap();
        assert_eq!(red.medoids.len(), 3);

        let triples: Vec<(f64, f64, f64)> = (0..12)
            .map(|i| (500.0, 620.0, 520.0 + i as f64 * 12.0))
            .collect();
        let conf = calibrate_cqr_intervals(&triples, 0.1).unwrap();
        assert!(conf.empirical_calibration_coverage >= 0.89);

        let vdec = analyze_route_variance_decomposition(&graph, &ens, &[0, 1]).unwrap();
        assert!(vdec.total_empirical_variance_sec2 >= 0.0);
    }
}
