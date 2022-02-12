use std::sync::Arc;

use axum::{
    Router,
    routing::{get, post},
};
use tower_http::{cors::CorsLayer, services::ServeDir};

use crate::advisor_handler::post_advise_departure;
use crate::analytics_handler::{
    get_compliance_attestation, post_ctm_sim, post_junction_audit, post_od_table,
    post_route_diversity,
};
use crate::audit_handler::get_audit_and_privacy;
use crate::calibration_handler::{post_calibration, post_storm_sim};
use crate::handlers::{
    get_alternation_demo, get_health, get_region, get_tile, post_gps_ping, post_ingest_feed,
    post_offroute, post_privacy_purge, post_replay, post_route, post_whatif_sweep,
};
use crate::isochrone_handler::{
    get_graph_diagnostics, post_elasticity, post_energy_reserve, post_isochrone, post_multiday_eval,
};
use crate::metrics_handler::{
    get_corridor_los, get_routing_benchmark, post_recovery_staging, post_toll_budget_sweep,
};
use crate::resilience_handler::{
    post_accessibility_audit, post_explain_factors, post_export_geojson, post_resilience_matrix,
};
use crate::session_handler::{
    get_brier_diagnostics, get_presets, post_guidance_step, post_overlay_diff, post_svg_snapshot,
};
use crate::state::AppState;
use crate::tariff_handler::post_tariff_calculate;
use crate::waypoints_handler::{post_sensitivity, post_waypoints};

/// Builds the Axum router serving both the JSON API and optional static Web UI bundle.
pub fn build_router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        .route("/api/v1/health", get(get_health))
        .route("/api/v1/region", get(get_region))
        .route("/api/v1/route", post(post_route))
        .route("/api/v1/waypoints", post(post_waypoints))
        .route("/api/v1/sensitivity", post(post_sensitivity))
        .route("/api/v1/isochrone", post(post_isochrone))
        .route("/api/v1/elasticity", post(post_elasticity))
        .route("/api/v1/graph/diagnostics", get(get_graph_diagnostics))
        .route("/api/v1/energy/reserve", post(post_energy_reserve))
        .route("/api/v1/multiday", post(post_multiday_eval))
        .route("/api/v1/whatif", post(post_whatif_sweep))
        .route("/api/v1/calibration", post(post_calibration))
        .route("/api/v1/storms/simulate", post(post_storm_sim))
        .route("/api/v1/tariffs/calculate", post(post_tariff_calculate))
        .route("/api/v1/audit", get(get_audit_and_privacy))
        .route("/api/v1/demo/alternation", get(get_alternation_demo))
        .route("/api/v1/replay", post(post_replay))
        .route("/api/v1/overlays/ingest", post(post_ingest_feed))
        .route("/api/v1/offroute", post(post_offroute))
        .route("/api/v1/tiles/{z}/{x}/{y}", get(get_tile))
        .route("/api/v1/privacy/gps", post(post_gps_ping))
        .route("/api/v1/privacy/purge", post(post_privacy_purge))
        .route("/api/v1/presets", get(get_presets))
        .route("/api/v1/guidance/step", post(post_guidance_step))
        .route("/api/v1/map/snapshot.svg", post(post_svg_snapshot))
        .route("/api/v1/overlays/diff", post(post_overlay_diff))
        .route("/api/v1/diagnostics/brier", get(get_brier_diagnostics))
        .route("/api/v1/resilience/matrix", post(post_resilience_matrix))
        .route(
            "/api/v1/accessibility/audit",
            post(post_accessibility_audit),
        )
        .route("/api/v1/explain/factors", post(post_explain_factors))
        .route("/api/v1/export/geojson", post(post_export_geojson))
        .route("/api/v1/corridors/los", get(get_corridor_los))
        .route("/api/v1/toll/budget-sweep", post(post_toll_budget_sweep))
        .route("/api/v1/diagnostics/benchmark", get(get_routing_benchmark))
        .route("/api/v1/recovery/staging", post(post_recovery_staging))
        .route("/api/v1/od-table", post(post_od_table))
        .route("/api/v1/sim/ctm", post(post_ctm_sim))
        .route("/api/v1/graph/junctions", post(post_junction_audit))
        .route("/api/v1/route/diversity", post(post_route_diversity))
        .route("/api/v1/audit/attestation", get(get_compliance_attestation))
        .route("/api/v1/advise/departure", post(post_advise_departure))
        .with_state(state.clone());

    let app = if let Some(ref dist_dir) = state.web_dist_dir
        && dist_dir.exists()
    {
        api.fallback_service(ServeDir::new(dist_dir))
    } else {
        api
    };

    app.layer(CorsLayer::permissive())
}
