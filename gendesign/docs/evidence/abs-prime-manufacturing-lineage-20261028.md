# ABS Prime manufacturing and measurement lineage

Recorded 2026-10-28. **Four additional author-provided manufacturing records are
now retained and checked. They strengthen recipe traceability, but do not establish
which toolpath and thermal history belong to the six tested coupons. S2-10 remains
open.** No elastic constants or applicability claims were added.

The public reference is Fayazbakhsh's [Mendeley version 1](https://doi.org/10.17632/4h2v2yctf4.1),
CC BY 4.0, associated with the [Rodrigues et al. paper](https://doi.org/10.1016/j.jmrt.2023.05.088).
The [retention receipt](../../data/measurements/abs-prime-aon3d-reference/manufacturing-selected-20261028/receipt.json)
records exact archive-member names, compressed/uncompressed hashes, offsets and
CRCs. HTTP ranges matched the retained archive size and ETag and ZIP directory;
each local header, decompressed length and CRC matched. This verifies selected
publisher bytes, not the complete archive's hash or physical experimental lineage.
Factory/CAD payloads, commercial UI screenshots and commercial application code
were not retrieved. G-code is retained as author-provided experimental manufacturing
data, not as a geometric oracle, application implementation or command template.

| Retained original record | What it establishes | Remaining limit |
|---|---|---|
| Factory notes | The authors state that coupons used T0 with a 0.4 mm nozzle; T1's 0.6 mm configuration was unused. | This is an author assertion, not a machine execution record. |
| G-code | The file declares Simplify3D 4.1.2, 0.2 mm layers, nominal 100% infill and a 2,400 mm/min default speed. Its active thermal commands set T0 to 245 °C initially, then 240 °C; bed target 100 °C and chamber target 90 °C. | Generation time is August 2022. One settings header names seven Type I models, but executable comments name both Type I and Type II processes. No specimen/batch identifier connects this mixed-process file to DB-I-1 through DB-I-6. |
| Cooling notes | The authors describe an eight-hour post-print chamber hold, then cooling. They separately describe preheating the same printer for a cooling-profile experiment. | A prescribed protocol and a repeated cooling experiment are not the coupons' recorded thermal history. |
| Cooling workbook | 23,009 finite samples with strictly increasing local timestamp strings on 11 January 2023. Chamber current spans 35.81–90.31 °C and bed current 37.14–100.24 °C. | Timezone and specimen/run identifiers are absent. One final row has a truncated timestamp and no channels; it is preserved and excluded from numerical summaries. |

The [manufacturing screen](../../outputs/stage2-benchmarks/abs-manufacturing-screen-20261028.json)
retains every selected header setting and active temperature/tool command by line
number. Semicolon comments are excluded from execution evidence. In particular,
the bed/chamber shutdown lines at the end of the file are commented out; they must
not be interpreted as executed shutdown commands. The observed target sequence in
the cooling workbook is `(chamber, bed) = (90,100)`, `(90,0)`, then `(30,0) °C`.
These are commanded targets and reported measurements, not independent instrument
calibration or evidence of any specimen's treatment.

The author-hosted [preprint](https://www.torontomu.ca/content/dam/frames/publications/Rodrigues_et_al_2023.pdf),
retained with this investigation, supplies the reported recipe/test context. It
reports seven printed Type I specimens and six tensile-tested specimens, and a
50 mm DIC gauge with a 3 kN load cell. The G-code's first-layer temperature is more
specific than the paper's nominal nozzle setting; it is not a reason to silently
replace the original paper-derived process record. Prior intake/fit/process
artifacts remain immutable and unverified.

## Clock and specimen associations

The tensile environment workbook's **Data** sheet contains 283 finite samples on
8 November 2022. Other dates in its **Events** and **Details** sheets describe
logger/device metadata; they are not additional tensile environment measurements.
The January 2023 cooling experiment is later than that November data series and
cannot be its pre-test coupon cooling history. Neither workbook maps an absolute
clock interval to each of the six relative-time tensile/DIC sheets.

The [full converted-image clock screen](../../outputs/stage2-benchmarks/abs-image-clock-screen-20261028.json)
checks the retained 3.66 GB ZIP digest and every TIFF payload's CRC and hash.
All 1,596 frames are 2464 × 2056, 8-bit greyscale. None has standard TIFF `DateTime`,
Exif IFD or XMP metadata. ZIP member times range from 20:33 to 21:19 on 11 January
2023 without a timezone; these are file timestamps, not authenticated acquisition
clocks. This screen does not rule out arbitrary information in pixels or private
encodings and does not recompute DIC. It supplies no clock join to the November
logger. The authors' original acquisition-format images remain unavailable in the
retained printed-coupon record.

```mermaid
flowchart LR
  P[Published recipe and protocol] --> G[Preserved G-code and manufacturing notes]
  P --> C[Separate January cooling experiment]
  P --> W[Six converted tensile and DIC workbook sheets]
  W --> I[DB-I-1 image indices match converted TIFF names]
  L[November environment logger] -. No specimen clock mapping .-> W
  G -. No executed batch-to-specimen mapping .-> W
  C -. Later experiment; not coupon history .-> W
  I -. No standard acquisition clock metadata .-> L
```

## Reproduction and controls

Run:

```bash
python3 scripts/verify-abs-prime-manufacturing.py --output NEW_MANUFACTURING_REPORT.json
python3 scripts/check-abs-prime-image-clock.py --output NEW_IMAGE_CLOCK_REPORT.json
python3 -m pytest -q tests/test_abs_manufacturing_records.py
```

The manufacturing verifier rechecks retained compressed and original bytes against
the pinned central directory before parsing. Two tests cover commented-command
exclusion, malformed/duplicate parameters, clock ordering, incomplete tails and
refusal of valid data appearing after an incomplete tail. The
[refusal receipt](../../outputs/stage2-benchmarks/abs-recipe-lineage-20261028/refusal-controls.json)
also proves corruption refusal before output and refusal to overwrite an existing
report. Both tests and Python compilation pass.

An initial diagnostic collected every datetime cell in the environment workbook,
including Events/Details. Its [earlier report](../../outputs/stage2-benchmarks/abs-manufacturing-all-cell-date-scan-20261028.json)
is excluded as an environment-series date set. The accepted verifier selects only
finite **Data** rows and checks the clock header; it agrees with the prior
283-row logger screen. No original workbook was modified.

To close the physical lineage gap for this candidate, obtain the actual printed
batch/toolpath assignment and treatment record for each tested specimen, original
force/DIC acquisition exports and their synchronized channel/clock metadata,
dimensional/axis records and instrument calibration/uncertainty information. Do not
use the filament-raw-data directory, ZIP file times, nominal G-code settings or the
later cooling experiment as substitutes. Other orientations/constants and untested
envelopes remain explicit. The retained records are useful evidence; they are not
an admitted calibration profile or completion of Stage 2.
