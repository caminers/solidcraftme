# Public calibration reference screen — 2026-10-27

This is a source and applicability screen, not a calibration or an intake of raw test data. S2-10 remains open.

## UltiMaker S7 multimaterial study

Irving, Eluri, Zhang and Gnanasambandam, [Bayesian Sequential Experiments for Tensile Testing of Multi-material Fused Filament Fabricated Dogbones](https://doi.org/10.5281/zenodo.21939238), Zenodo, version 1, published 2026-08-14, CC BY 4.0. The authors report 35 process settings, three repetitions each, printed on an UltiMaker S7 and tested on a Shimadzu machine. The specimens combine tough PLA and ABS; raw measurements and images are distributed in a 3.9 GB archive. We did not download or inspect that raw archive, and cannot establish individual specimen identity, measurement channels, orientation, validity or linkage to its recipe from the landing page.

The 255.8 kB supporting archive was downloaded for this screen; its MD5 `973602910bff54615f3268a19cac19c1` matches the publisher listing and its SHA-256 is `70b560238c50647691e1b397864340b35d2bc8a29822ac11c555111a4bf7fdf2`. The archive is available from the DOI landing page; it is not incorporated into this repository. Its `Metadata.md` describes 15% grid infill, varying ABS proportion, speed and layer height, and material-specific temperatures. It mentions possible additional pure-material experiments without establishing that they were performed. Its filled checklist says optical microscopy data was not collected as part of the dataset, while the landing page says microscope images are included; this discrepancy requires reconciliation against the raw archive or authors. The downloaded supporting archive also contains notebooks, a workbook and a checklist; no notebook code was adopted or executed.

**Decision:** do not use this reference as the single-material orthotropic calibration or as evidence closing S2-10. Sparse infill and multimaterial construction are outside a homogeneous solid-material assumption unless separately modeled and validated. Before any narrower use, inspect and hash original specimen files, reconcile specimen-to-recipe mapping and the microscopy discrepancy, establish material and build axes, measurement methods and units, and establish which properties the tests actually identify. Do not infer a universal printer/material profile or unmeasured elastic constants.

## PETG desktop-printer study

Desouky, AlHamidi and Abdulla, [Experimental Investigation of FDM printing properties using desktop printer](https://doi.org/10.17632/zvt28hz3kf.1), Mendeley Data, version 1, published 2024-06-04, CC BY 4.0. The landing page describes per-specimen conditions and reported tensile properties, and says G-code is based on PrusaSlicer defaults. It does not establish that the detailed original instrument time series or complete versioned recipe are available. No files were downloaded or inspected in this screen. Treat it as a candidate for further investigation, not raw calibration evidence.

Follow-up: the [publisher root listing](../../outputs/stage2-benchmarks/petg-desktop-root-listing-20261027.json) contains four text files; the described results and factorial sheets were not in that root listing. The [screen](../../outputs/stage2-benchmarks/petg-desktop-root-screen-20261027.json) checked all four temporary downloads against the publisher's SHA-256 and byte lengths. The study's text metadata states CC BY-SA 4.0, whereas the landing page states CC BY 4.0; reconcile the discrepancy before redistribution. Only the root listing was examined, and a separate record request failed DNS lookup, so this does not establish that the sheets are unavailable elsewhere. The study describes infill settings from 10% to 100%, which cannot all be assumed to represent solid bulk material. No original time series or complete named-printer recipe was obtained, and S2-10 remains open.

## AON3D M2+ ABS Prime printed coupons

The [Mendeley dataset](https://doi.org/10.17632/4h2v2yctf4.1) and [associated paper](https://doi.org/10.1016/j.jmrt.2023.05.088) describe six printed ABS coupons with load synchronized to 2D DIC and a named print process. A selectively retrieved [workbook and provenance record](../../data/measurements/abs-prime-aon3d-reference/README.md) contain six DIC-derived strain and ADC-load sheets. Archive member CRC and retained hashes were checked, but the full archive hash was not verified and the original instrument/image lineage was not established. Only one print orientation is described; do not promote these derived rows to verified raw calibration or infer the remaining orthotropic constants. This is a promising partial reference and S2-10 remains open.

### 2026-10-28 ABS manufacturing/clock follow-up

The [new lineage audit](abs-prime-manufacturing-lineage-20261028.md) preserves and
checks G-code and separate cooling telemetry, but establishes no individual
specimen-to-batch or acquisition-clock link. It documents why the January cooling
run and converted-image file times cannot substitute for November specimen
histories. The NIST AMB2018-03 result links were also checked live: its
[measurement-data page](https://www.nist.gov/ambench/benchmark-test-data) warns that
some links are deactivated, and its AMB2018-03 tensile entry currently has no data
link. No NIST tensile measurements were obtained from that page. Alternative
landing-page candidates were screened without admitting them as calibration.
