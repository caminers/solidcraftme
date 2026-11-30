# Orthotropic material evidence draft

The versioned [draft schema](../../schemas/v1/material_evidence_draft.schema.json) records one claim for each of `e1`, `e2`, `e3`, `g12`, `g23`, `g31`, `nu12`, `nu23` and `nu31`. E and G use pascals; Poisson ratios are dimensionless and use the SolidCraft convention `nu_ij = -strain_j / strain_i` under uniaxial stress in direction i.

Each entry has `constant`, `value` and `basis`. Use `{"kind":"unknown"}` with a null value when a constant has not been established. An inferred value uses `{"kind":"inferred","rationale":"..."}`. A measured **claim** uses `{"kind":"measured","fits":[{"specimen_id":"...","measurement_sha256":"...","fit_sha256":"..."}]}` and may cite several specimen records; its value and fit interpretation remain the caller's responsibility. Do not relabel an inferred constant as measured or invent a missing value.

Set `schema_version` to 1 and supply the exact `dataset_id`, `dataset_sha256` and `process_sha256` from the calibration export. Then run:

```sh
gendesign calibration-check-material-claims CALIBRATION_EXPORT DRAFT_JSON
```

The checker verifies the calibration export, requires the full set of nine unique entries, checks each measured claim against a specimen and measurement digest in that dataset, and labels measured, inferred and unknown claims separately. When all nine values are present, it also checks the orthotropic tensor for positive definiteness and reciprocity using the existing constitutive operator. Incomplete drafts do not receive that tensor check. The report remains non-admitting.

When the export includes a captured revision and a comparable material card, `captured_material_comparison` compares every supplied constant with the card's interpreted value using exact binary64 equality. It lists differences and unknown constants separately; a missing, invalid or unavailable captured card is reported rather than treated as a match. For isotropic cards, the interpreted shear modulus is derived from Young's modulus and Poisson ratio. This compares material-axis constants only: it does not verify the build orientation, specimen frame, fit or physical applicability.

The checker **does not read or replay the referenced fit artifacts**, verify that a value was derived from them, determine material axes, authenticate the laboratory or measurement, or establish service conditions and applicability. A valid-looking fit digest can be a caller claim without a corresponding file. Retain the actual fit packages and their calibration bindings; independently review their linkage, axes, uncertainty, specimen independence, process consistency and fit method before any engineering decision. This draft is not yet registered as a production material card or an analysis input.

For measured claims defined as the arithmetic mean of the cited pilot fits, the separate fit checker replays the packages and verifies the bindings:

```sh
python3 scripts/check-material-evidence-fits.py --export CALIBRATION_EXPORT \
  --draft DRAFT_JSON --index FIT_INDEX_JSON --cli /path/to/gendesign --output NEW_REPORT.json
```

The index is a JSON object with `schema_version: 1` and a `fits` array. Each entry contains `fit_sha256`, `package` (the tensile or shear fit-package directory) and `binding` (the corresponding binding JSON). Include each referenced fit exactly once. For each measured E, G or Poisson claim, the checker compares its value against the arithmetic mean of the cited fit values using a relative tolerance of 1e-9 plus 1e-6 Pa for moduli or 1e-12 for Poisson ratios. It checks the declared shear mode and refuses unused or missing indexed packages. A different aggregation method is not silently accepted by this checker.

The caller may also apply explicit replication screens to every measured constant:

```sh
python3 scripts/check-material-evidence-fits.py --export CALIBRATION_EXPORT \
  --draft DRAFT_JSON --index FIT_INDEX_JSON --cli /path/to/gendesign --output NEW_REPORT.json \
  --minimum-specimens 3 --minimum-print-batches 2 --require-unique-primary-measurements
```

The numbers are examples, not universal acceptance criteria: choose and document them before inspecting the data. The specimen threshold counts fit references for each measured constant. The batch threshold requires a nonempty reported batch for every referenced specimen and the specified number of distinct labels; the uniqueness option refuses a primary measurement digest reused within the same constant. These screens also apply to partially measured drafts: unknown or inferred constants remain unknown or inferred and are not counted. Policy parameters and descriptive replicate statistics appear in the output. Passing says only that declared records meet the selected screens: batch labels and different byte hashes do not prove independent prints, tests, or source measurements, and the optional IID standard error is not a complete uncertainty estimate. The tool remains non-admitting.

