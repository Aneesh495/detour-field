# Walkthrough 04: Independent Verifier, Negative Controls, and Live Workbench

This walkthrough traces the end-to-end verification pipeline and interactive operator UI across [verifier.rs](../../crates/df-verify/src/verifier.rs), [neg_controls.rs](../../crates/df-verify/src/neg_controls.rs), and [App.tsx](../../web/src/App.tsx).

![Verification and Negative Controls Diagram](../diagrams/10-verification-neg-controls.png)

## 1. Independent Evidence Bundle Verification

`detour acceptance` runs Gates G01 through G06 and writes `acceptance_bundle.json`. Subsequently, `detour verify` executes `verify_acceptance_bundle`:
1. Recomputes canonical SHA-256 bundle, clip, and graph digests and audits structural pack health via [audit_bundle_checks.rs](../../crates/df-verify/src/audit_bundle_checks.rs).
2. Verifies Gate thresholds (`G01 >= 50,000` oracle exact matches, `G02 >= 5,000` causal replays with zero illegal traversals).
3. Independently re-runs `run_gate_03` live against `RegionPack` to confirm SR 520 / I-90 alternation, closed-bridge avoidance, and `NoLegalRoute` on all-crossings blocked.
4. Reconciles written WSDOT tariffs via `reconcile_tariff_cases` ([tariffs.rs](../../crates/df-osm/src/tariffs.rs)).

## 2. Six Semantic Negative Controls

`detour neg-controls` ([neg_controls.rs](../../crates/df-verify/src/neg_controls.rs)) mutates meaningful scientific/safety evidence across 6 attack vectors and recomputes valid ordinary `bundle_sha256` digests:
- Insufficient G01 sample count
- Reversed G03 boundary alternation result
- Closed edge marked traversed
- Stale/corrupt tariff reconciliation
- Gate G05 enforcement rejection disabled
- Clip SHA-256 provenance mismatch

Every single mutant must fail `verify_acceptance_bundle`; passing without rejecting all 6 aborts release staging (`df-cli release`).

## 3. Original Web Map & Decision Workbench

Launching `detour serve` mounts the Vite-built React application ([App.tsx](../../web/src/App.tsx)), wiring [MapCanvas.tsx](../../web/src/components/MapCanvas.tsx), [DepartureWhatIfPanel.tsx](../../web/src/components/DepartureWhatIfPanel.tsx), [ResilienceMatrixPanel.tsx](../../web/src/components/ResilienceMatrixPanel.tsx), [BrierCalibrationPanel.tsx](../../web/src/components/BrierCalibrationPanel.tsx), [CorridorShockwavePanel.tsx](../../web/src/components/CorridorShockwavePanel.tsx), and [PolicyAuditAndPrivacyPanel.tsx](../../web/src/components/PolicyAuditAndPrivacyPanel.tsx) against live Axum handlers in [router.rs](../../crates/df-server/src/router.rs).
