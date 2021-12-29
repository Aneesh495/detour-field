use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};
use crate::geo::{LatLon, TangentProjector};

/// Geometric and elevation profile statistics over a navigable polyline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolylineGeometryMetrics {
    pub total_length_m: f64,
    pub chord_length_m: f64,
    pub tortuosity_ratio: f64,
    pub max_turn_deflection_deg: f64,
    pub sharp_turn_count: usize,
    pub mean_segment_m: f64,
    pub vertex_count: usize,
}

/// Computes segment-by-segment Euclidean length in local ENU and angular deflection metrics.
pub fn analyze_polyline_geometry(pts: &[LatLon]) -> DfResult<PolylineGeometryMetrics> {
    if pts.len() < 2 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "polyline geometry analysis requires at least 2 points",
        ));
    }
    let origin = pts[0];
    let proj = TangentProjector::new(origin);
    let enu: Vec<_> = pts.iter().map(|&p| proj.to_enu(p, 0.0)).collect();

    let mut total_length_m = 0.0;
    let mut max_turn_deflection_deg = 0.0_f64;
    let mut sharp_turn_count = 0usize;

    for i in 0..(enu.len() - 1) {
        let dx = enu[i + 1].east_m - enu[i].east_m;
        let dy = enu[i + 1].north_m - enu[i].north_m;
        let seg_len = (dx * dx + dy * dy).sqrt();
        total_length_m += seg_len;

        if i + 2 < enu.len() {
            let dx2 = enu[i + 2].east_m - enu[i + 1].east_m;
            let dy2 = enu[i + 2].north_m - enu[i + 1].north_m;
            let len2 = (dx2 * dx2 + dy2 * dy2).sqrt();
            if seg_len > 1e-3 && len2 > 1e-3 {
                let cos_a = ((dx * dx2 + dy * dy2) / (seg_len * len2)).clamp(-1.0, 1.0);
                let angle_deg = cos_a.acos().to_degrees();
                if angle_deg > max_turn_deflection_deg {
                    max_turn_deflection_deg = angle_deg;
                }
                if angle_deg >= 45.0 {
                    sharp_turn_count += 1;
                }
            }
        }
    }

    let chord_dx = enu[enu.len() - 1].east_m - enu[0].east_m;
    let chord_dy = enu[enu.len() - 1].north_m - enu[0].north_m;
    let chord_length_m = (chord_dx * chord_dx + chord_dy * chord_dy).sqrt().max(1e-3);
    let tortuosity_ratio = (total_length_m / chord_length_m).max(1.0);
    let mean_segment_m = total_length_m / ((enu.len() - 1) as f64);

    Ok(PolylineGeometryMetrics {
        total_length_m,
        chord_length_m,
        tortuosity_ratio,
        max_turn_deflection_deg,
        sharp_turn_count,
        mean_segment_m,
        vertex_count: pts.len(),
    })
}

/// Computes discrete Fréchet distance (in meters) between two ordered polylines `a` and `b`
/// using iterative dynamic programming in `O(|a| * |b|)` time.
pub fn discrete_frechet_distance_m(a: &[LatLon], b: &[LatLon]) -> DfResult<f64> {
    if a.is_empty() || b.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "Fréchet distance requires non-empty polylines",
        ));
    }
    let m = a.len();
    let n = b.len();
    let mut dp = vec![vec![0.0_f64; n]; m];

    dp[0][0] = a[0].haversine_meters(b[0]);
    for i in 1..m {
        dp[i][0] = dp[i - 1][0].max(a[i].haversine_meters(b[0]));
    }
    for (j, &pj) in b.iter().enumerate().skip(1) {
        dp[0][j] = dp[0][j - 1].max(a[0].haversine_meters(pj));
    }
    for (i, &pi) in a.iter().enumerate().skip(1) {
        for (j, &pj) in b.iter().enumerate().skip(1) {
            let d = pi.haversine_meters(pj);
            let prev = dp[i - 1][j].min(dp[i][j - 1]).min(dp[i - 1][j - 1]);
            dp[i][j] = d.max(prev);
        }
    }
    Ok(dp[m - 1][n - 1])
}

/// Computes directed Hausdorff distance `h(A, B) = max_{p in A} min_{q in B} d(p, q)` in meters.
pub fn directed_hausdorff_m(a: &[LatLon], b: &[LatLon]) -> DfResult<f64> {
    if a.is_empty() || b.is_empty() {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "Hausdorff distance requires non-empty point sets",
        ));
    }
    let mut max_min = 0.0_f64;
    for &p in a {
        let mut min_d = f64::INFINITY;
        for &q in b {
            let d = p.haversine_meters(q);
            if d < min_d {
                min_d = d;
            }
        }
        if min_d > max_min {
            max_min = min_d;
        }
    }
    Ok(max_min)
}

/// Computes symmetric Hausdorff distance `max(h(A, B), h(B, A))` in meters.
pub fn symmetric_hausdorff_m(a: &[LatLon], b: &[LatLon]) -> DfResult<f64> {
    Ok(directed_hausdorff_m(a, b)?.max(directed_hausdorff_m(b, a)?))
}

/// Uniformly resamples a polyline at approximate `spacing_m` spacing along spherical arcs.
pub fn resample_polyline_uniform(pts: &[LatLon], spacing_m: f64) -> DfResult<Vec<LatLon>> {
    if pts.len() < 2 || !spacing_m.is_finite() || spacing_m < 1.0 {
        return Err(DfError::new(
            ErrorCode::InvalidInput,
            "resampling requires >= 2 points and spacing_m >= 1.0",
        ));
    }
    let mut out = vec![pts[0]];
    let mut carry_m = 0.0;

    for i in 0..(pts.len() - 1) {
        let p0 = pts[i];
        let p1 = pts[i + 1];
        let seg_len = p0.haversine_meters(p1);
        if seg_len <= 1e-6 {
            continue;
        }
        let mut offset = spacing_m - carry_m;
        while offset <= seg_len {
            let f = (offset / seg_len).clamp(0.0, 1.0);
            let lat = p0.lat + (p1.lat - p0.lat) * f;
            let lon = p0.lon + (p1.lon - p0.lon) * f;
            out.push(LatLon { lat, lon });
            offset += spacing_m;
        }
        carry_m = seg_len - (offset - spacing_m);
    }

    if let Some(&last) = pts.last()
        && out
            .last()
            .is_some_and(|tail| tail.haversine_meters(last) > 0.5)
    {
        out.push(last);
    }
    Ok(out)
}
