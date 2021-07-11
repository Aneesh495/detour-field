# Third-Party Data and Software Notices

## Geospatial and Public Incident Data

1. **OpenStreetMap Road Network Data**
   - Source: OpenStreetMap contributors (https://www.openstreetmap.org/copyright)
   - License: Open Database License (ODbL) 1.0 (https://opendatacommons.org/licenses/odbl/1.0/)
   - Attribution: Map data copyright OpenStreetMap contributors.

2. **Work Zone Data Exchange (WZDx) Feed**
   - Source: Washington State Department of Transportation (WSDOT) via US DOT WZDx v4.2 specification (https://www.transportation.gov/av/data/wzdx)
   - License: Creative Commons Zero 1.0 Universal (CC0 1.0) Public Domain Dedication

3. **Regional Toll Schedule Reference**
   - Source: WSDOT SR 520 Toll Rates public schedule reference (used for effective-date and vehicle-class tariff fixtures)

## Software Dependencies

Detour Field builds against open-source Rust crates (primarily MIT / Apache-2.0) and TypeScript/React frontend packages (MIT / ISC). Exact resolved dependency manifests are pinned in `Cargo.lock` and `web/package-lock.json`.
