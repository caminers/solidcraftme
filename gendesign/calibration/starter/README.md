# Calibration measurement starter

For a concise collection request to give an operator or laboratory, use [LAB-HANDOFF.md](LAB-HANDOFF.md).

This package contains no measurements. The generic tensile coupon is an editable engineering starting point, not an ASTM/ISO-certified specimen. Confirm its geometry, grip and extensometer setup with your test method and laboratory; choose a suitable separate specimen and rig for each shear mode. STL coordinates are millimetres and SolidCraft is Z-up.

From the repository root, run `python3 scripts/verify-calibration-package.py calibration/starter` to check the starter files against the local manifest before use. This checks consistency, not the manifest's authenticity. Preserve the original starter separately from completed forms and measurement files.

To preserve additional files for an individual specimen, pass `--streams-json STREAMS.json` to `scripts/prepare-calibration-intake.py`. The file is a JSON array; for example:

```json
[{"specimen_label":"specimen-01","channel":"optical_strain","raw_file_relative_path":"optical/specimen-01.csv","sha256":"<64 lowercase hex characters>","origin":"converted_measurement_file","original_sha256":null}]
```

Each `specimen_label` must match a measured row in the metadata CSV; the path is relative to the same raw root and its exact file hash must match. The result uses [dataset version 3](../../schemas/v3/calibration_dataset.schema.json). It retains the additional file bytes and declared channel/association through registration and export. Neither matching a label nor storing the file proves that streams belong to the same test or that their clocks are synchronized. Timed tensile and shear bindings and material-claim replay can check declared source streams alongside the paired primary measurement; other fit paths still bind the primary measurement. Retain synchronization evidence and review it separately. Older clients must reject version 3 rather than drop streams. No measurement becomes calibration-ready through this preparation.

1. Complete and freeze `recipe-template.json`, preserving the original slicer project and effective profile. Record missing conditions as unknown rather than guessing.
2. Use `specimen-plan.csv` as a pilot matrix: five nominal replicates in each of three principal tensile and three shear modes by default. Decide the required sample count from a pilot and uncertainty target; distribute specimens across independent print batches. Do not infer axis orientation from an STL name.
3. Orient the tensile coupon in the slicer so its long axis is material axis 1, 2, or 3 as appropriate; record the full build and raster axes for each specimen. Use a suitable shear-specific geometry, loading method and rig for the shear rows. Never use the generic tensile shape as an automatic shear standard.
4. Measure dimensions and mass. Record specimen ID, actual orientation, conditioning, age, environment, fixture, instrument calibration and uncertainty in `specimen-metadata-template.csv`.
5. Preserve the instrument's original raw files, with units and acquisition settings; do not overwrite or resample them. Record a SHA-256 hash for each. `raw-series-template.csv` is an optional data dictionary for derived exports, not a replacement for the original.
6. Record axial and lateral strain where needed for Poisson ratios and appropriate shear measurements for G12, G23 and G31. Three tensile moduli alone cannot establish all nine elastic constants. Label estimates and missing data; hold out independent printed parts for later validation.
7. Keep these files and raw observations as an immutable dataset. Predictions for another machine, recipe, batch, temperature or rate require a separate applicability check. No strength, fatigue, creep or part safety claim follows from this package.

A versioned [dataset schema](../../schemas/v1/calibration_dataset.schema.json) and internal [staging API](../../crates/artifacts/src/calibration_dataset.rs) are available for later ingestion: each specimen references the same canonical, frozen process JSON and an exact raw-file digest. Staging checks bytes and reports duplicate raw hashes, but does not authenticate the source, publish project references, fit material constants or establish calibration. The local service protocol provides `calibration_register` and `calibration_record` operations to bind a dataset to a captured revision and retrieve its unverified record. Registration supplies raw bytes as JSON byte arrays keyed by their SHA-256 digests; the full request is subject to the service request-size limit, which can be reached before the raw dataset limit because JSON expands binary bytes. The host UI does not yet expose this workflow. Continue to preserve the original instrument files and record their identities independently.

## Prepare recorded files for intake

Keep the original instrument files and completed CSV unchanged. Create a separate CSV containing only completed rows, set each `test_status` to `measured`, and fill `raw_file_relative_path`, `raw_file_sha256`, `specimen_id`, and `test_method`. Paths are relative to the supplied raw root; all rows must have a matching recorded SHA-256. Record a consistent set of all three measured dimensions or leave all three blank. The full CSV is retained in the preparation package because its print-batch, orientation, timing and observations columns are not all represented in the current dataset contract.

