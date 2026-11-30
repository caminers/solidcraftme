# Fixed-prism fine refinement

Recorded 2026-10-28 (Los Angeles working day). **The declared numerical refinement
screen passes. S2-08 remains open pending qualified native geometry and boundary
transfer. Stage 2 is incomplete.**

The [predeclared specification](../benchmarks/prism-fine-refinement.md) continues
the native unit fixture using its exact captured source, 3MF surface, face map and
synthetic isotropic study. The original temporary catalog was removed; those
bytes were replayed into one new revision, `29fcdab9-20c6-4a40-9f57-8b964e96a71c`.
All four new meshes share that revision and the original source identities. This
is a replay of an actual native capture, not four new native captures.

The prism is 0.25 × 0.125 × 0.375 m. The z=0 face is fixed in all directions; the
y=0 face carries a uniform total `[0,-10,0] N`. The selected response is Y
displacement at `[0.25,0.125,0.375] m`. Elastic constants are synthetic,
`E=2e9 Pa`, `nu=0.25`; no physical recipe is qualified.

| Divisions per axis | Nodes | Hex8 cells | Applied work (J) | Selected displacement (m) |
|---|---:|---:|---:|---:|
| 8 | 729 | 512 | 3.54364539965e-6 | -8.24125079406e-7 |
| 16 | 4,913 | 4,096 | 3.70836793520e-6 | -8.62538658577e-7 |
| 32 | 35,937 | 32,768 | 3.75856032344e-6 | -8.73899599643e-7 |
| 48 | 117,649 | 110,592 | 3.76943856100e-6 | -8.76295597547e-7 |

| Transition | Relative work change | Relative displacement change | Strict <2% screen |
|---|---:|---:|---|
| 8 → 16 | 4.4419% | 4.4535% | Failed; retained |
| 16 → 32 | 1.3354% | 1.3000% | Passed |
| 32 → 48 | 0.2886% | 0.2734% | Passed |

Changes use the finer response as denominator. Both final transitions meet the
original limit; the earlier 4→8 work change of 13.45% and the new 8→16 failure
remain evidence. No mesh/resource limit or numerical threshold was raised. The
finest grid remains below the 135,000-node / 120,000-cell block-path caps. These
adjacent-level response changes do not establish an absolute continuum-error
bound, peak-stress convergence or convergence for arbitrary geometry/material.

All levels pass the frozen-input importer and independently summed patch force,
moment, support and coverage checks. Maximum worker residual is `1.06e-10` and
maximum relative force/moment imbalance is `6.00e-12`, within the unchanged
`1e-8` and `1e-6` limits. The preserved MFEM executable independently solves the
same discrete systems. Maximum relative L2 differences across the four levels
are `1.07e-11` displacement, `1.52e-11` strain and `1.34e-11` stress; work error is
`1.05e-11`, below the declared `1e-6`. Maximum reference residual is `1.16e-10`.
Shared mesh/load arrays and locally retained reference-build identities remain
limitations; alternate assembly does not independently validate CAD or transfer.

The [numerical receipt](../../outputs/stage2-benchmarks/prism-fine-20261028/receipt.json)
retains all values, input/result/reference hashes, execution-time script/spec
snapshots, initial failures and resume histories. Each of the four persisted jobs
is completed at generation 1. The [cross-artifact audit](../../outputs/stage2-benchmarks/prism-timeout-audit-20261028/summary.json)
rechecks revision identities, every exported blob hash, reference files, geometry
receipts, catalog outcomes and unchanged worker/importer/MFEM binaries.

## Parsed surface error

The separate exact-rational [geometry checker](../../scripts/check-prism-surface-equivalence.py)
requires eight cuboid corners, twelve outward source triangles forming six full
rectangles, a single untransformed direct-mesh build object, and a complete
Cartesian mesh with standard positively oriented cells. It checks exact source
bounds against binary64 endpoint values and verifies the full interval partition.
Under those predicates, both parsed surfaces equal the same six rectangles; both
directed surface-distance upper bounds are exactly **0 m**. The generated mesh
values also equal the actual exported worker mesh at every level.

Receipts are retained for [8](../../outputs/stage2-benchmarks/prism-fine-20261028/geometry-8.json),
[16](../../outputs/stage2-benchmarks/prism-fine-20261028/geometry-16.json),
[32](../../outputs/stage2-benchmarks/prism-fine-20261028/geometry-32.json) and
[48](../../outputs/stage2-benchmarks/prism-fine-20261028/geometry-48.json).
The geometry metric was declared as a follow-up before running these checks;
the numerical run's earlier execution-time specification is preserved separately.
One pytest case exercises valid geometry plus shifted-node, missing-cell,
inverted-order and reversed-source-triangle refusals. Earlier geometry receipts
precede the stricter namespace and no-transform requirements and are retained
with `before-strict-source` names; only the current strict receipts are used.
This is an exact statement about parsed representations, supported by implemented
predicates and controls. It is not independent formal certification, native CAD
fidelity, face-tag correspondence, general geometry support or physical validation.
S2-04 and S2-05 remain open.

## Client timeout correction

The initial 48-level preparation exceeded the client's 30-second response read
wait. After extending preparation and boundary-derivation waits, the first resume
exposed the same issue during full-input submission validation. Its catalog had
no committed 48-level job. The final fix applies a shared **180-second read wait**
to research preparation, boundary derivation and multi-case submission in both
CLI/service client and native client. Other requests and write waits remain at
30 seconds. Native calls still execute away from the window thread. This adjusts
IO observation time, not solver/resource/payload limits, and is not a total RPC
deadline or a performance guarantee.

The final resume verifies and reuses the prepared bytes and the same `fine-48`
idempotency key. Submission returned after about 44.5 seconds in that resumed
run; one 48-level generation-1 solve then completed. The two failed run receipts
and three CLI identities remain in the history. Worker, importer and MFEM
identities did not change. Against the numerical source inventory, the only two
changed workspace Rust files are the shared timeout helper and its service
client call; before/after sources are retained in the cross-artifact audit.
The native delta is the corresponding single read-timeout call.

Validation: 34 artifact and 39 service tests passed; artifact WebAssembly check,
root CLI build, native `ci` profile build, Rust formatting, targeted strict Clippy
and the fresh 99-file
host install-integrity/refusal check passed. The host patch/overlay/receipt were
regenerated together against the unchanged pinned archive. Full upstream CI was
not rerun. Upstream reconciliation remains pending; see the
[maintenance record](../upstream-sync-notes.md).

## Subsequent bounded native-feature check

The [native prism feature audit](native-prism-features-20261028.md) subsequently
links all four refinement meshes to the declared source features and all six
named face patches, with frozen-input/worker mesh equality and unchanged boundary
checks. This is stronger than tessellation-only equality, but remains conditional
on an explicit ideal native grammar and exactly represented endpoints. It is not
formal CAD-kernel certification, arbitrary native geometry or physical applicability,
and does not relabel the original numerical run or close the full Stage 2 scope.
