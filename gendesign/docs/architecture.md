# FDM Generative Design Architecture Plan

Date: 2026-10-25  
Status: Product architecture and staged roadmap, updated against the worktree on 2026-10-29. SolidCraft is the selected host. Stage 1 durable integration is implemented; Stage 2 has a research-only numerical and geometry workflow under active verification. Engineering qualification and generative geometry remain incomplete.

Implementation status is tracked in the [Stage 1 plan](stage-1-plan.md), [Stage 2 plan](stage-2-plan.md), [Stage 2 gate audit](evidence/stage-2-gate-audit.md), and [build/usage guide](stage-1-usage.md). Stage 1 uses a mock worker. Stage 2 adds research preparation and verification, host controls, a versioned numerical worker/service, and portable historical numerical export/field inspection. The constitutive, solve-program and refinement numerical criteria have recorded verification on frozen artifacts; engineering admission and the remaining full gates remain incomplete. The generative pipeline below remains the product roadmap.

The host integration pin was updated on 2026-10-28 to upstream snapshot `506f79c0`; the [sync notes](upstream-sync-notes.md) record fresh installation, desktop and live research transport evidence. Earlier acceptance receipts retain their original source identities. Stage 2 gates remain open.

## Architecture recommendation

Build **Fusion-style generative design for FDM plastic parts** inside SolidCraft, backed by a separate, durable local computation service. Users specify functional interfaces, obstacles, loads, supports, objectives, and manufacturing choices; the software generates alternative three-dimensional part geometries to meet those requirements. SolidCraft owns CAD authoring and interaction. The service owns immutable study revisions, generation and numerical jobs, manufacturing evaluation, and reproducible results. A candidate is a geometry, build orientation, and print recipe with evidence attached to that exact combination.

Use the user's fork, [caminers/solidcraftme](https://github.com/caminers/solidcraftme/tree/main), pinned initially to [28689e784ea69dc137a3d750f07d24c28c826eb9](https://github.com/caminers/solidcraftme/tree/28689e784ea69dc137a3d750f07d24c28c826eb9). This is the same `main` revision verified during this research. The engineering service and contracts remain an independent Cargo workspace, now included under `gendesign/` in the SolidCraft fork alongside its native adapter. A fresh clone contains both workspaces; the process boundary and qualification rules remain unchanged.

**Universality is a product requirement:** the core must support different FDM printers, plastic materials, slicers, and three-dimensional part families through versioned profiles and adapters. General 3D generation belongs in the full-release scope. A constant-thickness bracket and one calibrated recipe are early development fixtures only; they must not become hard-coded product limits. Broader physical models, including strength, creep, fatigue, and joint behavior, enter through separate evidence gates.

The initial research recommendation favored **MFEM** behind an executable boundary. Since then, a Rust Hex8 worker has become the Stage 2 research qualification target, with MFEM used separately for selected independent comparisons. **The in-tree Rust Hex8 implementation is selected as the Stage 2 numerical backend** in the [decision](decisions/stage-2-solver-selection.md). Engineering qualification/admission and mesher selection remain open; the [component investigation](decisions/stage-2-components.md) records remaining packaging, dependency and distribution evidence. Keep host changes and the service in Rust, and preserve the portable study contract across backend choices.

This plan replaces the integration detail in the [preliminary outline](../fdm-generative-design-outline.md). The [research assessment](research/2026-10-25-architecture-research.md) records evidence, alternatives, limitations, and source links. The original architecture research preceded implementation. Native application builds and Stage 1 runtime checks are now recorded in the [completion evidence](evidence/stage-1.md). Partial synthetic solver benchmarks now exist; the full numerical acceptance program, slicing experiments, and physical validation remain outstanding.

## Fusion-style product workflow

The intended product is a requirements-to-geometry generator. It must be able to start from preserved connection regions and obstacles within a finite allowable volume, without requiring the user to model a finished load-bearing shape. An optional starting shape may influence the search. If the user provides no allowable volume, propose a bounded envelope for review; never silently optimize an unbounded space.

| Workflow capability | Planned behavior |
|---|---|
| Define a study | Identify interfaces to preserve, obstacles/clearances, allowable volume, loads, supports, and load cases |
| Define objectives | Maximize stiffness at a material budget; support mass reduction under qualified displacement and eventually strength limits |
| Choose manufacturing options | Select compatible printer, material/process profiles, and permitted orientations |
| Generate | Search for distinct geometries as well as orientation/process alternatives; track resumable runs |
| Explore | Filter feasible outcomes and compare performance, printed mass, time, support burden, and evidence |
| Create a design | Import an outcome as a printable mesh or reconstruct an editable CAD result where supported |
| Refine and validate | Reanalyze edited/reconstructed geometry and reassess the exact print configuration |

This matches the broad workflow documented in Autodesk's [study setup](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-SETUP-STUDY.htm), [design criteria](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-DESIGN-CRITERIA.htm), [design creation](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-EXPLORE-DESIGN-FROM-OUTCOME.htm), and [outcome validation](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-WORK-CREATED-DESIGN.htm). It is a workflow target for an independent implementation. No access to Autodesk's solver, identical outcome quality, or complete feature parity is assumed.

## Universal platform and staged scope

The user journey is: define the part and its function, describe manufacturing and service conditions, check the study, generate candidates, inspect their tradeoffs, validate a shortlist, and export a reproducible manufacturing package.

| Area | Early verified increment | Full platform requirement and expansion gate |
|---|---|---|
| Parts | Constant-thickness fixtures with preserved interfaces | General 3D single-body parts are required for full release; qualify volume meshing, surface extraction, and boundary transfer |
| Mechanics | Small-strain, linear orthotropic elasticity; prescribed static load cases | Nonlinearity, contact, buckling, creep, fatigue, and failure require independent verification and calibration |
| Objective | Minimum weighted compliance under a material-volume limit, followed by displacement checks | Mass reduction under displacement limits; strength constraints follow calibrated directional failure models |
| Manufacturing | One fixed high-density reference recipe; a small orientation set | Multiple printer/material/slicer adapters with user-defined profiles; variable infill requires a validated process model |
| Deliverables | Printable geometry, saved orientation/profile, numerical fields, comparison, and provenance | Editable CAD reconstruction is offered only for geometry that passes reconstruction checks |
| Execution | One user, native desktop, local service; one heavy job at a time initially | Browser companion and remote workers follow transport and security validation |
| Hardware | CPU baseline with measured resource limits | GPU/distributed execution follows profiling, not an assumed need |