For a Stage 1 export of the intended revision, use a built `gendesign` executable and choose new paths:

```sh
gendesign calibration-process EXPORT_DIRECTORY /path/to/new-process.json
python3 scripts/prepare-calibration-intake.py \
  --metadata /path/to/completed-measured-rows.csv \
  --raw-root /path/to/original-files \
  --process /path/to/new-process.json \
  --origin original_instrument_file \
  --source-title "Laboratory and test series" \
  --output /path/to/new-intake-package
gendesign calibration-check /path/to/new-intake-package/dataset.json /path/to/new-intake-package/raw
gendesign calibration-register SOCKET PROJECT_ID REVISION_ID /path/to/new-intake-package/dataset.json /path/to/new-intake-package/raw
```

Use `converted_measurement_file` for `--origin` when the files are converted exports rather than instrument originals; do not infer the origin from a file extension. The preparation copies files under their digests and preserves the input CSV, process bytes and a label-to-UUID mapping. It does not infer specimen axes or strain rate from free text. Optional `strain_rate_per_s` and nine `specimen_to_material_ij` columns carry explicitly entered values; leave the frame entirely blank if unknown. Matrix columns are specimen axes expressed in the material frame, with row i and column j denoted by ij. Supply all nine finite values of a right-handed orthonormal matrix, or leave all nine blank; the tool checks the matrix numerically but cannot verify the physical orientation. Strain rate must be a positive measured value in s⁻¹, or blank when unknown. Older metadata without these columns remains supported. Preserve the package and originals together: the service registers the dataset, raw files, completed CSV and mapping as project-scoped digest-checked artifacts; their contents and source are not authenticated or semantically verified. The local check validates dataset shape and raw bytes; it does not read the package's process file or compare it to a revision. Registration checks the process digest against the selected revision and may refuse requests exceeding its JSON-expanded size limit. Export integrity checks and hashes do not authenticate their source. This workflow records unverified data; it does not fit constants or establish applicability.

To retain additional reference context with the intake, add `--provenance-json /path/to/provenance.json` to the preparation command. The file must contain a JSON object no larger than 2 MiB. Its exact bytes are stored by digest as unverified supporting evidence, and the resulting dataset uses version 2; clients that support only version 1 must reject it. Structured frame or rate columns also produce a version-2 dataset with `gendesign_specimen_mapping_v2`; older files without those columns use the version-1 mapping. Current staging, registration and export inspection compare the version-2 mapping values to the preserved CSV, while the legacy mapping checks labels, raw digests and status only. These checks establish consistency, not physical correctness, and older clients may reject the new mapping. Local checks and export verification confirm the document's bytes and object shape, not the truth or applicability of its contents.

To retrieve a registered record for offline inspection, supply a new destination directory:

```sh
gendesign calibration-export SOCKET PROJECT_ID DATASET_ID /path/to/new-calibration-export
gendesign inspect-calibration-export /path/to/new-calibration-export
```

New exports contain the unverified record and digest-addressed dataset, process, measurements, supporting documents, captured CAD source, surface and face map. New exports include the captured revision, and the local inspector checks that its process matches the dataset. The inspector verifies file identities and bytes but does not authenticate the source or revision. Older exports remain readable and report which revision and captured-artifact checks were unavailable. Existing destinations are refused. A failed export can leave a partial directory; inspect successfully before using it, and remove an incomplete directory yourself before retrying. Checks assume files are not changed concurrently.

The inspection result reports the dataset schema version and `reference_provenance`: either `not_present`, or the checked document's digest and `digest_and_json_shape_checked` status. A present document's source and contents remain `unverified`; this is not a review or calibration decision.

## Pilot tensile fit

`gendesign calibration-fit-tensile NORMALIZED_JSON RAW_FILE` writes an **unverified pilot fit** as JSON to standard output. Preserve the exact normalized JSON, original raw file, conversion procedure and result together; this command does not register them or validate the conversion. Prepare a JSON object with `schema_version: 1`, `specimen_id`, the lowercase `source_sha256` of the exact raw file, a `normalization_description`, measured original `cross_section_m2`, zero-based inclusive `sample_start` and exclusive `sample_end`, and `samples`. Each sample has measured dimensionless `axial_strain`, `force_n`, and either measured signed dimensionless `transverse_strain` or `null`. All selected samples must consistently have lateral strain or all omit it. At least three samples are required, and the caller must select the fit window; the program does not select it. Machine displacement is not treated as measured strain.

