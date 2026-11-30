# Stage 2 solver implementation: in-tree Rust Hex8

Status: accepted implementation choice, 2026-10-29. **Select the in-tree Rust Hex8
solver and its separate Rust worker as the Stage 2 numerical backend.** Production
qualification and analysis admission remain open. This decision does not close
S2-01's complete dependency/distribution assessment or the other acceptance gates.

## Basis for the choice

The original [Stage 2 plan](../stage-2-plan.md) requires a backend choice based on
independent numerical checks, resources, packaging, cancellation and dependency
policy. The selected implementation has current evidence for those comparisons:

- The complete [constitutive criterion](../evidence/stage-2-constitutive-audit.md),
  [solve program](../evidence/stage-2-solve-audit.md) and
  [bending/refinement criterion](../evidence/stage-2-refinement-audit.md) pass on
  recorded current-worker identities, including independent references and strict
  refusal controls. These are numerical verification results, not physical tests.
- The [current binary comparison](../evidence/current-backend-comparison-20261028.md)
  includes twelve extension/bending trials, exact affine extension fields,
  full worker/MFEM fields and work, memory/time/output observations and six direct
  termination trials. Different I/O and concurrent load prevent a speed-ranking
  claim; the observed resources are viable within the tested process limits.
- The [clean runtime builds](../evidence/clean-runtime-build-20261028.md),
  [sealed launches](../evidence/sealed-worker-launch-20261028.md) and
  [integrated host evidence](../evidence/integrated-host-build-20261028.md) exercise
  the actual separate worker, immutable field/result transport, native host,
  restart/cancellation/recovery controls and reproducible artifacts. Final host
  CI passes 9,526 tests, with 69 existing skips, wasm/doc and offline-browser checks.
- The [current dependency review](../evidence/dependency-security-20261028.md)
  records zero known RustSec registry vulnerabilities without advisory ignores,
  all locked registry checksums/yank statuses, and outstanding maintenance findings.
  The [source-complete runtime package](../evidence/runtime-source-preservation-20261029.md) preserves every file from the 65 reviewed
  dependency archives, including the legal metadata omitted by the older matcher.
  Full host/system/toolchain licensing, security and distribution scope remains open.

The current clean packaged worker is
`843d2d9b497d22393db9c401f5a8021d36339f11d2cb62c802494545c82ac443`.
The build and source records identify its exact implementation and enabled
`exact-jacobian` graph. Binary hashes identify retained artifacts rather than a
promise that every future build or platform produces those bytes.

## Alternatives and boundary

MFEM 4.10 remains the independently assembled external reference. Its standard
isotropic and separately implemented orthotropic benchmark executables provide
valuable comparison evidence. In this workspace they have different text I/O,
fixed reference materials and no equivalent product importer, packaged service
adapter or qualified lifecycle. Selecting MFEM for the product would require those
pieces and an explicit application/dependency language boundary. It is not linked
into the selected application or distributed as its backend by this decision.

Tet4 remains an experimental implementation. Hex8 results do not qualify Tet4;
choosing it later requires its corresponding verification program. FieldCraft,
Quartet and other geometry/meshing probes remain documented in the
[component investigation](stage-2-components.md); none is selected as a qualified
mesher merely because the solver is chosen.

The selected application/worker implementation is Rust, consistent with the host's
application-language policy. Portable study/document contracts retain their
separation from the native worker and OS process mechanisms. Runtime system-library
dependencies and the external research toolchain have their own recorded boundary
and unresolved distribution assessment.

## Consequences and outstanding acceptance

Implement the production analysis contracts and scheduler integration around this
Rust backend. Preserve the current research interfaces and historical bundles;
their research-only status does not become qualified because this choice is made.
Continue to refuse unsupported geometry, invalid tensors/frames, deficient supports,
nonconvergence and profiles without justified applicability.

The selected mathematical model is small-strain 3D linear orthotropic elasticity
on the validated Hex8 implementation. It is not a printer, material, part-family
or universal geometry restriction: profiles and mesher adapters retain their
versioned extension boundaries. A particular mesh, native capture or recipe still
requires its own admissible evidence. General CAD/meshing and native boundary
qualification, recorded physical measurements and applicability remain open.

Production results remain non-admitted until the complete original gates pass.
No strength, fatigue, creep, print endurance, safety factor or material calibration
is established by the solver choice. A constitutive/field/backend change triggers
the corresponding numerical reverification; changes affecting execution, packaging
or geometry require their relevant lifecycle, build and transfer checks.
