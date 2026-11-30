# Stage 1 Build and Usage

Stage 1 implements the durable SolidCraft integration with an external mock worker. It captures and returns real CAD geometry, persists jobs across host closure and service restart, and exports the exact selected snapshot. Its outcomes deliberately contain no optimization, analysis, slicing, or physical-performance claim.

## Build

The reference platform is Linux with Rust 1.95 or newer, a C compiler for bundled SQLite, Python 3.12 or newer for setup/check scripts, and SolidCraft's native graphics/system dependencies. The dependency lockfiles are included. Windows and macOS runtime packaging are outside this stage's acceptance evidence.

From the repository root:

```sh
cargo build --locked --workspace
mkdir -p .work
host_revision=$(python3 -c 'import json; print(json.load(open("integrations/solidcraft/receipt.json"))["host_commit"])')
curl -LfsS "https://codeload.github.com/tangency-labs/solidcraft/tar.gz/$host_revision" -o .work/solidcraft-source.tar.gz
python3 scripts/install-host-overlay.py --archive .work/solidcraft-source.tar.gz --host "$PWD/.work/solidcraft-integrated"
(cd .work/solidcraft-integrated && cargo build --locked --profile ci --bins -p solidcraft -p solidcraft-cli)
(cd .work/solidcraft-integrated && cargo build --locked --profile ci -p solidcraft-gendesign-client --example study_workflow)
```

The installer verifies the archive before extraction and installs the recorded integration and lockfile. Build inside the host checkout so Cargo uses its pinned Rust toolchain.

The [installer](../scripts/install-host-overlay.py) checks the archive and the current integration receipt, applies the reviewed [integration patch](../integrations/solidcraft/stage-1.patch), and checks all receipt-listed files and the integration lockfile. Despite its historical filename, the patch includes the current Stage 2 integration. The destination must be a new directory; existing directories are refused to preserve local changes. The installer embeds and verifies a source-only `gendesign/` dependency snapshot, so the host no longer relies on sibling folders outside its checkout. Build outputs, runtime state and downloaded measurement archives are excluded. To recheck an installed tree, pass the same `--archive` and `--host` arguments with `--verify-only`. This verifies listed file identities, not every file, build result, or source authenticity. The checked-in host sources are authoritative. The receipt records added host files for patch generation; an optional local overlay can seed new files. Regenerate the patch and receipt after integration edits.

## Run in SolidCraft

Start the service in one terminal:

```sh
target/debug/gendesign serve "$PWD/.work/runtime"
```

Start the modified host in another:

```sh
GENDESIGN_SOCKET="$PWD/.work/runtime/service.sock" .work/solidcraft-integrated/target/ci/solidcraft --sample
```

The **Generative Study** panel appears when the native service client is configured. The client checks the service protocol and required backend capabilities before dispatching work.

The maintained installed host in this workspace is `.work/solidcraft`; use `.work/solidcraft/target/ci/solidcraft` for that installation. The separate clean upstream checkout has no generative-design panel. In the current extension, **Create study** opens **Make a part** for candidate generation; the Stage 1/2 tools below are under **Research tools**. Capture refuses designs containing binary plugin data because the current capture protocol requires a complete plain-JSON source; the design data is preserved.

1. Finish any active sketch or modeling gesture, then create a study.
2. Select faces in the viewport and bind preserved interfaces, supports, load regions, or obstacle references. Enter the force components explicitly before adding a load. Stage 1 records these requirements; it does not solve them.
3. Inspect or edit the complete study and custom process/profile data under **Study definition and profiles**. No printer brand or filament grade is hard-coded into the contract.
4. Save the `.solidcraft` design so its stable study/project IDs will be available on reopening.
5. Capture the current inputs, then run a mock job. Capture and service requests execute in background threads. Job status refreshes while the service works.
6. Fetch and import the outcome. Import is a native undoable operation, and the result remains explicitly unvalidated.
7. Enter a new absolute export-directory path and export the exact outcome. A changed editor or newer capture does not replace its originating geometry/profile. Existing export destinations are refused.

You can close SolidCraft during a job; keep the independent service running. Reopen the saved design and choose **Reconnect**, then fetch the outcome. After an abrupt service restart, active attempts become `interrupted`; retry them through the status API. Retrying uses immutable inputs with a newer attempt generation.

The panel marks a candidate historical against its own originating study revision. A newer capture is separate from that candidate. Submitting implicitly from a capture that differs from the current editor is refused until the user captures again; explicit revision IDs allow deliberate historical work through automation.

The panel also offers an experimental analysis readiness check on the current captured revision. Enter a 3×3 JSON rotation matrix whose columns are the material axes in part coordinates; the example is a format hint, not an assumed orientation. The response appears under **Technical details**. This inspection does not start or approve analysis; it identifies preliminary checks and unresolved blockers. Capture again if the current design or study has changed.

Under **Experimental capture detail**, an explicit chord tolerance from 0.00025 to 1 mm can be entered before capturing. Programmatic callers may pass the same value as `tessellation_tolerance_mm` to `study.capture`. The requested parameter and host weld method are recorded in the captured face map; the normal capture button retains the standard host export. The parameter is not a certified geometric error bound. This option can generate large meshes and has not been qualified for general parts, load transfer, or desktop use.

## CLI and protocol

The socket uses newline-delimited JSON with a strict `op` tag. The service directory is private to the user, and the socket is mode `0600`. Paths used for export belong to the client; workers never receive database access.

```sh
printf '%s\n' '{"op":"capabilities"}' | target/debug/gendesign request "$PWD/.work/runtime/service.sock"
target/debug/gendesign schemas schemas/v1
target/debug/gendesign export "$PWD/.work/runtime/service.sock" PROJECT_UUID CANDIDATE_UUID /absolute/new/export-folder
target/debug/gendesign inspect-export /absolute/new/export-folder
```

Available operations are `capabilities`, `capture`, `revisions`, `preflight`, `submit`, `status`, `jobs`, `cancel`, `retry`, `events`, `results`, `artifact`, and `export`. An experimental `analysis_preflight` operation accepts `project_id`, `revision_id`, and an explicitly supplied `material_to_part` rotation. It reports partial geometry/material checks and always refuses analysis while the Stage 2 backend and transfer remain unqualified; it does not submit a job. The generated [request schema](../schemas/v1/request.schema.json) and [study schema](../schemas/v1/study.schema.json) describe required fields. `submit` requires project/revision IDs, a scoped idempotency key, and the mock delay in milliseconds (maximum 60,000).

