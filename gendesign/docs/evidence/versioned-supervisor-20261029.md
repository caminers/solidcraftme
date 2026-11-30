# Versioned numerical supervisor, 2026-10-29

The [supervisor specification](../benchmarks/versioned-supervisor.md) now has an
executing service path connecting the immutable request/run registry, selected
Rust Hex8 worker and independent output verifier. This verifies the numerical
lifecycle subrequirements on the recorded Linux environment. Engineering-purpose
registration remains refused, so S2-02/S2-06 and Stage 2 remain open.

The [receipt](../../outputs/stage2-versioned-supervisor-20261029/receipt.json) and
[retained-evidence replay](../../outputs/stage2-versioned-supervisor-20261029/summary.json)
bind 171 source/build files, default and test-hook binaries, probe sources,
catalogs, blob inventories, logs and real execution results. An earlier successful
live run is retained separately before stronger solve-entry sampling was added.

## Implemented path

```sh
gendesign serve-analysis STATE_DIR TRUSTED_ANALYSIS_WORKER TRUSTED_LAUNCHER
```

This explicit configuration enables `analysis_runs: versioned_numerical_verification`.
Plain `serve` retains registration-only behavior. The scheduler holds a separate
exclusive lock, rebuilds its queue projection from immutable history, and claims
one queued generation in an immediate transaction. It retains the exact work order
and execution plan and appends running state before launching work.

Both Linux ELF images are sealed with the existing launch implementation and
retained through reap. A startup handshake lets the supervisor check the actual
worker `/proc` executable digest and inherited address-space/CPU/file limits before
releasing it to parse and solve. The configured worker is trusted; these checks
are not source authentication, dynamic-library provenance, filesystem isolation,
aggregate quotas or a sandbox.

Cancellation, changed head/generation, timeout or scheduler stop kills and reaps
the direct process group using the existing guard and bounded stderr drain. The
versioned worker emits a private progress marker immediately before `solve_block`;
the active cancellation/crash tests wait for that marker and subsequent positive
CPU progress. This identifies solve-entry activity, not a specific CG iteration.

After successful reap, output is independently snapshotted and numerically verified.
A strict supervision receipt binds planned work, observed image/limits, successful
exit and exact output. Each case's original numerical receipt is retained inside
a strict version-2 supervised-case wrapper. Completed evidence, project references,
history and head update commit together, guarded by the exact claimed running
record. There is no wire operation accepting arbitrary completion records.

Completed reads verify the complete history, execution/result bindings, project
ownership, field identities and actual chunk hashes/finite values. Corruption is
refused. Engineering admission stays false; completion means numerical verification
within this explicitly unqualified engineering scope.

## Verified evidence

- **191 default workspace tests and 202 with `exact-jacobian` pass.** Two new
  transaction tests use real verified numerical output to reject publication after
  cancellation/newer generation and to roll back references/head on inconsistent
  supervision. Their supervision values are synthetic test inputs; actual execution
  is established by the separate live runs.
- Workspace all-target Clippy, test-hook service Clippy, formatting and contracts/
  analysis/artifacts wasm compilation pass. The two transaction tests also pass
  with test hooks enabled.
- The default real service/socket completes **two rotated-orthotropic cases** and
  two native-sized generation-2 runs. All **95 native case files** remain identical
  to the retained numerical reference. The worker is `14f5f18d…`, default CLI
  `9d642b09…`, and retained launcher `f07a3f99…`.
- Replacing both disposable worker/launcher source paths after preparation does
  not alter the sealed images used for the orthotropic solve. Actual observed
  worker hashes match the plans; cases share the correct supervision receipt.
- Active native cancellation terminates/reaps the observed worker. Explicit retry
  completes generation 2. Killing the actual service after solve-entry CPU activity
  also terminates the worker; restart records `SERVICE_RESTART` at generation 1,
  and explicit retry completes generation 2. Completed history survives reopen
  unchanged. See the [default live receipt](../../outputs/stage2-versioned-supervisor-20261029/live-receipt.json).
- Real wrong-exit and original Rust oversized-stderr fixtures fail without result
  publication; only 1 MiB of 3 MiB stderr is retained. A 1 ms configured wall limit
  produces `WORKER_TIMEOUT`. Orderly stop reaps an active native worker, records
  `SCHEDULER_STOP`, and permits a successful generation-2 retry. See
  [error/stop controls](../../outputs/stage2-versioned-supervisor-20261029/errors-receipt.json).
- An explicitly compiled **test-hooks CLI** pauses after the completed head update
  and reference inserts but before commit. A separate socket read still sees
  running state. Killing that service rolls back completion and references;
  recovery records failure, and staged evidence remains inaccessible through the
  project artifact API. Retry completes generation 2. This proves the actual
  transaction boundary, not a status simulation. See the
  [pre-commit crash receipt](../../outputs/stage2-versioned-supervisor-20261029/publish-crash-receipt.json).
- Deliberate completed-field corruption is refused, then restoring original bytes
  restores the exact completed status. The final default catalog has three requests,
  three heads, fifteen immutable run records, zero queued entries and zero legacy/
  research jobs.

## Remaining requirements

This is an executing **numerical-verification** path. It still refuses engineering
prediction, and does not qualify captured geometry, boundary transfer or physical
material/process applicability. Complete those admission contracts and public
execution/evidence schemas, preserve the real recipe/raw-measurement lineage, then
exercise the qualified request path. The numerical-runtime qualification suite
must be rerun on the final selected artifacts; native parity alone is not the full
constitutive/solve/refinement qualification program.

Host controls, field interpretation, portable exact historical export, current-source
full host CI and fresh build/runtime/distribution qualification remain required.
Earlier full host CI/build/native evidence applies to its retained baseline.

Per-process solver caps do not cap the entire service or aggregate disk usage.
Verification runs in the service, with wall checks around execution/verification;
it and publication are not preemptive real-time tasks. Unreferenced staged blobs,
partial attempts and snapshots after a crash still need a reclamation policy.
Corrupt immutable history/evidence fails closed, including at startup. These
limitations remain explicit rather than being counted as engineering acceptance.
