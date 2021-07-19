use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, EpochSec, ErrorCode, canonical_sha256};

/// Permitted lawful public feed classifications.
/// Private or individual enforcement tracking classes do not exist in this enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LawfulFeedKind {
    OfficialDotWzdx,
    OfficialMunicipalClosure,
    PoliceReportedClosure,
    VerifiedTrafficControl,
    HazardWeatherAdvisory,
    OpenStreetMapClip,
    OfficialTollSchedule,
}

impl LawfulFeedKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OfficialDotWzdx => "official_dot_wzdx",
            Self::OfficialMunicipalClosure => "official_municipal_closure",
            Self::PoliceReportedClosure => "police_reported_closure",
            Self::VerifiedTrafficControl => "verified_traffic_control",
            Self::HazardWeatherAdvisory => "hazard_weather_advisory",
            Self::OpenStreetMapClip => "openstreetmap_clip",
            Self::OfficialTollSchedule => "official_toll_schedule",
        }
    }
}

/// Permitted open or explicitly authorized dataset license tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermittedLicense {
    Cc0_1_0,
    Odbl1_0,
    PublicDomain,
    Open511Permitted,
    MunicipalOpenData,
}

/// Authoritative provenance envelope required on every external feed or snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedSourceMetadata {
    pub source_id: String,
    pub publisher: String,
    pub kind: LawfulFeedKind,
    pub license: PermittedLicense,
    pub authoritative_epoch: EpochSec,
    pub known_at_epoch: EpochSec,
    pub valid_until_epoch: EpochSec,
    pub max_allowed_age_sec: u64,
    pub payload_sha256: String,
    pub independently_supplied: bool,
}

impl FeedSourceMetadata {
    /// Computes canonical metadata digest for provenance chaining.
    pub fn metadata_digest(&self) -> DfResult<String> {
        canonical_sha256(self)
    }

    /// Validates authoritative timestamps, non-empty publisher, valid SHA-256 format, and expiration.
    pub fn validate_at(&self, eval_epoch: EpochSec, enforce_expiry: bool) -> DfResult<()> {
        if self.source_id.trim().is_empty() || self.publisher.trim().is_empty() {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                "feed source_id and publisher must be non-empty",
            ));
        }
        if self.payload_sha256.len() != 64
            || !self.payload_sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                "feed payload_sha256 must be a valid 64-char hex SHA-256 digest",
            ));
        }
        if self.valid_until_epoch <= self.authoritative_epoch {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                "feed valid_until_epoch must be strictly after authoritative_epoch",
            ));
        }
        if self.known_at_epoch < self.authoritative_epoch - 300 {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                "feed known_at_epoch predates authoritative_epoch beyond clock skew margin",
            ));
        }
        if enforce_expiry {
            if eval_epoch > self.valid_until_epoch {
                return Err(DfError::policy_rejected(
                    ErrorCode::PolicyExpiredFeed,
                    format!(
                        "feed '{}' expired at {} (evaluated at {})",
                        self.source_id, self.valid_until_epoch, eval_epoch
                    ),
                )
                .with_hint(
                    "Refresh the permitted feed or switch to OfflineTilesOnly degraded mode.",
                ));
            }
            let age = eval_epoch.saturating_sub(self.authoritative_epoch);
            if age > self.max_allowed_age_sec as i64 {
                return Err(DfError::policy_rejected(
                    ErrorCode::PolicyExpiredFeed,
                    format!(
                        "feed '{}' age {}s exceeds max_allowed_age_sec {}s",
                        self.source_id, age, self.max_allowed_age_sec
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// Registry of authorized feed publishers and permitted snapshot rules.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FeedPolicyRegistry {
    pub allowed_publishers: Vec<String>,
    pub allow_offline_snapshots: bool,
}

impl FeedPolicyRegistry {
    pub fn default_public_registry() -> Self {
        Self {
            allowed_publishers: vec![
                "Washington State DOT IT".to_string(),
                "WSDOT".to_string(),
                "Seattle DOT".to_string(),
                "OpenStreetMap Contributors".to_string(),
                "US DOT WZDx".to_string(),
                "Detour Field Verified Fixture".to_string(),
            ],
            allow_offline_snapshots: true,
        }
    }

    pub fn authorize(
        &self,
        meta: &FeedSourceMetadata,
        eval_epoch: EpochSec,
        enforce_expiry: bool,
    ) -> DfResult<()> {
        meta.validate_at(eval_epoch, enforce_expiry)?;
        let trusted = self.allowed_publishers.iter().any(|allowed| {
            meta.publisher.eq_ignore_ascii_case(allowed)
                || meta
                    .publisher
                    .to_ascii_lowercase()
                    .contains(&allowed.to_ascii_lowercase())
        });
        if !trusted && !meta.independently_supplied {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyUntrustedSource,
                format!(
                    "publisher '{}' is not in allowed_publishers",
                    meta.publisher
                ),
            ));
        }
        Ok(())
    }
}
