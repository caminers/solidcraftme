# Feature-specific runtime source and packaging audit

Recorded 2026-10-28, Los Angeles working day. **The corrected research package
passes source identity, packaging controls and a clean-userland service exercise.
S2-01 and S2-11 remain open; Stage 2 is incomplete.**

The previous default-feature inventory omitted `autocfg 1.5.1`, `num-bigint 0.4.8`,
`num-integer 0.1.47` and `num-traits 0.2.19`, although the verified worker was built
with `exact-jacobian`. Its 61-package notice bundle therefore did not cover that
worker's complete normal/build package graph. Earlier inventory and package
artifacts are retained as historical, incomplete candidates. They are not the
current exact-feature package or distribution approval.

The corrected [inventory](../../outputs/stage2-benchmarks/release-exact-dependency-inventory-20261028.json)
records the explicit feature request and 70 total packages, including five
workspace and 65 third-party packages. The inventory and root-notice collector
now propagate requested Cargo features. The new
[source checker](../../scripts/verify-dependency-sources.py) independently rebuilds
the selected normal/build package trees and refuses a missing/extra package or
feature-graph mismatch before publishing output.

## Source identities and notices

The [source report](../../outputs/stage2-source-review-exact-20261028/manifest.json)
checks every third-party `.crate` archive against its locked SHA-256, then compares
every regular archive member and the complete unpacked source file set. It refuses
unsafe paths, duplicate members, archive/source mismatches, symlinks, missing or
extra source files. Only Cargo's root cache marker/checksum metadata is excluded
from the file-set comparison; it is not program source. All **4,259 files** in the
65 locked archives match their local source bytes. Archive identity is anchored in
the local lockfile, not independent authorship authentication.

The checker records an explicit alternative for each reviewed license expression:
61 MIT, two Apache-2.0 (`ryu`, `zopfli`), one MIT **and** Unicode-3.0
(`unicode-ident`), and one Zlib (`zlib-rs`). The two `/` expression forms are retained
as declared and explicitly mapped to their available MIT alternative. Unknown
expressions are refused. The source-supplied root texts must contain the selected
terms, and all supplied root alternatives are preserved. These text predicates
confirm the presence of the chosen root text; they do not infer all licensing
obligations from arbitrary code.

