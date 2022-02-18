# ADR-001: Edge-Expanded State Graph for Turn-Dependent and Conditional Access Search

- **Status**: Accepted
- **Scope**: `crates/df-osm/src/compiler.rs`, `crates/df-search/src/state.rs`, `crates/df-search/src/router.rs`

## Context

Node-expanded routing graphs cannot represent OpenStreetMap `type=restriction` relations cleanly without splitting intersections into artificial dummy nodes or losing sequence-dependent turn penalties. Time-dependent `conditional` turn bans (for instance weekday peak left-turn prohibitions with HOV/transit exceptions) and maneuver timing require knowing the incoming edge at every junction.

## Decision

Model search states as directed road segments (`RoadEdge`) joined by explicit verified transitions (`TurnArc`). Conditional bans (`conditional_block_window`) and exemptions (`except_hov`, `except_transit`) are evaluated against local wall-clock arrival time at the junction (`via_node`) inside `is_turn_arc_legal`.

## Alternatives Considered

- **Node expansion with penalty lookup tables**: Rejected because multi-way restriction sequences and incoming-edge turn exemptions require edge state identity.
- **Unconditional static turn pruning at compile time**: Rejected because weekday-only or peak-hour turn bans would permanently disconnect legal off-peak corridors.

## Consequences

- Graph size scales with `(E, TurnArcs)` rather than `V`, adding ~1.6x edges for full intersection expansion, well within real-time regional budgets (`< 5 ms` per query on compiled metro graphs).
- Exact structural parity with the exhaustive brute-force oracle (`df-search/src/oracle.rs`).
