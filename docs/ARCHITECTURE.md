# System Architecture

Detour Field is structured as a modular ten-crate Rust workspace paired with a React + TypeScript canvas workbench (`web/`). It separates permanent regional road compilation from expiring event-time traffic overlays and probabilistic scenario simulation.

![System Architecture](diagrams/01-system-architecture.svg)

## Workspace Layering

| Crate | Core Responsibility | Key Entry Modules |
| :--- | :--- | :--- |
| `df-core` | Coordinates (`LatLon`, ENU), US Pacific DST clock, vehicle profiles, energy model, R-tree, DDSketch, WKT | [geo.rs](../crates/df-core/src/geo.rs), [time.rs](../crates/df-core/src/time.rs), [vehicle.rs](../crates/df-core/src/vehicle.rs) |
| `df-policy` | Lawful feed registry, private enforcement rejection, GPS privacy ring buffer, audit log, disclosure bundles | [enforcement_filter.rs](../crates/df-policy/src/enforcement_filter.rs), [privacy.rs](../crates/df-policy/src/privacy.rs) |
| `df-osm` | OSM JSON/XML parser, turn restrictions, conditional access, written Good To Go tariffs, ferry sailings | [compiler.rs](../crates/df-osm/src/compiler.rs), [tariffs.rs](../crates/df-osm/src/tariffs.rs) |
| `df-overlay` | WZDx v4.2, Open511, NOAA weather parser, feed health circuit breaker, causal `known_at` compiler | [revision.rs](../crates/df-overlay/src/revision.rs), [wzdx.rs](../crates/df-overlay/src/wzdx.rs) |
| `df-uncertainty` | Cholesky spatial correlation, Student-t copula, GPD extreme tails, Conformal CQR, Brier/ROC | [ensemble.rs](../crates/df-uncertainty/src/ensemble.rs), [brier_and_roc.rs](../crates/df-uncertainty/src/brier_and_roc.rs) |
| `df-search` | Edge-expanded search, brute-force oracle, revision cache, hysteresis, Yen K-shortest, EV charge stops | [router.rs](../crates/df-search/src/router.rs), [oracle.rs](../crates/df-search/src/oracle.rs) |
| `df-sim` | Regional Seattle pack, boundary alternation demo, CTM shockwave wave simulator, causal replay, Z12 tiles | [regional_pack.rs](../crates/df-sim/src/regional_pack.rs), [corridor_load_sim.rs](../crates/df-sim/src/corridor_load_sim.rs) |
| `df-verify` | Acceptance gates G01 through G06, independent verifier, 6 semantic negative controls, temporal CV | [gates.rs](../crates/df-verify/src/gates.rs), [neg_controls.rs](../crates/df-verify/src/neg_controls.rs) |
| `df-server` | Axum REST server hosting live navigation, resilience, calibration, MVT tile & privacy endpoints | [router.rs](../crates/df-server/src/router.rs), [handlers.rs](../crates/df-server/src/handlers.rs) |
| `df-cli` | `detour` binary supporting bootstrap, demo, acceptance, verify, neg-controls, release, and serve | [main.rs](../crates/df-cli/src/main.rs) |

## Immutable Revision Isolation

![Revision Separation](diagrams/02-revision-separation.svg)

Every query binds three independent SHA-256 revisions:
1. `clip_sha256` covers the spatial polygon and raw OSM elements (`SpatialClip`).
2. `graph_revision_sha256` covers directed road edges, expanded `TurnArc` maneuvers, and written tariffs (`RoadGraph`).
3. `overlay_revision_sha256` covers valid, causal (`known_at <= eval_epoch`), deduplicated overlays (`OverlayRevision`).

`RevisionRouteCache` enforces exact match on `(graph_revision_sha256, overlay_revision_sha256, origin, dest, bucket, constraints_sha256)` so expired feeds or toll changes can never serve stale cached routes.

## Correlated Uncertainty & Decision Engine

![Correlated Uncertainty](diagrams/05-correlated-uncertainty.svg)

Instead of ranking routes strictly by static point averages, Detour Field samples spatially correlated corridor shock vectors via Cholesky factorization (`ScenarioEnsemble`), evaluates `P10`/`P50`/`P90`/`CVaR_90` arrival distributions, and scores composite utility:
- Expected and quantile travel time (`time_weight`)
- Official time-of-day toll & ferry tariffs (`toll_weight`, hard cap `max_toll_cents`)
- Missed-arrival deadline tail penalty (`risk_weight * missed_arrival_prob`)
- Drivetrain energy & grade-regeneration estimate (`energy_weight`)

See [Architecture Decision Records](adr/ADR-001-edge-expanded-search.md) and [Boundary Alternation Walkthrough](walkthroughs/01-boundary-alternation.md) for detailed design rationales.
