# Stage 2 scope decisions: physical data, geometry domain, platform, host

Status: owner decisions, 2026-10-29. These choices answer open scope questions in
the [Stage 2 plan](../stage-2-plan.md) and its [gate audit](../evidence/stage-2-gate-audit.md).
They narrow or fix the declared scope. They do not weaken any acceptance criterion,
and they close no gate.

## S2-10: physical measurements from the owner's coupon tests

> **Superseded 2026-10-29** by the [design-first pivot](design-first-pivot-20261029.md).
> No physical test programme will run. S2-10 is deferred, and design uses nominal or
> datasheet material data.

The owner will print and test calibration coupons for a named printer, material and
recipe. The [calibration starter](../../calibration/starter/README.md) and its
[lab handoff](../../calibration/starter/LAB-HANDOFF.md) are the starting point.
Agent work covers the specimen and measurement plan, intake tooling, raw-file
provenance (hashes and metadata), and the separation of measured from inferred
constants. The preserved public ABS reference remains a reference fixture within
its documented envelope. Recovering its lineage is not the chosen route to closing
S2-10. Synthetic data still cannot satisfy the gate.

The first named profile is **PLA on a Creality Ender-3 S1** (the plain S1, not the
Pro or Plus). The frozen recipe must record its firmware, slicer and filament lot. No test rig or
strain-measurement setup exists yet, so the coupon plan must recommend one.
The owner then chose four constraints for the coupon plan:

- a DIY or benchtop load frame with bonded strain gauges, plus a small
  accredited-lab anchor set to quantify gauge bias;
- production layup of alternating ±45° lines at 100% infill, with material
  axes 1 = X, 2 = Y and 3 = build Z;
- no machining, so coupons are printed to shape with zero walls in the gauge
  region, which is a declared method deviation;
- elastic constants only.

The plan is in `calibration/pla-ender3s1/`.

## S2-04/S2-05: holes, concave shapes and mounting faces are in scope

The declared supported geometry domain must include concave and holed native
geometry and a mounting-interface load-transfer case, in addition to the convex
extruded prisms the swept method currently qualifies. A general mesher and
qualification of transfer at mounting interfaces are therefore on the Stage 2
critical path. Explicit error limits, refinement limits and ambiguity refusal still
apply across the whole declared domain. The convex-prism refinement evidence
(including the level-5 swept work) remains valid evidence for its own subdomain.

## S2-11: Linux is the reference platform

Linux is the declared reference platform: this Ubuntu workstation and the clean
Ubuntu 24.04 userland already used for reproducible builds. The Windows clipboard
verification is deferred to a later stage. No Windows or macOS qualification is
claimed.

## Host: finish level 5 on the current pin, then reconcile and sign off

Native refinement levels 0 to 5 run on the current host pin
`506f79c0922c1c25d0b3159f2b42485a1f2bccdb`. Changing either pin invalidates the
retained geometry captures and their revision identity chain:

- `crates/contracts/src/lib.rs` `HOST_COMMIT`;
- `crates/analysis/src/native_prism.rs` `SUPPORTED_HOST_COMMIT`.

After that work, reconcile upstream SolidCraft in an isolated checkout. On
2026-10-29 at 18:40 UTC, upstream was 266 commits ahead. Then redo the final host
CI, clean-build and native desktop evidence on the new pin before the Stage 2
sign-off. Any refinement evidence needed for sign-off on the new pin must be
recaptured and rerun against it.
