# ADR-010: Strict Causal Known-At Replay Boundary for Historical Evaluation

- **Status**: Accepted
- **Scope**: `crates/df-overlay/src/revision.rs`, `crates/df-overlay/src/feed_replay_stream.rs`, `crates/df-sim/src/replay.rs`, `crates/df-verify/src/cross_validation.rs`

## Context

Evaluating adaptive routing historically using future incident end times or before an agency actually published an alert ("lookahead leakage") produces unrealistically good replay numbers that collapse in live operation.

## Decision

Track separate `authoritative_epoch`, `known_at_epoch`, `start_epoch`, and `valid_until_epoch` on every `RawOverlayInput`. Both `OverlayRevision::compile(..., eval_epoch)` and `run_causal_trip_replay` strictly exclude any event where `known_at_epoch > eval_epoch`, incrementing `dropped_future_count`. Temporal CV explicitly asserts zero lookahead across every rolling fold.

## Consequences

- Fault-injection and G02 trip replays faithfully reflect real agency publication latency.
- Pre-alert baseline routes remain unchanged until `t >= known_at_epoch`.
