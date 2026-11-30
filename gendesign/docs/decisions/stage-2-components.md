# Stage 2 component investigation

Status: **in-tree Rust Hex8 selected as the Stage 2 numerical implementation**; production qualification and mesher selection remain open. Updated: 2026-10-29. The [selection decision](stage-2-solver-selection.md) records the current choice; earlier dated checkpoints retain their original scope.

The selected SolidCraft fork requires Rust application code and prohibits reading, copying, or linking GPL/LGPL/AGPL code. A separately executed C++ tool in this workspace is not automatically a product-wide exception. The final decision must record the actual distribution/dependency boundary; do not place C++ or OS process dependencies in the portable SolidCraft document/engine layer.

| Candidate | Evidence and disposition |
|---|---|
| Rust experimental Hex8/Tet4 | The current packaged Hex8 worker passes the complete S2-03 constitutive, S2-07 solve-benchmark and S2-08 bending/refinement numerical criteria on recorded identities. The [current 12-trial extension/bending resource and six-trial direct-cancellation comparison](../evidence/current-backend-comparison-20261028.md), clean runtime builds/package and real native lifecycle provide current implementation evidence. These Hex8 results do not qualify Tet4, native CAD/meshing, physical material/process applicability, a production contract or the remaining dependency/distribution scope. Selected numerical implementation; production qualification remains open. |
| MFEM 4.10 | Separately built for isotropic comparisons using its serial, no-MPI/no-METIS/no-LAPACK configuration; source archive and binary hashes and measurements are in the [progress receipt](../evidence/stage-2-progress.json). A custom independent fourth-order integrator also agrees with the Rust solver for one rotated orthotropic discrete fixture; see the [comparison](../../outputs/stage2-benchmarks/orthotropic-comparison.json). [MFEM](https://mfem.org/download/) is BSD-3-Clause, but its standard elasticity example uses isotropic Lamé parameters. The custom benchmark is not a qualified production backend; packaging, dependency audit, cancellation and policy remain unverified. Its benchmark executable is external to the product. |
| FieldCraft v0.7.0 | [FieldCraft](https://github.com/tangency-labs/fieldcraft) is a Rust CAE candidate advertised under MIT/Apache-2.0; its full dependency and distribution audit is outstanding. The pinned release could import the captured tagged 3MF, although it could not open the newer native SolidCraft document. Its surface check reported the bracket valid, and an octree Hex8 probe reported 107,471 valid elements, minimum scaled Jacobian 0.311, maximum edge ratio 8.50, and no cracks or duplicate elements. These are the candidate's own diagnostics, not independent qualification. Geometry-tagged support/load sets exported successfully, but their [independent surface comparison](../../outputs/stage2-benchmarks/fieldcraft-face-transfer-comparison.json) exceeded the declared load-moment tolerance. Complete region identity/transfer, unit handling, section inspection, refinement, solver compatibility and reproducibility remain open. Structured hex and tetrahedral attempts failed explicitly. See the [raw probe](../../outputs/stage2-benchmarks/fieldcraft-octree-evidence.json). No backend or mesher selection follows from this probe. |
| Quartet | Research-only external executable; top-level ISC notice and the predicates file's public-domain statement were inspected. No code or binary is included in the application. On the sample bracket, results vary significantly by spacing; an exit-success code occurred despite feature-matching warnings/errors. Region correspondence remains approximate. Complete dependency and output validation plus policy decisions remain before adoption. [Project documentation](https://github.com/crawforddoran/quartet). |
| fTetWild | Its top-level MPL-2.0 license is not enough to clear the binary. Its [build definition](https://github.com/wildmeshing/fTetWild/blob/master/CMakeLists.txt) explicitly requires and links GMP, in addition to other dependencies. [GMP's licensing](https://gmplib.org/manual/Copying) is LGPL-3-or-later or GPL-2-or-later. The documented default configuration therefore conflicts with the fork's no-GPL/LGPL linking rule. Do not build or link that configuration in the host/product. A substitute without that dependency would need a separate, verified implementation and dependency audit before comparison. |

Neither a mesher's approximate surface fit nor an equilibrium residual proves boundary identity, geometric fidelity or physical applicability. The [numerical benchmark specification](../benchmarks/stage-2-numerics.md) and [Stage 2 plan](../stage-2-plan.md) remain the acceptance authority.

The first large-mesh solver resource probe is unfavorable to an assumed lightweight direct-solver path: on the 107,471-element FieldCraft bracket, its symbolic factorization reported 387,501,396 entries (about 3.10 GB of values alone) and refused the exploratory five-million-entry cap. See [the probe](../../outputs/stage2-benchmarks/fieldcraft-solver-probe.json). This is neither a successful solve nor evidence that all hardware or iterative methods fail; compare scalable approaches and memory limits before backend selection.

FieldCraft v0.7.0's released native reader cannot open the host's format 38. An isolated compatibility experiment replaced its SolidCraft geometry dependencies with the pinned host fork and applied [a small API adaptation](../../integrations/fieldcraft/host-geometry-experiment.patch). The geometry crate initially had 28 compilation errors; after adaptation it compiled and rebuilt the captured native bracket with 13 exact face names matching the host face map. The [receipt](../../outputs/stage2-benchmarks/fieldcraft-host-native-rebuild.json) records the source and patch hashes. This uses the same CAD kernel as the host, not an independent oracle, and does not establish that the complete FieldCraft application builds or that native meshing, face areas or boundary transfer are correct. Reproduce the isolated workspace with [the preparation script](../../scripts/prepare-fieldcraft-host-probe.py); it requires the pinned source checkouts and an appropriate offline Cargo cache. Dependency and license audit, application integration and qualification remain open.


A historical preliminary [locked Cargo dependency inventory](../../outputs/stage2-benchmarks/rust-dependency-inventory.json) records 64 resolved workspace packages for `x86_64-unknown-linux-gnu`, including test/dev nodes and resolved feature sets. No package declares a GPL-family license in the captured Cargo expressions; 53 packages are flagged for alternative, combined or exception expressions requiring review. In particular, `rustix` 1.1.5 and `linux-raw-sys` 0.12.1 each declare `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT`. The [inventory script](../../scripts/inventory-rust-dependencies.py) records the lockfile hash and toolchain. This is metadata, not a completed dependency audit: it does not choose licenses, verify source contents or bundled C, notices, distribution obligations, advisories, or external SolidCraft/FieldCraft/MFEM and OS dependencies. `cargo-deny` and `cargo-audit` were not available in this environment; no vulnerability status is implied. S2-01 and S2-11 remain open.

The experimental, default-disabled `exact-jacobian` analysis feature adds `num-bigint` 0.4.8 with `num-integer` 0.1.47, `num-traits` 0.2.19 and build dependency `autocfg` 1.5.1. Their local Cargo metadata declares MIT OR Apache-2.0; this is a preliminary metadata check, not the required source, notices, advisories or distribution audit. The feature is enabled in the SolidCraft integration for the local, non-admitting mesh screen; it is not an admission backend. The host already selected `num-bigint` through its desktop dependency graph and now has an additional path through `gendesign-analysis`; the complete dependency and distribution audit remains open. Its integer sign check has explicit cell/node and exponent-span limits; unsupported values are refused rather than treated as failed elements.

The earlier [release-tree inventory](../../outputs/stage2-benchmarks/release-dependency-inventory.json) traversed normal and build dependencies for the CLI and analysis packages without Cargo tree deduplication. Its 60 packages reflect the lockfile at that time. The [updated inventory](../../outputs/stage2-benchmarks/release-dependency-inventory-csv-20261026.json) records 63 packages on the current lockfile, including `csv`, `csv-core`, and `ryu`; all declare license expressions, none declares a GPL-family expression, and each third-party package has at least one root license or notice file recorded by hash. These declarations do not establish the contents or licensing of bundled sources. In particular, `libsqlite3-sys` has a build script and its bundled SQLite and build inputs need separate review. The workspace-resolved feature list can exceed features in either binary, and the analysis package tree is not a linker inventory. System libraries and distribution obligations remain outside this inventory. The [updated clean release build receipt](../../outputs/stage2-benchmarks/release-build-csv-20261026.json) records dynamic library dependencies; their policy and distribution treatment remain unresolved. S2-01 and S2-11 remain open.

The [repeated orthotropic resource comparison](../../outputs/stage2-benchmarks/orthotropic-resource-comparison.json) reran the 3,130-element Tet4 fixture five times per candidate. Rust's median process time and peak RSS were 0.08 s and 13,452 KiB; MFEM's were 0.05 s and 10,864 KiB. Displacement vectors agreed to 2.17e-12 relative L2 and both residuals were below 1e-8. These are process-level observations on a small fixture with different input/output formats, fixed ordering and uncontrolled system load; they are not a scalable performance comparison or a backend selection. Packaging, lifecycle, comparable field output and complete dependency/security review remain open.

The named Rust research worker was also cancelled through the service after entering a 118,272-element Hex8 case; the [controlled lifecycle](../../outputs/stage2-benchmarks/active-solver-cancellation-20261027.json) verified reaping and stale-result refusal. It is one in-process Linux observation, without a matching MFEM service lifecycle or production qualification, and does not complete the backend comparison.

The focused [SQLite build audit](../../outputs/stage2-benchmarks/sqlite-build-audit.json) identifies the locked `libsqlite3-sys` 0.38.2 bundled amalgamation as SQLite 3.53.2: its SHA3-256 matches the [official release record](https://sqlite.org/changes.html), the build output reports static SQLite linkage, and a separately built locked-graph probe reports the same version and source ID. The wrapper declares MIT; SQLite describes its delivered code as [public domain](https://www.sqlite.org/copyright.html), with separate consideration needed for build scripts and distribution jurisdiction. The probe reports `ENABLE_LOAD_EXTENSION`; [SQLite documents](https://www.sqlite.org/c3ref/enable_load_extension.html) extension loading as off by default, but the probe is not a complete application-level security audit. The SQLite release history lists newer releases as of 2026-10-26; their applicability and advisories have not been reviewed. This does not complete the dependency, bundled-source, notice, system-library or vulnerability audit, and no dependency update or production backend selection follows.

A [limited manual SQLite advisory review](../../outputs/stage2-benchmarks/sqlite-advisory-review.json), dated 2026-10-26, compared the locked `rusqlite` 0.40.2 and `libsqlite3-sys` 0.38.2 versions with the patched ranges of the advisories listed on their [RustSec package indexes](https://rustsec.org/packages/rusqlite.html) and [libsqlite3-sys index](https://rustsec.org/packages/libsqlite3-sys.html). The locked versions fall in the stated patched ranges for those three listed advisories. [SQLite's CVE status page](https://www.sqlite.org/cves.html) reports CVE-2026-11822 and CVE-2026-11824 fixed in 3.53.2, the matching bundled source version; this is the vendor's report, not an independently reproduced exploit or reachability assessment. SQLite's [release chronology](https://www.sqlite.org/chronology.html) lists 3.54.1 as the latest release on the review date. This selected-source review is not a full advisory scan, does not establish that the dependency is vulnerability-free, and does not evaluate newer fixes or an upgrade. The broader security and distribution audit remains open.

The prospectively declared [three-run large-case comparison](../../outputs/stage2-benchmarks/large-solver-resource-comparison.json) used the previously examined 118,272-Hex8 synthetic bracket and alternated execution order under a 2 GiB per-process address-space cap. All three pairs met the declared full-displacement, work and residual thresholds. Median wall time was 38.77 s for the Rust diagnostic and 39.06 s for MFEM; median peak RSS was 473,064 KiB and 1,134,752 KiB respectively. These are process measurements with different output formats and an uncontrolled system, not a general performance ranking or production backend selection. The same unqualified mesh, material and loads are used for both; packaging, worker lifecycle, full dependency and physical qualification remain open.

The [current package-level release inventory](../../outputs/stage2-benchmarks/release-dependency-inventory-20261027.json) contains 61 third-party packages among 66 total packages for the Linux target. A [limited RustSec snapshot screen](../../outputs/stage2-benchmarks/rustsec-snapshot-screen-20261027.json) checks those packages against the locally available clean database commit dated 2026-10-09. All 19 matching advisory records have at least one simple `>=` patched-version requirement satisfied by the locked version; a synthetic check confirmed that unsupported requirement forms are left unresolved and that modified snapshots and existing output files are refused. Reproduce with `python3 scripts/screen-local-rustsec-snapshot.py --database /path/to/clean/advisory-db --inventory outputs/stage2-benchmarks/release-dependency-inventory-20261027.json --output /path/to/new-report.json` using the recorded database commit. This is not `cargo-audit`, does not cover advisories added after that snapshot or assess reachability, and excludes host, external solver, bundled C and OS advisories. A current full advisory scan and source/distribution audit remain necessary.

The [refreshed upstream snapshot screen](../../outputs/stage2-benchmarks/rustsec-upstream-screen-20261027.json) uses RustSec commit `99670cfc0bc574433034b75876a4b791ccaa2efb`, dated 2026-10-27 10:02 UTC. It found 22 advisory records for the same 61 packages, each with a simple patched-minimum witness; three additional records concern `zip` and list `>= 9.0.0` as patched, while the locked version is 9.0.4. The [downloaded archive](../../outputs/stage2-benchmarks/rustsec-upstream-archive-20261027.tar.gz) and [upstream API response](../../outputs/stage2-benchmarks/rustsec-upstream-head-20261027.json) are retained. Its imported Git tree matches the upstream response; the report’s local commit is a synthetic archive import, not the upstream commit. The script refused a deliberately mismatched tree. This remains a custom, point-in-time minimum-version screen, not cargo-audit or a complete security and distribution assessment.

The standard `cargo-audit` 0.22.2 Linux release was checked against the GitHub release asset digest and run without fetching against the tree-matched 2026-10-27 RustSec snapshot. The [project lockfile report](../../outputs/stage2-benchmarks/cargo-audit-report-20261027.json) and [receipt](../../outputs/stage2-benchmarks/cargo-audit-receipt-20261027.json) cover all 87 lockfile dependencies and report no vulnerabilities or warnings. The separate [SolidCraft host report](../../outputs/stage2-benchmarks/solidcraft-cargo-audit-report-20261027.json) and [receipt](../../outputs/stage2-benchmarks/solidcraft-cargo-audit-receipt-20261027.json) cover all 611 host lockfile dependencies, report two vulnerable packages and 11 informational warnings (nine unmaintained, two unsound). `rustls-webpki` 0.103.15 is below the advisory’s 0.103.16 patch and appears in the [Linux desktop dependency tree](../../outputs/stage2-benchmarks/solidcraft-rustls-webpki-tree-20261027.txt); whether an affected certificate path is reachable depends on trust configuration. `webpki-root-certs` 1.0.9 is also flagged in the full lockfile but was absent from that Linux desktop reverse tree. `cgmath` 0.18.0 is in the Linux tree and has an unsound-method warning; no use or exploitability conclusion has been established. Findings need dependency and applicability review, including versions not selected for Linux. Yanked-version checks were explicitly disabled; the scan is point-in-time and excludes bundled C, operating system components and external solvers. It is not a distribution or full security approval.

The SolidCraft integration lockfile now updates `rustls-webpki` 0.103.15 to 0.103.16, `webpki-root-certs` 1.0.9 to 1.0.10, and `tokio` 1.53.2 to 1.53.3. Their downloaded crate archives matched the crates.io index checksums before import into the local offline source cache. The [repeat host audit](../../outputs/stage2-benchmarks/solidcraft-cargo-audit-remediated-20261027.json), using the same 2026-10-27 advisory snapshot with yanked checks disabled, reports no vulnerable packages, nine unmaintained warnings and one `cgmath` unsoundness warning across the complete host lockfile. The earlier host audit is retained as the pre-update result. This does not resolve the remaining warnings, verify all platform builds, or complete the security and distribution audit.

The [vendored cgmath remediation](../../outputs/stage2-benchmarks/cgmath-swap-remediation-20261027.json) replaces the flagged column swaps and analogous element pointer swaps with copy-based operations, preserving index checks. The focused regression, Linux desktop check, host UI test and integration patch-apply check passed. Cargo-audit no longer tracks this package as a crates.io dependency after the local path override, so its upstream unmaintained status and advisory history remain explicit manual review items. No Miri run or full unsafe-code audit is claimed.

Direct-process cancellation comparison, declared before execution on 2026-10-27: use the existing 118,272-element synthetic Hex8 case and the same Rust and MFEM diagnostic executables previously used for the large-resource comparison. Prepare the MFEM input from the exact case, verify both inputs against the earlier receipt, and perform three runs per executable in alternating order. For each run, confirm the direct process is still alive two seconds after launch, send SIGTERM, wait up to ten seconds, record return status, elapsed termination time and whether the output file exists. Fail the trial if either process exits before the signal, does not terminate, or has already written its output. These observations cover one Linux process and early execution only; they do not establish the precise solve phase, service fencing, descendants, aggregate resources, identical output behavior or a production backend selection.

Before the cancellation trial, the Rust executable at the earlier recorded path had a different hash from the resource-comparison receipt, so the original identity check refused to run. Revised trial, declared before execution: rebuild the current Rust `hex_block_probe` from the current workspace and record its executable and source hashes; retain the earlier case and MFEM executable/input identity checks. The Rust cancellation observation therefore does not establish cancellation behavior of the exact binary in the earlier timing result.

The [direct-process cancellation comparison](../../outputs/stage2-benchmarks/solver-direct-cancellation-comparison-20261027.json) observed three SIGTERM exits for each candidate, with no output file present, on the same large case. The rebuilt Rust probe terminated in about 31–32 ms after the signal and MFEM in about 63–64 ms in this run. The phase at the signal was not observed, and the Rust binary differs from the prior timing binary; this is not a service-level cancellation, fencing or packaging comparison and does not select or qualify a backend.


Current-build candidate comparison, declared before execution on 2026-10-27: compare the current packaged Rust research Hex8 worker and the existing separately built MFEM Hex8 field reference using the exact frozen inputs of the current one-revision synthetic cube at 8 and 32 divisions. For each size run three independent trials of each executable, alternating their order, and measure process wall time and maximum RSS with GNU time. The worker emits its native binary field bundle; MFEM emits decimal displacement and physical-gradient stress/strain fields, so I/O and output formats are not equivalent. Verify the worker output outside the timed interval, compare all nodal displacement and Gauss-point strain/stress vectors with the MFEM fields at relative L2 ≤1e-6, and require both residuals ≤1e-8. Report binary hashes and sizes, available dynamic-library dependencies, output sizes and reference build artifacts. Refuse missing/nonfinite values or zero reference norms; retain failed runs. These small and medium synthetic cases, on one machine and uncontrolled load, do not establish robust performance, comparable production packaging, cancellation, geometric fidelity or physical applicability. The comparison informs but does not itself select a production backend.


Before evaluating work in this comparison, extend the recorded metrics to relative applied-work difference, requiring a nonzero MFEM work reference and relative difference ≤1e-6. Retain the first run and remeasure the same three alternating-order trials per size, with unchanged scope and limitations.


### Qualification target, 2026-10-27

Use the existing Rust Hex8 research worker as the **qualification target** for the remaining Stage 2 work. Keep the separately executed MFEM reference as an independent discrete comparison, not as a shipped backend. This is a development decision, not production approval: the Rust path, host geometry and material applicability still fail the open Stage 2 gates, and this choice does not restrict future printer profiles or adapters.

The [current comparison](../../outputs/stage2-benchmarks/current-hex-backend-resources-with-work-20261027.json) ran each candidate three times on the same 512- and 32,768-element synthetic isotropic cube. All compared displacement, strain, stress and work differences were below 1e-6 and both residuals below 1e-8. On this host, median worker/MFEM wall times were approximately 0.068/0.043 seconds at 512 cells and 2.21/4.04 seconds at 32,768 cells; median peak RSS was approximately 7.0/12.6 MiB and 201/314 MiB, respectively. The worker and MFEM executables were approximately 1.4 MiB and 20.3 MiB and had different dynamic-library sets. These times include different binary-bundle versus decimal-field I/O; importer verification was outside the timed window. They do not establish equal-output performance or a distribution-ready package. The earlier [first comparison](../../outputs/stage2-benchmarks/current-hex-backend-resources-20261027.json) is retained and did not include work.

The Rust worker already participates in the project's durable research job, field, cancellation and fencing path, while the MFEM executable is a separately built benchmark with a hardcoded synthetic material, different output contract and no qualified product integration. The existing [direct cancellation trial](../../outputs/stage2-benchmarks/solver-direct-cancellation-comparison-20261027.json) tested different probe binaries and does not establish cancellation equivalence for the binaries in the new comparison. Before selecting a production backend or closing S2-01, complete source/license/notice and distribution-boundary review, remaining security findings, broader benchmarks and packaging/platform checks, and the geometry, physical calibration and live integration gates.


### Current local research package, 2026-10-27

The [current lockfile notice-review candidate](../../outputs/stage2-license-review-current-20261027/manifest.json) collects 115 recorded root license/notice files from 61 third-party packages and matches the current project lock and inventory. The [nested-path scan](../../outputs/stage2-benchmarks/nested-license-current-20261027.json) identifies one SQLCipher license-like path; the inspected CLI feature tree does not enable SQLCipher. The scan does not read or assess that nested file, establish binary contents, or resolve distribution obligations. The separately bundled SQLite source and OS libraries remain in scope for review.

The [local research runtime candidate](../../outputs/stage2-research-runtime-20261027/README.md) contains the Linux x86_64 CLI, worker, optional launcher, lockfile, project licenses and collected third-party review files. `python3 scripts/package-research-runtime.py verify outputs/stage2-research-runtime-20261027` checks its local manifest and files, not authenticity. [The smoke test](../../outputs/stage2-benchmarks/research-runtime-package-smoke-policy-20261027.json) recreated the package byte-for-byte on the same host, ran the packaged CLI mesh screen and launcher/worker on a synthetic policy-bearing input, verified the result with a separate current verifier, and refused changed, extra or symlinked files and an existing destination. The packaged CLI also uses dynamically supplied system libraries.

This is not a production distribution or a completed notice/license audit. The script checks ELF target identity and records supplied binary bytes but does not establish their source/build provenance. It excludes SolidCraft and its dependencies, external references and operating system libraries; no clean-machine, socket or physical-material test was performed. Keep S2-01 and S2-11 open.

### Current target constitutive verification, 2026-10-28

The current packaged Rust Hex8 worker and importer were rebuilt from the locked
source and passed the [S2-03 constitutive audit](../evidence/stage-2-constitutive-audit.md).
The exact prior sample identity, a separate quarter turn, all 1,734 basis-case
fields, positive compliance/energy, matrix symmetry and the isotropic limit are
verified with independent references. Material/frame and numeric-parser refusal
controls also pass. This removes the earlier library-only limitation for the
constitutive sweep. Production backend selection still requires the remaining
comparison, dependency, distribution, geometry and physical-applicability evidence
listed in the Stage 2 plan; the worker remains the qualification target.

### Current target solve-benchmark verification, 2026-10-28

The [S2-07 audit](../evidence/stage-2-solve-audit.md) now verifies the declared
numerical solve program on the same current worker/importer identities as S2-03.
This includes independent analytic fields, exact-rational support rank, NumPy
non-affine fields/energy, twelve pinned-MFEM comparisons, strict refusal controls,
and actual native unit/patch checks across three meshes. Production backend
selection remains open alongside dependency/distribution, qualified geometry and
physical applicability. The [fine-prism continuation](../evidence/prism-fine-refinement-20261028.md) now passes the final two displacement/work refinement screens; native geometry and boundary qualification remain open.

### Exact-feature package and source identities, 2026-10-28

The [feature-specific runtime audit](../evidence/runtime-source-audit-20261028.md)
supersedes default-feature package coverage. The prior inventory omitted four
exact-Jacobian dependencies; the current 65-package graph verifies all 4,259
archive/local-source file identities and retains 124 notices with explicit license
alternatives. The schema-2 package binds source/features/build records/binaries
and passes missing-feature, missing-bigint, incorrect-build and integrity refusals.
A fresh isolated-target release build reproduces the numerical worker exactly.
The packaged CLI/service/launcher/worker also passes a clean Ubuntu 24.04 userland
solve, restart and identical historical export on the existing host kernel.

This advances source/packaging evidence for the Rust qualification target without
selecting a production backend. Complete inline/native/toolchain/system and host
licensing/security review, independent build reproducibility, qualified CAD and
transfer, physical applicability and production admission remain open. MFEM remains
an external reference and is not included in this runtime package.

### Sealed Linux launch candidate, 2026-10-28

The [current candidate audit](../evidence/sealed-worker-launch-20261028.md) binds
Linux ELF worker and launcher launches to immutable, digest-recorded snapshots.
It closes the mutable executable-path race while retaining explicit unauthenticated
and dynamic-library scope. Real clean-userland, active recovery/cancellation and
native desktop exercises pass. The new worker identity is covered by the complete
constitutive sweep, numerical rechecks and byte-identical retained-reference replay.
This remains the Rust research qualification target; production backend selection,
source/dependency authentication, containment, CAD/transfer and physical applicability
remain separate open gates. The earlier exact-feature package is retained as its
original source/build snapshot, superseded by the sealed candidate for launch work.

### Clean-userland runtime qualification evidence, 2026-10-28

The [new build audit](../evidence/clean-runtime-build-20261028.md) demonstrates two
byte-identical fresh runtime builds with a pinned Ubuntu 24.04 builder and the
shared read-only Rust toolchain, plus 166 passing library tests and actual packaged
runtime/restart/field/export checks. Container build records now preserve compiler
paths with explicit host mapping. The fresh worker repeats the full constitutive
sweep and exact retained-reference replay. This strengthens the Rust qualification
target's build and packaging evidence without production selection or complete
host/system/security/distribution approval. An optional all-platform `r-efi`
resolution input explicitly uses its offered MIT branch and is not in the compiled
Linux graph. The integrated SolidCraft clean build remains separate work.


### Current dependency/security checkpoint, 2026-10-28

The [current dependency review](../evidence/dependency-security-20261028.md)
refreshes the official RustSec database at commit `40f5be6fb12ed93fc591bf4ab23b7d793b3f2239`.
Both current locks report zero known registry vulnerabilities, without advisory
ignores. Eight host unmaintained package/version warnings are mapped to actual
Linux normal/build reachability and recorded with required migration work.
The local `cgmath` source still matches its earlier focused remediation; its
maintenance/unsafe-code history remains manually tracked outside registry coverage.

An independent retained sparse-index check covers all 589 distinct locked registry
versions (524 crate names), verifies their locked checksums and reports none yanked.
The cargo-audit attempt with an empty index is explicitly excluded despite its zero
exit code. Fifteen dependency/refusal tests and an offline evidence replay pass.
This advances the dependency audit; full source/distribution/platform, production
selection and the remaining Stage 2 requirements remain open. Frozen host and
scientific code are unchanged by this review.


### Current-binary resource and direct-termination comparison, 2026-10-28

The [current comparison](../evidence/current-backend-comparison-20261028.md) uses the
actual clean packaged worker, frozen importer and source-bound standard MFEM
reference. Twelve alternating extension/bending trials pass full fields/work and
residual norms; extension additionally agrees with exact affine fields. Time,
peak RSS, output bytes and importer cost are separate retained measurements.
All six direct SIGTERM trials observe the intended executable and 2 GiB cap, then
reap within 0.007301 s with no success artifact. Phase and service/process-tree
limitations remain explicit; the earlier old-probe result is not substituted.

On the larger 16,384-cell bending fixture, median worker plus importer wall time
is 2.883 s versus 3.821 s for the reference, with worker/reference peak RSS medians
84,464/165,456 KiB. Concurrent full CI/clean builds and different output formats
prevent treating this as a controlled speed ranking or feature-equivalent product
comparison. This supplies current-binary evidence for the original bar/bending
comparison requirement. It does not by itself select a production backend or
complete policy, distribution, geometry or physical applicability gates.


### Solver implementation selected, 2026-10-29

The [selection record](stage-2-solver-selection.md) chooses the in-tree Rust Hex8
solver/worker for Stage 2 on the combined numerical, comparative, source/package,
clean-build, lifecycle and final-host-CI evidence. MFEM remains an external reference;
Tet4 and meshers are not qualified by the Hex8 checks. This fulfils the implementation
choice portion of S2-01. Complete dependency/distribution assessment and original
production, geometry/boundary and physical-data/applicability gates remain open.
Research-only results retain their existing status and admission remains false.
