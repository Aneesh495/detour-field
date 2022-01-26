use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode};

/// Single observed trip outcome paired with predicted P10/P50/P90 bounds and stratum tag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StratifiedOutcomeObs {
    pub stratum: String,
    pub pred_p10_sec: f64,
    pub pred_p50_sec: f64,
    pub pred_p90_sec: f64,
    pub realized_sec: f64,
}

/// Per-stratum empirical prediction interval coverage and sharpness summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StratumCoverageRow {
    pub stratum: String,
    pub count: usize,
    pub p10_p90_coverage: f64,
    pub mean_interval_width_sec: f64,
    pub median_abs_error_sec: f64,
    pub upper_exceedance_rate: f64,
    pub lower_exceedance_rate: f64,
}

/// Full stratified coverage report identifying any poorly-calibrated corridor or time window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StratifiedCoverageReport {
    pub total_observations: usize,
    pub overall_p10_p90_coverage: f64,
    pub worst_stratum: Option<String>,
    pub strata: Vec<StratumCoverageRow>,
}

/// Computes empirical P10-P90 coverage, sharpness width, MAE, and tail exceedances by stratum.
pub fn compute_stratified_coverage(
    observations: &[StratifiedOutcomeObs],
) -> DfResult<StratifiedCoverageReport> {
    if observations.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "stratified coverage requires at least one observation",
        ));
    }

    let mut groups: BTreeMap<String, Vec<&StratifiedOutcomeObs>> = BTreeMap::new();
    for obs in observations {
        groups.entry(obs.stratum.clone()).or_default().push(obs);
    }

    let mut total_covered = 0usize;
    let mut strata = Vec::with_capacity(groups.len());
    let mut worst_stratum: Option<String> = None;
    let mut worst_dev = -1.0_f64;

    for (stratum, items) in groups {
        let mut cov = 0usize;
        let mut width_sum = 0.0;
        let mut abs_errs = Vec::with_capacity(items.len());
        let mut upper_ex = 0usize;
        let mut lower_ex = 0usize;

        for it in &items {
            if it.realized_sec >= it.pred_p10_sec && it.realized_sec <= it.pred_p90_sec {
                cov += 1;
                total_covered += 1;
            }
            if it.realized_sec > it.pred_p90_sec {
                upper_ex += 1;
            }
            if it.realized_sec < it.pred_p10_sec {
                lower_ex += 1;
            }
            width_sum += (it.pred_p90_sec - it.pred_p10_sec).max(0.0);
            abs_errs.push((it.realized_sec - it.pred_p50_sec).abs());
        }

        abs_errs.sort_by(f64::total_cmp);
        let median_abs_error_sec = abs_errs[abs_errs.len() / 2];
        let n = items.len() as f64;
        let cov_rate = cov as f64 / n;
        // Nominal 80% center interval coverage target between P10 and P90.
        let dev = (0.80 - cov_rate).abs();
        if dev > worst_dev {
            worst_dev = dev;
            worst_stratum = Some(stratum.clone());
        }

        strata.push(StratumCoverageRow {
            stratum,
            count: items.len(),
            p10_p90_coverage: cov_rate,
            mean_interval_width_sec: width_sum / n,
            median_abs_error_sec,
            upper_exceedance_rate: upper_ex as f64 / n,
            lower_exceedance_rate: lower_ex as f64 / n,
        });
    }

    Ok(StratifiedCoverageReport {
        total_observations: observations.len(),
        overall_p10_p90_coverage: total_covered as f64 / observations.len() as f64,
        worst_stratum,
        strata,
    })
}