The user has specified a universal product rather than one printer, filament, or part. Reference hardware and fixtures are test-program choices. Synthetic material fixtures may exercise the software; they must never be presented as measured filament properties. Universal authoring means users can describe new configurations; prediction availability is determined separately by backend capabilities and calibration coverage.

### Extension contracts

| Extension | Versioned information or operations | Independence requirement |
|---|---|---|
| Printer profile | Build volume/shape, axes/kinematics, toolheads/nozzles, temperature and motion limits, firmware dialect | No brand switch statements in the study or optimizer core |
| Material/process profile | Constitutive data, recipe, calibration, uncertainty, applicability | User-defined materials and imported records use the same validators as bundled examples |
| Slicer adapter | Discover capabilities, translate settings, slice, return effective configuration and toolpath artifacts | No Prusa-specific fields in the universal study schema |
| Mesher adapter | Accepted geometry, tolerance, element types, region mapping, quality report | Both planar/extruded and general 3D meshes satisfy the same analysis contract |
| Numerical backend | Supported physics, elements, precision, solve/sensitivity operations, fields | Changing a solver does not change saved study meaning |
| Generation strategy | Search variables, supported constraints, candidate lineage, convergence and diversity | Topology generation is the baseline; parameter-only optimization cannot substitute for it |
| Host adapter | Capture engineering geometry/regions and import candidates | SolidCraft is first; the service is reusable without importing host internals |

Capability matching occurs before submission. A profile can describe a machine/material that no currently installed backend can evaluate; report the missing capability precisely. Preserve adapter-specific configuration in namespaced, versioned extensions without treating unknown fields as understood. Profile catalogs support local import/export and new user entries without an application rebuild.

A full-release universality gate must exercise at least two independently configured printers, two materially distinct calibrated plastics, two slicer adapters, and three part families including a non-extruded 3D case. Test a user-added profile not bundled with the application. This is an initial breadth test, not evidence that every possible combination has been validated. Resin, metal printing, and nonplanar/multi-axis deposition are outside the present FDM/FFF scope unless a later capability explicitly adds them.

## What to reuse from SolidCraft

The fork is a substantial 3D CAD starting point. The architecture should extend its existing seams rather than add a second CAD model or command system.

| Existing foundation | Integration use | Boundary that remains to build |
|---|---|---|
| Layered Rust geometry, document, engine, and UI crates | Native study commands and thin UI panels | Numerical service and study contract |
| Parametric timeline and `.solidcraft` files | Preserve editable source designs and native undo | Immutable engineering snapshots and external result history |
| Physical material cards | Reuse property values, conditions, source metadata, and orthotropic conventions | Process calibration, uncertainty, body-to-material frames, directional failure data |
| Persistent face names and lineage | Identify preserved interfaces and load/support regions | Strict engineering attachment validation on every revision |
| Tagged 3MF | Carry triangle-to-face mappings into geometry preparation | Snapshot-bound name mapping, volume mesh, and boundary-condition transfer |
| CLI, MCP, desktop control, browser commands | Exercise the same study command surface from automation | Asynchronous service connection and capability negotiation |
| Rendering job patterns | Reuse UI concepts for progress, cancellation, and captured revisions | Durable jobs independent of a CAD session |

Sources: [architecture](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/architecture.md), [material cards](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/physical-material-cards.md), [persistent naming](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/book/src/dev/naming.md), [tagged 3MF](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/formats/3mf-face-tags.md), and [render jobs](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/render-jobs.md).

Three details materially change the implementation plan:

1. Material cards support orthotropic constants, but explicitly do not provide an analysis solver. Card validity and measured applicability are separate checks.
2. Face names can be exact, unverified, split, merged, or unresolved. Engineering attachments must reject ambiguity rather than silently follow a geometric fallback.
3. The plugin document describes a future runtime; the inspected preferences code discovers manifests without executing plugins. Implement native commands first. [Plugin implementation](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/crates/ui-egui/src/plugins.rs).

## System structure

```mermaid
flowchart TD
    UI[SolidCraft study workspace] --> Adapter[Rust host adapter]
    Adapter --> Contract[Versioned study and artifact contracts]
    Contract --> Service[Local Rust job service]
    Service --> DB[SQLite job and project catalog]
    Service --> Store[Immutable artifact store]
    Service --> Geometry[Geometry preparation]
    Service --> Solver[Numerical worker]
    Solver --> Optimizer[Topology optimization]
    Optimizer --> Rebuild[Candidate extraction and reconstruction]
    Rebuild --> Verify[Final geometry analysis]
    Verify --> Slicer[External slicer adapter]
    Slicer --> Reassess[Print assessment and structural reassessment]
    Reassess --> Store
    Store --> Results[Result fields and comparison]
    Results --> UI
```

The service is one modular application, not a collection of independently deployed microservices. Heavy solvers and slicers execute in child processes so failure, cancellation, and resource limits are contained. In-process library boundaries remain useful for tests and later deployment changes.

| Component | Responsibility | Must not own |
|---|---|---|
| Host adapter | Resolve selections, capture source revisions, convert units, submit studies, import results | Optimization loops or authoritative job state |
| Contract library | Typed schemas, validation, versions, capability descriptors, artifact identities | CAD kernel objects, egui state, OS process handles |
| Job service | Queue, leases, recovery, artifact publication, local access control | Material constants invented from names or UI defaults |
| Geometry preparation | Domain masks, named boundaries, mesh qualification, coordinate maps | Silent repairs that change an accepted interface |
| Numerical backend | Assemble/solve, constitutive response, sensitivities, field output | Mutable CAD state or user-facing certification |
| Optimizer | Candidate search, filter/projection, constraints, convergence history | Slicer behavior inferred from nominal infill alone |
| Manufacturing adapter | Execute pinned tools, capture effective settings, analyze paths | Sending jobs to a physical printer |
| Evidence subsystem | Numerical checks, calibration applicability, physical-test records | A universal pass/fail label that hides missing evidence |

