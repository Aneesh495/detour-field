use std::path::Path;

use df_core::{
    CoordFrame, DfResult, EngineConfig, TravelConstraints, atomic_write_bytes, atomic_write_json,
};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog, build_standard_disclosure_bundle};
use df_search::search_routes;
use df_sim::{
    RegionPack, build_landmark_od_table, export_route_to_gpx_xml, export_routes_to_geojson,
    format_od_table_csv,
};
use df_uncertainty::ScenarioEnsemble;
use df_verify::evaluate_performance_budgets;

pub fn cmd_export_corridor_artifacts(
    pack: &RegionPack,
    origin: u32,
    dest: u32,
    departure_epoch: i64,
    out_dir: &Path,
    config: &EngineConfig,
) -> DfResult<()> {
    let reg = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let rev = OverlayRevision::compile(
        &pack.graph,
        &reg,
        &pack.snapshot_overlays,
        departure_epoch,
        CoordFrame::Wgs84,
        250.0,
        &mut audit,
    )?;
    let ens = ScenarioEnsemble::generate(&pack.graph, &rev, departure_epoch, 32, 42)?;
    let constraints = TravelConstraints {
        departure_epoch,
        desired_arrival_epoch: Some(departure_epoch + 1_100),
        ..Default::default()
    };
    let plan = search_routes(&pack.graph, &rev, &ens, origin, dest, &constraints, config)?;

    let gj = export_routes_to_geojson(&plan.alternatives, config.gps_quantize_meters)?;
    atomic_write_json(&out_dir.join("routes_quantized.geojson"), &gj)?;

    if let Some(best) = plan.alternatives.first() {
        let (gpx_xml, meta) =
            export_route_to_gpx_xml(best, departure_epoch, config.gps_quantize_meters)?;
        atomic_write_bytes(&out_dir.join("primary_route.gpx"), gpx_xml.as_bytes())?;
        atomic_write_json(&out_dir.join("primary_route_meta.json"), &meta)?;
    }

    let od_rows = build_landmark_od_table(pack, departure_epoch, config)?;
    let csv = format_od_table_csv(&od_rows);
    atomic_write_bytes(&out_dir.join("landmark_od_table.csv"), csv.as_bytes())?;

    let disclosure = build_standard_disclosure_bundle()?;
    atomic_write_json(&out_dir.join("data_disclosure.json"), &disclosure)?;

    let perf = evaluate_performance_budgets(pack, config, 500.0)?;
    atomic_write_json(&out_dir.join("performance_budget.json"), &perf)?;

    println!(
        "Exported GeoJSON, GPX, {} OD rows, license disclosure & perf SLO ({:.2}ms)",
        od_rows.len(),
        perf.single_route_query_ms
    );
    Ok(())
}
