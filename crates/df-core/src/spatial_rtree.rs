use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};
use crate::geo::{BoundingBox, LatLon};

/// Leaf item indexed inside a 2D Sort-Tile-Recursive (STR) packed R-tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RTreeItem {
    pub id: u32,
    pub bbox: BoundingBox,
}

impl RTreeItem {
    pub fn from_point(id: u32, pos: LatLon) -> DfResult<Self> {
        let eps = 1e-7;
        Ok(Self {
            id,
            bbox: BoundingBox::new(
                (pos.lat - eps).max(-90.0),
                (pos.lon - eps).max(-180.0),
                (pos.lat + eps).min(90.0),
                (pos.lon + eps).min(180.0),
            )?,
        })
    }

    pub fn from_polyline(id: u32, pts: &[LatLon]) -> DfResult<Self> {
        if pts.is_empty() {
            return Err(DfError::new(
                ErrorCode::InvalidInput,
                "cannot index empty polyline in STR R-tree",
            ));
        }
        let mut min_lat = f64::INFINITY;
        let mut min_lon = f64::INFINITY;
        let mut max_lat = f64::NEG_INFINITY;
        let mut max_lon = f64::NEG_INFINITY;
        for p in pts {
            min_lat = min_lat.min(p.lat);
            min_lon = min_lon.min(p.lon);
            max_lat = max_lat.max(p.lat);
            max_lon = max_lon.max(p.lon);
        }
        let eps = 1e-7;
        if (max_lat - min_lat) < eps {
            min_lat = (min_lat - eps).max(-90.0);
            max_lat = (max_lat + eps).min(90.0);
        }
        if (max_lon - min_lon) < eps {
            min_lon = (min_lon - eps).max(-180.0);
            max_lon = (max_lon + eps).min(180.0);
        }
        Ok(Self {
            id,
            bbox: BoundingBox::new(min_lat, min_lon, max_lat, max_lon)?,
        })
    }

    fn center_lat(&self) -> f64 {
        0.5 * (self.bbox.min_lat + self.bbox.max_lat)
    }

