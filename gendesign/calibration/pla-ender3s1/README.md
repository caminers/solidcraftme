# PLA on Creality Ender-3 S1: S2-10 calibration plan package

This is the written specimen and measurement plan for Stage 2 gate S2-10. Profile:
`pla-ender3s1`. Owner decisions are in
[docs/decisions/stage-2-scope-20261029.md](../../docs/decisions/stage-2-scope-20261029.md).

**This package contains no measurements and no synthetic data.** Every value in it is a
design choice, a planning estimate from cited literature, or a standard value. Standard
values that could not be confirmed against the purchased text are marked *verify against
purchased standard*. Prices are indicative estimates, not quotes.

| File | What it is |
|---|---|
| [PLAN.md](PLAN.md) | **The authoritative plan.** Scope, recipe freeze checklist, material frame, test matrix per constant, G12 route and tetragonal check, V-notch, Z coupons, validation, gauge practice, DIY rig and verification, procedure, statistics, pre-registration, provenance, intake commands, budget, schedule, risks, tooling gaps, standards and unresolved items |
| [specimen-plan.csv](specimen-plan.csv) | 115-row matrix. It uses the starter `specimen-plan.csv` columns plus purpose, batch, plate and slot, geometry, orientation, load and lateral axes, gauge layout and face, fit/check quantities, `specimen_to_material_ij` and the direction vectors for `check-material-evidence-fits.py`. Breakdown: 51 pilot, 11 anchor, 41 conditional production (fit) and 12 held-out validation rows. |
| [recipe-draft.json](recipe-draft.json) | The `calibration/starter/recipe-template.json` structure, filled with the known choices only (status `draft_not_frozen`) |
| [coupons/generate_coupons.py](coupons/generate_coupons.py) | Dependency-free generator for the ASCII STLs (mm, Z-up, oriented and placed as printed) and the whole-part zero-wall modifier boxes. It checks each STL from disk: edge-manifold, consistent winding, Euler characteristic 2, volume, and fit within 220 x 220 x 270 mm. |
| [coupons/geometry.json](coupons/geometry.json) | Every dimension, frame, gauge site, layer assumption, STL hash and check result, plus *verify against purchased standard* flags |
| `coupons/stl/` | 16 geometries plus 16 modifier volumes |
| [make_specimen_plan.py](make_specimen_plan.py) | Regenerates specimen-plan.csv from geometry.json. Plate slots are a seeded random permutation; re-run with a new seed at layout freeze. |
| [LAB-ANCHOR-REQUEST.md](LAB-ANCHOR-REQUEST.md) | Request text for the accredited lab: owner-gauged coupons tested with simultaneous extensometers, native raw files, certificates and clock information |
| [BOM.md](BOM.md) | DIY rig, logger, gauges, fixtures, metrology, conditioning, lab and standards, with indicative prices and alternatives |
| MANIFEST.sha256 | SHA-256 of every file in this package (`sha256sum -c MANIFEST.sha256`) |

Regenerate after the recipe freezes the layer heights. The flat thickness keeps an odd
layer count. Run from this directory:

```sh
python3 coupons/generate_coupons.py --layer-height 0.20 --first-layer-height 0.20
python3 make_specimen_plan.py --seed <new seed drawn at layout freeze>
```

The generic starter kit in [../starter/](../starter/README.md) is unchanged. The intake,
fit and binding scripts named in PLAN.md section 15 are the existing ones in `scripts/`.
