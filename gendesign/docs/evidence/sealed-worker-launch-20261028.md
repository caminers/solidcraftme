# Sealed Linux worker launch and numerical continuity

Recorded 2026-10-28, Los Angeles working day. **Linux ELF worker launches now use
immutable snapshots rather than re-resolving the hashed source path.** Real
container, native desktop, server-crash/retry and active-cancel exercises pass.
This closes the specific hash-to-exec path race for the recorded ELF launch chain;
it does not close S2-06 or complete Stage 2.

The [combined audit](../../outputs/stage2-sealed-worker-audit-20261028/summary.json)
binds the source, build, package, tests and execution receipts below.

## Execution boundary

[WorkerImage](../../crates/service/src/worker_image.rs) reads at most 64 MiB from
an opened regular file. On Linux, ELF input is copied into an executable memfd;
write, growth, shrink and further-seal restrictions are installed and checked.
The source inode must pass an effective execute-permission check through its open
file descriptor. A denied source or failed executable-memfd/sealing operation
fails the attempt; there is no mutable-path fallback for an ELF image.

The supervisor retains a close-on-exec descriptor until the child has been reaped.
Both a direct worker and an optional ELF launcher are started through the
supervisor's descriptor paths. The launcher receives the sealed worker descriptor
path, not the original source path. No descriptor needs to remain inherited in
the launched process. Replacing the original worker or launcher pathname after
snapshotting cannot substitute its executable bytes. Deterministic controls
replace both original programs with a failing executable, prove that the sealed
chain still succeeds, and refuse writes, truncation and growth of the snapshots.
Non-executable sources, invalid/oversized files and malformed observation records
also have refusal controls.

