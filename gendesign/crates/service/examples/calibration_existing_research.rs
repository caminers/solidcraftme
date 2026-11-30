//! Synthetic in-process bridge: register calibration against an existing research revision.
use gendesign_contracts::calibration::CalibrationDataset;
use gendesign_service::Service;
use std::{collections::BTreeMap, env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let state = PathBuf::from(args.next().ok_or("state required")?);
    let bundle = PathBuf::from(args.next().ok_or("research bundle required")?);
    let package = PathBuf::from(args.next().ok_or("calibration package required")?);
    let destination = PathBuf::from(args.next().ok_or("new destination required")?);
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    let revision: gendesign_contracts::Revision =
        serde_json::from_value(verified["revision"].clone()).map_err(|e| e.to_string())?;
    let dataset: CalibrationDataset =
        serde_json::from_slice(&fs::read(package.join("dataset.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let mut raw = BTreeMap::new();
    for digest in dataset
        .specimens
        .iter()
        .map(|s| &s.measurement.digest)
        .chain(
            dataset
                .additional_streams
                .iter()
                .map(|s| &s.measurement.digest),
        )
        .chain(dataset.supporting_documents.iter().map(|d| &d.digest))
    {
        raw.insert(
            digest.clone(),
            fs::read(package.join("raw").join(digest)).map_err(|e| e.to_string())?,
        );
    }
    let service = Service::open(&state)?;
    let record = service.calibration_register(
        &revision.study.project_id,
        &revision.revision_id,
        &dataset,
        &raw,
    )?;
    if record["calibration_ready"] != false {
        return Err("UNEXPECTED_ADMISSION".into());
    }
    let result = gendesign_artifacts::calibration_export::export(
        &revision.study.project_id,
        &dataset.dataset_id,
        &destination,
        |r| service.handle(r),
    )?;
    if result["revision_id"] != revision.revision_id || result["calibration_ready"] != false {
        return Err("EXPORT_IDENTITY_INVALID".into());
    }
    println!(
        "{}",
        serde_json::to_string(&result).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
