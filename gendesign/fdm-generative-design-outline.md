# FDM Generative Design Tool — Preliminary Outline

Date: 2026-10-16; integration target updated 2026-10-25  
Status: Research and architecture outline; no implementation or engineering validation completed.

The [architecture plan](docs/architecture.md) and [research assessment](docs/research/2026-10-25-architecture-research.md), dated 2026-10-25, expand this outline and supersede its preliminary integration details. They incorporate the fork's existing material cards, persistent naming, tagged 3MF, and current plugin/runtime boundaries.

Confirmed product scope: Fusion-style generation of alternative 3D part geometries from functional requirements, with universal printer/material/slicer profiles. Any single-printer recipe or planar bracket below is an early validation fixture, not a product restriction; general 3D generation is required for the full platform.

## Objective and agreed direction

Build a generative design tool comparable in workflow to Autodesk Fusion's generative design capability, specifically for **FDM/FFF printing of plastic mechanical parts**. Time is not a limiting factor. Reuse an existing CAD environment where practical instead of duplicating its modeling and interaction infrastructure.

The primary integration target is **SolidCraft**, using the user's fork [caminers/solidcraftme, branch `main`](https://github.com/caminers/solidcraftme/tree/main). This replaces the earlier Cadcrap host proposal. Keep the engineering worker and study format independent of the host; FreeCAD remains a possible future adapter. Fusion is a workflow reference, with any future adapter subject to the target repository's commercial-CAD restrictions. No solver has been selected.

The intended output is a candidate **geometry plus print orientation and print profile**, accompanied by traceable performance predictions and validation status. Example parts include brackets, mounts, plates, gussets, and eventually more complex frames and housings.

## Product workflow

1. Create or import geometry and define the allowable design region.
2. Identify interfaces to preserve: mounting faces, holes, insert locations, and connection regions.
3. Specify keep-out regions, loads, supports, and multiple load cases.
4. Select a calibrated material/process profile, service temperature, and load duration.
5. Generate alternatives across geometry, orientation, and eventually print settings.
6. Slice shortlisted candidates and inspect the resulting print paths.
7. Compare predicted performance, printed material, estimated print time, and support requirements.
8. Export a printable model and recorded print configuration; provide editable CAD where supported.
9. Reanalyze the final geometry and validate representative printed parts physically.

Fusion's documented setup and outcome workflow are useful product references, not descriptions of the implementation we would build:

- [Study setup](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-SETUP-STUDY.htm)
- [Objectives and manufacturing constraints](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-DESIGN-CRITERIA.htm)
- [Creating editable designs from outcomes](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-EXPLORE-DESIGN-FROM-OUTCOME.htm)
- [Validating designs created from outcomes](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-WORK-CREATED-DESIGN.htm)

## What the FDM focus changes

The printed structure depends on both geometry and manufacturing settings. A model analyzed as solid plastic does not automatically retain that analysis when printed with sparse infill.

Each study should record:

- Filament identity and calibrated directional stiffness and strength data.
- Printer, nozzle diameter, extrusion width, layer height, and relevant process settings.
- Build orientation, perimeter count, top/bottom layers, infill pattern, and infill density.
- Support strategy, removal access, bridges, and minimum printable features.
- Expected loads, temperature, duration, and applicable environmental conditions.
- Calibration evidence, assumptions, and the range in which predictions have been validated.

### Engineering priorities

| Concern | Required capability |
|---|---|
| Direction-dependent behavior | Material axes tied to build direction and, as fidelity increases, extrusion paths |
| Layer separation | Direction-sensitive failure assessment calibrated against tests |
| Walls and infill | Effective-property or explicit models matched to the actual printing recipe |
| Sustained loads | Creep assessment within a stated temperature and duration range |
| Thin members | Buckling checks where relevant |
| Bolts and inserts | Preserved connection geometry and representative joint tests |
| Manufacturing variability | Repeated specimens and recorded printer/material/settings |
| Slicing changes | Detect lost features, insufficient walls, disconnected regions, and support problems |

