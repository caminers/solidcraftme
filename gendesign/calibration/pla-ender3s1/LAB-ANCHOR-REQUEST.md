# Request for quotation and test instructions: accredited anchor tests on printed PLA coupons

**From:** [owner name, organisation, contact]
**Date:** [date]
**Reference:** gendesign S2-10 / profile `pla-ender3s1` / anchor set

This document describes **planned work only**. It contains no measurements.

## 1. Purpose

We are calibrating the small-strain elastic constants of 3D-printed PLA. The specimens
are made on a Creality Ender-3 S1 with a frozen recipe: alternating +/-45 degree lines at
100 % infill, no walls in the gauge region, printed to final shape without machining.

Our own measurements use bonded foil strain gauges on a DIY load frame. Gauges on
low-modulus plastics can read low strain because of local reinforcement. A recent study
on printed PLA reported a gauge-based modulus about 20 % higher than the
extensometer-based value.

We ask an ISO/IEC 17025-accredited laboratory to load a small set of coupons that **we
have already gauged**. Your **calibrated extensometer(s)** must measure **at the same
time** as our gauges. The ratio of gauge strain to extensometer strain, per gauge
configuration, quantifies the gauge bias. It is used to correct our in-house data or to
set their uncertainty.

The tests are elastic only. They stop at small strain, and no strength values are
required.

## 2. Specimens (supplied by us, already gauged, labelled, with lead wires)

| ID (example) | Geometry | Qty | Our gauges | Your strain measurement |
|---|---|---|---|---|
| ANC-T1-FLAT-P1-01 ... -P3-01 | Straight bar 100 x 10 x 4.2 mm, gauge section centre at 50 mm, grips 25 mm each end | 3 (minimum tier) | Front (top face): 0/90 tee rosette, axial and lateral. Back (bed face): axial grid. | **Axial** clip-on extensometer AND **transverse** extensometer (or a biaxial extensometer) across the 10 mm width, at the centre |
| ANC-T3-Z-A-P1-01 ... -P3-01 | Same 100 x 10 x 4.2 mm bar, printed vertically; layer lines run across the width | 3 (minimum tier) | Front (10 mm face): tee rosette (axial = along length, lateral = across width). Back: axial grid. | As above |
| ANC-OA45P-12-P1-01 ... -P3-01 | Straight bar 150 x 10 x 4.2 mm, grips 30 mm each end | 3 (recommended tier) | Front: 0/45/90 rectangular rosette. Back: axial grid. | Axial AND transverse extensometers, as above |
| ANC-VN-G31-P1-01, -P2-01 (optional) | V-notched beam 76 x 20 x 4.2 mm (ASTM D5379-style) | 2 (optional) | Front: +/-45 shear pair between the notch roots | Your V-notch (Iosipescu) fixture; **DIC on the back face** over the notch-root region, if available |
| REF-AL-T-01 (optional) | Machined aluminium bar 100 x 10 x 3 mm | 1 (optional) | Front: axial grid | Axial extensometer; modulus to about 0.1 % strain |

Please quote each tier: minimum, recommended, and with options.

**Gauge-length suitability.** The free length between grips is 50 mm (100 mm bars) or
90 mm (OA45 bars). Please confirm extensometer gauge lengths that fit, e.g. 25 mm axial.

**Surfaces.** Our gauges are on the face you would normally use. Please attach the axial
extensometer on the **edges** (the narrow 4.2 mm faces) or on the face **opposite** our
front gauge, and **record which**. The coupon edges are textured line ends, not machined
surfaces; please tell us if knife-edge seating needs light local preparation.

## 3. Test conditions

- Conditioning: >= 40 h at 23 C / 50 % RH before testing (ASTM D618 Procedure A; please
  apply the current edition). Test at 23 +/- 2 C, 50 +/- 10 % RH, recorded.
- Loading: tension at a constant crosshead speed giving about 1 %/min axial strain
  (please propose the speed). Preload 10 N. Load to **0.35 % axial strain** (by
  extensometer) or **700 N**, whichever comes first. Unload at the same rate to 10 N.
  V-notch: to 0.65 % engineering shear strain or 700 N.
