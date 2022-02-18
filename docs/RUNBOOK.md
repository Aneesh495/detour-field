# Incident Response Runbook

Troubleshooting and operator procedures for degraded feeds, route cache mismatches, policy rejections, and verification failures.

## Scenario 1: All External Overlays Expired (`ExpiredOverlaysFallback`)

- **Symptom**: `/api/v1/health` reports `degraded_mode: "expired_overlays_fallback"`; dynamic WZDx advisories drop out of `active_overlays`.
- **Cause**: Incoming overlays exceeded `max_allowed_age_sec` or `valid_until_epoch < eval_epoch`.
- **Action**:
  1. Refresh agency WZDx feed (`https://wzdx.wsdot.wa.gov/api/v4/WorkZoneFeed`).
  2. Ingest updated GeoJSON via `POST /api/v1/overlays/ingest` or rebuild regional pack (`detour bootstrap`).
  3. Confirm base timetable/ferry/toll routing continues operating cleanly without blocking dispatch.

## Scenario 2: Enforcement or Tracking Feed Rejected (HTTP `422` `policy_rejected_enforcement`)

- **Symptom**: `POST /api/v1/overlays/ingest` or `detour check-metro` rejects a feed payload with `PolicyRejectedEnforcement`.
- **Cause**: Source payload contains banned enforcement or personal tracking tokens (`speed_trap`, `police_location`, `vin_tracker`, `device_imei`, etc.).
- **Action**: Do NOT suppress or alter the filter. Strip unauthorized fields at the upstream partner connector, confirm only roadworks/closures/weather hazards remain, and re-ingest. Inspect `GET /api/v1/audit` to confirm unbroken chain hash.

## Scenario 3: Both Lake Washington Crossings Closed (`NoLegalRoute`, HTTP `404`)

- **Symptom**: Cross-lake origin/destination queries return `ErrorCode::NoLegalRoute`.
- **Cause**: Simultaneous `FullClosure` overlays active on SR 520 and I-90 bridges with no open legal arterial path under vehicle constraints.
- **Action**: Verify upstream WZDx feed closure flags in `/api/v1/overlays/diff`; trigger `/api/v1/recovery/staging` to direct vehicles to verified safe staging hubs (`safe_waiting_allowed == true`) rather than routing over closed bridge spans.

## Scenario 4: Verification or Negative-Control Failure

- **Symptom**: `detour verify` exits non-zero or `detour neg-controls` passes a mutant.
- **Cause**: Data corruption, stale toll schedule (`reconcile_tariff_cases` mismatch), or broken invariant.
- **Action**: Run `detour cross-validate`, `detour tariffs`, and `detour invariants` individually to isolate the failing gate or schedule row; regenerate `acceptance_bundle.json` only after fixing root logic or dataset integrity.
