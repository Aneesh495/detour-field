# Walkthrough 02: Edge-Expanded Oracle Parity & Turn/Wait Semantics

This walkthrough explains how [router.rs](../../crates/df-search/src/router.rs) and [oracle.rs](../../crates/df-search/src/oracle.rs) preserve exact parity across time-dependent turn bans, non-FIFO staging waits, and multi-label dominance.

![Edge-Expanded Search Diagram](../diagrams/03-edge-expanded-search.png)

## 1. Directed Edge Expansion

Road junctions are represented as directed `RoadEdge` vertices linked by `TurnArc` edges inside [compiler.rs](../../crates/df-osm/src/compiler.rs). Turn legality in `is_turn_arc_legal` ([state.rs](../../crates/df-search/src/state.rs)) checks arrival wall clock (`graph.timezone.to_local(arrival_epoch)`) against conditional windows (`conditional_block_window`) while respecting `except_hov` and `except_transit` exemptions.

## 2. Non-FIFO Staging Waits & Tariffs

When an edge governs a scheduled ferry crossing ([ferry_gtfs.rs](../../crates/df-osm/src/ferry_gtfs.rs)) or a reversible corridor ([school_zones.rs](../../crates/df-osm/src/school_zones.rs)):
- If the entry node permits safe staging (`safe_waiting_allowed == true`) and edge `WaitingPolicy` is `WaitAtSafeNode { max_wait_sec }`, `evaluate_edge_traversal` advances `depart_edge_epoch = arrival_at_edge + wait_sec`.
- Otherwise (`WaitForbidden` or unsafe motorway shoulder), closed windows reject entry cleanly.
- Ordered tolls are charged at `depart_edge_epoch` rather than trip start time, matching boundary transitions mid-trip.

## 3. Brute-Force Brute Enumeration Check (Gate G01)

In [gates.rs](../../crates/df-verify/src/gates.rs), `run_gate_01` exercises 50,000 randomized OD path comparisons across small subgraphs containing conditional turn restrictions, signed dimensional access limits, non-FIFO ferry/tidal windows, and peak tolls. The exhaustive enumerator in `run_exhaustive_oracle_check` enumerates every loop-free legal edge walk and verifies `optimum_gap_score <= 1e-6` and exact chosen edge sequences.