For workflows that require directional claims to have a declared frame and axes, add `--require-declared-directions` to the fit checker. It refuses a measured claim if any referenced specimen's required frame or direction vectors are missing, and also refuses declared directions that do not align with the claimed material axis. The report records this mode; declared alignment is not proof that the specimen was actually printed or tested in those directions, and unknown constants remain unknown. The default exploratory mode continues to report unknown directions without admitting analysis.

For a timed shear package whose two source streams are retained in a version-3 dataset, set the index entry's `package_kind` to `timed_shear`, point `package` to the timed wrapper directory and `binding` to its version-2 timed binding receipt. `fit_sha256` is the digest of the wrapper's `fit/fit.json`. The checker replays the timed binder and fit, requires the measured claim to reference the paired primary measurement, and includes the two declared source-stream identities in its report. An omitted `package_kind` means the original standard fit package and binding. Timed shear is refused for tensile claims and datasets before version 3. These identities and caller-declared associations do not establish a common clock or validate the measured material.

For a timed tensile package, use `package_kind: "timed_tensile"`, the wrapper directory, its timed tensile binding receipt and the digest of its `fit/fit.json`. The checker replays the pairing, fit and version-3 source-stream binding for E or Poisson claims and records each declared stream. The paired CSV remains the primary measurement in the claim. This replay does not independently validate synchronization, local strain, specimen axes or the measured cross-section.

For the separate bounded-interpolation tensile path, use `package_kind: "interpolated_tensile"` with its interpolation wrapper and binding. The report includes the caller's maximum interval and actual interpolation counts; it does not accept the gap or linear interpolation as physically valid. Interpolation can correlate samples and make ordinary fit standard errors unreliable.

For a tensile fit, an index entry may also supply `axial_direction_specimen` and `lateral_direction_specimen` as unit three-vectors in specimen coordinates. If the specimen record has a `specimen_to_material` matrix, the checker transforms those vectors and compares the axial direction to the E or Poisson loading axis and, for a Poisson claim, the lateral direction to its second axis. Either sign is accepted for an axis; the fit's strain sign convention still requires review. Explicit inconsistent directions are refused. If a required vector or the recorded matrix is absent, the report says `direction_unknown`; it does not infer them from labels. The 1e-8 component tolerance is numerical, not a physically justified orientation limit.

For a shear fit, the optional `shear_direction_specimen` and `shear_normal_specimen` unit vectors describe the declared shear direction and plane normal. The checker requires them to be orthogonal when both are present and, when the specimen frame is available, transforms them and checks that they align with the unordered pair of material axes named by G12, G23 or G31. Signs and axis order are interchangeable for this elastic shear modulus. A missing vector or frame reports `shear_direction_unknown`; an explicit mismatch is refused. This checks declarations only, not the actual stress state, test method or specimen orientation.

The check reruns the same fit and binding tools, so it establishes replay and numerical linkage rather than independent validation. The tensile loading and lateral directions, declared shear directions, source measurements, fit windows, process and review still require independent verification. An arithmetic mean alone does not establish sample independence or uncertainty. Inferred values are not verified, and no physical applicability or production admission follows.

For each measured claim the report includes the sample standard deviation and the standard error under an independent, identically distributed assumption when at least two fits are available; both are null for one fit. It also reports the print-batch labels supplied in the preserved specimen metadata, the count of unknown labels, and whether multiple specimen references share one measurement digest. Batch labels and file hashes are not proof of independent specimens. The descriptive spread and assumed standard error exclude instrument, geometry, conversion, model and batch uncertainty and are not a confidence interval or calibration acceptance criterion. Older datasets without mapped metadata report batches as unknown.

To compare a complete draft with both its captured card and an exported research analysis of the same revision, run:

