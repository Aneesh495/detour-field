# Performance, Scaling, and Resource Budgets

Detour Field tracks explicit computational latency, memory footprint, storage cap, and calibration budgets verified automatically across test suites and `detour benchmark`.

## Configured Default Resource Bounds (`EngineConfig`)

- `max_scenario_samples`: `64` correlated draws per routing search
- `max_labels_per_state`: `8` Pareto labels retained per edge expansion
- `max_search_expansions`: `250,000` expansions per query
- `max_cache_entries`: `4,096` revision-keyed cached plans (`default_departure_bucket_sec = 60`)
- `gps_ring_capacity`: `32` quantized volatile location fixes (`gps_quantize_meters >= 25.0 m`)
- `memory_budget_bytes`: `512 MiB` ceiling for compiled pack & index footprint
- `storage_budget_bytes`: `4.5 GB` local project budget

## Algorithmic Performance Design

- **Spatial Lookup**: `SpatialEdgeGrid` and `PackedStrRTree` (STR-packed 2D R-tree) isolate external GeoJSON overlay snapping and landmark snapping to constant/logarithmic candidate subsets without full linear scans.
- **Revision-Keyed Route Caching**: `RevisionRouteCache` delivers sub-millisecond warm lookups keyed on exact `(graph_revision_sha256, overlay_revision_sha256, origin, dest, bucket, constraints_sha256)`.
- **Bidirectional ALT Bounds**: `td_bidirectional_lower_bound` provides admissible landmark heuristics across large multi-bridge departures.
- **Streaming Quantile Telemetry**: `DdSketch` aggregates query latencies with bounded relative accuracy (`alpha`) in `O(1)` memory per stream.

## Measured Benchmarks & Gate Verification (Release Build)

Measured using `./target/release/detour` on the Seattle / Lake Washington regional pack (`nodes=14, edges=29, tiles=34`) and real metro extract (`nodes=4,974, edges=8,454, turn_arcs=10,348`):

- **Routing Latency (`detour benchmark`, 32 iterations)**:
  - Cold query P50: `0.088 ms` (`P95 = 0.113 ms`, `P99 = 0.173 ms`)
  - Warm revision-keyed cache P50: `0.003 ms` (`28.6x` speedup, `32/32` hits)
- **Exhaustive Oracle & Causal Replay Gates (`detour acceptance` + `detour verify`)**:
  - Gate `G01`: `50,000 / 50,000` exact brute-force oracle matches (`max_optimum_gap = 0.0`)
  - Gate `G02`: `5,000` causal replays, `84.9%` (`0.8492`) P10-P90 coverage, `0` illegal traversal failures
  - Gate `G03`: SR 520 (`7f2c5f390b0c`) to I-90 (`c16a831fc154`) alternation with `closure_never_traversed = true` and `NoLegalRoute` when both crossings close
  - Gate `G04`: `4` WSDOT tariff schedules reconciled, `34` offline tiles, privacy ring purge + off-route + high-speed HUD verified
  - Gate `G05` & `NegControls`: all policy rejections enforced and `6 / 6` mutated negative controls rejected by `detour verify` (`9/9` checks passed)
- **Rolling Temporal CV & Comparative Research (`detour cross-validate`, `research/run_experiments.py`)**:
  - `6` causal CV folds (`CRPS = 58.20s`), `5/5` adversarial feed compliance checks passed
  - `64` correlated scenarios (`CRPS = 53.04s`, `80%` empirical coverage `= 0.78125`)

Run `cargo run --release -p df-cli -- benchmark` or `cargo run --release -p df-cli -- export-artifacts` to produce fresh latency and serialized pack footprint metrics inside `evidence/`.
