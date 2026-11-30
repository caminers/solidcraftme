# Research support-node footprint

The `research_support_node_footprint` protocol operation reports the planar distance of each unique node on explicitly selected mesh faces from a captured support patch. It also returns overlap coverage, source and mesh identities, and the maximum-distance node. The service resolves the named support case and its unique captured face binding, validates the supplied exterior faces and overlap, and applies the existing bounded point-to-triangle calculation. It does not generate mesh faces, apply constraints, choose a tolerance, or admit an analysis.

Send `project_id`, `revision_id`, and a `support_request` containing `schema_version`, the Hex8 `mesh`, `mesh_faces`, `support_case_name`, `surface_weld_tolerance_m`, `plane_origin_m`, orthonormal `plane_u` and `plane_v`, and `plane_tolerance_m`. The strict shape is defined in [the request schema](../../schemas/v1/request.schema.json). The request does not accept a coverage policy: use the separate research preparation path when an explicit policy should reject an out-of-limit support.

Distances are floating-point measurements in the supplied plane against the captured triangulation. They do not certify exact CAD correspondence or the suitability of fixing a node. Returned nodes are sorted and deduplicated; a zero distance means the planar calculation found the node on or within the captured triangle union. The diagnostic is synchronous, has a bounded node-by-triangle work count, and is available through the generic protocol request; it has not been exercised through a live socket or desktop panel.

A standard research-preparation JSON file can also be inspected without constructing a separate protocol request:

```
gendesign research-support-footprint SOCKET PROJECT_ID REVISION_ID PREPARATION_JSON CASE_NAME
```

The exact preparation case must appear once and its support section must omit `coverage_policy` for this diagnostic. The client reconstructs the support request using the preparation's shared mesh and checks the returned project, revision, case, request, mesh and face digests, node identities and summary. The service's source and face-map digests remain service claims; the client does not independently reproduce the distances or authenticate the capture. The diagnostic does not rewrite the preparation file or apply a policy.

SolidCraft's research preparation panel also accepts the case name and can request this diagnostic from the displayed preparation file. A displayed result may be historical after edits, and a file can change independently of the panel; the returned request hash identifies the evaluated request. No live socket or interactive desktop exercise has been established for this route.