```sh
python3 scripts/check-material-analysis-chain.py --export CALIBRATION_EXPORT \
  --draft DRAFT_JSON --index FIT_INDEX_JSON --bundle RESEARCH_BUNDLE \
  --cli /path/to/gendesign --output NEW_CHAIN_REPORT.json
```

This requires a complete positive-definite draft, exact agreement of its nine values with the captured card, exact agreement between that card and the research solver input, the same complete captured revision and process in both exports, and successful fit-package replay. It is limited to supported multicase research bundles and the arithmetic-mean fit method above. A successful report remains non-admitting and explicitly lists inferred constants. It does not verify physical material-frame alignment, fit assumptions, source authenticity, physical calibration or engineering applicability.

The [synthetic timed-shear example](../../outputs/stage2-benchmarks/timed-shear-analysis-chain-final-20261027/receipt.json) connects a version-3 two-stream fit to the captured material and research input for one revision. Its declared clock, measurements and material are synthetic, and eight constants are inferred; agreement does not establish a physical profile.

The [synthetic timed-tensile example](../../outputs/stage2-benchmarks/timed-tensile-analysis-chain-final-20261027/receipt.json) similarly connects three streams and E1/nu12 claims to an existing captured revision and its research input. Seven constants remain inferred; an arbitrary G23 sensitivity range is illustrative only. The example also refuses attempts to vary the two constants marked measured. It does not authenticate the specimen, source, clock, axes or physical applicability.

The chain report includes the captured build-to-part and solver material-to-part matrices and `material_to_build = build_to_partᵀ × material_to_part`. Its alignment flag uses a 1e-8 maximum entry difference from identity as a numerical diagnostic. It does not assert that a particular build or raster requires aligned axes; review the actual material-frame definition and specimen orientations separately.

For a bounded research sensitivity check, supply a JSON file such as `{"schema_version":1,"ranges":[{"constant":"g23","low":600000000,"high":1000000000}]}` and run:

```sh
python3 scripts/sensitivity-inferred-material.py --export CALIBRATION_EXPORT \
  --draft DRAFT_JSON --index FIT_INDEX_JSON --bundle RESEARCH_BUNDLE \
  --cli /path/to/gendesign --probe /path/to/hex_block_probe --ranges RANGES_JSON \
  --case CASE_ID --output NEW_OUTPUT_DIRECTORY
```

This Unix research tool first verifies the complete material chain and reproduces the original case with the probe, then varies each selected **inferred** constant one at a time. Each range must strictly bracket its draft value; the supplied bounds must be justified separately and are never treated as measured uncertainty. It retains each solver input and result, reports changes to full displacement and applied work, and uses a 2 GiB per-process address-space cap and 180-second per-solve timeout. The Hex8 probe must be built separately and supplied explicitly. A failed run can leave a partial output directory and, for a solver refusal, a `failure.json`; use a new destination after inspection.

The [synthetic example](../../outputs/stage2-benchmarks/material-sensitivity-synthetic-20261027/review-sensitivity/receipt.json) uses an arbitrary G23 range. Its output is a sensitivity study, not a confidence interval, combined-parameter bound, independent solver validation or physical calibration.

An [independent MFEM comparison](../../outputs/stage2-benchmarks/material-sensitivity-mfem-final-20261027.json) checked displacement and work for that synthetic baseline and both G23 values. The [reference source](../../benchmarks/mfem_variable_orthotropic_fields.cpp) is a separate benchmark executable; it is not linked into the application. With the recorded local MFEM source and static build, it was built using `c++ -O2 -std=c++17 -I/tmp/stage2-mfem -I/tmp/stage2-mfem-build/config benchmarks/mfem_variable_orthotropic_fields.cpp /tmp/stage2-mfem-build/libmfem.a -o /tmp/gendesign-mfem-variable-orthotropic`, then checked with `python3 scripts/compare-material-sensitivity-mfem.py --output NEW_RECEIPT.json`. The output path must not already exist. Its numerical agreement uses the same discrete mesh and boundary data and does not validate the physical range, CAD, continuum solution or production backend.