## Repository and host integration

Keep engineering components in this repository. `contracts`, `service`, `artifacts`, `analysis`, and `apps/gendesign-cli` exist today; the pinned SolidCraft integration is maintained under `integrations/solidcraft` as an overlay and patch. The following is a target layout, not a statement that every listed package exists or is production qualified.

```text
gendesign/
  crates/
    contracts/           # portable Rust types and schema generation
    service/             # local API, queue, SQLite, recovery
    artifacts/           # immutable files, manifests, portable packages
    analysis/            # experimental constitutive, mesh and worker code
    geometry/            # tagged surfaces, domains, mesher adapter contract
    materials/           # process profiles and calibration applicability
    optimization/        # search orchestration and objective definitions
    manufacturing/       # printer profiles, slicer and path adapters
    verification/        # benchmark and evidence evaluation
  apps/gendesign-cli/    # headless operations through the service
  backends/mfem/         # conditional C++ numerical executable
  fixtures/             # original analytic and synthetic examples
  schemas/              # generated versioned interchange schemas
  docs/
```

In SolidCraft, add study definitions through `crates/doc`, commands through `crates/engine/src/cmd`, and panels through `crates/ui-egui`. Introduce a portable service-client interface with platform implementations at the application boundary. The engine emits requests and consumes typed replies; it does not acquire OS-specific process dependencies. Numerical binaries and local database code stay outside the host's WASM dependency graph.

Keep a small design-owned study definition and stable project/study identifier in `.solidcraft`. Save heavy result arrays and immutable study snapshots externally. A future native-format extension must follow the fork's pending-migration mechanism. Do not hide a full evolving study schema in arbitrary metadata or repurpose material-card fields. Portable export must package the design snapshot and required external artifacts together.

The target command family includes `study.create`, `study.edit`, `study.validate`, `study.capture`, `study.solve`, `study.status`, `study.cancel`, `study.results`, `study.compare`, `study.import_candidate`, and `study.export`. Some study and research commands already exist; consult the [usage guide](stage-1-usage.md) for their actual names and limitations. This target list is not a claim that all commands or production semantics are implemented. Study edits and candidate imports participate in native undo; submitted computations and their historical evidence do not disappear when the user undoes a modeling operation.

The isolated [versioned numerical adapter](benchmarks/versioned-native-analysis.md)
now implements typed asynchronous registration, status, cancellation/retry,
historical export and offline field inspection. Its native transport keeps file
intake and verification outside the window thread. A pending-format extension
saves only the project/study/run/request identity; heavy fields remain external.
Status must be refreshed after reopen. Replies are fenced against changed
selection/study/operation and expose bounded terminal ticket outcomes. Inspection
uses the shared bundle verifier and labels historical fields with units and mesh
entities. The [candidate evidence](evidence/versioned-native-analysis-20261029.md)
records final-source native execution, all 9,533 tests and a separately passed
browser gate after an environmental path-length failure. The source-identical
fresh host and matching overlay/patch/receipt are active; the old tree is preserved.
[Current-source clean builds](evidence/current-versioned-clean-build-20261029.md)
now reproduce the host and versioned runtime, with an actual clean-built native
lifecycle. Engineering admission and geometry/boundary/material qualification remain open.

Capture requires a settled, successfully evaluated document. Geometry capture can be expensive; make it a visible preparation phase. `study.solve` submits an already captured revision and returns a job identifier promptly. No network request or numerical solve may block the UI frame loop.

## Study contract and data model

### Identity and immutability

Use stable UUIDs for projects, studies, runs, and candidates; use SHA-256 digests for immutable bytes. A mutable study draft becomes an immutable `StudyRevision` only after validation and capture. Every run references exactly one revision. Editing geometry, supports, loads, material data, orientation, or process settings creates a new revision and marks previous outcomes as historical.

| Record | Required information |
|---|---|
| `StudyRevision` | Schema version; parent revision; source design digest and host commit; geometry/region digests; units/frames; load cases; material/process references; objectives; constraints; service envelope |
| `GeometryArtifact` | Role; content hash; byte size; media/schema type; units; coordinate frame; geometry tolerance; source lineage; topology/mesh checks |
| `RegionBinding` | Persistent host name; body/instance identity; source revision; exactness; exported object and face mapping; semantic role |
| `MaterialProcessProfile` | Immutable material card; printer/nozzle/filament identity; effective recipe; orientation conventions; calibration dataset; applicability limits |
| `RunManifest` | Input digest; backend/tool versions and hashes; seed; solver and optimizer settings; resource budget; attempt/lease generation |
| `Candidate` | Geometry digest; orientation; profile digest; generating run; reconstruction history; individual load-case results |
| `AnalysisResult` | Mesh and field digests; residuals; convergence; constitutive model; result units; tolerances; warnings; applicability |
| `ManufacturingResult` | Exact geometry/profile/slicer identity; toolpath/project digests; feature checks; material/time estimates; parser coverage |
| `ValidationRecord` | Claim tested; method; specimen/process IDs; raw measurements; uncertainty; acceptance criterion; reviewer and outcome |
| `ExportManifest` | Exact candidate, analysis, manufacturing, and validation references; file hashes; missing or failed evidence |

An artifact role is explicit: `source_cad`, `engineering_surface`, `optimization_domain`, `analysis_mesh`, `display_mesh`, `print_mesh`, or `toolpath`. A display mesh cannot be silently promoted to an analysis input.

Define serialization once in the Rust contract library. Canonical manifest bytes must have stable field ordering, explicit numeric rules, and golden cross-language fixtures; reject non-finite values and normalize negative zero where identity requires it. Hash stored bytes rather than asking every backend to independently regenerate a supposedly identical JSON representation. Schema migrations produce new manifests and preserve originals.

### Units and coordinate frames

