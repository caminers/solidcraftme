# S2-10 calibration plan: PLA on a Creality Ender-3 S1

Status: **written plan, draft v1 (2026-10-29). It contains no measurements.** Every
number below is a design choice, a planning estimate taken from cited literature, or a
value from a standard. Standard values that research could only confirm from secondary
sources are marked **verify against purchased standard**. Prices are indicative estimates,
not quotes. Nothing synthetic may enter the dataset.

Gate: Stage 2, S2-10. The gate needs this written plan *and* provenance-preserved raw
measurements for a named recipe, with measured, inferred and unknown constants listed
separately and the untested envelope stated (docs/stage-2-plan.md; owner decisions in
docs/decisions/stage-2-scope-20261029.md).

Package contents: see [README.md](README.md). Coupon geometry:
[coupons/geometry.json](coupons/geometry.json), STLs in `coupons/stl/`. Specimen matrix:
[specimen-plan.csv](specimen-plan.csv). Recipe: [recipe-draft.json](recipe-draft.json).
Lab request: [LAB-ANCHOR-REQUEST.md](LAB-ANCHOR-REQUEST.md). Bill of materials:
[BOM.md](BOM.md). The starter kit in `calibration/starter/` is unchanged and remains the
generic reference.

---

## 1. Scope and boundaries

**In scope.** The nine small-strain linear-elastic constants of one homogenized
orthotropic material in the code's convention:

- `young_moduli_pa` = [E1, E2, E3];
- `shear_moduli_pa` = [G12, G23, G31], using engineering shear strain (gamma = 2 eps_ij);
- `poisson_ratios` = [nu12, nu23, nu31], with nu_ij = -eps_j / eps_i under uniaxial stress
  along i (crates/analysis/src/lib.rs:58-69; crates/contracts/src/material_evidence.rs:12-39).

A measured nu31 must come from a coupon loaded along 3 with lateral strain along 1
(scripts/check-material-evidence-fits.py:41-46). The plan therefore measures nu31
directly on Z coupons. It is never converted from nu13.

**Material represented.** The material is the zero-wall core of one frozen recipe:
alternating +/-45 degree lines at 100 % infill, printed on one Ender-3 S1 from one
filament lot. Production walls/perimeters are **not** represented. Any part analysis
that relies on walls is outside this card's envelope.

**Out of scope.** Strength, yield, fracture, fatigue, creep and long-duration loading,
and any part-safety claim. Tests stop at small strain (section 12). Failure data may be
recorded in separate later runs but must never enter this dataset's fits.

**Declared method deviations** (recorded in every specimen's `test_method` text and in
the conversion documents):

1. **D-1, printed to shape, no machining.** Coupons are printed to final shape, notches
   included. Gauge regions have zero walls and zero top/bottom shells, set by a modifier
   volume. Standards for composites/plastics assume machined or moulded specimens.
2. **D-2, straight-sided bars.** Tension coupons are straight-sided rectangular bars in
   the style of ASTM D3039 / ISO 527-4, not ASTM D638 or ISO 527-2 dog-bones. The
   dimensions are a project choice, so the coupons are **not** standard-certified.
3. **D-3, bonded strain gauges.** Local strain is measured with bonded foil strain gauges
   on a low-modulus, ridged substrate. Gauge reinforcement is quantified by the lab
   anchor set and either corrected by a declared method or carried as uncertainty
   (section 8.4).
4. **D-4, DIY frame.** The load frame and load cell are DIY. Force traceability comes from
   certified masses, not an accredited machine verification (section 10.2).
5. **D-5, G12 by off-axis tension.** G12 comes from 45-degree off-axis tension. This is
   conditional on the tetragonal check (section 6.5); V-notch shear is the fallback.

**Envelope that the data will support** (to be filled with measured ranges). Test
temperature about 23 +/- 2 C (logged). Relative humidity about 50 % (logged). Strain up
to 0.35 %, engineering shear strain up to 0.65 %. Strain rate about 1.7e-4 s^-1. Load
duration up to about 60 s per test. Specimen age 6-8 days after printing. One printer,
one recipe, one filament lot, the as-printed zero-wall core.

**Untested envelope, stated explicitly.** This includes:

- temperatures away from about 23 C; PLA softens towards its glass transition (roughly
  55-60 C, a literature value to confirm from the filament datasheet);
- longer load durations, creep and other strain rates;
- humidity exposure and ageing beyond the age window;
- other layer heights, line widths, thicknesses, layer counts and layer times outside
  the band;
- walls/perimeters, other printers, other filament lots;
- compression (except the bending validation), cyclic loading and large strain.

---

## 2. Named profile

| Item | Value |
|---|---|
| Profile name | `pla-ender3s1` |
| Printer | Creality Ender-3 S1: plain S1, not the Pro or Plus. Open frame, bed-slinger (bed moves in Y, print head in X), build volume 220 x 220 x 270 mm. Stock direct-drive extruder and stock CR-Touch unless a change is recorded before the freeze. |
| Material | PLA. Maker, grade, colour, lot and diameter are recorded at the freeze. Buy the whole programme's filament from **one lot** (section 3). |
| Layup | Alternating +45 / -45 degree straight lines, measured from build-plate +X toward +Y, at 100 % infill, in every layer. |
| Walls | Zero walls and zero top/bottom shells over each whole coupon, via a modifier volume (D-1). |
| Material frame | 1 = build-plate X, 2 = build-plate Y, 3 = build Z, right-handed (section 4). |
| Slicer, firmware, filament lot | Not yet chosen. They are frozen and recorded before batch P1 (section 3). |

---

## 3. Recipe freeze checklist

Complete [recipe-draft.json](recipe-draft.json), then set `status` to `frozen` before
pilot batch P1 is printed. After the freeze, nothing in this list may change for any
coupon, orientation or batch. Only part placement and orientation may vary. This avoids
the Onyx confound, where orientation groups were printed with different wall counts.
Any change creates a *new* recipe and a new dataset.

| # | Item to freeze and archive | Evidence to keep (hash each file, SHA-256) |
|---|---|---|
| F1 | Slicer name and exact version. Disable auto-update. | Installer or AppImage hash; `--version` output |
| F2 | Slicer **project file** (e.g. `.3mf`) per plate type, with object names equal to specimen IDs and **label objects** enabled | Project file per plate per batch |
| F3 | **Effective profile**: the full resolved configuration dump (printer, filament and process), not just the preset names | Exported config (`.ini`/`.json`) and its SHA-256, recorded as `effective_profile_sha256` |
| F4 | **G-code per plate per batch**: the exact bytes executed. Hash the file on the SD card after printing, and compare with the slicer output hash. | G-code files and their hashes in the batch manifest (section 13.2) |
| F5 | Firmware: the full `M115` response (build string) and the `M503` settings dump (steps/mm, acceleration, jerk/junction deviation, linear advance K, PID values). No firmware updates for the whole programme. | `M115` and `M503` text captured at every batch |
| F6 | Machine calibration: e-steps, flow/extrusion multiplier, Z-offset, bed mesh (`M420 V` or the `G29` output), belt tension check, nozzle part number, and nozzle hours or a "new nozzle at freeze" record | Mesh and offsets captured per batch |
| F7 | Filament maker, product/grade, colour (prefer natural or one fixed colour), **lot number**, nominal and measured diameter (10 readings, ovality), spool IDs | Spool label photos; diameter sheet |
| F8 | Drying: temperature, duration, dryer model and post-dry storage (dry box with hygrometer). Re-dry before every batch with the same settings. | Drying log with UTC times; dry-box RH log |
| F9 | Nozzle temperature (and first-layer value) | In F3 |
| F10 | Bed temperature (and first-layer value), bed surface type and cleaning method | In F3 plus a text record |
| F11 | Layer height and first-layer height. Coupon flat thickness must be an **odd** number of layers: 21 x 0.20 mm = 4.2 mm by default. Regenerate the STLs with `generate_coupons.py --layer-height ...` if this changes. | In F3; `coupons/geometry.json` `layer_assumption` |
| F12 | Extrusion (line) width for infill and first layer. Nozzle diameter. | In F3 |
| F13 | **Infill: rectilinear straight lines, 100 %, angle 45 degrees, rotating 90 degrees every layer**, giving alternating +45/-45 in every layer including the first and last. Solid/top/bottom pattern and angle set to the same, or shell counts set to 0, so that no layer differs. | In F3; confirmed by the G-code audit (section 13.3) |
| F14 | **Zero walls**: a modifier over each whole coupon (or an equivalent per-object override) sets wall/perimeter count = 0 and top/bottom shell layers = 0. Freeze the production wall count separately, for later use. | In F3 and F2; confirmed by the G-code audit (no perimeter moves) |
| F15 | Infill-line connection at the coupon boundary (connected zig-zag vs free ends), gap fill, thin-wall detection, ironing (off), "only one wall on top" type options (off) | In F3 |
| F16 | Cooling: fan percentage by layer, minimum layer time and slowdown rules | In F3 |
| F17 | Speeds and accelerations: infill speed, first-layer speed, travel; acceleration/jerk if the slicer emits them (else F5) | In F3 |
| F18 | **Layer-time band**: the per-layer time range allowed in gauge-region layers, chosen so that no minimum-layer-time slowdown triggers. Plates use pacer towers (`PACER-100`) where needed. | G-code audit report per plate |
| F19 | Plate layout rules: allowed bed region, minimum spacing, brim only on Z coupons and only in the bottom grip zone, randomized slot assignment with a recorded seed (section 11.3) | Layout screenshots per plate per batch |
| F20 | **Ambient during printing.** The printer is open-frame: log room temperature and RH next to the printer (UTC clock) from print start until removal. Allowed band: to be frozen, e.g. 20-26 C. Doors closed, no fans or drafts, no enclosure. If an enclosure is ever used, it must be used for every batch. | Ambient logger file per batch |
| F21 | Printer thermal log. Print from SD card (the byte-identical file in F4), with a USB host (e.g. OctoPrint) attached that logs `M155` temperature auto-reports, job start/end and pauses with NTP-synced UTC timestamps. | Host serial/job log per batch |
| F22 | Post-print handling: cool on the bed to below 30 C (logged) before removal; marking scheme (section 13.1); time to storage | Batch manifest |
| F23 | SolidCraft process record: enter the frozen recipe as the `study.process_profile` of the captured revision used for S2-10, then export it with `gendesign calibration-process` | `process.json` and its SHA-256 (= `process_sha256` of every specimen) |

The freeze is complete only when F1-F23 are filled, archived and hashed, the G-code audit
passes on the P1 plates, and an independent reviewer has signed the freeze record.

---

## 4. Material frame

Print coordinates are material coordinates. Axis 1 is build-plate +X (print-head travel,
to the right). Axis 2 is build-plate +Y (towards the back of the machine; the bed itself
travels along Y). Axis 3 is build +Z (up). The frame is right-handed: X x Y = Z.

