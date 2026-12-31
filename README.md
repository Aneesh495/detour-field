# Detour Field

Lawful, uncertainty-aware navigation and dynamic detour workbench built in Rust with an interactive React canvas UI.

![System Architecture](docs/diagrams/01-system-architecture.svg)

## Overview

Detour Field models real-world road navigation where network legality, toll tariffs, work-zone closures, and correlated congestion uncertainty evolve across departure times:

- **Strict Revision Separation**: Compiles immutable spatial clips (`SpatialClip`) and edge-expanded road graphs (`RoadGraph`) separately from expiring event-time feeds (`OverlayRevision`), keying cached routes strictly by `(graph_sha256, overlay_sha256)`.
- **Time-Dependent Multi-Objective Edge Search**: Handles OSM conditional turn restrictions with HOV/transit exceptions, conditional reversible lanes (`I-5 Express`), written time-of-day bridge tolls (`SR 520` and `SR 99`), Puget Sound ferry sailings, bounded non-FIFO staging waits, wheelchair grade limits, and heavy-truck physical clearances.
- **Correlated Travel-Time Distributions**: Evaluates spatially correlated congestion shocks (`ScenarioEnsemble` via Cholesky factorization + Student-t/LogNormal draws) to score routes by `P10`/`P50`/`P90`/`CVaR_90`, missed-arrival deadline risk, official tolls, and propulsion energy.
- **Causal Evaluation and Anti-Churn Guidance**: Enforces `known_at <= eval_epoch` visibility during historical trip replays, applies driving hysteresis (`min_gain >= 120s`, `cooldown >= 180s`) unless blocked by a closure, and supports one-click GPS privacy buffer quantization + purge.
- **Lawful Feed Boundary**: Strictly rejects private enforcement locations, speed traps, and personal tracking metadata (`ErrorCode::PolicyRejectedEnforcement`, HTTP `422`), verified independently alongside 6 semantic negative controls.

### Portfolio Distinction

These projects share road-network foundations but address different workflows:
- [Rhumb](https://github.com/Aneesh495/rhumb) combines hierarchical road routing, noisy GPS map-matching, spatial indexing, and vector-tile encoding.
- [Polaris](https://github.com/Aneesh495/polaris) combines road routing with public-transit timetables, traffic equilibrium, and constrained fleet logistics.
- Detour Field focuses on time-dependent route legality and uncertainty: edge-expanded conditional turns, published toll tariffs, work-zone overlays, causal historical replay, and risk-aware detour decisions.

## Quick Start

### Prerequisites
- Rust toolchain (`1.85+` / stable Cargo)
- Node.js `20+` and `npm`
- Graphviz `dot` (for regenerating `.dot` diagrams)

### 1. Build Backend CLI and Web Workbench

```bash
cargo build --workspace --release
cd web && npm ci && npm run build && cd ..
```

### 2. Bootstrap Regional Seattle Pack & Run Boundary Alternation Demo

```bash
# Materialize the licensed Seattle region pack (OSM ODbL + WSDOT WZDx CC0)
./target/release/detour bootstrap --out-dir data/seattle-pack

# Run SR 520 vs I-90 07:00 PST peak toll + WZDx work-zone alternation demo
./target/release/detour demo --run-id first-demo --out-dir evidence/first-demo
```

### 3. Run Acceptance Campaign, Independent Verification, and Negative Controls

```bash
# Executes Gates G01 (>= 50k exhaustive oracle checks), G02 (>= 5k causal replays), and G03..G06
./target/release/detour acceptance --out-dir evidence/acceptance

# Independent recomputation & tariff verification (must reject all 6 mutated negative controls)
./target/release/detour verify --bundle evidence/acceptance --out evidence/acceptance/verification_report.json
./target/release/detour neg-controls --bundle evidence/acceptance --out evidence/acceptance/negative_controls.json
```

### 4. Launch the Interactive Map & Route Workbench

```bash
./target/release/detour serve --pack data/seattle-pack/region_pack.json --web-dist web/dist --port 8790
```

Open `http://127.0.0.1:8790` in your browser to inspect:
- Two-route **SR 520 vs I-90 Boundary Alternation** across the 05:30 - 09:30 PST departure slider
- Multi-factor detour attribution waterfalls, P10/P90/CVaR quantiles, and Brier/ROC curves
- N-1 corridor bridge outage stress matrix, CTM shockwave waves, junction swept-path audit, offline Z12 vector tiles, and GPS privacy purge controls

## Documentation Index

- [Architecture Overview](docs/ARCHITECTURE.md)
- [Data Sources & Licensing](docs/DATA.md) & [Data Dictionary](docs/DATA_DICTIONARY.md)
- [Operations Guide](docs/OPERATIONS.md) & [Incident Runbook](docs/RUNBOOK.md)
- [Performance & Resource Budgets](docs/PERFORMANCE.md) & [Known Limitations](docs/LIMITATIONS.md)
- [Architecture Decision Records (12 ADRs)](docs/adr/ADR-001-edge-expanded-search.md)
- [Source-Linked Walkthroughs](docs/walkthroughs/01-boundary-alternation.md):
  - [01: SR 520 vs I-90 Boundary Alternation](docs/walkthroughs/01-boundary-alternation.md)
  - [02: Edge-Expanded Search & Brute-Force Oracle Parity](docs/walkthroughs/02-edge-expanded-oracle.md)
  - [03: Lawful Feed Policy, Causal Replay & Privacy Controls](docs/walkthroughs/03-policy-and-privacy.md)
  - [04: Independent Verifier, Negative Controls & Web Workbench](docs/walkthroughs/04-verification-and-workbench.md)
- [Third-Party Data Notices](THIRD_PARTY_NOTICES.md)

## License

Code is released under the [MIT License](LICENSE). Bundled OSM road topology is licensed under ODbL 1.0 and WSDOT WZDx feeds under CC0 1.0; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
