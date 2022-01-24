use serde::{Deserialize, Serialize};

use df_core::{
    CoordFrame, DfError, DfResult, EngineConfig, EpochSec, ErrorCode, TravelConstraints,
};
use df_overlay::{OverlayKind, OverlayRevision, RawOverlayInput, TrafficEffect};
use df_policy::{
    FeedPolicyRegistry, FeedSourceMetadata, LawfulFeedKind, PermittedLicense, PolicyAuditLog,
};
use df_search::search_routes;
use df_uncertainty::ScenarioEnsemble;

use crate::regional_pack::RegionPack;

/// Single seasonal / multi-disruption evaluation point combining weather, work zones, and tolls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeasonalDisturbanceRow {
    pub episode_label: String,
    pub departure_epoch: EpochSec,
    pub rain_multiplier: f64,
    pub chosen_corridor: String,
    pub p50_sec: f64,
    pub p90_sec: f64,
    pub toll_cents: u32,
    pub alternative_count: usize,
}

/// Summary report evaluating policy adaptation across seasonal multi-hazard cohorts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeasonalDisturbanceBatchReport {
    pub episodes_evaluated: usize,
    pub distinct_corridors_used: usize,
    pub mean_p90_sec: f64,
    pub max_p90_sec: f64,
    pub rows: Vec<SeasonalDisturbanceRow>,
}

/// Evaluates how routing adapts cleanly across paired seasonal stress episodes
/// (clear winter off-peak, heavy Puget rain + work-zone, spring DST transition, summer shoulder peak).
pub fn run_seasonal_disturbance_cohort(
    pack: &RegionPack,
    origin_node: u32,
    dest_node: u32,
    cfg: &EngineConfig,
) -> DfResult<SeasonalDisturbanceBatchReport> {
    if origin_node as usize >= pack.graph.nodes.len()
        || dest_node as usize >= pack.graph.nodes.len()
    {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "seasonal cohort node index out of bounds",
        ));
    }

    let cases = [
        (
            "Winter Off-Peak 06:30 PST",
            1_768_487_400_i64,
            false,
            1.0_f64,
        ),
        (
            "Winter Peak + WZDx 07:10 PST",
            1_768_489_800_i64,
            true,
            0.88_f64,
        ),
        (
            "Spring DST Shift 07:05 PDT",
            1_773_065_100_i64,
            true,
            0.92_f64,
        ),
        (
            "Autumn Heavy Rain + Peak",
            1_761_055_500_i64,
            true,
            0.82_f64,
        ),
    ];

    let reg = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let mut rows = Vec::with_capacity(cases.len());
    let mut corridors = std::collections::HashSet::new();

    for &(label, dep_epoch, add_storm_wzdx, rain_mult) in &cases {
        let mut overlays: Vec<RawOverlayInput> = pack
            .snapshot_overlays
            .iter()
            .map(|o| {
                let mut cloned = o.clone();
                let dur = (cloned.valid_until_epoch - cloned.start_epoch).max(1800);
                cloned.start_epoch = dep_epoch - 900;
                cloned.known_at_epoch = dep_epoch - 600;
                cloned.valid_until_epoch = dep_epoch + dur;
                cloned.source.authoritative_epoch = dep_epoch - 600;
                cloned.source.known_at_epoch = dep_epoch - 600;
                cloned.source.valid_until_epoch = dep_epoch + 14_400;
                cloned
            })
            .collect();

        if add_storm_wzdx
            && let Some(edge_520) = pack.graph.edges.iter().find(|e| e.name.contains("520"))
        {
            overlays.push(RawOverlayInput {
                event_id: format!("season-{dep_epoch}"),
                kind: OverlayKind::FloodHazard,
                title: "Wet deck advisory & lane bottleneck".to_string(),
                description: "Correlated heavy rain slowdown".to_string(),
                road_names: vec![edge_520.name.clone()],
                direction_hint: None,
                coords: edge_520.geometry.clone(),
                start_epoch: dep_epoch - 600,
                valid_until_epoch: dep_epoch + 7200,
                known_at_epoch: dep_epoch - 600,
                confidence: 0.92,
                effect: TrafficEffect::slowdown(rain_mult, 140.0, 55.0),
                source: FeedSourceMetadata {
                    source_id: "wsdot-seasonal".to_string(),
                    publisher: "WSDOT".to_string(),
                    kind: LawfulFeedKind::HazardWeatherAdvisory,
                    license: PermittedLicense::Cc0_1_0,
                    authoritative_epoch: dep_epoch - 600,
                    known_at_epoch: dep_epoch - 600,
                    valid_until_epoch: dep_epoch + 14_400,
                    max_allowed_age_sec: 14_400,
                    payload_sha256: "c".repeat(64),
                    independently_supplied: true,
                },
            });
        }

        let rev = OverlayRevision::compile(
            &pack.graph,
            &reg,
            &overlays,
            dep_epoch,
            CoordFrame::Wgs84,
            250.0,
            &mut audit,
        )?;
        let ens = ScenarioEnsemble::generate(&pack.graph, &rev, dep_epoch, 32, 77)?;
        let constraints = TravelConstraints {
            departure_epoch: dep_epoch,
            desired_arrival_epoch: Some(dep_epoch + 1_200),
            ..Default::default()
        };
        let plan = search_routes(
            &pack.graph,
            &rev,
            &ens,
            origin_node,
            dest_node,
            &constraints,
            cfg,
        )?;
        let best = &plan.alternatives[0];
        let corr = best
            .road_summary
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(" -> ");
        corridors.insert(corr.clone());

        rows.push(SeasonalDisturbanceRow {
            episode_label: label.to_string(),
            departure_epoch: dep_epoch,
            rain_multiplier: rain_mult,
            chosen_corridor: corr,
            p50_sec: best.distribution.p50_sec,
            p90_sec: best.distribution.p90_sec,
            toll_cents: best.total_toll_cents,
            alternative_count: plan.alternatives.len(),
        });
    }

    let mean_p90_sec = rows.iter().map(|r| r.p90_sec).sum::<f64>() / rows.len() as f64;
    let max_p90_sec = rows.iter().map(|r| r.p90_sec).fold(0.0_f64, f64::max);

    Ok(SeasonalDisturbanceBatchReport {
        episodes_evaluated: rows.len(),
        distinct_corridors_used: corridors.len(),
        mean_p90_sec,
        max_p90_sec,
        rows,
    })
}
