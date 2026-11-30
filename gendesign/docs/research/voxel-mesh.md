# Experimental captured-surface voxel mesh

`research_voxel_mesh` is an opt-in diagnostic for exploring a captured object's triangulated surface. It classifies grid-cell centers using several rays and returns an approximate Hex8 mesh, a content digest, volume comparison and combinatorial topology report. It returns `analysis_admitted: false`, `analysis_ready: false` and `research_only_unqualified`. It does not automatically derive load or support faces, and a good volume or topology report does not qualify boundary fidelity or the part.

```json
{
  "op": "research_voxel_mesh",
  "project_id": "PROJECT_ID",
  "revision_id": "REVISION_ID",
  "object_id": 2,
  "max_spacing_m": 0.01,
  "experimental_unqualified": true
}
```

The object must have an exact project-owned capture binding. The operation enforces mesh and ray-work caps and refuses ambiguous classification or unusable output. It runs synchronously and its operation cap is not a wall-clock or aggregate concurrency guarantee. The service response is not a retained job or an authenticated source, and the mesh is not automatically persisted. The operation is accessible through the generic protocol request, not the SolidCraft panel.

A captured bracket example at 10 mm spacing differed by about 52% in volume from its captured tessellation; a coarser request produced no usable cells, while a finer one exceeded the work cap. These outcomes demonstrate the limits of this approximation. Do not use the mesh as a qualified CAD-to-analysis representation or for physical predictions.

## Heuristic indexed variant

`research_voxel_mesh_indexed` uses a direction-specific projected bounding-box hierarchy and requires both `experimental_unqualified: true` and `heuristic_index_acknowledged: true`. Its response includes `index_diagnostics`, including an explicit `conservative_bound_proven: false`, the counted work and its limit. The count includes node visits, leaf-box checks, candidate triangle counts and an initial triangle count; it does not count sorting and all index-construction operations or guarantee wall time. The separate `research_voxel_mesh` request continues to use exhaustive classification.

The hierarchy uses heuristic floating-point padding. It has not been proven to retain every relevant triangle. A sampled comparison with the exhaustive predicate is evidence for those samples only. It remains an exploratory operation, with no automatic boundary transfer or analysis admission.

The indexed request also accepts an optional `grid_dimensions` array of three cell counts. Each count must be at least the number required by `max_spacing_m`; no axis can exceed 200 cells and the existing total-grid, mesh and work limits still apply. Omitting the field preserves automatic dimensions. This can change which points are sampled while preserving the requested spacing limit, but it is not an automatic remedy for ambiguous geometry or a refinement-quality guarantee. An ambiguous or inconsistent classification is still refused.
