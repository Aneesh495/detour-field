use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::config::EngineConfig;
use crate::error::{DfError, DfResult, ErrorCode};

/// Snapshot of runtime memory, storage, and search-expansion utilization against EngineConfig limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceQuotaSnapshot {
    pub memory_budget_bytes: u64,
    pub storage_budget_bytes: u64,
    pub measured_storage_bytes: u64,
    pub active_cache_entries: usize,
    pub max_cache_entries: usize,
    pub within_limits: bool,
}

impl ResourceQuotaSnapshot {
    pub fn evaluate(
        config: &EngineConfig,
        measured_storage_bytes: u64,
        active_cache_entries: usize,
    ) -> DfResult<Self> {
        let within_limits = measured_storage_bytes <= config.storage_budget_bytes
            && active_cache_entries <= config.max_cache_entries;
        if !within_limits {
            return Err(DfError::new(
                ErrorCode::InvalidConfig,
                format!(
                    "resource quota exceeded: storage {}B / {}B, cache {} / {}",
                    measured_storage_bytes,
                    config.storage_budget_bytes,
                    active_cache_entries,
                    config.max_cache_entries
                ),
            ));
        }
        Ok(Self {
            memory_budget_bytes: config.memory_budget_bytes,
            storage_budget_bytes: config.storage_budget_bytes,
            measured_storage_bytes,
            active_cache_entries,
            max_cache_entries: config.max_cache_entries,
            within_limits,
        })
    }
}

/// Deterministic latency accumulator for measuring routing and compilation phases.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LatencyTracker {
    pub label: String,
    pub samples_ms: Vec<f64>,
}

impl LatencyTracker {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            samples_ms: Vec::new(),
        }
    }

    pub fn measure<T, F: FnOnce() -> T>(&mut self, f: F) -> T {
        let start = Instant::now();
        let out = f();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        self.samples_ms.push(ms);
        out
    }

    pub fn mean_ms(&self) -> f64 {
        if self.samples_ms.is_empty() {
            return 0.0;
        }
        self.samples_ms.iter().sum::<f64>() / (self.samples_ms.len() as f64)
    }

    pub fn max_ms(&self) -> f64 {
        self.samples_ms.iter().copied().fold(0.0, f64::max)
    }
}
