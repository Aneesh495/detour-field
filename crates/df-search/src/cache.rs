use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, TravelConstraints, canonical_sha256};

use crate::router::RoutePlanResult;

/// Strict cache key binding routes to exact graph revision, overlay revision, time bucket, and constraints.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RouteCacheKey {
    pub graph_revision_sha256: String,
    pub overlay_revision_sha256: String,
    pub origin_node: u32,
    pub dest_node: u32,
    pub departure_bucket_epoch: EpochSec,
    pub constraints_sha256: String,
}

impl RouteCacheKey {
    pub fn build(
        graph_revision_sha256: &str,
        overlay_revision_sha256: &str,
        origin_node: u32,
        dest_node: u32,
        bucket_sec: u64,
        constraints: &TravelConstraints,
    ) -> DfResult<Self> {
        let bucket =
            (constraints.departure_epoch / bucket_sec.max(1) as i64) * bucket_sec.max(1) as i64;
        let constraints_sha256 = canonical_sha256(constraints)?;
        Ok(Self {
            graph_revision_sha256: graph_revision_sha256.to_string(),
            overlay_revision_sha256: overlay_revision_sha256.to_string(),
            origin_node,
            dest_node,
            departure_bucket_epoch: bucket,
            constraints_sha256,
        })
    }
}

/// Bounded revision-keyed route cache preventing stale hits across topology or incident revisions.
#[derive(Debug, Clone)]
pub struct RevisionRouteCache {
    capacity: usize,
    entries: HashMap<RouteCacheKey, RoutePlanResult>,
    order: VecDeque<RouteCacheKey>,
    pub hits: u64,
    pub misses: u64,
}

impl RevisionRouteCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
            hits: 0,
            misses: 0,
        }
    }

    pub fn get(&mut self, key: &RouteCacheKey) -> DfResult<Option<RoutePlanResult>> {
        if let Some(plan) = self.entries.get(key) {
            if plan.graph_revision_sha256 != key.graph_revision_sha256
                || plan.overlay_revision_sha256 != key.overlay_revision_sha256
            {
                return Err(DfError::new(
                    ErrorCode::CacheRevisionMismatch,
                    "cached route revision does not match lookup key",
                ));
            }
            self.hits += 1;
            return Ok(Some(plan.clone()));
        }
        self.misses += 1;
        Ok(None)
    }

    pub fn insert(&mut self, key: RouteCacheKey, value: RoutePlanResult) -> DfResult<()> {
        if value.graph_revision_sha256 != key.graph_revision_sha256
            || value.overlay_revision_sha256 != key.overlay_revision_sha256
        {
            return Err(DfError::new(
                ErrorCode::CacheRevisionMismatch,
                "refusing to cache route under mismatched revision key",
            ));
        }
        if !self.entries.contains_key(&key) {
            if self.order.len() >= self.capacity
                && let Some(oldest) = self.order.pop_front()
            {
                self.entries.remove(&oldest);
            }
            self.order.push_back(key.clone());
        }
        self.entries.insert(key, value);
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn invalidate_all(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}
