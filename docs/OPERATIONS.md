# Operations Guide

This guide covers building, deploying, monitoring, and operating Detour Field locally or on a dedicated host.

## Build and Packaging

```bash
# Build all 10 Rust workspace crates in release mode
cargo build --workspace --release

# Build the production React map workbench
cd web && npm ci && npm run typecheck && npm run build && cd ..
```

## Bootstrap and Metro Pack Inspection

```bash
# Materialize the licensed Puget Sound RegionPack + Z12 offline vector tile pyramid
./target/release/detour bootstrap --out-dir data/seattle-pack

# Verify parsing and snapping of captured live Overpass + WSDOT WZDx data
./target/release/detour check-metro \
  --osm-json data/seattle-pack/raw/seattle_overpass.json \
  --wzdx-json data/seattle-pack/raw/wsdot_wzdx_live.json \
  --out evidence/metro_summary.json
```

## Running the Live Navigation Server

```bash
./target/release/detour serve \
  --pack data/seattle-pack/region_pack.json \
  --web-dist web/dist \
  --port 8790
```

The Axum server binds `0.0.0.0:8790`, serves static UI assets from `web/dist`, and exposes typed JSON endpoints under `/api/v1/*`:
- `GET /api/v1/health`, `GET /api/v1/region`, `GET /api/v1/presets`, `GET /api/v1/audit`
- `POST /api/v1/route`, `POST /api/v1/whatif`, `POST /api/v1/replay`, `POST /api/v1/offroute`
- `POST /api/v1/overlays/ingest`, `POST /api/v1/overlays/diff`, `GET /api/v1/tiles/{z}/{x}/{y}`
- `POST /api/v1/resilience/matrix`, `POST /api/v1/accessibility/audit`, `POST /api/v1/explain/factors`
- `POST /api/v1/privacy/gps`, `POST /api/v1/privacy/purge`, `GET /api/v1/audit/attestation`

## Privacy and Compliance Controls

- Personal location history persistence defaults to disabled (`persist_personal_timeline: false`).
- Incoming telemetry is quantized (`>= 25.0 m`) inside `GpsPrivacyRingBuffer` (max capacity 32 entries) and purged cleanly via `POST /api/v1/privacy/purge`.
- Disk storage and artifact staging respect configured resource caps (`storage_budget_bytes <= 4.5 GB`).

![Offline Degraded Modes](diagrams/08-offline-tile-degraded.svg)