The local `analysis_calibration_preflight` protocol operation screens frozen service temperature and load duration against a **caller-claimed**, unverified envelope. Supply `project_id`, `revision_id`, `dataset_id`, `material_to_part`, and `claimed_envelope` containing `raw_sha256`, `temperature_min_k`, `temperature_max_k`, `max_load_duration_s`, and `inferred_constants`. The dataset must be registered to that exact project and revision, and the raw digest must identify a specimen measurement in it. The operation verifies stored bytes and refuses missing, corrupt, mismatched, or invalid inputs. Inferred-constant labels must be nonblank, unique, at most 32 bytes, free of control characters and without surrounding whitespace; the label names themselves are not verified against a controlled vocabulary. Its response includes the claim, frozen conditions and frame, dataset digest, and digest of the canonical material-card JSON so the screen can be traced to its inputs. The response includes `measurement_context` for every specimen record that refers to the selected raw digest: origin, original hash if present, reported test temperature and strain rate, axes, missing-evidence flags and known issues. It flags a reported test temperature outside the caller's temperature claim and separately warns if multiple specimen records share the selected raw bytes. A temperature inside the claim is an individual reported condition, not validation of an operating envelope; unknown metadata remains unknown. These warnings do not convert `provisional` into admission or authenticate the records. The response is not itself stored as immutable evidence. An `outside_envelope` result means outside the caller's claim; `provisional` does not verify the claim, derive material constants, establish measurement provenance, qualify the dataset, or admit analysis. The response always sets `analysis_available` and `admitted` to false. The SolidCraft engine exposes this as `study.calibration_preflight` with the same fields except `project_id` (taken from the study); omit `revision_id` only for a current, unchanged capture. Poll its returned ticket through `study.poll`. This command has no dedicated desktop controls; no physical validation is implied.

For version-3 datasets, each selected specimen's `measurement_context` also lists its additional stream channels, hashes, sizes, media types and reported origins. Streams belonging only to other specimens are omitted. These associations, origins and any synchronization remain unverified claims; the screen does not derive material properties from them.

The native command family includes `study.create`, `study.edit`, `study.bind_selection`, `study.validate`, `study.inspect`, `study.capture`, `study.analysis_preflight`, `study.inspect_research_summary`, `study.inspect_research_field`, `study.research_submit`, `study.research_status`, `study.research_cancel`, `study.research_retry`, `study.research_export`, `study.solve`, `study.status`, `study.cancel`, `study.results`, `study.compare`, `study.import_candidate`, `study.export`, and `study.poll`. For `study.analysis_preflight`, supply `material_to_part` explicitly; an optional `revision_id` deliberately targets a historical revision. Without an ID, the command requires a current, unchanged capture. Service operations return asynchronous tickets; desktop polling is automatic. Programmatic engine execution opens no dialogs. `study.compare` currently reports the captured/current candidate and evidence; a gallery of generated alternatives belongs to later stages.

An export contains ordinary `candidate.3mf`, `source.solidcraft`, `engineering-surface.3mf`, and `face-map.json` files, plus `manifest.json` and a `blobs/` directory addressed by SHA-256. The manifest references the original native design, tagged surface, region map, candidate, orientation, process-profile digest, and evidence states. It is published after its required blobs have been written and synced. Integrity checks establish content consistency, not external authenticity or engineering certification.

