# Versioned worker output, 2026-10-29

Use a work order binding run ID, positive generation and exact canonical request
digest. The worker reads fixed, bounded regular files: work-order.json,
request.json, revision.json, input.json and material-profile.json. It independently
performs the request/revision/input/profile checks before solving. Only numerical
verification is enabled until engineering admission is implemented; no caller
admission flag is accepted.

Reuse the selected Rust Hex8 solver and existing binary64 field chunk writer.
Preserve node and integration-point order, mesh serialization, engineering shear,
reaction fields and numerical summaries. Emit a strict versioned outer manifest
only after every ordered case succeeds. Bind it to the exact work-order bytes,
run/generation and request. Each case uses a fixed index-derived directory and a
digest-bound strict case manifest, mesh, ordering, summary and four field manifests.
An incomplete directory is not a result. Never overwrite an output directory.

Verify the result against the original order and request, not worker assertions.
Reject unknown fields, duplicate keys, changed run/generation/request/mesh/order,
missing/reordered cases, nonregular or symlinked files/directories, extra files,
wrong field quantities/locations/counts, invalid binary chunks and nonfinite values.
Use the existing independent displacement/strain, constitutive, integrated
force/residual/energy, work and global-equilibrium checks. Preserve their declared
thresholds. Verify summaries rather than trusting their pass labels.

Snapshot validated output bytes into a new private verification directory before
numerical checks, and import only that snapshot. Imported blobs do not publish a
service result: the supervisor must have reaped the worker and then atomically
fence generation/state and bind execution/result evidence before completion.
Engineering geometry/material/boundary qualification remains separate.

Exercise real child-process solves and exact field-byte comparison with the
retained numerical worker; mutate identities, manifests/chunks and coherently
rehashed numerical values. Run invalid-input/partial-output and no-clobber controls.
Do not claim scheduler integration, physical validity or qualification from this
worker/verifier component alone.
