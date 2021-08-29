use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use df_core::{BoundingBox, LatLon};

use crate::compiler::RoadEdge;

/// Uniform spatial grid index partitioning a bounding box into fixed cells for fast road snapping.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialEdgeGrid {
    pub bbox: BoundingBox,
    pub rows: usize,
    pub cols: usize,
    cells: HashMap<u64, Vec<u32>>,
}

impl SpatialEdgeGrid {
    pub fn build(bbox: BoundingBox, edges: &[RoadEdge], rows: usize, cols: usize) -> Self {
        let r = rows.clamp(8, 256);
        let c = cols.clamp(8, 256);
        let mut cells: HashMap<u64, Vec<u32>> = HashMap::new();

        for edge in edges {
            if edge.geometry.is_empty() {
                continue;
            }
            let mut min_lat = f64::INFINITY;
            let mut max_lat = f64::NEG_INFINITY;
            let mut min_lon = f64::INFINITY;
            let mut max_lon = f64::NEG_INFINITY;
            for pt in &edge.geometry {
                min_lat = min_lat.min(pt.lat);
                max_lat = max_lat.max(pt.lat);
                min_lon = min_lon.min(pt.lon);
                max_lon = max_lon.max(pt.lon);
            }
            let (r0, c0) = cell_coords(
                bbox,
                r,
                c,
                LatLon {
                    lat: min_lat,
                    lon: min_lon,
                },
            );
            let (r1, c1) = cell_coords(
                bbox,
                r,
                c,
                LatLon {
                    lat: max_lat,
                    lon: max_lon,
                },
            );
            for ri in r0.min(r1)..=r0.max(r1) {
                for ci in c0.min(c1)..=c0.max(c1) {
                    let key = ((ri as u64) << 32) | (ci as u64);
                    cells.entry(key).or_default().push(edge.id);
                }
            }
        }

        Self {
            bbox,
            rows: r,
            cols: c,
            cells,
        }
    }

    /// Returns candidate edge IDs within `radius_cells` grid neighborhood of `point`.
    pub fn query_candidates(&self, point: LatLon, radius_cells: usize) -> Vec<u32> {
        let (rc, cc) = cell_coords(self.bbox, self.rows, self.cols, point);
        let r_lo = rc.saturating_sub(radius_cells);
        let r_hi = (rc + radius_cells).min(self.rows - 1);
        let c_lo = cc.saturating_sub(radius_cells);
        let c_hi = (cc + radius_cells).min(self.cols - 1);

        let mut out = Vec::new();
        for ri in r_lo..=r_hi {
            for ci in c_lo..=c_hi {
                let key = ((ri as u64) << 32) | (ci as u64);
                if let Some(list) = self.cells.get(&key) {
                    out.extend_from_slice(list);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn populated_cells(&self) -> usize {
        self.cells.len()
    }
}

fn cell_coords(bbox: BoundingBox, rows: usize, cols: usize, pt: LatLon) -> (usize, usize) {
    let lat_span = (bbox.max_lat - bbox.min_lat).max(1e-6);
    let lon_span = (bbox.max_lon - bbox.min_lon).max(1e-6);
    let ny = ((pt.lat - bbox.min_lat) / lat_span).clamp(0.0, 0.999999);
    let nx = ((pt.lon - bbox.min_lon) / lon_span).clamp(0.0, 0.999999);
    let r = (ny * rows as f64).floor() as usize;
    let c = (nx * cols as f64).floor() as usize;
    (r.min(rows - 1), c.min(cols - 1))
}
