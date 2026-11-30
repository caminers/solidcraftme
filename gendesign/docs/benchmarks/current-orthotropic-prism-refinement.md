# Current rotated-orthotropic prism refinement

Declared 2026-10-28 before evaluating these material/geometry combinations. Reuse
only the immutable 250 × 125 × 375 mm prism meshes, forces and support arrays at
8/16/32/48 divisions from the retained fine-refinement study. Verify original
manifest/input identities and the subsequent native-feature/face/mesh proof first.
This is a derived synthetic numerical study: it does not claim that the captured
isotropic material card or process was physically orthotropic or calibrated.

Use E=[4e9,2.5e9,1.3e9] Pa, G=[1.1e9,0.65e9,0.83e9] Pa, nu=[.17,.12,.08], and
material-to-part rows [[.6,-.8,0],[.8,.6,0],[0,0,1]]. These constants and rotation
were used in the earlier 10 mm cube study; results on that different geometry
are not substituted for this run. Load remains [0,-10,0] N on y=0, support fixes
all DOFs on z=0, and displacement is sampled at [.25,.125,.375] m.

Run the actual current packaged worker and frozen importer, with 2 GiB per-process
address-space caps and 900 s run limits. Independently rebuild the existing
MFEM 4.10 distinct-orthotropic reference against the verified configured library,
retain all explicit reference inputs and native displacement/gradient/stress
outputs, and pass the exact same rotation file. Compare every displacement,
engineering strain and stress record and work/selected displacement at <=1e-6
relative disagreement with nonzero reference norms. Both residuals must be <=1e-8.

Check force/moment imbalance at <=1e-6 relative to 10 N and
10*sqrt(.25^2+.125^2+.375^2) Nm. Require positive work, the same displacement sign
and stable refinement trends. Both final 16→32 and 32→48 relative compliance/work
and selected-displacement changes must be strictly <2%, normalized by the finer
nonzero result. Retain all earlier outcomes and failures. No stress-maximum or
cross-mesh stress-field convergence criterion is added or silently inferred.

Independent assembly still shares supplied mesh/load/support data. This run is
not general CAD, native material-card correspondence, physical calibration,
production backend selection or engineering admission. Original captures and
results stay unchanged; new worker inputs carry explicit synthetic context.