SolidCraft uses millimetres and radians with Z up; use **metres, kilograms, seconds, newtons, pascals, and kelvin** inside the engineering contract. Keep original units in provenance and convert at ingestion and display. Explicitly transform forces, moments, positions, and material axes. Never infer an STL unit. [Host conventions](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/AGENTS.md).

Store named transforms among CAD world, part, analysis, build plate, and material frames. The build transform changes manufacturing orientation and constitutive axes relative to the part; it does not change the part's service load direction. Persist the transformation convention, handedness, and tensor/shear ordering. Automated tests must catch mirrored frames, degree/radian mistakes, and millimetre/metre scaling errors.

### Material and process information

Reuse SolidCraft's material-card schema rather than duplicating its scalar-property definitions. Wrap a captured card with the additional process record. A valid elastic block must share conditions and provenance; a filament label such as PLA or PETG is not a constitutive model. Preserve the distinction between assigned CAD density, measured printed density, and filament density used for extrusion estimates.

For orthotropy, retain the card's `E1/E2/E3`, `G12/G23/G31`, and reciprocal Poisson convention. Build a positive-definite compliance matrix, invert it consistently, and rotate the full stiffness tensor. A directional Young's modulus query is useful for inspection but is insufficient to assemble a general 3D elastic model. [Existing constitutive conventions](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/physical-material-cards.md).

The process extension includes nozzle diameter, extrusion width, layer height, wall/skin strategy, infill pattern and fraction, raster sequence, temperatures, speeds, cooling, filament conditioning, batch, machine calibration, and slicer/profile digests. Calibration also records specimen geometry, orientation, age, moisture, test temperature/rate, measurement uncertainty, and raw evidence. Changing a profile triggers a new applicability check, not an automatic transfer of the old calibration.

### Compatibility

Version study, artifact, material-process, protocol, and backend contracts separately. Handshake on supported schema ranges and capabilities such as `linear_orthotropic_3d`, `plane_stress`, `hex8`, or `prismatic_mesh`. Reject unsupported physics explicitly. A newer client may open historical metadata without being allowed to resubmit a study it cannot interpret.

## Geometry and boundary-condition transfer

Use a saved native design plus tagged 3MF as the initial host-to-worker surface package. Include a sidecar mapping from each exported object/face index to the source's persistent body/face identity and the exact capture digest. The tags identify faces within an export; they are not persistent identities across CAD revisions. Preserve the export tolerance, and verify that it resolves the smallest interface and printable feature. [Tagged export semantics](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/formats/3mf-face-tags.md).

A boundary-binding preflight must check that every required region exists, has nonzero measure, resolves uniquely, and lies on the intended body. Splits, merges, unverified naming, and changed interface areas require explicit rebinding or a defined, tested region rule. Do not use nearest-face matching as silent recovery. Store a visual preview of each resolved region for inspection.

Apply these geometry stages:

1. Validate manifoldness, orientation, finite coordinates, self-intersections, closed volume where required, and component count. Record geometric tolerances in physical units.
2. Separate designable, preserved, and prohibited regions. Reject inconsistent overlaps. Preserved holes include their voids, mating surfaces, and a finite attachment collar.
3. Create a regular density grid for optimization, with documented boundary treatment. Fix preserved cells to material and prohibited cells to void. Geometry classification errors must not erase thin preserved regions.
4. Transfer distributed loads by integration over physical patches and verify total force and moment. Supports specify constrained degrees of freedom. A point-load option is restricted to analytic fixtures; it is not the default for a mounting interface.
5. Extract a candidate boundary, enforce connectivity, and measure deviation from preserved geometry and keep-outs. Do not silently delete disconnected components or heal across an interface.
6. Generate a distinct final-analysis mesh, then reapply boundary conditions from the immutable region definitions and reanalyze the resulting geometry.

