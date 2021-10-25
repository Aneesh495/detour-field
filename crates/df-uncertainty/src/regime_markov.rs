use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

/// Macroscopic highway congestion regime used in multi-hour Markov evolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrafficRegime {
    FreeFlow,
    ModerateQueue,
    IncidentSpillback,
    SevereGridlock,
}

impl TrafficRegime {
    pub fn index(self) -> usize {
        match self {
            Self::FreeFlow => 0,
            Self::ModerateQueue => 1,
            Self::IncidentSpillback => 2,
            Self::SevereGridlock => 3,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::FreeFlow,
            1 => Self::ModerateQueue,
            2 => Self::IncidentSpillback,
            _ => Self::SevereGridlock,
        }
    }

    pub fn speed_multiplier_range(self) -> (f64, f64) {
        match self {
            Self::FreeFlow => (0.95, 1.02),
            Self::ModerateQueue => (0.68, 0.86),
            Self::IncidentSpillback => (0.38, 0.62),
            Self::SevereGridlock => (0.18, 0.36),
        }
    }
}

/// Discrete-time 4-state Markov transition matrix across traffic regimes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeMarkovChain {
    /// Row-stochastic 4x4 transition probabilities per 5-minute step.
    pub transition_rows: [[f64; 4]; 4],
}

impl RegimeMarkovChain {
    pub fn peak_corridor_default() -> Self {
        Self {
            transition_rows: [
                [0.76, 0.19, 0.04, 0.01],
                [0.14, 0.66, 0.16, 0.04],
                [0.05, 0.22, 0.58, 0.15],
                [0.02, 0.08, 0.28, 0.62],
            ],
        }
    }

    pub fn off_peak_default() -> Self {
        Self {
            transition_rows: [
                [0.90, 0.08, 0.02, 0.00],
                [0.35, 0.55, 0.09, 0.01],
                [0.15, 0.35, 0.45, 0.05],
                [0.05, 0.20, 0.40, 0.35],
            ],
        }
    }

    /// Simulates `steps` 5-minute transitions starting from `initial`, returning the sampled trajectory.
    pub fn simulate_path(
        &self,
        initial: TrafficRegime,
        steps: usize,
        seed: u64,
    ) -> Vec<TrafficRegime> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let mut cur = initial;
        let mut path = Vec::with_capacity(steps);
        for _ in 0..steps {
            path.push(cur);
            let row = self.transition_rows[cur.index()];
            let u: f64 = rng.random();
            let mut cdf = 0.0;
            let mut next = TrafficRegime::SevereGridlock;
            for (i, &p) in row.iter().enumerate() {
                cdf += p;
                if u <= cdf {
                    next = TrafficRegime::from_index(i);
                    break;
                }
            }
            cur = next;
        }
        path
    }
}
