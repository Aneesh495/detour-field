# Data Dictionary

Core serializable schemas exchanged across the CLI, HTTP REST API, evidence bundles, and React workbench.

## Regional Graph & Revisions

### `SpatialClip` (`df-osm::clip`)
- `clip_id: String`: Identifier of the regional extract.
- `region_name: String`: Human-readable corridor title.
- `attribution: String`: Required open-data copyright notice.
- `bbox: BoundingBox`: `min_lat`, `min_lon`, `max_lat`, `max_lon` in WGS84 degrees.
- `clip_sha256: String`: Canonical SHA-256 digest of the immutable spatial clip.

### `RoadGraph` (`df-osm::compiler`)
- `nodes: Vec<RoadNode>`: Junctions with `id`, `pos: LatLon`, `elevation_m`, `safe_waiting_allowed`, `is_signalized`.
- `edges: Vec<RoadEdge>`: Directed traversals with `class`, `length_m`, `base_speed_mps`, `free_flow_sec`, `lanes`, `is_bridge`, `is_tunnel`, `access: EdgeAccessPolicy`, `toll_facility_id`, `ferry_route_id`, `tidal_rule`, `waiting_policy`.
- `turn_arcs: Vec<TurnArc>`: `(from_edge, to_edge, via_node)` with `turn_angle_deg`, `base_turn_cost_sec`, optional `conditional_block_window`, `except_hov`, `except_transit`.
- `graph_revision_sha256: String`: Immutable topology + tariff digest.

### `OverlayRevision` (`df-overlay::revision`)
- `eval_epoch: i64`: UNIX epoch at which overlays were evaluated.
- `active_overlays: Vec<SnappedOverlay>`: Road-snapped, deduplicated, causal overlays (`known_at_epoch <= eval_epoch`, `eval_epoch <= valid_until_epoch`).
- `dropped_expired_count`, `dropped_future_count`, `deduplicated_merged_count`, `rejected_policy_count`: Policy accounting counters.
- `degraded_mode: DegradedMode`: `Nominal`, `ExpiredOverlaysFallback`, or `OfflineTilesOnly`.
- `overlay_revision_sha256: String`: Content hash keyed into route caches.

## Routing & Uncertainty Outputs

### `ArrivalDistribution` (`df-uncertainty::metrics`)
- `mean_sec`, `std_dev_sec`: Sample moments across correlated ensemble realizations.
- `p10_sec`, `p25_sec`, `p50_sec`, `p75_sec`, `p90_sec`, `p95_sec`: Quantiles in seconds.
- `cvar_90_sec`: Expected arrival duration conditioned on the worst 10% tail.
- `missed_arrival_prob`: Probability travel duration exceeds `desired_arrival_epoch - departure_epoch`.

### `RouteAlternative` (`df-search::state`)
- `route_id`, `label`, `edge_ids`, `node_ids`, `polyline`: Geometry and ordered edge path.
- `distance_m`, `total_toll_cents`, `total_energy_wh`, `total_wait_sec`: Quantitative path summaries.
- `toll_breakdown: Vec<TollChargeItem>`, `waiting_stops: Vec<WaitingStop>`, `incidents: Vec<RouteIncidentNote>`.
- `utility_score: f64`, `explanation: String`: Composite decision score and plain-language summary.

## Verification & Governance Records

### `AcceptanceBundle` (`df-verify::gates`)
- `g01`..`g06`: Complete metric payloads for Gates G01 (>= 50k oracle comparisons) through G06 (regional pack).
- `bundle_sha256: String`: Canonical digest audited by `verify_acceptance_bundle`.

### `MinimizedGpsSample` (`df-policy::privacy`)
- `quantized_pos: LatLon`: Snapped location grid (`>= 25.0 m`).
- `speed_mps`, `heading_deg`, `bucket_epoch`: Rounded telemetry fields stored solely in volatile bounded ring memory.
