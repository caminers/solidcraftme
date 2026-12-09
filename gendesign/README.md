# FDM Generative Design

Architecture and research for **Fusion-style generative design for FDM/FFF plastic parts**, integrated with [SolidCraft](https://github.com/tangency-labs/solidcraft) through a pinned, reproducible extension package. The product generates alternative 3D geometries from functional requirements, with extensible support for printers, materials, and slicers.

- [Architecture plan](docs/architecture.md): system boundaries, contracts, numerical and manufacturing pipeline, validation, and staged delivery.
- [Stage 1 plan](docs/stage-1-plan.md): durable-integration requirements and acceptance gates.
- [Stage 2 plan](docs/stage-2-plan.md): verified fixed-geometry orthotropic analysis and calibration requirements.
- [Stage 1 build and usage](docs/stage-1-usage.md): service, SolidCraft integration, protocol, and verification commands.
- [Upstream sync notes](docs/upstream-sync-notes.md): daily fork/upstream checks and integration maintenance.
- [Research assessment](docs/research/2026-10-25-architecture-research.md): current host evidence, technical alternatives, primary sources, and unresolved decisions.
- [Preliminary outline](fdm-generative-design-outline.md): original product direction and integration baseline.

Stage 1 implements a Rust service, immutable capture/artifact storage, durable mock jobs, and a native SolidCraft study workflow. Stage 2 adds an unqualified research analysis worker and host workflow. The Stage 3 prototype adds candidate generation and the **Make a part** panel; generated results remain experimental and do not establish material, strength or print qualification. See the [Stage 1 completion evidence](docs/evidence/stage-1.md), [Stage 2 gate audit](docs/evidence/stage-2-gate-audit.md), and [Stage 3 plan](docs/stage-3-plan.md) for verified behavior and remaining limits.

## Included in the SolidCraft fork

This project is bundled as `gendesign/` in `caminers/solidcraftme`. From that
checkout's root, build both Rust workspaces and run the integrated host:

```sh
cargo build --locked --profile ci -p solidcraft -p solidcraft-cli
cargo build --locked --release --manifest-path gendesign/Cargo.toml -p gendesign-cli
gendesign/target/release/gendesign serve "$PWD/gendesign/.work/runtime"
# In another terminal from the same checkout:
GENDESIGN_SOCKET="$PWD/gendesign/.work/runtime/service.sock" target/ci/solidcraft
```

The source snapshot excludes build caches, outputs and downloaded measurement
archives. Research scripts that use those external datasets still require their
recorded inputs. CUDA is optional; see [the local runtime builder](benchmarks/topopt-cuda/README.md).

## Open generative design

From this workspace, start the service in one terminal:

```sh
target/debug/gendesign serve "$PWD/.work/runtime"
```

In another terminal in the same workspace, launch the installed extension:

```sh
GENDESIGN_SOCKET="$PWD/.work/runtime/service.sock" .work/solidcraft/target/ci/solidcraft --sample
```

The right-hand **Generative Study** panel appears when the service client is configured. Click **Create study** to open **Make a part**. In **Make a part → Print and strength**, choose **Material → Custom** to enter a label, XY/Z Young’s modulus and tensile strength in MPa, Poisson ratio, and density in kg/m³, then click **Apply material**. These values are saved with the study. The current printed-material model derives shear stiffness and caps Z strength at half XY strength. The clean upstream executable does not include this extension. See [build and usage](docs/stage-1-usage.md) for installation and service details.