The fitted slope is engineering stress versus axial strain; the optional Poisson estimate is the negative lateral-versus-axial slope. The reported slope standard error is the ordinary least-squares estimate under independent, constant-variance residual assumptions and excludes uncertainty in area, instruments, sampling and print batches. A source hash establishes byte identity only: it does not prove the normalized data, units, specimen orientation or test procedure. Independently review those items and retain all specimens and failed tests. A single tensile fit does not establish a complete orthotropic model, production applicability or printed-part performance.

For a CSV containing actual measured strain and force columns, `scripts/normalize-tensile-csv.py` can prepare the input without guessing names or units. Create a separate mapping JSON; this example describes the **synthetic** data used by the test, so replace every value with the actual laboratory choices:

```json
{
  "specimen_id": "synthetic",
  "delimiter": ",",
  "force_column": "force_kN",
  "force_to_n": 1000,
  "axial_strain_column": "axial_percent",
  "axial_strain_to_fraction": 0.01,
  "transverse_strain_column": "lateral_percent",
  "transverse_strain_to_fraction": 0.01,
  "cross_section_m2": 0.0001,
  "sample_start": 0,
  "sample_end": 4,
  "normalization_notes": "synthetic measured-column example"
}
```

Set both transverse fields to `null` if lateral strain was not measured. Unit factors must be positive; the original columns must already use the intended force and strain signs. The CSV must be UTF-8 with unique headers and comma, semicolon or tab delimiter. Sample indices count CSV data records, excluding the header and blank lines. Every selected column must contain finite values on every data row; the tool does not filter, resample, infer strain from machine displacement, or choose a window. Preserve the exact mapping and CSV: their hashes are recorded in the normalized JSON. If the CSV is a converted export, also preserve the original instrument file and its provenance separately; the fit checks the CSV hash, not that earlier conversion.

```sh
python3 scripts/normalize-tensile-csv.py --csv /path/to/measured.csv \
  --mapping /path/to/mapping.json --output /path/to/new-normalized.json
gendesign calibration-fit-tensile /path/to/new-normalized.json /path/to/measured.csv
```

The normalizer refuses an existing destination and does not register a fit. Review the mapping, measurements and units independently before interpreting any result.

To preserve the exact CSV, mapping, normalized input and pilot fit in a replayable package, and bind it to a specimen in an exported calibration dataset:

```sh
python3 scripts/tensile-fit-package.py prepare --csv /path/to/measured.csv \
  --mapping /path/to/mapping.json --cli /path/to/gendesign --output /path/to/new-tensile-package
python3 scripts/tensile-fit-package.py verify --package /path/to/new-tensile-package --cli /path/to/gendesign
python3 scripts/bind-tensile-fit-to-calibration.py \
  --calibration-export /path/to/calibration-export --fit-package /path/to/new-tensile-package \
  --cli /path/to/gendesign --specimen-id SPECIMEN_UUID --output /path/to/new-binding.json
python3 scripts/bind-tensile-fit-to-calibration.py \
  --calibration-export /path/to/calibration-export --fit-package /path/to/new-tensile-package \
  --cli /path/to/gendesign --specimen-id SPECIMEN_UUID --verify /path/to/new-binding.json
```

Preparation and replay require identical CLI and normalizer hashes. For datasets with a label mapping, the fit label and source digest must match the mapped specimen; otherwise the fit specimen ID must equal the UUID. The source CSV bytes must equal the registered measurement bytes. Preserve any instrument-native original separately if the CSV is converted. The binding is offline and unverified: it does not register the fit, authenticate observations, validate the method or axes, or establish material applicability. Do not modify inputs concurrently during verification; a failed preparation may leave a partial directory.

## Pilot shear fit

`gendesign calibration-fit-shear NORMALIZED_JSON RAW_FILE` fits a caller-selected window of measured **engineering shear strain** against caller-normalized shear stress in pascals. The caller must choose the correct test method and stress conversion for the actual rig; the command does not divide force by an assumed area, infer strain from crosshead displacement, determine specimen axes, or validate the selected window. Engineering shear strain is twice tensor shear strain. Record the conversion, calibration, geometry, uncertainty and original instrument files separately.

For example, a normalized input has `schema_version: 1`, `specimen_id`, `source_sha256`, `normalization_description`, `mode` (`g12`, `g23`, or `g31`), zero-based inclusive `sample_start` and exclusive `sample_end`, and `samples` containing `engineering_shear_strain` and `shear_stress_pa`. Supply at least three selected samples with varying strain and positive fitted slope. The source hash must match `RAW_FILE`; it identifies bytes and does not verify the conversion. The result's normalized-input hash is computed from the parsed input reserialized by the program, so preserve the exact original normalized file independently.

