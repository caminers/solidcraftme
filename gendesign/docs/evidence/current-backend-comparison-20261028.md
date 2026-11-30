# Current worker and MFEM resource/cancellation comparison

Recorded 2026-10-28, Los Angeles working day. **Twelve current-binary extension and
bending trials and six direct-termination trials pass.** This replaces the earlier
binary-identity limitation for these particular comparisons. It does not select a
production backend, establish service-cancellation equivalence or close Stage 2.

The [predeclared specification](../benchmarks/current-backend-comparison.md),
[runner](../../scripts/compare-current-backend-lifecycle.py),
[retained results](../../outputs/stage2-backend-current-20261028/receipt.json) and
[offline replay](../../outputs/stage2-backend-current-20261028/summary.json)
bind inputs, every worker/reference output, importer results, resource logs,
executable identities and the actual cancellation observations. Execution copies of
the runner, specification and field/fixture helpers are retained with the outputs.

## Actual compared binaries and fixtures

The worker is the clean packaged Linux executable
`843d2d9b497d22393db9c401f5a8021d36339f11d2cb62c802494545c82ac443`.
The independent importer remains the frozen `c1079876…`. MFEM is the current
source-bound cantilever reference `a2eb7c0c…`, built with the standard isotropic
elasticity integrator and native vector-gradient reconstruction. The replay checks
its exact build receipt, original archive and static-library identity. MFEM remains
an external reference; no C++ code or reference dependency is added to the app.

Both cases use an 8 × 1 × 1 m mathematical beam, E=2e9 Pa, nu=0.3, and meshes with
2,048 and 16,384 Hex8 cells. The bending input bytes are exactly those in the
[current cantilever audit](stage-2-refinement-audit.md). Extension uses zero normal
displacement on each coordinate-zero plane and uniformly integrated +1 N x traction
on x=8. The exact affine fields and work, 4e-9 J, provide an additional independent
reference for extension. These are synthetic numerical fixtures, not printed parts.

Every trial compares full displacement, strain, stress and applied work; the worst
worker/MFEM relative error is **2.140e-10**, below the unchanged 1e-6 criterion.
The largest extension error against exact affine fields/work is **3.603e-11**.
Both solvers' free residuals remain below 1e-8; the maximum is **6.370e-10**.
All worker results pass the external importer with research-only status.

## Descriptive resource results

Three trials per case/mesh alternate worker/reference order. GNU time records peak
RSS, the runner records wall time, and importer cost is measured separately. Each
process has a 2 GiB address-space cap and a 900-second timeout.

| Case | Cells | Worker median s | Worker + importer median s | MFEM median s | Worker median RSS KiB | MFEM median RSS KiB |
|---|---:|---:|---:|---:|---:|---:|
| Extension | 2,048 | 0.165 | 0.197 | 0.214 | 14,928 | 29,112 |
| Extension | 16,384 | 1.166 | 1.381 | 1.817 | 85,924 | 169,168 |
| Bending | 2,048 | 0.217 | 0.249 | 0.365 | 14,220 | 28,152 |
| Bending | 16,384 | 2.668 | 2.883 | 3.821 | 84,464 | 165,456 |

These are measurements under concurrent full host CI and clean-build load, not a
controlled speed ranking. The worker writes manifested binary chunks, while MFEM
writes decimal text; output sizes and I/O costs differ. MFEM has no equivalent
portable product importer in this exercise. The table must not imply identical
product functionality or isolate the numerical solve from all parsing/output cost.

The worker executable is 1,871,056 bytes, the reference 21,324,120 bytes, and the
importer 1,895,336 bytes. Retained readelf reports show the worker's libc, loader,
libm and libgcc linkage; the reference additionally requires libstdc++. File size
and SONAMEs are dependency observations, not complete package or distribution
approval. The worker's existing package/build/lifecycle evidence remains separate.

## Current-binary direct termination

The same n=24 bending fixture supplies 55,296 cells. In three alternating-order
trials per backend, each intended executable is live after 0.25 seconds, its actual
`/proc/PID/exe` digest matches, CPU ticks are positive, all observed thread child
lists are empty, and `/proc/PID/limits` reports the requested 2 GiB cap.

All six SIGTERM trials reap with signal exit within ten seconds; the slowest
observed termination is **0.007301 s**. Neither backend leaves a success artifact.
The worker's partial case-input files and all logs/limits are retained and labeled
incomplete. No partial output is imported or published as a completed result.

These are direct processes. The sampled phase may include parsing or assembly,
and the two backends are not observed at a common numerical progress point.
No process-tree containment, service recovery/fencing, sealed launch or authenticated
provenance equivalence follows from these tests. Use the separate real-runtime
evidence for the actual product worker lifecycle.

The initial harness preflight expected the wrong reference-receipt status tag and
exited before creating benchmark output. It was corrected to the existing
`local_reference_build_completed` tag after checking the unchanged reference hash.
No numeric trial, tolerance, fixture or binary was changed to obtain a pass.

Reproduce the retained evidence check with:

```bash
python3 outputs/stage2-backend-current-20261028/verify.py
```

Production backend selection still requires the complete component-policy and
enabled-dependency/distribution assessment. Production contracts/applicability,
qualified CAD/meshing and native boundary transfer, recorded physical-data lineage
and the other original gates remain open. Numerical source and frozen binaries
are unchanged by these comparisons; `analysis_admitted` remains false.