There are 123 root notice files and one nested SQLCipher notice, all retained in
the source report and new package. The package also includes a consolidated
`THIRD-PARTY-NOTICES.txt` with original texts, copyright statements, package
versions and selected alternatives. Unicode's additional term is retained;
choosing MIT for its Rust code does not remove the Unicode notice requirement.
The technical interpretation is based on the actual supplied files and the
[Cargo license-expression documentation](https://doc.rust-lang.org/cargo/reference/manifest.html),
[Apache redistribution terms](https://www.apache.org/licenses/LICENSE-2.0),
[Unicode license](https://www.unicode.org/license.txt), and
[Zlib text](https://opensource.org/license/zlib). The supplied Unicode notice's
original copyright date is preserved rather than replaced by the current website.

Bundled native-source paths and custom build scripts are explicitly inventoried.
`cc` has two compiler-detection C/C++ files; `libsqlite3-sys` contains SQLite,
SQLCipher, headers and a WASI VFS. The selected graph enables bundled SQLite and
does not enable SQLCipher; the latter notice is retained conservatively. Its
inclusion does not mean that SQLCipher or OpenSSL was compiled. SQLite's separate
public-domain and build-feature evidence remains in the
[prior SQLite audit](../../outputs/stage2-benchmarks/sqlite-build-audit.json).
Source identity and root-license selection do not prove the absence of other
inline attributions or complete native/toolchain/system distribution compliance.
These are explicit remaining review items, not implied approvals.

## Build and package binding

A fresh, isolated target-directory release build used the locked, offline graph
and explicit `exact-jacobian` feature for the CLI and analysis binary targets.
The [build receipt](../../outputs/stage2-runtime-build-exact-20261028/receipt.json)
retains the command, compiler version, Cargo compiler-artifact events, build log,
all workspace Rust/Cargo source hashes before and after, executable hashes/sizes
and dynamic-section reports. Sources were unchanged during the build. This is a
fresh target on the existing Ubuntu 25.04 host and toolchain, not an independent
compiler environment.

The worker rebuilt byte-for-byte as
`fbf480398a13df8c1142f3e9208f0cc5b8d9ed788b4377f01baff770c5b5083f`,
the same binary used by the S2-03, S2-07 and fine-refinement audits. The new CLI
includes the later client timeout correction. No frozen numerical binary or result
was overwritten. OS-provided `libgcc_s`, libc, libm and ELF-loader linkage remains
outside the package and requires the separate system/distribution review.

The [schema-2 package](../../outputs/stage2-research-runtime-exact-20261028/README.md)
contains 135 manifested files. Creation requires the inventory, source review,
build receipt and binary directory explicitly. It verifies requested features,
lock/source identities, the reviewed package set, all notices and the build
record's binary/artifact identities. Verification also checks internal dependency,
source-review and build-record relationships. Legacy schema-1 packages remain
verifiable as historical byte-integrity candidates; new creation requires the
stronger inputs. The manifest remains unauthenticated.

The [package smoke controls](../../outputs/stage2-benchmarks/runtime-exact-package-smoke-final2-20261028.json)
pass deterministic same-host reassembly, packaged CLI mesh screening, launcher
memory-cap refusal, an externally verified synthetic worker solve, corruption,
extra-file, symlink and existing-destination refusals. New controls refuse wrong
features, omitted bigint coverage and a mismatched binary/build identity before
creating a destination. Seven archive/license controls plus the existing parsed
geometry control pass in pytest. Python compilation passes for all changed scripts.

## Clean Ubuntu userland exercise

The [final container receipt](../../outputs/stage2-benchmarks/runtime-ctr3-20261028/receipt.json)
uses immutable image ID
`sha256:d9b8c34d61a9b9a3c44cab883d7d2f2619d674966ab520186f799cf32e3e0377`,
from `ubuntu@sha256:24737cef17f4e22b1977df7d9a05e77c4e28b7da5b8911f8d8ccda136bf3573c`.
Retained image/container inspections and `/etc/os-release` identify Ubuntu 24.04,
with observed glibc 2.39. The service runs as the host's unprivileged numeric UID,
with package and root filesystem read-only, network disabled, all capabilities
dropped and no-new-privileges set. Only the new evidence/state directory is bound
writable; no other application data or volumes are shared. The container was
removed after evidence capture.

Actual packaged CLI/service/launcher/worker operations pass:

- Replay the retained native prism's source/surface/face-map bytes into a new
  catalog revision, generate a 64-cell mesh and prepare a guarded input.
- Submit using a scoped idempotency key; repeated submission returns the same job.
- Complete generation 1, verify the exported bundle with the frozen external
  importer, and inspect displacement, strain and stress with the packaged CLI.
- Refuse a mismatched embedded source study, then capture a correctly updated
  source/study title as a later revision.
- Actually stop and start the container service; the completed original job is
  unchanged and its historical export is byte-for-byte identical.

The worker path observation matches the frozen worker digest and the attempt
reports observed requested 1 GiB address-space, 60-second CPU and 256 MiB file
limits. Those are observations, not authenticated executed-byte provenance or
security-containment qualification. Container limits are retained separately.
The exercise is one synthetic case in a clean userland on the same kernel and
architecture. It does not establish clean-container compilation, independent build
reproducibility, native desktop acceptance, another platform or physical calibration.

Two earlier harness failures are retained in
[run 1](../../outputs/stage2-benchmarks/runtime-ctr-20261028/receipt.json) and
[run 2](../../outputs/stage2-benchmarks/runtime-ctr2-20261028/receipt.json).
The first read `data` instead of the protocol's `result`. The second changed a
study title without updating the source's embedded study and correctly received
`SOURCE_STUDY_MISMATCH`. The final harness explicitly checks that refusal before
making the consistent later capture. No product code changed to bypass it.

The [combined audit](../../outputs/stage2-runtime-audit-exact-20261028/summary.json)
checks current identities, source/review/package relationships, retained scripts,
all package notice bytes and the single completed generation-1 container job.
These results remove the missing-feature notice coverage and workspace-only
runtime limitations. Complete inline/native/toolchain/host/system review,
production worker provenance/containment, remaining platform/security/build gates,
qualified CAD/transfer and physical calibration remain open.


### 2026-10-29 notice/source preservation correction

The [new source-complete audit](runtime-source-preservation-20261029.md) supersedes
this record's broad claim that all supplied notice alternatives were collected.
Six original UNLICENSE/COPYRIGHT/CONTRIBUTORS files were omitted by the older
matcher. The corrected collector retains 130 notices, and schema-3 packages retain
all 4,259 original dependency files with strict source-set and consolidated-notice
verification. The compiler/build records and binary bytes are unchanged; earlier
package/review records remain historical. Source/package tamper controls, 21 tests,
reassembly and actual sealed clean-userland restart/export checks pass. Distribution
approval, physical applicability and the complete Stage 2 outcome remain open.
