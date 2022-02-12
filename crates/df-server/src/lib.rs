pub mod advisor_handler;
pub mod analytics_handler;
pub mod audit_handler;
pub mod calibration_handler;
pub mod handlers;
pub mod isochrone_handler;
pub mod metrics_handler;
pub mod resilience_handler;
pub mod router;
pub mod session_handler;
pub mod state;
pub mod tariff_handler;
pub mod waypoints_handler;

use std::net::SocketAddr;
use std::path::PathBuf;

use df_core::{DfResult, EngineConfig};
use df_sim::RegionPack;

pub use router::build_router;
pub use state::AppState;

/// Starts the HTTP API and Web UI server bound to `127.0.0.1:port`.
pub async fn serve_region_pack(
    pack: RegionPack,
    config: EngineConfig,
    web_dist_dir: Option<PathBuf>,
    port: u16,
) -> DfResult<()> {
    let state = AppState::new(pack, config, web_dist_dir)?;
    let app = build_router(state);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("Detour Field server listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use df_sim::build_seattle_region_pack;

    #[test]
    fn app_state_initializes_with_seattle_pack() {
        let pack = build_seattle_region_pack(None, None, 1_768_488_900).unwrap();
        let st = AppState::new(pack, EngineConfig::default(), None).unwrap();
        let rev = st.compile_overlays_at(1_768_489_500).unwrap();
        assert!(!rev.active_overlays.is_empty());
    }
}
