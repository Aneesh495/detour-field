use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};
use crate::geo::LatLon;

/// Asymmetric origin-destination distance & travel-time matrix over `K` waypoint coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DistanceTimeMatrix {
    pub size: usize,
    pub distance_m: Vec<Vec<f64>>,
    pub duration_sec: Vec<Vec<f64>>,
}

impl DistanceTimeMatrix {
    /// Builds an initial geodesic + road-circuity (`1.28x`) matrix across waypoints using `cruise_mps`.
    pub fn from_points(points: &[LatLon], cruise_mps: f64, circuity_factor: f64) -> DfResult<Self> {
        if points.is_empty() {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "distance matrix requires at least 1 point",
            ));
        }
        let speed = cruise_mps.clamp(2.0, 45.0);
        let circ = circuity_factor.clamp(1.0, 2.5);
        let n = points.len();
        let mut distance_m = vec![vec![0.0; n]; n];
        let mut duration_sec = vec![vec![0.0; n]; n];

        for i in 0..n {
            for j in 0..n {
                if i == j {
                    continue;
                }
                let d = points[i].haversine_meters(points[j]) * circ;
                distance_m[i][j] = d;
                duration_sec[i][j] = d / speed;
            }
        }
        Ok(Self {
            size: n,
            distance_m,
            duration_sec,
        })
    }

    /// Evaluates total traversal cost (distance_m, duration_sec) of an ordered tour index list.
    pub fn evaluate_order(&self, order: &[usize]) -> DfResult<(f64, f64)> {
        if order.len() < 2 {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "tour order requires at least 2 indices",
            ));
        }
        let mut dist = 0.0;
        let mut dur = 0.0;
        for pair in order.windows(2) {
            let a = pair[0];
            let b = pair[1];
            if a >= self.size || b >= self.size {
                return Err(DfError::new(
                    ErrorCode::InvalidInput,
                    "tour index out of distance matrix range",
                ));
            }
            dist += self.distance_m[a][b];
            dur += self.duration_sec[a][b];
        }
        Ok((dist, dur))
    }

    /// Computes a deterministic nearest-neighbor tour followed by 2-opt refinement between
    /// fixed endpoints `(0 .. N-1)` to minimize total travel time across intermediate stops.
    pub fn optimize_stop_order(&self) -> DfResult<Vec<usize>> {
        if self.size <= 3 {
            return Ok((0..self.size).collect());
        }
        let last = self.size - 1;
        let mut unvisited: Vec<usize> = (1..last).collect();
        let mut order = vec![0usize];
        let mut cur = 0usize;

        while !unvisited.is_empty() {
            let mut best_pos = 0usize;
            let mut best_cost = f64::INFINITY;
            for (pos, &cand) in unvisited.iter().enumerate() {
                let c = self.duration_sec[cur][cand];
                if c < best_cost {
                    best_cost = c;
                    best_pos = pos;
                }
            }
            cur = unvisited.remove(best_pos);
            order.push(cur);
        }
        order.push(last);

        // Local 2-opt swaps preserving fixed start (index 0) and fixed end (index order.len()-1).
        let m = order.len();
        let mut improved = true;
        while improved {
            improved = false;
            for i in 1..(m - 2) {
                for j in (i + 1)..(m - 1) {
                    let before = self.duration_sec[order[i - 1]][order[i]]
                        + self.duration_sec[order[j]][order[j + 1]];
                    let after = self.duration_sec[order[i - 1]][order[j]]
                        + self.duration_sec[order[i]][order[j + 1]];
                    if after + 1e-6 < before {
                        order[i..=j].reverse();
                        improved = true;
                    }
                }
            }
        }
        Ok(order)
    }
}
