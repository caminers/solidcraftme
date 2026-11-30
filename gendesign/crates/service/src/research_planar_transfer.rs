//! Internal captured-study load transfer; this is not an admission endpoint.
use super::{Result, Service, err};
use gendesign_analysis::{
    fem::{Constraint, HexMesh},
    planar_overlap::{
        CapturedPlanarRequest, CapturedPlanarResult, PlanarNodeFootprint,
        captured_planar_node_distances, captured_planar_node_footprint,
        integrate_captured_planar_overlap,
    },
};
use gendesign_contracts::{MAX_ARTIFACT, RegionRole, Study, VERSION, canonical, digest};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchPlanarRequest {
    pub schema_version: u32,
    /// Explicit mesh and faces are not automatically derived from the capture.
    pub mesh: HexMesh,
    pub mesh_faces: Vec<[usize; 4]>,
    pub load_case_name: String,
    pub surface_weld_tolerance_m: f64,
    pub plane_origin_m: [f64; 3],
    pub plane_u: [f64; 3],
    pub plane_v: [f64; 3],
    pub plane_tolerance_m: f64,
    pub moment_origin_m: [f64; 3],
    /// Optional caller-selected screening limits; not engineering qualification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_policy: Option<ResearchLoadTransferPolicy>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchLoadTransferPolicy {
    pub max_force_mismatch_n: f64,
    pub max_moment_mismatch_nm: f64,
    pub max_uncovered_source_fraction: f64,
    pub max_excess_mesh_fraction: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_uncovered_source_triangle_fraction: Option<f64>,
    /// Maximum uncovered share of each supplied target face, if requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_uncovered_face_fraction: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchPlanarResult {
    pub revision_id: String,
    pub face_map_sha256: String,
    pub mesh_sha256: String,
    pub mesh_faces_sha256: String,
    pub transfer_request_sha256: String,
    pub load_case_name: String,
    pub region_name: String,
    pub body_name: String,
    pub face_name: String,
    pub analysis_admitted: bool,
    pub qualification: String,
    pub evidence_scope: Value,
    pub captured: CapturedPlanarResult,
    /// Present only when caller-selected limits were requested and met.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_policy_status: Option<String>,
}

struct Resolved<'a> {
    region: &'a gendesign_contracts::Region,
    load: &'a gendesign_contracts::LoadCase,
    object: u64,
    face: u64,
}

fn resolve_binding<'a>(study: &'a Study, map: &Value, name: &str) -> Result<Resolved<'a>> {
    let mut matches = study.load_cases.iter().filter(|l| l.name == name);
    let load = matches.next().ok_or("RESEARCH_LOAD_CASE_MISSING")?;
    if matches.next().is_some() {
        return Err("RESEARCH_LOAD_CASE_AMBIGUOUS".into());
    }
    let region = study
        .regions
        .iter()
        .find(|r| r.name == load.region)
        .ok_or("RESEARCH_REGION_MISSING")?;
    let bindings = map["bindings"]
        .as_array()
        .ok_or("RESEARCH_FACE_MAP_INVALID")?;
    let mut selected = bindings.iter().filter(|v| {
        v["body"].as_str() == Some(region.body.as_str())
            && v["face"].as_str() == Some(region.face.as_str())
    });
    let binding = selected.next().ok_or("RESEARCH_FACE_BINDING_MISSING")?;
    if selected.next().is_some() || binding["exact"] != true {
        return Err("RESEARCH_FACE_BINDING_AMBIGUOUS".into());
    }
    Ok(Resolved {
        region,
        load,
        object: binding["object_id"]
            .as_u64()
            .ok_or("RESEARCH_FACE_MAP_INVALID")?,
        face: binding["face_index"]
            .as_u64()
            .ok_or("RESEARCH_FACE_MAP_INVALID")?,
    })
}

fn resolve<'a>(study: &'a Study, map: &Value, name: &str) -> Result<Resolved<'a>> {
    let selected = resolve_binding(study, map, name)?;
    if selected.region.role != RegionRole::Load
        || selected.load.fixed_dofs.iter().any(|v| *v)
        || selected.load.force_n.iter().all(|v| *v == 0.)
    {
        return Err("RESEARCH_LOAD_CASE_UNSUPPORTED".into());
    }
    Ok(selected)
}

