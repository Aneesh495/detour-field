# Walkthrough 01: SR 520 vs I-90 Two-Route Boundary Alternation

This walkthrough traces how Detour Field alternates lawfully between the **SR 520 Floating Bridge** and the **I-90 Floating Bridge** across the 07:00 PST peak boundary.

![Boundary Alternation Diagram](../diagrams/04-boundary-alternation.png)

## 1. Regional Network & Tariff Schedule

The Puget Sound corridor bundle ([regional_pack.rs](../../crates/df-sim/src/regional_pack.rs)) compiles OSM ways inside the Lake Washington bounding box via [SpatialClip](../../crates/df-osm/src/clip.rs) into an edge-expanded [RoadGraph](../../crates/df-osm/src/compiler.rs). The SR 520 gantry enforces `TollSchedule::wsdot_sr520_effective_2025` defined in [tariffs.rs](../../crates/df-osm/src/tariffs.rs):
- Before `07:00 PST`: shoulder Good To Go! pass rate `$2.45` (`245` cents).
- Starting `07:00 PST`: peak weekday Good To Go! pass rate `$4.50` (`450` cents).

## 2. Boundary Experiment Sequence

In [adversarial.rs](../../crates/df-sim/src/adversarial.rs), `run_boundary_alternation_demo` evaluates two departures from Seattle to Bellevue:

1. **Pre-Boundary (`06:55 PST`, epoch `1_768_488_900`)**:
   `OverlayRevision::compile` in [revision.rs](../../crates/df-overlay/src/revision.rs) excludes work-zone events whose `known_at_epoch` or `start_epoch` starts at `07:00 PST`. Under clear lanes and `$2.45` shoulder toll, `search_routes` ([router.rs](../../crates/df-search/src/router.rs)) selects `SR 520 Bridge` as the minimum-utility route.
2. **Post-Boundary (`07:05 PST`, epoch `1_768_489_500`)**:
   At `07:05 PST`, two lawful shifts apply simultaneously: SR 520 toll rises to `$4.50`, and the WSDOT WZDx v4.2 right-lane closure event snaps onto the SR 520 bridge edge (`speed_multiplier = 0.65`, elevated delay variance). Recomputing correlated arrivals via `ScenarioEnsemble` ([ensemble.rs](../../crates/df-uncertainty/src/ensemble.rs)) causes SR 520 P90 tail duration and toll utility to climb above the untolled `I-90 Floating Bridge` alternative, executing an immediate rational alternation to I-90.
3. **Hard Closure & Blocked Corridor Failure**:
   - When SR 520 carries an official `FullClosure` overlay, `evaluate_edge_traversal` ([state.rs](../../crates/df-search/src/state.rs)) rejects SR 520 unconditionally, and `verify_no_closed_edge_in_bundle` confirms zero closed edges appear in any returned alternative.
   - When both SR 520 and I-90 are simultaneously closed, `search_routes` returns `ErrorCode::NoLegalRoute` rather than falling back onto restricted shoulders or pedestrian ways.
