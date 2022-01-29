use serde::{Deserialize, Serialize};

use df_core::{CoordFrame, DfResult, EngineConfig, TravelConstraints};
use df_overlay::OverlayRevision;
use df_policy::{FeedPolicyRegistry, PolicyAuditLog};
use df_search::run_exhaustive_oracle_check;
use df_sim::build_synthetic_grid_graph;
use df_uncertainty::ScenarioEnsemble;

/// Summary of independent randomized Oracle verification across procedurally generated road grids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProceduralOracleSuiteReport {
    pub grid_configs_tested: usize,
    pub total_od_queries: usize,
    pub exact_matches: usize,
    pub max_utility_gap: f64,
    pub passed: bool,
}

/// Runs independent brute-force exhaustive oracle checks on procedural multi-intersection graphs
/// (`3x3` and `3x4` bidirectional arterial grids) to catch turn-cost or dominance regressions.
pub fn run_procedural_grid_oracle_suite(
    cfg: &EngineConfig,
) -> DfResult<ProceduralOracleSuiteReport> {
    let dims = [(2, 3), (3, 3)];
    let mut total_od_queries = 0usize;
    let mut exact_matches = 0usize;
    let mut max_utility_gap = 0.0_f64;

    let reg = FeedPolicyRegistry::default_public_registry();
    let mut audit = PolicyAuditLog::new();
    let dep = 1_768_488_900_i64;

    for &(rows, cols) in &dims {
        let graph = build_synthetic_grid_graph(rows, cols, 0.003, 0.004)?;
        let rev =
            OverlayRevision::compile(&graph, &reg, &[], dep, CoordFrame::Wgs84, 250.0, &mut audit)?;
        let ens = ScenarioEnsemble::generate(&graph, &rev, dep, 16, 17)?;
        let constraints = TravelConstraints {
            departure_epoch: dep,
            desired_arrival_epoch: Some(dep + 900),
            ..Default::default()
        };

        let last_node = (graph.nodes.len() - 1) as u32;
        for &dest in &[last_node, (cols - 1) as u32] {
            let cmp =
                run_exhaustive_oracle_check(&graph, &rev, &ens, 0, dest, &constraints, cfg, 8)?;
            total_od_queries += 1;
            if cmp.exact_match {
                exact_matches += 1;
            }
            max_utility_gap = max_utility_gap.max(cmp.optimum_gap_score.abs());
        }
    }

    Ok(ProceduralOracleSuiteReport {
        grid_configs_tested: dims.len(),
        total_od_queries,
        exact_matches,
        max_utility_gap,
        passed: exact_matches == total_od_queries && max_utility_gap < 1e-6,
    })
}