The reported slope is an **unverified pilot fit**, not a standards-certified test, a complete material card, or an applicability decision. Its ordinary least-squares slope standard error assumes independent constant-variance residuals and omits instrument, geometry, conversion, sampling and batch uncertainty. A separate suitable test setup is required for each declared mode; material-axis labels must be checked independently. Keep all raw files, converted values, failures and specimen metadata for review.

For a CSV with measured engineering shear strain and method-specific shear stress columns, `scripts/normalize-shear-csv.py` prepares the fit input. Create and preserve a mapping JSON; the following values describe a **synthetic** test, not a real instrument:

```json
{
  "specimen_id": "synthetic",
  "mode": "g23",
  "delimiter": ",",
  "shear_strain_column": "strain_percent",
  "shear_strain_to_fraction": 0.01,
  "shear_stress_column": "stress_mpa",
  "shear_stress_to_pa": 1000000,
  "sample_start": 0,
  "sample_end": 4,
  "normalization_notes": "synthetic measured-column fixture"
}
```

Both unit factors must be finite and positive. Supply columns that already use the intended signs and the correct engineering shear strain convention; the program does not infer stress from force or a rig geometry. CSV must be UTF-8, use unique headers and a comma, semicolon or tab delimiter. Every row in both selected columns must be finite. Sample indices count CSV data records and the output path must be new. The normalizer records hashes of the input CSV and exact mapping, but does not authenticate either or establish that the selected columns have the stated physical meanings. Preserve the instrument-native original and document any earlier conversion separately.

```sh
python3 scripts/normalize-shear-csv.py --csv /path/to/measured.csv \
  --mapping /path/to/mapping.json --output /path/to/new-normalized.json
gendesign calibration-fit-shear /path/to/new-normalized.json /path/to/measured.csv
```

To retain those inputs and the pilot result together in a new review package, use the same built CLI for preparation and later replay:

```sh
python3 scripts/shear-fit-package.py prepare --csv /path/to/measured.csv \
  --mapping /path/to/mapping.json --cli /path/to/gendesign --output /path/to/new-fit-package
python3 scripts/shear-fit-package.py verify --package /path/to/new-fit-package \
  --cli /path/to/gendesign
```

The package keeps the exact CSV and mapping, normalized JSON, fit JSON, file hashes, and CLI and normalizer hashes. Verification reruns the same tools and compares outputs; it requires matching tool hashes. It checks consistency, not authenticity, independence of the calculation, test validity, or material applicability. Preserve instrument-native originals separately if the CSV is an export. Existing destinations are refused; an interrupted preparation can leave a partial directory, which must be inspected and removed before retrying.

A prepared fit package can be linked offline to the exact specimen in a verified `calibration-export`:

```sh
python3 scripts/bind-shear-fit-to-calibration.py \
  --calibration-export /path/to/calibration-export --fit-package /path/to/fit-package \
  --cli /path/to/gendesign --specimen-id SPECIMEN_UUID --output /path/to/new-binding.json
python3 scripts/bind-shear-fit-to-calibration.py \
  --calibration-export /path/to/calibration-export --fit-package /path/to/fit-package \
  --cli /path/to/gendesign --specimen-id SPECIMEN_UUID --verify /path/to/new-binding.json
```

For a prepared dataset, use the specimen UUID in its preserved label mapping; the fit's specimen label and source CSV digest must match that mapping and the exported specimen. For a dataset without that mapping, the fit specimen ID must equal the UUID. The fit source must be the same bytes as the registered measurement, so a converted CSV cannot be silently substituted for a different instrument file. Keep the calibration export, fit package, binding record, and any instrument-native originals together. The binding is offline and unverified: hashes and replay do not authenticate measurements or establish the test method, material axes, or applicability. Do not modify these files concurrently during verification.

For separately recorded shear stress and strain streams that have already been converted to pascals and engineering strain, `scripts/pair-timed-shear-series.py` can prepare a paired CSV only when both UTF-8 CSV files contain `time_s` and the respective `shear_stress_pa` or `engineering_shear_strain` columns and have exactly matching, strictly increasing timestamps in seconds. Supply `--same-clock-evidence` with a reference to the synchronization evidence and `--output` with a new directory. The package preserves both source CSVs, the paired CSV, hashes and the caller's clock claim. It never invents timestamps, interpolates or silently drops rows. Matching timestamps and a claim do not authenticate a shared clock, source units, specimen identity or material axes; independent review is required before fitting. The Fortus reference's published shear files lack timestamp columns and are refused by this tool.

