# Research displacement visualization export

Export a verified research bundle to a new VTK XML unstructured-grid file:

```sh
gendesign export-research-displacement-vtu BUNDLE_DIRECTORY CASE_ID NEW_OUTPUT.vtu
```

The file contains the undeformed Hex8 or Tet4 mesh and `displacement_m` as a nodal vector in metres. A VTK-compatible viewer can color by displacement magnitude or apply its own warp visualization. Any viewer scaling is a display choice; preserve the original bundle and report the scale when sharing a view. The command prints the bundle, mesh, ordering and output hashes and refuses an existing output path. It creates the file through a temporary file and a hard link in the destination directory, so the destination filesystem must support hard links.

Export stress or strain separately as a vertex cloud at the stored integration points:

```sh
gendesign export-research-integration-vtu BUNDLE_DIRECTORY CASE_ID stress NEW_STRESS.vtu
gendesign export-research-integration-vtu BUNDLE_DIRECTORY CASE_ID strain NEW_STRAIN.vtu
```

The six-component arrays use `xx, yy, zz, xy, yz, zx` order in the part frame. Stress is in pascals with tensor shear; strain is dimensionless with engineering shear. Each VTK vertex represents one stored integration-point sample, with no extrapolation to nodes or cell-average calculation. The two exports can be displayed alongside the displacement mesh in the same coordinate system. Some viewers may not interpret a six-component array as a tensor automatically; choose individual components deliberately and do not apply a tensor convention that assumes different shear values.

These are research-only visualization derivatives, not CAD models, continuous-field bounds, material qualification or strength assessments. Mesh coordinates and displacements are in metres. The exports assume the bundle is not modified concurrently; hashes provide integrity rather than authentication. The [synthetic displacement checks](../../outputs/stage2-benchmarks/vtu-meshio-comparison-20261027.json) and [integration-point checks](../../outputs/stage2-benchmarks/integration-vtu-meshio-20261027.json) used a separate meshio reader for Hex8 and Tet4. Interactive viewing has not been exercised.
