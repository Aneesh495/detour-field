use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EngineConfig, EpochSec, TravelConstraints};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::search_routes;
use df_uncertainty::ScenarioEnsemble;

use crate::regional_pack::RegionPack;

/// Single slot summary inside a multi-day longitudinal evaluation sweep.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiDaySlotResult {
    pub day_label: String,
    pub departure_epoch: EpochSec,
    pub local_hhmm: String,
    pub chosen_route_id: String,
    pub corridor: String,
    pub p50_sec: f64,
    pub p90_sec: f64,
    pub toll_cents: u32,
    pub missed_arrival_prob: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiDaySweepReport {
    pub slots: Vec<MultiDaySlotResult>,
    pub distinct_routes_chosen: usize,
    pub mean_p90_sec: f64,
    pub mean_toll_cents: f64,
}

/// Evaluates route selection across a 7-day longitudinal schedule (weekdays, weekends,
/// and daylight-saving transition boundaries) using identical `known_at` policies.
pub fn run_multi_day_longitudinal_eval(
    pack: &RegionPack,
    origin_node: u32,
    dest_node: u32,
    start_epoch: EpochSec,
    days: usize,
    config: &EngineConfig,
) -> DfResult<MultiDaySweepReport> {
    let registry = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let mut slots = Vec::new();
    let mut route_ids = Vec::new();

    for day_idx in 0..days.clamp(1, 14) {
        // Evaluate morning peak (07:30) and midday (12:30) each day.
        for (slot_label, offset_sec) in [("AM-Peak", 0i64), ("Midday", 5 * 3600)] {
            let dep = start_epoch + (day_idx as i64) * 86_400 + offset_sec;
            let rev = OverlayRevision::compile(
                &pack.graph,
                &registry,
                &pack.snapshot_overlays,
                dep,
                CoordFrame::Wgs84,
                250.0,
                &mut audit,
            )?;
            let ens = ScenarioEnsemble::generate(&pack.graph, &rev, dep, 24, 300 + day_idx as u64)?;
            let c = TravelConstraints {
                departure_epoch: dep,
                desired_arrival_epoch: Some(dep + 1100),
                toll_weight: 0.35,
                risk_weight: 1.8,
                ..Default::default()
            };
            if let Ok(plan) =
                search_routes(&pack.graph, &rev, &ens, origin_node, dest_node, &c, config)
            {
                let best = &plan.alternatives[0];
                let local = pack.graph.timezone.to_local(dep);
                let corridor = best
                    .road_summary
                    .iter()
                    .find(|r| r.contains("520") || r.contains("90"))
                    .cloned()
                    .unwrap_or_else(|| best.road_summary.join(" -> "));
                if !route_ids.contains(&best.route_id) {
                    route_ids.push(best.route_id.clone());
                }
                slots.push(MultiDaySlotResult {
                    day_label: format!("Day{}-{slot_label}", day_idx + 1),
                    departure_epoch: dep,
                    local_hhmm: format!("{:02}:{:02}", local.hour, local.minute),
                    chosen_route_id: best.route_id.clone(),
                    corridor,
                    p50_sec: best.distribution.p50_sec,
                    p90_sec: best.distribution.p90_sec,
                    toll_cents: best.total_toll_cents,
                    missed_arrival_prob: best.distribution.missed_arrival_prob,
                });
            }
        }
    }

    let n = slots.len().max(1) as f64;
    let mean_p90_sec = slots.iter().map(|s| s.p90_sec).sum::<f64>() / n;
    let mean_toll_cents = slots.iter().map(|s| s.toll_cents as f64).sum::<f64>() / n;

    Ok(MultiDaySweepReport {
        slots,
        distinct_routes_chosen: route_ids.len(),
        mean_p90_sec,
        mean_toll_cents,
    })
}
