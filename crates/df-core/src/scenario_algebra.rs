use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};

/// Weighted discrete outcome atom representing a single scenario realization.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeightedOutcome {
    pub value: f64,
    pub probability: f64,
}

/// Summary statistics over a weighted scenario distribution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeightedDistributionSummary {
    pub mean: f64,
    pub variance: f64,
    pub std_dev: f64,
    pub p10: f64,
    pub p50: f64,
    pub p90: f64,
    pub cvar_90: f64,
    pub wasserstein_spread: f64,
}

/// Normalizes positive scenario probabilities so their sum equals 1.0.
pub fn normalize_weighted_atoms(mut atoms: Vec<WeightedOutcome>) -> DfResult<Vec<WeightedOutcome>> {
    if atoms.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "scenario distribution cannot be empty",
        ));
    }
    let mut sum = 0.0;
    for a in &atoms {
        if !a.value.is_finite() || !a.probability.is_finite() || a.probability < 0.0 {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "scenario atom contains non-finite value or negative probability",
            ));
        }
        sum += a.probability;
    }
    if sum <= 0.0 {
        let eq = 1.0 / atoms.len() as f64;
        for a in &mut atoms {
            a.probability = eq;
        }
    } else if sum.is_infinite() {
        // Finite nonnegative weights can overflow when added. Scale by the
        // largest weight before summing to preserve the relative mass.
        let scale = atoms.iter().map(|a| a.probability).fold(0.0, f64::max);
        let scaled_sum: f64 = atoms.iter().map(|a| a.probability / scale).sum();
        for a in &mut atoms {
            a.probability = (a.probability / scale) / scaled_sum;
        }
    } else {
        for a in &mut atoms {
            a.probability /= sum;
        }
    }
    atoms.sort_by(|a, b| a.value.total_cmp(&b.value));
    Ok(atoms)
}

/// Computes an empirical quantile `q in [0, 1]` from sorted normalized weighted atoms.
pub fn weighted_quantile(sorted_atoms: &[WeightedOutcome], q: f64) -> DfResult<f64> {
    if sorted_atoms.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "cannot compute quantile on empty slice",
        ));
    }
    let q_clamped = q.clamp(0.0, 1.0);
    let mut cum = 0.0;
    for a in sorted_atoms {
        cum += a.probability;
        if cum + 1e-12 >= q_clamped {
            return Ok(a.value);
        }
    }
    Ok(sorted_atoms[sorted_atoms.len() - 1].value)
}

/// Computes exact upper-tail Conditional Value at Risk (CVaR_alpha) on sorted normalized atoms.
pub fn weighted_cvar(sorted_atoms: &[WeightedOutcome], alpha: f64) -> DfResult<f64> {
    if sorted_atoms.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "cannot compute CVaR on empty slice",
        ));
    }
    let a_clamped = alpha.clamp(0.0, 0.999);
    let tail_mass = 1.0 - a_clamped;
    let var = weighted_quantile(sorted_atoms, a_clamped)?;
    let mut excess_sum = 0.0;
    for atom in sorted_atoms {
        if atom.value > var {
            excess_sum += atom.probability * (atom.value - var);
        }
    }
    Ok(var + excess_sum / tail_mass.max(1e-6))
}

/// Computes full weighted summary metrics from unordered outcome atoms.
pub fn summarize_weighted_distribution(
    raw_atoms: &[WeightedOutcome],
) -> DfResult<WeightedDistributionSummary> {
    let atoms = normalize_weighted_atoms(raw_atoms.to_vec())?;
    let mean: f64 = atoms.iter().map(|a| a.value * a.probability).sum();
    let variance: f64 = atoms
        .iter()
        .map(|a| a.probability * (a.value - mean).powi(2))
        .sum();
    let p10 = weighted_quantile(&atoms, 0.10)?;
    let p50 = weighted_quantile(&atoms, 0.50)?;
    let p90 = weighted_quantile(&atoms, 0.90)?;
    let cvar_90 = weighted_cvar(&atoms, 0.90)?;
    let wasserstein_spread: f64 = atoms
        .iter()
        .map(|a| a.probability * (a.value - p50).abs())
        .sum();

    Ok(WeightedDistributionSummary {
        mean,
        variance: variance.max(0.0),
        std_dev: variance.max(0.0).sqrt(),
        p10,
        p50,
        p90,
        cvar_90,
        wasserstein_spread,
    })
}

/// Evaluates discrete 1-Wasserstein distance `W_1(P, Q)` between two weighted distributions.
pub fn wasserstein_1_distance(
    a_raw: &[WeightedOutcome],
    b_raw: &[WeightedOutcome],
) -> DfResult<f64> {
    let a = normalize_weighted_atoms(a_raw.to_vec())?;
    let b = normalize_weighted_atoms(b_raw.to_vec())?;

    let mut i = 0usize;
    let mut j = 0usize;
    let mut rem_a = a[0].probability;
    let mut rem_b = b[0].probability;
    let mut cost = 0.0;

    while i < a.len() && j < b.len() {
        let moved = rem_a.min(rem_b);
        cost += moved * (a[i].value - b[j].value).abs();
        rem_a -= moved;
        rem_b -= moved;
        if rem_a <= 1e-12 {
            i += 1;
            if i < a.len() {
                rem_a = a[i].probability;
            }
        }
        if rem_b <= 1e-12 {
            j += 1;
            if j < b.len() {
                rem_b = b[j].probability;
            }
        }
    }
    Ok(cost)
}