- **No test to failure.** The coupons must be returned undamaged (section 7).
- One loading per coupon, unless we agree a repeat in advance. If a repeat is made, it is
  reported as a separate test with its own file.

## 4. Recording our gauges simultaneously (essential)

Our gauges are 1000 ohm foil gauges wired as **half-bridges with dummy gauges** on
unloaded witness coupons, which we supply and which sit next to the test specimen. They
must be powered at a **low bridge excitation of 1.0 V** (at most 1.5 V), because plastics
heat up under higher gauge power.

Please tell us which option you can offer:

- **Option A (preferred).** Your test-machine controller (or a strain-gauge amplifier on
  the same controller clock) records our bridge channels at 1.0 V excitation together
  with force and extensometer, in one native file per test.
- **Option B.** Our own data logger (which we bring or ship) records our gauges **and**
  your machine's analogue force output and extensometer analogue output(s) on one clock.
  Your controller also records its own native file. Please provide the analogue output
  scaling and its calibration.

Please state the bridge excitation, the gauge-factor setting (we supply lot values), the
sampling rate (>= 50 Hz) and the filtering used.

## 5. Raw data deliverables (required; a PDF summary alone is not acceptable)

For **every test, including any aborted or repeated test**:

1. The **instrument-native raw file** as written by the controller software (e.g. the
   project or raw-data file), unchanged, plus a CSV/TSV export.
2. Time series with a `time` column in seconds and an **absolute UTC start time** for the
   test. Channels: force (N), every extensometer channel (with gauge length and units),
   crosshead position (for information only), and our gauge channels (option A).
3. Sampling rate, filter settings and channel scaling, as recorded by the software.
4. A test log: specimen ID, operator, start and end UTC, machine and grip IDs,
   extensometer ID and attachment location, any events (slip, re-seating).
5. Ambient temperature and RH during each test.
6. **SHA-256 hashes** of every delivered file, computed by you at export time, or at
   least file sizes and modification times. We hash on receipt.

## 6. Calibration and accreditation evidence (required)

- ISO/IEC 17025 accreditation certificate and scope covering the tests performed.
- Force-measuring system verification certificate (ASTM E4 / ISO 7500-1) with date,
  class and verified range. **It must cover 50-700 N.**
- Extensometer verification certificate(s) (ASTM E83 / ISO 9513) with class and date,
  for each extensometer used, including the transverse one.
- If option A: the calibration of the bridge-amplifier channels used for our gauges.
- If DIC is used (optional item): calibration images, camera and lens settings, subset
  and step sizes, the strain-window definition, and a static noise-floor image set. Raw
  images must be in a lossless format; tell us the total size in advance.
- Measurement uncertainty statement for force and extensometer strain.

## 7. Clock and synchronization

- State how the controller clock is set (NTP or manual) and its offset to UTC at the
  start of the session, if known.
- Option A: all channels are on one clock. Please confirm.
- Option B: please record the force analogue output on our logger. We align the two
  records using that shared force signal and report the alignment. Your native file is
  still required.

## 8. Specimen handling and return

- Store the coupons at room temperature, away from heat. PLA softens around 55-60 C, so
  never leave them in vehicles or near heaters.
- **Return all coupons**, including any tested to an unexpected failure, and the witness
  coupons, by insulated shipping. We include a temperature indicator; please do not
  remove it.
- Do not remove, re-bond or re-wire our gauges. If a gauge or lead is damaged, record it
  and contact us before testing.

## 9. Report contents

A test report per specimen listing:

- specimen ID, measured dimensions (if you measure them), conditioning record and test
  conditions;
- speed, extensometer IDs and attachment positions;
- force and strain ranges reached;
- deviations and observations.

Elastic results are optional. If you provide them, state the method, for example the
chord or regression modulus between 0.05 % and 0.25 % extensometer strain. We do the
gauge/extensometer comparison ourselves from the raw files.

## 10. Commercial

Please quote:

- per specimen and per tier;
- set-up and fixture charges, and the extensometer and raw-data surcharges;
- turnaround time.

The purchase order will reference sections 4-7 as acceptance conditions.