```
                 3 = +Z (build direction)
                 ^
                 |        2 = +Y (towards the back; the BED moves along Y)
                 |       /
                 |      /
                 |     /
                 |    /
                 |   /
   front-left    |  /
   (home)        o--------------------> 1 = +X (gantry / print-head travel)

   Layer k   (+45):   / / / / / / /    lines along (+1,+1,0)/sqrt2
   Layer k+1 (-45):   \ \ \ \ \ \ \    lines along (+1,-1,0)/sqrt2
   ... alternating through the whole coupon thickness (odd layer count on flat coupons)

   Specimen frame used in the CSV and STLs (x_s, y_s, z_s):
     x_s = load / long axis, y_s = width (lateral-gauge or notch axis), z_s = thickness,
     front gauge face = +z_s face. specimen_to_material columns = x_s, y_s, z_s in (1,2,3).

   Examples (columns of specimen_to_material):
     T1-FLAT : x_s=+1, y_s=+2, z_s=+3      T3-Z-A : x_s=+3, y_s=+1, z_s=+2
     T2-EDGE : x_s=+2, y_s=+3, z_s=+1      VN-G31 : x_s=+1, y_s=+3, z_s=-2
     OA45P-12: x_s=(+1,+1,0)/sqrt2, y_s=(-1,+1,0)/sqrt2, z_s=+3
```

**Why this frame should be orthotropic, and what must be checked.** Reflecting y to -y
maps a +45 layer onto a -45 layer, and reflecting x to -x does the same. For a thick
alternating stack this only shifts the stack by one layer, so X and Y are mirror planes
of the homogenized material, and Z is the stacking normal. Rotating by 90 degrees about Z
also maps the layup onto itself, so the ideal material is **tetragonal**: E1 = E2,
nu13 = nu23, G31 = G23 and nu31 = nu32. On a bed-slinger, both +45 and -45 lines move X
and Y together, so machine X/Y differences act on both line families alike. These
equalities are **checks, not assumptions** (section 7). Several things can break them:
first/last-layer effects, the direction of edge turnarounds, X/Y step or belt errors, and
Y-axis inertia on tall parts.

**Before printing P1, verify the axis directions physically.** Jog +X and +Y, and print
a small L-shaped axis-witness tab: long leg along +X, short leg along +Y. Confirm that
the slicer and the firmware do not mirror any axis. Record the result in the freeze
record. Report orientation using the ISO/ASTM 52921 orthogonal notation (longest
dimension first). ISO 17295:2023 superseded it, so **verify that notation against the
purchased ISO 17295**.

---

## 5. Coupon catalogue

All geometry is defined in [coupons/generate_coupons.py](coupons/generate_coupons.py).
Every geometry passed the generator's watertightness and bed-fit checks (results in
`coupons/geometry.json`). Thicknesses assume 0.20 mm layers.