/// Fast greedy Kantorovich scenario reduction: reduces an empirical scenario set down to
/// `target_k` representative atoms while minimizing Wasserstein-1 approximation error.
pub fn reduce_scenarios_kantorovich(
    raw_atoms: &[WeightedOutcome],
    target_k: usize,
) -> DfResult<Vec<WeightedOutcome>> {
    let mut atoms = normalize_weighted_atoms(raw_atoms.to_vec())?;
    let k = target_k.max(1);
    while atoms.len() > k {
        // Pick adjacent pair whose merge produces minimal W1 transport displacement.
        let mut best_idx = 0usize;
        let mut best_cost = f64::INFINITY;
        for idx in 0..(atoms.len() - 1) {
            let gap = (atoms[idx + 1].value - atoms[idx].value).abs();
            let p_sum = atoms[idx].probability + atoms[idx + 1].probability;
            let barycenter = if p_sum > 0.0 {
                (atoms[idx].value * atoms[idx].probability
                    + atoms[idx + 1].value * atoms[idx + 1].probability)
                    / p_sum
            } else {
                0.5 * (atoms[idx].value + atoms[idx + 1].value)
            };
            let merge_err = atoms[idx].probability * (atoms[idx].value - barycenter).abs()
                + atoms[idx + 1].probability * (atoms[idx + 1].value - barycenter).abs();
            let score = merge_err + 1e-12 * gap;
            if score < best_cost {
                best_cost = score;
                best_idx = idx;
            }
        }
        let left = atoms[best_idx];
        let right = atoms[best_idx + 1];
        let p_sum = left.probability + right.probability;
        let merged_val = if p_sum > 0.0 {
            (left.value * left.probability + right.value * right.probability) / p_sum
        } else {
            0.5 * (left.value + right.value)
        };
        atoms[best_idx] = WeightedOutcome {
            value: merged_val,
            probability: p_sum,
        };
        atoms.remove(best_idx + 1);
    }
    Ok(atoms)
}

/// Checks if lower-cost distribution `a` First-Order Stochastically Dominates `b`
/// (i.e. `CDF_A(x) >= CDF_B(x)` for all `x`, meaning `A` is always at least as fast as `B`).
pub fn first_order_dominates_lower_cost(
    a_raw: &[WeightedOutcome],
    b_raw: &[WeightedOutcome],
    tol: f64,
) -> DfResult<bool> {
    let a = normalize_weighted_atoms(a_raw.to_vec())?;
    let b = normalize_weighted_atoms(b_raw.to_vec())?;
    let mut xs: Vec<f64> = a.iter().chain(b.iter()).map(|x| x.value).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();

    for x in xs {
        let cdf_a: f64 = a
            .iter()
            .filter(|m| m.value <= x)
            .map(|m| m.probability)
            .sum();
        let cdf_b: f64 = b
            .iter()
            .filter(|m| m.value <= x)
            .map(|m| m.probability)
            .sum();
        if cdf_a + tol < cdf_b {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Exact discrete convolution of two independent non-negative leg time distributions
/// quantized onto `bin_sec` buckets to cap combinatorial state growth.
pub fn convolve_independent_legs(
    leg_a: &[WeightedOutcome],
    leg_b: &[WeightedOutcome],
    bin_sec: f64,
) -> DfResult<Vec<WeightedOutcome>> {
    let a = normalize_weighted_atoms(leg_a.to_vec())?;
    let b = normalize_weighted_atoms(leg_b.to_vec())?;
    let bin = bin_sec.max(1.0);
    let mut buckets: std::collections::BTreeMap<i64, (f64, f64)> =
        std::collections::BTreeMap::new();
    for x in &a {
        for y in &b {
            let sum_v = x.value + y.value;
            let p = x.probability * y.probability;
            let key = (sum_v / bin).round() as i64;
            let entry = buckets.entry(key).or_insert((0.0, 0.0));
            entry.0 += sum_v * p;
            entry.1 += p;
        }
    }
    let out: Vec<WeightedOutcome> = buckets
        .into_values()
        .filter(|(_, p)| *p > 0.0)
        .map(|(vp, p)| WeightedOutcome {
            value: vp / p,
            probability: p,
        })
        .collect();
    normalize_weighted_atoms(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_large_finite_scenario_weights_without_mass_loss() {
        let atoms = [
            WeightedOutcome {
                value: 10.0,
                probability: f64::MAX,
            },
            WeightedOutcome {
                value: 30.0,
                probability: f64::MAX / 2.0,
            },
        ];
        let normalized = normalize_weighted_atoms(atoms.to_vec()).unwrap();
        assert!((normalized[0].probability - 2.0 / 3.0).abs() < 1e-15);
        assert!((normalized[1].probability - 1.0 / 3.0).abs() < 1e-15);
        let summary = summarize_weighted_distribution(&atoms).unwrap();
        assert!((summary.mean - 50.0 / 3.0).abs() < 1e-12);
        assert_eq!(summary.p50, 10.0);
        assert_eq!(summary.p90, 30.0);
        assert_eq!(summary.cvar_90, 30.0);

        let control = [
            WeightedOutcome {
                value: 10.0,
                probability: 2.0,
            },
            WeightedOutcome {
                value: 30.0,
                probability: 1.0,
            },
        ];
        assert_eq!(
            normalized,
            normalize_weighted_atoms(control.to_vec()).unwrap()
        );
    }
}
