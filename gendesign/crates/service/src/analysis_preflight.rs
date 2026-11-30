//! Read-only, deliberately non-admitting Stage 2 inspection of a captured revision.
use gendesign_analysis::{
    OrthotropicElastic,
    geometry::{SurfaceInspection, inspect_3mf, inspect_planar_region},
    profile::AnalysisProfile,
};
use gendesign_artifacts::Store;
use gendesign_contracts::{RegionRole, Revision, canonical, digest};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Explicit, bounded follow-up to preflight; it never changes admission.
#[cfg(feature = "exact-jacobian")]
pub fn surface_pairs(
    store: &Store,
    revision: &Revision,
    object_id: u64,
    work_budget: u64,
) -> Result<Value, String> {
    let budget = usize::try_from(work_budget).map_err(|_| "SURFACE_PAIR_BUDGET_INVALID")?;
    if !(1..=40_000_000).contains(&budget) {
        return Err("SURFACE_PAIR_BUDGET_INVALID".into());
    }
    let map: Value = serde_json::from_slice(&store.read(&revision.face_map.digest)?)
        .map_err(|_| "FACE_MAP_INVALID")?;
    let bindings = map["bindings"].as_array().ok_or("FACE_MAP_INVALID")?;
    if !bindings
        .iter()
        .any(|b| b["object_id"].as_u64() == Some(object_id) && b["exact"] == true)
    {
        return Err("RESEARCH_OBJECT_NOT_BOUND".into());
    }
    let surface = inspect_3mf(&store.read(&revision.surface.digest)?, object_id, 1e-9)?;
    let inspection = serde_json::to_vec(&surface).map_err(|e| e.to_string())?;
    let report =
        gendesign_analysis::surface_intersections::inspect_spatial_with_budget(&surface, budget)?;
    Ok(
        json!({"schema_version":1,"project_id":revision.study.project_id,"revision_id":revision.revision_id,
        "source_surface_sha256":revision.surface.digest,"face_map_sha256":revision.face_map.digest,
        "object_id":object_id,"inspection_sha256":digest(&inspection),"work_budget":work_budget,
        "diagnostic":report,"analysis_admitted":false,"qualification":"research_only_unqualified",
        "limitations":["parsed tessellation only; native CAD fidelity and clearance are not established",
        "diagnostic is not an admission decision or authenticated evidence"]}),
    )
}

impl super::Service {
    /// Recompute and atomically attach a digest-addressed, non-admitting record.
    pub(crate) fn record_surface_pairs(
        &self,
        revision: &Revision,
        object_id: u64,
        work_budget: u64,
    ) -> Result<Value, String> {
        let mut result = surface_pairs(&self.store, revision, object_id, work_budget)?;
        let record = json!({"schema_version":1,"kind":"research_surface_pair_diagnostic",
            "algorithm":"exact_dyadic_surface_pairs_v1","service_version":env!("CARGO_PKG_VERSION"),
            "weld_tolerance_m":1e-9,"result":result});
        let bytes = canonical(&record)?;
        let record_hash = digest(&bytes);
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(super::err)?;
        let project = &revision.study.project_id;
        let existing: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM surface_pair_records WHERE project=?1 AND revision=?2 AND digest=?3",
                params![project, revision.revision_id, record_hash],
                |row| row.get(0),
            )
            .optional()
            .map_err(super::err)?;
        if existing.is_none() {
            let count: u64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM surface_pair_records WHERE project=?1 AND revision=?2",
                    params![project, revision.revision_id],
                    |row| row.get(0),
                )
                .map_err(super::err)?;
            if count >= 128 {
                return Err("SURFACE_PAIR_RECORD_LIMIT".into());
            }
        }
        let artifact =
            self.store
                .put("research_surface_pair_record", "application/json", &bytes)?;
        if existing.is_none() {
            tx.execute("INSERT INTO surface_pair_records(project,revision,digest,created) VALUES(?1,?2,?3,?4)",params![project,revision.revision_id,artifact.digest,super::now()]).map_err(super::err)?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO refs(project,digest) VALUES(?1,?2)",
            params![project, artifact.digest],
        )
        .map_err(super::err)?;
        tx.commit().map_err(super::err)?;
        result
            .as_object_mut()
            .ok_or("SURFACE_PAIR_RESPONSE_INVALID")?
            .insert("record_sha256".into(), json!(artifact.digest));
        Ok(result)
    }

    pub(crate) fn surface_pair_history(
        &self,
        project: &str,
        revision_id: &str,
    ) -> Result<Value, String> {
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let db = self.db()?;
        let mut query = db.prepare("SELECT digest,created FROM surface_pair_records WHERE project=?1 AND revision=?2 ORDER BY created DESC,digest ASC LIMIT 129").map_err(super::err)?;
        let digests = query
            .query_map(params![project, revision_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?))
            })
            .map_err(super::err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(super::err)?;
        if digests.len() > 128 {
            return Err("SURFACE_PAIR_RECORD_LIMIT".into());
        }
        let mut records = Vec::new();
        for (hash, recorded_at_ms) in digests {
            let bytes = self.store.read(&hash)?;
            let record: Value =
                serde_json::from_slice(&bytes).map_err(|_| "SURFACE_PAIR_RECORD_CORRUPT")?;
            if record["schema_version"] != 1
                || record["kind"] != "research_surface_pair_diagnostic"
                || record["algorithm"] != "exact_dyadic_surface_pairs_v1"
                || record["result"]["project_id"] != project
                || record["result"]["revision_id"] != revision_id
                || record["result"]["source_surface_sha256"] != revision.surface.digest
                || record["result"]["face_map_sha256"] != revision.face_map.digest
                || record["result"]["analysis_admitted"] != false
            {
                return Err("SURFACE_PAIR_RECORD_CORRUPT".into());
            }
            records.push(
                json!({"record_sha256":hash,"recorded_at_ms":recorded_at_ms,"record":record}),
            );
        }
        Ok(
            json!({"schema_version":1,"project_id":project,"revision_id":revision_id,"analysis_admitted":false,"qualification":"research_only_unqualified","records":records}),
        )
    }
}

