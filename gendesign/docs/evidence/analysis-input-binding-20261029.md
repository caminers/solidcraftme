# Input/profile binding and live service checks, 2026-10-29

The [specified input-binding seam](../benchmarks/analysis-input-binding.md) is now
implemented in [request_binding.rs](../../crates/analysis/src/request_binding.rs)
and exposed through both the CLI and project-scoped service. This advances S2-02
and the production integration path; S2-02 and Stage 2 remain incomplete.

The [receipt](../../outputs/stage2-analysis-input-binding-20261029/receipt.json)
records checks and identities. A [retained-evidence replay](../../outputs/stage2-analysis-input-binding-20261029/summary.json)
verifies the source snapshot, executable hashes, logs, native fixture, live service
results and schema. It checks recorded evidence; it does not rerun tests or solves.
All 153 root source/build files and both exercised development executables are
retained. The fixture probe's 78 registry package identities match the root lock.

## Implemented behavior

The checker first binds the exact revision and request. It verifies actual input
and profile byte lengths and SHA-256 before recursive duplicate-free typed parsing.
It checks the typed mesh digest, solver-case names/order, captured material card,
process and material axes, then compares every input tensor parameter with the
existing material assessor's output. It rejects recorded process/envelope
mismatches and performs the existing bounded block-study numerical input screen.
This includes sampled Jacobian, topology, constraint, rigid-mode and load checks;
it does not prove global injectivity or CAD/boundary correspondence.

```sh
gendesign check-analysis-inputs REQUEST_JSON REVISION_JSON INPUT_JSON PROFILE_JSON
```

The read-only `analysis_check_inputs` service operation accepts a project ID,
typed versioned request and exact input/profile byte arrays. It resolves the
revision through project-scoped storage and rechecks captured source artifact
bytes. Its capability explicitly says `read_only_binding_not_admission`. Neither
surface creates a job or grants engineering admission. The shared client gives
this bounded numerical input operation the existing 180-second preparation
response timeout; this is a client observation limit, not a server CPU cap.

Reports preserve provisional calibration status, material limitations and inferred
constants. They explicitly list unverified geometry, boundary-transfer, physical
applicability and execution/result requirements. Request evidence descriptors and
reviewer labels are not trusted qualification.

## Verification

- **175 default workspace tests and 186 with `exact-jacobian` pass.** Seven new
  tests cover isotropic/rotated-orthotropic binding, stale descriptors, recursive
  duplicate metadata, coherently rehashed substitutions, invalid material and
  numerical inputs, outside-envelope refusal and provisional claimed review.
- Workspace all-target Clippy with warnings denied, contracts/analysis wasm
  compilation and workspace formatting pass. The wire schema retains required
  explicit nullable conditions and engineering-purpose evidence rules.
- The offline checker passes on the retained native synthetic study with
  **117,649 nodes and 110,592 cells**, keeping its exact `67ccb136…` mesh digest.
- A freshly started real service captures the original native source/surface/map,
  then checks the new request through its actual Unix socket. Five controls refuse
  outer-project substitution, cross-project revision access, a stale revision
  digest and coherently rehashed tensor/card substitutions.
- Complete logical catalog rows and all blob identities match before/after the
  checks: no job, candidate or result is written. After service restart, deliberate
  source-blob corruption is refused as `ARTIFACT_CORRUPT`; original test source
  bytes are restored. See the [live receipt](../../outputs/stage2-analysis-input-binding-20261029/live-receipt.json).

The first live attempt passed positive/negative binding checks but its restart
harness mistook the stopped service's stale socket for readiness. That
[failure is retained](../../outputs/stage2-analysis-input-binding-20261029/attempt1-stale-socket/status.json).
Readiness now retries refused/missing sockets while checking the actual process;
the complete fresh rerun passes. No application refusal threshold was changed.

## Remaining scope

These are root development/workspace and socket checks. Earlier reproduced host
binaries, full host CI and native screenshots still prove their retained baseline
source, not these additions. Deployed numerical/runtime binaries remain unchanged.
No new solve, current-source full host CI/build, host UI exercise or physical
qualification is claimed.

Production request/run persistence, scheduler/worker/result-evidence integration
and verified geometry/boundary/material admission remain required. The physical
recipe/raw-data lineage and complete dependency/distribution assessment remain
original Stage 2 requirements. This read-only seam is not the finished workflow.
