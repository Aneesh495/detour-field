# Data Sources, Licensing, and Provenance

Detour Field relies exclusively on openly licensed geographic infrastructure and official public traffic feeds. Every raw snapshot committed into `data/seattle-pack/raw/` carries verifiable attribution and machine-readable license metadata.

## Primary Regional Datasets (Puget Sound / Lake Washington)

1. **OpenStreetMap Road Network Extract** (`data/seattle-pack/raw/seattle_overpass.json`)
   - **Source**: Overpass API query inside Seattle / Bellevue / Mercer Island Lake Washington bounding box (`[47.55, -122.40, 47.68, -122.15]`).
   - **Contents**: 21,670 nodes, 5,556 ways, and 1,419 restriction relations covering I-5 Mainline and I-5 Express reversible lanes, SR 520 Bridge, I-90 Floating Bridge, SR 99 Tunnel, and connecting arterial feeders.
   - **License**: Open Database License (ODbL 1.0). Required attribution retained in `RegionPack.attribution` and [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md).

2. **Washington State DOT Work Zone Data Exchange (WZDx v4.2)** (`data/seattle-pack/raw/wsdot_wzdx_live.json`)
   - **Source**: WSDOT official public Work Zone feed (`https://wzdx.wsdot.wa.gov/api/v4/WorkZoneFeed`).
   - **Contents**: 368 live state highway work-zone GeoJSON features including geometry, direction hints, `start_date`, `end_date`, `vehicle_impact`, and road descriptions.
   - **License**: Creative Commons Zero (CC0 1.0 Public Domain Dedication).

3. **Written WSDOT Toll & Ferry Tariff Schedules** (`crates/df-osm/src/tariffs.rs`, `crates/df-osm/src/ferry_gtfs.rs`)
   - **Contents**: Time-of-day variable weekday and weekend/holiday toll bands for SR 520 Bridge (`$2.45` pre-07:00 shoulder, `$4.50` peak, Good To Go! vs Pay By Mail surcharge) and SR 99 Tunnel, plus Puget Sound ferry schedules.
   - **Verification**: Cross-checked automatically at verification time by `reconcile_tariff_cases` against written test schedules.

## Explicitly Prohibited Data Classes

As enforced by [ADR-004](adr/ADR-004-enforcement-exclusion.md) and verified continuously in `df-policy`:
- Private police locations, speed traps, hidden radar pins, ALPR bypass hints, or personal tracking metadata are strictly excluded from all schemas and rejected with HTTP `422` (`PolicyRejectedEnforcement`).
- Non-open scraped proprietary probe feeds or undated/expired overlays cannot enter routing evaluation.
