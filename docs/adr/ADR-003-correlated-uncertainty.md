# ADR-003: Spatially Correlated Scenario Ensembles Over Point Estimates

- **Status**: Accepted
- **Scope**: `crates/df-uncertainty/src/correlation.rs`, `crates/df-uncertainty/src/ensemble.rs`, `crates/df-uncertainty/src/metrics.rs`

## Context

Point-estimate (mean or free-flow) routing systematically under-predicts missed-arrival risk along correlated bottlenecks such as Lake Washington bridge approaches and work-zone merges. Treating edges as independent shocks understates sum variance along multi-segment corridors (`Var(Sum X_i) = Sum Var(X_i) + 2 Sum Cov(X_i, X_j)`).

## Decision

Generate deterministic scenario ensembles (`ScenarioEnsemble`) using exponential spatial correlation kernels factored via Cholesky decomposition (`L * L^T = Cov`), combined with Student-t copula heavy tails and shifted log-normal segment durations. Route search scores paths by scalarized expected+quantile travel time, official tolls, missed-arrival probability relative to `desired_arrival_epoch`, and propulsion energy.

## Consequences

- Variance across adjacent bridge spans compounds realistically instead of averaging out.
- Route outputs expose `P10`, `P25`, `P50`, `P75`, `P90`, `P95`, `CVaR_90`, and `missed_arrival_prob`, directly verified against baselines in Gate G02 and Brier/ROC calibration diagnostics.
