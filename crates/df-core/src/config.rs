use serde::{Deserialize, Serialize};

use crate::error::{DfError, DfResult, ErrorCode};

/// Current explicit schema version for engine configurations.
pub const CURRENT_CONFIG_VERSION: u32 = 1;

/// Resource, privacy, and search bounds enforced prior to mutating state.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EngineConfig {
    pub config_version: u32,
    pub max_scenario_samples: usize,
    pub max_labels_per_state: usize,
    pub max_search_expansions: usize,
    pub max_cache_entries: usize,
    pub max_overlay_age_sec: u64,
    pub default_departure_bucket_sec: u64,
    pub max_wait_budget_sec: u64,
    pub hysteresis_min_gain_sec: f64,
    pub hysteresis_hold_sec: u64,
    pub gps_ring_capacity: usize,
    pub gps_quantize_meters: f64,
    pub persist_personal_timeline: bool,
    pub memory_budget_bytes: u64,
    pub storage_budget_bytes: u64,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            config_version: CURRENT_CONFIG_VERSION,
            max_scenario_samples: 64,
            max_labels_per_state: 8,
            max_search_expansions: 250_000,
            max_cache_entries: 4_096,
            max_overlay_age_sec: 86_400,
            default_departure_bucket_sec: 60,
            max_wait_budget_sec: 1_800,
            hysteresis_min_gain_sec: 120.0,
            hysteresis_hold_sec: 180,
            gps_ring_capacity: 32,
            gps_quantize_meters: 25.0,
            persist_personal_timeline: false,
            memory_budget_bytes: 512 * 1024 * 1024,
            storage_budget_bytes: 4_500_000_000,
        }
    }
}

impl EngineConfig {
    /// Validates explicit version and bounded resource limits before accepting input.
    pub fn validate(&self) -> DfResult<()> {
        if self.config_version != CURRENT_CONFIG_VERSION {
            return Err(DfError::new(
                ErrorCode::UnsupportedVersion,
                format!(
                    "unsupported config_version {}; expected {}",
                    self.config_version, CURRENT_CONFIG_VERSION
                ),
            )
            .with_hint("Upgrade or regenerate the configuration with config_version = 1."));
        }
        if self.max_scenario_samples == 0 || self.max_scenario_samples > 1024 {
            return Err(DfError::invalid_config(
                "max_scenario_samples must be in 1..=1024",
            ));
        }
        if self.max_labels_per_state == 0 || self.max_labels_per_state > 64 {
            return Err(DfError::invalid_config(
                "max_labels_per_state must be in 1..=64",
            ));
        }
        if self.max_search_expansions < 100 || self.max_search_expansions > 10_000_000 {
            return Err(DfError::invalid_config(
                "max_search_expansions must be in 100..=10_000_000",
            ));
        }
        if self.max_cache_entries == 0 || self.max_cache_entries > 1_000_000 {
            return Err(DfError::invalid_config(
                "max_cache_entries must be in 1..=1_000_000",
            ));
        }
        if self.default_departure_bucket_sec == 0 || self.default_departure_bucket_sec > 3600 {
            return Err(DfError::invalid_config(
                "default_departure_bucket_sec must be in 1..=3600",
            ));
        }
        if self.gps_ring_capacity == 0 || self.gps_ring_capacity > 256 {
            return Err(DfError::invalid_config(
                "gps_ring_capacity must be in 1..=256 to bound GPS retention",
            ));
        }
        if !self.gps_quantize_meters.is_finite() || self.gps_quantize_meters < 5.0 {
            return Err(DfError::invalid_config(
                "gps_quantize_meters must be >= 5.0 meters",
            ));
        }
        if self.storage_budget_bytes > 5_000_000_000 {
            return Err(DfError::invalid_config(
                "storage_budget_bytes exceeds 5,000,000,000 byte local project limit",
            ));
        }
        if !self.hysteresis_min_gain_sec.is_finite() || self.hysteresis_min_gain_sec < 0.0 {
            return Err(DfError::invalid_config(
                "hysteresis_min_gain_sec must be non-negative and finite",
            ));
        }
        Ok(())
    }
}

/// Degraded operational state explicitly surfaced in CLI, UI, and evidence logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DegradedMode {
    Nominal,
    OfflineTilesOnly,
    ExpiredOverlaysFallback,
    HighSpeedSimplifiedHud,
    ReadOnlySafeFallback,
}

impl DegradedMode {
    pub fn description(self) -> &'static str {
        match self {
            Self::Nominal => {
                "All feeds live, graph verified, full map and uncertainty routing active."
            }
            Self::OfflineTilesOnly => {
                "Network feed unreachable; routing with local snapshot, cached tiles, and turn cue fallback."
            }
            Self::ExpiredOverlaysFallback => {
                "Live overlays exceeded TTL; expired advisories dropped and conservative baseline variance applied."
            }
            Self::HighSpeedSimplifiedHud => {
                "Vehicle speed above high-speed display threshold; complex chart overlays suppressed for glance safety."
            }
            Self::ReadOnlySafeFallback => {
                "Write or feed mutation failed; operating strictly on last verified immutable graph and overlay revision."
            }
        }
    }
}
