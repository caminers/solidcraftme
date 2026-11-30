# Analysis contract foundation, 2026-10-29

The selected Rust Hex8 path now has versioned request, operating-condition,
declared-envelope, run-state and per-case result-evidence contracts. This is
partial S2-02 implementation. Stage 2 and S2-02 remain open.

The [specification](../benchmarks/production-analysis-contracts.md) precedes the
checks; the [receipt](../../outputs/stage2-analysis-contracts-20261029/receipt.json)
records source, executable, schema and log identities. Implementation is in
[analysis_contract.rs](../../crates/contracts/src/analysis_contract.rs); generated
schemas are under [schemas/analysis/v1](../../schemas/analysis/v1/).

Requests bind the exact canonical revision, process, mesh and input/profile
descriptors, explicit material axes and ordered solver-case mappings. Each solver
case pairs a captured load with a captured support; region roles and force/fixed
DOF masks must agree. This preserves the existing native study semantics rather
than treating its support boundary as a separate solver case. Artifact references
remain untrusted inputs until service verification.

Rate and humidity require explicit numbers or null. Engineering-prediction
requests require known values and all three geometry/material/boundary evidence
references. References and known conditions do not establish qualification.
Declared-envelope checks retain unknowns, prioritize outside bounds, and never
grant admission. Run transitions fence generations and execution descriptors;
completed records are immutable. Result evidence binds ordered cases, mesh,
request, execution and exact canonical completion bytes without a hash cycle.

The bounded offline command is:

```sh
gendesign validate-analysis-request REQUEST_JSON REVISION_JSON
```

It rejects duplicate JSON keys, unsupported versions, unknown fields, oversized
or nonregular files and leaf symlinks, and checks request/revision binding. It
reports `analysis_admitted: false` and `qualification: "not_evaluated"`. It does
not read the referenced input/profile/evidence bytes or authenticate a run.

Validation passed:

- 17 contracts tests, including eight new contract tests; 43 service and three
  CLI tests, all against the root locked dependencies in an isolated target.
- Warnings-denied Clippy for these crates and all their targets, contract wasm
  compilation, and workspace formatting.
- All five JSON schemas checked; a valid request and 23 CLI refusal controls.
  Cross-field rules such as frame orthogonality, boundary resolution and state
  transitions require the Rust checks in addition to JSON Schema.
- A [native-derived fixture](../../outputs/stage2-analysis-contracts-20261029/fixture/receipt.json)
  retains the exact 110,592-cell mesh digest `67ccb136…` and the synthetic native
  study's `desktop` load/support pairing. Its mathematical input/profile artifacts
  are newly constructed for contract checking. No new solve or physical
  qualification is claimed. The standalone fixture probe has its own retained
  lockfile; production checks use the root lockfile.

The earlier 9,526-test full host CI, two reproduced host builds and native
workflow remain valid for their retained baseline snapshot. Root contract/CLI
source has now changed; those earlier checks do not cover these additions. The
[historical host audit](../../outputs/stage2-clean-host-build-20261028/audit/summary.json)
now verifies the immutable snapshot and separately reports changed canonical
build inputs. Deployed worker, launcher and CLI artifacts and their previous
numerical qualification identities remain unchanged.

Next work is actual artifact/profile semantic verification, service storage and
admission, scheduler/worker/evidence integration and host consumption, followed by
fresh integrated build/runtime verification. Qualified native geometry, boundary
transfer, physical recipe/raw-measurement lineage and complete dependency/
distribution assessment remain original requirements; contract shape checks do
not satisfy them.
