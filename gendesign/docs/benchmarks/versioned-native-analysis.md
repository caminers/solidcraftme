# Native versioned numerical analysis

The native SolidCraft adapter exposes these commands through the normal engine
registry, with typed input/output schemas and no programmatic dialogs:

| Command | Parameters |
|---|---|
| `study.analysis_register` | `request_path`, `input_path`, `profile_path`: absolute files |
| `study.analysis_status` | optional `run_id`; otherwise the saved selection |
| `study.analysis_cancel` | `expected_generation` from refreshed status |
| `study.analysis_retry` | `expected_generation` from refreshed cancelled/failed status |
| `study.analysis_export` | `path`: new absolute bundle folder |
| `study.inspect_analysis_bundle` | `path`: existing bundle folder |
| `study.inspect_analysis_field` | `path`, exact `case_name`, `quantity`, zero-based `record_index` |
| `study.analysis_poll` | `ticket`: asynchronous operation ID |

The numerical panel uses these commands and the existing UI kit. It is separate
from legacy mock/research controls. The initial section is collapsed. The UI polls
beside the normal event loop; it performs no input-file reads, network requests,
mesh validation or numerical verification on the window thread. Cancellation stays
available while status work is pending. Existing stock icons are reused; no icon
artwork or acceptance hashes change.

Registration requires a current, non-stale captured revision and no pending
capture. Paths pass the existing virtual-filesystem allowance check. The native
transport reads bounded, non-symlink request/input/profile files off-thread,
binds them to that captured revision, checks exact input/material/mesh/case
semantics, and verifies the returned request digest before selecting the run.
The service independently repeats its project/revision/input checks. Engineering
prediction remains refused; configuring a numerical queue is explicit.

The document stores only `AnalysisSelection` schema 1: project, study and run IDs
and the exact request SHA-256. A new pending format declaration makes older
releases request an update. Older designs default to no selection. Status,
generation, fields and qualification are not saved in the document. After reopen,
status must be refreshed before generation-bound controls can run. A saved run
reference reconnects without entering its ID again.

Saved selection metadata does not affect the geometry fingerprint. Capture first
validates its strict shape and project/study scope, then excludes that single
root metadata field, alongside the existing study metadata. Unknown fields cannot
hide geometry inside the selection, and nested copies remain fingerprinted.
Original native source bytes still retain the saved reference when present.

Replies bind to project/study, selected run/request, operation, path and field
selection. Per-session serials ignore superseded replies. Status cannot regress
within a terminal generation; explicit retries advance generation. Changing study
identity clears the selection/status while retaining pending tickets until their
replies can be drained and refused. A new selected run clears old inspected data.
There are at most 16 pending operations and 16 terminal ticket outcomes. Outcomes
distinguish errors and superseded replies from cached earlier results; they are
visible in `study.inspect.analysis_outcomes` for programmatic consumers.

Export checks the captured selected request/study before creating any bundle.
Inspection uses the shared offline verifier, then checks the returned run/request
identity before applying a result. It needs the saved selection and bundle, not a
running service. Direct samples show SI units, component/shear conventions and the
actual mesh node or integration point. The panel marks a result historical when
a newer captured revision differs. These are mesh entities, not CAD selections.

The panel and all summaries explicitly retain numerical-only scope:
`analysis_admitted: false`, `source_authenticated: false`, and
`qualification: numerical_consistency_only` for verified exports/fields. Local
status consistency is not execution authentication, numerical qualification or
physical applicability. Temporary client snapshots and worker resource/trust
limits remain as documented in the supervisor and bundle specifications.

The recorded lifecycle exercises a saved selection after registration replies,
cancellation/retry, app close/reopen, historical export and offline field reading.
Project run browsing and recovery of an unsaved selection before a registration
reply are not claimed by that lifecycle. Core registration remains idempotent for
an identical request ID and bytes.
