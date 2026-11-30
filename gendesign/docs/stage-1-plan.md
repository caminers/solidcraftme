# Stage 1 Durable Integration Plan

Status: Complete (Stage 1 integration scope)  
Started: 2026-10-25  
Scope: Stage 1 of the [architecture plan](architecture.md), including the first SolidCraft vertical slice.

## Outcome

Author a study in the pinned SolidCraft fork, capture its native design and face-tagged engineering geometry, submit a persistent mock job, inspect/import its explicitly unvalidated result, reconnect after closing the host, and export the exact recorded candidate. The service survives host closure. General printer/material/part inputs remain versioned data; the reference bracket is a test fixture.

Stage 1 establishes the integration and data lifecycle. Numerical analysis, topology generation, slicer integration, and physical qualification belong to the later stages already defined in the architecture. The mock worker must label its output as a copy of the captured geometry with no numerical or manufacturing evidence.

## Implementation sequence

1. Create Rust contract, artifact, service, and CLI packages with locked dependencies and repeatable commands.
2. Implement strict versioned study/run/candidate/export records, immutable capture, artifact digests, SI/frame metadata, and explicit evidence states.
3. Implement a permission-restricted Unix-socket service, local SQLite catalog, persistent queue, event cursors, idempotent submission, lease generations, cancellation, restart recovery, and atomic publication.
4. Implement a separate mock worker process. It copies the captured engineering surface after bounded simulated work; cancellation/retry cannot publish an obsolete attempt.
5. Add a reproducible patch against SolidCraft revision `28689e784ea69dc137a3d750f07d24c28c826eb9`: native study definitions and commands, source capture, an asynchronous desktop service client, study panel, candidate import, native persistence/undo, and historical-result labels. Keep OS service code out of the portable engine/document dependency graph.
6. Exercise the complete flow in headless and desktop SolidCraft. Record actual screenshots, process restart/close/reopen results, and service acceptance evidence.
7. Audit each acceptance gate below, update documentation, and leave a runnable local release with clear limitations.

## Acceptance gates

| ID | Requirement | Required evidence |
|---|---|---|
| S1-01 | Portable contract and schemas | Generated schemas; invalid-version/input tests; captured units, frames, profile, loads, regions, and source identities |
| S1-02 | Immutable source capture | Saved `.solidcraft`, tagged 3MF, face-name map, and hashes remain unchanged after draft edits |
| S1-03 | Durable queue/store | A real socket service and SQLite catalog; queued/running work reconnects or recovers after process restart |
| S1-04 | Separate mock worker and truthful results | Child-process evidence; candidate references the captured surface and states that analysis/manufacturing/physical validation were not run |
| S1-05 | Idempotency and isolation | Identical scoped submissions return one job; conflicting reuse and cross-project access are rejected |
| S1-06 | Cancellation and stale publication | Tests and process exercise prove cancellation and expired lease generations cannot publish results |
| S1-07 | Host UI stays responsive | Actual desktop interaction and measured status/cancel behavior during a running job |
| S1-08 | Close/reopen/reconnect | Close the host while work runs, reopen the saved design, and retrieve the same job/result |
| S1-09 | Result import and history | Import the explicit candidate; undo/redo works; draft edits mark results historical and do not alter their artifacts |
| S1-10 | Exact export identity | Export selects a candidate ID; manifest and files match its captured hashes even after later edits/jobs |
| S1-11 | Recovery and artifact integrity | Crash during work/publication, corrupted output, duplicate service ownership, and interrupted retry tests |
| S1-12 | Reproducible host integration | Pinned source/bootstrap and reviewable patch; native build; portable host checks; project tests/lints |

## Execution decisions

Stage 1 uses the existing architecture's Linux reference environment and Unix sockets. Windows named pipes and macOS packaging remain platform work; no cross-platform runtime acceptance is inferred from the Linux exercise. No external numerical or slicer dependency is needed for this stage, so their Stage 0 policy/benchmark decisions remain recorded prerequisites for later physics work.

The host source is prepared under `.work/solidcraft`; reviewed integration changes are distributed as a patch and supporting files under `integrations/solidcraft`. Generated build/runtime artifacts are excluded from source control. The local workspace currently has no usable Git metadata, so this task records file-level changes and checks without claiming a commit or push.

## Completion record

Completed: 2026-10-25. All twelve Stage 1 gates passed against the pinned host on Linux. The [completion report](evidence/stage-1.md) maps each gate to actual process, native-engine, desktop, integrity, and source-reproduction evidence. The [machine receipt](evidence/stage1-results.json) preserves the measured results and source identities.

The shipped default worker remains explicitly mock-only. Numerical/generative capability, cross-platform runtime packaging, and localization completion are not claimed. The completion report records those boundaries and the outstanding localization diagnostic.
