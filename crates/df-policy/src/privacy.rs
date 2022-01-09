use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, LatLon};

/// Quantized, identifier-free GPS observation stored strictly in a bounded local ring buffer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MinimizedGpsSample {
    pub quantized_pos: LatLon,
    pub speed_mps: f64,
    pub heading_deg: f64,
    pub bucket_epoch: EpochSec,
}

/// Ephemeral in-memory ring buffer minimizing GPS retention.
/// Never stores raw device identifiers or unbounded coordinate history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpsPrivacyRingBuffer {
    capacity: usize,
    quantize_meters: f64,
    time_bucket_sec: i64,
    samples: VecDeque<MinimizedGpsSample>,
    total_samples_seen: u64,
    total_samples_evicted: u64,
}

impl GpsPrivacyRingBuffer {
    pub fn new(capacity: usize, quantize_meters: f64) -> DfResult<Self> {
        if capacity == 0 || capacity > 256 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyPrivacyViolation,
                "GPS privacy ring buffer capacity must be in 1..=256",
            ));
        }
        if !quantize_meters.is_finite() || quantize_meters < 5.0 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyPrivacyViolation,
                "GPS spatial quantization must be >= 5.0 meters",
            ));
        }
        Ok(Self {
            capacity,
            quantize_meters,
            time_bucket_sec: 10,
            samples: VecDeque::with_capacity(capacity),
            total_samples_seen: 0,
            total_samples_evicted: 0,
        })
    }

    /// Records a raw coordinate by immediately quantizing location and rounding time.
    /// Raw exact coordinates are dropped and never retained.
    pub fn push_minimized(
        &mut self,
        raw_pos: LatLon,
        speed_mps: f64,
        heading_deg: f64,
        epoch_sec: EpochSec,
    ) -> MinimizedGpsSample {
        let sample = MinimizedGpsSample {
            quantized_pos: raw_pos.quantize(self.quantize_meters),
            speed_mps: speed_mps.clamp(0.0, 60.0),
            heading_deg: ((heading_deg % 360.0) + 360.0) % 360.0,
            bucket_epoch: (epoch_sec / self.time_bucket_sec) * self.time_bucket_sec,
        };
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
            self.total_samples_evicted += 1;
        }
        self.samples.push_back(sample);
        self.total_samples_seen += 1;
        sample
    }

    pub fn latest(&self) -> Option<MinimizedGpsSample> {
        self.samples.back().copied()
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn quantize_meters(&self) -> f64 {
        self.quantize_meters
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn total_evicted(&self) -> u64 {
        self.total_samples_evicted
    }

    /// Immediately clears all ephemeral GPS samples from memory.
    pub fn purge(&mut self) {
        self.samples.clear();
    }

    pub fn snapshot(&self) -> Vec<MinimizedGpsSample> {
        self.samples.iter().copied().collect()
    }
}

/// Summary-only local trip record kept solely in local user memory unless explicitly cleared.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalTimelineEntry {
    pub entry_id: String,
    pub departure_bucket_epoch: EpochSec,
    pub chosen_route_id: String,
    pub estimated_toll_cents: u32,
    pub estimated_p50_sec: u64,
    pub local_only: bool,
}

/// Local-only personal timeline controller. Defaults to non-persistent memory-only mode.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalTimelineStore {
    pub persist_enabled: bool,
    pub entries: Vec<LocalTimelineEntry>,
    pub purge_count: u64,
}

impl LocalTimelineStore {
    pub fn record(&mut self, entry: LocalTimelineEntry) -> DfResult<()> {
        if !entry.local_only {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyPrivacyViolation,
                "personal timeline entries must be marked local_only = true",
            ));
        }
        if self.entries.len() >= 128 {
            self.entries.remove(0);
        }
        self.entries.push(entry);
        Ok(())
    }

    pub fn purge_all(&mut self) -> usize {
        let count = self.entries.len();
        self.entries.clear();
        self.purge_count += 1;
        count
    }
}
