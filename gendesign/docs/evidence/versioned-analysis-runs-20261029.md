# Versioned request/run persistence, 2026-10-29

The [versioned lifecycle specification](../benchmarks/versioned-analysis-lifecycle.md)
now has a durable service implementation in
[analysis_runs.rs](../../crates/service/src/analysis_runs.rs). This is required
groundwork for the selected solver path, not completed S2-06 or Stage 2.

The [receipt](../../outputs/stage2-versioned-runs-20261029/receipt.json) and
[retained-evidence replay](../../outputs/stage2-versioned-runs-20261029/summary.json)
bind 157 source/build files, executed development binaries, exact stored artifacts,
catalog files, test logs and real socket results. Older numerical/native runtime
artifacts remain unchanged.

## Behavior

`analysis_register` validates the actual captured revision and input/profile bytes
before storing a canonical request and initial generation-1 queued run. The request
UUID is a project-scoped idempotency key: an exact repeat returns the same run;
changed request bytes under that key are refused. Exact original input/profile
bytes remain digest-addressed and project-referenced.

Only numerical-verification purpose can register. Engineering-prediction purpose
is refused as `ANALYSIS_ENGINEERING_ADMISSION_UNAVAILABLE`, even with structurally
valid caller-supplied evidence references. The capability and all responses declare
`versioned_registration_no_execution`, `execution_available: false`, and admission
false. No scheduler or worker is started by registration.

The service retains immutable complete run records with a latest-record projection.
Reads verify the request, captured source artifacts, input/profile identities,
project references and complete contiguous history, including contract-valid
successors and exact projection/head identity. Ordinary SQL update/delete of the
request registry and history is refused by triggers. This is local integrity
checking, not authentication.

`analysis_status`, `analysis_cancel` and `analysis_retry` operate within project
scope. Cancel/retry require an expected generation. Cancellation is idempotent;
retry advances a cancelled/failed run by exactly one generation. Immediate
transactions and a head-digest comparison fence concurrent/stale callers. The
request registry permits 128 runs per project; history is bounded to 512 records,
with space reserved to terminate/recover attempts before more work is accepted.

Recovery journals a failed state for a running record at its existing generation;
explicit retry then advances the generation. There is no wire operation accepting
an arbitrary running/completed record. Completion publication is explicitly
refused until actual result/evidence verification is implemented.

## Verification

- **184 default workspace tests and 195 with `exact-jacobian` pass.** Nine new
  lifecycle tests cover idempotency/conflicts, project isolation, concurrent
  cancel/retry, reopen/recovery, stale internal worker transitions, immutable
  triggers, old-history/input corruption, missing references, refusal of
  descriptor-only completion, the 128-registration cap and a 510-record terminal
  history at the retry limit. Rejected additional work publishes no new blobs.
- Workspace all-target warnings-denied Clippy, contracts/analysis wasm compilation,
  formatting and eight wire-schema checks pass.
- A real fresh service/socket run registers the original native-derived
  **110,592-cell** synthetic input. Repeated registration returns the same run;
  a changed request ID payload and an engineering request are refused. Cancel,
  exact repeated cancel and retry produce queued/1 -> cancelled/1 -> queued/2.
  Stale cancellation and cross-project status/artifact access are refused.
- Three exact history artifacts survive real service restart and are retrieved
  through the project-scoped artifact operation. Corrupting the earlier record
  is refused on status read and during startup recovery; restoring its original
  bytes restores the exact history. Four direct catalog update/delete attempts
  are refused. The retained catalog contains one registration, one head, three
  records, and zero legacy/research jobs or candidates. See the
  [live receipt](../../outputs/stage2-versioned-runs-20261029/live-receipt.json).

Running-state recovery tests use explicit synthetic internal execution records.
The live test proves registration/control/reopen, not real worker execution or
worker-crash recovery in this new path. It does not replace the existing separately
recorded research worker lifecycle evidence.

## Remaining work

Wire the versioned run path to the isolated process supervisor and the selected
solver worker, verify actual execution identity/resources, and atomically publish
verified per-case fields and result evidence with cancellation/restart fencing.
Then exercise those records in the host and portable historical export. Verified
geometry/boundary/material admission, physical recipe/raw-data lineage and the
complete dependency/distribution assessment remain original requirements.

The current source has workspace/socket checks, not a fresh full integrated-host
CI/build/native UI run. Earlier full host CI and reproduced binaries continue to
prove only their retained baseline. No acceptance gate is closed by this persistence
increment alone; Stage 2 remains incomplete.