Interpreter scripts and non-Linux launches retain the explicitly weaker legacy
path-observation scope. An interpreter launcher also prevents the record from
claiming a wholly sealed ELF chain. Source origin, the ELF interpreter, dynamic
libraries, environment and an untrusted host are outside the snapshot guarantee.
This is a trusted-worker execution mechanism, not a security sandbox.
[Linux's executable-memfd policy](https://docs.kernel.org/userspace-api/mfd_noexec.html)
applies; a kernel that prohibits these snapshots is not bypassed. The observed
reference kernel is Linux 6.14; no older-kernel portability claim follows.

The additive observation status is `sealed_elf_snapshot`, with
`execution_binding: linux_sealed_memfd`, worker digest/size and optional ELF
launcher digest/size. `authenticated` is always **false**. The record is validated,
persisted, exported and surfaced in verified summaries. A failed attempt may have
a prepared-snapshot record; the record alone does not prove a completed execution.
Historical path observations remain readable. Older clients without the new shape
support may reject new bundles and should be rebuilt.

## Build and mathematical identities

The [isolated release build](../../outputs/stage2-runtime-build-sealed2-20261028/receipt.json)
produced these new identities:

| Program | SHA-256 |
|---|---|
| Worker | `14f5901d5a5f17833dfddc73042d67dc603ce7852237a8775c6319dd94d0f205` |
| Launcher | `c85e6e6013f561d4d6910abaa5b3c2c0559fbdc93df9a146bf99ef9c3a716c99` |
| CLI | `0e6c5b98b74c61be186028e0d529e968bf9e789c2b5c872cb1fa1e0232c3dcff` |

Five workspace Rust files differ from the prior exact-feature build: the
observation validator, service module registration, worker runner, new snapshot
module and summary status handling. Constitutive, assembly, solver, worker-program
and numerical field-import sources and all Cargo files are unchanged. Shared
contract compilation nevertheless changed the worker's executable bytes, so the
prior binary identity was not carried forward by assumption.

The original worker `fbf48039…` and verifier `c1079876…` remain untouched. The new
worker passes the full [1,734-case constitutive sweep](../../outputs/stage2-benchmarks/sealed-constitutive-20261028/receipt.json),
including the original sample identity, supplemental quarter turn and refusal
controls. The [analytic/rank/material suite](../../outputs/stage2-benchmarks/sealed-solve-suite-20261028/suite.json),
[independent non-affine fields/energy](../../outputs/stage2-benchmarks/sealed-nonaffine-20261028.json),
[numeric parser controls](../../outputs/stage2-benchmarks/sealed-nonfinite-20261028/receipt.json),
[tiny-load refusals](../../outputs/stage2-benchmarks/sealed-tiny-refusal-20261028.json)
and [load-cancellation accounting](../../outputs/stage2-benchmarks/sealed-force-cancellation-20261028.json)
also pass with the frozen verifier.

A separately retained [exact-byte replay](../../outputs/stage2-benchmarks/sealed-replay-20261028/receipt.json)
runs 16 accepted studies: six MFEM-comparison studies containing twelve frame/load
cases, six native mm/m studies and four fine-prism studies through 110,592 cells.
All **412 scientific output files** are byte-identical to their retained accepted
outputs, and the frozen importer verifies every study. This preserves the existing
independent-reference, unit, force/moment and fine-refinement results for those
identical inputs/results on the new worker. It is not a new MFEM calculation,
new native unit capture or independent physical validation. Original reference,
geometry and material limitations remain in force; no numerical limit was relaxed.

Actual Rust/Cargo source files, their before/after hashes and the execution-time
build driver are retained in the final build directory. The combined audit rechecks
those files against current sources. Original deterministic launch-test fixtures
are compiled from local Rust source; initial system-program fixture controls are
superseded. This test-only revision preserved worker and launcher bytes but changed
the CLI hash, so container, desktop and active recovery/cancel exercises were
repeated on the final CLI as well. Prior candidate builds and receipts remain
retained. Local logs and hashes do not independently authenticate a compiler or
build.

## Real lifecycle and host evidence

The [new source-bound package](../../outputs/stage2-research-runtime-sealed2-20261028/README.md)
passes the [package integrity/build/feature controls](../../outputs/stage2-benchmarks/sealed2-package-smoke-20261028.json).
Its [pinned clean Ubuntu 24.04 container run](../../outputs/stage2-benchmarks/sealed2-ctr-20261028/receipt.json)
requires both worker and launcher snapshot hashes to match the build record.
Preparation, idempotent submission, all three fields, restart and identical
historical export pass on the same host kernel.

The [real socket recovery exercise](../../outputs/stage2-benchmarks/sealed-recovery3-20261028/receipt.json)
observes an active sealed worker, kills the actual server, confirms child exit,
checks automatic startup interruption, retries the same frozen input, and verifies
the completed export still carries sealed scope. A second active job is cancelled
and reaped, its export is refused, and terminal states survive another restart.
This supplies real lifecycle evidence for the new execution path; broader
production containment and provenance qualification remain open.

The [final native desktop exercise](../../outputs/stage2-benchmarks/sealed-desktop4-20261028/receipt.json)
passes actual capture/guarded preparation/solve, app close/reopen, all field
quantities and historical export, with 11.33 ms p95 control latency in its twelve
active-solve samples. Reviewed [summary](../../outputs/stage2-benchmarks/sealed-desktop4-20261028/summary.png)
and [field](../../outputs/stage2-benchmarks/sealed-desktop4-20261028/field.png)
screenshots show the new snapshot labels, wrapped complete hashes, unauthenticated
scope and revision/field context. This is control-channel/Xvfb evidence, not manual
user acceptance. Eight pending locales carry explicit English fallback text;
reviewed translations remain outstanding.

Validation passes 9 contract, 34 artifact and 41 service library tests, three native
UI tests, targeted strict Clippy, formatting, portable artifact WebAssembly check,
native `ci` profile build, i18n and sorted-list checks. The host patch, overlay,
lockfile copy and receipt were regenerated against the unchanged pinned archive;
the [fresh 100-file install/refusal check](../../outputs/stage2-benchmarks/sealed-host-final-install-20261028.json)
passes. Full upstream CI was not rerun. The [maintenance record](../upstream-sync-notes.md)
retains pending upstream divergence.

## Retained failures and remaining gates

An initial permission check using `EMPTY_PATH` received `EINVAL`; the final
opened-descriptor path check passes, including non-executable-source refusal.
An initial UI test expected grouped hashes while its compiled layout was still the
previous version; the final rebuilt test passes. A recovery trial using an obsolete
host-provenance capture was correctly refused; the accepted rerun uses the pinned
host capture without relabeling it.

Desktop run 2 passed workflow checks but exited with a temporary-directory cleanup
race, and its old harness incorrectly retained a passed status. Its
[explicit exclusion](../../outputs/stage2-benchmarks/sealed-desktop2-20261028/exclusion.json)
removes it as a successful runner. The harness now stops processes before removing
state and marks exceptions/cleanup failures as failed. Final desktop run 4 exits
successfully and is the accepted wrapped-display evidence.

The snapshot path-race fix does not authenticate source origin or dependencies,
qualify an untrusted-worker sandbox, select a production backend, qualify native
CAD/face transfer, establish measured recipe applicability or close the remaining
platform/security/build requirements. S2-06, S2-09, S2-11 and the overall Stage 2
outcome remain open in their full required scopes.
