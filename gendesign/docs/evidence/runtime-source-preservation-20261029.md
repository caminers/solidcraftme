# Complete runtime dependency-source preservation

Completed 2026-10-29. **The new schema-3 research package preserves every original
file from all 65 reviewed dependency archives: 4,259 source files, 73,533,663 bytes,
and 130 explicit legal-notice files.** Its three executables exactly match the
previous clean-build package. Source/notice tamper controls and the actual sealed
clean-userland service lifecycle pass. Distribution approval and Stage 2 remain open.

The [combined replay audit](../../outputs/stage2-runtime-inline-review-20261028/summary.json)
binds the [new package](../../outputs/stage2-research-runtime-source-complete-20261028/README.md),
source reviews, package smoke test, retained tool/test sources and runtime evidence.
Its manifest SHA-256 is
`4049b70adfdee09eb0d04d6e99284c38543f8b667f0fbe1b105aa6737f347cfb`.

## Actual omission and correction

The older notice matcher accepted LICENSE, COPYING and NOTICE names. It omitted
these six original metadata files from its explicit notice collection:

| Package | Omitted file |
|---|---|
| csv 1.4.0 | UNLICENSE |
| csv-core 0.1.13 | UNLICENSE |
| memchr 2.8.3 | UNLICENSE |
| linux-raw-sys 0.12.1 | COPYRIGHT |
| rustix 1.1.5 | COPYRIGHT |
| zopfli 0.8.3 | CONTRIBUTORS |

Thus the older statement that all supplied alternatives were preserved was too
broad. Its 124 collected notices did not include those files. Original archives,
reviews, package manifests and execution tools remain retained as historical
candidates; their binary/numerical evidence is unchanged.

The [source verifier](../../scripts/verify-dependency-sources.py) now recognizes
UNLICENSE, COPYRIGHT, AUTHORS and CONTRIBUTORS, including suffixed/case variants.
The [corrected source review](../../outputs/stage2-source-review-complete-20261028/manifest.json)
rechecks all locked archives and local source bytes and collects 130 notices.
Every package, selected license alternative, archive hash and source-file identity
matches the earlier exact-feature review. This is a notice-coverage correction,
not a dependency or scientific-source change.

The marker inventory examined all 4,259 files: 609 contain attribution/license
markers; 13 are not UTF-8 and are retained unchanged. Its four keyword candidates
are a FreeBSD changelog entry, GPL references within two supplied LLVM-exception
license texts, and the Google copyright example in Zopfli's Apache COPYING text.
These are metadata/text observations, not discovery of GPL application source.
Keyword matching is a discovery aid and does not establish exhaustive legal review.

## Schema-3 package behavior

The [packager](../../scripts/package-research-runtime.py) now creates schema 3.
It includes every original file from the reviewed archives under
`third-party/sources/`, as non-executable data. This retains inline copyright and
license statements, associated source context and binary fixtures without relying
on a regex to identify every attribution. The complete source set is 73.5 MB;
unused targets, test fixtures and bundled native sources are included conservatively.
Their presence does not assert compilation or linkage.

All legal files matching the broader matcher are separately retained under
`third-party/notices/` and reproduced in `THIRD-PARTY-NOTICES.txt`. The package has
**4,401 manifested files**. Verification requires the exact complete source set,
individual source hashes/lengths and data modes, legal-notice coverage, source
counts/bytes, and reconstructed consolidated notices. Merely updating a package
manifest to match altered files cannot bypass the build-bound source review.

The new package deliberately retains the exact original source-review record
referenced by its actual clean build. That record already hashes all 4,259 original
files, including the six omitted notice copies. The new source collector's
130-notice report has identical source identities. No old compiler/build receipt
was relabeled or overwritten, and no recompilation claim is made for a data-only
packaging correction.

Schema-1 and schema-2 packages still verify as historical candidates; new creation
uses schema 3. The old audit replays use their retained execution tool/test bytes,
so later packaging/test changes do not silently replace historical evidence.

## Validation

The [package smoke test](../../outputs/stage2-runtime-inline-review-20261028/package-smoke.json)
passes byte-identical same-host reassembly, actual packaged CLI/launcher/worker
execution, external result verification, memory-cap enforcement, existing-path,
corruption, extra-file and symlink refusal, feature/build binding and container
artifact-mapping controls. Five added controls specifically refuse:

- An omitted source file with updated manifest/counts.
- Rewritten source with matching package-manifest hashes.
- An omitted COPYRIGHT notice with an updated manifest.
- Rewritten consolidated notices with an updated manifest.
- Unreviewed added source with updated manifest/counts.

All [21 dependency/source tests](../../outputs/stage2-runtime-inline-review-20261028/tests.stdout)
pass, including the new legal-filename cases. Python compilation passes.

The [new package's actual clean Ubuntu runtime](../../outputs/stage2-source-runtime-20261029/receipt.json)
passes a real capture/preparation/solve, same-job idempotency, independent fields,
source/study mismatch refusal, process restart and identical historical export.
It requires sealed worker/launcher evidence. The immutable image, unprivileged UID,
read-only package/root, disabled network and resource caps match the previous
successful clean-userland test. The worker is still `843d2d9b…`; all three binary
hashes match the earlier clean package and its retained numerical/native evidence.

Reproduce the retained checks with:

```bash
python3 outputs/stage2-runtime-inline-review-20261028/verify.py
```

Complete byte preservation does not determine every licensing obligation or
establish source authorship, system/toolchain/host distribution clearance, absence
of vulnerabilities, process containment or physical calibration. The selected Rust
implementation and its numerical checks retain their exact scope. Original
production contracts/applicability, CAD/meshing, boundary transfer, recorded
physical-data lineage and remaining dependency/distribution requirements stay open;
all research results retain `analysis_admitted: false`.
