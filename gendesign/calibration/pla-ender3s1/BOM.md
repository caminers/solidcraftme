# Bill of materials: DIY rig, gauges, logger, fixtures, conditioning

**All prices are indicative estimates in USD for planning, not quotes.** Only the
following come from dated or undated public listings found during research:

- ASTM E83-25 and ASTM D638-22 at $80 each, ISO 9513:2012 at EUR 207.20;
- a used Shimadzu EZ-LX 5 kN at EUR 5,500 excluding VAT (listing updated 2025-12-04);
- Mark-10 ESM1500 at $7,344 (Willrich) and ESM1500SLC at $8,140 list (Tequipment),
  both undated listings;
- Edmund bi-telecentric lens at GBP 1,332-1,883 and FLIR Blackfly S camera at $1,305;
- Matestlab's "illustrative" accredited tensile price of $300-500+ per specimen
  (updated 2026-06-24).

Product names are examples to request quotes for. **Check every requirement against the
current datasheet before buying.** Requirements come from PLAN.md section 10.

The owner's stated rig budget is about $1-3k. Sections A-D on the DIY route come to
about $1.35-3.7k, roughly that budget. Sections E-K are consumables, fixtures and services that need an explicit
budget decision (PLAN.md section 21).

---

## A. Load frame (one option)

| Option | What | Indicative cost | Notes |
|---|---|---|---|
| **A1. DIY screw frame (recommended)** | Two aluminium-extrusion columns (e.g. 40x80) with steel cross-heads; ball screw (e.g. 16 mm, 5 mm lead) on fixed/floating end supports; linear rails or guide rods; NEMA 23 closed-loop stepper or small servo with reduction; driver and controller with speed setpoint; limit switches; e-stop | 350-900 | Must meet PLAN.md section 10.1: >= 2 kN structural, >= 450 mm daylight, 0.05-10 mm/min, speed stability +/- 5 %, tension and compression. Stiffness does not enter the strain measurement. |
| A2. Open-source frame (freeLoader-class, Cornell, BSD licence, up to 5 kN, published force accuracy +/-1.8 N) | Build per the published design | 800-2,000 | More engineering documentation; same verification still required |
| A3. Used commercial benchtop UTM (e.g. Shimadzu EZ-LX 5 kN listing at EUR 5,500 ex VAT) | Frame, controller and software | 5,500-9,000 | Over budget; the controller may also offer bridge inputs (check excitation range) |
| A4. Motorized force stand (Mark-10 ESM1500 $7,344; ESM1500SLC $8,140, "test stand only") | Loading frame only | 7,300-8,200 + gauge | Over budget; no native strain inputs, so the force analog output must go into the gauge logger |
| Not acceptable | Hand-crank stand with no speed control; any rig that uses crosshead or stepper position as strain | n/a | Strain is always from bonded gauges |

## B. Load cell and load train

| Item | Requirement | Indicative cost | Alternatives |
|---|---|---|---|
| Load cell, 1 kN class, tension/compression (S-type or pancake) | Data sheet with combined error <= 0.05 % FS, OIML R60 C3-class or better preferred (**verify against purchased standard**), serial number, mV/V rating, overload >= 150 % | 150-450 | 500 N cell (better resolution at 60-370 N, but less headroom at the 700 N cap); 2 kN cell only if failure data are later wanted |
| Self-aligning couplings | 2 pairs of rod ends or clevises with perpendicular pin axes (or 2 universal joints), threaded adapters to the cell and grips | 50-150 | Commercial universal joints for test stands |
| Grips | Bolted side-clamp grips, serrated/knurled steel faces, at least 15 mm wide and 25 mm long; centring jig; torque wrench (2-25 N m) | 100-350 (machine shop + wrench) | Commercial vise grips for force stands, $100-250 each (check capacity and face width); emery-cloth interleaf |
| Overload protection | Software force limit plus mechanical stop or shear pin | 10-50 | n/a |

## C. Data logger (one logger, one clock, for load cell AND gauges)

