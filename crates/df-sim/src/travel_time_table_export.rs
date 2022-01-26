use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EngineConfig, EpochSec, TravelConstraints};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::search_routes;
use df_uncertainty::ScenarioEnsemble;

use crate::regional_pack::RegionPack;

/// Structured row in a region-wide time-dependent OD travel-time table export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OdTravelTimeRow {
    pub origin_id: String,
    pub dest_id: String,
    pub departure_epoch: EpochSec,
    pub primary_corridor: String,
    pub distance_km: f64,
    pub p10_min: f64,
    pub p50_min: f64,
    pub p90_min: f64,
    pub cvar_90_min: f64,
    pub toll_usd: f64,
    pub energy_kwh: f64,
}

/// Evaluates pairwise reachability across landmarks inside `pack` at `departure_epoch`
/// and formats deterministic CSV & structured JSON rows for offline planners.
pub fn build_landmark_od_table(
    pack: &RegionPack,
    departure_epoch: EpochSec,
    cfg: &EngineConfig,
) -> DfResult<Vec<OdTravelTimeRow>> {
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
    let ens = ScenarioEnsemble::generate(&pack.graph, &rev, departure_epoch, 24, 33)?;
    let constraints = TravelConstraints {
        departure_epoch,
        desired_arrival_epoch: Some(departure_epoch + 1_500),
        ..Default::default()
    };

    let mut rows = Vec::new();
    for orig in &pack.landmarks {
        for dest in &pack.landmarks {
            if orig.node_id == dest.node_id {
                continue;
            }
            if let Ok(plan) = search_routes(
                &pack.graph,
                &rev,
                &ens,
                orig.node_id,
                dest.node_id,
                &constraints,
                cfg,
            ) && let Some(best) = plan.alternatives.first()
            {
                let corridor = best
                    .road_summary
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" -> ");
                rows.push(OdTravelTimeRow {
                    origin_id: orig.id.clone(),
                    dest_id: dest.id.clone(),
                    departure_epoch,
                    primary_corridor: corridor,
                    distance_km: best.distance_m / 1000.0,
                    p10_min: best.distribution.p10_sec / 60.0,
                    p50_min: best.distribution.p50_sec / 60.0,
                    p90_min: best.distribution.p90_sec / 60.0,
                    cvar_90_min: best.distribution.cvar_90_sec / 60.0,
                    toll_usd: best.total_toll_cents as f64 / 100.0,
                    energy_kwh: best.total_energy_wh / 1000.0,
                });
            }
        }
    }
    Ok(rows)
}

/// Renders an OD table slice to RFC-4180 CSV format.
pub fn format_od_table_csv(rows: &[OdTravelTimeRow]) -> String {
    let mut csv = String::from(
        "origin_id,dest_id,departure_epoch,primary_corridor,distance_km,p10_min,p50_min,p90_min,cvar90_min,toll_usd,energy_kwh\n",
    );
    for r in rows {
        let corr = r.primary_corridor.replace(',', " / ");
        csv.push_str(&format!(
            "{},{},{},{},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.3}\n",
            r.origin_id,
            r.dest_id,
            r.departure_epoch,
            corr,
            r.distance_km,
            r.p10_min,
            r.p50_min,
            r.p90_min,
            r.cvar_90_min,
            r.toll_usd,
            r.energy_kwh
        ));
    }
    csv
}