For constant-thickness parts, use constrained planar triangulation followed by extrusion to create a boundary-conforming prism mesh. `spade` supplies Rust 2D constrained triangulation; domain classification, hole handling, quality control, extrusion, and boundary labels remain our work. This is a bounded meshing strategy, not a general 3D tetrahedral mesher. [Spade documentation](https://docs.rs/spade/latest/spade/).

General 3D support requires a separate mesher selection in Stage 0 and qualification before full release. Compare external **Quartet** and **fTetWild** with the same curved, thin-feature, hole, and interface-preservation fixtures. Quartet documents watertight surface input and approximate tetrahedralization under an ISC license. fTetWild documents tolerance-envelope control and MPL-2.0 licensing, with additional dependencies requiring inspection. Neither is accepted on the basis of its license label or a successful mesh alone. Check boundary displacement, preserved holes, slivers/Jacobians, component connectivity, region-label transfer, memory, and solver refinement. [Quartet](https://github.com/crawforddoran/quartet), [fTetWild](https://github.com/wildmeshing/fTetWild).

If remeshing changes a tagged surface, explicitly reconstruct the region map within a measured tolerance and refuse ambiguous classifications. A mesher's ability to repair a model does not authorize changing a mounting interface. A structured-grid solution can support early search, but does not by itself close the final-surface verification gate for arbitrary 3D parts.

For early topology search, use quadrilateral elements only when plane-stress assumptions are satisfied; otherwise use a three-dimensional structured hexahedral domain. Final 3D verification remains necessary for the shortlisted print geometry. Through-thickness resolution, locking, and curved-interface approximation must be covered by refinement studies.

Do not promise arbitrary mesh-to-STEP conversion. For the first part family, reconstruct planar contours and extrude them through native commands where tolerances and topology permit. Mesh-only candidates remain mesh-only. Any smoothing, CAD reconstruction, hole correction, or user edit creates a new candidate and invalidates its previous structural and slicing results. The fork's I/O tests distinguish mesh exports from STEP-capable solids. [I/O implementation](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/crates/io/src/lib.rs).

## Numerical backend decision

| Option | Strength | Cost or unresolved issue | Recommendation |
|---|---|---|---|
| MFEM executable | Documented FEM spaces, mesh types, solvers, refinement, and CPU/GPU expansion paths | C++ packaging; custom orthotropic operator and sensitivity integration; external-tool policy | Independently built reference for selected research comparisons; product use undecided |
| Focused Rust kernel | Preserves an entirely Rust implementation | We own element formulation, assembly, boundary conditions, error estimation, and verification | Current Hex8 research qualification target; production selection remains open |
| Fenris | Rust finite-element abstractions and assembly | Current public docs discourage production use and warn of unstable APIs and incomplete testing | Research spike only; no production dependency commitment |
| Gmsh | General volume meshing and CAD exchange | Published GPL terms conflict with treating it as an ordinary embedded dependency under the fork's rules | Deferred external-tool option, not required for the first part family |
| Existing SolidCraft material queries | Existing data validation and directional-modulus inspection | No structural solve | Reuse for authoring, never substitute for FEA |

Sources: [MFEM features](https://mfem.org/features/), [MFEM examples](https://mfem.org/examples/), [MFEM BSD license](https://github.com/mfem/mfem/blob/master/LICENSE), [faer](https://docs.rs/faer/latest/faer/), [Fenris status](https://docs.rs/fenris/latest/fenris/), and [Gmsh](https://gmsh.info/).

MFEM's standard elasticity example uses isotropic Lamé parameters. Do not mistake that example for a calibrated orthotropic FDM solver. The backend must implement and verify a tensor constitutive operator, boundary integration, sensitivities, and result extraction. Keep a small isotropic reference path to test the orthotropic model's isotropic limit. [Elasticity example](https://mfem.org/examples/#example-2-linear-elasticity).

The backend spike is complete only when it can solve an analytic bar and bending fixture, pass orthotropic patch/rotation tests, report equilibrium and residuals, produce fields through the contract, cancel cleanly, and run on a clean target machine. Measure memory and elapsed time on the same benchmark for both viable approaches. Select one production backend; maintaining two full solvers is not the initial goal.

The fork requires Rust application code and restricts dependencies. A separate C++ worker in this repository is a proposed external integration, not an assumed exception to that policy. Resolve the product-wide boundary in the backend decision record before implementation. If it excludes MFEM, keep the same architecture and build out the required Rust element/physics subset; an early limited prototype does not satisfy the full 3D product gate. Audit enabled transitive dependencies for any selected binary. [Repository rules](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/AGENTS.md).

## Optimization and manufacturing pipeline

### Baseline formulation

For each admitted orientation and fixed process profile, solve a density-based compliance problem. With filtered/projected design variables, use the following initial formulation:

```text
minimize     sum_l w_l * (f_l^T u_l)
subject to   K(rho, orientation, profile) u_l = f_l
             material_volume(rho) <= allowed_volume
             preserved regions = material
             keep-outs = void
             0 <= rho <= 1
```

Weights, load magnitudes, and volume accounting must be explicit; preserved material counts toward the total limit. Report every load case individually so a weighted objective cannot hide a poor case. Density interpolation uses a positive stiffness floor for numerical conditioning, but residual artificial stiffness is not evidence that a disconnected extracted design works. Reject it at final geometry verification.

Begin with a fixed-orientation minimum-compliance algorithm and verified analytic/adjoint sensitivities. Optimality-criteria updates are suitable for the bounded baseline; more general constraints may require another optimizer after algorithm and implementation-license review. Do not treat a downloadable research implementation as automatically reusable product code. [DTU reference implementations](https://www.topopt.mek.dtu.dk/apps-and-software).

Add mass minimization as a first-class generation objective once displacement-constrained search is verified. A bounded sweep over material budgets can initially discover feasible mass/stiffness tradeoffs; it must not claim a global minimum. Direct constrained optimization may replace that search after its gradients and convergence are tested. Enable strength/safety-factor constraints only for profiles and failure models that support those claims.

Add length-scale control using filtering and projection, with erosion/intermediate/dilation fields where appropriate. Record physical feature-size targets and boundary treatment rather than exposing only a grid-dependent filter radius. Calibrate settings against geometric test cases; the robust formulation does not automatically prove printability. Research supports explicit treatment of solid and void scales and deposition resolution. [Robust length scales](https://arxiv.org/abs/2101.08605), [nozzle-aware topology optimization](https://arxiv.org/abs/2105.08115).

### Search and convergence

Use a finite orientation set first. Keep orientation as a discrete outer-loop choice and density optimization as the inner loop. Reuse geometry preparation when valid, but recompute the constitutive rotation and manufacturing assessment for each orientation. Adding variable profiles later increases the calibration space as well as the computational search space.

Generate geometrically distinct alternatives by varying material budgets, admissible starting fields, manufacturing constraints, and qualified process choices. Record those choices and seeds. Cluster outcomes using occupancy/topology descriptors and normalized geometric distance, removing near-duplicates from the default gallery while preserving their run history. Different optimizer iterations or copies of one shape at different angles are not sufficient evidence of a geometry-generation capability. Do not promise that a nonconvex search finds every topology or the global optimum.

Keep the numerical worker alive across an optimization run so meshes, assembly structure, and reusable solver state are not rebuilt through a new process on every iteration. Exchange bounded density/result buffers and control messages; keep sparse matrices within the numerical process. Checkpoint at iteration boundaries using backend-compatible state.

Persist objective/constraint histories, linear-solver residuals, design change, projection continuation, gray fraction, and connectivity. A run ending at an iteration or time limit is not automatically converged. A candidate may remain available for inspection while its numerical checks are incomplete. Finite-difference sensitivity checks must include filtering, projection, and material rotation terms.

Keep a Pareto comparison of deformation/compliance, printed mass, print time, and support burden. First filter candidates by required evidence and explicit constraints; then show tradeoffs. Do not combine unknown metrics into a single quality score or rank a failed solve alongside verified results without clear separation.

### FDM fidelity levels

| Level | Model | Permitted interpretation |
|---|---|---|
| F0 | Synthetic or generic material; software fixtures | Demonstrates workflow and numerical implementation only |
| F1 | Effective orthotropic properties calibrated for one recipe and envelope | Predicts supported small-strain response within that envelope |
| F2 | Validated spatial shell/infill and deposition-direction representation | Predicts supported changes in paths and local structure |
| F3 | Calibrated damage, creep, joints, or other advanced physics | Makes only the specific claims supported by its validation records |

FDM research supports coupling deposition pattern with anisotropic behavior, but the reviewed hybrid-path paper demonstrates two-dimensional numerical cases and identifies physical validation and 3D extension as future work. It is a method reference, not a ready-made validated backend. [HDP topology optimization paper](https://pmc.ncbi.nlm.nih.gov/articles/PMC7463923/).

### Slicer integration

Use a user-installed, pinned **PrusaSlicer** executable as the first proposed external adapter. Record executable identity, version/help output, effective settings, environment, source mesh, placement, generated project, and toolpaths. The current unversioned CLI wiki URL redirects; probe the actual installed tool instead of building against an old wiki command list.

PrusaSlicer is a reference adapter, not the manufacturing abstraction. Implement a second independently tested slicer adapter before the full platform gate. Translate only settings with known semantics, preserve the effective tool-specific profile, and refuse silent substitution of wall/infill rules. A printer profile, slicer profile, and calibrated material/process profile have separate identities even when a vendor ships them together.

Preserve both the engineering exchange mesh and a slicer project. A geometry-only 3MF and a PrusaSlicer project are different artifacts: the latter includes process settings and modifiers. Do not overwrite the source package when a slicer drops custom face tags. [Prusa project format](https://help.prusa3d.com/article/saving-projects-as-3mf_1773).

The adapter must disable untrusted post-processing scripts and network/printer upload actions, launch with structured arguments, and operate in an isolated job directory. Detect unsupported G-code dialect features rather than silently skipping them. For the first parser, explicitly request and verify an ASCII/linear-move configuration, or refuse outputs requiring unsupported binary/arc handling. Profiles that invoke unsupported commands cannot earn a completed path assessment.

Check build volume, placement, missing thin features, disconnected islands, wall/skin coverage, support access, and estimated material/time. Compare sliced occupancy and deposition directions with the model's calibration assumptions. Sparse infill is never treated as solid plastic by applying a simple mass fraction. Until an F2 model is validated, unsupported recipe/path changes invalidate structural applicability.

PrusaSlicer publishes AGPL terms; do not link or vendor its implementation into the fork. The external integration and any binary distribution need a documented policy decision. Manual import of a slicer project/toolpath is a workflow fallback, but still needs the same identity and assessment checks. [PrusaSlicer license](https://github.com/prusa3d/PrusaSlicer/blob/master/LICENSE).

## Durable execution and storage

### Local service and protocol

Use a per-user native Rust service, started explicitly or by the desktop adapter, with lifetime independent of the CAD window. Native clients use a permission-restricted Unix socket or Windows named pipe. Keep transport-neutral request types so a later authenticated HTTP gateway can support remote workers. The browser does not receive arbitrary access to a native filesystem or process launcher.

The proposed API has these operations:

| Operation | Behavior |
|---|---|
| `capabilities` | Return versions, admitted physics/mesh types, limits, and backend identities |
| `capture` | Publish a validated immutable study revision and all referenced inputs |
| `preflight` | Check applicability, input integrity, resources, and available capabilities |
| `submit` | Recheck admission and return a persistent job ID using an idempotency key |
| `status` / `events` | Return phase, counters, attempt identity, structured errors, and a resumable event cursor |
| `cancel` | Persist cancellation before signaling the worker; make repeated requests harmless |
| `results` | Return candidate/result manifests and artifact handles, not huge inline arrays |
| `export` | Export the explicitly selected immutable candidate and evidence bundle |

A repeated idempotency key with identical inputs returns the same job; reuse with different inputs is an error. Request scope includes the project and caller, so another project cannot accidentally reuse a key. Preflight is advisory about available resources; submission reserves them transactionally.

### State and recovery

```mermaid
stateDiagram-v2
    [*] --> queued
    queued --> running: lease acquired
    running --> publishing: outputs verified
    publishing --> completed: manifest committed
    queued --> cancelled: cancel
    running --> cancelling: cancel requested
    publishing --> cancelling: cancel before final commit
    cancelling --> cancelled: worker stopped
    running --> interrupted: lease expired
    publishing --> interrupted: service restart
    interrupted --> queued: explicit retry or compatible checkpoint
    interrupted --> failed: recovery impossible
    running --> failed: numerical or process error
    publishing --> failed: invalid output
```

Store phases such as meshing, solving, extracting, slicing, and reassessing separately from the job state. Progress counters are phase-specific and are not a promised completion time.

Use at-least-once execution with **single accepted publication**, not a claim of exactly-once computation. Each attempt gets a monotonically increasing lease generation. Heartbeats and every output publication check that generation and the cancellation state. A late worker cannot overwrite a retry or publish after cancellation wins the commit race. If completion commits first, a subsequent cancel reports that the job is already complete.

A crash leaves an interrupted attempt and its diagnostics. Resume only from a validated checkpoint whose study, backend, algorithm, mesh, and precision identities match; otherwise restart from immutable inputs. Closing SolidCraft leaves service work running and reconnectable. Deleting a study or exiting the service is a separate action with explicit active-job handling.

### Artifact publication and lifecycle

Use a service-owned SQLite catalog on a local filesystem and an immutable file store. The catalog tracks projects, revisions, jobs, attempts, events, artifact references, and validation records. Workers receive job-directory paths and opaque artifact handles, not database credentials. One service coordinates writes.

Write output to a temporary file, validate it, hash it, sync it, and atomically publish it under its digest. Only then commit the result manifest and references in SQLite. A crash between file publication and catalog commit can leave an orphan; recovery reconciles it or garbage collection removes it after a grace period. A database reference must never point to a partially written artifact.

Keep WAL databases off network shares. Pin a SQLite build containing the documented WAL-reset fix; the current SQLite guidance lists 3.51.3 or later and specific backports. Use transactional backup or a quiesced checkpointed backup rather than copying only the live main database file. [SQLite WAL guidance](https://sqlite.org/wal.html).

Garbage collection marks artifacts reachable from retained study revisions, runs, exports, checkpoints, and validation records. It sweeps only unreferenced objects after active leases and retention rules are checked. Removing a candidate from a comparison does not delete its evidence. Preserve the distinction between hiding, archiving, and permanently deleting data.

Portable packages contain manifests and required artifacts with relative, digest-checked references; they do not depend on absolute workstation paths. Import rejects path traversal, symlinks escaping the staging root, oversized archives, and incompatible required schemas. Detached packages can be inspected without running a solver.

## Validation and engineering claims

Treat numerical verification, manufacturing checks, and experimental validation as separate dimensions. A completed job does not imply any of them passed.

| Evidence dimension | Example states |
|---|---|
| Input/reference integrity | Complete; unresolved region; missing material; incompatible profile |
| Numerical verification | Passed; failed; not run; convergence incomplete |
| Manufacturing assessment | Passed for the recorded recipe; failed; unsupported parser/profile |
| Calibration applicability | Within tested envelope; outside envelope; provisional data |
| Physical validation | Tested for named claims; not tested; failed |
| Revision relationship | Current; historical; derived geometry awaiting reanalysis |

A visible result claim should be specific, such as “predicted elastic displacement under load case A using profile P.” Do not display a universal safety factor from scalar material-card strengths. Directional strength, joint behavior, and layer failure need a calibrated failure model before they support strength claims.

### Numerical verification program

Use original fixtures with known equations and published benchmark definitions. Cover rigid-body modes, a constant-strain patch, uniaxial extension, shear, cantilever bending, an orthotropic rotated block, multiple load cases, and a mounting-interface transfer case. Verify force/moment balance, strain energy, constitutive symmetry/positivity, coordinate invariance, and derivative consistency. Compare the final-geometry solution on successively refined meshes; matching the optimizer's own coarse grid is insufficient.

The following are **proposed development targets**, not measured performance or universal engineering tolerances. Fix their precise norms and fixture ranges in the first benchmark specification, before evaluating implementations.

| Check | Initial proposed gate |
|---|---|
| Small analytic fixtures | Relative error below `1e-6` for quantities with exact discrete solutions, using an absolute floor near zero |
| Linear solve | Scaled residual at or below `1e-8` for well-conditioned fixtures; report failure to reach it |
| Boundary transfer | Force and moment errors below `1e-6` relative to explicitly defined nonzero reference scales |
| Sensitivities | Directional finite-difference agreement within `1e-4` over a step-size sweep on smooth small fixtures |
| Final geometry refinement | Under 2% change in compliance and selected displacements over the last two refinements, with stable trends |
| Physical stiffness pilot | Predeclared target around 10% prediction error, evaluated alongside measurement uncertainty and specimen variation |

Stress maxima at singular corners or idealized restraints are not mesh-convergence targets. Define finite regions or structural stress measures before using stress in comparisons. Highly ill-conditioned, nearly incompressible, or unsupported material states must be refused or routed to an appropriate formulation; a small residual alone does not establish an accurate solution.

### Calibration and physical program

Calibrate one machine/material/recipe before expanding. Measure dimensions and mass, directional tensile/compressive response where relevant, shear/coupling information sufficient for the chosen orthotropic model, and repeatability. A small set of tensile moduli does not identify all nine orthotropic elastic constants. If some constants are inferred, label them and test the effect of that assumption.

Separate calibration specimens from held-out part validation. Use several independently printed specimens per condition, with sample count justified by observed variability and the required claim. Track filament batch, drying, thermal history, print position/orientation, age, and test setup. Compare conventional and generated parts under the same process, load, and measurement conditions. Rank improvements only when they exceed the combined numerical and experimental uncertainty.

The need for process-specific calibration is supported by NIST's investigation of inter-layer weld formation and thermal/material history. Long-duration service is a separate boundary: printed PLA experiments show creep and physical-aging effects, including behavior below the glass-transition temperature. Neither paper supplies universal constants for the user's printer or filament. [NIST weld research](https://www.nist.gov/publications/weld-formation-during-material-extrusion-additive-manufacturing), [PLA creep research](https://arxiv.org/html/2302.11240v2).

## User experience and automation

Add a study workspace using the host's visual system. Keep geometry central, with a study tree for regions/load cases and an inspector for the selected item. Distinguish preserved, designable, and prohibited volumes with consistent colors and labels; show force directions, support degrees of freedom, and material/build axes directly in the viewport.

Provide a guided sequence: **Geometry → Loads and supports → Material and process → Checks → Generate → Compare → Export**. Users may revisit earlier stages; changes visibly invalidate only affected evidence. Show the physical meaning and units of each setting. Keep mesh/optimizer controls in an advanced panel while surfacing inadequate resolution or unsupported assumptions in ordinary language.

The comparison view should synchronize camera, deformation scale, and field color range. Display raw load-case results, printed mass/time estimates, support metrics, and evidence states. A stress/displacement contour must identify its units, mesh, load case, and deformation exaggeration. Missing fields remain visibly missing rather than acquiring a zero value.

Export selects an explicit candidate revision and profile. Historical candidates remain exportable with their historical label and manifest; the application must not silently substitute current editor geometry or a newer print recipe. Offer a complete evidence bundle as well as the printable geometry.

AI assistance can draft study inputs, explain missing information, and summarize tradeoffs through the same commands. It cannot invent calibration data, silently choose service loads, change evidence states, or bypass required checks. Material-source strings and imported comments are inert data. Automation returns structured refusal reasons such as `REGION_AMBIGUOUS`, `PROFILE_OUTSIDE_CALIBRATION`, or `BACKEND_UNSUPPORTED`.

## Performance, security, and delivery

Start with CPU execution and one heavy job per workstation. Admit work using estimated peak memory, thread count, disk space, and time budget, then record actual usage. Do not oversubscribe independent candidates when each solver already uses multiple threads. Cancellation should be checked between iterations and process termination should cover child process groups.

As a sizing example, an `80 × 40 × 10` hexahedral grid contains 32,000 cells and 109,593 unconstrained displacement degrees of freedom. This is a benchmark size, not a runtime claim. Sparse matrix storage, preconditioner/factorization fill, multiple candidates, and checkpoints dominate beyond the density array. Measure these before setting shipping limits or buying compute.

Proposed UI targets are under 250 ms for service status/cancel acknowledgements and no numerical work on the UI thread; measure p95 on a named reference machine under load. Geometry capture and large result transfer are explicitly asynchronous phases. Downsample display fields independently of the full-resolution scientific artifacts.

Local transport uses OS identity and restricted permissions. Any future HTTP gateway requires explicit pairing/authentication, exact origin controls for browser use, and TLS outside loopback. Never expose the service merely by binding to all interfaces. External tools receive bounded inputs, controlled environment variables, no arbitrary user-supplied shell commands, and explicit output limits.

Ship a compatibility manifest recording host commit, contract versions, backend build/dependencies, slicer compatibility, and schema migrations. Keep the previous working service/backend available for rollback. Update tools only through a new versioned configuration; existing results retain their original identities. Numerical regression fixtures and restart/cancellation tests accompany each release. Physical calibration is not automatically transferable across changes affecting the modeled print process.

## Delivery stages and exit gates

Stages are evidence-driven. Estimates should follow the backend and geometry spikes; calendar promises before those results would hide the largest uncertainties.

| Stage | Deliverable | Exit evidence | Dependencies |
|---|---|---|---|
| 0. Contracts and feasibility | Host build/capture, backend and general-3D-mesher comparison, adapter contracts, component policy record, benchmark specification | Reproducible build; tagged region transfer; analytic solve; selected numerical/meshing routes and reference process | Architecture review; reference fixtures and external-tool decisions |
| 1. Durable integration | Study schema, source capture, service/queue/store, mock worker, result import | UI remains responsive; close/reopen reconnects; restart, cancellation, duplicate submission, stale publication, and export identity tests pass | Stage 0 contract and host seams |
| 2. Verified baseline analysis | Orthotropic analysis of fixed geometry; fields and material/profile checks | Patch/rotation/units/equilibrium/refinement gates; calibration specimen plan and recorded raw data | Backend selected; geometry and reference handling qualified |
| 3. First generation | Constant-thickness reference optimization; distinct geometries/orientations; extraction and 3D reanalysis | Derivative checks, convergence, connectivity, preserved-interface fidelity, reproducible baseline comparison | Stage 2 numerical foundation |
| 4. Manufacturing closure | Pinned slicer, path assessment, profile-bound results, complete export bundle | Repeatable slicing; feature checks; applicability refuses unsupported recipes; printed shortlist and held-out deformation comparison | Stage 3; calibrated fixed recipe |
| 5. Universal 3D generation | Qualified 3D meshing/search/extraction; mass/displacement objectives; broader reconstruction; multiple printer/material/slicer configurations | Non-extruded 3D outcomes; boundary/mesh/refinement checks; adapter independence and user-added profiles; stated universality matrix | Stages 0–4; general mesher qualified |
| 6. Full workflow pilot | Fusion-style setup/generate/explore/create/refine/export workflow across representative families with intended users | Distinct feasible geometries from functional requirements; usability evidence; held-out printed-part agreement within declared envelopes | Stages 1–5 |
| 7. Richer physics and processes | Variable paths/infill, calibrated strength, creep, joints, and other declared capabilities | Separate numerical and physical gates for each feature; unchanged baseline regressions | Proven platform; capability-specific research |
| 8. Remote and scale | Browser companion, remote workers, parallel candidate search, optional GPU | Authentication/isolation, recovery across disconnection, identical input/result semantics, measured performance benefit | Stable contracts and observed demand |

The Stage 1 vertical slice captures a synthetic study and exercises a mock candidate lifecycle; its [completion evidence](evidence/stage-1.md) defines what was verified. Stage 2 research workflows add numerical analysis and analytic fixtures, while the [gate audit](evidence/stage-2-gate-audit.md) records the evidence still needed before qualified analysis or a complete real-host workflow can be claimed.

Suggested ownership is one CAD/UI engineer, one service/data engineer, a computational-mechanics owner, and an FDM experimental owner. These are responsibilities, not a staffing requirement. Someone must own the validity of each engineering claim even when one person fills several roles.

## Architecture decisions and unresolved choices

| Decision | Proposed disposition | Revisit trigger |
|---|---|---|
| Primary host | SolidCraft fork selected by the user | A demonstrated blocker on the agreed benchmark |
| CAD and engineering separation | Keep native authoring; external durable service | No planned change |
| Persistence | Immutable manifests/artifacts plus local SQLite catalog | Multiple independent service writers or hosted multi-user operation |
| Geometry transfer | Tagged 3MF plus native snapshot and name map | Qualified richer exchange improves a concrete workload |
| Initial solver | MFEM spike preferred; Rust-only fallback explicitly scoped | Product-wide language policy or failed numerical/packaging gates |
| Universality | Printer/material/slicer/part-family independent core; general 3D in full-release scope | Broader manufacturing process beyond FDM/FFF requested |
| Meshing | Regular search grid; prismatic reference path; qualified general 3D adapter required | Geometry family exposes a demonstrated meshing limitation |
| Manufacturing | Universal adapter contract; PrusaSlicer as first reference; second adapter required | New dialect/process or distribution policy requires another adapter |
| Plugin mechanism | Native host integration | Executable plugin runtime and required APIs are implemented and tested |
| Cloud/GPU/AI optimization | Deferred | A measured workload or validated method justifies the added complexity |

Before implementation, select reference test hardware/materials and fixtures, settle external numerical/meshing/slicer policy, and define the numerical/physical acceptance criteria. These are feasibility and validation choices within the universal product direction, not requests to restrict the product to a printer or bracket. Platform support should be established through a tested Windows/macOS/Linux packaging matrix, beginning with one reference environment.

The main risks are incorrect boundary attachment, uncalibrated material assumptions, geometry changes after optimization, unavailable general meshing, and numerical dependencies that do not fit the product policy. The architecture contains them through strict capture, explicit applicability, reanalysis, qualified adapters, and staged reference benchmarks. Full completion requires geometry generation and exploration across the universal scope, supported by reproducible engineering evidence.