Start with one filament, printer, and fixed high-density recipe using calibrated directional properties. High density does not make a printed part equivalent to bulk material. Broaden to variable infill, additional materials, and detailed toolpath models after validation.

Relevant research:

- [Topology Optimization for FDM Parts Considering the Hybrid Deposition Path Pattern](https://pmc.ncbi.nlm.nih.gov/articles/PMC7463923/)
- [Experimental and numerical investigation of printed PLA creep](https://www.sciencedirect.com/science/article/pii/S1751616123003788)
- [Physical aging and long-term flexural creep in printed PLA](https://arxiv.org/abs/2302.11240)

## Recommended architecture

Keep the engineering engine independent of the CAD host.

```text
SolidCraft (caminers/solidcraftme) / future host adapters
    |
    v
Versioned study specification and geometry artifacts
    |
    v
Independent optimization and simulation worker
    |
    v
Candidate geometry + orientation + print profile
    |
    v
Slicer adapter -> path inspection -> structural reassessment
    |                                      |
    +----------- refinement loop ----------+
    |
    v
Ranked outcomes, exports, and validation evidence
```

The host handles geometry selection, study authoring, editing, visualization, and job controls. A separate worker handles expensive numerical operations, checkpoints, cancellation, and recovery. Local and remote execution can share the same study contract.

Preserve distinct engineering geometry, optimization representations, analysis meshes, and display meshes. Record units, coordinate frames, material axes, geometry hashes, solver versions, numerical settings, slicer versions, and print profiles. Editing a design or print recipe must invalidate affected results.

Use a versioned study manifest linked to the saved `.solidcraft` design and immutable geometry artifacts; geometry exchange files alone do not preserve engineering studies. Long jobs should return job identifiers promptly and expose progress and status separately.

AI can assist with drafting studies, identifying missing inputs, explaining tradeoffs, and proposing starting geometries. Performance claims should remain grounded in numerical analysis and physical evidence. Clearly distinguish learned estimates from verified solves.

## Integration target and future adapters

| Host | Main benefit | Additional work / limitation |
|---|---|---|
| SolidCraft (`caminers/solidcraftme`, primary) | Parametric 3D modeling, Rust architecture, shared commands, CLI/MCP, and manufacturing exchange | FDM study authoring, worker lifecycle, analysis fields, and reproducible results integration |
| FreeCAD | Existing 3D modeling and FEM workflow; custom workbenches | Integration, dependency packaging, and a polished specialized workflow |
| Fusion (deferred) | Established modeling environment and familiar workflow | The target repository prohibits agents from automating commercial CAD; reconsider only under a compatible project policy |

Build the first integration against the selected SolidCraft fork. Reuse its existing modeling, viewing, commands, and exchange infrastructure, while validating the geometry operations needed by the benchmark. Preserve the shared study contract for later adapters without making another host a prerequisite.

- [FreeCAD workbench creation](https://github.com/FreeCAD/FreeCAD-documentation/blob/main/wiki/Workbench_creation.md)
- [FreeCAD FEM workflow](https://github.com/FreeCAD/FreeCAD-documentation/blob/main/wiki/FEM_Workbench.md)
- [Fusion API manual](https://help.autodesk.com/cloudhelp/ENU/Fusion-360-API/files/UserManualIndex_UM.htm)
- [Fusion custom features](https://help.autodesk.com/cloudhelp/ENU/Fusion-360-API/files/CustomFeatures_UM.htm): marked preview when reviewed; do not make production integration depend on these without rechecking status.

## SolidCraft integration baseline

Reviewed the fork's public `main` on 2026-10-25 at commit [`28689e784ea69dc137a3d750f07d24c28c826eb9`](https://github.com/caminers/solidcraftme/tree/28689e784ea69dc137a3d750f07d24c28c826eb9). Its workspace manifest declares version `0.23.0` and Rust `1.95`. This is a source/documentation baseline, not a tested binary or release certification. The application was not built or run. Record the exact commit used for each integration build; recheck capabilities when advancing from this revision.

Use this fork's source checkout for integration. The inherited README's download links point to upstream SolidCraft releases and do not establish that those binaries contain this fork's revision.

### Reusable foundations

- Separate geometry, sketch, kernel, document, rendering, I/O, engine, UI, and MCP crates; the B-rep kernel boundary wraps `truck`.
- Parametric sketches, constraints, solid features, and an editable feature timeline.
- A shared command registry reached by UI actions, JSON scripts, CLI, and automation.
- Desktop and browser interfaces, headless CLI, MCP, and an authenticated local control channel.
- `.solidcraft` design persistence and existing STEP/STL/3MF exchange paths. Mesh bodies remain distinct from editable CAD solids; the I/O tests explicitly reject STEP export of imported mesh bodies.

[Architecture](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/architecture.md) · [Command registry](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/crates/engine/src/cmd/mod.rs) · [Control protocol](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/control-protocol.md) · [I/O implementation and tests](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/crates/io/src/lib.rs)

### Integration work and evidence still needed

The earlier Cadcrap findings about a primarily 2D drafting model and missing manufacturing exchange do not describe this target. SolidCraft supplies 3D CAD foundations, but their presence does not establish an FDM generative-design workflow or structural accuracy.

Implement and verify study authoring for preserved interfaces, design regions, keep-outs, loads, supports, and material/process profiles. Add durable external jobs with cancellation/recovery, candidate comparison, analysis-field visualization, and result invalidation when geometry or print settings change. Verify watertightness, units, geometry transfer, selection references across edits, and supported import/export paths on representative parts. Existing sketch constraints and material/mass properties are not evidence of a calibrated structural solver.

### Reproducible source baseline

The following commands are a starting point for the implementation milestone, not commands executed during this documentation update. Use Rust meeting the manifest's minimum version and the platform prerequisites in the fork's build/contribution documentation.

```sh
git clone --branch main https://github.com/caminers/solidcraftme.git
cd solidcraftme
git checkout --detach 28689e784ea69dc137a3d750f07d24c28c826eb9
cargo run --locked --release -p solidcraft-cli -- commands
cargo run --locked --release -p solidcraft-cli -- run examples/bracket.json --out bracket.step
cargo run --locked --release -p solidcraft -- --sample
cargo xtask ci
```

Confirm the command registry and bracket export before adding the worker adapter. Then test candidate mesh import and STL/3MF export, including dimensions and closed-mesh checks. The repository CI checks are software gates; they do not validate FDM predictions.

[Workspace manifest](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/Cargo.toml) · [Build instructions](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/building.md) · [Script format](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/scripts.md)

### Integration approach and repository constraints

Initially add native commands in `crates/engine/src/cmd/` and thin panels in `crates/ui-egui/`, backed by an external worker. Proposed commands include `study.create`, `study.solve`, `study.status`, `study.cancel`, and `study.compare`; these are planned integration APIs, not commands to invoke in the reviewed build. Route UI, CLI, and automation through the shared registry. Keep worker execution asynchronous so command handling remains responsive.

The fork's [AGENTS.md](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/AGENTS.md) requires Rust application code, preserved WASM builds, and the existing layer boundaries. Internal units are millimetres and radians with Z up; explicitly convert at the worker boundary and record transforms. Only the kernel crate may use `truck`. The rules prohibit reading, copying, or linking GPL/LGPL/AGPL code, naming OpenCASCADE and FreeCAD among excluded libraries; they also prohibit agents from automating commercial CAD for this project. A separate FreeCAD reference-oracle process is explicitly documented, not blanket permission to embed its libraries. Some referenced `plan/` files are local-only and were not reviewed.

Do not assume the candidate libraries below can be embedded in SolidCraft. Evaluate external worker and slicer arrangements against the fork's project policy and component terms before implementation. A process boundary alone does not establish compatibility. A browser client needs a supported remote/companion worker path rather than native process spawning.

## Components to evaluate, not committed selections

| Component | Potential use | Evaluation needed |
|---|---|---|
| Existing SolidCraft/`truck` kernel | Host geometry, tessellation, and exchange | Reuse through `crates/kernel`; benchmark robustness on the selected part family |
| [Open CASCADE](https://dev.opencascade.org/doc/overview/html/index.html) | Possible external geometry tooling | Excluded as an embedded dependency by the SolidCraft repository policy; not selected |
| [Gmsh](https://gmsh.info/) | Simulation meshing | Robustness, integration, and licensing/distribution fit |
| [MFEM](https://mfem.org/features/) | Numerical infrastructure for custom finite-element analysis | Required physics, optimization coupling, verification, deployment |
| [DTU TopOpt examples](https://www.topopt.mek.dtu.dk/Apps-and-software) | Algorithm references and benchmarks | Applicability and reuse terms for each implementation |
| [BESO](https://github.com/calculix/beso) | Existing CalculiX/FreeCAD topology-optimization prototype | FDM suitability, current compatibility, and project-policy fit |
| [PrusaSlicer](https://github.com/prusa3d/PrusaSlicer) | Command-line slicing and print-path evaluation | Pin versions/profiles; validate automation and distribution approach |

Slicer integration should assess feature survival, local walls/infill, unsupported regions, support removal, printer fit, material consumption, and estimated print time. Slicing is not structural validation.

## Development stages and evidence gates

| Stage | Deliverable | Evidence required |
|---|---|---|
| 1. Integration prototype | One study, external job, returned candidate, and basic visualization | Correct units and geometry transfer; responsive host and reliable job status |
| 2. Calibrated baseline | One filament/printer/recipe and directional elastic analysis | Coupon and simple-part measurements within predefined tolerances |
| 3. Generative workflow | Multiple candidates and build orientations | Convergence checks, mesh refinement, and measured improvement against a baseline |
| 4. Slicer feedback | Actual paths, support checks, mass/time estimates | Features survive slicing; outcomes reproduce from saved settings |
| 5. Broader engineering | Additional materials, creep, buckling, joints, and print recipes | Separate numerical and physical validation for each capability |
| 6. Advanced generation | Joint geometry/process optimization and improved CAD reconstruction | Repeatable benefits across a diverse benchmark set |

Begin with stiffness optimization under a material limit, then add displacement, stress, manufacturing, and robustness constraints. Stress-constrained optimization and editable-solid reconstruction are substantial research tracks. Reanalyze reconstructed and edited geometry.

For SolidCraft, retain flat, constant-thickness parts as a deliberately narrow first engineering benchmark: author a constrained sketch and interfaces, extrude the design region, optimize, return candidate geometry, slice, and compare. This scope limits validation complexity; it is not a limitation of the host to 2D. Planar analysis is valid only for explicitly supported load assumptions. Use appropriate 3D verification for shortlisted parts, particularly where out-of-plane bending, buckling, or layer-direction failure matters.

## Recommended next milestone

Define a small benchmark collection and build a **SolidCraft integration prototype against `caminers/solidcraftme`**:

1. A constrained mounting part authored in SolidCraft, with preserved holes, keep-outs, and an extruded design region.
2. Explicit thickness, units, loads, and one calibrated or clearly provisional print profile.
3. An external optimization job producing several candidates, with saved study inputs, job status, cancellation, and restart recovery.
4. Printable mesh export and repeatable slicing.
5. Candidate import and comparison in SolidCraft against a conventional baseline, with geometry/profile changes invalidating affected results.
6. Predicted-versus-measured deformation on printed specimens.

Use this milestone to validate the selected SolidCraft integration and identify geometry or workflow gaps with reproducible examples. Preserve a shared study format so later adapters do not require a solver rewrite. Host selection is settled for this milestone; successful builds and exports alone do not satisfy the numerical or physical evidence gates.

Open decisions: first printer and filament, representative part family, initial service/load envelope, acceptable validation tolerances, solver/mesher selection, and a worker/slicer distribution approach compatible with the fork's policy.

The project requires expertise in computational mechanics, optimization, geometry, FDM manufacturing, application development, and experimental testing. Compute capacity should follow measured workloads; prioritize reproducibility and profiling before choosing GPU or distributed infrastructure.
