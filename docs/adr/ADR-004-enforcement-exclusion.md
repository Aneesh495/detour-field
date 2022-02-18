# ADR-004: Strict Policy Exclusion of Private Enforcement Locations and Tracking Telemetry

- **Status**: Accepted
- **Scope**: `crates/df-policy/src/enforcement_filter.rs`, `crates/df-policy/src/lawful_feed.rs`, `crates/df-policy/src/audit.rs`

## Context

Navigation feeds and user-contributed overlays frequently include unofficial police location pins, mobile speed traps, automated license-plate reader bypass markers, or per-driver device identifiers. Including those violates ethical safety constraints and privacy boundaries.

## Decision

Exclude private/individual enforcement and surveillance constructs by type and runtime validation:
1. `LawfulFeedKind` contains zero enforcement or personal tracking variants.
2. `reject_arbitrary_enforcement_json` recursively rejects payloads containing forbidden tokens (`speed_trap`, `police_location`, `officer_location`, `hidden_radar`, `dui_checkpoint`, `driver_tracking_id`, `device_imei`, `vin_tracker`, etc.) returning `ErrorCode::PolicyRejectedEnforcement` (HTTP 422).
3. `PolicyAuditLog` chains SHA-256 digests across every accepted and rejected feed ingestion event.

## Consequences

- Both batch ingestion (`OverlayRevision::compile`) and live API (`/api/v1/overlays/ingest`) deterministically block enforcement/tracking metadata before any road edge is touched.
- Audited and continuously verified by Gate G05 and negative controls.
