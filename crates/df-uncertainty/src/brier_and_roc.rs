use serde::{Deserialize, Serialize};

/// Brier score decomposition and ROC AUC diagnostics for binary missed-arrival risk alerts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrierAndRocReport {
    pub count: usize,
    pub base_rate: f64,
    pub brier_score: f64,
    pub reliability_term: f64,
    pub resolution_term: f64,
    pub roc_auc: f64,
    pub roc_points: Vec<(f64, f64)>, // (FPR, TPR)
}

/// Evaluates probabilistic `missed_arrival_prob` predictions against binary realized outcomes (`missed`).
pub fn evaluate_brier_and_roc(predictions: &[(f64, bool)]) -> BrierAndRocReport {
    let n = predictions.len();
    if n == 0 {
        return BrierAndRocReport {
            count: 0,
            base_rate: 0.0,
            brier_score: 0.0,
            reliability_term: 0.0,
            resolution_term: 0.0,
            roc_auc: 0.5,
            roc_points: vec![(0.0, 0.0), (1.0, 1.0)],
        };
    }

    let nf = n as f64;
    let pos_total = predictions.iter().filter(|(_, y)| *y).count() as f64;
    let neg_total = (nf - pos_total).max(1.0);
    let base_rate = pos_total / nf;

    let brier_score = predictions
        .iter()
        .map(|&(p, y)| {
            let obs = if y { 1.0 } else { 0.0 };
            (p.clamp(0.0, 1.0) - obs).powi(2)
        })
        .sum::<f64>()
        / nf;

    // 10-bin Murphy Brier decomposition (reliability & resolution).
    let mut bin_counts = [0usize; 10];
    let mut bin_prob_sum = [0.0f64; 10];
    let mut bin_obs_sum = [0.0f64; 10];
    for &(p, y) in predictions {
        let pc = p.clamp(0.0, 0.9999);
        let b = (pc * 10.0).floor() as usize;
        bin_counts[b] += 1;
        bin_prob_sum[b] += pc;
        bin_obs_sum[b] += if y { 1.0 } else { 0.0 };
    }

    let mut reliability_term = 0.0;
    let mut resolution_term = 0.0;
    for b in 0..10 {
        let k = bin_counts[b] as f64;
        if k > 0.0 {
            let mean_p = bin_prob_sum[b] / k;
            let mean_o = bin_obs_sum[b] / k;
            reliability_term += (k / nf) * (mean_p - mean_o).powi(2);
            resolution_term += (k / nf) * (mean_o - base_rate).powi(2);
        }
    }

    // ROC curve over threshold steps.
    let mut roc_points = Vec::with_capacity(22);
    for t_step in 0..=20 {
        let thresh = 1.0 - (t_step as f64 / 20.0);
        let mut tp = 0.0;
        let mut fp = 0.0;
        for &(p, y) in predictions {
            if p >= thresh {
                if y {
                    tp += 1.0;
                } else {
                    fp += 1.0;
                }
            }
        }
        let tpr = if pos_total > 0.0 { tp / pos_total } else { 0.0 };
        let fpr = fp / neg_total;
        roc_points.push((fpr, tpr));
    }

    let mut auc = 0.0;
    for win in roc_points.windows(2) {
        let dx = (win[1].0 - win[0].0).abs();
        let avg_y = 0.5 * (win[0].1 + win[1].1);
        auc += dx * avg_y;
    }

    BrierAndRocReport {
        count: n,
        base_rate,
        brier_score,
        reliability_term,
        resolution_term,
        roc_auc: auc.clamp(0.0, 1.0),
        roc_points,
    }
}
