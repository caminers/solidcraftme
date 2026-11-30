# FDM Architecture Research Assessment

Date: 2026-10-25  
Companion to the [architecture plan](../architecture.md).

## Findings that drive the architecture

The product target is **Fusion-style generative design for FDM plastic parts**, with universal printer/material/slicer profiles and general 3D part support. SolidCraft provides a credible CAD host and relevant engineering seams: saved physical-property cards, persistent geometric naming, and face-tagged manufacturing meshes. The largest new responsibilities are geometry generation, a qualified numerical pipeline, durable study/results management, and process-specific validation.

The research supports a local service and replaceable backend architecture. It does not establish that any reviewed library already supplies a calibrated FDM generative-design product. Numerical formulations, geometric fidelity, and printed behavior must be verified at their integration boundaries.

## Fusion workflow reference and universal scope

Autodesk documents a workflow of defining the design space, conditions, objectives, manufacturing method, and materials; generating/exploring outcomes; creating an editable design; and validating or exporting it. That is the product-level reference, implemented independently in SolidCraft. [Study setup](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-SETUP-STUDY.htm), [objectives and manufacturing](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-DESIGN-CRITERIA.htm), [design from outcome](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-EXPLORE-DESIGN-FROM-OUTCOME.htm), [refinement and validation](https://help.autodesk.com/cloudhelp/ENU/Fusion-GenerativeDesign/files/GD-WORK-CREATED-DESIGN.htm).

The plan requires generation of new load-bearing geometry from functional requirements. A fixed-part FEA tool, a slicer, or a parameter sweep over a manually finished part would not satisfy that goal. Topology optimization is the initial numerical generation technique; outcome diversity, manufacturing alternatives, comparison, and editable/printable output make it a complete generative workflow.

The user's universal requirement is reflected in typed extension contracts and a release gate spanning multiple printer/material/slicer configurations and general 3D geometry. A bracket and one recipe are development fixtures only. Calibration coverage stays explicit: extensibility cannot make an unmeasured material/process combination physically validated.

## Research scope and evidence quality

The local workspace contains the preliminary outline and the new planning documents, not a SolidCraft or solver checkout. GitHub's `main` endpoint resolved to `28689e784ea69dc137a3d750f07d24c28c826eb9`; the recursive tree and selected source/documentation files were inspected at that revision. The relevant host declarations are version `0.23.0` and minimum Rust `1.95`.

The investigation covered the host's architecture, command registry, I/O implementation, physical-material commands, naming, plugin preferences, rendering jobs, and browser boundary. External research used official library documentation, project license declarations, original research articles, and NIST publications. No application build, benchmark, dependency audit, or physical experiment was run. Source tests were read where relevant; their presence is not a claim that they passed in this environment.

The FDM hybrid-path article was read through [Europe PMC full-text XML](https://www.ebi.ac.uk/europepmc/webservices/rest/PMC7463923/fullTextXML) after the PMC web page presented an access check. The unversioned PrusaSlicer CLI wiki now redirects to its wiki home; historical CLI documentation is useful context, but implementation must discover and test the chosen binary's actual interface. Repository `plan/` documents referenced by SolidCraft are local-only and were unavailable.

## SolidCraft evidence and implications

All host links below are pinned to the reviewed revision.

| Evidence | Observed capability or limit | Architectural consequence |
|---|---|---|
| [Workspace manifest](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/Cargo.toml) | Rust workspace, `truck` dependencies and local patches, existing `spade` dependency | Reuse the host kernel; record exact builds rather than relying on upstream download badges |
| [Architecture](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/architecture.md) | Geometry/kernel/document/I/O/engine/UI separation | Keep engineering contracts portable and native runtime code at the application boundary |
| [Command registry](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/crates/engine/src/cmd/mod.rs) | Shared command registration; material and rendering commands | Add native study commands reached by UI and automation |
| [Physical material cards](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/physical-material-cards.md) | Isotropic/orthotropic data, SI conventions, sources and conditions; scalar strengths are not a failure envelope | Capture existing cards and add process/calibration records rather than creating a competing property catalog |
| [Material command implementation](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/crates/engine/src/cmd/material_properties.rs) | Directional modulus query; tests explicitly retain a false analysis-solver capability | Treat constitutive inspection as authoring support, not FEA |
| [Persistent naming](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/book/src/dev/naming.md) | History-based names coexist with unverified and fallback paths | Refuse ambiguous engineering references and require resolution before capturing a study |
| [Face-tagged 3MF](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/formats/3mf-face-tags.md) | Face indices on triangles, explicit export conventions and deterministic packaging | Pair each tagged export with its snapshot-specific persistent-name map |
| [I/O source and tests](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/crates/io/src/lib.rs) | Mesh import/export differs from STEP-capable solid export | Keep printable-mesh and editable-CAD deliverables separate |
| [Rendering jobs](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/render-jobs.md) | Snapshot/cancellation behavior exists, but session closure ends work and results have bounded retention | Reuse interaction patterns, build a separate durable simulation lifecycle |
| [Plugin preferences source](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/crates/ui-egui/src/plugins.rs) and [plugin design](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/plugins.md) | Manifest discovery exists; the inspected implementation does not execute plugins | Avoid making an executable plugin framework a prerequisite |
| [Browser API](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/docs/browser-api.md) | Commands run within a tab; reload ends pending work; files use a virtual filesystem | Browser execution requires an explicit service gateway/companion design |
| [Repository rules](https://github.com/caminers/solidcraftme/blob/28689e784ea69dc137a3d750f07d24c28c826eb9/AGENTS.md) | Rust application code, WASM preservation, layer rules, restricted dependency reuse, and commercial-CAD automation restrictions | Keep the host compliant; resolve external numerical/slicer policy before selecting distribution arrangements |

These observations supersede the old Cadcrap assessment. They also refine the first SolidCraft outline: material authoring, geometric identity, and tagged export already have useful implementations, while the simulation service and full study workflow still need their own design.

## Numerical and geometry alternatives

### MFEM as the preferred technical candidate

MFEM documents multiple finite-element spaces and element geometries, refinement, iterative solvers, and parallel/GPU options. Its standard elasticity example is an isotropic cantilever, not a generic FDM material implementation. The proposed backend would reuse its discretization and algebra infrastructure while adding a verified orthotropic constitutive operator, design sensitivities, and our result contract. [Features](https://mfem.org/features/), [examples](https://mfem.org/examples/), [elasticity operator](https://docs.mfem.org/4.10/classmfem_1_1ElasticityIntegrator.html).

The project publishes a BSD-3-Clause license. That is a component fact, not a completed audit of every enabled dependency or a determination that a C++ worker fits the fork's Rust application rule. The architecture therefore makes MFEM adoption conditional on a concrete external-tool decision and a clean-machine packaging/verification spike. [License](https://github.com/mfem/mfem/blob/master/LICENSE).

### An entirely Rust backend

`faer` documents sparse factorizations and linear-operator support, which could support a focused elastic solver. It is linear algebra infrastructure, so the project would still own FEM formulation, integration, assembly, loads/supports, error control, and postprocessing. This increases numerical verification work even if packaging becomes simpler. [faer documentation](https://docs.rs/faer/latest/faer/).

Fenris is closer to a reusable Rust FEM layer, but its current published documentation explicitly discourages production use and warns about API stability and test coverage. That is stronger evidence than assuming readiness from language choice or a feature list. It remains a spike candidate, not the proposed production foundation. [Fenris documentation](https://docs.rs/fenris/latest/fenris/), [maintainer repository](https://github.com/InteractiveComputerGraphics/fenris).

### Meshing and CAD reconstruction

Spade provides constrained Delaunay triangulation in two dimensions. Its documented capabilities justify a planar/extruded reference path; they do not establish a general three-dimensional volume mesher. Domain/hole classification, quality gates, and boundary provenance remain application responsibilities. [Spade](https://docs.rs/spade/latest/spade/).

Gmsh is a general 3D meshing candidate, but its project publishes GPL terms. It is not selected as an embedded dependency under the fork's current rules. Regular optimization grids and an extruded verification mesh support early fixtures; a qualified general-volume-meshing route is required for the full universal release. [Gmsh](https://gmsh.info/).

| General 3D candidate | Published evidence | Selection concern |
|---|---|---|
| [Quartet](https://github.com/crawforddoran/quartet) | Watertight triangle surfaces to approximate tetrahedral meshes; optional sharp-feature treatment; ISC license | Measure interface fidelity, quality, thin-feature resolution, platform builds, and maintenance burden |
| [fTetWild](https://github.com/wildmeshing/fTetWild) | Tetrahedralization with configurable surface envelope; MPL-2.0 declaration; README lists additional build dependencies | Audit the complete dependency closure and test boundary labels, tolerance, and resource usage |
| [JIGSAW](https://github.com/dengwirda/jigsaw) | 2D/3D unstructured meshing; published terms require arrangements for commercial distribution | Not the default for a broadly distributable product without resolving those terms |

Quartet and fTetWild are proposed spike candidates, not qualified dependencies. Their public documentation was inspected; neither was built or benchmarked. A mesher's general robustness claims do not establish preservation of this product's load/support regions. The architecture therefore requires measured geometric deviation and unambiguous region transfer for either route.

Open CASCADE, FreeCAD, and other earlier options are not defaults for the host kernel. The inspected fork already wraps `truck`, and its rules explicitly constrain those alternatives. No prohibited library sources were inspected for this research. A separate process is an architectural boundary; it does not alone settle product-policy or distribution questions.

## Research on topology and FDM behavior

| Primary research | What it supports | What it does not establish for this product |
|---|---|---|
| [Topology Optimization for FDM Parts Considering the Hybrid Deposition Path Pattern](https://pmc.ncbi.nlm.nih.gov/articles/PMC7463923/) — 2020 | Coupling anisotropy with contour and infill path structure using penalization/filtering | A validated 3D solver: its demonstrations are 2D numerical cases and its conclusions call for experimental validation |
| [Analytical relationships for imposing minimum length scale](https://arxiv.org/abs/2101.08605) — 2021 | Relating robust filtering/projection parameters to solid and void length scales | Automatic printability or universal parameter values for a given nozzle |
| [Topology Optimization for Large-Scale Additive Manufacturing](https://arxiv.org/abs/2105.08115) — 2021 | Incorporating deposition resolution into topology design | Direct transfer of large-scale deposition assumptions to a desktop printer/material recipe |
| [Weld formation during material extrusion additive manufacturing](https://www.nist.gov/publications/weld-formation-during-material-extrusion-additive-manufacturing) — 2017 | Inter-layer behavior depends on thermal/material processes and measured weld response | A universal layer-strength discount applicable to all filaments and print settings |
| [Effect of physical aging on the flexural creep in 3D printed thermoplastic](https://arxiv.org/html/2302.11240v2) — 2023 | PLA creep and aging are relevant to sustained service, including below the glass transition | Long-term properties of the user's unspecified filament or a validated accelerated-life rule |
| [DTU TopOpt software references](https://www.topopt.mek.dtu.dk/apps-and-software) | Established compliance-optimization examples and benchmark starting points | Permission to copy every implementation or evidence of FDM product readiness |

The proposed optimization stages are an engineering synthesis of this evidence: first verify fixed-recipe elasticity, then compliance generation, then final-geometry and manufacturing closure, and only later richer constitutive/process models. The plan's numerical targets, service decomposition, and release gates are proposed design choices; they are not results reported by these papers.

## Manufacturing and persistence evidence

Prusa documents its project 3MF as a container for geometry and settings. That makes it useful evidence for a saved manufacturing configuration, alongside the geometry-only exchange artifact. Reproducibility still needs the actual slicer version and effective settings recorded; a project file is not proof that all future tool versions will produce identical paths. [Saving projects](https://help.prusa3d.com/article/saving-projects-as-3mf_1773).

The reviewed historical CLI wiki describes profile loading and command-line overrides. Its current unversioned URL redirects, so implementation should record `--version`/help behavior and test a pinned binary with known fixtures. The proposed adapter also needs explicit dialect/feature coverage for toolpath interpretation. [Historical CLI revision](https://github.com/prusa3d/PrusaSlicer/wiki/Command-Line-Interface/7cc20b4b1b317f0a16bde1858769da0620392036).

PrusaSlicer's published AGPL license means it should not be treated as an ordinary linkable host component under the fork's rules. An external user-installed executable is the proposed technical arrangement, subject to the project's explicit integration/distribution decision. No slicer source implementation was inspected or copied. [License](https://github.com/prusa3d/PrusaSlicer/blob/master/LICENSE).

SQLite's WAL documentation states that the database must remain on a single host and describes a corruption fix in 3.51.3 and selected backports. This supports a local service-owned catalog with a pinned fixed version, explicit backup, and immutable external artifacts. It does not support putting a live WAL database on a shared network drive. [SQLite WAL documentation](https://sqlite.org/wal.html).

## Decisions required by the first feasibility stage

| Question | Default proposal | Evidence needed to close it |
|---|---|---|
| Which reference printer/material/recipe? | Test fixtures within a universal profile system; synthetic data until calibrated | Initial coupon program, then breadth across multiple calibrated configurations |
| Is an external C++ numerical worker acceptable? | MFEM candidate outside the Rust host | Written component boundary and packaged analytic benchmark |
| Is external slicer integration acceptable? | PrusaSlicer as first adapter, with a second required for full release | Policy decision, repeatable paths, and adapter-independent settings contracts |
| How is general 3D supported? | Qualified tetrahedral mesher plus 3D topology search; extruded fixtures come first | Preserved-interface transfer, surface fidelity, mesh/refinement, and non-extruded generation evidence |
| What constitutes acceptable prediction? | Named stiffness/deformation claims in a narrow envelope | Predeclared error/uncertainty criteria and held-out specimens |
| Which desktop platforms ship first? | Select one reference platform before packaging expansion | Clean-machine install, execution, restart, and export tests |

The next implementation action is Stage 0 of the architecture plan: verify the host capture path and numerical backend on a small common benchmark, record the component decisions, and freeze the initial contract. A broad optimizer or polished comparison interface should follow that evidence.
