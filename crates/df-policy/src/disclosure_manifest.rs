use serde::{Deserialize, Serialize};

use df_core::{DfError, DfResult, ErrorCode, canonical_sha256};

use crate::lawful_feed::PermittedLicense;

/// Third-party open-data license disclosure entry shipped inside regional packs and release bundles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseDisclosureEntry {
    pub dataset_id: String,
    pub publisher: String,
    pub license: PermittedLicense,
    pub spdx_or_notice: String,
    pub attribution_text: String,
    pub enforcement_telemetry_excluded: bool,
}

/// Sealed license & dataset provenance manifest proving zero restricted/proprietary scrape data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatasetDisclosureBundle {
    pub bundle_version: u32,
    pub entries: Vec<LicenseDisclosureEntry>,
    pub notice_sha256: String,
}

/// Constructs standard Detour Field regional open-data disclosure notice bundle (OSM ODbL + WSDOT WZDx CC0).
pub fn build_standard_disclosure_bundle() -> DfResult<DatasetDisclosureBundle> {
    let entries = vec![
        LicenseDisclosureEntry {
            dataset_id: "osm-puget-sound-clip".to_string(),
            publisher: "OpenStreetMap Contributors".to_string(),
            license: PermittedLicense::Odbl1_0,
            spdx_or_notice: "ODbL-1.0".to_string(),
            attribution_text: "Map data copyrighted OpenStreetMap contributors and available under ODbL 1.0.".to_string(),
            enforcement_telemetry_excluded: true,
        },
        LicenseDisclosureEntry {
            dataset_id: "wsdot-wzdx-v42".to_string(),
            publisher: "Washington State DOT IT".to_string(),
            license: PermittedLicense::Cc0_1_0,
            spdx_or_notice: "CC0-1.0".to_string(),
            attribution_text: "Work zone events sourced from WSDOT WZDx v4.2 open public feed (CC0 1.0).".to_string(),
            enforcement_telemetry_excluded: true,
        },
        LicenseDisclosureEntry {
            dataset_id: "wsdot-goodtogo-tariffs".to_string(),
            publisher: "WSDOT Toll Division".to_string(),
            license: PermittedLicense::PublicDomain,
            spdx_or_notice: "Public-Tariff-Schedule".to_string(),
            attribution_text: "SR 520 & SR 99 toll brackets cross-checked against written WSDOT Good To Go! schedules.".to_string(),
            enforcement_telemetry_excluded: true,
        },
    ];

    for entry in &entries {
        if !entry.enforcement_telemetry_excluded {
            return Err(DfError::policy_rejected(
                ErrorCode::PolicyRejectedEnforcement,
                "dataset disclosure entry must certify enforcement telemetry exclusion",
            ));
        }
    }

    let notice_sha256 = canonical_sha256(&entries)?;
    Ok(DatasetDisclosureBundle {
        bundle_version: 1,
        entries,
        notice_sha256,
    })
}

/// Validates that any published dataset disclosure text includes required ODbL attribution cleanly.
pub fn verify_disclosure_attributions(bundle: &DatasetDisclosureBundle) -> DfResult<()> {
    let has_odbl = bundle.entries.iter().any(|e| {
        e.license == PermittedLicense::Odbl1_0
            && e.attribution_text
                .to_ascii_lowercase()
                .contains("openstreetmap")
    });
    if !has_odbl {
        return Err(DfError::policy_rejected(
            ErrorCode::PolicyUntrustedSource,
            "ODbL dataset disclosure missing required OpenStreetMap attribution",
        ));
    }
    let recomputed = canonical_sha256(&bundle.entries)?;
    if recomputed != bundle.notice_sha256 {
        return Err(DfError::new(
            ErrorCode::VerificationFailed,
            "dataset disclosure notice_sha256 mismatch",
        ));
    }
    Ok(())
}