fn resolve_support<'a>(study: &'a Study, map: &Value, name: &str) -> Result<Resolved<'a>> {
    let selected = resolve_binding(study, map, name)?;
    if selected.region.role != RegionRole::Support
        || !selected.load.fixed_dofs.iter().any(|v| *v)
        || selected.load.force_n.iter().any(|v| *v != 0.)
    {
        return Err("RESEARCH_SUPPORT_CASE_UNSUPPORTED".into());
    }
    Ok(selected)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchPlanarSupportRequest {
    pub schema_version: u32,
    pub mesh: HexMesh,
    pub mesh_faces: Vec<[usize; 4]>,
    pub support_case_name: String,
    pub surface_weld_tolerance_m: f64,
    pub plane_origin_m: [f64; 3],
    pub plane_u: [f64; 3],
    pub plane_v: [f64; 3],
    pub plane_tolerance_m: f64,
    /// Optional research screening thresholds; these do not qualify CAD geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_policy: Option<ResearchSupportCoveragePolicy>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchSupportCoveragePolicy {
    pub max_uncovered_source_fraction: f64,
    pub max_excess_mesh_fraction: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_uncovered_source_triangle_fraction: Option<f64>,
    pub max_uncovered_face_fraction: f64,
    /// Maximum planar node-to-captured-triangle distance, in metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_node_distance_m: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResearchSupportCoverage {
    pub source_surface_sha256: String,
    pub source_object_id: u64,
    pub source_face_index: u64,
    pub source_triangle_count: usize,
    pub max_weld_displacement_m: f64,
    pub self_intersections_checked: bool,
    pub source_area_m2: f64,
    pub mesh_area_m2: f64,
    pub overlap_area_m2: f64,
    pub excess_mesh_area_m2: f64,
    pub excess_mesh_fraction: f64,
    pub face_coverage: Vec<gendesign_analysis::planar_overlap::PlanarFaceCoverage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_triangle_coverage:
        Vec<gendesign_analysis::planar_overlap::PlanarSourceTriangleCoverage>,
    pub uncovered_fraction: f64,
    pub source_candidate_pairs_checked: usize,
    pub mesh_candidate_pairs_checked: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResearchPlanarSupportResult {
    pub revision_id: String,
    pub face_map_sha256: String,
    pub mesh_sha256: String,
    pub mesh_faces_sha256: String,
    pub support_request_sha256: String,
    pub support_case_name: String,
    pub region_name: String,
    pub body_name: String,
    pub face_name: String,
    pub fixed_dofs: [bool; 3],
    pub constraints: Vec<Constraint>,
    pub coverage: ResearchSupportCoverage,
    /// Whether caller-supplied floating-point screening limits were applied.
    pub coverage_policy_status: String,
    pub node_footprint: Option<PlanarNodeFootprint>,
    pub analysis_admitted: bool,
    pub qualification: String,
    pub evidence_scope: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResearchRectilinearFaceResult {
    pub project_id: String,
    pub revision_id: String,
    pub face_map_sha256: String,
    pub mesh_sha256: String,
    pub case_name: String,
    pub region_name: String,
    pub boundary: gendesign_analysis::rectilinear::RectilinearTaggedFaces,
    pub analysis_admitted: bool,
    pub qualification: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResearchCuboidMeshResult {
    pub project_id: String,
    pub revision_id: String,
    pub source_surface_sha256: String,
    pub face_map_sha256: String,
    pub object_id: u64,
    pub divisions: [usize; 3],
    pub mesh_sha256: String,
    pub mesh: HexMesh,
    /// Classification of the parsed tessellation only; no CAD admission.
    pub tessellation_partition: String,
    pub analysis_admitted: bool,
    pub qualification: String,
}

fn validate_support_coverage(
    faces: &[gendesign_analysis::planar_overlap::PlanarFaceCoverage],
) -> Result<()> {
    if faces.iter().any(|face| face.overlap_area_m2 <= 0.) {
        return Err("RESEARCH_SUPPORT_FACE_DISJOINT".into());
    }
    Ok(())
}

// Overlap integration uses floating-point polygon clipping. Permit its existing
// relative rounding allowance, but never treat materially impossible coverage
// as a passing policy result.
const COVERAGE_ROUNDING: f64 = 1e-8;

fn valid_coverage_fraction(value: f64) -> bool {
    value.is_finite() && (-COVERAGE_ROUNDING..=1.0 + COVERAGE_ROUNDING).contains(&value)
}

fn check_source_triangles(
    limit: Option<f64>,
    triangles: &[gendesign_analysis::planar_overlap::PlanarSourceTriangleCoverage],
    invalid: &str,
    exceeded: &str,
) -> Result<()> {
    let Some(limit) = limit else {
        return Ok(());
    };
    if !limit.is_finite() || !(0.0..=1.0).contains(&limit) || triangles.is_empty() {
        return Err(invalid.into());
    }
    for (index, triangle) in triangles.iter().enumerate() {
        if triangle.triangle_index != index
            || !triangle.source_area_m2.is_finite()
            || triangle.source_area_m2 <= 0.0
            || !triangle.overlap_area_m2.is_finite()
            || triangle.overlap_area_m2 < 0.0
            || triangle.overlap_area_m2 > triangle.source_area_m2 * (1.0 + 1e-8)
        {
            return Err(invalid.into());
        }
        let missing = ((triangle.source_area_m2 - triangle.overlap_area_m2)
            / triangle.source_area_m2)
            .max(0.0);
        if missing > limit {
            return Err(exceeded.into());
        }
    }
    Ok(())
}

fn check_support_policy(
    policy: &ResearchSupportCoveragePolicy,
    source_uncovered: f64,
    mesh_excess: f64,
    faces: &[gendesign_analysis::planar_overlap::PlanarFaceCoverage],
    triangles: &[gendesign_analysis::planar_overlap::PlanarSourceTriangleCoverage],
) -> Result<()> {
    check_source_triangles(
        policy.max_uncovered_source_triangle_fraction,
        triangles,
        "RESEARCH_SUPPORT_SOURCE_TRIANGLE_INVALID",
        "RESEARCH_SUPPORT_SOURCE_TRIANGLE_COVERAGE_EXCEEDED",
    )?;
    if policy
        .max_node_distance_m
        .is_some_and(|x| !x.is_finite() || !(0.0..=1e-3).contains(&x))
    {
        return Err("RESEARCH_SUPPORT_POLICY_INVALID".into());
    }
    if [
        policy.max_uncovered_source_fraction,
        policy.max_excess_mesh_fraction,
        policy.max_uncovered_face_fraction,
    ]
    .iter()
    .any(|x| !x.is_finite() || !(0.0..=1.0).contains(x))
    {
        return Err("RESEARCH_SUPPORT_POLICY_INVALID".into());
    }
    if !valid_coverage_fraction(source_uncovered)
        || !valid_coverage_fraction(mesh_excess)
        || source_uncovered > policy.max_uncovered_source_fraction
        || mesh_excess > policy.max_excess_mesh_fraction
    {
        return Err("RESEARCH_SUPPORT_COVERAGE_EXCEEDED".into());
    }
    for face in faces {
        if !face.mesh_area_m2.is_finite()
            || face.mesh_area_m2 <= 0.0
            || !face.overlap_area_m2.is_finite()
            || face.overlap_area_m2 < 0.0
            || face.overlap_area_m2 > face.mesh_area_m2 * (1.0 + COVERAGE_ROUNDING)
        {
            return Err("RESEARCH_SUPPORT_COVERAGE_INVALID".into());
        }
        let missing = ((face.mesh_area_m2 - face.overlap_area_m2) / face.mesh_area_m2).max(0.0);
        if missing > policy.max_uncovered_face_fraction {
            return Err("RESEARCH_SUPPORT_FACE_COVERAGE_EXCEEDED".into());
        }
    }
    Ok(())
}

fn validate_load_policy(policy: &ResearchLoadTransferPolicy) -> Result<()> {
    if [policy.max_force_mismatch_n, policy.max_moment_mismatch_nm]
        .iter()
        .any(|v| !v.is_finite() || *v < 0.0)
        || [
            policy.max_uncovered_source_fraction,
            policy.max_excess_mesh_fraction,
        ]
        .iter()
        .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        || policy
            .max_uncovered_face_fraction
            .is_some_and(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
    {
        return Err("RESEARCH_LOAD_POLICY_INVALID".into());
    }
    Ok(())
}

fn check_load_policy(
    policy: &ResearchLoadTransferPolicy,
    transfer: &gendesign_analysis::planar_overlap::PlanarOverlapResult,
) -> Result<()> {
    validate_load_policy(policy)?;
    check_source_triangles(
        policy.max_uncovered_source_triangle_fraction,
        &transfer.source_triangle_coverage,
        "RESEARCH_LOAD_SOURCE_TRIANGLE_INVALID",
        "RESEARCH_LOAD_SOURCE_TRIANGLE_COVERAGE_EXCEEDED",
    )?;
    let force = (0..3).fold(0.0_f64, |n, i| {
        n.hypot(transfer.source_force_n[i] - transfer.transferred_force_n[i])
    });
    let moment = (0..3).fold(0.0_f64, |n, i| {
        n.hypot(transfer.source_moment_nm[i] - transfer.transferred_moment_nm[i])
    });
    if !force.is_finite()
        || !moment.is_finite()
        || !valid_coverage_fraction(transfer.uncovered_fraction)
        || !valid_coverage_fraction(transfer.excess_mesh_fraction)
        || force > policy.max_force_mismatch_n
        || moment > policy.max_moment_mismatch_nm
        || transfer.uncovered_fraction > policy.max_uncovered_source_fraction
        || transfer.excess_mesh_fraction > policy.max_excess_mesh_fraction
    {
        return Err("RESEARCH_LOAD_POLICY_EXCEEDED".into());
    }
    if let Some(limit) = policy.max_uncovered_face_fraction {
        for face in &transfer.face_coverage {
            if !face.mesh_area_m2.is_finite()
                || face.mesh_area_m2 <= 0.0
                || !face.overlap_area_m2.is_finite()
                || face.overlap_area_m2 < 0.0
                || face.overlap_area_m2 > face.mesh_area_m2 * (1.0 + COVERAGE_ROUNDING)
            {
                return Err("RESEARCH_LOAD_FACE_COVERAGE_INVALID".into());
            }
            let missing = ((face.mesh_area_m2 - face.overlap_area_m2) / face.mesh_area_m2).max(0.0);
            if missing > limit {
                return Err("RESEARCH_LOAD_FACE_COVERAGE_EXCEEDED".into());
            }
        }
    }
    Ok(())
}

fn support_constraints(faces: &[[usize; 4]], fixed: [bool; 3]) -> Vec<Constraint> {
    let nodes: std::collections::BTreeSet<_> = faces.iter().flatten().copied().collect();
    nodes
        .into_iter()
        .flat_map(|node| {
            (0..3).filter_map(move |axis| {
                fixed[axis].then_some(Constraint {
                    node,
                    axis,
                    displacement_m: 0.,
                })
            })
        })
        .collect()
}

impl Service {
    /// Enumerate captured exact bindings without claiming geometry qualification.
    pub fn research_captured_objects(&self, project: &str, revision_id: &str) -> Result<Value> {
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let map: Value =
            serde_json::from_slice(&self.store.read(&revision.face_map.digest)?).map_err(err)?;
        let bindings = map["bindings"]
            .as_array()
            .ok_or("RESEARCH_FACE_MAP_INVALID")?;
        let mut objects =
            std::collections::BTreeMap::<u64, (std::collections::BTreeSet<String>, usize)>::new();
        for binding in bindings.iter().filter(|b| b["exact"] == true) {
            let object = binding["object_id"]
                .as_u64()
                .ok_or("RESEARCH_FACE_MAP_INVALID")?;
            let body = binding["body"]
                .as_str()
                .filter(|v| !v.is_empty() && v.len() <= 1024)
                .ok_or("RESEARCH_FACE_MAP_INVALID")?;
            let entry = objects.entry(object).or_default();
            entry.0.insert(body.to_owned());
            entry.1 += 1;
        }
        let objects: Vec<Value> = objects.into_iter().map(|(object_id, (bodies, binding_count))| serde_json::json!({"object_id":object_id,"bodies":bodies,"binding_count":binding_count})).collect();
        Ok(
            serde_json::json!({"schema_version":VERSION,"project_id":project,"revision_id":revision.revision_id,"face_map_sha256":revision.face_map.digest,"source_surface_sha256":revision.surface.digest,"objects":objects,"status":"captured_object_catalog","analysis_admitted":false,"qualification":"research_only_unqualified"}),
        )
    }
    /// Generate a non-admitting mesh from a project-owned captured cuboid.
    pub fn research_cuboid_mesh(
        &self,
        project: &str,
        revision_id: &str,
        object_id: u64,
        divisions: [usize; 3],
    ) -> Result<ResearchCuboidMeshResult> {
        self.research_cuboid_mesh_impl(project, revision_id, object_id, divisions, None)
    }
    pub fn research_cuboid_mesh_with_fractions(
        &self,
        project: &str,
        revision_id: &str,
        object_id: u64,
        fractions: &[Vec<f64>; 3],
    ) -> Result<ResearchCuboidMeshResult> {
        let divisions = fractions.each_ref().map(|v| v.len().saturating_sub(1));
        self.research_cuboid_mesh_impl(project, revision_id, object_id, divisions, Some(fractions))
    }
    fn research_cuboid_mesh_impl(
        &self,
        project: &str,
        revision_id: &str,
        object_id: u64,
        divisions: [usize; 3],
        fractions: Option<&[Vec<f64>; 3]>,
    ) -> Result<ResearchCuboidMeshResult> {
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let map: Value =
            serde_json::from_slice(&self.store.read(&revision.face_map.digest)?).map_err(err)?;
        let bindings = map["bindings"]
            .as_array()
            .ok_or("RESEARCH_FACE_MAP_INVALID")?;
        if !bindings
            .iter()
            .any(|b| b["object_id"].as_u64() == Some(object_id) && b["exact"] == true)
        {
            return Err("RESEARCH_OBJECT_NOT_BOUND".into());
        }
        let surface = self.store.read(&revision.surface.digest)?;
        let mesh = if let Some(fractions) = fractions {
            gendesign_analysis::rectilinear::generate_cuboid_with_fractions(
                &surface, object_id, fractions,
            )?
        } else {
            gendesign_analysis::rectilinear::generate_cuboid(&surface, object_id, divisions)?
        };
        let mesh_bytes = canonical(&mesh)?;
        if mesh_bytes.len() > MAX_ARTIFACT {
            return Err("RESEARCH_RECTILINEAR_INPUT_LIMIT".into());
        }
        Ok(ResearchCuboidMeshResult {
            project_id: project.into(),
            revision_id: revision.revision_id,
            source_surface_sha256: revision.surface.digest,
            face_map_sha256: revision.face_map.digest,
            object_id,
            divisions,
            mesh_sha256: digest(&mesh_bytes),
            mesh,
            tessellation_partition: gendesign_analysis::rectilinear::CUBOID_TESSELLATION_PARTITION
                .into(),
            analysis_admitted: false,
            qualification: "research_only_unqualified".into(),
        })
    }
    /// Produce a bounded, non-admitting approximation; no CAD or boundary fidelity is asserted.
    pub fn research_voxel_mesh(
        &self,
        project: &str,
        revision_id: &str,
        object_id: u64,
        max_spacing_m: f64,
        experimental_unqualified: bool,
    ) -> Result<Value> {
        self.research_voxel_mesh_impl(
            project,
            revision_id,
            object_id,
            (max_spacing_m, None),
            experimental_unqualified,
            false,
        )
    }
    pub fn research_voxel_mesh_indexed(
        &self,
        project: &str,
        revision_id: &str,
        object_id: u64,
        grid: (f64, Option<[usize; 3]>),
        experimental_unqualified: bool,
        heuristic_index_acknowledged: bool,
    ) -> Result<Value> {
        if !heuristic_index_acknowledged {
            return Err("RESEARCH_VOXEL_HEURISTIC_ACK_REQUIRED".into());
        }
        self.research_voxel_mesh_impl(
            project,
            revision_id,
            object_id,
            grid,
            experimental_unqualified,
            true,
        )
    }
    fn research_voxel_mesh_impl(
        &self,
        project: &str,
        revision_id: &str,
        object_id: u64,
        grid: (f64, Option<[usize; 3]>),
        experimental_unqualified: bool,
        indexed: bool,
    ) -> Result<Value> {
        let (max_spacing_m, grid_dimensions) = grid;
        if !experimental_unqualified {
            return Err("RESEARCH_VOXEL_OPT_IN_REQUIRED".into());
        }
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let map: Value =
            serde_json::from_slice(&self.store.read(&revision.face_map.digest)?).map_err(err)?;
        if !map["bindings"]
            .as_array()
            .ok_or("RESEARCH_FACE_MAP_INVALID")?
            .iter()
            .any(|b| b["object_id"].as_u64() == Some(object_id) && b["exact"] == true)
        {
            return Err("RESEARCH_OBJECT_NOT_BOUND".into());
        }
        let surface_bytes = self.store.read(&revision.surface.digest)?;
        let surface = gendesign_analysis::geometry::inspect_3mf(&surface_bytes, object_id, 1e-9)?;
        let (output, index_diagnostics) = if indexed {
            let (mesh, diagnostics) = if let Some(dimensions) = grid_dimensions {
                gendesign_analysis::voxel::voxelize_experimental_indexed_with_dimensions(
                    &surface,
                    max_spacing_m,
                    dimensions,
                )?
            } else {
                gendesign_analysis::voxel::voxelize_experimental_indexed(&surface, max_spacing_m)?
            };
            (mesh, Some(diagnostics))
        } else {
            (
                gendesign_analysis::voxel::voxelize_experimental(&surface, max_spacing_m)?,
                None,
            )
        };
        let bytes = canonical(&output.mesh)?;
        if bytes.len() > MAX_ARTIFACT {
            return Err("RESEARCH_VOXEL_INPUT_LIMIT".into());
        }
        let topology = gendesign_analysis::mesh_topology::inspect(&output.mesh)?;
        Ok(
            serde_json::json!({"schema_version":VERSION,"project_id":project,"revision_id":revision.revision_id,"object_id":object_id,"source_surface_sha256":revision.surface.digest,"face_map_sha256":revision.face_map.digest,"max_spacing_m":max_spacing_m,"requested_grid_dimensions":grid_dimensions,"mesh_sha256":digest(&bytes),"voxel":output,"index_diagnostics":index_diagnostics,"topology":topology,"analysis_admitted":false,"qualification":"research_only_unqualified","status":"approximate_center_classified_voxel_mesh"}),
        )
    }
    /// Derive mesh quads for a captured study boundary in the cuboid research case.
    pub fn research_rectilinear_faces(
        &self,
        project: &str,
        revision_id: &str,
        mesh: &HexMesh,
        case_name: &str,
    ) -> Result<ResearchRectilinearFaceResult> {
        if mesh.nodes_m.len() > 135_000 || mesh.cells.len() > 120_000 {
            return Err("RESEARCH_RECTILINEAR_INPUT_LIMIT".into());
        }
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let mesh_bytes = canonical(mesh)?;
        if mesh_bytes.len() > MAX_ARTIFACT {
            return Err("RESEARCH_RECTILINEAR_INPUT_LIMIT".into());
        }
        let map: Value =
            serde_json::from_slice(&self.store.read(&revision.face_map.digest)?).map_err(err)?;
        let selected = resolve_binding(&revision.study, &map, case_name)?;
        match selected.region.role {
            RegionRole::Load => {
                resolve(&revision.study, &map, case_name)?;
            }
            RegionRole::Support => {
                resolve_support(&revision.study, &map, case_name)?;
            }
            _ => return Err("RESEARCH_BOUNDARY_ROLE_UNSUPPORTED".into()),
        }
        let boundary = gendesign_analysis::rectilinear::tagged_boundary(
            mesh,
            &self.store.read(&revision.surface.digest)?,
            selected.object,
            selected.face,
        )?;
        if boundary.mesh_faces.len() > 100_000 {
            return Err("RESEARCH_RECTILINEAR_INPUT_LIMIT".into());
        }
        Ok(ResearchRectilinearFaceResult {
            project_id: project.into(),
            revision_id: revision.revision_id,
            face_map_sha256: revision.face_map.digest,
            mesh_sha256: digest(&mesh_bytes),
            case_name: case_name.into(),
            region_name: selected.region.name.clone(),
            boundary,
            analysis_admitted: false,
            qualification: "research_only_unqualified".into(),
        })
    }
    /// Return bounded planar node distances without claiming an acceptable support.
    pub fn research_support_node_footprint(
        &self,
        project: &str,
        revision_id: &str,
        request: &ResearchPlanarSupportRequest,
    ) -> Result<Value> {
        if request.coverage_policy.is_some() {
            return Err("FOOTPRINT_POLICY_NOT_ALLOWED".into());
        }
        // This validates project, captured binding, selected exterior faces and overlap.
        let checked = self.research_captured_planar_support(project, revision_id, request)?;
        let revision = self.revision(project, revision_id)?;
        let map: Value =
            serde_json::from_slice(&self.store.read(&revision.face_map.digest)?).map_err(err)?;
        let selected = resolve_support(&revision.study, &map, &request.support_case_name)?;
        let probe = CapturedPlanarRequest {
            expected_surface_sha256: revision.surface.digest.clone(),
            source_object_id: selected.object,
            source_face_index: selected.face,
            surface_weld_tolerance_m: request.surface_weld_tolerance_m,
            mesh_faces: request.mesh_faces.clone(),
            plane_origin_m: request.plane_origin_m,
            plane_u: request.plane_u,
            plane_v: request.plane_v,
            plane_tolerance_m: request.plane_tolerance_m,
            resultant_n: [1., 0., 0.],
            moment_origin_m: request.plane_origin_m,
        };
        let detailed = captured_planar_node_distances(
            &request.mesh,
            &self.store.read(&revision.surface.digest)?,
            &probe,
        )?;
        let result = serde_json::json!({"schema_version":VERSION,"project_id":project,"revision_id":revision.revision_id,"source_surface_sha256":revision.surface.digest,"face_map_sha256":revision.face_map.digest,"mesh_sha256":checked.mesh_sha256,"mesh_faces_sha256":checked.mesh_faces_sha256,"support_request_sha256":checked.support_request_sha256,"support_case_name":checked.support_case_name,"region_name":checked.region_name,"coverage":checked.coverage,"footprint":detailed,"analysis_admitted":false,"qualification":"research_only_unqualified","status":"planar_support_node_distances_only"});
        if canonical(&result)?.len() > MAX_ARTIFACT {
            return Err("FOOTPRINT_RESPONSE_LIMIT".into());
        }
        Ok(result)
    }
    /// Research-only support preparation. Mesh-face correspondence is not qualified.
    pub fn research_captured_planar_support(
        &self,
        project: &str,
        revision_id: &str,
        request: &ResearchPlanarSupportRequest,
    ) -> Result<ResearchPlanarSupportResult> {
        if request.schema_version != VERSION
            || request.mesh.nodes_m.len() > 135_000
            || request.mesh.cells.len() > 120_000
            || request.mesh_faces.len() > 100_000
        {
            return Err("RESEARCH_SUPPORT_INPUT_LIMIT".into());
        }
        if let Some(policy) = &request.coverage_policy {
            if policy
                .max_uncovered_source_triangle_fraction
                .is_some_and(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
            {
                return Err("RESEARCH_SUPPORT_SOURCE_TRIANGLE_INVALID".into());
            }
            let mut preliminary = policy.clone();
            preliminary.max_uncovered_source_triangle_fraction = None;
            check_support_policy(&preliminary, 0.0, 0.0, &[], &[])?;
        }
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let mesh_bytes = canonical(&request.mesh)?;
        let request_bytes = canonical(request)?;
        if mesh_bytes.len() > MAX_ARTIFACT || request_bytes.len() > MAX_ARTIFACT {
            return Err("RESEARCH_SUPPORT_INPUT_LIMIT".into());
        }
        let map: Value =
            serde_json::from_slice(&self.store.read(&revision.face_map.digest)?).map_err(err)?;
        let selected = resolve_support(&revision.study, &map, &request.support_case_name)?;
        let probe = CapturedPlanarRequest {
            expected_surface_sha256: revision.surface.digest.clone(),
            source_object_id: selected.object,
            source_face_index: selected.face,
            surface_weld_tolerance_m: request.surface_weld_tolerance_m,
            mesh_faces: request.mesh_faces.clone(),
            plane_origin_m: request.plane_origin_m,
            plane_u: request.plane_u,
            plane_v: request.plane_v,
            plane_tolerance_m: request.plane_tolerance_m,
            resultant_n: [1., 0., 0.],
            moment_origin_m: request.plane_origin_m,
        };
        // Unit traction only measures geometric overlap; probe forces are discarded.
        let source_bytes = self.store.read(&revision.surface.digest)?;
        let captured = integrate_captured_planar_overlap(&request.mesh, &source_bytes, &probe)?;
        validate_support_coverage(&captured.transfer.face_coverage)?;
        if let Some(policy) = &request.coverage_policy {
            check_support_policy(
                policy,
                captured.transfer.uncovered_fraction,
                captured.transfer.excess_mesh_fraction,
                &captured.transfer.face_coverage,
                &captured.transfer.source_triangle_coverage,
            )?;
        }
        let node_footprint = if let Some(limit) = request
            .coverage_policy
            .as_ref()
            .and_then(|p| p.max_node_distance_m)
        {
            let footprint = captured_planar_node_footprint(&request.mesh, &source_bytes, &probe)?;
            if footprint.max_distance_m > limit {
                return Err("RESEARCH_SUPPORT_NODE_OUTSIDE_LIMIT".into());
            }
            Some(footprint)
        } else {
            None
        };
        let coverage = ResearchSupportCoverage {
            source_surface_sha256: captured.source_surface_sha256,
            source_object_id: captured.source_object_id,
            source_face_index: captured.source_face_index,
            source_triangle_count: captured.source_triangle_count,
            max_weld_displacement_m: captured.max_weld_displacement_m,
            self_intersections_checked: captured.self_intersections_checked,
            source_area_m2: captured.transfer.source_area_m2,
            mesh_area_m2: captured.transfer.mesh_area_m2,
            overlap_area_m2: captured.transfer.overlap_area_m2,
            excess_mesh_area_m2: captured.transfer.excess_mesh_area_m2,
            excess_mesh_fraction: captured.transfer.excess_mesh_fraction,
            face_coverage: captured.transfer.face_coverage,
            source_triangle_coverage: captured.transfer.source_triangle_coverage,
            uncovered_fraction: captured.transfer.uncovered_fraction,
            source_candidate_pairs_checked: captured.transfer.source_candidate_pairs_checked,
            mesh_candidate_pairs_checked: captured.transfer.mesh_candidate_pairs_checked,
        };
        Ok(ResearchPlanarSupportResult {
            revision_id: revision.revision_id,
            face_map_sha256: revision.face_map.digest,
            mesh_sha256: digest(&mesh_bytes),
            mesh_faces_sha256: digest(&canonical(&request.mesh_faces)?),
            support_request_sha256: digest(&request_bytes),
            support_case_name: selected.load.name.clone(),
            region_name: selected.region.name.clone(),
            body_name: selected.region.body.clone(),
            face_name: selected.region.face.clone(),
            fixed_dofs: selected.load.fixed_dofs,
            constraints: support_constraints(&request.mesh_faces, selected.load.fixed_dofs),
            coverage,
            node_footprint,
            coverage_policy_status: if request.coverage_policy.is_some() {
                "caller_limits_met_unqualified"
            } else {
                "not_requested"
            }
            .into(),
            analysis_admitted: false,
            qualification: "research_only_unqualified".into(),
            evidence_scope: gendesign_artifacts::research_input_scope(),
        })
    }

    /// Prepare a single planar load from an immutable revision for research.
    /// This does not submit a job or qualify the supplied volume mesh.
    pub fn research_captured_planar_transfer(
        &self,
        project: &str,
        revision_id: &str,
        request: &ResearchPlanarRequest,
    ) -> Result<ResearchPlanarResult> {
        if request.schema_version != VERSION
            || request.mesh.nodes_m.len() > 135_000
            || request.mesh.cells.len() > 120_000
            || request.mesh_faces.len() > 100_000
        {
            return Err("RESEARCH_TRANSFER_INPUT_LIMIT".into());
        }
        if let Some(policy) = &request.transfer_policy {
            validate_load_policy(policy)?;
        }
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let mesh_bytes = canonical(&request.mesh)?;
        let request_bytes = canonical(request)?;
        if mesh_bytes.len() > MAX_ARTIFACT || request_bytes.len() > MAX_ARTIFACT {
            return Err("RESEARCH_TRANSFER_INPUT_LIMIT".into());
        }
        let map: Value =
            serde_json::from_slice(&self.store.read(&revision.face_map.digest)?).map_err(err)?;
        let selected = resolve(&revision.study, &map, &request.load_case_name)?;
        let captured_request = CapturedPlanarRequest {
            expected_surface_sha256: revision.surface.digest.clone(),
            source_object_id: selected.object,
            source_face_index: selected.face,
            surface_weld_tolerance_m: request.surface_weld_tolerance_m,
            mesh_faces: request.mesh_faces.clone(),
            plane_origin_m: request.plane_origin_m,
            plane_u: request.plane_u,
            plane_v: request.plane_v,
            plane_tolerance_m: request.plane_tolerance_m,
            resultant_n: selected.load.force_n,
            moment_origin_m: request.moment_origin_m,
        };
        let captured = integrate_captured_planar_overlap(
            &request.mesh,
            &self.store.read(&revision.surface.digest)?,
            &captured_request,
        )?;
        if let Some(policy) = &request.transfer_policy {
            check_load_policy(policy, &captured.transfer)?;
        }
        Ok(ResearchPlanarResult {
            revision_id: revision.revision_id,
            face_map_sha256: revision.face_map.digest,
            mesh_sha256: digest(&mesh_bytes),
            mesh_faces_sha256: digest(&canonical(&request.mesh_faces)?),
            transfer_request_sha256: digest(&request_bytes),
            load_case_name: selected.load.name.clone(),
            region_name: selected.region.name.clone(),
            body_name: selected.region.body.clone(),
            face_name: selected.region.face.clone(),
            analysis_admitted: false,
            qualification: "research_only_unqualified".into(),
            evidence_scope: gendesign_artifacts::research_input_scope(),
            transfer_policy_status: request
                .transfer_policy
                .as_ref()
                .map(|_| "caller_limits_met_unqualified".into()),
            captured,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gendesign_contracts::{LoadCase, Objective, Region, id};
    use serde_json::json;
    fn fixture() -> (Study, Value) {
        (
            Study {
                schema_version: 1,
                project_id: id(),
                study_id: id(),
                title: "fixture".into(),
                regions: vec![Region {
                    name: "load-region".into(),
                    body: "Part".into(),
                    face: "Face".into(),
                    role: RegionRole::Load,
                }],
                load_cases: vec![LoadCase {
                    name: "load".into(),
                    region: "load-region".into(),
                    force_n: [0., -10., 0.],
                    fixed_dofs: [false; 3],
                }],
                process_profile: json!({}),
                material_card: None,
                objective: Objective {
                    kind: "minimum_compliance".into(),
                    material_fraction: 0.5,
                },
                service_temperature_k: 293.15,
                load_duration_s: 1.,
                build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                generation: None,
            },
            json!({"bindings":[{"body":"Part","face":"Face","object_id":2,"face_index":1,"exact":true}]}),
        )
    }
    #[test]
    fn rejects_ambiguous_or_inappropriate_selection() {
        let (mut study, mut map) = fixture();
        let found = resolve(&study, &map, "load").unwrap();
        assert_eq!((found.object, found.face), (2, 1));
        study.load_cases.push(study.load_cases[0].clone());
        assert!(resolve(&study, &map, "load").is_err());
        study.load_cases.pop();
        let duplicate = map["bindings"][0].clone();
        map["bindings"].as_array_mut().unwrap().push(duplicate);
        assert!(resolve(&study, &map, "load").is_err());
        map["bindings"].as_array_mut().unwrap().pop();
        map["bindings"][0]["exact"] = json!(false);
        assert!(resolve(&study, &map, "load").is_err());
        map["bindings"][0]["exact"] = json!(true);
        study.regions[0].role = RegionRole::Support;
        assert!(resolve(&study, &map, "load").is_err());
        study.regions[0].role = RegionRole::Load;
        study.load_cases[0].fixed_dofs[0] = true;
        assert!(resolve(&study, &map, "load").is_err());
    }
    #[test]
    fn explicit_support_policy_refuses_partial_faces_and_invalid_limits() {
        use gendesign_analysis::planar_overlap::PlanarFaceCoverage;
        let policy = ResearchSupportCoveragePolicy {
            max_uncovered_source_fraction: 0.01,
            max_excess_mesh_fraction: 0.01,
            max_uncovered_source_triangle_fraction: None,
            max_uncovered_face_fraction: 0.02,
            max_node_distance_m: None,
        };
        let mut faces = vec![
            PlanarFaceCoverage {
                face_index: 0,
                mesh_area_m2: 1.,
                overlap_area_m2: 0.99,
            },
            PlanarFaceCoverage {
                face_index: 1,
                mesh_area_m2: 1.,
                overlap_area_m2: 1.,
            },
        ];
        assert!(check_support_policy(&policy, 0.001, 0.005, &faces, &[]).is_ok());
        faces[0].overlap_area_m2 = 0.9;
        assert_eq!(
            check_support_policy(&policy, 0.001, 0.005, &faces, &[]).unwrap_err(),
            "RESEARCH_SUPPORT_FACE_COVERAGE_EXCEEDED"
        );
        faces[0].overlap_area_m2 = 0.99;
        assert!(check_support_policy(&policy, 0.02, 0.005, &faces, &[]).is_err());
        assert!(check_support_policy(&policy, 0.001, 0.02, &faces, &[]).is_err());
        assert!(check_support_policy(&policy, -0.1, 0.0, &faces, &[]).is_err());
        assert!(check_support_policy(&policy, 0.0, -0.1, &faces, &[]).is_err());
        assert!(check_support_policy(&policy, -1e-10, 0.0, &faces, &[]).is_ok());
        faces[0].overlap_area_m2 = 1.0 + 1e-10;
        assert!(check_support_policy(&policy, 0.0, 0.0, &faces, &[]).is_ok());
        faces[0].overlap_area_m2 = 1.1;
        assert_eq!(
            check_support_policy(&policy, 0.0, 0.0, &faces, &[]).unwrap_err(),
            "RESEARCH_SUPPORT_COVERAGE_INVALID"
        );
        faces[0].mesh_area_m2 = 0.0;
        assert!(check_support_policy(&policy, 0.001, 0.005, &faces, &[]).is_err());
        let invalid = ResearchSupportCoveragePolicy {
            max_uncovered_face_fraction: f64::NAN,
            ..policy
        };
        assert!(check_support_policy(&invalid, 0.0, 0.0, &[], &[]).is_err());
    }
    #[test]
    fn load_policy_screens_force_moment_and_coverage_with_absolute_limits() {
        let mut transfer:gendesign_analysis::planar_overlap::PlanarOverlapResult=serde_json::from_value(json!({
            "forces":[],"source_area_m2":1.0,"mesh_area_m2":1.0,"overlap_area_m2":0.99,
            "excess_mesh_area_m2":0.01,"excess_mesh_fraction":0.01,"face_coverage":[],"uncovered_fraction":0.01,
            "source_force_n":[3.0,4.0,0.0],"transferred_force_n":[3.0,3.9,0.0],
            "source_moment_nm":[0.0,0.0,0.0],"transferred_moment_nm":[0.0,0.0,0.01],
            "max_inverse_error_m":0.0,"source_candidate_pairs_checked":0,"mesh_candidate_pairs_checked":0,"qualification":"experimental_unqualified"
        })).unwrap();
        let mut policy = ResearchLoadTransferPolicy {
            max_force_mismatch_n: 0.11,
            max_moment_mismatch_nm: 0.02,
            max_uncovered_source_fraction: 0.02,
            max_excess_mesh_fraction: 0.02,
            max_uncovered_source_triangle_fraction: None,
            max_uncovered_face_fraction: None,
        };
        assert!(check_load_policy(&policy, &transfer).is_ok());
        policy.max_moment_mismatch_nm = 0.0;
        assert_eq!(
            check_load_policy(&policy, &transfer).unwrap_err(),
            "RESEARCH_LOAD_POLICY_EXCEEDED"
        );
        policy.max_moment_mismatch_nm = 0.02;
        policy.max_force_mismatch_n = 0.09;
        assert!(check_load_policy(&policy, &transfer).is_err());
        policy.max_force_mismatch_n = 0.11;
        policy.max_uncovered_source_fraction = 0.0;
        assert!(check_load_policy(&policy, &transfer).is_err());
        policy.max_uncovered_source_fraction = 0.02;
        policy.max_excess_mesh_fraction = 0.0;
        assert!(check_load_policy(&policy, &transfer).is_err());
        policy.max_excess_mesh_fraction = 0.02;
        transfer.uncovered_fraction = -0.1;
        assert!(check_load_policy(&policy, &transfer).is_err());
        transfer.uncovered_fraction = 0.01;
        transfer.excess_mesh_fraction = -0.1;
        assert!(check_load_policy(&policy, &transfer).is_err());
        transfer.excess_mesh_fraction = 0.01;
        transfer.transferred_force_n[0] = f64::NAN;
        assert!(check_load_policy(&policy, &transfer).is_err());
        policy.max_force_mismatch_n = f64::NAN;
        assert_eq!(
            check_load_policy(&policy, &transfer).unwrap_err(),
            "RESEARCH_LOAD_POLICY_INVALID"
        );
    }
    #[test]
    fn load_face_policy_refuses_a_small_missed_face_even_when_total_passes() {
        let mut transfer: gendesign_analysis::planar_overlap::PlanarOverlapResult = serde_json::from_value(json!({
            "forces":[],"source_area_m2":1000.0,"mesh_area_m2":1001.0,"overlap_area_m2":1000.0,
            "excess_mesh_area_m2":1.0,"excess_mesh_fraction":1.0/1001.0,"uncovered_fraction":0.0,
            "face_coverage":[{"face_index":0,"mesh_area_m2":1000.0,"overlap_area_m2":1000.0},{"face_index":1,"mesh_area_m2":1.0,"overlap_area_m2":0.0}],
            "source_force_n":[0.0,1.0,0.0],"transferred_force_n":[0.0,1.0,0.0],"source_moment_nm":[0.0,0.0,0.0],"transferred_moment_nm":[0.0,0.0,0.0],
            "max_inverse_error_m":0.0,"source_candidate_pairs_checked":0,"mesh_candidate_pairs_checked":0,"qualification":"experimental_unqualified"
        })).unwrap();
        let mut policy = ResearchLoadTransferPolicy {
            max_force_mismatch_n: 0.0,
            max_moment_mismatch_nm: 0.0,
            max_uncovered_source_fraction: 0.0,
            max_excess_mesh_fraction: 0.01,
            max_uncovered_source_triangle_fraction: None,
            max_uncovered_face_fraction: None,
        };
        assert!(check_load_policy(&policy, &transfer).is_ok());
        policy.max_uncovered_face_fraction = Some(0.1);
        assert_eq!(
            check_load_policy(&policy, &transfer).unwrap_err(),
            "RESEARCH_LOAD_FACE_COVERAGE_EXCEEDED"
        );
        transfer.face_coverage[1].overlap_area_m2 = 1.1;
        assert_eq!(
            check_load_policy(&policy, &transfer).unwrap_err(),
            "RESEARCH_LOAD_FACE_COVERAGE_INVALID"
        );
        policy.max_uncovered_face_fraction = Some(f64::NAN);
        assert_eq!(
            check_load_policy(&policy, &transfer).unwrap_err(),
            "RESEARCH_LOAD_POLICY_INVALID"
        );
        policy.max_uncovered_face_fraction = None;
        let encoded = serde_json::to_value(&policy).unwrap();
        assert!(encoded.get("max_uncovered_face_fraction").is_none());
    }
    #[test]
    fn source_triangle_screen_refuses_locally_missed_area_for_load_and_support() {
        let mut transfer: gendesign_analysis::planar_overlap::PlanarOverlapResult = serde_json::from_value(json!({
            "forces":[],"source_area_m2":1001.0,"mesh_area_m2":1000.0,"overlap_area_m2":1000.0,
            "excess_mesh_area_m2":0.0,"excess_mesh_fraction":0.0,"uncovered_fraction":1.0/1001.0,
            "face_coverage":[],
            "source_triangle_coverage":[{"triangle_index":0,"source_area_m2":1000.0,"overlap_area_m2":1000.0},{"triangle_index":1,"source_area_m2":1.0,"overlap_area_m2":0.0}],
            "source_force_n":[0.0,1.0,0.0],"transferred_force_n":[0.0,1.0,0.0],"source_moment_nm":[0.0,0.0,0.0],"transferred_moment_nm":[0.0,0.0,0.0],
            "max_inverse_error_m":0.0,"source_candidate_pairs_checked":0,"mesh_candidate_pairs_checked":0,"qualification":"experimental_unqualified"
        })).unwrap();
        let mut load = ResearchLoadTransferPolicy {
            max_force_mismatch_n: 0.0,
            max_moment_mismatch_nm: 0.0,
            max_uncovered_source_fraction: 0.01,
            max_excess_mesh_fraction: 0.01,
            max_uncovered_face_fraction: None,
            max_uncovered_source_triangle_fraction: None,
        };
        assert!(check_load_policy(&load, &transfer).is_ok());
        load.max_uncovered_source_triangle_fraction = Some(0.1);
        assert_eq!(
            check_load_policy(&load, &transfer).unwrap_err(),
            "RESEARCH_LOAD_SOURCE_TRIANGLE_COVERAGE_EXCEEDED"
        );
        let support = ResearchSupportCoveragePolicy {
            max_uncovered_source_fraction: 0.01,
            max_excess_mesh_fraction: 0.01,
            max_uncovered_face_fraction: 0.1,
            max_node_distance_m: None,
            max_uncovered_source_triangle_fraction: Some(0.1),
        };
        assert_eq!(
            check_support_policy(
                &support,
                transfer.uncovered_fraction,
                0.0,
                &[],
                &transfer.source_triangle_coverage
            )
            .unwrap_err(),
            "RESEARCH_SUPPORT_SOURCE_TRIANGLE_COVERAGE_EXCEEDED"
        );
        transfer.source_triangle_coverage[1].overlap_area_m2 = 0.95;
        assert!(check_load_policy(&load, &transfer).is_ok());
        assert!(
            check_support_policy(
                &support,
                transfer.uncovered_fraction,
                0.0,
                &[],
                &transfer.source_triangle_coverage
            )
            .is_ok()
        );
        transfer.source_triangle_coverage.clear();
        assert_eq!(
            check_load_policy(&load, &transfer).unwrap_err(),
            "RESEARCH_LOAD_SOURCE_TRIANGLE_INVALID"
        );
    }
    #[test]
    fn support_selection_and_axis_mask() {
        let coverage = gendesign_analysis::planar_overlap::PlanarFaceCoverage {
            face_index: 0,
            mesh_area_m2: 1.,
            overlap_area_m2: 0.,
        };
        assert!(validate_support_coverage(&[coverage]).is_err());

        let (mut study, mut map) = fixture();
        study.regions[0].role = RegionRole::Support;
        study.load_cases[0].force_n = [0.; 3];
        study.load_cases[0].fixed_dofs = [true, false, true];
        assert!(resolve_support(&study, &map, "load").is_ok());
        let constraints = support_constraints(&[[0, 1, 2, 3], [1, 4, 5, 2]], [true, false, true]);
        assert_eq!(constraints.len(), 12);
        assert!(
            constraints
                .iter()
                .all(|c| c.axis != 1 && c.displacement_m == 0.)
        );
        study.load_cases[0].force_n[1] = 1.;
        assert!(resolve_support(&study, &map, "load").is_err());
        study.load_cases[0].force_n[1] = 0.;
        study.load_cases[0].fixed_dofs = [false; 3];
        assert!(resolve_support(&study, &map, "load").is_err());
        study.load_cases[0].fixed_dofs[0] = true;
        study.load_cases.push(study.load_cases[0].clone());
        assert!(resolve_support(&study, &map, "load").is_err());
        study.load_cases.pop();
        map["bindings"][0]["exact"] = json!(false);
        assert!(resolve_support(&study, &map, "load").is_err());
    }
}
