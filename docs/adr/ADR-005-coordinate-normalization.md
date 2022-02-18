# ADR-005: Coordinate Frame Normalization Prior to Spatial Indexing and Snapping

- **Status**: Accepted
- **Scope**: `crates/df-core/src/geo.rs`, `crates/df-overlay/src/normalize.rs`

## Context

External feeds arrive in mixed coordinate frames (WGS84 `[lon, lat]`, Web Mercator `EPSG:3857` meters, or local tangent ENU meters) and occasionally contain swapped axes, `NaN`, or out-of-range coordinates. Feeding unnormalized points directly into edge snapping produces silent projection errors across bridges and water bodies.

## Decision

Require explicit `CoordFrame` tagging on ingress and normalize all external points via `normalize_external_point` and `TangentProjector` into validated WGS84 `LatLon` before R-tree or grid lookups. Coordinate bounds (`[-90, 90]`, `[-180, 180]`) and finiteness are enforced in `LatLon::new`, returning typed `CoordinateOutOfBounds` errors cleanly.

## Consequences

- Prevents silent lat/lon transposition bugs between GeoJSON `[lon, lat]` and internal WGS84 `(lat, lon)`.
- Enables high-precision local meter distance and turn-deflection angle checks around the regional pack origin.