## Verification

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
python3 scripts/test-service.py
python3 scripts/test-host.py
python3 scripts/test-desktop.py
```

Run the scripts from the repository root after building both binaries and the host example. Desktop automation additionally requires Xvfb. Use `--output NEW_DIRECTORY` when repeating host/desktop checks, since their exact-export tests intentionally refuse overwriting a prior export. The desktop test uses the bracket saved by the initial headless check.

The process check covers actual daemon ownership, worker separation, abrupt restart/retry, cancellation, scoped idempotency, project isolation, event cursors, immutable revision rows, exact export, refusal to overwrite, and corruption detection. The headless check exercises real SolidCraft capture/import/persistence. The desktop check closes/reopens an actual window during computation, measures control responsiveness, edits geometry, tests native undo/redo, and captures screenshots.

The publication-crash test uses a separate build with a test-only pause immediately before the candidate transaction commits:

```sh
CARGO_TARGET_DIR="$PWD/.work/fault-target" cargo build --locked -p gendesign-cli --features gendesign-service/test-hooks
python3 scripts/test-publication-crash.py --binary .work/fault-target/debug/gendesign
```

This feature is disabled in the default service build. The test kills the service at that boundary, verifies rollback, then restarts and retries the immutable revision.

Source-quality and portable-host commands are recorded in the [completion evidence](evidence/stage-1.md). Later mechanics and generative-design stages remain governed by the [architecture plan](architecture.md).

The overlay also provides an experimental **Inspect research result** panel. Enter an absolute path to an already exported research bundle and its exact case name; verification runs asynchronously in the native host adapter. The report is restricted to the open study and labels the result research-only; revision status at inspection is `current`, `historical_or_changed`, or `unknown` when no revision is selected; inspect again after editing the design. Legacy Tet4 bundles without summaries are reported as unavailable. This view does not generate a result, authenticate the bundle, qualify material or geometry, or admit engineering analysis.

The research panel can also inspect a displacement, reaction, strain or stress record by its zero-based mesh-field index. The result shows units, component order and mesh position in metres; mesh-entity and ordering details appear under Technical details. Integration-point positions are interpolated from the exported mesh. These records use the exported mesh ordering and are not CAD face selections or a field visualization. Bundle verification and study/revision labeling use the same research-only limitations as the summary.

### Recording collected calibration files

After collecting measurements, prepare a `CalibrationDataset` JSON using the [dataset schema](../schemas/v1/calibration_dataset.schema.json). Its process descriptor must identify the canonical process profile of the captured revision, and each specimen must identify the exact measurement file and its provenance. Place copies of the original files in a directory using their lowercase SHA-256 digests as filenames; preserve the originals and any laboratory metadata separately. Run:

```sh
gendesign calibration-register SOCKET PROJECT_ID REVISION_ID DATASET_JSON RAW_DIRECTORY
```

The CLI checks the manifest and each file's length and digest before sending the registration request. The service checks revision ownership and process identity and stores the record as unverified. Dataset and request limits apply; encoding binary data as JSON arrays can exceed the request limit even when the raw files are within their combined limit. This does not authenticate the data, fit elastic constants, or establish applicability. The specimen metadata CSV and recipe template are collection aids, not automatically converted into a dataset manifest.

The SolidCraft panel also has a research-job section for a prepared explicit-mesh input JSON. It submits against the selected capture with an editable idempotency key, reports or cancels the selected research job, and can reconnect by job ID. Job responses are checked against the open project and study. This research path does not derive a mesh from CAD and does not produce qualified engineering analysis. After the job reports completed, export a verified research bundle from that panel or use the research export command below; enter the resulting bundle path in the inspection section.

### Experimental research job protocol

A local operator can explicitly start the service with `gendesign serve-research STATE_DIR TRUSTED_RESEARCH_WORKER` to enable the research queue consumer; ordinary `serve` leaves these jobs queued. Build the experimental direct worker with `cargo build --locked -p gendesign-analysis --bin gendesign-research-worker`. The supplied worker path must be a trusted executable chosen by the operator. This is a research-only interface for an explicitly supplied, frozen Hex8 multi-case input; it does not mesh the captured part or admit an engineering analysis.

Submit the input bytes with `gendesign research-submit SOCKET PROJECT_ID REVISION_ID IDEMPOTENCY_KEY INPUT_JSON`. Reusing a key with the same exact input and revision returns the existing job; using it with changed bytes or revision is refused. The local request protocol accepts `research_status`, `research_cancel`, and `research_retry` with `project_id` and `job_id`; retry applies to interrupted jobs. `research_status` always reports `analysis_admitted: false`. The [request schema](../schemas/v1/request.schema.json) describes the wire format. Requests are local and project-scoped, not authenticated tenant isolation. For a completed multi-case job, `gendesign research-export SOCKET PROJECT_ID JOB_ID OUTPUT_DIRECTORY` downloads project-owned blobs, reconstructs the exact bundle in a new directory and verifies it locally. The client uses temporary scratch space and refuses an existing destination. Bundle hashes check integrity but do not authenticate the source or qualify the analysis; do not modify the bundle concurrently during verification. Old research jobs are not automatically backfilled into the queue, and missing or corrupt queued input is marked failed with a retained queue-failure reason; other pre-start errors defer the affected job with a persisted bounded backoff so other eligible jobs can run; database-wide failures can still stop dispatch. Failed jobs are not eligible for the interrupted-job retry operation. This path has not been exercised through the socket server or desktop in the current sandbox.

With the `exact-jacobian` feature, `gendesign inspect-research-jacobian BUNDLE_DIRECTORY` additionally reports whether the bundle's Hex8 mesh forms a complete axis-aligned rectilinear grid using exact parsed coordinates. When that succeeds and the face map identifies one object, it also checks whether that object's captured 3MF is a cuboid with exactly two triangles per face and exactly matches the grid bounds. `not_established` means a special-case check did not establish its result; it does not by itself diagnose a general mesh as invalid. Even a matched tessellation does not establish fidelity to underlying CAD, face-tag correspondence, boundary transfer, physical applicability, or analysis readiness.

The experimental local protocol operation `research_rectilinear_faces` accepts `project_id`, `revision_id`, `case_name` and `mesh` with `nodes_m` and standard-order Hex8 `cells`. For a named captured load or support case, it derives the exterior quads only when the mesh matches a supported captured cuboid and the selected tag covers one complete face. The response carries the project, revision, face-map and mesh identities and sets `analysis_admitted` to false. It prepares geometry only: it does not transfer forces, submit a job, qualify CAD identity, or establish material applicability. Clients can discover it through `capabilities`; the [request schema](../schemas/v1/request.schema.json) defines its wire format. No live-socket exercise has been established for this operation.

For the same limited captured-cuboid case, `research_cuboid_mesh` accepts `project_id`, `revision_id`, a captured `object_id`, and `divisions` as three positive integers. It generates a complete, bounded rectilinear Hex8 grid, checks it against the captured tessellation, and returns the mesh and its canonical digest with `analysis_admitted: false`. The object must appear in an exact captured face binding. The request is available through `gendesign request` and described by the request schema; it does not establish CAD fidelity or authorize a solve. Other geometry is refused by this operation and remains eligible for other research adapters.

To save that mesh for boundary preparation, run `gendesign research-cuboid-mesh SOCKET PROJECT_ID REVISION_ID OBJECT_ID NX NY NZ OUTPUT_JSON`. The client checks response identities, digest, grid structure and non-admission status, then creates a new canonical JSON file; it refuses an existing destination. The destination directory must support hard links and must not be modified concurrently. The surface and face-map digests remain unauthenticated service claims, and the file is not an engineering approval. The actual socket path has not been exercised in the current sandbox.

For a local service, the file-based client form is `gendesign research-rectilinear-faces SOCKET PROJECT_ID REVISION_ID CASE_NAME MESH_JSON`. `MESH_JSON` contains the `nodes_m` and `cells` object, with coordinates in metres. The client bounds the file and checks response identity and non-admission before printing JSON. This command still requires a running service and has not been exercised over a live socket in the current sandbox.

The SolidCraft command `study.derive_research_boundary` accepts an absolute `path` to the mesh JSON and a `case_name`; optionally provide `revision_id` to inspect a historical capture. Without it, the current capture must match the current study and geometry. Poll the returned ticket with `study.poll`. File reading and service communication run asynchronously. The Generative Study panel also provides **Prepare research boundary**, where a mesh path and captured case can be selected. It shows the last completed face count and marks a result historical when its capture differs from the current design. The result remains unqualified and non-admitting; the complete face indices are in the command response.

Within that panel, capture the current study, choose **Find captured objects**, and select a listed body and object ID. **Create mesh file** requests a cuboid grid using that object, three division counts and a new absolute output path. The list comes from exact face bindings in the captured revision; it does not establish that an object is a suitable cuboid. Changes to the study or geometry require a fresh capture and list. Once the request completes, **Use mesh for boundary** fills the boundary mesh path only when the generated file belongs to the current capture. Programmatic callers can use `study.generate_research_cuboid_mesh` with `path`, `object_id`, `divisions`, and optional `revision_id`, then poll its ticket. The output destination must not already exist. This prepares a research mesh; it does not qualify the geometry or run analysis.

In the research analysis panel, reconnect to a job and refresh its status; **Retry interrupted job** is enabled only when the selected job is reported interrupted. The service checks its current state when the retry is requested, and an interrupted retry creates a new fenced attempt. Failed or cancelled jobs are not eligible. This remains an unqualified research workflow.

For a verified research bundle, `gendesign inspect-research-displacement-extrema BUNDLE_DIRECTORY CASE_ID` scans the selected case's displacement chunks and reports the largest nodal magnitude, vector and mesh-node position. Ties use the first record in mesh order. This is a nodal value on an unqualified mesh, not a continuous-field maximum, CAD selection or physical performance claim. Bundle verification assumes the files are not changed concurrently.

The research result panel also offers **Largest nodal displacement** for an exported bundle and case. It verifies the bundle asynchronously and shows the magnitude, mesh-node position and whether the captured revision is current. The value is a discrete mesh result; it is not a CAD selection or evidence of physical performance.

For a research multi-case bundle, `gendesign inspect-research-boundary-replay BUNDLE_DIRECTORY` verifies bundle consistency and replays retained load and support requests in an isolated temporary service. The JSON report lists replayed cases and cases without replayable requests, with a status of `all_cases_replayed`, `partial_replay`, or `no_requests_replayed`. An empty replay list does not mean boundaries were verified. This is a same-implementation consistency check, not source authentication, CAD-to-mesh qualification or physical validation. Bundle verification assumes the files are not modified concurrently, and the command requires writable temporary storage.

On Linux, the named `gendesign-research-worker` can optionally limit its own virtual address space before loading an input. Set `GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES` in the worker's environment to a decimal byte count from 64 MiB through 64 GiB; unset leaves the inherited operating-system limits unchanged. A stricter inherited soft or hard limit is preserved. Invalid values fail worker startup. This is a cooperative `RLIMIT_AS` control for that named worker, not a resident-memory or aggregate process limit, and arbitrary worker executables can ignore it. It does not bound service memory, descendants, CPU or disk; memory exhaustion can terminate the worker without producing a result.

For supervised research attempts, local job status and attempt history record `virtual_limit_request_status` (`requested`, `unset`, or `invalid`) and, for a valid request, `requested_virtual_limit_bytes`. These fields record what the supervisor passed in the environment; they do not attest what the executable applied or any stricter inherited limit. Manual attempts and older records have null fields. The metadata is local, unauthenticated, and not included in the portable research bundle.

The SolidCraft research job panel displays the latest available limit request for the selected job. When available, it also identifies a single matching process-limit sample; it does not claim ongoing or aggregate enforcement. Older statuses without these fields have no limit readout.

For an experimental Linux supervised research run, set `GENDESIGN_RESEARCH_LAUNCHER` to the absolute path of the built `gendesign-research-launcher`, set `GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES` to a valid cap, and provide an absolute path to the trusted worker. The launcher applies the cap to its own soft and hard `RLIMIT_AS` before replacing itself with the worker. Missing or invalid limits, relative paths and unsupported platforms fail the attempt; stricter inherited limits are retained. The worker inherits the limit even if it ignores the variable. This optional mechanism is not a security sandbox: the cap is per-process virtual address space, not aggregate or resident memory, and does not control CPU, disk, service resources or malicious/privileged executables. Descendants inherit the limits but do not share an aggregate budget. The attempt metadata records a requested limit, not independent proof of enforcement.

Research planar load and support screening can optionally set `max_uncovered_source_triangle_fraction` from 0 to 1. It compares each captured source triangle with the selected mesh faces, in addition to any aggregate and target-face checks. Results include each triangle’s overlap area. This floating-point check depends on the captured tessellation and the caller’s chosen threshold; it does not certify CAD identity or an engineering acceptance tolerance. Historical results without triangle evidence cannot satisfy a newly requested triangle screen.

When a research job uses a per-source-triangle screening limit, its boundary evidence must include the corresponding `load_source_triangle_coverage` or `support_source_triangle_coverage` array from preparation. Submission recomputes the measurements against the captured surface and rejects missing or changed evidence; the immutable input and export retain the arrays. Portable replay repeats this check with the current implementation. Older records without the new policy and arrays remain supported, but replay is not authentication or independent numerical qualification.

On Linux, the research supervisor starts the trusted worker in a separate process group and signals that group on direct-worker exit, cancellation or timeout before reaping the worker. This prevents an ordinary descendant in that group from indefinitely retaining the worker log pipe. It is best-effort cleanup, not a security boundary: descendants can leave the group, group cleanup cannot run after a supervisor crash, and other platforms retain direct-child behavior.

On Linux the supervisor drains worker stderr with nonblocking reads. Once the worker stops it allows 250 ms for pipe closure; a successful worker with an open pipe fails rather than publishing. On cancellation and other failure paths the drain stops waiting on the pipe after this window, so their retained stderr prefix can be incomplete. This does not terminate processes that escape the group or bound a blocked log-file write; other platforms do not use this nonblocking guarantee.

For multi-case Hex8 research outputs, import and replay reconstruct force and moment imbalance from the frozen load and the retained reaction field, and refuse nonzero reaction components on unconstrained DOFs or a summary that disagrees beyond the documented consistency tolerance. This check does not prove that the reactions or the underlying solver are correct and does not qualify the mesh or material. Historical outputs that fail the consistency check are refused.

`gendesign screen-research-equilibrium BUNDLE_DIRECTORY CASE_ID FORCE_LIMIT_N MOMENT_LIMIT_NM` verifies the research bundle and compares the Euclidean norms of its reported force and moment imbalance vectors against caller-supplied positive finite absolute limits. Moment is about the part-frame origin. The JSON result records both limits, norms, case and bundle/summary hashes, individual comparisons and `screen_passed`; it always retains `analysis_admitted: false`. A failed screen is a valid report and returns exit status zero, so automation must inspect `screen_passed`; malformed limits, missing cases and invalid bundles return errors. The limits require independent justification and this screen does not establish a qualified result. Multicase Hex8 verification includes the consistency checks described above; a single-case bundle's verification does not imply equivalent independent equilibrium reconstruction.

Multi-case Hex8 research import and replay also compare retained prescribed displacements against the frozen case and recompute applied work and any reported support work. They refuse inconsistent results using the documented numerical tolerance. Older summaries without the optional support-work field remain accepted if their other checks pass. These are consistency checks and do not establish structural or physical validity.

Multi-case Hex8 research import and replay also compare each retained stress record to the frozen orthotropic material applied to the retained strain, using the documented tolerance. This checks consistency with the shared material implementation; it does not establish that strain matches displacement or that the solver, geometry or material is qualified.

Multi-case Hex8 research import and replay reconstruct strain from the retained nodal displacement and mesh at each declared integration point. This can catch inconsistent strain/stress changes and some record-order errors; sensitivity depends on the absolute displacement-gradient scale, and the check does not qualify geometry or the analysis.

For multi-case Hex8 research results, import and replay integrate retained stresses into nodal forces and check reactions and a recomputed free residual, including prescribed-displacement contributions. The checks use the documented numerical thresholds and shared element conventions; they do not qualify the geometry, material or physical performance.

Multi-case Hex8 research import and replay integrate retained stress and engineering strain over the declared Gauss points and refuse a reported strain energy that differs beyond the documented consistency tolerance. This checks the retained fields and summary against each other; it does not qualify the analysis.

For research boundary evidence, a load or support request may omit its embedded `mesh` and instead contain `mesh_ref_sha256` equal to the canonical frozen study-mesh digest. The two forms are mutually exclusive. Hash the request in the form actually retained; submission and replay validate the reference before expanding it against the study. This avoids duplicating a large mesh in each boundary request, but does not qualify the mesh or face mapping.

The `research_captured_objects` request lists exact object bindings for a project-owned revision with surface and face-map digests and non-admission status. `study.list_research_objects` provides this through the host; an optional `revision_id` allows historical inspection, while the default requires a current capture. Listing objects does not qualify geometry or admit analysis.

For programmatic research integration, `Service::prepare_research_multi_input` assembles canonical multi-case input from explicit load and support transfer requests, a material tensor and a project-owned revision. It records replayable compact boundary requests and coverage evidence and rejects mismatched meshes, invalid material and duplicate case names. It neither submits a job nor admits an analysis; callers must still submit the returned bytes explicitly. The same preparation is available through the local service, CLI and SolidCraft host command.

To prepare a research input for later explicit submission, run `gendesign research-prepare SOCKET PROJECT_ID REVISION_ID PREPARATION_JSON OUTPUT_JSON`. The preparation JSON has `schema_version: 1`, a single `mesh` object (`nodes_m` and `cells`), an orthotropic `material` object, and a `cases` array. Each case has `name`, `load`, and `support`; the load and support objects use the fields of the explicit planar transfer requests, except that neither may contain `mesh` or `mesh_ref_sha256`. Each case pairs one captured load case with one captured support case; the caller must provide the mesh faces, planar frames, tolerances and any screening policies. The service expands the shared mesh, checks the captured revision and boundaries, and returns an unqualified input. It rejects more than 64 cases or an expanded mesh representation above 64 MiB. The CLI verifies the response and creates a new output file without replacing an existing one; the output directory must support hard links and must not be modified concurrently. It does not submit the input. Use `research-submit` separately. Service claims and hashes are not authenticated; preparation does not qualify the geometry, loads, material, solver or physical applicability. The socket and desktop paths remain untested in this sandbox.

In the SolidCraft **Research analysis jobs** panel, enter an absolute preparation JSON path and a new absolute destination, then select **Prepare research input**. Once the asynchronous operation completes, **Use prepared input** copies its path into the submission field only when the captured study and geometry are current. Programmatic callers can use `study.prepare_research_input` with `source`, `destination`, and optional `revision_id`, then poll the ticket. An explicit revision allows historical preparation; the panel marks a result historical when it no longer matches the current capture. Preparing never submits a job. File creation requires hard-link support and a destination directory not modified concurrently. The preparation JSON still requires explicit mesh, material, faces and planar-frame data; the panel does not author those inputs. Live socket and desktop behavior remain unverified in this environment.

When mesh checks are enabled, the research jobs panel also offers **Require cell injectivity** for either preparation route. It requires a positive near-node tolerance and is preserved in the prepared input. The corresponding host command field is `require_cell_injectivity: true` alongside `mesh_tolerance_m`. This bounded sufficient check concerns each cell independently; an inconclusive result fails the requested policy and it does not prove inter-cell contact, CAD fidelity, or material qualification. See the [mesh screen](research/presolve-mesh-screen.md).

For the supported **captured cuboid research case**, `gendesign research-prepare-cuboid SOCKET PROJECT_ID REVISION_ID MESH_JSON SPEC_JSON OUTPUT_JSON` derives the named load and support mesh faces and their planar frames before preparing the input. `MESH_JSON` must contain a complete rectilinear mesh matching the selected captured cuboid. For example, this settings file uses **synthetic** material constants and case names; replace them with explicit values and names appropriate to the captured study:

```json
{
  "schema_version": 1,
  "material": {
    "young_moduli_pa": [2000000000, 2000000000, 2000000000],
    "shear_moduli_pa": [800000000, 800000000, 800000000],
    "poisson_ratios": [0.25, 0.25, 0.25],
    "material_to_part": [[1,0,0], [0,1,0], [0,0,1]]
  },
  "surface_weld_tolerance_m": 1e-9,
  "plane_tolerance_m": 1e-9,
  "moment_origin_m": [0,0,0],
  "cases": [
    {"name":"service", "load_case_name":"service", "support_case_name":"mount"}
  ]
}
```

Each named analysis case pairs one captured load case and one captured support case. Optional `transfer_policy` and `coverage_policy` objects use the same caller-selected screening limits as explicit boundary preparation; omitting them does not establish an engineering tolerance. The client checks the returned ordered boundary quads against the mesh, requires the same captured object, surface and face-map identities throughout, and saves a new canonical input for a separate `research-submit` action. Its receipt includes the mesh digest, canonical parsed-spec digest, source-surface and face-map digests, object ID and input digest; preserve the original spec file separately because its bytes are not hashed by that parsed-spec digest. A destination must not already exist, its directory must support hard links, and neither the mesh file nor destination directory may be modified concurrently. This adapter is not a general mesher, does not independently authenticate service responses or qualify exact CAD identity, material, boundary transfer, analysis or physical performance. The socket and desktop paths remain unverified in this environment.

The SolidCraft **Research analysis jobs** panel also offers **Prepare cuboid input**. Enter the mesh path, the cuboid settings JSON described above, and a new destination. **Use generated cuboid mesh** fills the mesh path only for the current capture; **Use prepared input** fills the subsequent submission field only while the prepared result matches the current study and geometry. Programmatic callers can invoke `study.prepare_research_cuboid` with `mesh`, `source`, `destination`, and optional `revision_id`, then poll its ticket. Explicit and automatic preparation cannot run concurrently for one study session. The settings still require explicit material, study case names and tolerances, and preparation remains research-only and non-admitting. This control has been exercised in a headless panel and with an in-process host/service, not through a live desktop or socket.

For an exported multi-case research bundle, `gendesign inspect-research-material BUNDLE_DIRECTORY` verifies the bundle and compares its frozen explicit orthotropic tensor with the captured study's material card. It reports `tensor_values_match`, `tensor_values_differ` with component differences, `captured_material_missing`, or `captured_material_not_comparable`. Comparison uses exact parsed floating-point component values after interpreting the captured card; an isotropic card derives shear modulus from its Young modulus and Poisson ratio. The report retains the material assessment's assumptions and uses the research input's explicit material frame rather than independently checking the study's build rotation. The result is read-only and non-admitting. Matching values and hashes do not authenticate a bundle or establish measured calibration, physical applicability or engineering validation; the bundle must not be modified concurrently during inspection.

When a service supports captured-card comparison, research preparation receipts also include its reported material comparison, and SolidCraft displays the result alongside the prepared file. A mismatch or missing card remains visible before submission; research submission is still explicitly unqualified and does not automatically reject it. Older services may omit the comparison, in which case the panel reports it unavailable. The response is a service claim rather than authenticated material provenance, and matching values do not establish calibration or physical applicability.

The optional Linux research launcher also accepts `GENDESIGN_RESEARCH_MAX_CPU_SECONDS` (1–86,400 seconds) and `GENDESIGN_RESEARCH_MAX_FILE_BYTES` (1 MiB–64 GiB). When supplied, it lowers its hard and soft CPU-time and individual-file-size limits before executing the worker, retaining stricter inherited limits; invalid values fail before worker execution. These settings apply only when the launcher is actually used. The service records the requested virtual-memory, CPU and file limits and whether a launcher path was configured for each new attempt. Older attempts have null fields. The limits are per process and per file, not aggregate budgets, and do not provide a security sandbox, disk quota, process-count cap, or control over the service itself.

Research job status and attempt history expose `cpu_limit_request_status`, `requested_cpu_limit_seconds`, `file_limit_request_status`, `requested_file_limit_bytes`, and `launcher_configured` for attempts started after this update. Status is `requested`, `unset`, or `invalid`; historical records without this metadata report null. The service snapshots the configured values before starting the attempt and passes those same values to its child. A configured launcher may still fail or be an untrusted executable, and a direct worker is not required to honor CPU or file requests. These request fields do not themselves report effective limits.

The research supervisor refuses to launch any worker if an explicitly configured virtual-memory, CPU or file limit is invalid. It records the failed attempt and the invalid request in local attempt history. A valid request alone still does not prove that a direct worker enforced it.

For supervised research attempts, local status and attempt history also report `worker_path_observation`: a bounded SHA-256 observation of the requested worker file before launch, or `unavailable` if it could not be read. Older attempts may have no observation. This is unauthenticated local metadata: a file or path can change, and the observation does not identify a launcher, interpreter, shared libraries, or prove which bytes executed. Newly completed research results include the observation in the exported bundle manifest when one was recorded. Bundle verification checks its form, not its truth; older bundles may omit it. `inspect-research-summary` and the SolidCraft result summary display the recorded observation or indicate that it was unavailable or not recorded. The observation does not establish reproducibility or qualification.

When recovery interrupts a running research attempt, its local attempt history records `service_restart` before the generation is advanced. This record does not prove that an arbitrary orphaned worker or its descendants have exited.

On Linux, `limit_observation` may additionally record one best-effort `/proc` sample before the child is reaped, with a timestamp and soft and hard values for CPU seconds, file bytes and virtual bytes. It is retained only when at least one valid limit was requested and every requested soft and hard limit meets that request. An unrequested limit can be null within the sample, meaning unlimited. The sample can be taken from the launcher before it executes the worker, and inherited limits can satisfy a request independently of the launcher. A null observation means no qualifying sample was retained; it does not prove limits were absent. Sampling may fail or miss a short-lived child, and is unavailable on other platforms. The observation does not establish that the target ran, that limits persisted, or that aggregate usage or hostile processes were contained.

Experimental centre-classified voxel meshing also caps the worst-case classification work at 20 million grid-centre × source-triangle × ray-direction tests. A request above that bound fails with `VOXEL_CLASSIFICATION_WORK_LIMIT` before the classification loop; use a coarser spacing or a less complex surface for a research probe. The cap bounds this operation count, not elapsed time or memory. Voxel output remains unqualified and does not certify surface fidelity, self-intersection freedom or analysis readiness.

For research diagnostics, the `exact-jacobian` feature also exposes `surface_pair_probe` as an analysis example: `cargo run --release -p gendesign-analysis --features exact-jacobian --example surface_pair_probe -- SURFACE.3mf OBJECT_ID`. It checks triangle pairs using exact integer arithmetic over the inspector’s parsed binary64 coordinates. It refuses degenerate input, excessive coordinate exponent span, more than 100,000 points or triangles, or more than four million sweep visits. A zero intersection count is a diagnostic of those parsed coordinates only; it is not CAD fidelity, a clearance certificate, or analysis admission.

The same research probe supports `--spatial SURFACE.3mf OBJECT_ID` for a bounded spatial hierarchy and `--spatial-budget N SURFACE.3mf OBJECT_ID` for an explicit budget from 1 to 40 million hierarchy/leaf-box checks. The default remains four million; both approaches cap candidate triangle pairs at one million. A work or candidate limit is an incomplete check, not a no-intersection result. The report’s `sweep_visits` field counts hierarchy and leaf-box comparisons for the spatial method.

The optional `exact-jacobian` build feature also exposes a separate `research_surface_pairs` protocol request for an exact parsed-coordinate surface diagnostic. For a running service built with that feature, send an object from the captured-object catalog using the existing `gendesign request SOCKET` command:

```json
{"op":"research_surface_pairs","project_id":"PROJECT_UUID","revision_id":"REVISION_UUID","object_id":2,"work_budget":40000000}
```

The budget must be 1–40,000,000 hierarchy/leaf-box checks; at most one million candidate pairs are allowed. Invalid or exhausted budgets fail rather than returning a no-intersection result. Capabilities expose `research_surface_pairs`, and preflight reports whether the feature is available. The explicit request runs synchronously in its service connection and is not a durable job; its budget does not cap concurrent callers or wall time. The response binds the result to the project, revision, surface, face map and inspected-coordinate digest, but is not authenticated evidence. It does not change preflight blockers or admit analysis. A default build reports the feature unavailable and refuses the request. Live socket and desktop operation have not been exercised in this environment.

In SolidCraft, open **Check captured surface pairs**, find the current capture’s objects, select one, set the maximum box-check budget, and run the check. The panel labels the result historical if the current study or geometry no longer matches its capture and states that a zero count is not qualification. The command `study.research_surface_pairs` also accepts `object_id`, `work_budget`, and an optional explicit historical `revision_id`; use `study.poll` for its asynchronous ticket. The host validates the response identity and non-admission fields. The service must be built with `exact-jacobian`; a default service refuses the operation. Successful checks also create a digest-addressed research record; **Load saved surface checks** retrieves records for the current captured revision. The history timestamp is catalog metadata, and the saved result is not an authenticated or admitted analysis record.

Successful surface-pair requests retain a canonical diagnostic record and return its `record_sha256`. Records are scoped to the project and revision, deduplicated by digest, and limited to 128 distinct records per revision. Retrieve the bounded catalog using:

```json
{"op":"research_surface_pairs_history","project_id":"PROJECT_UUID","revision_id":"REVISION_UUID"}
```

Each entry includes the record, digest, and catalog `recorded_at_ms`. The generic `artifact` operation can retrieve the exact record bytes by digest for the owning project. The record binds the reported surface, face map, object, inspected coordinates and budget; its service version and algorithm label are not a cryptographic proof of the executable or source, and the catalog timestamp is not covered by the record digest. The record is a non-admitting diagnostic, not a portable analysis bundle or proof of CAD fidelity. If storage or publication fails after a blob is staged, an unreferenced blob may remain; automatic reclamation is not established.

### Headless live research socket exercise

The native engine example `live_research_workflow` and `scripts/test-live-research-socket.py` prepare a synthetic cuboid, submit it through the native adapter and Unix socket to a research service and worker, screen its mesh, verify and inspect its exported bundle, and check that the summary and stress field retain their original revision after a later capture. It also saves and reopens the host document, checks the original bundle before and after another capture, and retains revision-status evidence. This is a research integration exercise, not generative design, desktop UI acceptance, measured material calibration, or qualified structural analysis. Earlier attempts were blocked by socket-binding `EPERM`; a fresh run on **2026-10-28 passed** against host snapshot `506f79c0`, as recorded in the [live research receipt](../outputs/upstream-sync/research-20261028/run.json) and [sync notes](upstream-sync-notes.md). The separate desktop lifecycle check used mock outcomes and does not establish interactive research-analysis acceptance.

In a Linux environment that permits Unix sockets, build the integrated host using its locked dependencies, then run the harness with absolute paths. Use a short, new output path to stay within Unix socket path length limits:

```bash
cargo build --offline --locked --release -p gendesign-cli --features exact-jacobian
cargo build --offline --locked --release -p gendesign-analysis \
  --bin gendesign-research-worker --features exact-jacobian