| Option | Requirement / content | Indicative cost | Notes |
|---|---|---|---|
| **L1. Commercial bridge DAQ** (quote examples: HBK QuantumX bridge modules; NI cDAQ + NI 9237 with external low excitation; Micro-Measurements System D4/P3-class; Dewesoft SIRIUS STG). Check each against the requirements. | >= 8 bridge channels, 24-bit, simultaneous/scan-synchronous >= 50 Hz, **0.5-1.5 V excitation** (internal or external), half-bridge completion, remote sense, shunt cal, native files with absolute UTC start | 2,000-8,000 | Best for review. Confirm the minimum excitation (some modules start at 2-2.5 V, which is too high for gauges on PLA, PLAN.md section 8.2) and 1000 ohm support. |
| **L2. DIY 24-bit logger (budget route)** | Ratiometric 24-bit ADC board (ADS1263/ADS1256-class) with PGA; precision 1.0-1.25 V reference buffered as the bridge excitation; 0.01 %, <= 5 ppm/K completion or half-bridge resistors; shielded twisted cable; microcontroller with hardware-timer scan clock writing per-scan timestamps; firmware under version control (hash archived) | 250-600 | Requires a verification record (PLAN.md section 10.3): noise floor, bridge-simulator check at 5 or more points per range, intra-scan skew < 2 ms. More reviewer burden than L1. |
| Bridge simulator / precision resistor decade (for L2 verification, and useful for L1) | Strain or mV/V calibrator, or precision resistor substitution | 150-800 (or borrow) | Shunt calibration alone checks gain, not linearity |
| Logging PC | NTP-synced (chrony); hashes files at capture | existing | Save `chronyc tracking` per session |
| Not acceptable for gauges | HX711-class amplifiers (about 4 V fixed excitation, no timestamps); 10-bit microcontroller ADCs | n/a | Acceptable only for a demonstration, never for S2-10 data |

## D. Force verification

| Item | Requirement | Indicative cost | Notes |
|---|---|---|---|
| Certified masses | OIML R111 class M1 or better with a calibration certificate (conventional mass and uncertainty). Set giving 5, 10, 20, 30, 40, 50 kg (e.g. 1 x 5 + 1 x 5 + 2 x 10 + 1 x 20 kg, combined) | 400-1,100 incl. certificate | Hire from a calibration lab as an alternative |
| Hanger | Rigid hanger; mass measured on a calibrated balance | 30-80 + weighing | Include in every applied force |
| Local g | Gravity-model calculation for the test location (record method and inputs) | 0 | Uncertainty typically < 0.01 % |
| Optional accredited load-cell calibration (mV/V, tension and compression) | ISO 376 / ASTM E74 practice (**verify against purchased standard**) | 150-500 (quote) | Strengthens traceability; does not replace the in-situ dead-weight check |

## E. Strain gauges and installation

About 250 gauge items: 210 on the planned specimens with n_total = 10, plus about 40
witness dummies, practice sites and metal references. These are the largest consumable.

| Item | Requirement | Indicative cost |
|---|---|---|
| Planar 0/90 tee rosettes | 1000 ohm, 3 mm grids, polyimide, open-faced, **pre-attached leads**, matrix <= about 8 mm across (or use two single grids instead) | 20-50 each |
| Single-grid gauges | 1000 ohm, 3 mm grid, pre-attached leads (back-face, lateral substitutes, beam) | 8-25 each |
| Planar 0/45/90 rectangular rosettes | 1000 ohm, 3 mm grids, planar (not stacked) | 30-70 each |
| Planar +/-45 shear pairs (V-pattern) | 1000 ohm; grids <= about 3 mm so the pattern fits between the notch roots (12.4 mm) | 25-60 each |
| Adhesive | Strain-gauge cyanoacrylate kit (room-temperature cure) | 50-120 |
| Surface preparation | Isopropyl alcohol, 400-grit paper, lint-free gauze, tweezers, PTFE film, gauge installation tape | 40-80 |
| Wiring | Shielded 3- or 4-conductor instrument cable, connectors, strain-relief tape | 80-200 |
| Printed alignment jigs | Printed with the same printer (tools, not specimens) | filament |
| **Subtotal E** | | **2,500-7,000** |

Notes: pre-attached leads avoid soldering heat on PLA. No encapsulation, because it adds
reinforcement. Record lot data: gauge factor, Kt and STC. Very cheap unbranded gauges
(no lot data, no Kt) are not acceptable for S2-10 data.

## F. Fixtures

