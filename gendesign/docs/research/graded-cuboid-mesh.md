# Research cuboid meshes with explicit planes

The `research_cuboid_mesh_with_fractions` service request creates a nonuniform rectilinear Hex8 mesh for a project-owned captured cuboid. Each axis supplies strictly increasing normalized coordinates beginning at `0` and ending at `1`. A value of `0.25`, for example, places a plane one quarter of the way from the captured minimum to maximum along that axis. The lists are expressed in the captured object's part axes; they are not a printer profile or automatic error estimator.

```json
{
  "op": "research_cuboid_mesh_with_fractions",
  "project_id": "PROJECT_ID",
  "revision_id": "REVISION_ID",
  "object_id": 2,
  "fractions": [[0, 0.1, 0.3, 1], [0, 0.25, 1], [0, 0.05, 0.2, 1]]
}
```

The service validates project/revision and exact object binding, finite and strictly ordered fractions, cell and node limits, representable distinct coordinates, and correspondence to the parsed captured cuboid tessellation. It returns the normalized lists, mesh and mesh digest with `analysis_admitted: false` and `research_only_unqualified`. An invalid, collapsed or oversized grid is refused. The returned mesh can be supplied to the existing research boundary and preparation operations; callers must preserve the returned mesh digest and use the same mesh for every case.

The operation is available through the versioned request protocol and `gendesign research-cuboid-mesh-fractions SOCKET PROJECT_ID REVISION_ID OBJECT_ID FRACTIONS_JSON OUTPUT_JSON`. The input file is a JSON array of three plane arrays. SolidCraft's mesh panel also accepts an optional JSON array of planes; when supplied, it replaces the uniform division counts. The client checks the returned mesh uses the requested positions and refuses to overwrite an existing output. No socket or interactive desktop exercise has yet established this new route. A matching tessellation is not proof of the native CAD boundary, a generally valid mesher, a qualified material or analysis, or convergence; users must assess element quality and refinement separately.

New service results also report `tessellation_partition: "six_rectangles_with_two_diagonal_triangles_each"` after the parsed cuboid match succeeds. This classifies the selected parsed tessellation, not the native CAD boundary or a qualified analysis. For an older service that does not report the field, the file client returns null; it rejects an unknown reported classification. The client relays the service's classification and does not independently verify the source tessellation.

To recompute the classification from an exported research bundle with the standard CLI, run `gendesign inspect-research-cuboid BUNDLE_DIRECTORY OBJECT_ID`. It verifies the bundle and the object's exact captured binding, then compares the retained Hex8 mesh with the retained parsed surface. The JSON includes bundle, input, mesh, surface and face-map hashes. An unsupported shape returns `classification.status: "not_established"` with a reason and exits successfully; automation must inspect the status. Unknown object bindings and invalid bundles return errors. This uses the same cuboid matcher as the service and does not authenticate the source or establish CAD fidelity, boundary transfer or physical qualification.

SolidCraft exposes the same check as the asynchronous `study.inspect_research_cuboid` command, taking an absolute bundle `path` and an `object_id`. Poll the returned ticket using `study.poll`. The host rejects a bundle from another project or study and reports `host_revision_status` as `current`, `historical_or_changed`, or `unknown` relative to the open study. The result includes the project and study identities from the verified bundle; integrity verification does not authenticate its origin. The in-process exercise at `outputs/stage2-benchmarks/host-cuboid-inspection-inprocess-final-20261027/result.json` checks an unsupported captured bracket, an unknown object, corruption, wrong project, and an edited study. The desktop research bundle panel offers the same inspection by bundle path and captured object ID and shows the result and revision status. The in-process exercise does not exercise a socket or interactive desktop.

The host also binds each inspection reply to the requested object ID; a missing or different returned object ID is rejected. The focused host regression covering this check is present in the integration overlay.
