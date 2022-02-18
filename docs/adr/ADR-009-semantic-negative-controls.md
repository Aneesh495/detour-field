# ADR-009: Independent Verifier Recomputation and Semantic Negative Controls Over Hash-Only Checks

- **Status**: Accepted
- **Scope**: `crates/df-verify/src/verifier.rs`, `crates/df-verify/src/neg_controls.rs`, `crates/df-verify/src/hash_chain_audit.rs`

## Context

A verifier that only checks `bundle.bundle_sha256 == canonical_sha256(bundle)` cannot catch semantic tampering or logic bugs if an attacker or buggy generator modifies claims and recomputes the ordinary hash.

## Decision

`verify_acceptance_bundle` independently checks schemas, invariants, tariff reconciliations (`reconcile_tariff_cases`), oracle parity thresholds, AND recomputes decisive Gate G03 boundary alternation + closed-bridge failure outcomes directly from `RegionPack`. Furthermore, `run_semantic_negative_controls` synthesizes 6 mutated bundles with recomputed valid hashes and asserts every mutant is rejected.

## Consequences

- Guarantees tamper-resistance across both data serialization and semantic routing assertions.
- Passing `verify` requires both real evidence checks and rejection of all 6 negative controls.
