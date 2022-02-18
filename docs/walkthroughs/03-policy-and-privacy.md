# Walkthrough 03: Lawful Feed Policy Gate, Causal Replay, and Privacy Controls

This walkthrough details how Detour Field enforces strict boundaries against prohibited enforcement data, lookahead leakage, and location surveillance.

![Lawful Feed Policy Diagram](../diagrams/06-lawful-feed-policy.png)

## 1. Rejecting Private Enforcement & Tracking Attributes

Every external JSON feed passes through `reject_arbitrary_enforcement_json` in [enforcement_filter.rs](../../crates/df-policy/src/enforcement_filter.rs) before spatial normalization or map matching. Any object key or narrative token matching forbidden surveillance markers (`speed_trap`, `police_location`, `hidden_radar`, `dui_checkpoint`, `vin_tracker`, `device_imei`, `driver_tracking_id`) aborts immediately with `ErrorCode::PolicyRejectedEnforcement` (HTTP `422`), logged to `PolicyAuditLog` ([audit.rs](../../crates/df-policy/src/audit.rs)).

## 2. Source Authorization, Expiry & Anti-Fabrication

During `OverlayRevision::compile` ([revision.rs](../../crates/df-overlay/src/revision.rs)):
- Feeds must pass `FeedPolicyRegistry::authorize` ([lawful_feed.rs](../../crates/df-policy/src/lawful_feed.rs)) checking publisher authorization, permitted open licenses (`Cc0_1_0`, `Odbl1_0`, `PublicDomain`, `Open511Permitted`, `MunicipalOpenData`), valid SHA-256 metadata, and age limits (`max_allowed_age_sec`).
- `OverlaySanityCheck` rejects fabricated speed boosts (`speed_multiplier > 1.0`) with `PolicyFabricatedHazard`.
- Events with `known_at_epoch > eval_epoch` are excluded (`dropped_future_count`), guaranteeing causal fidelity inside [replay.rs](../../crates/df-sim/src/replay.rs) and [cross_validation.rs](../../crates/df-verify/src/cross_validation.rs).

## 3. Bounded GPS Ring Buffer & One-Click Purge

Live location pings sent to `/api/v1/privacy/gps` ([handlers.rs](../../crates/df-server/src/handlers.rs)) enter `GpsPrivacyRingBuffer::push_minimized` ([privacy.rs](../../crates/df-policy/src/privacy.rs)), where raw coordinates are immediately snapped to a grid step `>= 25.0 m` (`LatLon::quantize`) and rounded to 10-second intervals before raw floats are discarded. Oldest samples evict at capacity, and `/api/v1/privacy/purge` wipes both buffer and optional local timeline cleanly.

![Privacy Ring Buffer Diagram](../diagrams/11-privacy-ring-buffer.png)
