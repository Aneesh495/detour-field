# ADR-007: Driving Anti-Churn Hysteresis Separate from Mandatory Closure Rerouting

- **Status**: Accepted
- **Scope**: `crates/df-search/src/explain.rs`, `crates/df-search/src/guidance_session.rs`, `crates/df-sim/src/replay.rs`

## Context

Frequent automatic rerouting during a live drive for marginal 20-second ETA oscillations distracts drivers ("route churn"), whereas refusing to reroute after a sudden bridge closure violates legality.

## Decision

Implement `HysteresisController` separating mandatory safety/legality triggers from discretionary economic reroutes:
1. If `is_route_still_legal == false` (active closure, dimensional restriction, or turn ban reached), switch immediately (`mandatory_legal_reroute = true`) ignoring cooldown timers.
2. Otherwise, execute a discretionary switch only when both `time_gain_sec >= hysteresis_min_gain_sec` (default 120s) AND elapsed cooldown `>= hysteresis_hold_sec` (default 180s).

## Consequences

- Causal replays avoid unnecessary oscillation across minor stochastic jitter while reacting deterministically in one tick whenever official closures take effect.