cargo build --offline --locked --manifest-path .work/solidcraft/Cargo.toml \
  -p solidcraft-gendesign-client --example live_research_workflow
python3 scripts/test-live-research-socket.py \
  --cli "$PWD/target/release/gendesign" \
  --worker "$PWD/target/release/gendesign-research-worker" \
  --host "$PWD/.work/solidcraft/target/debug/examples/live_research_workflow" \
  --output /tmp/gendesign-live-research-01
```

Adjust the host executable path if `CARGO_TARGET_DIR` is set. Use the research-enabled CLI and trusted worker built for this project, with the exact-Jacobian feature required by the independent inspection. The runner creates and stops only its own service; it records logs, binary hashes, and a `run.json` on success or `failure.json` on failure. A successful run must be reviewed alongside actual desktop interaction, responsiveness and historical-revision checks before closing S2-09. The synthetic isotropic fixture is not printer data; the separate physical measurement package and qualification gates remain required.

New study definitions and captures require unique load-case names, including support cases. Rename duplicate cases before capturing or starting a new research analysis. Historical revisions remain listable and retain their original data; an ambiguous historical revision cannot be used to start a new research job. This check does not qualify a load or support transfer.

### Desktop research inspection

Save the document before capturing its immutable revision. Saving under a new
document identity after capture invalidates that capture; capture again if the
host reports `CAPTURE_STALE`. In **Inspect research result**, expand the section
and scroll within the study panel to reach field controls and values. Each result
labels its original revision and units; a later capture leaves the original
bundle historical and inspectable.

The [desktop research runner](../scripts/test-desktop-research.py) exercises the
actual app under Xvfb with explicit `--binary`, `--cli`, `--worker`, `--design` and
a new absolute `--output` directory. Use a research-enabled service/worker and the
retained synthetic cuboid design for the declared fixture. The
[verified replay](../outputs/stage2-benchmarks/desktop-scroll-20261028/receipt.json)
covers capture, real solve, responsiveness, reopen, displacement/strain/stress and
exact historical export. Control-channel and screenshot evidence does not replace
manual-user acceptance, CAD qualification or recorded physical calibration.

The native research unit fixture uses explicit `mm` and `m` expressions for the
same physical prism, with identical SI fields at three meshes in the
[unit/refinement receipt](../outputs/stage2-benchmarks/native-unit-refinements-20261028/receipt.json).
Native source/capture coordinates remain millimetres in both cases. This verifies
that expression conversion path; importing arbitrary metre-unit 3MF files remains
unsupported by the current inspector. Numerical solve verification and the
remaining convergence/qualification limits are recorded in the
[S2-07 audit](evidence/stage-2-solve-audit.md).

### Large research inputs and client waits

Full-mesh research preparation (`research_prepare_multi`), rectilinear boundary
derivation (`research_rectilinear_faces`) and multi-case submission
(`research_submit_multi`) use a 180-second response read wait in the CLI and native
client. Other requests and all write waits use 30 seconds. Native requests remain
background work. These are finite IO waits, not total RPC deadlines or changes to
mesh, worker, resource or solve limits. A timed-out submission has an uncertain
outcome: check jobs/status and reuse the same project-scoped idempotency key with
the exact original input and revision. Do not create a new key merely to retry.
The [fine-prism audit](evidence/prism-fine-refinement-20261028.md) retains the
large-input regression and recovery history.

### Source-bound local research package

New runtime creation requires explicit inventory, source-review, build-record and
binary-directory inputs. Retain the actual `exact-jacobian` feature and its optional
dependency chain. Use new destinations for the complete local build/package path:

```bash
python3 scripts/audit-release-dependency-inventory.py --features exact-jacobian --output outputs/NEW_INVENTORY.json
python3 scripts/verify-dependency-sources.py --inventory outputs/NEW_INVENTORY.json --output outputs/NEW_SOURCE_REVIEW
python3 scripts/build-research-runtime.py --output outputs/NEW_BUILD --target-dir .work/NEW_BUILD_TARGET --source-review outputs/NEW_SOURCE_REVIEW
python3 scripts/package-research-runtime.py create outputs/NEW_RUNTIME \
  --inventory outputs/NEW_INVENTORY.json \
  --source-review outputs/NEW_SOURCE_REVIEW \
  --build-receipt outputs/NEW_BUILD/receipt.json \
  --bin-dir .work/NEW_BUILD_TARGET/release