| ID | Shape (mm) | Printed as | Front gauge face | Purpose |
|---|---|---|---|---|
| T1-FLAT | 100 x 10 x 4.2, straight | flat, long // X | top surface (+Z) | fit E1, nu12 |
| T2-FLAT | 100 x 10 x 4.2 | flat, long // Y | top surface | fit E2; check nu21, E1 vs E2 |
| T1-EDGE | 100 x 10 (// Z) x 4.2 (// Y) | on edge, long // X | vertical face, normal -Y | check nu13, E1 edge vs flat |
| T2-EDGE | 100 x 10 (// Z) x 4.2 (// X) | on edge, long // Y | vertical face, normal +X | fit nu23; check E2 edge vs flat |
| T3-Z-A | 100 (// Z) x 10 (// X) x 4.2 (// Y) | upright | vertical face, normal +Y (1-3 plane) | fit E3, nu31 |
| T3-Z-B | 100 (// Z) x 10 (// Y) x 4.2 (// X) | upright | vertical face, normal -X (2-3 plane) | check nu32, E3 A vs B |
| OA45P-12 / OA45N-12 | 150 x 10 x 4.2 at +45 / -45 deg | flat | top surface | fit G12 (conditional, section 6.5) |
| VN-G12 | V-notched beam 76 x 20 x 4.2, notches in-plane | flat | top surface, both faces gauged | G12 fallback and V-notch method check |
| VN-G23 | 76 (// Y) x 20 (// Z) x 4.2 (// X) | upright, notches top/bottom | vertical faces, normal +/-X | fit G23 |
| VN-G31 | 76 (// X) x 20 (// Z) x 4.2 (// Y) | upright, notches top/bottom | vertical faces, normal +/-Y | fit G31 |
| OA30-12 / OA60-12 | 180 x 10 x 4.2 at +30 / +60 deg | flat | top surface | validation, held out |
| OA45-13 | strip 10 x 4.2, 45 deg in the X-Z plane, 75 tall | leaning 45 deg, horizontal ends | vertical face, normal -Y | validation, held out |
| VAL-BEAM | 140 x 20 x 12.6 (63 layers) | flat | top/bottom and side face | validation, held out (4-point bending) |
| PACER-100 | 15 x 15 x 100 tower | upright | none | plate accessory for layer-time control, not a specimen |

Design rationale:

- **One cross-section for all principal tension coupons (10 x 4.2 mm = 42 mm^2).** Only
  orientation differs between T1/T2/T3 coupons. At a planning modulus of E = 3.5 GPa,
  the ISO 527-1 window of 0.05-0.25 % strain needs about 74-368 N; at E = 3.0 GPa about
  63-315 N. This fits a 1 kN-class load cell and the 0-490 N dead-weight verification
  range. The window comes from ISO 527-1 via secondary sources: **verify against
  purchased standard**. E = 3.5 GPa is a planning value from Pozorski & Andrzejewski
  2025 (extensometer on printed PLA), not a measurement.
- **Odd layer count on flat coupons (21 layers).** An alternating +/-45 stack is
  mid-plane symmetric only with an odd count. That removes extension-bending/twist
  coupling (B = 0), so the top-face gauge reads the mid-plane strain. The price is one
  extra +45 layer (11:10), a small imbalance. The E(+45) vs E(-45) check (section 6.5)
  bounds its effect.
- **Width 10 mm** gives about 22 lines at 0.45 mm. The in-layer thickness of the edge
  and Z coupons (4.2 mm, about 9 lines) is **below** the "more than about 10 lines"
  heuristic from the methods research. The E1-flat vs E1-edge and E2-flat vs E2-edge
  checks measure whether this matters. If they disagree beyond tolerance, nu23 and nu31
  are flagged (section 7).
- **Length.** 100 mm for T coupons: 25 mm grips each end, 50 mm free length, gauge at
  the centre, 2.5 widths from each grip. Off-axis coupons are longer (150 and 180 mm)
  to reduce end-constraint effects.
- The **V-notch dimensions** (76 x 20 mm, notch depth 3.8 mm, 90-degree included angle,
  root radius 1.3 mm) follow ASTM D5379 as reported by secondary sources and memory:
  **verify against purchased standard**. The thickness of 4.2 mm keeps the shear window
  at about 94-344 N at a planning value of G = 1.2 GPa. That G is an isotropic estimate
  E/(2(1+nu)) with nu = 0.35, reduced for printing, not a measurement.

---

## 6. Test matrix per constant

### 6.1 Summary (one row per stored constant)

"Front" means the +z_s face. All channels are recorded by **one** logger on **one**
clock (section 10.3). Strain is always measured locally by gauges, never from the
crosshead.

| Constant | Coupon (geometry id) | Printed | Gauge type / orientation / face | Load axis | Strain axes measured | Data channels | Fit method and window (pre-registered, section 14) | Ingest path | Basis |
|---|---|---|---|---|---|---|---|---|---|
| **E1** | T1-FLAT | flat, long // X | planar 0/90 tee rosette (3 mm grids), axial // 1, on the top face; back-face axial grid on pilot/anchor coupons | 1 | eps_1 (axial) | time_s, force_n, axial_strain, lateral_strain, [back axial], ambient T/RH | OLS of stress vs axial strain over axial strain 0.05-0.25 % (ISO 527-1 range; verify against purchased standard) | `pair-timed-tensile-series.py` -> `timed-tensile-fit-package.py` -> `bind-timed-tensile-to-calibration.py` | measured |
| **E2** | T2-FLAT | flat, long // Y | same, axial // 2, top face | 2 | eps_2 | as E1 | as E1 | as E1 | measured |
| **E3** | T3-Z-A | upright, broad face in the 1-3 plane | tee rosette on the vertical zero-wall face (normal +Y): axial // 3, lateral // 1 | 3 | eps_3 | as E1 | as E1 | as E1 | measured |
| **nu12** | T1-FLAT (same fit as E1) | flat | tee lateral grid // 2 | 1 | eps_1, eps_2 | lateral_strain | -d(eps_2)/d(eps_1), OLS over the same window (the fitter returns E and nu together) | as E1 | measured |
| **nu23** | T2-EDGE | on edge, width // Z | tee on the vertical face (normal +X): axial // 2, lateral // 3 | 2 | eps_2, eps_3 | as E1 | -d(eps_3)/d(eps_2), same window | as E1 | measured |
| **nu31** | T3-Z-A (same fit as E3) | upright | tee lateral grid // 1 | 3 | eps_3, eps_1 | as E1 | -d(eps_1)/d(eps_3), same window | as E1 | measured |
| **G12** | OA45P-12 and OA45N-12 in equal numbers (primary if the section 6.5 check passes), else VN-G12 | flat | planar 0/45/90 rectangular rosette on the top face, 0 deg // load; back axial grid on pilot/anchor coupons | +/-45 deg in the 1-2 plane | eps_x', eps_y', eps_45 (coupling check) | time_s, force_n, three rosette grids, [back axial] | tau12 = F/(2A), gamma12 = eps_x' - eps_y' (exact relations, section 6.5); OLS of tau12 vs gamma12 over eps_x' 0.05-0.25 % | conversion (tooling gap TG-7) -> `pair-timed-shear-series.py` -> `timed-shear-fit-package.py` (mode g12) -> `bind-timed-shear-to-calibration.py` | measured |
| **G23** | VN-G23 | upright, notches // Z | planar +/-45 shear gauge pairs on **both** vertical faces (normal +/-X), centred between the notch roots | shear force // 3 on the section normal to 2 | eps(+45), eps(-45) on each face | time_s, force_n, 4 grids, ambient | tau23 = F/(w_n t); gamma = eps(+45) - eps(-45), averaged over the two faces; OLS over gamma 0.15-0.55 % (D5379-style chord; verify against purchased standard) | conversion -> `pair-timed-shear-series.py` -> `timed-shear-fit-package.py` (mode g23) -> `bind-timed-shear-to-calibration.py` | measured |
| **G31** | VN-G31 | upright, notches // Z | as G23 on the faces with normal +/-Y | shear force // 3 on the section normal to 1 | as G23 | as G23 | as G23 (mode g31) | as G23 | measured |

Sign conventions, all recorded in the conversion document:

- strains are tensile-positive engineering strains;
- shear gauges are labelled so that eps(+45) - eps(-45) is positive under the applied
  shear sense;
- the shear stress sign follows the force sign;
- a negative fitted slope is refused by the fitter, so the shear-strain sign must agree
  with the stress sign.

### 6.2 Redundant and consistency measurements (not stored in the card)

| Quantity | Coupon | Used for |
|---|---|---|
| nu21 | T2-FLAT lateral grid (// 1) | reciprocity: nu12/E1 = nu21/E2 |
| nu13 | T1-EDGE (axial // 1, lateral // 3, vertical face) | reciprocity: nu31/E3 = nu13/E1; tetragonal check nu13 vs nu23 |
| nu32 | T3-Z-B (axial // 3, lateral // 2) | reciprocity: nu23/E2 = nu32/E3; check nu31 vs nu32 |
| E1-edge, E2-edge, E3-B | T1-EDGE, T2-EDGE, T3-Z-B | coupon/face-type consistency (narrow in-layer section, vertical-face gauges) |
| E(+45), E(-45), gamma_x'y'/(eps_x' - eps_y') | OA45P / OA45N | tetragonal check (section 6.5) |
| G12 by V-notch | VN-G12 | V-notch method bias on this material, which carries over to the G23/G31 uncertainty |

Their fit packages are prepared exactly like the claim fits and archived. They are cited
in the consistency report, which is retained in `reference_provenance_json`, never in
the material evidence draft.

### 6.3 Z-direction coupons (E3, nu31; checks nu32)

- They are printed upright, 100 mm tall, with grips at the bottom 25 mm and top 25 mm.
  The gauge region spans z = 25-75 mm, away from the first layers.
- **Several per plate.** Each pilot batch's Z plate carries 3-5 Z coupons, plus OA45-13
  where scheduled, plus `PACER-100` towers. The pacers make the per-layer time land
  inside the frozen layer-time band (F18) with no minimum-layer-time slowdown. Without
  them a 10 x 4.2 mm layer would take a few seconds, much hotter interlayer contact than
  the flat coupons and the production parts. Davies et al. 2021 showed that individually
  printed vertical specimens can differ from block-cut ones, so the printing method
  ("printed to shape, N per plate, layer time X s") is disclosed in `test_method`.
- **Stability.** T3-Z-A is thin (4.2 mm) along Y, the bed-motion axis. That is
  unavoidable, because nu31 needs a 10 mm face containing axis 1. Mitigations that leave
  the recipe unchanged:
  - place the Z coupons near the bed centre;
  - use a brim only in the bottom grip zone (F19);
  - keep the slicer travel order so that Z coupons are not hit;
  - run a printability check in the pilot.
  The fallback, if T3-Z-A cannot be printed reliably, is thin tie-ribs between
  neighbouring Z coupons inside the top and bottom grip zones only. Their stubs would be
  removed by hand outside the gauge region, as a declared deviation. Speed and
  acceleration are **never** changed for Z plates.
- The T3-Z-A front face (normal +Y) carries axial // 3 and lateral // 1, giving E3 and
  nu31. T3-Z-B (front normal -X) gives the nu32 check. E3(A) vs E3(B) tests whether the
  X/Y thin-direction placement matters.

### 6.4 Measured, inferred and unknown

All nine constants are planned as **measured**. Each is the arithmetic mean of
fit-eligible specimen fits, which is what `check-material-evidence-fits.py` compares
against.

Planned fallbacks. These are recorded as the stated basis, never relabelled as
measured:

- If the OA45 route fails the tetragonal check, **G12 is measured by VN-G12**.
- If a V-notch mode cannot be measured (for example interlayer cracking at the notch
  roots inside the window in more than half the coupons), that constant is recorded as
  **unknown**. The owner may instead choose **inferred**, with a written rationale
  (e.g. "G23 inferred equal to G31 under the tetragonal symmetry that section 7 checks
  passed"). It is never presented as measured.
- A Poisson ratio derived by reciprocity (e.g. nu31 from nu13 E3/E1) is **inferred**
  under the current contract (research gap G1). The plan measures nu31 directly so this
  is not needed.
- The reinforcement correction (section 8.4) does not change the basis. A corrected
  value is still a measurement, with a declared conversion.

### 6.5 G12 by 45-degree off-axis tension, and the check that must pass first

**Relations (exact).** Take uniaxial stress sigma along x', at 45 degrees to axis 1 in
the 1-2 plane. Then sigma11 = sigma22 = tau12 = sigma/2. Strain transformation gives
eps_x' - eps_y' = (eps11 - eps22) cos 2theta + gamma12 sin 2theta, which at theta = 45
degrees equals gamma12. Hence

  **G12 = tau12 / gamma12 = sigma / (2 (eps_x' - eps_y'))**, with sigma = F / A.

The relation itself contains no material assumption. Its validity rests on the stress in
the gauge area actually being **uniaxial** and on axes 1 and 2 being symmetry axes:

- The OA45 coupon has zero extension-shear coupling (S'16 = 0) only if S11 = S22, i.e.
  **E1 = E2**, for a material orthotropic in 1-2. Otherwise the grips induce shear and
  bending.
- In compliance terms, the measured quantity is 1/G_meas = 2(S'11 - S'12). The true
  1/G12 = S'11 + S'22 - 2 S'12. These are equal only if S'11 = S'22, i.e.
  **E(+45) = E(-45)**, which says axis 1 is a mirror axis.
- Averaging the compliances 1/G of equal numbers of +45 and -45 coupons recovers
  1/G12 exactly even when E(+45) != E(-45). The repo checker averages G arithmetically.
  With equal counts the difference is second order: about 0.04 % for a 4 % P/N spread.

**Tetragonal check (pre-registered).** OA45 coupons are the primary G12 route only if
**all three** conditions hold:

1. **E1 vs E2.** Use the T1-FLAT and T2-FLAT fits paired by plate (same batch, same G-code
   job). The 90 % confidence interval of the mean ratio E2/E1 lies within
   [0.97, 1.03] (two one-sided tests, alpha = 0.05).
2. **Mirror check.** The 90 % confidence interval of E(-45)/E(+45), from OA45N and OA45P
   fits paired by plate, lies within [0.97, 1.03].
3. **Coupling.** On every OA45 coupon, at the window midpoint,
   |gamma_x'y'| / |eps_x' - eps_y'| <= 0.05. Here gamma_x'y' = 2 eps_45 - eps_0 - eps_90
   from the rectangular rosette.

If (1) or (3) fails, **VN-G12 is the primary G12** and OA45 becomes a cross-check. If
only (2) fails, the 1-2 frame is not a mirror frame, so the nine-constant card in this
frame has a model-form error. Record a finding, keep G12 from equal-count P/N averaging,
mark the card "frame symmetry not confirmed", and escalate to the owner.

The 3 % and 0.05 margins are engineering choices, not standard values. Tooling gap TG-8
asks for an error model of G12 vs E1/E2 mismatch, to confirm them before the pilot ends.

The route decision is made on all fit-eligible T1/T2 and OA45 data at evidence time. A
provisional decision after the pilot only decides whether production VN-G12 coupons are
gauged and tested (they are printed either way).

The principle is that of ASTM D3518 (+/-45 laminate tension). D3518 itself applies to
laminates of unidirectional plies: **verify against purchased standard** before citing
it as more than the principle.

### 6.6 V-notch shear (G23, G31, and G12 fallback): specimens and fixture

**Specimens.** These are ASTM D5379-style double-V-notched beams: 76 x 20 x 4.2 mm, 90
degree notches 3.8 mm deep with a 1.3 mm root radius, all **verify against purchased
standard**. They are printed to shape (D-1).

- VN-G23 has its face in the 2-3 plane and long axis // 2. Its notch axis is // 3, so
  the notches are at the top and bottom of an upright 20 mm print.
- VN-G31 has its face in the 3-1 plane and long axis // 1. Its notch axis is // 3,
  likewise top and bottom.
- VN-G12 is printed flat with in-plane notches.

The upright layout keeps prints 20 mm tall (no slender prints). The bottom notch flanks
are 45-degree overhangs, which are printable. The shear section is vertical and crosses
every layer. Interlayer planes carry the complementary shear, so watch for interlayer
cracking at the notch roots (Cantrell 2017; Wang 2022).

**Shear stress.** tau = F / (w_n t). Here w_n is the measured distance between the notch
roots and t the measured thickness, both from a calibrated flatbed scan or a USB
microscope image with a scale artefact. A caliper cannot seat in a 90-degree notch with
a 1.3 mm radius. The image and its scale are archived.

**Shear strain.** gamma = eps(+45) - eps(-45) on each face, averaged over the front and
back faces (twist cancels in the average). Twist is reported as
|gamma_front - gamma_back| / mean. The twist limit is pre-registered at 10 %, a project
choice: **verify the D5379 twist criterion against purchased standard**.

**Window.** gamma 0.15-0.55 % (start 1500 microstrain, span 4000 microstrain), a chord
that research recalled from memory: **verify against purchased standard**. A secondary
window, gamma 0.07-0.35 %, matches the OA45 range for the VN-G12 vs OA45 comparison. It
is recorded as a sensitivity result and never cited.

**Fixture options.**

| Option | Indicative cost | Pros | Risks and mitigations |
|---|---|---|---|
| A. Buy a commercial D5379 (Iosipescu) fixture | about $2,500-6,000, quote needed (not found online) | Correct geometry, guided, known practice | Over the DIY budget. Guide friction still enters the load-cell force: run the fixture empty through the test stroke and require friction force < 0.5 % of the window-end load. |
| B. **DIY fixture built by a local machine shop** to the purchased D5379 drawing, in steel (or hard-anodized aluminium), with a precision guide shaft and linear bushing, wedge/clamp adjust and a centring gauge (**recommended within budget**) | about $300-1,000 for materials and shop time | Affordable | Misalignment causes twist; load points may be mispositioned; guide friction; clamping can crush the printed specimen. Mitigations: back-to-back gauges on every V-notch coupon (twist limit); empty-stroke friction check; machined **aluminium reference V-notch specimen** with gauges (handbook G of about 26 GPa as a gross check, better still lab-measured, see LAB-ANCHOR-REQUEST); VN-G12 vs OA45 G12 comparison; dimensional inspection report from the shop. |
| C. V-notched rail shear (ASTM D7078) | fixture by quote, larger specimens (about 76 x 56 mm) | Larger gauge section; less notch crushing | Costlier, larger prints, not needed unless notch crushing appears in the pilot. |
| Not acceptable: a 3D-printed fixture | n/a | n/a | It creeps, is compliant and wears, so load introduction is not controlled. Usable only as a fit mock-up. |

---

## 7. Consistency checks (run before the evidence draft is written)

The software team's consistency report (tooling gap TG-9) runs these checks. They use
fit-eligible specimens only and propagate uncertainty (section 11.4). A failed check
does not delete data. It is reported, and it changes the declared basis or envelope as
stated.

| Check | Pass criterion (pre-registered) | If it fails |
|---|---|---|
| Positive definiteness | All E_i, G_ij > 0; for all i != j, nu_ij^2 < E_i/E_j (with nu_ji = nu_ij E_j/E_i); 1 - nu12 nu21 - nu23 nu32 - nu31 nu13 - 2 nu21 nu32 nu13 > 0; the gendesign Cholesky check (ELASTIC_NOT_POSITIVE_DEFINITE_OR_ILL_CONDITIONED) passes | Card not admissible; investigate the measurements |
| Reciprocity, 3 pairs | \|nu12/E1 - nu21/E2\|, \|nu23/E2 - nu32/E3\|, \|nu31/E3 - nu13/E1\| each <= 2 x combined standard uncertainty | Flag the pair; report the stored value with an added uncertainty equal to the discrepancy |
| E1 ~ E2 symmetry | Section 6.5 (1). The check runs regardless of the G12 route. | Report the asymmetry; E1 and E2 stay separately measured |
| Tetragonal out-of-plane: nu13 vs nu23, nu31 vs nu32, G31 vs G23 | Each ratio within 1 +/- 2 x combined relative uncertainty | Report; this only rules out inferring one from the other |
| Flat vs edge vs Z-variant (E1-flat/E1-edge, E2-flat/E2-edge, E3-A/E3-B) | Within 1 +/- max(5 %, 2 x combined relative uncertainty) | Narrow-section or face-type effect: flag nu23 (edge-only) and nu31 (Z-only) as "size-effect unresolved" in the evidence draft text |
| V-notch method vs OA45 G12 | VN-G12/G12(OA45) within 1 +/- 10 % | Add the discrepancy as a method uncertainty on G23 and G31 |
| Bending (back-to-back gauges, pilot/anchor coupons) | Percent bending at window end <= 5 % (project choice; **verify against purchased standard** D3039 / ASTM E1012) | Rig alignment fix before production; the affected tests use the front/back average |
| Batch effect | One-way random-effects variance component reported for each constant | If between-batch variance dominates, add batches (section 11) |

---

## 8. Strain-gauge practice on printed PLA

### 8.1 Gauge selection

- **1000 ohm** foil gauges with **3 mm** grids and polyimide backing, open-faced (no
  encapsulation, which adds reinforcement) and with **pre-attached leads**. Soldering
  on tabs bonded to PLA would heat a substrate whose glass transition is about 55-60 C.
- **Planar** (not stacked) layouts only: a 0/90 tee rosette, or two single grids, for
  tension; a 0/45/90 rectangular rosette for off-axis; a +/-45 shear pair (two grids)
  for V-notch.
- On a 10 mm wide face, a tee's trimmed matrix must fit within about 8 mm. If no catalogue
  part fits, use two single grids: axial on the centreline, lateral on the centreline
  one grid-length away. The field is uniform over the free length.
- Record the gauge model, lot, resistance, gauge factor and tolerance, transverse
  sensitivity Kt, STC number, and grid length and width.

### 8.2 Excitation and self-heating

Plastics are poor heat sinks. Micro-Measurements TN-502, Table 1, gives an "unfilled
plastic" grid power density of 0.01-0.02 W/in^2 for high accuracy and 0.02-0.05 W/in^2
for moderate accuracy. For a 1000 ohm gauge with a grid of about 7.5 mm^2 at 0.015
W/in^2, P is about 0.17 mW. That gives about 0.42 V across the gauge, so a bridge
excitation of about 0.8-1.0 V (project calculation).

- **Planned excitation: 1.0 V** on all gauge bridges.
- The load cell may run at its rated excitation if the logger supports per-channel
  excitation.
- Bridge output is about 0.5 microvolt per microstrain, so the logger noise must be
  about 0.5 microvolt rms or better at 50 Hz (section 10.3).
- **Pilot self-heating test.** On a gauged witness coupon, step the excitation through
  0.5, 1.0 and 1.5 V and record zero shift and drift for 30 min at each. Keep 1.0 V only
  if the 1.0 V drift after 30 min is < 2 microstrain/min, and the zero shift from 0.5 to
  1.0 V settles within 30 min. Otherwise use 0.5 V.

### 8.3 Temperature compensation and drift

PLA's thermal expansion (of order 70e-6/K, a literature value) does not match any
standard STC, so 0.1 K produces several microstrain of apparent strain.

- **Half-bridge active/dummy.** Each active grid is wired with a matching **dummy
  grid** on an unloaded **witness coupon**. The witness has the same geometry and recipe,
  the same face type and the same grid orientation. It sits within 50 mm of the
  specimen inside a draft shield (a clear box around the test zone). This also avoids
  1000 ohm quarter-bridge completion resistors, which are often unavailable.
- If the logger cannot do half-bridge, use 3-wire quarter-bridge with precision
  completion, and add one witness monitor channel.
- **Warm-up.** Energize the gauges at least 30 min before testing.
- **Pre-test zero stability.** Hold a 60 s preload with drift < 2 microstrain/min on
  every grid, else wait or reject.
- Each test lasts under about 60 s, so drift contributes < 0.2 % of the 2000 microstrain
  window. Witness coupons are reusable and listed in the batch manifest (section 13.2).
  They are not specimens.

### 8.4 Reinforcement: mitigation, quantification, correction

Pozorski & Andrzejewski 2025 measured printed PLA simultaneously with strain gauges and
an extensometer and found E = 4.2 GPa from gauges vs 3.5 GPa from the extensometer: about
20 % stiffer, so the gauges read lower strain. Mitigations used here:

- 4.2 mm thickness;
- 3 mm grids, which span several lines;
- low excitation;
- no encapsulation;
- a thin cyanoacrylate glue line.

Reinforcement depends on the **face type** and on the **grid direction relative to the
surface ridges**, so it is quantified per configuration. The lab anchor set measures
each one with the owner's gauges and the lab's extensometer at the same time
(LAB-ANCHOR-REQUEST.md):

| Config | Face and grid direction | Used by | Anchored by |
|---|---|---|---|
| C1 | Top surface; grid at 45 deg to top-layer lines | T1/T2-FLAT axial and lateral; OA rosette 45-deg grid; VAL-BEAM top bending gauge | ANC-T1 (axial and transverse extensometers) |
| C2 | Vertical zero-wall face; grid **across** layer lines (// 3) | T3-Z axial; T1/T2-EDGE lateral | ANC-T3 axial extensometer |
| C3 | Vertical zero-wall face; grid **along** layer lines | T3-Z lateral; T1/T2-EDGE axial | ANC-T3 transverse extensometer |
| C4a/C4b | Top surface; grid along / across top-layer lines | OA45P/N 0 and 90 deg grids; VN-G12 +/-45 grids | ANC-OA45 (axial and transverse) |
| C5 | Vertical face; grid at 45 deg to layer lines | VN-G23/G31 shear pairs; VAL-BEAM side shear pairs | Not directly anchored. Transfer estimate = mean of C2 and C3, with added uncertainty of half their difference. The optional ANC-VN31 (lab DIC on the back face) tests it. |
| C6 | Bed surface (first layer) | VAL-BEAM bottom gauge (information only) | Not anchored; never used for a stored constant |

**Ratio.** For each anchor coupon, k = slope of gauge strain vs extensometer strain over
the fit window, taking the gauge strain as the front/back average where both exist. Per
configuration, k_bar = the mean over the anchor coupons, and
u(k) = sd/sqrt(n) combined with the extensometer calibration uncertainty.

**Decision rule (pre-registered).**

- If |k_bar - 1| <= 2 u(k): **no correction**. Carry |k_bar - 1| + u(k) as a relative
  strain-uncertainty component for that configuration.
- Otherwise: **correct**, with strain_corrected = strain_gauge / k_bar for that
  configuration. Then E_true = k E_gauge, and nu_true = (k_axial / k_lateral) nu_gauge.

The correction is applied in the declared conversion step that writes the time-stamped
strain CSVs, *before* pairing. So the fitted and checked means are the corrected values,
and the conversion document cites the anchor dataset's SHA-256, k_bar and u(k). Raw
gauge strain stays in the native file. **Tooling gap TG-3** asks for structured fields
for this.

V-notch shear: gamma = eps(+45) - eps(-45). Under a scalar in-plane reinforcement per
face, gamma_true = gamma_gauge / k_C5. The uncertainty of k_C5 enters G23, G31 and (if
used) VN-G12.

### 8.5 Installation on printed surfaces

The steps follow the gauge maker's instructions for plastics and ASTM E1237 practice:
**verify against purchased standard**.

1. Measure the dimensions **before** any surface preparation.
2. Mark the site with a printed alignment jig. The jig is a separate printed tool that
   slides over the coupon to locate the grid centre and angle. Do not scribe the coupon.
3. Degrease with isopropyl alcohol. Avoid solvents that attack PLA.
4. Lightly abrade **only the gauge footprint** by hand with 400-grit, just enough to knock
   down line-end peaks (on vertical zero-wall faces) or top-layer ridge crests. Removal
   must stay < 0.05 mm; check the thickness at the site before and after. This is
   surface preparation, not machining. It is recorded per site.
5. Re-clean. Bond with a strain-gauge cyanoacrylate adhesive using a thin glue line and
   thumb pressure per the adhesive instructions. Cure at least 24 h at room temperature.
6. Check each site under raking light with a photo (scale and specimen ID visible).
   Reject a site with voids or bridging under the grid: the translucent backing shows
   them. Measure the grid angle relative to x_s from the photo; target <= 1 degree.
7. Check resistance; tape and strain-relieve the leads onto the grip zone, never across
   the gauge region.
8. Record a per-site installation record: gauge lot and serial, operator, UTC time,
   photo hashes and the measured angle.

### 8.6 Corrections applied in the declared conversion

All are applied in the declared conversion, with parameters recorded:

- gauge factor (lot value);
- transverse-sensitivity correction for rosettes (Micro-Measurements TN-509 formulas:
  **verify against the maker's document**);
- quarter-bridge nonlinearity if quarter-bridge is used;
- lead-wire desensitization, removed by **shunt calibration at the gauge end** for
  every channel in every session;
- the reinforcement factor (section 8.4).

---

## 9. Validation coupons (held out) and acceptance

**Held-out rule.** Validation coupons are designated in the specimen plan before any
printing. They are never used in fitting, window choice or threshold selection.

They are printed in batches F4-F6 and tested inside the same age window. Their native
files are hashed into the session log **at capture**. Their *analysis* is opened only
after:

1. the material card (nine values plus uncertainties) is frozen; and
2. the predictions for every validation coupon are written, hashed and committed with a
   timestamp.

The commit record is the evidence that predictions came first. One operator cannot be
blinded perfectly, so this sealed-analysis procedure is declared, not claimed as
blinding.

| Coupon | Predicted quantity (from the frozen card) | Acceptance (pre-registered; project thresholds, not standard values) |
|---|---|---|
| OA30-12, OA60-12 (3 each) | 1/E(theta) = cos^4/E1 + (1/G12 - 2 nu12/E1) sin^2 cos^2 + sin^4/E2; nu_xy(theta); coupling gamma_xy/eps_x from the transformed compliance | Mean E(theta) within max(2 u_c, 7 %) of prediction; nu_xy within 0.05 absolute; coupling within 0.05 absolute (informative) |
| OA45-13 (3) | 1/E(45 deg in 1-3) = 1/4 (1/E1 + 1/E3 + 1/G31 - 2 nu13/E1), with nu13 = nu31 E1/E3 (reciprocity of the card) | Within max(2 u_c, 10 %) |
| VAL-BEAM (3): 4-point bending, support span 120 mm, load span 40 mm, loaded so the **top printed face** is in tension (gauge config C1), up to 0.30 % surface strain or 400 N | Midspan surface strain per unit force; side-face engineering shear strain per unit force at the shear-zone centres (u = 30 and 110 mm, mid-depth). Predicted by (a) Timoshenko beam theory and (b) the gendesign FE pipeline on the VAL-BEAM geometry with the frozen card (strain averaged over the grid area) | Bending strain within max(2 u_c, 7 %); shear strain within max(2 u_c, 15 %) |

Here u_c is the combined standard uncertainty of (prediction - measurement): card
uncertainty propagated by Monte Carlo (tooling gap TG-10), plus measurement uncertainty.

If any validation fails, the card is not "validated" for S2-10. The failure is
reported, with a root-cause note, and the card's envelope is narrowed or the method
revisited. Data are never removed.

The compression-side beam gauge (C6, bed face) is reported for information only. A
tension/compression asymmetry is a known effect in printed parts.

---

## 10. DIY rig: requirements and verification

### 10.1 Frame, load train and fixtures

- **Frame.** A screw-driven frame: stepper or servo, ball screw, linear rails, and
  aluminium-extrusion or steel columns.
  - Structural capacity >= 2 kN (at least twice the load cell's capacity).
  - Stroke >= 150 mm; clear daylight >= 450 mm (180 mm off-axis coupons plus grips,
    couplings and load cell).
  - Crosshead speed 0.05-10 mm/min, with speed stability +/- 5 %, verified with a dial
    indicator and a timer.
  - Limit switches, e-stop, and a software force limit of 700 N.
  - Tension and compression capable (V-notch fixture and 4-point bending).
  - Frame stiffness does not enter the strain measurement.
  - Never use crosshead or stepper position as strain. It may be logged as a diagnostic.
- **Load cell.** 1 kN class, tension/compression (S-type or pancake), with a
  manufacturer data sheet and serial number. An OIML R60 C3-class or better cell is
  preferred: **verify the class definitions against the purchased OIML R60**.
  - It is sized for the 60-370 N modulus windows. The largest window end is about 441 N
    when gauge reinforcement makes the gauge read low, and the stop cap is 700 N
    (70 % of capacity).
  - Overload protection: the software limit plus a mechanical stop.
- **Load train.** Self-aligning couplings at both ends: rod-end or clevis pairs with
  perpendicular pin axes, or universal joints. **Bolted side-clamp grips** with serrated
  or knurled faces, at least 15 mm wide and 25 mm long. Use a fixed clamp torque
  (torque wrench) and emery-cloth interleaf if slip appears. A centring jig puts the
  coupon axis on the load line.
- **Fixtures.** The V-notch fixture (section 6.6). A 4-point bending fixture with 6-10 mm
  rollers at the 120/40 mm spans. Compression platens.
- **Dead-weight provision.** The load train must let a mass hanger hang from the load cell
  in its installed orientation (section 10.2).

### 10.2 Load-cell verification with certified masses

- **Masses.** Certified masses (OIML class M1 or better, with a calibration certificate
  naming the conventional mass and uncertainty) giving **6 points: 5, 10, 20, 30, 40 and
  50 kg**, i.e. about 49, 98, 196, 294, 392 and 490 N.
  - The hanger mass is determined on a calibrated balance.
  - Force = m_conventional x g_local x (1 - rho_air/8000 kg m^-3). The buoyancy term is
    about 0.015 %, recorded but nearly negligible.
- **Local g.** Use a national gravity model or calculator (e.g. a geodetic-agency surface
  gravity prediction for the lab's latitude, longitude and height), or the normal-gravity
  formula with a height correction. Record the method, the inputs and an uncertainty
  (typically < 0.01 %).
- **Procedure.** Three ascending and descending series, with zero return recorded, all
  with the actual logger, cables, excitation and installed orientation. Each verification
  run is a native logger file, hashed.
- **Acceptance (pre-registered).**
  - Indicated force within **+/-0.5 %** of applied force at every point, as a project
    target. A class-1 machine under ISO 7500-1 allows about +/-1 %: **verify against
    purchased standard**.
  - Repeatability <= 0.5 %; zero return <= 0.1 N.
  - The result gives the scaling (N per mV/V) used for all tests and the force
    uncertainty `force_uncertainty_n` (k = 2).
- **Frequency.**
  - Full verification before the pilot, before production, after any change to the
    load-train or logger configuration, and at least monthly.
  - A daily **two-point check** (10 kg and 30 kg) before each test session. If it fails
    by more than 0.5 %, stop and re-verify.
- **Compression direction** (V-notch, bending): either an accredited calibration of the
  cell in compression (optional, BOM) or masses stacked on a platen at 3 or more points
  up to 30 kg.
- **Optional accredited calibration** of the load cell in mV/V (ISO 376 / ASTM E74
  practice: **verify against purchased standard**). It strengthens traceability, but
  does not replace the in-situ dead-weight check of the whole chain.

### 10.3 Logger (one logger, one clock)

- **One** data logger reads the load-cell bridge **and** all gauge bridges on **one**
  sample clock. That makes the force and strain series share exactly equal timestamps,
  as `pair-timed-*` requires, by construction.
- Requirements:
  - at least 8 bridge-capable channels;
  - 24-bit resolution;
  - simultaneous or scan-synchronous sampling at 50 Hz or more, with anti-alias
    filtering;
  - programmable or external excitation of 0.5-1.5 V for gauges;
  - half-bridge internal completion (or quarter-bridge completion for 1000 ohm);
  - remote sense or 3-wire connection;
  - shunt calibration;
  - a measured noise floor of about 0.5 microvolt rms or better at 1 V excitation.
  - If the ambient T/RH sensor cannot be read on the same logger, a separate logger is
    acceptable, because ambient data need no tight synchronization.
- **Native file per test**, one per specimen, never appended across specimens. It holds:
  - the absolute UTC start time;
  - the sampling rate;
  - per-channel name, units, scaling, excitation, gauge factor and bridge configuration;
  - the shunt-calibration values;
  - the logger serial number and firmware.
  Where the native format cannot carry an item, the operator writes a sidecar test
  record at test time (section 12), and the gap is noted.
- **Clock evidence.** The logger host is NTP-synced. Save `chronyc tracking` (or the
  equivalent) output at session start and end. The `--same-clock-evidence` string names
  the logger serial number, the session configuration hash and the clock-record file
  hash (at most 1024 bytes).
- A DIY ADC logger (BOM option L2) is allowed only with:
  - firmware source and hash archived;
  - per-scan timestamps;
  - a documented intra-scan skew below 2 ms (0.3 microstrain at 1 %/min);
  - verification against a bridge simulator or precision-resistor substitution at 5
    or more points per channel range.

### 10.4 Rig acceptance before any pilot test

1. Load-cell verification passed (section 10.2).
2. Logger noise floor measured: 10 min record with dummy bridges.
3. Self-heating test passed (section 8.2).
4. Empty-stroke friction of the V-notch fixture is < 0.5 % of the window-end load.
5. **Metal reference coupons.** Machined aluminium tension bar (100 x 10 x 3 mm) and V-notch
   specimen, gauged identically and tested to about 400-700 microstrain:
   - measured E and G within +/-3 % of the lab-measured values (LAB-ANCHOR-REQUEST,
     optional item);
   - otherwise within +/-5 % of handbook values, as a gross check only.
6. Alignment. On 3 gauged scrap PLA coupons (back-to-back gauges), bending at 0.25 % is
   <= 5 % (section 7).
7. Practice gauge installations on all three face types (top, bed, vertical zero-wall)
   pass inspection.

---

## 11. Replicates, batches and sizing

### 11.1 Pilot

There are **5 coupons per mode** for each of T1-FLAT, T2-FLAT, T1-EDGE, T2-EDGE,
T3-Z-A, T3-Z-B, VN-G12, VN-G23 and VN-G31. OA45 has 6 (3 P + 3 N). The pilot spans
**three independent print batches P1, P2 and P3**:

- printed on different days, at least 48 h apart;
- each batch has a fresh drying cycle and bed preparation;
- each batch uses its own G-code, sliced from the frozen project with that batch's
  randomized layout;
- ideally a different spool of the same lot per batch.

Counts per batch are 2/2/1 in rotation, and paired modes share counts. T1/T2-FLAT,
T1/T2-EDGE, T3-Z-A/B, VN-G23/G31, and one P and one N OA45 per batch sit on the same
plate, so the symmetry checks are paired within a print job. The anchor coupons are
printed in P1-P3 (specimen-plan.csv).

### 11.2 Sizing from the pilot (variance only)

The targets are 95 % confidence half-widths on the mean of **<= 5 %** for E1, E2, E3,
G12, G23 and G31, and **<= 0.03 absolute** for nu12, nu23 and nu31 (owner may change
these before P1).

- **Rule.** n is the smallest value with t(0.975, n-1) x CV / sqrt(n) <= target.
  Indicative values: CV 3 % gives n = 4; CV 5 % gives n = 7; CV 8 % gives n = 13; CV 10 %
  gives n = 18. Published FDM modulus CoV is about 3.4-7.7 % (Cantrell 2017), which
  points to roughly 5-13 per constant.
- **Batch variance.** Estimate the within-batch and between-batch variance components
  with a one-way random-effects model.
  - If the between-batch component is not distinguishable from zero, size on the pooled
    CV.
  - If it dominates, add **batches**, not coupons per batch, so that the
    batch-mean-based interval meets the target with b >= 3 batches.
- **Cap.** If any mode needs n > 15, escalate to the owner before printing production.
  The options are a wider target or more batches.
- **Internal-pilot rule (pre-registered).** Pilot coupons count toward the final n
  **only if** the recipe, G-code generation rules, test procedure, windows and exclusion
  rules are unchanged after the pilot. Sizing uses only the pilot **variances**, never
  the means. If anything changes, pilot data are excluded from the claims and kept as
  method-development records.
- **Production.** Batches F4, F5 and F6 (more if sizing requires) carry the additional
  fit coupons (placeholders in the CSV assume n_total = 10) and all validation coupons.

### 11.3 Randomization

- Plate slots: `make_specimen_plan.py --seed N` produces a seeded permutation per plate.
  At layout freeze, re-run with a **new** seed drawn by the owner, and record the seed in
  the batch manifest.
- Test order within a session: a seeded shuffle across modes and batches. Record the seed.
- If a plate is too crowded, split it into a/b jobs within the same batch day. It
  remains one batch.

### 11.4 Uncertainty budget (per constant; GUM-style)

Combine the following:

- force: the load-cell verification result;
- area: micrometer/caliper or scan uncertainty plus the edge-scallop definition
  uncertainty. Record the mass-based effective area A_m = m / (rho L) as a cross-check,
  with rho from a witness-coupon Archimedes measurement;
- gauge factor and Kt tolerances;
- grid angle;
- reinforcement factor k;
- regression standard error;
- specimen-to-specimen scatter and batch scatter;
- for G23/G31, the V-notch method term (section 7).

The repo's fit standard error excludes most of these terms, so the budget is reported
alongside the evidence draft.

---

## 12. Test procedure (step by step)

Planned targets, all logged:

- test environment 23 +/- 2 C and 50 +/- 10 % RH. These follow ASTM D618 standard
  laboratory atmosphere tolerances as recalled: **verify against purchased standard**;
- strain rate 1 %/min (1.7e-4 s^-1), informed by ISO 527-1's 1 mm/min modulus speed
  from a secondary source: **verify against purchased standard**;
- sampling at 50 Hz.

**Specimen lifecycle**

1. **Print** (batch manifest, section 13.2). Leave the coupon on the bed until it is
   below 30 C. Before removal, write the specimen ID and +x_s/+y_s arrows with a fine
   permanent marker on the **grip zone**, then photograph the plate.
2. **Day 0-1: dimensions and mass** (before any surface preparation).
   - Width and thickness at 3 stations in the gauge region (centre and +/-15 mm): width by
     caliper, thickness by micrometer.
   - Length; mass on a 0.001 g balance.
   - V-notch section w_n and thickness from a scan with a scale artefact.
   - Instrument IDs recorded.
3. **Day 1-3: gauge installation** (section 8.5).
4. **Conditioning.** At least **40 h at 23 C / 50 % RH** before testing: ASTM D618
   Procedure A for thickness <= 7 mm, from an excerpt of an older edition; **verify
   against purchased standard**.
   - Use a sealed box over saturated magnesium nitrate solution, which gives about 53 %
     RH at 23-25 C per Greenspan / ASTM E104: **verify against purchased standard**. The
     box sits in a room held at 23 +/- 2 C.
   - Log the box's T/RH at 0.1 Hz or faster.
   - The ISO 291 alternative (reportedly 88 h) is not adopted unless the purchased text
     requires it for the method used.
5. **Day 7 +/- 1 after print end: test.** Test within 1 h of removal from conditioning.
   Age outside the window is an exclusion (section 14).

**Session start (each test day)**

6. Switch on the logger and gauge excitation at least 30 min ahead, with witness coupons
   connected. Save the clock record (`chronyc tracking`) and the ambient reading.
7. Run shunt calibration on every channel and save it as a native file.
8. Run the daily two-point dead-weight check (section 10.2). Stop if it fails.

**Tension test (T-*, OA*)**

9. Inspect and photograph the coupon. Check the gauge bond and the witness pairing.
10. Fit the coupon in the upper grip with the centring jig and torque to the frozen value.
    Connect the gauges.
11. **Start the native recording** (file name `<specimen_id>__<session>__<UTC start,
    basic ISO>`). Balance or zero with the coupon hanging free. Record 30 s.
12. Clamp the lower grip to torque and record the clamping-induced strain. Apply a
    **10 N preload** and hold 60 s. Zero-stability criterion: drift < 2 microstrain/min
    on every grid (section 8.3).
13. Load at the crosshead speed calibrated in the pilot to give an axial gauge strain
    rate of **1 %/min +/- 25 %**. **Stop** at the first of:
    - axial gauge strain **0.35 %**;
    - force **700 N**;
    - any discontinuity (force drop > 2 %, gauge jump).
    Unload at the same rate to 10 N and record 60 s more. Stop the recording.
14. Immediately compute the native file's SHA-256 and append it to the **append-only
    session log** (CSV or JSONL: specimen ID, file name, hash, UTC start, operator). Write
    the sidecar test record with:
    - rig configuration ID, grip torque and crosshead speed;
    - gauge IDs, excitation, gauge factor, Kt and bridge configuration;
    - witness IDs, ambient T/RH and observations.
15. Inspect again and photograph. Store the coupon, labelled. Coupons are retained and
    never discarded.

**V-notch test (VN-*).** Steps 9-15 apply, with these changes:

- seat the coupon in the fixture with the notch centring gauge;
- load in compression through the fixture;
- stop at the first of **engineering shear strain 0.65 %** (front/back average), 700 N,
  or a discontinuity;
- check twist live: if the front/back difference exceeds 10 % before the window end,
  complete the test but flag it.

**Bending test (VAL-BEAM).** Use the 4-point fixture with the top printed face in
tension (rollers on the bed face). Stop at 0.30 % surface strain or 400 N.

**Repeat loading.** Elastic tests are non-destructive, but **exactly one primary
loading per specimen** may be cited: the first valid loading. Re-tests (for example,
anchor coupons on the owner's rig before and after the lab) are recorded as supplementary
files, never cited. Rest at least 24 h between loadings of the same coupon. The repo
checker counts fit references, not distinct specimens (tooling gap TG-6), so a reviewer
confirms one fit per specimen per constant.

**Anchor coupons.** Test each on the owner's rig before shipping (supplementary), ship
them insulated with a temperature indicator (PLA softens far below summer vehicle
temperatures), have them tested at the lab (LAB-ANCHOR-REQUEST.md), then re-test them on
the owner's rig after return.

---

## 13. Provenance, batch manifest and file handling

### 13.1 Lessons from the public-reference failures and how this plan prevents each

| Failure seen in public references (repo research L1-L5) | Prevention in this plan |
|---|---|
| No link from a specimen to its executed batch or toolpath; one G-code mixing processes (ABS) | One G-code per plate per batch, only one recipe. Slicer object name = specimen ID, with label-objects comments. The specimen-to-slot map and G-code hash are in the batch manifest. The hash is taken on the SD-card file after printing. |
| Assertions instead of execution records (nozzle note) | The printer host's job and serial log (F21) and `M115`/`M503` dumps for every batch |
| No thermal history per coupon; a later unrelated cooling log (ABS) | The batch's own printer temperature log, ambient logger at the printer, cool-down to < 30 C logged, storage and conditioning-box logs, all on UTC clocks and keyed by batch ID |
| No acquisition clock; images converted from the acquisition format (ABS) | One logger, one clock, native files with an absolute UTC start, clock record per session. No conversion of originals; conversions are separate files. |
| One shared workbook for six specimens (ABS); cached mean area | One native file per specimen per test, never shared. Area measured per specimen at stated stations. `--require-unique-primary-measurements` used. |
| Only one orientation tested (ABS) | All axes and all three shear planes (section 6) |
| Force-only tails; archive hash never checked | All rows kept; nothing trimmed in originals. Whole-archive hash recorded at capture and re-checked at intake. |
| Slice-file labels not matching folders; conflicting parameter files (ULTEM) | Single effective profile hash (F3). The G-code audit checks the layup per layer. Folder name = specimen ID = slicer object name. |
| Representative files instead of all replicates; no timestamps on shear pairs (ULTEM) | Every specimen's native file retained, including failed and excluded ones, with timestamps on every channel |
| Time interval 100x off the stated rate (Onyx) | Sampling rate in the native header and sidecar; intake checks the median time step against the stated rate |
| Orientation groups printed with different recipes (Onyx) | One frozen recipe for all orientations (section 3); only placement varies |
| Crosshead-only strain (Onyx, MT-02) | Gauges only; crosshead logged as a diagnostic, never fitted |
| Gauge length and area implied by column ratios (Huang-Zhang) | Explicit measured area, grid geometry and gauge position in each record |

### 13.2 Batch manifest (one JSON per batch; hashed into `reference_provenance_json`)

Fields:

- `batch_id` and `recipe_frozen_sha256`;
- `effective_profile_sha256`, `slicer_version`, `firmware_m115_sha256` and
  `m503_sha256`;
- `filament_lot`, `spool_ids` and `drying_record_sha256`;
- `layout_seed`;
- `plates[]`, each with:
  - `plate_id`, `gcode_filename` and `gcode_sha256` (slicer output and SD file, equal);
  - `project_sha256` and `layout_screenshot_sha256`;
  - `gcode_audit_report_sha256`;
  - `print_start_utc` and `print_end_utc`;
  - `host_job_log_sha256` and `printer_temp_log_sha256`;
  - `ambient_log_sha256` and `bed_mesh_sha256`;
  - `specimens[]` with `specimen_id`, `gcode_object_name`, `slot`, `xy_mm` and `rotation_deg`;
  - `witness_and_pacer_parts[]`;
- `cooldown_and_removal_utc`, `operator`, `deviations[]` and `reviewer`.

### 13.3 G-code audit (per plate; tooling gap TG-5)

Parse the executed G-code and report, per specimen object and per layer:

- extrusion move angles. The histogram must show only +45 and -45 degrees, +/-1 degree,
  alternating every layer, apart from short connector moves at boundaries. Record which
  sign layer 1 has;
- **no perimeter or wall moves** inside any coupon. Use the slicer's feature-type
  comments, or detect closed loops;
- per-layer time inside the band (F18), with no slowdown;
- feedrate equal to the frozen infill speed;
- the layer count of flat coupons (odd), and the first-layer height;
- temperatures as frozen.

The report is hashed into the batch manifest. Any failure blocks the batch from the
dataset; the coupons are kept and labelled "audit-failed".

### 13.4 Directory layout (outside the repository; originals read-only)

```
pla-ender3s1-data/
  00-prereg/            pre-registration record(s) + hashes (section 14)
  01-recipe/            recipe-frozen.json, slicer project(s), effective profile, M115/M503, freeze sign-off
  02-batches/<batch>/   batch-manifest.json, G-code (as executed), audit reports, host/printer logs, ambient logs, photos
  03-specimens/<id>/    dimension sheet, scans, gauge-installation records, photos
  04-conditioning/      box T/RH logs
  05-rig/               load-cell verification (native files), mass certificates, local-g record, shunt cals, noise floor, metal reference
  06-tests/<session>/   native logger files (one per specimen test), sidecar test records, append-only session log, clock records
  07-anchor-lab/        lab native files, certificates, lab report, shipping temperature record
  08-conversions/<id>/  per-channel time_s CSVs, conversion.json (all parameters and source hashes)
  09-intake/            metadata CSV (measured rows), streams.json, provenance.json, pairings, fit packages, intake package, export, bindings
  10-analysis/          consistency report, sizing report, predictions (hashed before validation analysis), evidence draft
  MANIFEST.sha256       append-only: every file's SHA-256 at capture time
```

Originals are made read-only (`chmod a-w`) at capture. Back them up to two media.
There are no shared workbooks, and no file is ever edited in place.

---

## 14. Pre-registration (complete, sign and hash BEFORE the first pilot test)

Copy this section to `00-prereg/prereg-<date>.md`, fill in the blanks, have it signed by
the owner and the independent reviewer, then record its SHA-256 and commit it. Amendments
are dated, appended, and allowed only before the affected data are inspected.

| Item | Pre-registered value |
|---|---|
| Fit window, tension (E, nu) | Axial strain of the *fitted* (post-correction) series in [0.0005, 0.0025]. sample_start = first loading-branch sample >= 0.0005; sample_end = 1 + last sample <= 0.0025 before peak (ISO 527-1 range; verify against purchased standard) |
| Fit window, OA45 -> G12 | Selected on eps_x' in [0.0005, 0.0025]; the fit runs on tau12 vs gamma12 over those samples |
| Fit window, V-notch | Engineering shear strain (front/back mean, corrected) in [0.0015, 0.0055] (verify against purchased D5379) |
| Strain rate | 1 %/min target; accepted 0.5-1.5 %/min measured in the window, otherwise excluded |
| Stop criteria | Tension 0.35 % or 700 N; V-notch 0.65 % or 700 N; beam 0.30 % or 400 N |
| Exclusions (the specimen is kept and recorded as excluded, with reason) | Audit-failed batch; age outside 7 +/- 1 days; conditioning log gap > 1 h or out of band; gauge void or debond; witness or zero-stability drift above limit; a slip or discontinuity inside the window; crack inside the window; measured rate out of range; window samples < 100; bending > 5 % on a coupon with back-to-back gauges (use the front/back mean if both exist, exclude if only one); twist > 10 % (V-notch); dimension outside nominal +/- 0.2 mm; visible print defect in the gauge region. **No exclusion on the value of a result.** Statistical outliers are only flagged. |
| Replicates and sizing | Section 11, with the targets stated there; internal-pilot rule |
| Replication screens for the checker | `--require-declared-directions --minimum-specimens <final n> --minimum-print-batches 3 --require-unique-primary-measurements` |
| G12 route | Section 6.5 rule |
| Reinforcement | Section 8.4 rule |
| Consistency checks | Section 7 table |
| Held-out parts | All `purpose = validation` rows in specimen-plan.csv (IDs listed), sealed-analysis procedure in section 9, acceptance in section 9 |
| Area definition | Mean of 3 caliper (width) x micrometer (thickness) stations in the gauge region; V-notch: scanned w_n x micrometer thickness |
| Primary loading | The first valid loading per specimen; re-tests supplementary |
| Reviewer | Name and ID, independent of the operator (fills `review_id`) |

---

## 15. Intake flow: each file to the exact command

Placeholders: `$G` is the built `gendesign` CLI; `$D` is `pla-ender3s1-data`; `$S` is a
specimen ID. Run the commands from the repository root.

| Step | Input file(s) | Command / tool | Output |
|---|---|---|---|
| 1 | Native logger file `$D/06-tests/<session>/$S__....<ext>` | *Converter, tooling gap TG-1.* Declared conversion: scaling, GF, Kt, reinforcement, front/back averaging; for OA45, tau12 = F/(2A) and gamma12 = eps_x' - eps_y'; for V-notch, tau = F/(w_n t) and gamma = eps(+45) - eps(-45) | `$D/08-conversions/$S/force.csv` (`time_s,force_n`), `axial-strain.csv` (`time_s,axial_strain`), `lateral-strain.csv` (`time_s,lateral_strain`), or for shear `stress.csv` (`time_s,shear_stress_pa`) and `strain.csv` (`time_s,engineering_shear_strain`), plus `conversion.json` |
| 2 | Tension CSVs from step 1 | `python3 scripts/pair-timed-tensile-series.py --force force.csv --axial-strain axial-strain.csv --lateral-strain lateral-strain.csv --same-clock-evidence "<logger S/N; session config sha256; clock record sha256>" --output $D/09-intake/pairings/$S` | `paired.csv` + manifest |
| 2s | Shear CSVs from step 1 (V-notch and OA45) | `python3 scripts/pair-timed-shear-series.py --stress stress.csv --strain strain.csv --same-clock-evidence "<...>" --output $D/09-intake/pairings/$S` | `paired.csv` + manifest |
| 3 | Paired CSV + pre-registered window rule | *Window selector, tooling gap TG-2* writes the mapping JSON. Tension keys: `specimen_id`, `delimiter`, `force_column: force_n`, `force_to_n: 1`, `axial_strain_column: axial_strain`, `axial_strain_to_fraction: 1`, `transverse_strain_column: lateral_strain`, `transverse_strain_to_fraction: 1`, `cross_section_m2`, `sample_start`, `sample_end`, `normalization_notes`. Shear keys: `specimen_id`, `mode` (g12/g23/g31), `delimiter`, `shear_strain_column: engineering_shear_strain`, `shear_strain_to_fraction: 1`, `shear_stress_column: shear_stress_pa`, `shear_stress_to_pa: 1`, `sample_start`, `sample_end`, `normalization_notes` | `$D/09-intake/mappings/$S.json` |
| 4 | Pairing + mapping | `python3 scripts/timed-tensile-fit-package.py prepare --pairing .../pairings/$S --mapping .../mappings/$S.json --cli $G --output .../fits/$S` then `... verify --package .../fits/$S --cli $G`. Shear: `scripts/timed-shear-fit-package.py` with the same arguments. | Fit package (pairing + fit replay) |
| 5 | Process | `$G calibration-process <captured revision export> $D/09-intake/process.json` (the revision carrying the frozen recipe, F23) | `process.json` |
| 6 | Metadata | Build `measured-rows.csv` from `calibration/starter/specimen-metadata-template.csv` columns. Use only `test_status = measured` rows, with `raw_file_relative_path` = the **paired CSV** (a converted primary measurement), its SHA-256, the SI dimensions, `age_seconds`, `test_temperature_k`, `relative_humidity_fraction`, `strain_rate_per_s` (measured) and the nine `specimen_to_material_ij` copied from specimen-plan.csv. Keep the full CSV with excluded and failed rows separately (gap TG-4). | `measured-rows.csv`, `all-rows.csv` |
| 7 | Streams | `streams.json`: for each specimen, the source CSVs under channels `tensile_force`, `tensile_axial_strain`, `tensile_lateral_strain` (or `shear_stress`, `engineering_shear_strain`), with origin `converted_measurement_file` and `original_sha256` = the native file hash. Add the native file itself as channel `native_logger_file` with origin `original_instrument_file`. | `streams.json` |
| 8 | Provenance | `provenance.json` (2 MiB maximum): hashes of the frozen recipe, batch manifests, G-code audits, conditioning logs, rig verification, mass certificates, local-g record, anchor dataset and k factors, clock records, session logs, the consistency report and the pre-registration | `provenance.json` |
| 9 | All of the above | `python3 scripts/prepare-calibration-intake.py --metadata measured-rows.csv --raw-root $D/09-intake/raw --process process.json --origin converted_measurement_file --source-title "PLA Ender-3 S1 S2-10 coupons, batches P1-P3, F4-F6" --provenance-json provenance.json --streams-json streams.json --output $D/09-intake/package` | Intake package (dataset v3) |
| 10 | Package | `$G calibration-check .../package/dataset.json .../package/raw`; `$G calibration-register SOCKET PROJECT_ID REVISION_ID .../dataset.json .../raw`; `$G calibration-export SOCKET PROJECT_ID DATASET_ID $D/09-intake/export`; `$G inspect-calibration-export $D/09-intake/export` | Registered dataset and verified export |
| 11 | Per specimen | `python3 scripts/bind-timed-tensile-to-calibration.py --calibration-export .../export --timed-package .../fits/$S --cli $G --specimen-id <UUID from label mapping> --output .../bindings/$S.json`, then the same with `--verify .../bindings/$S.json`. Shear: `scripts/bind-timed-shear-to-calibration.py`. | Binding receipts |
| 12 | Claims | The material evidence draft has 9 claims (docs/research/material-evidence-draft.md). Each claim's basis is `measured` with fits = fit-eligible specimens. The index JSON has `{fit_sha256, package, binding, package_kind: timed_tensile or timed_shear, axial_direction_specimen and lateral_direction_specimen, or shear_direction_specimen and shear_normal_specimen}`, with vectors from specimen-plan.csv. | `draft.json`, `index.json` |
| 13 | Check | `python3 scripts/check-material-evidence-fits.py --export .../export --draft draft.json --index index.json --cli $G --output report.json --require-declared-directions --minimum-specimens <n> --minimum-print-batches 3 --require-unique-primary-measurements` | Replay report (unverified; independent review follows) |

Anchor data go into a **separate** dataset under the same process. They are never cited
in the nine claims; their k factors enter through the conversion documents (step 1).

`dimensions_m` meaning (gap TG-6): length = overall length; width and thickness = the
gauge-section means. For V-notch, width = w_n.

---

## 16. Budget (indicative; details and alternatives in BOM.md)

| Block | Indicative range (USD) |
|---|---|
| Rig core: DIY frame (A1), 1 kN load cell, couplings, grips, overload stop | 660-1,900 |
| Logger: DIY ADC route L2 / commercial bridge DAQ L1 | 250-600 (L2) / 2,000-8,000 (L1, quote) |
| Certified masses to 50 kg + hanger + certificate | 430-1,180 |
| V-notch fixture: DIY machine-shop B / commercial A | 300-1,000 / 2,500-6,000 (quote) |
| 4-point bending fixture, platens, draft shield | 190-570 |
| Strain gauges, adhesive, prep, wire (about 250 gauge items: 210 on planned specimens with n_total = 10, plus about 40 witness dummies, practice sites and metal references) | 2,500-7,000 |
| Metrology: caliper, micrometer, balance + density kit, scanner, scale artefact | 260-930 |
| Conditioning box, 3 T/RH loggers, filament dryer and dry box, print host | 330-830 |
| Filament (one lot, about 3-4 kg) | 80-150 |
| Aluminium reference specimens | 80-230 |
| **Owner's own-shop subtotal (L2, fixture B)** | **about 5,100-14,400** |
| Accredited lab anchor (minimum 6 / recommended 9 / with options 11-12 coupons) | about 2,500-7,000 (quote) |
| Standards (section 20) | about 800-1,500 |
| **Programme total (recommended anchor tier)** | **about 9,400-21,400** |

The owner's stated rig budget of about $1-3k covers the **frame, load cell, couplings,
grips, DIY logger and masses** (about $1.3-3.7k, BOM.md). Gauges, the V-notch fixture, metrology, conditioning,
standards and the lab anchor set exceed it and need an explicit owner decision (section
21). Gauges are the largest consumable. To reduce them: use single grids where a
rosette is not needed, put back-face gauges on pilot coupons only (already planned),
reuse the witness dummies, and size production from the pilot (n_total may be below 10).

---

## 17. Schedule (indicative durations)

| Phase | Weeks | Exit criterion |
|---|---|---|
| 0. Procurement and standards: buy standards and replace every "verify" item; lab quotes; order rig parts, gauges, masses and filament (one lot) | 1-3 | All "verify against purchased standard" items resolved or explicitly kept as deviations; lab PO with raw-file clauses |
| 1. Rig build and verification (section 10.4); gauge practice; self-heating test; tooling gaps TG-1/2/4/5 started | 2-6 | Rig acceptance passed; records hashed |
| 2. Recipe freeze, process capture (F23), G-code audit tooling; **pre-registration signed** | 5-7 | Freeze sign-off; pre-registration hash committed |
| 3. Pilot prints P1-P3 (at least 48 h apart) | 7-8 | Batch manifests and audits pass |
| 4. Pilot tests plus anchor set: owner rig, ship, lab, return, re-test | 8-13 | Pilot data complete; lab native files and certificates received |
| 5. Sizing, reinforcement decision, provisional G12 route; any amendments (sizing only) | 13-14 | Sizing report hashed |
| 6. Production prints F4-F6 (+), including validation coupons; tests | 14-19 | All fit tests complete |
| 7. Card freeze, predictions committed, validation analysis opened | 19-20 | Validation report |
| 8. Intake: conversions, pairing, fit packages, registration, binding, checker | 18-21 | Checker report |
| 9. Evidence review by an independent reviewer; S2-10 evidence write-up | 21-22 | Review record (`review_id`) |

The lab turnaround (phase 4) is the most uncertain duration.

---

## 18. Risk register

| # | Risk | L | I | Mitigation / trigger |
|---|---|---|---|---|
| R1 | Gauge reinforcement large and face/direction dependent (literature about 20 %) | H | H | Anchor configurations C1-C4; section 8.4 rule; optional C5 anchor |
| R2 | Poor bond on zero-wall vertical faces (line ends, voids) | M | H | Practice installs; footprint-only abrasion; void inspection; reject rule |
| R3 | Self-heating and thermal drift on an insulating substrate | M | M | 1 V excitation, half-bridge dummies, warm-up, draft shield, zero-stability criterion |
| R4 | T3-Z-A topples or wobbles (thin in Y on a bed-slinger) | M | H | Pilot printability check, ganging, grip-zone brim, centre placement; fallback tie-ribs in grip zones (declared) |
| R5 | OA45-13 leaning print fails | M | L | Pilot check; fallback support under the lower edge (declared); it is validation-only |
| R6 | Narrow in-layer sections (about 9 lines) not representative | M | M | Flat-vs-edge and A/B checks; flag nu23/nu31 if needed; option to widen the in-layer thickness to 5-6 mm in a recipe-neutral geometry revision before P1 |
| R7 | Layer time differs between plates (interlayer bonding) | H | M | Layer-time band, pacers, audit |
| R8 | Slicer zero-wall behaviour: connectors, gap fill, a hidden perimeter, first-layer pattern change | M | H | G-code audit blocks the batch; freeze F13-F15 explicitly |
| R9 | DIY logger or load-cell chain error | M | H | Dead-weight verification, bridge-simulator check, metal reference, lab re-test of anchors |
| R10 | Grip slip, misalignment or bending | M | M | Self-aligning train, torque control, back-to-back pilot gauges, bending limit |
| R11 | DIY V-notch fixture misalignment, twist or guide friction | M | H | Back-to-back gauges, friction check, aluminium reference, VN-G12 vs OA45 |
| R12 | Interlayer cracking at notch roots before the window end (G23/G31) | M | H | Stop rule; secondary low window recorded; unknown/inferred fallback (section 6.4); D7078 option |
| R13 | Lab cannot read owner gauges at low excitation, or delivers only PDFs | M | H | PO clauses; option B (owner logger at the lab recording lab analog outputs); choose the lab by its raw-file capability |
| R14 | Heat damage or ageing during anchor shipping | M | M | Insulated shipping, temperature indicator, pre/post owner-rig tests |
| R15 | Filament lot runs out or changes | L | H | Buy the whole programme from one lot up front, plus a 30 % reserve |
| R16 | Firmware or slicer update mid-programme | M | H | Freeze, disable updates, M115/M503 per batch |
| R17 | Ambient swings at the open-frame printer | M | M | Logging, band in F20, batches outside the band flagged |
| R18 | Physical ageing or moisture differences | M | M | Age window, conditioning box, drying protocol |
| R19 | Repo tooling gaps not closed before data arrive | M | H | Gaps listed in section 19 with "needed by" phases; raw data kept regardless |
| R20 | SolidCraft host pin changes before sign-off, invalidating the captured process revision | H | M | Capture the process on the revision intended for sign-off, or plan a re-registration (open item, section 21) |
| R21 | Values from unverified standards used in error | M | M | Phase 0 purchase; every "verify" flag resolved before the freeze |
| R22 | Single operator with no independent review | M | H | Named reviewer in the pre-registration |
| R23 | Budget overrun (lab, gauges, fixture) | H | M | Minimum anchor tier; DIY fixture; staged purchases |
| R24 | Checker counts fit references, not distinct specimens | L | M | One cited fit per specimen per constant; reviewer check; TG-6 |

L = likelihood, I = impact (H/M/L).

---

## 19. Tooling gaps the software team must close before data arrive

| ID | Gap | Source | Needed by |
|---|---|---|---|
| TG-1 | **Native-logger -> time-stamped channel CSV converter.** It must be deterministic and hash-recorded, and apply the declared scaling, GF, Kt, shunt-cal, reinforcement and front/back averaging. It writes `conversion.json` and refuses missing header data. | new | Phase 4 |
| TG-2 | **Pre-registered window selector**: computes `sample_start`/`sample_end` from the rule and the paired CSV and records the rule text and hash | new | Phase 4 |
| TG-3 | **Gauge metadata and reinforcement fields** in the contract or conversion schema: gauge model, lot, R, GF, Kt, grid size, face config C1-C6, excitation, bridge configuration, k, u(k), anchor dataset hash | G6 + new | Phase 4 |
| TG-4 | **Failed / excluded / held-out status in intake.** Intake currently refuses non-`measured` rows, so the plan's rule of keeping every specimen cannot be met inside the dataset. | G4 | Phase 4 |
| TG-5 | **G-code audit** (section 13.3) and **batch-manifest schema** with a structured supporting-document role for G-code, slicer project, logs and certificates | G9 + new | Phase 2 |
| TG-6 | Checker counts **distinct specimen IDs** for `--minimum-specimens`; strain-uncertainty field; area cross-check (cross_section_m2 vs width x thickness); a defined meaning of `dimensions_m`; shear-section dimension fields | G6 + new | Phase 8 |
| TG-7 | **Off-axis 45-degree -> shear conversion** (tau12 = F/(2A), gamma12 = eps_x' - eps_y'), with angle and area recorded, as a reviewed tool so G12 via OA45 is not an ad hoc conversion | G7 | Phase 4 |
| TG-8 | Error model for OA45 G12 under E1 != E2 or imperfect mirror symmetry, to confirm the 3 % margins | new | Phase 4 |
| TG-9 | **Consistency report**: reciprocity, positive definiteness, E1~E2 TOST, nu13/nu23, G23/G31, flat/edge, VN vs OA45, batch variance components, uncertainty propagation | new | Phase 7 |
| TG-10 | **Validation predictor**: off-axis compliance transform with Monte Carlo uncertainty; beam theory; gendesign FE gauge-site strain extraction for VAL-BEAM | new | Phase 7 |
| TG-11 | Second lateral-strain channel per tensile fit (e.g. back-face or second-axis lateral), so redundant Poisson ratios and back-to-back gauges are first-class rather than separate packages | G2 | Phase 8 (nice to have) |
| TG-12 | Reciprocity-derived Poisson basis (recorded as derived, citing source fits) | G1 | Optional; not needed by this plan |
| TG-13 | Profile envelope and provenance link: the analysis profile should cite the dataset and evidence-draft digests (not one raw hash) and carry rate, humidity, age, strain-magnitude and layer-count envelopes | G5 | Phase 9 |
| TG-14 | DIC ingestion | G3 | Only if the lab anchor uses DIC (optional ANC-VN31) |

---

## 20. Standards to purchase (and what each is needed for)

| Standard | Needed for |
|---|---|
| ASTM D3039/D3039M (current, e.g. D3039-17(2025)) | Straight-sided tension practice: tabs/grips, bending check, speed, Poisson gauge layout, specimen count. Basis of deviation D-2. |
| ISO 527-1 (2019) and ISO 527-4 | Modulus chord/regression window (0.05-0.25 %), modulus test speed, extensometer requirements (Annex C), orthotropic composite specimen practice |
| ASTM D638 (D638-22, about $80) | Plastics tension reference; Poisson procedure; to document why it was not used |
| ASTM D5379/D5379M (D5379-19(2026)) | V-notch specimen dimensions, notch geometry, fixture drawings (needed for DIY fixture B), shear chord window, twist criterion, gauge layout |
| ASTM D7078/D7078M | Contingency if notch crushing appears (option C) |
| ASTM D3518/D3518M | Principle and limits of +/-45 tension for G12 |
| ASTM D618 (current) and ISO 291 | Conditioning duration and tolerances (40 h / 88 h) |
| ASTM E4 and ISO 7500-1 | Force verification classes and acceptance (adapted for the dead-weight check) |
| ASTM E74 and ISO 376 | Calibration of the force-measuring instrument (load cell) |
| ASTM E1012 | Specimen alignment and bending measurement |
| ASTM E83-25 (about $80) and ISO 9513 (about EUR 207) | Extensometer classes for the lab anchor request |
| ASTM E251 | Gauge factor and transverse-sensitivity characteristics |
| ASTM E1237 | Installing bonded resistance strain gauges |
| ASTM E104 | Saturated-salt humidity references for the conditioning box |
| ISO 17295:2023 (supersedes ISO/ASTM 52921) | AM orientation and location notation for reporting |
| ASTM F2971 | Reporting data for AM test specimens |
| OIML R60 (free) and OIML R111 (free) | Load-cell accuracy classes; weight classes (M1) for the certified masses |
| JCGM 100 (GUM, free) | Uncertainty evaluation |

Prices confirmed by research: ASTM E83-25 $80, ASTM D638-22 $80, ISO 9513:2012 EUR
207.20. Other prices are indicative, typically $60-110 per ASTM and CHF 100-200 per ISO
document.

---

## 21. Unresolved items (owner or software-team decisions needed)

1. **Budget.** The complete programme (about $5.1-14.4k own-shop plus about $2.5-7k lab plus
   standards; about $9.4-21.4k with the recommended anchor tier) exceeds the stated about $1-3k rig budget. The owner must approve the gauge
   consumables, the V-notch fixture route, the logger route (L1 vs L2) and the anchor
   tier.
2. **Slicer choice.** It must support per-object/per-modifier zero walls, a 45-degree
   rectilinear angle at 100 % with every layer identical in pattern, label-objects, and a
   full config export. PrusaSlicer, OrcaSlicer and Cura appear able to do this, but each
   behaviour must be **confirmed in the chosen version** by the G-code audit.
3. **Production wall count and layer time.** The card represents the zero-wall core.
   The owner should say whether production parts will have walls, and what
   representative layer time to freeze as the band (F18).
4. **Material evidence representation of a corrected strain** (section 8.4) and of
   excluded specimens. This needs TG-3/TG-4, or an agreed interim convention, before
   phase 4.
5. **Which SolidCraft revision carries the process profile**, given the planned host-pin
   reconciliation before sign-off (decision doc). If the revision changes after
   registration, the dataset may need re-registration against the new revision.
6. **Lab selection.** It must accept owner-gauged printed coupons, record the owner's
   bridges at <= 1.5 V excitation on its controller clock (or accept the owner's logger),
   and deliver native raw time series and certificates. No per-specimen accredited
   D5379 price was found online.
7. **In-layer thickness of the edge and Z coupons (4.2 mm, about 9 lines).** If the owner
   prefers margin over load-cell headroom, increase it to 5-6 mm before P1. That raises
   window loads to about 440-530 N, which needs the verified range checked again.
8. Every item marked **verify against purchased standard** in this plan, in
   `coupons/geometry.json` and in LAB-ANCHOR-REQUEST.md.
