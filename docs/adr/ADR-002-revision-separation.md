# ADR-002: Strict Separation of Spatial Clip, Road Graph Revision, and Overlay Revision

- **Status**: Accepted
- **Scope**: `crates/df-osm/src/clip.rs`, `crates/df-osm/src/compiler.rs`, `crates/df-overlay/src/revision.rs`, `crates/df-search/src/cache.rs`

## Context

Mixing ephemeral external work-zone/incident feeds directly into base map storage causes stale cached routes whenever an overlay expires or a road clip is rebuilt, and makes provenance hashing impossible.

## Decision

Enforce a three-layer immutable hierarchy:
1. `SpatialClip` holds raw licensed OSM extracts plus bounding polygon (`clip_sha256`).
2. `RoadGraph` compiles topology, turn arcs, tariffs, and ferry timetables against `clip_sha256` (`graph_revision_sha256`).
3. `OverlayRevision` validates, snaps, deduplicates, and filters live event-time feeds against a specific `eval_epoch` and `graph_revision_sha256`, yielding `overlay_revision_sha256`.

`RevisionRouteCache` keys every cached route response on `(graph_revision_sha256, overlay_revision_sha256, origin, dest, departure_bucket, constraints_sha256)`.

## Consequences

- Expired overlays or graph updates automatically invalidate affected cache entries without manual cache flushing.
- Full causal replay can recompile `OverlayRevision(t)` at arbitrary historical epochs without touching `RoadGraph`.
