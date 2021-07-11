# Detour Field

Detour Field is a lawful navigation engine, arrival-risk analyzer, and interactive map workspace for driving under time-dependent road restrictions, variable bridge tolls, and correlated work-zone disruptions.

Rather than optimizing a single static travel-time average, Detour Field separates the spatial road clip, compiled edge-expanded topology, and expiring event-time overlays. Routes are evaluated over correlated travel-time scenarios with explicit toll caps, vehicle and accessibility constraints, non-FIFO waiting policies, and driving-stability hysteresis.

## Quick Start

```bash
# Build the Rust workspace
cargo build --workspace --release

# Bootstrap the licensed Seattle regional pack (OSM ODbL + WSDOT WZDx CC0)
make bootstrap

# Run the live two-route alternation demo and verification
make demo
make verify

# Launch the interactive map UI and API server
make serve
```

## Core Subsystems

- `crates/df-core`: Versioned configuration, coordinate normalization, vehicle and wheelchair constraints, and time-window primitives.
- `crates/df-policy`: Lawful feed validation, source metadata checks, anti-enforcement attribute rejection, and local-only GPS privacy ring buffer.
- `crates/df-osm`: OpenStreetMap topology, turn restriction relations, reversible lanes, school windows, ferry timetables, and toll schedule compiler.
- `crates/df-overlay`: US DOT WZDx v4.2 and official closure ingestion, coordinate snapping, duplicate resolution, and TTL expiration.
- `crates/df-uncertainty`: Spatially correlated travel-time scenario ensembles, arrival quantiles, and missed-deadline risk estimation.
- `crates/df-search`: Time-dependent edge-expanded multi-label search, exhaustive brute-force oracle, revision-keyed cache, and detour explanations.
- `crates/df-sim`: Causal `known_at` trip replay, adversarial disruption scenarios, offline tile pyramid encoder, and turn-by-turn nav cue fallback.
- `crates/df-verify`: Acceptance gates (`G01` through `G06`), independent digest recomputation, and semantic negative controls.
- `crates/df-server`: HTTP API and static web asset host.
- `crates/df-cli`: Unified `detour` CLI entrypoint.
- `web/`: TypeScript, React, and HTML5 Canvas map interface with what-if departure slider, toll breakdown, and offline fallback.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Data Contracts](docs/DATA.md) and [Data Dictionary](docs/DATA_DICTIONARY.md)
- [Operations](docs/OPERATIONS.md) and [Runbook](docs/RUNBOOK.md)
- [Limitations](docs/LIMITATIONS.md)
- [Architecture Decision Records](docs/adr/)
- [Walkthroughs](docs/walkthroughs/)

## License and Attribution

Code is licensed under the [MIT License](LICENSE). Map and incident fixtures use attributed OpenStreetMap data (ODbL 1.0) and US DOT / WSDOT WZDx public feeds (CC0 1.0). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
