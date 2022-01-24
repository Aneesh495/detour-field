use serde::{Deserialize, Serialize};

/// Telemetry summarizing Pareto multi-label pruning dynamics across an edge-expanded search.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MultiLabelPruningTelemetry {
    pub labels_generated: usize,
    pub labels_pruned_by_dominance: usize,
    pub labels_pruned_by_toll_cap: usize,
    pub labels_pruned_by_label_cap: usize,
    pub labels_expanded: usize,
    pub peak_state_frontier_width: usize,
}

impl MultiLabelPruningTelemetry {
    pub fn record_generated(&mut self, current_frontier_width: usize) {
        self.labels_generated += 1;
        if current_frontier_width > self.peak_state_frontier_width {
            self.peak_state_frontier_width = current_frontier_width;
        }
    }

    pub fn record_pruned_dominance(&mut self) {
        self.labels_pruned_by_dominance += 1;
    }

    pub fn record_pruned_toll_cap(&mut self) {
        self.labels_pruned_by_toll_cap += 1;
    }

    pub fn record_pruned_label_cap(&mut self) {
        self.labels_pruned_by_label_cap += 1;
    }

    pub fn record_expanded(&mut self) {
        self.labels_expanded += 1;
    }

    pub fn pruning_efficiency(&self) -> f64 {
        if self.labels_generated == 0 {
            0.0
        } else {
            let pruned = self.labels_pruned_by_dominance
                + self.labels_pruned_by_toll_cap
                + self.labels_pruned_by_label_cap;
            (pruned as f64 / self.labels_generated as f64).clamp(0.0, 1.0)
        }
    }
}

/// Checks strong deterministic Pareto dominance between two scalar multi-objective cost vectors
/// `(time_p50, time_p90, toll_cents, energy_wh)`. Returns `true` if `a` strictly or weakly dominates `b`.
pub fn pareto_weakly_dominates(
    a: (f64, f64, u32, f64),
    b: (f64, f64, u32, f64),
    time_eps: f64,
    energy_eps: f64,
) -> bool {
    a.0 <= b.0 + time_eps && a.1 <= b.1 + time_eps && a.2 <= b.2 && a.3 <= b.3 + energy_eps
}

/// Compresses an unordered Pareto frontier of labeled objective tuples to at most `max_labels`
/// uniformly spaced representatives along the normalized `(time_p90, toll_cents)` front.
pub fn compress_label_frontier<T: Clone>(items: &[(f64, u32, T)], max_labels: usize) -> Vec<T> {
    if items.len() <= max_labels.max(1) {
        return items.iter().map(|x| x.2.clone()).collect();
    }
    let k = max_labels.max(1);
    let mut sorted: Vec<(usize, f64, u32)> = items
        .iter()
        .enumerate()
        .map(|(i, (t, toll, _))| (i, *t, *toll))
        .collect();
    sorted.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.cmp(&b.2)));

    let mut out = Vec::with_capacity(k);
    let last_idx = sorted.len() - 1;
    for slot in 0..k {
        let pick = if k == 1 {
            0
        } else {
            (slot * last_idx) / (k - 1)
        };
        let orig_idx = sorted[pick].0;
        out.push(items[orig_idx].2.clone());
    }
    out
}