python3 scripts/package-research-runtime.py verify outputs/NEW_RUNTIME
```

Creation refuses changed source/build/binary identities, incomplete feature or
notice coverage, and existing destinations. Verification checks the portable
package's internal records and file bytes; it does not authenticate them. Legacy
schema-1 packages remain inspectable as historical integrity candidates. New
source/build records are required after source changes; do not relabel an old
build receipt. The [runtime audit](evidence/runtime-source-audit-20261028.md)
records the tested Ubuntu 24.04 runtime and the remaining distribution,
reproducibility and qualification limits. No production analysis is admitted.

### Linux executable snapshot scope

ELF research workers and optional ELF launchers use sealed snapshots on Linux.
Their summary records `sealed_elf_snapshot` and worker/launcher hashes, with
`authenticated: false`. The native inspector distinguishes this from legacy
pre-launch path observations. Scripts retain the legacy scope. Failed snapshot or
execute-permission checks fail the attempt; ELF launches do not fall back to a
mutable pathname. This requires executable memfd support and permission under the
kernel policy. It does not authenticate source origin, dynamic libraries or the
host and does not admit engineering analysis. See the
[execution and lifecycle audit](evidence/sealed-worker-launch-20261028.md).

### Container-built runtime records

Packaging also accepts a `container_locked_source_build_completed` record with
an immutable image ID. It requires the compiler's actual `/target/release/NAME`
path and the declared host target directory to agree with the supplied binary.
Do not rewrite container compiler events to claim a host build. Verification
checks these recorded relationships; it does not authenticate the build.

For the retained clean candidate, the build record is
`outputs/stage2-clean-build-20261028/package-build-record/receipt.json` and its
binary directory is `outputs/stage2-clean-build-20261028/builds-fixed/1/target/release`.
Use the same explicit inventory/source-review arguments as the source-bound package
command above and a new destination. The [clean build audit](evidence/clean-runtime-build-20261028.md)
records environment IDs, logs, controls, supported scope and remaining gates.


## Offline analysis contract validation (2026-10-29)

`gendesign validate-analysis-request REQUEST_JSON REVISION_JSON` checks the new
versioned analysis request against the exact supplied immutable revision. It
requires explicit rate/humidity values or null, captured load/support mappings
and a proper material frame. It refuses client admission flags and reports
`analysis_admitted: false` with qualification unevaluated. The command does not
read referenced artifact bytes or submit a job; see the
[contract evidence and limits](evidence/analysis-contracts-20261029.md).


`gendesign check-analysis-inputs REQUEST_JSON REVISION_JSON INPUT_JSON PROFILE_JSON`
additionally verifies the actual input/profile bytes, mesh/case identities and
captured material/process/tensor binding, then runs bounded numerical input checks.
The service's read-only `analysis_check_inputs` operation uses its project-scoped
stored revision with the same checker. Reports keep admission false and list
unverified engineering requirements. Neither operation creates an analysis job;
see [verification and limits](evidence/analysis-input-binding-20261029.md).


## Versioned request/run registration (development, 2026-10-29)

The `analysis_register` protocol operation persists a numerical-verification request
and its exact input/profile byte arrays. It does not start a solver: capabilities
and responses report `versioned_registration_no_execution` and
`execution_available: false`. Engineering-prediction registration is refused until
service-side engineering admission is implemented. Use the generic
`gendesign request SOCKET REQUEST_JSON_FILE` command for these protocol operations.

`analysis_status` takes `project_id` and `run_id`. `analysis_cancel` and
`analysis_retry` additionally require `expected_generation`; stale controls are
refused. History descriptors refer to immutable project-scoped artifacts. A retry
of a cancelled/failed run queues exactly the next generation. These development
operations do not replace the existing research worker commands or establish
engineering validity. See [durability checks and remaining scope](evidence/versioned-analysis-runs-20261029.md).


## Versioned worker/output component (development, 2026-10-29)

`gendesign-analysis-worker INPUT_DIRECTORY NEW_OUTPUT_DIRECTORY` runs an explicit
numerical-verification work order using the selected Rust Hex8 implementation.
`gendesign verify-analysis-output INPUT_DIRECTORY OUTPUT_DIRECTORY NEW_ARTIFACT_DIRECTORY`
checks exact identities and numerical field consistency and stages verified blobs
in a new directory. The input directory contains `work-order.json`, `request.json`,
`revision.json`, `input.json` and `material-profile.json`. The service scheduler and
completed-run publication do not yet invoke this component; engineering-purpose
orders remain refused. See [evidence, commands and remaining scope](evidence/versioned-worker-output-20261029.md).


## Executing versioned numerical queue (development, 2026-10-29)

```sh
gendesign serve-analysis STATE_DIR TRUSTED_ANALYSIS_WORKER TRUSTED_LAUNCHER
```

Use absolute executable paths. The explicit Linux reference configuration seals
both ELF images, checks actual startup image/resource observations, then executes
queued numerical-verification registrations. Plain `serve` retains registration-only
behavior. Capabilities and run responses show whether execution is enabled.

Completed runs retain exact request/run history and result-evidence descriptors;
project-scoped artifact retrieval exposes the verified fields and supervision chain.
Cancel/retry still require the expected generation. Running attempts interrupted by
restart become failed at their existing generation and need explicit retry.
Engineering-prediction requests remain refused and admission stays false. This is
a trusted local worker path, not a sandbox or physical qualification. See
[actual lifecycle evidence and remaining limits](evidence/versioned-supervisor-20261029.md).

### Versioned numerical historical export and offline fields

For a completed versioned numerical run, export exact captured inputs, complete
history and fields into a new directory:

```bash
gendesign analysis-export SOCKET PROJECT_ID RUN_ID NEW_BUNDLE_DIRECTORY
gendesign inspect-analysis-bundle BUNDLE_DIRECTORY
gendesign inspect-analysis-field BUNDLE_DIRECTORY CASE_NAME stress 0
```

Field quantities are `displacement`, `reaction`, `strain` and `stress`; indices
are zero based. Inspection recomputes numerical checks from frozen inputs/fields
and then reports exact values, units, conventions and the mesh entity. The service
and worker can be stopped. A newer capture does not change historical export.
Existing destinations, corrupt/missing/extra blobs and inconsistent rehashed
results are refused. The JSON output retains `analysis_admitted: false` and
`qualification: numerical_consistency_only`.

Export/inspection uses private temporary snapshots and can require several times
the bundle's payload size. On Unix, select a sufficiently large existing scratch
filesystem with `TMPDIR=/path/to/scratch` when necessary. Export bounds and trust
limits are in the [bundle specification](benchmarks/versioned-analysis-bundle.md).
The [actual CLI evidence](evidence/versioned-analysis-export-20261029.md) covers
orthotropic and native-size historical runs. The [native lifecycle evidence](evidence/versioned-native-analysis-20261029.md)
now covers the current desktop integration; qualified engineering admission remains outstanding.

### Native versioned numerical controls

The integrated native host adds **Numerical verification** to the study
panel. It submits an explicit request JSON, frozen input JSON and material-profile
JSON against the current capture. This is numerical verification with unqualified
geometry, boundary transfer and material applicability. It does not enable
engineering-prediction admission.

The saved design retains the selected run's project/study/run IDs and exact
request digest. Refresh its status after reopen, then cancel/retry using the
reported generation. Completed runs export exact historical evidence even after
a newer capture. Bundle and field inspection also work with the service stopped;
values include units and tensor/engineering-shear conventions.

Programmatic commands and asynchronous ticket outcomes are specified in the
[native integration contract](benchmarks/versioned-native-analysis.md). The normal
virtual-filesystem allowances apply. Local service scope is not tenant isolation.
