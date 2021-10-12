use crate::geo::{BoundingBox, LatLon, TangentProjector};

/// Simplifies a polyline using Ramer-Douglas-Peucker in local ENU meters with tolerance `eps_m`.
/// Preserves start and end endpoints for topological continuity across vector tile zoom LODs.
pub fn simplify_polyline_rdp(
    projector: &TangentProjector,
    coords: &[LatLon],
    eps_m: f64,
) -> Vec<LatLon> {
    if coords.len() <= 2 || eps_m <= 0.0 {
        return coords.to_vec();
    }
    let enu: Vec<(f64, f64)> = coords
        .iter()
        .map(|p| {
            let e = projector.to_enu(*p, 0.0);
            (e.east_m, e.north_m)
        })
        .collect();
    let mut keep = vec![false; coords.len()];
    keep[0] = true;
    keep[coords.len() - 1] = true;

    rdp_recurse(&enu, 0, coords.len() - 1, eps_m, &mut keep);

    coords
        .iter()
        .enumerate()
        .filter_map(|(i, p)| if keep[i] { Some(*p) } else { None })
        .collect()
}

fn rdp_recurse(pts: &[(f64, f64)], start: usize, end: usize, eps: f64, keep: &mut [bool]) {
    if end <= start + 1 {
        return;
    }
    let (ax, ay) = pts[start];
    let (bx, by) = pts[end];
    let dx = bx - ax;
    let dy = by - ay;
    let seg_len = (dx * dx + dy * dy).sqrt();

    let mut max_dist = -1.0f64;
    let mut max_idx = start;

    for (i, &(px, py)) in pts.iter().enumerate().take(end).skip(start + 1) {
        let dist = if seg_len <= 1e-9 {
            ((px - ax).powi(2) + (py - ay).powi(2)).sqrt()
        } else {
            ((dy * px - dx * py + bx * ay - by * ax).abs()) / seg_len
        };
        if dist > max_dist {
            max_dist = dist;
            max_idx = i;
        }
    }

    if max_dist > eps {
        keep[max_idx] = true;
        rdp_recurse(pts, start, max_idx, eps, keep);
        rdp_recurse(pts, max_idx, end, eps, keep);
    }
}

/// Computes total polyline arc length in meters.
pub fn polyline_length_m(coords: &[LatLon]) -> f64 {
    coords.windows(2).map(|w| w[0].haversine_meters(w[1])).sum()
}

/// Interpolates a position along `coords` at normalized progress fraction `frac` in [0.0, 1.0].
pub fn interpolate_polyline_at_fraction(coords: &[LatLon], frac: f64) -> Option<LatLon> {
    if coords.is_empty() {
        return None;
    }
    if coords.len() == 1 || frac <= 0.0 {
        return Some(coords[0]);
    }
    if frac >= 1.0 {
        return coords.last().copied();
    }
    let total = polyline_length_m(coords);
    if total <= 1e-6 {
        return Some(coords[0]);
    }
    let target = total * frac.clamp(0.0, 1.0);
    let mut acc = 0.0;
    for w in coords.windows(2) {
        let seg = w[0].haversine_meters(w[1]);
        if acc + seg >= target && seg > 1e-9 {
            let t = (target - acc) / seg;
            return Some(LatLon {
                lat: w[0].lat + t * (w[1].lat - w[0].lat),
                lon: w[0].lon + t * (w[1].lon - w[0].lon),
            });
        }
        acc += seg;
    }
    coords.last().copied()
}

/// Liang-Barsky segment clipping against a geographic bounding box.
pub fn clip_segment_to_bbox(a: LatLon, b: LatLon, bbox: BoundingBox) -> Option<(LatLon, LatLon)> {
    let dx = b.lon - a.lon;
    let dy = b.lat - a.lat;
    let p = [-dx, dx, -dy, dy];
    let q = [
        a.lon - bbox.min_lon,
        bbox.max_lon - a.lon,
        a.lat - bbox.min_lat,
        bbox.max_lat - a.lat,
    ];

    let mut u1 = 0.0f64;
    let mut u2 = 1.0f64;
    for i in 0..4 {
        if p[i].abs() <= 1e-12 {
            if q[i] < 0.0 {
                return None;
            }
        } else {
            let t = q[i] / p[i];
            if p[i] < 0.0 {
                if t > u2 {
                    return None;
                }
                if t > u1 {
                    u1 = t;
                }
            } else {
                if t < u1 {
                    return None;
                }
                if t < u2 {
                    u2 = t;
                }
            }
        }
    }

    Some((
        LatLon {
            lat: a.lat + u1 * dy,
            lon: a.lon + u1 * dx,
        },
        LatLon {
            lat: a.lat + u2 * dy,
            lon: a.lon + u2 * dx,
        },
    ))
}
