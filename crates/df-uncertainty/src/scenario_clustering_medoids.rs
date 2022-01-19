use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};

/// Representative scenario medoid paired with empirical cluster probability weight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioMedoid {
    pub medoid_index: usize,
    pub original_scenario_idx: usize,
    pub cluster_weight: f64,
    pub max_edge_multiplier: f64,
    pub multipliers: Vec<f64>,
}

/// Summary of PAM k-medoids scenario reduction error vs original unweighted scenario pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MedoidReductionReport {
    pub original_scenarios: usize,
    pub target_k: usize,
    pub mean_quantization_l2: f64,
    pub max_multiplier_preserved: f64,
    pub medoids: Vec<ScenarioMedoid>,
}

fn l2_distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| (x - y) * (x - y))
        .sum::<f64>()
        .sqrt()
}

/// Reduces an `S x E` scenario multiplier matrix into `target_k` weighted representative scenarios
/// via Partitioning Around Medoids (PAM), explicitly seeding the worst-case tail scenario to preserve
/// extreme disruption fidelity.
pub fn reduce_scenarios_k_medoids(
    scenarios: &[Vec<f64>],
    target_k: usize,
) -> DfResult<MedoidReductionReport> {
    let s = scenarios.len();
    if s == 0 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "cannot run k-medoids scenario reduction on empty matrix",
        ));
    }
    let dim = scenarios[0].len();
    if dim == 0 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "scenario dimension must be >= 1",
        ));
    }
    for row in scenarios {
        if row.len() != dim {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "inconsistent scenario length in k-medoids reduction",
            ));
        }
    }

    let k = target_k.clamp(1, s);
    // Greedy furthest-first seeding starting from worst-case L2 norm scenario so tail spikes aren't lost.
    let mut medoid_indices = Vec::with_capacity(k);
    let worst_idx = scenarios
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            let na: f64 = a.iter().map(|v| v * v).sum();
            let nb: f64 = b.iter().map(|v| v * v).sum();
            na.total_cmp(&nb)
        })
        .map(|(i, _)| i)
        .unwrap_or(0);
    medoid_indices.push(worst_idx);

    while medoid_indices.len() < k {
        let mut best_cand = 0usize;
        let mut best_min_d = -1.0_f64;
        for (i, row) in scenarios.iter().enumerate() {
            if medoid_indices.contains(&i) {
                continue;
            }
            let min_d = medoid_indices
                .iter()
                .map(|&m| l2_distance(row, &scenarios[m]))
                .fold(f64::INFINITY, f64::min);
            if min_d > best_min_d {
                best_min_d = min_d;
                best_cand = i;
            }
        }
        medoid_indices.push(best_cand);
    }

    // Refine medoids iteratively via assign + update-in-cluster passes.
    let mut assignments = vec![0usize; s];
    for _pass in 0..8 {
        let mut changed = false;
        for (i, row) in scenarios.iter().enumerate() {
            let mut best_m = 0usize;
            let mut best_d = f64::INFINITY;
            for (m_pos, &m_idx) in medoid_indices.iter().enumerate() {
                let d = l2_distance(row, &scenarios[m_idx]);
                if d < best_d {
                    best_d = d;
                    best_m = m_pos;
                }
            }
            if assignments[i] != best_m {
                assignments[i] = best_m;
                changed = true;
            }
        }

        // Skip swapping index 0 (extreme tail anchor preserved intentionally).
        for (m_pos, med_slot) in medoid_indices.iter_mut().enumerate().skip(1) {
            let members: Vec<usize> = assignments
                .iter()
                .enumerate()
                .filter_map(|(idx, &grp)| if grp == m_pos { Some(idx) } else { None })
                .collect();
            if members.is_empty() {
                continue;
            }
            let mut best_member = *med_slot;
            let mut best_sum = f64::INFINITY;
            for &cand in &members {
                let sum_d: f64 = members
                    .iter()
                    .map(|&other| l2_distance(&scenarios[cand], &scenarios[other]))
                    .sum();
                if sum_d < best_sum {
                    best_sum = sum_d;
                    best_member = cand;
                }
            }
            *med_slot = best_member;
        }
        if !changed {
            break;
        }
    }

    let mut counts = vec![0usize; k];
    let mut quant_err = 0.0;
    for (i, &grp) in assignments.iter().enumerate() {
        counts[grp] += 1;
        quant_err += l2_distance(&scenarios[i], &scenarios[medoid_indices[grp]]);
    }

    let mut max_multiplier_preserved = 0.0_f64;
    let medoids: Vec<ScenarioMedoid> = medoid_indices
        .into_iter()
        .enumerate()
        .map(|(m_pos, orig_idx)| {
            let mults = scenarios[orig_idx].clone();
            let max_m = mults.iter().copied().fold(0.0_f64, f64::max);
            max_multiplier_preserved = max_multiplier_preserved.max(max_m);
            ScenarioMedoid {
                medoid_index: m_pos,
                original_scenario_idx: orig_idx,
                cluster_weight: counts[m_pos] as f64 / s as f64,
                max_edge_multiplier: max_m,
                multipliers: mults,
            }
        })
        .collect();

    Ok(MedoidReductionReport {
        original_scenarios: s,
        target_k: k,
        mean_quantization_l2: quant_err / s as f64,
        max_multiplier_preserved,
        medoids,
    })
}
