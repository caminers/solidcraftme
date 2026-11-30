# Measurement handoff for a printer/material profile

This is a collection request for a laboratory or operator. It contains **no measured data**. The aim is to obtain traceable small-strain elastic measurements for one named printer, filament batch and print recipe; the software can accept other profiles when their own evidence is available.

## Agree on the test before printing

1. Identify the laboratory, operator, intended test methods, equipment, grips, strain measurement, environmental conditions and test rate. Record the method and any deviations. Establish a pilot sample count, uncertainty target, and a rule for recording failed specimens before testing.
2. Review `specimen-plan.csv`. Its five specimens in each of six modes are a starting matrix, not a statistically justified requirement. Plan independent print batches and reserve separately manufactured parts for later validation.
3. Review the tensile STL against the chosen method and equipment. Its coordinates are in millimetres; it is **not a certified standard specimen**. Choose appropriate shear specimens and fixtures separately. If a direction, specimen, rig or measurement is impractical, leave it unmeasured and record why.
4. Define a right-handed material frame and document how each coupon's measured direction or shear plane relates to that frame, the build direction and actual raster pattern. A coupon label or STL orientation alone does not establish material axes; alternating rasters and multiple wall paths may make a single homogeneous frame unsuitable.

## Record the build and tests

1. Copy the starter package to a working location. Complete `recipe-template.json`; retain unknown fields as null. Save the original slicer project, effective profile and generated toolpaths, plus printer/firmware, filament maker, grade, lot, conditioning, placement, process settings and relevant dates. Preserve original files before any conversion.
2. Assign unique specimen IDs and print-batch IDs in `specimen-plan.csv`. After printing, fill `specimen-metadata-template.csv` with dimensions, mass, actual axes, conditioning, test equipment, calibration, environment and observations. The metadata dimensions and uncertainties use SI units; document measurement locations and methods separately. If the full specimen-to-material rotation and measured strain rate are known, record the nine matrix entries and rate as described in the starter README; otherwise leave those fields blank. Keep every specimen, including failures and excluded tests, in the record.
3. Preserve each instrument's original time series and acquisition metadata, units, calibration records and test reports. Record force and local axial strain for tensile modulus, plus measured lateral strain where Poisson ratios are sought. For shear, retain measured engineering shear strain and the method-specific quantities needed to calculate shear stress. Crosshead movement alone is not local gauge strain. Document synchronization evidence when instruments use separate clocks.
4. Place raw originals under a dedicated directory without changing their bytes. For each file, calculate `sha256sum path/to/file` and enter the 64-character digest and its path relative to that directory on the matching measured specimen row. Document any conversions in separate files; retain both originals and conversions.

## Return for review

Provide the completed recipe and specimen files, original slicer project and effective settings, toolpaths, instrument originals and acquisition metadata, test method and deviations, axis diagrams, calibration and uncertainty information, and any conversions or synchronization evidence. Include the planned, failed and held-out specimen records. Keep the original files and working copies separately.

The analysis team can follow the intake and fit instructions in [README.md](README.md). Hashes establish byte identity, not measurement authenticity or applicability. Tensile data alone do not identify all orthotropic constants; missing shear, lateral-strain or process evidence must remain explicit. These measurements do not establish strength, fatigue, creep or part safety.
