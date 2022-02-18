# ADR-011: Offline Vector Tile Pyramid and Degraded Nav-Cue Fallback Modes

- **Status**: Accepted
- **Scope**: `crates/df-sim/src/tiles.rs`, `crates/df-sim/src/tile_mvt_encoder.rs`, `crates/df-core/src/crc32_and_varint.rs`

## Context

Bridges, tunnels (SR 99 Tunnel, Mount Baker Tunnel, Mercer Island lids), and rural Puget Sound approaches experience intermittent connectivity or stale external feeds. Navigation must never freeze or fail solely due to offline raster/tile unavailability.

## Decision

Compile a pre-packaged Z12 vector tile pyramid (`OfflineTilePyramid`) alongside every `RegionPack`, plus compact ZigZag + LEB128 MVT command streams (`encode_offline_tile_commands`) with IEEE CRC-32 integrity checksums. When external feeds expire (`ExpiredOverlaysFallback`) or connectivity drops (`OfflineTilesOnly`), `AppState` serves routes over compiled topology, written schedules, local vector tiles, and turn-by-turn `NavCueBundle` instructions.

## Consequences

- Full local map rendering (`MapCanvas`), route planning, and MVT inspection operate cleanly with zero outbound network dependency.
