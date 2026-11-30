# Versioned numerical historical bundle, 2026-10-29

`analysis_export_descriptor` takes a project ID and completed versioned run ID.
The service reads the immutable full run history in a database transaction and
returns `AnalysisBundle` schema 1 (`numerical_verification_bundle`). It derives
and checks the complete artifact closure against project-owned references. Queued,
running, failed and cancelled heads cannot export. This is local project scope;
it is not authenticated multi-tenancy.

The canonical manifest preserves the exact request descriptor, captured revision,
ordered immutable run-record descriptors and a sorted digest-to-byte-count blob
index. The closure includes original CAD, engineering 3MF, face map, input,
material profile, optional request evidence references, historical execution plans
and work orders, completed result evidence, supervision/case/numerical receipts,
worker and case manifests, exact mesh/ordering, summaries and every field chunk.
Unavailable optional evidence bytes cause refusal rather than disappearing from
the request. Preserving an evidence reference does not qualify it.

The remote exporter pins project/run identities, downloads each declared blob,
checks its identity and length, derives the closure again and refuses omissions
or unreferenced additions. It reconstructs fixed worker input/output filenames in
private temporary storage, independently invokes the shared project numerical
verifier and compares every newly computed receipt and field descriptor to the
historical ones. It does not trust recorded pass labels. The numerical checks
cover displacement/strain, constitutive stress, integrated residual/reaction,
energy, applied/support work and global force/moment equilibrium. They use shared
project verification code, not a newly independent reference implementation.

Only after verification does export exclusively create the destination, copy
exact bytes and write the final canonical manifest. Files and directories are
synced, including the parent directory. Existing files, directories and symlinks
at the destination are refused. Ordinary failures remove the destination created
by that call; a process/power interruption may leave an incomplete directory,
which has no valid final manifest and cannot be inspected as a complete bundle.
This is not a power-loss filesystem qualification.

Offline inspection requires exactly `manifest.json` and `blobs/`, the canonical
manifest bytes, exactly the declared digest filenames, and regular files/directories
without leaf symlinks. It copies and verifies all declared bytes into private
storage before reading the graph or numerical fields. All subsequent checks use
that snapshot. It checks complete request/revision/run/order/case/execution binding
and recomputes numerical receipts without a running service or worker.

Bounds: at most 512 history records, 8,192 unique blobs, 32 MiB per blob/manifest,
and 4 GiB of unique blob payload. These export bounds are explicit refusal limits,
not qualified geometry or mesh-domain bounds. Verification needs additional
scratch storage for the snapshot and reconstructed worker files, potentially
several times the unique payload. Standard `TMPDIR` selects scratch storage on
Unix. No-space errors refuse publication. This synchronous client operation belongs
away from a desktop window thread; no new host UI integration is claimed here.

`inspect-analysis-field` performs the same complete verification before returning
one exact displacement, reaction, stress or strain record. It reports the node or
integration-point location, part-frame values, units and tensor/engineering-shear
convention. Mesh entities are not CAD selections. There is no stress extrapolation
or strength/failure interpretation.

Hashes and local process observations establish consistency, not source or bundle
authentication. The output always reports `analysis_admitted: false`,
`source_authenticated: false`, and `qualification: numerical_consistency_only`.
Engineering prediction admission, physical calibration, final-runtime numerical
qualification, host integration and full distribution checks remain separate.
