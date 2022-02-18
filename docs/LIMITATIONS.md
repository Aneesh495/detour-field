# Known Limitations and Scope Boundaries

Detour Field is built for lawful, transparent, risk-aware navigation engineering and deliberately enforces strict operational boundaries.

## Scope Boundaries

1. **No Private Enforcement Locations or Personal Surveillance**:
   Real-time individual police unit locations, mobile radar alerts, red-light camera avoidance, and persistent cross-session personal driver tracking are intentionally excluded from every data schema and rejected at ingestion.

2. **Regional Demonstration Corridor Focus**:
   While `df-osm` and `df-core` compile generic OpenStreetMap Overpass/XML extracts and GTFS CSV transit stops, the prepackaged regional demonstration pack (`data/seattle-pack/`) focuses on the Puget Sound Lake Washington corridor (Seattle, SR 520, I-90, I-5 Express, Bellevue, Mercer Island, Bainbridge Ferry). Scaling to continental extracts (`> 50M` edges) would require disk-backed CH/CRP contraction hierarchies rather than in-memory `RoadGraph`.

3. **Empirical Scenario Stationarity Within Departure Windows**:
   `ScenarioEnsemble` correlates nearby edges via an exponential spatial kernel and discrete Student-t / LogNormal shocks conditioned on active agency events. Multi-hour cascading non-equilibrium bottlenecks are modeled separately in `df-sim::corridor_load_sim` (Daganzo CTM wave simulator) rather than inside per-query dynamic traffic assignment equilibrium.

4. **Written Public Tariff Coverage**:
   Dynamic HOT/express lane pricing (e.g. I-405 variable congestion tolls polled live from transponder gantries) is modeled as deterministic schedule bands unless an explicit open dynamic toll API feed is integrated.

5. **Static Vector Tile Rendering Inside Custom Canvas**:
   Offline vector tiles and `MapCanvas` render clean vector polylines, water boundaries, closures, and isochrones offline using bundled pack geometry rather than fetching proprietary external raster tiles.
