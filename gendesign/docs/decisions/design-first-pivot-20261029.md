# Design-first pivot: 3D generation with nominal material data

Status: owner decision, 2026-10-29. It partly supersedes the S2-10 route in the
[Stage 2 scope decisions](stage-2-scope-20261029.md).

## Decision

The priority is now **designing functional, printable 3D parts**. Formal
verification of material constants comes second. No physical test lab or rig will
be bought.

- **Material data.** Support three sources, each labelled with its provenance:
  - filament manufacturer datasheets;
  - nominal published PLA values with build-direction (Z) knockdowns;
  - an optional "kitchen-table" stiffness check: a printed beam loaded with known
    weights, deflection measured with calipers or a dial gauge, used to tune the
    nominal stiffness.

  Results are labelled nominal or ballpark, with fidelity level F0/F1-nominal in
  the [architecture](../architecture.md). They are not labelled calibrated.
- **First parts.** Fully 3D load-bearing parts.
- **Tolerances.**
  - Fits and mounting are exact. Preserved interfaces such as bolt holes, mating
    faces and keep-out regions must come out exactly as specified.
  - Parts must not break. Use a rough strength check with a large safety factor on
    datasheet or published strength, with a Z-direction knockdown.
  - Stiffness predictions are ballpark.
- **Stage 2.** Finish the in-flight solver-limit changes and the performance
  benchmarks (CPU/CUDA/multigrid), because 3D topology optimization depends on
  solver speed. Park the remaining Stage 2 verification as deferred, not failed:
  - S2-10 physical calibration and the coupon programme (the partial draft in
    `calibration/pla-ender3s1/` is parked and unreviewed);
  - the level-5 convergence runs;
  - full geometry/transfer qualification;
  - distribution and admission audits.

  Verified numerical results (S2-03/07/08) remain the solver foundation.

## Consequences

Stage 3 moves to 3D density-based topology optimization on a structured hexahedral
design grid. Preserved and keep-out CAD features are applied exactly by boolean
operations after extraction. Detailed reasoning is in the Stage 3 plan. Claims
about strength or stiffness remain nominal, and the safety factor is the margin
against material uncertainty.