#[cfg(not(feature = "exact-jacobian"))]
pub fn surface_pairs(
    _store: &Store,
    _revision: &Revision,
    _object_id: u64,
    _work_budget: u64,
) -> Result<Value, String> {
    Err("SURFACE_PAIR_FEATURE_DISABLED".into())
}

pub fn inspect(
    store: &Store,
    revision: &Revision,
    material_to_part: [[f64; 3]; 3],
) -> Result<Value, String> {
    // Validate the supplied frame without using this synthetic tensor as a
    // material prediction or supplying a fallback material.
    let frame_check = OrthotropicElastic {
        young_moduli_pa: [1.; 3],
        shear_moduli_pa: [1.; 3],
        poisson_ratios: [0.; 3],
        material_to_part,
    };
    frame_check.part_stiffness()?;
    let surface_bytes = store.read(&revision.surface.digest)?;
    let map: Value = serde_json::from_slice(&store.read(&revision.face_map.digest)?)
        .map_err(|_| "FACE_MAP_INVALID")?;
    let bindings = map["bindings"].as_array().ok_or("FACE_MAP_INVALID")?;
    let mut inspections: BTreeMap<u64, Result<SurfaceInspection, String>> = BTreeMap::new();
    let mut regions = Vec::new();
    let mut blockers = vec![
        "BACKEND_NOT_QUALIFIED".to_string(),
        "SURFACE_SELF_INTERSECTION_NOT_CHECKED".into(),
        "MESH_AND_BOUNDARY_TRANSFER_NOT_QUALIFIED".into(),
    ];
    let mut has_load = false;
    let mut has_support = false;
    for region in &revision.study.regions {
        if region.role == RegionRole::Load {
            has_load = true;
        }
        if region.role == RegionRole::Support {
            has_support = true;
        }
        let matches: Vec<_> = bindings
            .iter()
            .filter(|b| {
                b["body"].as_str() == Some(&region.body) && b["face"].as_str() == Some(&region.face)
            })
            .collect();
        if matches.len() != 1 || matches[0]["exact"].as_bool() != Some(true) {
            blockers.push("REGION_AMBIGUOUS".into());
            regions.push(
                json!({"name":region.name,"status":"unresolved","reason":"REGION_AMBIGUOUS"}),
            );
            continue;
        }
        let b = matches[0];
        let object = b["object_id"].as_u64().ok_or("FACE_MAP_INVALID")?;
        let tag = b["face_index"].as_u64().ok_or("FACE_MAP_INVALID")?;
        let area = b["area_mm2"].as_f64().ok_or("FACE_MAP_INVALID")? * 1e-6;
        let surface = inspections
            .entry(object)
            .or_insert_with(|| inspect_3mf(&surface_bytes, object, 1e-9));
        match surface {
            Ok(s)=>match inspect_planar_region(s,tag,area,0.01,1e-6){
                Ok(p)=>regions.push(json!({"name":region.name,"role":region.role,"status":"partial_surface_check_passed","object_id":object,"face_index":tag,"source_area_m2":p.source_area_m2,"source_area_basis":"captured_face_map_estimate_unqualified","surface_area_m2":p.area_m2,"relative_area_difference":p.relative_area_difference,"centroid_m":p.centroid_m,"normal":p.normal,"max_plane_deviation_m":p.max_plane_deviation_m})),
                Err(e)=>{blockers.push("REGION_GEOMETRY_UNQUALIFIED".into());regions.push(json!({"name":region.name,"role":region.role,"status":"not_qualified","reason":e}));}
            },
            Err(e)=>{blockers.push("SURFACE_INSPECTION_FAILED".into());regions.push(json!({"name":region.name,"role":region.role,"status":"not_qualified","reason":e}));}
        }
    }
    if !has_load {
        blockers.push("LOAD_REGION_MISSING".into());
    }
    if !has_support {
        blockers.push("SUPPORT_REGION_MISSING".into());
    }
    let process = canonical(&revision.study.process_profile)?;
    let material = match &revision.study.material_card {
        Some(card) => {
            let profile = AnalysisProfile {
                schema_version: 1,
                material_card: card.clone(),
                material_to_part,
                process_sha256: digest(&process),
                calibration: None,
            };
            match profile.assess(
                &process,
                None,
                revision.study.service_temperature_k,
                revision.study.load_duration_s,
            ) {
                Ok(a) => {
                    blockers.push("CALIBRATION_NOT_QUALIFIED".into());
                    json!({"status":"syntactically_checked","assessment":a})
                }
                Err(e) => {
                    blockers.push("MATERIAL_INVALID".into());
                    json!({"status":"not_qualified","reason":e})
                }
            }
        }
        None => {
            blockers.push("MATERIAL_MISSING".into());
            json!({"status":"missing"})
        }
    };
    blockers.sort();
    blockers.dedup();
    Ok(
        json!({"schema_version":1,"revision_id":revision.revision_id,"surface_sha256":revision.surface.digest,"face_map_sha256":revision.face_map.digest,"process_sha256":digest(&process),"analysis_available":false,"admitted":false,"surface_pair_diagnostic_available":cfg!(feature = "exact-jacobian"),"status":"experimental_preflight_only","face_map_area_status":"approximate_unqualified","scope":"planar-face preliminary checks using approximate captured face-map areas, not self-intersection, volume mesh or engineering validation","regions":regions,"material":material,"blockers":blockers}),
    )
}
