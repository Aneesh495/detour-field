# ADR-012: Real-Time Time-Zone DST Exactness and Written Tariff Reconciliation

- **Status**: Accepted
- **Scope**: `crates/df-core/src/time.rs`, `crates/df-core/src/calendar.rs`, `crates/df-osm/src/tariffs.rs`, `crates/df-sim/src/tariff_audit_matrix.rs`

## Context

Approximating US Pacific time as fixed `-08:00` fails during daylight saving transition Sundays (March spring-forward / November fall-back) and shifts variable SR 520 toll peak boundaries by one hour, producing wrong tariff quotes and illegal turning windows.

## Decision

Compute US Pacific UTC offset (`-28800` PST vs `-25200` PDT) dynamically in `TimeZoneRule::UsPacific::to_local` from second-Sunday-of-March and first-Sunday-of-November transitions, paired with `RegionalCalendar` US Federal/WA holiday detection (weekend toll schedule applies on public holidays). Verify schedules before execution using `reconcile_tariff_cases` against written WSDOT Good To Go! fixtures.

## Consequences

- Prevents 1-hour boundary drift across 07:00 peak toll & school-zone shifts year-round.
- Covered directly in unit tests (`pacific_dst_transitions_are_exact`) and Gate G02 daylight-transition trip cohorts.
