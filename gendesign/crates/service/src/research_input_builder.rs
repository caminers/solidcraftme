//! Assemble a replayable research input from explicit captured-boundary requests.
//! Preparation does not submit work or qualify CAD, material, or analysis.
use super::{Result, Service, err};
use crate::{ResearchPlanarRequest, ResearchPlanarSupportRequest};
use gendesign_analysis::{
    OrthotropicElastic,
    multicase::{HexStudy, NamedHexCase},
};
use gendesign_contracts::{ResearchPreparation, canonical, digest};
use serde_json::{Value, json};

/// One research analysis case, with separate captured load and support requests.
pub struct ResearchPreparedCase {
    pub name: String,
    pub load: ResearchPlanarRequest,
    pub support: ResearchPlanarSupportRequest,
}

impl Service {
    /// Convert the bounded shared-mesh wire format and return non-admitting input.
    pub fn research_prepare_multi(
        &self,
        project: &str,
        revision_id: &str,
        preparation: ResearchPreparation,
    ) -> Result<Value> {
        if preparation.schema_version != 1
            || preparation.cases.is_empty()
            || preparation.cases.len() > 64
        {
            return Err("RESEARCH_PREPARATION_INVALID".into());
        }
        if let Some(policy) = &preparation.mesh_screen_policy {
            let mesh = gendesign_analysis::fem::HexMesh {
                nodes_m: preparation.mesh.nodes_m.clone(),
                cells: preparation.mesh.cells.clone(),
            };
            gendesign_analysis::mesh_policy::enforce(&mesh, policy)?;
        }
        let mesh = serde_json::to_value(&preparation.mesh).map_err(err)?;
        let mesh_len = canonical(&mesh)?.len();
        if mesh_len
            .checked_mul(preparation.cases.len())
            .and_then(|n| n.checked_mul(2))
            .is_none_or(|n| n > 64 * 1024 * 1024)
        {
            return Err("RESEARCH_PREPARATION_LIMIT".into());
        }
        let material: OrthotropicElastic =
            serde_json::from_value(preparation.material).map_err(err)?;
        let mut cases = Vec::with_capacity(preparation.cases.len());
        for case in preparation.cases {
            let expand = |mut v: Value| -> Result<Value> {
                let object = v
                    .as_object_mut()
                    .ok_or("RESEARCH_PREPARATION_REQUEST_INVALID")?;
                if object.contains_key("mesh") || object.contains_key("mesh_ref_sha256") {
                    return Err("RESEARCH_PREPARATION_MESH_AMBIGUOUS".into());
                }
                object.insert("mesh".into(), mesh.clone());
                Ok(v)
            };
            cases.push(ResearchPreparedCase {
                name: case.name,
                load: serde_json::from_value(expand(case.load)?).map_err(err)?,
                support: serde_json::from_value(expand(case.support)?).map_err(err)?,
            });
        }
        let revision = self.revision(project, revision_id)?;
        let material_comparison =
            gendesign_artifacts::research_material_inspection::compare_captured_material(
                &revision, &material,
            )?;
        let bytes = self.prepare_research_multi_input(project, revision_id, material, cases)?;
        let mut input: Value = serde_json::from_slice(&bytes).map_err(err)?;
        if let Some(policy) = preparation.mesh_screen_policy {
            input["mesh_screen_policy"] = serde_json::to_value(policy).map_err(err)?;
        }
        let bytes = canonical(&input)?;
        if bytes.len() > gendesign_contracts::MAX_ARTIFACT {
            return Err("RESEARCH_INPUT_LIMIT".into());
        }
        Ok(
            json!({"project_id":project,"revision_id":revision_id,"input_sha256":digest(&bytes),"input":input,"material_comparison":material_comparison,"analysis_admitted":false,"qualification":"research_only_unqualified","status":"research_input_prepared"}),
        )
    }
    /// Produce canonical, replayable input bytes without queuing or admitting a solve.
    /// Each request contains its explicit mesh and the caller's screening policies.
    pub fn prepare_research_multi_input(
        &self,
        project: &str,
        revision_id: &str,
        material: OrthotropicElastic,
        cases: Vec<ResearchPreparedCase>,
    ) -> Result<Vec<u8>> {
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        if cases.is_empty() || cases.len() > 64 {
            return Err("MULTICASE_COUNT_INVALID".into());
        }
        material.local_stiffness()?;
        let mesh = cases[0].load.mesh.clone();
        let mesh_hash = digest(&canonical(&mesh)?);
        let mut prepared_cases = Vec::with_capacity(cases.len());
        let mut evidence = Vec::with_capacity(cases.len());
        for case in cases {
            if digest(&canonical(&case.load.mesh)?) != mesh_hash
                || digest(&canonical(&case.support.mesh)?) != mesh_hash
            {
                return Err("RESEARCH_PREPARATION_MESH_MISMATCH".into());
            }
            let load = self.research_captured_planar_transfer(project, revision_id, &case.load)?;
            let support =
                self.research_captured_planar_support(project, revision_id, &case.support)?;
            if load.mesh_sha256 != mesh_hash
                || support.mesh_sha256 != mesh_hash
                || load.face_map_sha256 != revision.face_map.digest
                || support.face_map_sha256 != revision.face_map.digest
                || load.analysis_admitted
                || support.analysis_admitted
            {
                return Err("RESEARCH_PREPARATION_IDENTITY_MISMATCH".into());
            }
            let compact = |request: Value| -> Result<Value> {
                let mut value = request;
                let object = value
                    .as_object_mut()
                    .ok_or("RESEARCH_PREPARATION_REQUEST_INVALID")?;
                object.remove("mesh");
                object.insert("mesh_ref_sha256".into(), json!(mesh_hash));
                Ok(value)
            };
            let load_request = compact(serde_json::to_value(&case.load).map_err(err)?)?;
            let support_request = compact(serde_json::to_value(&case.support).map_err(err)?)?;
            let forces = load.captured.transfer.forces;
            let constraints = support.constraints;
            evidence.push(json!({"case_name":case.name,"load_case_name":load.load_case_name,"support_case_name":support.support_case_name,
                "face_map_sha256":load.face_map_sha256,"mesh_sha256":mesh_hash,"load_mesh_faces_sha256":load.mesh_faces_sha256,"support_mesh_faces_sha256":support.mesh_faces_sha256,
                "load_request_sha256":digest(&canonical(&load_request)?),"support_request_sha256":digest(&canonical(&support_request)?),
                "forces_sha256":digest(&canonical(&forces)?),"constraints_sha256":digest(&canonical(&constraints)?),
                "load_source_triangle_coverage":load.captured.transfer.source_triangle_coverage,"support_source_triangle_coverage":support.coverage.source_triangle_coverage,
                "load_request":load_request,"support_request":support_request}));
            prepared_cases.push(NamedHexCase {
                name: case.name,
                constraints,
                forces,
            });
        }
        let study = HexStudy {
            schema_version: 1,
            mesh,
            material,
            cases: prepared_cases,
        };
        study.validate_identity()?;
        let input = json!({"schema_version":1,"revision_id":revision.revision_id,"source_surface_sha256":revision.surface.digest,
            "process_sha256":digest(&canonical(&revision.study.process_profile)?),"experimental_unqualified":true,"boundary_evidence":evidence,"study":study});
        let parsed: Vec<gendesign_contracts::research_boundary::BoundaryEvidence> =
            serde_json::from_value(input["boundary_evidence"].clone()).map_err(err)?;
        gendesign_contracts::research_boundary::validate_boundary_evidence(
            &parsed,
            &input["study"],
        )?;
        let bytes = canonical(&input)?;
        if bytes.len() > gendesign_contracts::MAX_ARTIFACT {
            return Err("RESEARCH_INPUT_LIMIT".into());
        }
        Ok(bytes)
    }
}
