# ADR-008: Local-Only Privacy-Minimized GPS Ring Buffer with Quantization and One-Click Purge

- **Status**: Accepted
- **Scope**: `crates/df-policy/src/privacy.rs`, `crates/df-policy/src/telemetry_redactor.rs`, `crates/df-server/src/handlers.rs`

## Context

Continuous exact raw GPS trajectory logging creates high privacy risk if retained locally or exported inadvertently in telemetry snapshots.

## Decision

1. Never persist raw GPS coordinates or continuous trip logs by default (`persist_personal_timeline: false`).
2. `GpsPrivacyRingBuffer` immediately quantizes coordinates to a configurable spatial grid (`>= 25.0m`), rounds timestamps to 10-second buckets, drops raw coordinates in memory, and evicts oldest records when `capacity` (default 32) is reached.
3. Expose explicit purge endpoints (`POST /api/v1/privacy/purge`) clearing ring buffer and optional timeline history atomically with audit-log attestation.

## Consequences

- Memory footprint remains bounded in `O(1)` (`capacity <= 256`), zero exact home/work locations persist on disk, and Gate G04 continuously verifies eviction and purge guarantees.