    fn center_lon(&self) -> f64 {
        0.5 * (self.bbox.min_lon + self.bbox.max_lon)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
enum RTreeNodeKind {
    Internal { children: Vec<usize> },
    Leaf { items: Vec<RTreeItem> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RTreeNode {
    bbox: BoundingBox,
    kind: RTreeNodeKind,
}

/// Exact distance helper between a query point and an axis-aligned WGS84 bounding box in meters.
pub fn point_to_bbox_distance_m(pos: LatLon, bbox: BoundingBox) -> f64 {
    let clamped_lat = pos.lat.clamp(bbox.min_lat, bbox.max_lat);
    let clamped_lon = pos.lon.clamp(bbox.min_lon, bbox.max_lon);
    let nearest = LatLon {
        lat: clamped_lat,
        lon: clamped_lon,
    };
    pos.haversine_meters(nearest)
}

fn bboxes_intersect(a: BoundingBox, b: BoundingBox) -> bool {
    a.min_lat <= b.max_lat
        && a.max_lat >= b.min_lat
        && a.min_lon <= b.max_lon
        && a.max_lon >= b.min_lon
}

fn union_bbox<'a>(mut iter: impl Iterator<Item = &'a BoundingBox>) -> Option<BoundingBox> {
    let first = *iter.next()?;
    let mut min_lat = first.min_lat;
    let mut min_lon = first.min_lon;
    let mut max_lat = first.max_lat;
    let mut max_lon = first.max_lon;
    for b in iter {
        min_lat = min_lat.min(b.min_lat);
        min_lon = min_lon.min(b.min_lon);
        max_lat = max_lat.max(b.max_lat);
        max_lon = max_lon.max(b.max_lon);
    }
    BoundingBox::new(min_lat, min_lon, max_lat, max_lon).ok()
}

/// Compact 2D Sort-Tile-Recursive (STR) packed R-tree for deterministic spatial queries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackedStrRTree {
    node_capacity: usize,
    nodes: Vec<RTreeNode>,
    root: Option<usize>,
    item_count: usize,
}

impl PackedStrRTree {
    /// Builds a balanced packed R-tree using Leutenegger et al.'s STR packing algorithm.
    pub fn build(mut items: Vec<RTreeItem>, node_capacity: usize) -> DfResult<Self> {
        let cap = node_capacity.clamp(4, 64);
        let item_count = items.len();
        if items.is_empty() {
            return Ok(Self {
                node_capacity: cap,
                nodes: Vec::new(),
                root: None,
                item_count: 0,
            });
        }

        let num_leaves = items.len().div_ceil(cap);
        let num_slices = (num_leaves as f64).sqrt().ceil().max(1.0) as usize;
        let slice_item_cap = num_slices * cap;

        // Sort primary axis by longitude center, then secondary slices by latitude center.
        items.sort_by(|a, b| a.center_lon().total_cmp(&b.center_lon()));
        let mut nodes = Vec::new();
        let mut current_level_ids = Vec::new();

        for slice in items.chunks_mut(slice_item_cap) {
            slice.sort_by(|a, b| a.center_lat().total_cmp(&b.center_lat()));
            for leaf_items in slice.chunks(cap) {
                let bbox = union_bbox(leaf_items.iter().map(|i| &i.bbox)).ok_or_else(|| {
                    DfError::new(ErrorCode::GraphIntegrityError, "empty STR leaf slice")
                })?;
                let id = nodes.len();
                nodes.push(RTreeNode {
                    bbox,
                    kind: RTreeNodeKind::Leaf {
                        items: leaf_items.to_vec(),
                    },
                });
                current_level_ids.push(id);
            }
        }

        while current_level_ids.len() > 1 {
            // Re-sort internal nodes along X, slice, then Y before packing parent nodes.
            let mut pairs: Vec<(usize, f64, f64)> = current_level_ids
                .iter()
                .map(|&nid| {
                    let b = nodes[nid].bbox;
                    (
                        nid,
                        0.5 * (b.min_lon + b.max_lon),
                        0.5 * (b.min_lat + b.max_lat),
                    )
                })
                .collect();
            let parent_leaves = pairs.len().div_ceil(cap);
            let p_slices = (parent_leaves as f64).sqrt().ceil().max(1.0) as usize;
            pairs.sort_by(|a, b| a.1.total_cmp(&b.1));
            let mut next_level = Vec::new();

            for slice in pairs.chunks_mut(p_slices * cap) {
                slice.sort_by(|a, b| a.2.total_cmp(&b.2));
                for chunk in slice.chunks(cap) {
                    let children: Vec<usize> = chunk.iter().map(|x| x.0).collect();
                    let bbox = union_bbox(children.iter().map(|&cid| &nodes[cid].bbox))
                        .ok_or_else(|| {
                            DfError::new(ErrorCode::GraphIntegrityError, "empty internal STR node")
                        })?;
                    let id = nodes.len();
                    nodes.push(RTreeNode {
                        bbox,
                        kind: RTreeNodeKind::Internal { children },
                    });
                    next_level.push(id);
                }
            }
            current_level_ids = next_level;
        }

        Ok(Self {
            node_capacity: cap,
            nodes,
            root: current_level_ids.into_iter().next(),
            item_count,
        })
    }

    pub fn len(&self) -> usize {
        self.item_count
    }

    pub fn is_empty(&self) -> bool {
        self.item_count == 0
    }

    pub fn node_capacity(&self) -> usize {
        self.node_capacity
    }

    pub fn root_bbox(&self) -> Option<BoundingBox> {
        self.root.map(|r| self.nodes[r].bbox)
    }

    /// Queries all indexed item IDs whose bounding box intersects `query`.
    pub fn query_bbox(&self, query: BoundingBox) -> Vec<u32> {
        let mut out = Vec::new();
        let Some(root_idx) = self.root else {
            return out;
        };
        let mut stack = vec![root_idx];
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if !bboxes_intersect(node.bbox, query) {
                continue;
            }
            match &node.kind {
                RTreeNodeKind::Leaf { items } => {
                    for it in items {
                        if bboxes_intersect(it.bbox, query) {
                            out.push(it.id);
                        }
                    }
                }
                RTreeNodeKind::Internal { children } => {
                    for &c in children {
                        stack.push(c);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Queries items whose bounding box lies within `radius_m` of `pos`.
    pub fn within_radius_m(&self, pos: LatLon, radius_m: f64) -> Vec<(u32, f64)> {
        let mut out = Vec::new();
        let Some(root_idx) = self.root else {
            return out;
        };
        let max_d = radius_m.max(0.0);
        let mut stack = vec![root_idx];
        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if point_to_bbox_distance_m(pos, node.bbox) > max_d {
                continue;
            }
            match &node.kind {
                RTreeNodeKind::Leaf { items } => {
                    for it in items {
                        let d = point_to_bbox_distance_m(pos, it.bbox);
                        if d <= max_d {
                            out.push((it.id, d));
                        }
                    }
                }
                RTreeNodeKind::Internal { children } => {
                    for &c in children {
                        stack.push(c);
                    }
                }
            }
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    /// Returns up to `k` nearest item IDs sorted by ascending box lower-bound distance in meters.
    pub fn nearest_k(&self, pos: LatLon, k: usize) -> Vec<(u32, f64)> {
        if k == 0 {
            return Vec::new();
        }
        let Some(root_idx) = self.root else {
            return Vec::new();
        };

        #[derive(Clone, Copy)]
        struct QueueEntry {
            dist_m: f64,
            is_item: bool,
            index: usize,
            item_id: u32,
        }

        impl PartialEq for QueueEntry {
            fn eq(&self, other: &Self) -> bool {
                self.dist_m == other.dist_m
                    && self.is_item == other.is_item
                    && self.item_id == other.item_id
            }
        }
        impl Eq for QueueEntry {}
        impl PartialOrd for QueueEntry {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for QueueEntry {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                other
                    .dist_m
                    .total_cmp(&self.dist_m)
                    .then_with(|| other.item_id.cmp(&self.item_id))
            }
        }

        let mut heap = std::collections::BinaryHeap::new();
        heap.push(QueueEntry {
            dist_m: point_to_bbox_distance_m(pos, self.nodes[root_idx].bbox),
            is_item: false,
            index: root_idx,
            item_id: 0,
        });

        let mut results = Vec::with_capacity(k);
        while let Some(top) = heap.pop() {
            if top.is_item {
                results.push((top.item_id, top.dist_m));
                if results.len() >= k {
                    break;
                }
                continue;
            }
            let node = &self.nodes[top.index];
            match &node.kind {
                RTreeNodeKind::Leaf { items } => {
                    for it in items {
                        heap.push(QueueEntry {
                            dist_m: point_to_bbox_distance_m(pos, it.bbox),
                            is_item: true,
                            index: 0,
                            item_id: it.id,
                        });
                    }
                }
                RTreeNodeKind::Internal { children } => {
                    for &c in children {
                        heap.push(QueueEntry {
                            dist_m: point_to_bbox_distance_m(pos, self.nodes[c].bbox),
                            is_item: false,
                            index: c,
                            item_id: 0,
                        });
                    }
                }
            }
        }
        results
    }
}
