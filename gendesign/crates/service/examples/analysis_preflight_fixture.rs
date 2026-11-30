//! Exercise service admission on an existing exact Stage 1 export, without sockets.
use gendesign_contracts::{Capture, Request, Revision, Upload};
use gendesign_service::Service;
use std::{env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let root = PathBuf::from(a.next().ok_or("export directory required")?);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let revision: Revision =
        serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
    let c = Capture {
        study: revision.study,
        host_commit: revision.host_commit,
        source: Upload {
            media_type: "application/vnd.solidcraft+json".into(),
            bytes: fs::read(root.join("source.solidcraft")).map_err(|e| e.to_string())?,
        },
        surface: Upload {
            media_type: "model/3mf".into(),
            bytes: fs::read(root.join("engineering-surface.3mf")).map_err(|e| e.to_string())?,
        },
        face_map: serde_json::from_slice(
            &fs::read(root.join("face-map.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?,
        geometry_fingerprint: revision.geometry_fingerprint,
        source_units: revision.source_units,
        source_to_analysis_scale: revision.source_to_analysis_scale,
    };
    let project = c.study.project_id.clone();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(dir.path())?;
    let result = service.handle(Request::Capture {
        capture: Box::new(c),
    })?;
    let id = result["revision_id"]
        .as_str()
        .ok_or("revision missing")?
        .to_string();
    let report = service.handle(Request::AnalysisPreflight {
        project_id: project,
        revision_id: id,
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    })?;
    if report["admitted"] != false || report["analysis_available"] != false {
        return Err("PREMATURE_ADMISSION".into());
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
