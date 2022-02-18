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

Run `cargo run --release -p df-cli -- benchmark` or `cargo run --release -p df-cli -- export-artifacts` to produce fresh latency and serialized pack footprint metrics inside `evidence/`.
