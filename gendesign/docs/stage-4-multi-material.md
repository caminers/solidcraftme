# Stage 4 (future): multi-material parts for tool-changer printers

Status: **planned, not started.** Added at the owner's request on 2026-12-09.
Stage 3's plan lists multi-material as out of scope; this is where it goes.

## Target printer

The owner prints on a **Bambu Lab P3C**, an enclosed
tool-changer. Published specifications, from launch coverage and reviews
(checked 2026-12-09; Bambu's own figures are marked):

- Build volume 256 × 256 × 260 mm.
- Seven tool slots, five 0.4 mm hardened-steel tools in the base kit
  (a seven-tool kit also sells). 0.2, 0.6 and 0.8 mm nozzles are sold separately.
- Nozzle up to 300 °C and bed up to 110 °C. **No actively heated chamber**,
  unlike the larger H3C.
- Materials: PLA, PETG, ABS, ASA, PA, PC, TPU and soluble supports. 1.75 mm
  filament, plus 2.85 mm TPU through a bypass feed on an optional tool.
- Tool change about 6 s from switch to resumed print (Bambu's claim); 40 mm³/s
  peak flow (Bambu's claim).

Consequences for this stage:

- Printability limits get a P3C profile next to the Ender-3 S1 one: the
  256 × 256 × 260 mm envelope and per-tool nozzle diameter.
- Five to seven tools cover every increment below. Soluble support plus two
  or three structural materials fits in one job.
- Without a heated chamber, PC and PA parts are more prone to warping and
  layer splitting. Treat them as lower-confidence Z-strength materials, and
  prefer PLA, PETG, ASA and TPU for the first multi-material parts.

Still to verify before writing export code: how Bambu Studio (and Orca) read
per-object filament/tool assignment from a 3MF. Slicers keep it in their own
metadata, not only in the core 3MF materials extension.

Sources: [3D Printing Industry](https://3dprintingindustry.com/news/bambu-lab-p3c-technical-specifications-and-pricing-257229/),
[Bambu Lab store](https://us.store.bambulab.com/products/p3c),
[Tom's Hardware review](https://www.tomshardware.com/3d-printing/bambu-lab-p3c-review),
[3DPrinting.com](https://3dprinting.com/news/bambu-lab-p3c-puts-a-seven-slot-tool-changer-on-the-desktop-for-1149/).

## Increments, cheapest first

### 4a. Soluble or breakaway support material

With a dedicated support tool, the printability constraints that exist only
to avoid supports (`optimizer.overhang_filter`, the orientation sweep's
overhang penalty) can be relaxed or switched off per study. Output adds a
support body for the support tool. This is the quickest gain: better parts
from the existing optimizer.

### 4b. Material per region, exported per tool

The user assigns a material card to regions: preserved bodies (bolt bosses,
bearing seats) in one material, the generated design region in another, or
extra bodies such as TPU feet. The optimizer still runs single-material. The
outcome is split along region boundaries with the existing exact booleans and
written as a multi-object 3MF, with each object assigned to its tool.

### 4c. Material-aware analysis and strength

FE and the strength check use each region's own card, and the safety-factor
gate runs per material. The interface between materials is the weak point:
bonding between dissimilar filaments (for example PLA and TPU) is not
characterized, and there is no lab testing (design-first). Model it as an
explicit conservative knock-down, reported as an assumption, not a qualified
value.

### 4d. Multi-material topology optimization (large)

The optimizer chooses among void, material A and material B (multiphase SIMP,
with a cost or mass weight per material). Extraction then produces several
meshes sharing exact interfaces, and printability is checked per material.
This is comparable in size to Stage 3's M3.

## Builds on

- Voxel roles (Preserve/Design/Obstacle/Outside) in `crates/topopt`.
- Material cards: `gendesign-analysis::generation_material` and the custom
  material editor (2026-11-30).
- Exact boolean extraction (boolmesh) and host 3MF IO.

## Open questions for the owner

- Which combinations matter first (rigid plus TPU, PLA plus soluble support,
  stiff inserts)?
- Should cost or mass per material count in 4d's objective?
