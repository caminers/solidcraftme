# Fine refinement of the native unit prism

Declared 2026-10-28 before execution. Continue the physical fixture from the
native mm/m exercise: 250×125×375 mm, synthetic E=2 GPa and nu=0.25, the original
`F2:start` fixed support and uniform -10 N Y load on `F2:side:a`.

Verify the retained mm/8 bundle first. Replay its exact canonical source, surface,
face-map and study bytes into a new persistent service catalog. The catalog assigns
a new revision ID; require all source artifact digests and geometry fingerprint
to match the seed. Use that one immutable revision at 8, 16, 32 and 48 divisions.
Preserve the captured-cuboid and complete rectilinear guards. At n=8 require the
physical study arrays to equal the seed's arrays before relying on continuity.

At each mesh require resultant [0,-10,0] N within 1e-10 N, moment [1.875,0,-1.25]
Nm about the origin within 1e-12 Nm, complete coverage within 1e-10, and exactly
the three fixed DOFs at every z=0 node. Require worker/importer residual <=1e-8
and importer global force/moment <=1e-6, verified non-admitting exports, and
unchanged revision/source identities. Record work and Y displacement at the
fixed physical point [0.25,0.125,0.375] m, away from the clamped/load interface.

Keep the original strict <2% adjacent-change criterion for both work/compliance
and this displacement, normalized by the finer nonzero result. Require the last
two transitions (16→32 and 32→48) to pass both quantities. Retain the earlier
8→16 result and any failure. These mesh sizes stay within the existing 120,000-cell
and 135,000-node research-worker limits; do not raise limits to obtain a pass.

Compare every retained mesh with the preserved isotropic MFEM field executable
identified by the local rebuild receipt, after checking executable/source/archive
identities. Supply the exact mesh, material, constraints and loads. Require all
nodal displacement and Gauss-point strain/stress relative L2 differences and
applied-work differences <=1e-6, nonzero reference norms, and reference residual
<=1e-8. Retain the reference inputs, fields, stdout, executable and source hashes.

Report parsed cuboid surface/mesh correspondence and scope separately from native
CAD qualification. This is a fixed synthetic research fixture and an independently
compared discrete refinement study; exact CAD/domain qualification, physical
calibration and production admission remain open requirements. Peak/singular
stress convergence is not an acceptance quantity in this study.

The initial 48-division preparation exceeded the client's 30-second response wait.
Its runner stopped the service during failure cleanup; the persistent catalog and
verified 8/16/32 rows remain. Resume only after confirming the old owner is absent,
with the same numerical worker, importer, MFEM binary and retained revision.
Recheck retained file identities and continue the pending preparation with the
bounded 180-second mesh-preparation response policy shared by native clients.
Preserve the original failure, script/spec snapshots and changed CLI identity;
change no mesh/solve limits or convergence tolerances and repeat no verified solve.

That resume completed preparation, then submission's full frozen-input validation
hit its own 30-second client wait. The catalog still contains only the three
completed earlier jobs. Apply the same finite 180-second policy to frozen research
submission, preserve the completed preparation by digest, and resubmit only with
the original `fine-48` idempotency key. A prior committed submission must deduplicate;
retry an interrupted attempt only when its retained reason is `service_restart`.
Preserve both timeout receipts and all client/script identities.

Geometry-metric follow-up declared before execution: independently parse the
selected 3MF vertices as exact decimal rationals in metres. Require eight cuboid
corners and two outward triangles per face meeting on its diagonal. Check each
mesh as a complete Cartesian interval partition with canonical affine Hex8
ordering and exact binary64-rational endpoints equal to that source cuboid.
If every sufficient condition holds, both parsed boundaries are the same six
rectangles, giving zero directed surface-distance upper bounds on those parsed
representations. Refuse unsupported or inconclusive cases; run shifted-node,
missing-cell, inverted-order and reversed-source-triangle controls first. Report
native CAD and face-tag fidelity as unestablished by this geometric set check.
