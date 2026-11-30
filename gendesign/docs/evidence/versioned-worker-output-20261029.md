# Versioned worker/verifier component, 2026-10-29

The [versioned work-order/output specification](../benchmarks/versioned-worker-output.md)
now has a separate `gendesign-analysis-worker` executable and a strict snapshotting
output verifier. The service scheduler and completed-run publication are not yet
connected to this component. Stage 2 remains incomplete.

The [receipt](../../outputs/stage2-versioned-worker-20261029/receipt.json) and
[retained-evidence replay](../../outputs/stage2-versioned-worker-20261029/summary.json)
bind 168 source/build files, executable identities, test logs, schema checks,
actual process observations, all native output artifacts and numerical receipts.

## Implementation

The worker independently reads and binds fixed request/revision/input/profile
files to a strict work order containing run ID, generation and canonical request
digest. Engineering-purpose work orders are refused. Every ordered case uses the
selected Rust Hex8 solver. Only after all cases succeed does the worker publish
the outer manifest. Existing destinations are refused.

The existing binary64 field writer was moved into a shared numerical component;
the research worker and new worker use the same codec. Node/integration-point
ordering, engineering shear, reactions and summaries are preserved. New strict
work-order/output schemas are under [schemas/analysis/v1](../../schemas/analysis/v1/).

The verifier rejects substituted identities, case order, mesh/order artifacts,
field quantities/locations/counts, chunk layout, duplicate/unknown JSON fields,
extra files and symlinked/nonregular input. It copies checked files into a new
private snapshot and runs the existing independent numerical consistency checks:
displacement-to-strain, constitutive stress, integrated reactions/residuals/energy,
work and global equilibrium. Thresholds are unchanged. Only after every case
passes are snapshot blobs staged in the artifact store; no run is published.

```sh
gendesign-analysis-worker INPUT_DIRECTORY NEW_OUTPUT_DIRECTORY
gendesign verify-analysis-output INPUT_DIRECTORY OUTPUT_DIRECTORY NEW_ARTIFACT_DIRECTORY
```

The input directory contains `work-order.json`, `request.json`, `revision.json`,
`input.json` and `material-profile.json`. The verifier reports admission false and
`numerical_consistency_only`. It does not verify physical applicability, CAD or
captured boundary transfer, authenticate execution or authorize a completed run.

## Verification

- **189 default workspace tests and 200 with `exact-jacobian` pass.** Five new
  component tests include two-case round trips, unknown/duplicate metadata,
  malformed orders/inputs, engineering-purpose refusal, symlinks, case/mesh/field
  substitutions, missing/extra files and no-clobber behavior.
- Coherently rehashed wrong stress and displacement values are refused by the
  numerical checks. A valid first case followed by a damaged second case imports
  **zero blobs**, and the private snapshot is removed.
- Workspace all-target Clippy with warnings denied, formatting and contracts/
  analysis/artifacts wasm compilation pass. Two new schemas pass six shape checks;
  runtime identity/numerical checks remain required.
- A real new worker and the retained packaged worker independently solve the
  native synthetic **110,592-cell** case. All **95** mesh, ordering, summary, field
  manifest and binary chunk files are byte-identical. The outer/case manifests
  intentionally use different protocol identities. The verifier stages **98
  artifact descriptors**, including its numerical receipt.
- During both actual worker processes, `/proc` observations match the expected
  executable hashes and show positive CPU ticks, no children at that sample, and
  inherited caps no greater than 2 GiB address space, 120 CPU seconds and 64 MiB
  per file. These are point-in-time process observations, not sealed execution,
  source authentication, aggregate quotas or a sandbox. The retained launcher is
  used; no new resource-containment qualification is claimed.
- Real worker/verifier destinations refuse overwrite, and an invalid generation
  work order creates no output directory. See the
  [native component receipt](../../outputs/stage2-versioned-worker-20261029/native-receipt.json).

The new worker SHA-256 is `f9425f78…`; retained worker and launcher remain
`843d2d9b…` and `f07a3f99…`. A conditional-mutability warning in the non-Unix
snapshot-directory builder was corrected after the initial successful CLI run.
That CLI and source file are retained; the current CLI `2f4fd5bc…` re-verifies the
same native output with identical verifier output. The worker hash is unchanged.
The [replay record](../../outputs/stage2-versioned-worker-20261029/final-cli-replay.json)
keeps those execution scopes distinct.

## Remaining scope

The native case is synthetic isotropic data. Exact parity on it does not replace
the full orthotropic/benchmark qualification suite for the eventual new runtime.
Earlier numerical component gates remain supported by their recorded frozen
artifacts; this worker is a development component, not a replacement qualification
claim.

Next connect this work order, worker and verifier to the durable versioned run
registry through the process supervisor, retain execution/resource evidence, and
atomically bind/fence result evidence before completion. Real cancellation,
crash/restart and late-publication tests must cover that new combined path. Then
exercise host interpretation and exact historical export, and run fresh full host
CI/builds on the final source.

Engineering geometry/boundary/material admission, physical recipe/raw-data lineage,
and complete dependency/distribution assessment remain required. The current
component does not provide aggregate output-disk quotas or crash reclamation of a
verification snapshot; unfinished directories are not results. No Stage 2 gate is
closed by this increment alone.