For tensile data, `python3 scripts/pair-timed-tensile-series.py --force FORCE.csv --axial-strain AXIAL.csv --same-clock-evidence EVIDENCE --output NEW_DIRECTORY` pairs files with exact headers `time_s,force_n` and `time_s,axial_strain`. Optionally add `--lateral-strain LATERAL.csv` with header `time_s,lateral_strain`. Force must already be in newtons and strains dimensionless; timestamps must be finite, strictly increasing and exactly equal as decimal values in every supplied file. The tool preserves source bytes and a caller-claimed clock reference, never interpolates, and produces `paired.csv`. A local strain measurement and measured cross-section are still required; crosshead displacement is not a substitute. The preserved Fortus tensile force/crosshead file lacks the required time header and is refused.

Run `python3 scripts/timed-tensile-fit-package.py prepare --pairing PAIRING_DIRECTORY --mapping FIT_MAPPING.json --cli GENDESIGN --output NEW_PACKAGE` and use its `verify` subcommand to replay the pairing and pilot fit. The fit mapping must use the paired column names and unit factors of one, with a lateral column exactly when the pairing includes it. Register the paired CSV as a converted primary measurement and retain its source files in a version-3 dataset under `tensile_force`, `tensile_axial_strain`, and, when supplied, `tensile_lateral_strain`. Then `python3 scripts/bind-timed-tensile-to-calibration.py --calibration-export EXPORT --timed-package PACKAGE --cli GENDESIGN --specimen-id UUID --output NEW_BINDING.json` verifies the declared specimen/channel and exact source identities; use `--verify` to replay. These checks do not authenticate the specimen association, measurement conversion or shared clock.

When synchronized channels have different sample times, `python3 scripts/pair-interpolated-tensile-series.py --force FORCE.csv --axial-strain AXIAL.csv --same-clock-evidence EVIDENCE --maximum-gap-s GAP --output NEW_DIRECTORY` optionally accepts `--lateral-strain LATERAL.csv`. It uses the same headers and units, places interpolated strain values at each force timestamp, and refuses extrapolation or any interpolated interval wider than the positive caller-supplied gap. An exact timestamp match uses its recorded value directly and does not require a bracket gap. It retains every source file, reports interpolation counts and largest used gaps, and uses 50-digit decimal arithmetic. The separate `interpolated-tensile-fit-package.py` and `bind-interpolated-tensile-to-calibration.py` commands have the same argument patterns as the timed tensile package and binder above. Interpolation can introduce bias and correlations; ordinary fit standard errors can be invalid. The clock, gap choice, sampling, source conversion and resulting uncertainty require independent review.

To preserve a timestamp-pairing package together with the downstream pilot shear fit, use:

```sh
python3 scripts/timed-shear-fit-package.py prepare --pairing /path/to/pairing \
  --mapping /path/to/shear-mapping.json --cli /path/to/gendesign --output /path/to/new-package
python3 scripts/timed-shear-fit-package.py verify --package /path/to/new-package --cli /path/to/gendesign
```

The mapping uses the paired CSV's `engineering_shear_strain` and `shear_stress_pa` fields with unit factors of 1, an explicit mode and fit window. Verification checks and replays the pairing and fit with the same tools, preserving both timestamped streams. It does not authenticate the claimed common clock, units, source or physical applicability. An interrupted preparation can leave a partial output directory; inspect it before retrying.

A timed shear fit can be bound to an exported calibration dataset with `scripts/bind-timed-shear-to-calibration.py --calibration-export EXPORT --timed-package PACKAGE --cli GENDESIGN --specimen-id UUID --output NEW_BINDING.json`; repeat with `--verify BINDING.json` to replay. Register the paired CSV as a **converted measurement** using the same specimen label as the fit. The binding refuses a record that calls the derived paired CSV an original instrument file. For a version-3 dataset, declare the retained source CSVs as additional streams for that specimen with channels `shear_stress` and `engineering_shear_strain`. The binder requires their hashes and bytes to match the corresponding timed package files and emits a version-2 binding receipt. Version-3 datasets missing either stream are refused. Version-1/2 datasets retain the legacy version-1 binding, where the two source files remain only in the separate timed package. Keep that package in both cases: it contains the pairing and fit replay evidence. Hashes, labels and matching timestamps do not authenticate the specimen association, source conversion, common clock, method, axes or applicability.


For review after fit packages are prepared, the [material-evidence guide](../../docs/research/material-evidence-draft.md) describes optional caller-chosen minimum specimen and reported print-batch counts and refusal of reused primary measurement hashes. Record the criteria before reviewing outcomes. These checks cannot prove specimen independence or replace a laboratory review.
