# ADR-006: Bounded Non-FIFO Waiting Policy at Safe Staging Nodes Only

- **Status**: Accepted
- **Scope**: `crates/df-core/src/time.rs`, `crates/df-search/src/state.rs`, `crates/df-search/src/detour_recovery_planner.rs`

## Context

Naive time-dependent routing either assumes strict FIFO everywhere or allows waiting arbitrarily long on freeway shoulders when a reversible lane or ferry terminal is temporarily closed. Waiting on limited-access motorway spans is illegal and unsafe.

## Decision

Attach an explicit `WaitingPolicy` (`NoWaitRequired`, `WaitForbidden`, `WaitAtSafeNode { max_wait_sec }`) per edge and `safe_waiting_allowed: bool` per junction node. When an edge requires waiting for a ferry sailing or tidal/conditional opening window, wait duration is permitted only if `from_node.safe_waiting_allowed` is true and wait does not exceed `min(edge.max_wait_sec, constraints.max_wait_budget_sec)`.

## Consequences

- Ferry waiting and reversible-lane boundary synchronization are modeled accurately while blocking mid-span freeway idling.
- Checked independently against brute-force enumeration in `crates/df-search/src/oracle.rs`.
