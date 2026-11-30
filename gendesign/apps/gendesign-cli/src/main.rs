#![forbid(unsafe_code)]
use gendesign_contracts::Request;
mod analysis_contract;
mod calibration;
#[cfg(feature = "exact-jacobian")]
mod exact_research;
mod remote_mesh_screen;
mod research_export;
mod research_field;
mod tensile_fit;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
};

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("generation-worker") {
        return std::process::ExitCode::from(gendesign_topopt::worker::cli(&args[1..]));
    }
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str).unwrap_or("help");
    let arg = |i: usize| {
        args.get(i)
            .map(String::as_str)
            .ok_or_else(|| "Missing argument; run gendesign help".to_string())
    };
    match first {
        "serve" => gendesign_service::serve(
            Path::new(arg(1)?),
            &std::env::current_exe().map_err(|e| e.to_string())?,
        ),
        "serve-analysis" => {
            if args.len() != 4 {
                return Err("usage: gendesign serve-analysis STATE_DIR TRUSTED_ANALYSIS_WORKER TRUSTED_LAUNCHER".into());
            }
            gendesign_service::serve_analysis(
                Path::new(arg(1)?),
                &std::env::current_exe().map_err(|e| e.to_string())?,
                Path::new(arg(2)?),
                Path::new(arg(3)?),
            )
        }
        "serve-research" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign serve-research STATE_DIR TRUSTED_RESEARCH_WORKER".into(),
                );
            }
            gendesign_service::serve_research(
                Path::new(arg(1)?),
                &std::env::current_exe().map_err(|e| e.to_string())?,
                Path::new(arg(2)?),
            )
        }
        "mock-worker" => gendesign_service::mock_worker(
            Path::new(arg(1)?),
            Path::new(arg(2)?),
            arg(3)?.parse().map_err(|_| "Invalid delay")?,
        ),
        "validate-analysis-request" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign validate-analysis-request REQUEST_JSON REVISION_JSON".into(),
                );
            }
            analysis_contract::validate(Path::new(arg(1)?), Path::new(arg(2)?))
        }
        "check-analysis-inputs" => {
            if args.len() != 5 {
                return Err("usage: gendesign check-analysis-inputs REQUEST_JSON REVISION_JSON INPUT_JSON PROFILE_JSON".into());
            }
            analysis_contract::check_inputs([
                Path::new(arg(1)?),
                Path::new(arg(2)?),
                Path::new(arg(3)?),
                Path::new(arg(4)?),
            ])
        }
        "analysis-export" => {
            if args.len() != 5 {
                return Err("usage: gendesign analysis-export SOCKET PROJECT_ID RUN_ID NEW_BUNDLE_DIRECTORY".into());
            }
            let socket = Path::new(arg(1)?);
            let result = gendesign_artifacts::analysis_bundle::export(
                arg(2)?,
                arg(3)?,
                Path::new(arg(4)?),
                |r| gendesign_service::request(socket, &r),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-analysis-field" => {
            if args.len() != 5 {
                return Err("usage: gendesign inspect-analysis-field BUNDLE_DIRECTORY CASE_NAME QUANTITY RECORD_INDEX".into());
            }
            let record = arg(4)?
                .parse::<u64>()
                .map_err(|_| "ANALYSIS_FIELD_RECORD_INVALID")?;
            let result = gendesign_artifacts::analysis_bundle::inspect_field(
                Path::new(arg(1)?),
                arg(2)?,
                arg(3)?,
                record,
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-analysis-bundle" => {
            if args.len() != 2 {
                return Err("usage: gendesign inspect-analysis-bundle BUNDLE_DIRECTORY".into());
            }
            let result = gendesign_artifacts::analysis_bundle::inspect(Path::new(arg(1)?))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "verify-analysis-output" => {
            if args.len() != 4 {
                return Err("usage: gendesign verify-analysis-output INPUT_DIRECTORY OUTPUT_DIRECTORY NEW_ARTIFACT_DIRECTORY".into());
            }
            let destination = Path::new(arg(3)?);
            std::fs::create_dir(destination)
                .map_err(|e| format!("ANALYSIS_VERIFY_DESTINATION: {e}"))?;
            let store = gendesign_artifacts::Store::open(destination)?;
            let checked = gendesign_artifacts::analysis_output::verify_and_import(
                &store,
                Path::new(arg(1)?),
                Path::new(arg(2)?),
            )?;
            println!("{}",serde_json::to_string_pretty(&serde_json::json!({"schema_version":1,"output":checked.output,"cases":checked.cases,"artifacts":checked.artifacts,"analysis_admitted":false,"qualification":"numerical_consistency_only"})).map_err(|e|e.to_string())?);
            Ok(())
        }
        "schemas" => {
            let out = PathBuf::from(arg(1)?);
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            if let Some(s) = gendesign_contracts::schemas().as_object() {
                for (name, schema) in s {
                    std::fs::write(
                        out.join(format!("{name}.schema.json")),
                        serde_json::to_vec_pretty(schema).map_err(|e| e.to_string())?,
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }
        "research-screen-job-mesh" => {
            if args.len() != 5 {
                return Err("usage: gendesign research-screen-job-mesh SOCKET PROJECT_ID JOB_ID TOLERANCE_M".into());
            }
            let tolerance: f64 = arg(4)?
                .parse()
                .map_err(|_| "NEAR_NODES_TOLERANCE_INVALID")?;
            if !tolerance.is_finite() || tolerance <= 0.0 {
                return Err("NEAR_NODES_TOLERANCE_INVALID".into());
            }
            let result = gendesign_service::request(
                Path::new(arg(1)?),
                &Request::ResearchScreenJobMesh {
                    project_id: arg(2)?.into(),
                    job_id: arg(3)?.into(),
                    tolerance_m: tolerance,
                },
            )?;
            let passed = remote_mesh_screen::validate(&result, arg(2)?, arg(3)?, tolerance)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            if !passed {
                return Err("RESEARCH_MESH_SCREEN_NOT_PASSED".into());
            }
            Ok(())
        }
        "research-export" => {
            if args.len() != 5 {
                return Err(
                    "usage: gendesign research-export SOCKET PROJECT_ID JOB_ID OUTPUT_DIRECTORY"
                        .into(),
                );
            }
            let socket = Path::new(arg(1)?);
            let result =
                research_export::export(arg(2)?, arg(3)?, None, Path::new(arg(4)?), |req| {
                    gendesign_service::request(socket, &req)
                })?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-export-with-surface" => {
            if args.len() != 6 {
                return Err("usage: gendesign research-export-with-surface SOCKET PROJECT_ID JOB_ID RECORD_SHA256 OUTPUT_DIRECTORY".into());
            }
            let socket = Path::new(arg(1)?);
            let selected = vec![arg(4)?.to_owned()];
            let result = gendesign_artifacts::research_remote_export::export_with_surface_records(
                arg(2)?,
                arg(3)?,
                None,
                Path::new(arg(5)?),
                &selected,
                |req| gendesign_service::request(socket, &req),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-indexed-voxel-mesh" => {
            if args.len() != 11 || arg(9)? != "--ack-heuristic-unqualified" {
                return Err("usage: gendesign research-indexed-voxel-mesh SOCKET PROJECT_ID REVISION_ID OBJECT_ID MAX_SPACING_M NX NY NZ --ack-heuristic-unqualified OUTPUT_JSON".into());
            }
            let object_id = arg(4)?.parse().map_err(|_| "VOXEL_OBJECT_INVALID")?;
            let spacing = arg(5)?.parse().map_err(|_| "VOXEL_SPACING_INVALID")?;
            let dims = [
                arg(6)?.parse().map_err(|_| "VOXEL_DIMENSIONS_INVALID")?,
                arg(7)?.parse().map_err(|_| "VOXEL_DIMENSIONS_INVALID")?,
                arg(8)?.parse().map_err(|_| "VOXEL_DIMENSIONS_INVALID")?,
            ];
            let result = gendesign_artifacts::research_voxel_client::generate_to_file(
                arg(2)?,
                arg(3)?,
                object_id,
                spacing,
                Some(dims),
                Path::new(arg(10)?),
                |req| gendesign_service::request(Path::new(arg(1)?), req),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-cuboid-mesh" => {
            if args.len() != 9 {
                return Err("usage: gendesign research-cuboid-mesh SOCKET PROJECT_ID REVISION_ID OBJECT_ID NX NY NZ OUTPUT_JSON".into());
            }
            let object_id = arg(4)?.parse().map_err(|_| "CUBOID_OBJECT_INVALID")?;
            let divisions = [
                arg(5)?.parse().map_err(|_| "CUBOID_DIVISIONS_INVALID")?,
                arg(6)?.parse().map_err(|_| "CUBOID_DIVISIONS_INVALID")?,
                arg(7)?.parse().map_err(|_| "CUBOID_DIVISIONS_INVALID")?,
            ];
            let result = gendesign_artifacts::research_cuboid_client::generate_to_file(
                arg(2)?,
                arg(3)?,
                object_id,
                divisions,
                Path::new(arg(8)?),
                |request| gendesign_service::request(Path::new(arg(1)?), request),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-cuboid-mesh-fractions" => {
            if args.len() != 7 {
                return Err("usage: gendesign research-cuboid-mesh-fractions SOCKET PROJECT_ID REVISION_ID OBJECT_ID FRACTIONS_JSON OUTPUT_JSON".into());
            }
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(arg(5)?)
                .map_err(|e| e.to_string())?
                .take(gendesign_contracts::MAX_ARTIFACT as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.is_empty() || bytes.len() > gendesign_contracts::MAX_ARTIFACT {
                return Err("CUBOID_FRACTIONS_INPUT_LIMIT".into());
            }
            let fractions: [Vec<f64>; 3] =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let result =
                gendesign_artifacts::research_cuboid_client::generate_with_fractions_to_file(
                    arg(2)?,
                    arg(3)?,
                    arg(4)?.parse().map_err(|_| "CUBOID_OBJECT_INVALID")?,
                    fractions,
                    Path::new(arg(6)?),
                    |request| gendesign_service::request(Path::new(arg(1)?), request),
                )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-support-footprint" => {
            if args.len() != 6 {
                return Err("usage: gendesign research-support-footprint SOCKET PROJECT_ID REVISION_ID PREPARATION_JSON CASE_NAME".into());
            }
            let result =
                gendesign_artifacts::research_support_footprint_client::inspect_preparation_file(
                    arg(2)?,
                    arg(3)?,
                    Path::new(arg(4)?),
                    arg(5)?,
                    |request| gendesign_service::request(Path::new(arg(1)?), request),
                )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-rectilinear-faces" => {
            if args.len() != 6 {
                return Err("usage: gendesign research-rectilinear-faces SOCKET PROJECT_ID REVISION_ID CASE_NAME MESH_JSON".into());
            }
            let report = gendesign_artifacts::research_rectilinear_client::derive(
                arg(2)?,
                arg(3)?,
                arg(4)?,
                Path::new(arg(5)?),
                |request| gendesign_service::request(Path::new(arg(1)?), request),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-prepare-cuboid" => {
            if args.len() != 7 {
                return Err("usage: gendesign research-prepare-cuboid SOCKET PROJECT_ID REVISION_ID MESH_JSON SPEC_JSON OUTPUT_JSON".into());
            }
            let spec = gendesign_artifacts::research_cuboid_prepare::read_spec(Path::new(arg(5)?))?;
            let result = gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
                arg(2)?,
                arg(3)?,
                Path::new(arg(4)?),
                spec,
                Path::new(arg(6)?),
                |req| gendesign_service::request(Path::new(arg(1)?), req),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-prepare" => {
            if args.len() != 6 {
                return Err("usage: gendesign research-prepare SOCKET PROJECT_ID REVISION_ID PREPARATION_JSON OUTPUT_JSON".into());
            }
            let preparation =
                gendesign_artifacts::research_prepare_client::read_preparation(Path::new(arg(4)?))?;
            let result = gendesign_artifacts::research_prepare_client::prepare_to_file(
                arg(2)?,
                arg(3)?,
                preparation,
                Path::new(arg(5)?),
                |req| gendesign_service::request(Path::new(arg(1)?), req),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "research-submit" => {
            if args.len() != 6 {
                return Err("usage: gendesign research-submit SOCKET PROJECT_ID REVISION_ID IDEMPOTENCY_KEY INPUT_JSON".into());
            }
            let mut input = Vec::new();
            std::fs::File::open(arg(5)?)
                .map_err(|e| e.to_string())?
                .take(gendesign_contracts::MAX_ARTIFACT as u64 + 1)
                .read_to_end(&mut input)
                .map_err(|e| e.to_string())?;
            if input.is_empty() || input.len() > gendesign_contracts::MAX_ARTIFACT {
                return Err("RESEARCH_INPUT_LIMIT".into());
            }
            let req = Request::ResearchSubmitMulti {
                project_id: arg(2)?.into(),
                revision_id: arg(3)?.into(),
                idempotency_key: arg(4)?.into(),
                input,
            };
            let result = gendesign_service::request(Path::new(arg(1)?), &req)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "calibration-register" => {
            if args.len() != 6 {
                return Err("usage: gendesign calibration-register SOCKET PROJECT_ID REVISION_ID DATASET_JSON RAW_DIRECTORY".into());
            }
            let req = calibration::registration(
                arg(2)?,
                arg(3)?,
                Path::new(arg(4)?),
                Path::new(arg(5)?),
            )?;
            let result = gendesign_service::request(Path::new(arg(1)?), &req)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "calibration-check-material-claims" => {
            if args.len() != 3 {
                return Err("usage: gendesign calibration-check-material-claims CALIBRATION_EXPORT DRAFT_JSON".into());
            }
            let result =
                calibration::check_material_claims(Path::new(arg(1)?), Path::new(arg(2)?))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "calibration-check" => {
            if args.len() != 3 {
                return Err("usage: gendesign calibration-check DATASET_JSON RAW_DIRECTORY".into());
            }
            let project = gendesign_contracts::id();
            let revision = gendesign_contracts::id();
            let req = calibration::registration(
                &project,
                &revision,
                Path::new(arg(1)?),
                Path::new(arg(2)?),
            )?;
            if let Request::CalibrationRegister { dataset, raw, .. } = req {
                let unique_raw_files = dataset
                    .specimens
                    .iter()
                    .map(|s| &s.measurement.digest)
                    .chain(
                        dataset
                            .additional_streams
                            .iter()
                            .map(|s| &s.measurement.digest),
                    )
                    .collect::<std::collections::BTreeSet<_>>()
                    .len();
                println!(
                    "{}",
                    serde_json::json!({"dataset_id":dataset.dataset_id,"dataset_schema_version":dataset.schema_version,"specimen_count":dataset.specimens.len(),"additional_stream_count":dataset.additional_streams.len(),"unique_raw_files":unique_raw_files,"supporting_documents":dataset.supporting_documents.len(),"reference_provenance_present":dataset.supporting_documents.iter().any(|d| d.role == "reference_provenance_json"),"mapping_consistency_checked":dataset.mapping_scheme.is_some(),"total_uploaded_files":raw.len(),"status":"locally_checked_unverified","calibration_ready":false,"limitations":["process identity against revision not checked","source and measurements not authenticated","additional stream association and synchronization are caller claims","no material calibration or applicability decision"]})
                );
                Ok(())
            } else {
                Err("CALIBRATION_REQUEST_INVALID".into())
            }
        }
        "calibration-fit-tensile" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign calibration-fit-tensile NORMALIZED_JSON RAW_FILE".into(),
                );
            }
            let report = tensile_fit::fit_tensile(Path::new(arg(1)?), Path::new(arg(2)?))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "calibration-fit-shear" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign calibration-fit-shear NORMALIZED_JSON RAW_FILE".into(),
                );
            }
            let report = tensile_fit::fit_shear(Path::new(arg(1)?), Path::new(arg(2)?))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "calibration-export" => {
            if args.len() != 5 {
                return Err("usage: gendesign calibration-export SOCKET PROJECT_ID DATASET_ID OUTPUT_DIRECTORY".into());
            }
            let socket = Path::new(arg(1)?);
            let report = gendesign_artifacts::calibration_export::export(
                arg(2)?,
                arg(3)?,
                Path::new(arg(4)?),
                |req| gendesign_service::request(socket, &req),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-calibration-export" => {
            if args.len() != 2 {
                return Err("usage: gendesign inspect-calibration-export OUTPUT_DIRECTORY".into());
            }
            let report = gendesign_artifacts::calibration_export::verify(Path::new(arg(1)?))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "calibration-process" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign calibration-process EXPORT_DIRECTORY OUTPUT_FILE".into(),
                );
            }
            let root = Path::new(arg(1)?);
            let mut bytes = Vec::new();
            std::fs::File::open(root.join("manifest.json"))
                .map_err(|e| e.to_string())?
                .take(gendesign_contracts::MAX_ARTIFACT as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > gendesign_contracts::MAX_ARTIFACT {
                return Err("EXPORT_MANIFEST_LIMIT".into());
            }
            let manifest: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            gendesign_artifacts::verify_manifest(root, &manifest)?;
            let revision: gendesign_contracts::Revision =
                serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
            let process = gendesign_contracts::canonical(&revision.study.process_profile)?;
            if process.len() > 65_536 {
                return Err("CALIBRATION_PROCESS_LIMIT".into());
            }
            let mut output = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(arg(2)?)
                .map_err(|e| e.to_string())?;
            output.write_all(&process).map_err(|e| e.to_string())?;
            println!(
                "{}",
                serde_json::json!({"project_id":revision.study.project_id,"revision_id":revision.revision_id,"process_sha256":gendesign_contracts::digest(&process),"status":"export_integrity_checked_not_authenticated"})
            );
            Ok(())
        }
        "request" => {
            let socket = Path::new(arg(1)?);
            let mut text = String::new();
            if let Some(path) = args.get(2) {
                text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            } else {
                std::io::stdin()
                    .take(gendesign_contracts::MAX_REQUEST as u64 + 1)
                    .read_to_string(&mut text)
                    .map_err(|e| e.to_string())?;
            }
            let req: Request = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let result = gendesign_service::request(socket, &req)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "export" => {
            let req = Request::Export {
                project_id: arg(2)?.into(),
                candidate_id: arg(3)?.into(),
            };
            let bundle = gendesign_service::request(Path::new(arg(1)?), &req)?;
            gendesign_artifacts::write_bundle(Path::new(arg(4)?), bundle)
        }
        "screen-nonshared-cell-boxes" => {
            if args.len() != 2 {
                return Err("usage: gendesign screen-nonshared-cell-boxes MESH_JSON".into());
            }
            let raw = gendesign_analysis::worker_input::read_file(
                Path::new(arg(1)?),
                gendesign_contracts::MAX_ARTIFACT as u64,
                "NONSHARED_BOX_INPUT_LIMIT",
            )?;
            let mesh: gendesign_analysis::fem::HexMesh =
                serde_json::from_slice(&raw).map_err(|_| "NONSHARED_BOX_MESH_INVALID")?;
            let report = gendesign_analysis::nonshared_cell_boxes::inspect(&mesh)?;
            let result = serde_json::json!({"schema_version":1,"input_sha256":gendesign_contracts::digest(&raw),"mesh_sha256":gendesign_contracts::digest(&gendesign_contracts::canonical(&mesh)?),"result":report,"analysis_admitted":false,"qualification":"research_only_unqualified","limitations":["overlapping boxes are inconclusive, not evidence of intersecting cells","shared-node cell pairs and cell self-injectivity are not screened","no CAD correspondence, boundary transfer or material qualification"]});
            println!(
                "{}",
                serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        #[cfg(feature = "exact-jacobian")]
        "screen-research-mesh" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign screen-research-mesh MESH_JSON NEAR_NODE_TOLERANCE_M".into(),
                );
            }
            let tolerance: f64 = arg(2)?
                .parse()
                .map_err(|_| "NEAR_NODES_TOLERANCE_INVALID")?;
            let mut raw = Vec::new();
            std::fs::File::open(arg(1)?)
                .map_err(|e| e.to_string())?
                .take(gendesign_contracts::MAX_ARTIFACT as u64 + 1)
                .read_to_end(&mut raw)
                .map_err(|e| e.to_string())?;
            let report = exact_research::inspect_mesh(&raw, tolerance)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            exact_research::validate_status(&report)
        }
        #[cfg(feature = "exact-jacobian")]
        "inspect-research-jacobian" => {
            if !(2..=3).contains(&args.len()) {
                return Err("usage: gendesign inspect-research-jacobian BUNDLE_DIRECTORY [NEAR_NODE_TOLERANCE_M]".into());
            }
            let tolerance = args
                .get(2)
                .map(|x| {
                    x.parse::<f64>()
                        .map_err(|_| "invalid near-node tolerance".to_string())
                })
                .transpose()?;
            let report = exact_research::inspect(Path::new(arg(1)?), tolerance)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            exact_research::validate_status(&report)?;
            Ok(())
        }
        "inspect-export" => {
            let root = Path::new(arg(1)?);
            let m: serde_json::Value = serde_json::from_slice(
                &std::fs::read(root.join("manifest.json")).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            gendesign_artifacts::verify_manifest(root, &m)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-research-cuboid-chain" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign inspect-research-cuboid-chain BUNDLE_DIRECTORY OBJECT_ID"
                        .into(),
                );
            }
            let object_id = arg(2)?
                .parse::<u64>()
                .map_err(|_| "RESEARCH_OBJECT_INVALID")?;
            let report =
                gendesign_service::inspect_cuboid_boundary_chain(Path::new(arg(1)?), object_id)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-research-boundary-replay" => {
            if args.len() != 2 {
                return Err(
                    "usage: gendesign inspect-research-boundary-replay BUNDLE_DIRECTORY".into(),
                );
            }
            let report = gendesign_service::replay_research_boundaries(Path::new(arg(1)?))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "export-research-integration-vtu" => {
            if args.len() != 5 {
                return Err("usage: gendesign export-research-integration-vtu BUNDLE_DIRECTORY CASE_ID stress|strain NEW_OUTPUT_VTU".into());
            }
            let report = gendesign_artifacts::research_inspection::export_integration_vtu(
                Path::new(arg(1)?),
                arg(2)?,
                arg(3)?,
                Path::new(arg(4)?),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "export-research-displacement-vtu" => {
            if args.len() != 4 {
                return Err("usage: gendesign export-research-displacement-vtu BUNDLE_DIRECTORY CASE_ID NEW_OUTPUT_VTU".into());
            }
            let report = gendesign_artifacts::research_inspection::export_displacement_vtu(
                Path::new(arg(1)?),
                arg(2)?,
                Path::new(arg(3)?),
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-research-field" => {
            if args.len() != 5 {
                return Err("usage: gendesign inspect-research-field BUNDLE_DIRECTORY CASE_ID QUANTITY RECORD_INDEX".into());
            }
            let index = arg(4)?.parse::<u64>().map_err(|_| "invalid record index")?;
            let report = research_field::inspect(Path::new(arg(1)?), arg(2)?, arg(3)?, index)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-research-stress-extrema" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign inspect-research-stress-extrema BUNDLE_DIRECTORY CASE_ID"
                        .into(),
                );
            }
            let report = research_field::stress_extrema(Path::new(arg(1)?), arg(2)?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-research-displacement-extrema" => {
            if args.len() != 3 {
                return Err("usage: gendesign inspect-research-displacement-extrema BUNDLE_DIRECTORY CASE_ID".into());
            }
            let report = research_field::displacement_extrema(Path::new(arg(1)?), arg(2)?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-research-material" => {
            if args.len() != 2 {
                return Err("usage: gendesign inspect-research-material BUNDLE_DIRECTORY".into());
            }
            let report =
                gendesign_artifacts::research_material_inspection::inspect(Path::new(arg(1)?))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-research-cuboid" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign inspect-research-cuboid BUNDLE_DIRECTORY OBJECT_ID".into(),
                );
            }
            let object_id = arg(2)?
                .parse::<u64>()
                .map_err(|_| "RESEARCH_OBJECT_INVALID")?;
            let report = gendesign_artifacts::research_inspection::cuboid_partition(
                Path::new(arg(1)?),
                object_id,
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "inspect-research-summary" => {
            if args.len() != 3 {
                return Err(
                    "usage: gendesign inspect-research-summary BUNDLE_DIRECTORY CASE_ID".into(),
                );
            }
            let report = research_field::summary(Path::new(arg(1)?), arg(2)?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "screen-research-equilibrium" => {
            if args.len() != 5 {
                return Err("usage: gendesign screen-research-equilibrium BUNDLE_DIRECTORY CASE_ID FORCE_LIMIT_N MOMENT_LIMIT_NM".into());
            }
            let force = arg(3)?
                .parse::<f64>()
                .map_err(|_| "EQUILIBRIUM_LIMIT_INVALID")?;
            let moment = arg(4)?
                .parse::<f64>()
                .map_err(|_| "EQUILIBRIUM_LIMIT_INVALID")?;
            let report = gendesign_artifacts::research_inspection::equilibrium_screen(
                Path::new(arg(1)?),
                arg(2)?,
                force,
                moment,
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
            );
            Ok(())
        }
        "generate" => gendesign_topopt::run::cli(&args[1..]),
        "check-part" => gendesign_topopt::check::cli(&args[1..]),
        "orient-sweep" => gendesign_topopt::sweep::orient_cli(&args[1..]),
        "variants" => gendesign_topopt::sweep::variants_cli(&args[1..]),
        "material-tune-beam" => gendesign_topopt::material::tune_beam_cli(&args[1..]),
        "help" | "--help" | "-h" => {
            println!(
                "gendesign serve STATE_DIR\ngendesign serve-research STATE_DIR TRUSTED_RESEARCH_WORKER\ngendesign serve-analysis STATE_DIR TRUSTED_ANALYSIS_WORKER TRUSTED_LAUNCHER\ngendesign request SOCKET [REQUEST_JSON_FILE]  # else JSON on stdin\ngendesign calibration-register SOCKET PROJECT_ID REVISION_ID DATASET_JSON RAW_DIRECTORY\ngendesign calibration-check DATASET_JSON RAW_DIRECTORY\ngendesign calibration-check-material-claims CALIBRATION_EXPORT DRAFT_JSON\ngendesign calibration-fit-tensile NORMALIZED_JSON RAW_FILE\ngendesign calibration-fit-shear NORMALIZED_JSON RAW_FILE\ngendesign calibration-process EXPORT_DIRECTORY OUTPUT_FILE\ngendesign calibration-export SOCKET PROJECT_ID DATASET_ID OUTPUT_DIRECTORY\ngendesign inspect-calibration-export OUTPUT_DIRECTORY\ngendesign research-indexed-voxel-mesh SOCKET PROJECT_ID REVISION_ID OBJECT_ID MAX_SPACING_M NX NY NZ --ack-heuristic-unqualified OUTPUT_JSON\ngendesign research-cuboid-mesh SOCKET PROJECT_ID REVISION_ID OBJECT_ID NX NY NZ OUTPUT_JSON\ngendesign research-cuboid-mesh-fractions SOCKET PROJECT_ID REVISION_ID OBJECT_ID FRACTIONS_JSON OUTPUT_JSON\ngendesign research-rectilinear-faces SOCKET PROJECT_ID REVISION_ID CASE_NAME MESH_JSON\ngendesign research-support-footprint SOCKET PROJECT_ID REVISION_ID PREPARATION_JSON CASE_NAME\ngendesign research-prepare-cuboid SOCKET PROJECT_ID REVISION_ID MESH_JSON SPEC_JSON OUTPUT_JSON\ngendesign research-prepare SOCKET PROJECT_ID REVISION_ID PREPARATION_JSON OUTPUT_JSON\ngendesign research-submit SOCKET PROJECT_ID REVISION_ID IDEMPOTENCY_KEY INPUT_JSON\ngendesign research-screen-job-mesh SOCKET PROJECT_ID JOB_ID TOLERANCE_M\ngendesign research-export SOCKET PROJECT_ID JOB_ID OUTPUT_DIRECTORY\ngendesign research-export-with-surface SOCKET PROJECT_ID JOB_ID RECORD_SHA256 OUTPUT_DIRECTORY\ngendesign export SOCKET PROJECT_ID CANDIDATE_ID OUTPUT_DIR\ngendesign inspect-export OUTPUT_DIR\ngendesign schemas OUTPUT_DIR\ngendesign validate-analysis-request REQUEST_JSON REVISION_JSON\ngendesign check-analysis-inputs REQUEST_JSON REVISION_JSON INPUT_JSON PROFILE_JSON\ngendesign verify-analysis-output INPUT_DIRECTORY OUTPUT_DIRECTORY NEW_ARTIFACT_DIRECTORY\ngendesign analysis-export SOCKET PROJECT_ID RUN_ID NEW_BUNDLE_DIRECTORY\ngendesign inspect-analysis-bundle BUNDLE_DIRECTORY\ngendesign inspect-analysis-field BUNDLE_DIRECTORY CASE_NAME QUANTITY RECORD_INDEX\ngendesign inspect-research-boundary-replay BUNDLE_DIRECTORY\ngendesign inspect-research-cuboid-chain BUNDLE_DIRECTORY OBJECT_ID\ngendesign export-research-displacement-vtu BUNDLE_DIRECTORY CASE_ID NEW_OUTPUT_VTU\ngendesign export-research-integration-vtu BUNDLE_DIRECTORY CASE_ID stress|strain NEW_OUTPUT_VTU\ngendesign inspect-research-field BUNDLE_DIRECTORY CASE_ID QUANTITY RECORD_INDEX\ngendesign inspect-research-cuboid BUNDLE_DIRECTORY OBJECT_ID\ngendesign inspect-research-summary BUNDLE_DIRECTORY CASE_ID\ngendesign screen-research-equilibrium BUNDLE_DIRECTORY CASE_ID FORCE_LIMIT_N MOMENT_LIMIT_NM\ngendesign inspect-research-material BUNDLE_DIRECTORY\ngendesign inspect-research-displacement-extrema BUNDLE_DIRECTORY CASE_ID\ngendesign inspect-research-stress-extrema BUNDLE_DIRECTORY CASE_ID\ngendesign screen-research-mesh MESH_JSON NEAR_NODE_TOLERANCE_M  # requires exact-jacobian feature\ngendesign inspect-research-jacobian BUNDLE_DIRECTORY [NEAR_NODE_TOLERANCE_M]  # requires exact-jacobian feature\ngendesign generation-worker WORK_DIR  # M4 one-shot generation worker the service starts; see crates/topopt/src/worker.rs\ngendesign generate --spec SPEC_JSON --out DIR [--threads N] [--solver jacobi|gmg|auto|cuda] [--quiet]  # Stage 3 topology optimization of box or mesh-body specs (mesh bodies: STL and 3MF at CAD accuracy, gated by the strength check); report.json has the strength verdict and a printability report; see crates/topopt/SPEC.md\ngendesign check-part --spec SPEC_JSON --part PART_STL --out DIR [--frame part|printer] [--z-shift MM] [--threads N] [--solver jacobi|gmg|auto|cuda] [--quiet]  # strength reanalysis and printability report of an existing part; writes check.json, exits non-zero if the strength check fails\ngendesign orient-sweep --spec SPEC_JSON --out DIR [--candidates +X,-X,+Y,-Y,+Z,-Z] [--bed-face REGION] [--screen-voxel-mm H] [--screen-iterations N] [--overhang spec|off|on|on:ANGLE] [--run-top N | --run-winner] [--threads N] [--solver jacobi|gmg|auto|cuda] [--progress] [--quiet]  # rank print orientations by a coarse screen run each (print time, overhang, interlayer SF, strength, bed contact, horizontal holes), optionally full-run the top N and recommend by full-run score (no clear winner when the best two are within 0.5 points); writes orient-sweep.json/.md\ngendesign variants --spec SPEC_JSON --out DIR --vf 0.10,0.15,0.20 [--overhang spec|off|on|on:ANGLE|both] [--strengthen] [--threads N] [--solver jacobi|gmg|auto|cuda] [--progress] [--quiet]  # one generate per volume fraction (and overhang setting), then a gallery: index.html, index.md, variants.json\ngendesign material-tune-beam --input BEAM_JSON --out PRESET_JSON  # fit E from cantilever (load, deflection) pairs; writes a kitchen_table_tuned preset for \"material\": {{\"file\": ...}}"
            );
            Ok(())
        }
        _ => Err(format!(
            "Unknown or unavailable command: {first}; run gendesign help"
        )),
    }
}