| Item | Option | Indicative cost | Notes |
|---|---|---|---|
| V-notch (Iosipescu, ASTM D5379-style) fixture | **B. DIY by a machine shop** to the purchased D5379 drawing: steel or hard-anodized aluminium, precision guide shaft + linear bushing, wedge/clamp adjust, notch centring gauge, dimensional inspection report | 300-1,000 | Needs the purchased standard for the drawings. Risks and checks in PLAN.md section 6.6: empty-stroke friction, aluminium reference, back-to-back gauges. |
| | A. Commercial D5379 fixture (quote) | 2,500-6,000 | Price not found online |
| | C. V-notched rail shear (ASTM D7078) fixture (quote) | quote | Only if notch crushing appears |
| 4-point bending fixture | Rollers 6-10 mm, spans 120 / 40 mm, self-aligning upper loading bar | 100-300 | Machine-shop or commercial |
| Compression platens | Hardened, parallel | 50-150 | For the V-notch fixture and bending |
| Draft shield | Clear acrylic box around the test zone (witness coupons inside) | 40-120 | Thermal drift control (PLAN.md section 8.3) |

## G. Metrology

| Item | Requirement | Indicative cost |
|---|---|---|
| Digital caliper | 0.01 mm resolution, calibration certificate or check gauge | 40-150 |
| Micrometer 0-25 mm | 0.001 mm, flat anvils, ratchet; calibration certificate | 60-200 |
| Balance | 0.001 g (coupon mass); density kit for Archimedes on witness coupons | 80-300 |
| Flatbed scanner (>= 2400 dpi) or USB microscope + scale artefact | V-notch root distance, edge profile, gauge angle | 60-200 |
| Gauge-block or certified scale artefact | Scan scaling check | 20-80 |

## H. Conditioning, ambient logging, print provenance

| Item | Requirement | Indicative cost |
|---|---|---|
| Conditioning box | Sealed box, saturated magnesium nitrate solution (about 53 % RH at 23-25 C per ASTM E104 / Greenspan: **verify against purchased standard**), rack | 40-80 |
| T/RH data loggers x 3 (printer, conditioning box, test rig) | +/-0.3 C, +/-2 % RH or better, calibration certificate, UTC-settable clock, CSV export | 150-450 |
| Filament dryer + dry box with hygrometer | Repeatable set temperature; logged | 60-150 |
| Print host (e.g. Raspberry Pi + OctoPrint) | Logs `M155` temperatures, job events, UTC (NTP) while printing from SD | 80-150 |
| Filament | All from **one lot**, about 3-4 kg including pacers, practice and a 30 % reserve | 80-150 |

## I. Reference specimens (rig and fixture checks)

| Item | Requirement | Indicative cost |
|---|---|---|
| Aluminium tension reference bar (6061-T6 or similar), 100 x 10 x 3 mm | Machined; gauged like the PLA coupons; ideally measured at the accredited lab with an extensometer (optional anchor item) | 30-80 + lab |
| Aluminium V-notch reference specimen (76 x 20 x 3 mm) | Machined to the D5379 drawing | 50-150 |

## J. Accredited lab anchor set (services; quotes required)

| Tier | Coupons | Indicative cost |
|---|---|---|
| Minimum | ANC-T1 x 3 + ANC-T3 x 3 (tension, owner gauges + lab axial and transverse extensometers, simultaneous) | 2,500-4,000 |
| Recommended | Minimum + ANC-OA45 x 3 | 3,500-5,500 |
| With options | Recommended + ANC-VN31 x 2 (owner gauges on front, lab DIC on back) + aluminium reference bar | 4,500-7,000 |

The basis is Matestlab's illustrative $300-500+ per accredited tensile specimen with
modulus, plus extensometer, special-handling and raw-data charges. No accredited V-notch
price was found. Shipping must be insulated, with a temperature indicator.

## K. Standards

See PLAN.md section 20. About 18 documents; roughly $800-1,500 (ASTM about $60-110
each; ISO about CHF 100-200 each; OIML and JCGM documents are free).

---

## Totals (indicative)

| Path | Contents | Total |
|---|---|---|
| Rig only (about the $1-3k budget) | A1 + B + C-L2 + D (masses and hanger) | about 1,350-3,700 |
| Full own-shop programme | Rig + E + F (option B, bending fixture, platens, shield) + G + H + I | about 5,100-14,400 |
| Plus lab anchor and standards | + J (recommended) + K | about 9,400-21,400 |

Ways to reduce cost without weakening the gate evidence:

1. Size production from the pilot. n_total may come out below 10.
2. Use single grids instead of rosettes where only one direction is fitted.
3. Choose the minimum anchor tier, accepting configuration C4 as a transfer from C1 with
   added uncertainty.
4. Borrow the bridge simulator and hire the certified masses.
5. Build the V-notch fixture from the purchased drawing (option B).
