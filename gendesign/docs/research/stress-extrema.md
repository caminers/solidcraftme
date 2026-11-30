# Research stress extrema

For a verified research bundle and exact case ID, run:

```sh
gendesign inspect-research-stress-extrema BUNDLE_DIRECTORY CASE_ID
```

The result reports the largest and smallest algebraic principal stresses among all stored integration-point records, the full tensor and descending principal stresses at each selected record, its mesh cell and integration-point coordinates, and bundle and mesh identities. Equal computed values select the first record in the stored ordering. Tensile and compressive signs depend on the tensor; the largest value need not be positive and the smallest need not be negative.

SolidCraft's research summary panel also provides an **Inspect principal stress extrema** control for an absolute bundle path and exact case ID. It displays both values and their mesh positions and labels the research limitations. It uses asynchronous bundle inspection and rejects a result belonging to another project or study; a changed revision is labeled historical. The desktop target compiles, but interactive operation has not been verified here.

The bundle is integrity checked but not authenticated. These are discrete stored-point extrema, not bounds on the continuous stress field or CAD face locations. They do not establish strength, yield, safety, material applicability or geometry qualification.

The [synthetic comparison](../../outputs/stage2-benchmarks/cuboid-stress-extrema-independent-20261027.json) checks this calculation against NumPy eigenvalues on one cuboid field. It is not a physical validation.
