//! Deterministic source-bound native loads/supports and numerical request evidence.
//! No material calibration or engineering admission is inferred from geometry.
use crate::{
    OrthotropicElastic,
    fem::{BlockLimits, Constraint, validate_block_study_with},
    multicase::{HexStudy, NamedHexCase},
    native_prism,
    surface::{self, IntegratedLoad, SurfaceLoad},
};
use gendesign_contracts::{
    Artifact, RegionRole, Revision,
    analysis_contract::{AnalysisCaseBinding, AnalysisRequest, parse_artifact},
    canonical, digest,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

struct Geometry {
    mesh: crate::fem::HexMesh,
    native_faces: Vec<native_prism::NativeFace>,
    regions: Vec<native_prism::ResolvedRegion>,
    revision_sha256: String,
    bytes: Vec<u8>,
    boundary_adapter: &'static str,
}
fn geometry(base: native_prism::NativePrismMesh, level: u8) -> Result<Geometry, String> {
    if level == 0 {
        return Ok(Geometry {
            bytes: canonical(&base)?,
            mesh: base.construction.mesh,
            native_faces: base.native_faces,
            regions: base.regions,
            revision_sha256: base.revision_sha256,
            boundary_adapter: "native_prism_constant_traction_zero_displacement_v1",
        });
    }
    let fine = crate::dyadic_hex::construct(&base.construction, level)?;
    let report = crate::dyadic_hex::inspect(&base.reference, &base.construction, &fine)?;
    let n = report
        .maximum_node_error_squared_m2
        .numerator
        .parse::<num_bigint::BigInt>()
        .map_err(|e| e.to_string())?;
    let d = report
        .maximum_node_error_squared_m2
        .denominator
        .parse::<num_bigint::BigInt>()
        .map_err(|e| e.to_string())?;
    if n * num_bigint::BigInt::from(4_000_000_u64).pow(2) > d {
        return Err("NATIVE_REFINED_SOURCE_MESH_DISTANCE_EXCEEDED".into());
    }
    let faces_local = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let sorted = |mut q: [usize; 4]| {
        q.sort_unstable();
        q
    };
    let mut tags = BTreeMap::new();
    for face in &base.native_faces {
        for q in &face.exterior_quads {
            tags.insert(sorted(*q), face.face_index);
        }
    }
    let mut quads: BTreeMap<usize, Vec<[usize; 4]>> = BTreeMap::new();
    for b in &fine.boundary {
        let original =
            faces_local[b.base_local_face].map(|i| base.construction.mesh.cells[b.base_cell][i]);
        let tag = *tags
            .get(&sorted(original))
            .ok_or("NATIVE_REFINED_FACE_ANCESTRY_UNRESOLVED")?;
        quads
            .entry(tag)
            .or_default()
            .push(faces_local[b.local_face].map(|i| fine.mesh.cells[b.cell][i]));
    }
    let mut faces = base.native_faces.clone();
    for face in &mut faces {
        face.exterior_quads = quads
            .remove(&face.face_index)
            .ok_or("NATIVE_REFINED_FACE_EMPTY")?;
    }
    if !quads.is_empty() {
        return Err("NATIVE_REFINED_EXTRA_FACE".into());
    }
    let mut regions = base.regions.clone();
    for region in &mut regions {
        let face = faces
            .iter()
            .find(|f| f.face_index == region.face_index)
            .ok_or("NATIVE_REFINED_REGION_UNRESOLVED")?;
        region.exterior_quads = face.exterior_quads.clone();
        region.nodes = face
            .exterior_quads
            .iter()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
    }
    let bytes = canonical(
        &serde_json::json!({"schema_version":2,"adapter":"native_prism_uniform_hex_dyadic_v1","base":&base,"refinement":&fine,"global_refinement":report,"native_faces":&faces,"regions":&regions,"analysis_admitted":false}),
    )?;
    Ok(Geometry {
        mesh: fine.mesh,
        native_faces: faces,
        regions,
        revision_sha256: base.revision_sha256,
        bytes,
        boundary_adapter: "native_prism_refined_constant_traction_zero_displacement_v1",
    })
}

fn swept_geometry(base: native_prism::NativePrismMesh, level: u8) -> Result<Geometry, String> {
    let fine = crate::swept_hex::construct(&base, level)?;
    let report = crate::swept_hex::inspect(&base, &fine)?;
    let mut quads = crate::swept_hex::face_quads(&fine);
    let mut faces = base.native_faces.clone();
    for face in &mut faces {
        face.exterior_quads = quads
            .remove(&face.face_index)
            .ok_or("NATIVE_SWEPT_FACE_EMPTY")?;
    }
    if !quads.is_empty() {
        return Err("NATIVE_SWEPT_EXTRA_FACE".into());
    }
    let mut regions = base.regions.clone();
    for region in &mut regions {
        let face = faces
            .iter()
            .find(|f| f.face_index == region.face_index)
            .ok_or("NATIVE_SWEPT_REGION_UNRESOLVED")?;
        region.exterior_quads = face.exterior_quads.clone();
        region.nodes = face
            .exterior_quads
            .iter()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
    }
    let bytes = canonical(
        &serde_json::json!({"schema_version":3,"adapter":"native_prism_swept_triangle_median_v1","base":&base,"sweep":&fine,"global_sweep":report,"native_faces":&faces,"regions":&regions,"analysis_admitted":false}),
    )?;
    Ok(Geometry {
        mesh: fine.mesh,
        native_faces: faces,
        regions,
        revision_sha256: base.revision_sha256,
        bytes,
        boundary_adapter: "native_prism_swept_constant_traction_zero_displacement_v1",
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct BoundaryCase {
    pub name: String,
    pub load_case_name: String,
    pub support_case_name: String,
    pub load_region: String,
    pub support_region: String,
    pub load_face_index: usize,
    pub support_face_index: usize,
    pub support_nodes: Vec<usize>,
    pub fixed_dofs: [bool; 3],
    pub moment_origin_m: [f64; 3],
    pub reference_centroid_m: [f64; 3],
    pub expected_force_n: [f64; 3],
    pub expected_moment_nm: [f64; 3],
    pub transferred: IntegratedLoad,
}
#[derive(Clone, Debug, Serialize)]
pub struct BoundaryEvidence {
    pub schema_version: u32,
    pub adapter: &'static str,
    pub revision_sha256: String,
    pub mesh_sha256: String,
    pub cases: Vec<BoundaryCase>,
    pub force_absolute_tolerance_n: f64,
    pub moment_absolute_tolerance_nm: f64,
    pub nonzero_relative_tolerance: f64,
    pub analysis_admitted: bool,
}
pub struct PreparedNative {
    pub study: HexStudy,
    pub geometry_bytes: Vec<u8>,
    pub boundary_bytes: Vec<u8>,
}
fn number(s: &str) -> Result<f64, String> {
    let mut a = s.split('/');
    let n = a
        .next()
        .ok_or("NATIVE_PREP_RATIONAL_INVALID")?
        .parse::<f64>()
        .map_err(|e| e.to_string())?;
    let d = a
        .next()
        .map(str::parse::<f64>)
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or(1.0);
    let v = n / d;
    if !v.is_finite() {
        return Err("NATIVE_PREP_RATIONAL_NONFINITE".into());
    }
    Ok(v)
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn matches(actual: f64, expected: f64, absolute: f64) -> bool {
    actual.is_finite()
        && expected.is_finite()
        && (actual - expected).abs()
            <= absolute
                + if expected == 0.0 {
                    0.0
                } else {
                    1e-10 * expected.abs()
                }
}
/// Each requested pair is an independent solve. Forces stay in the part frame;
/// support axes are explicit zero-displacement DOFs of the selected source face.
pub fn prepare(
    revision: &Revision,
    source: &[u8],
    face_map: &[u8],
    material: OrthotropicElastic,
    bindings: &[AnalysisCaseBinding],
) -> Result<PreparedNative, String> {
    prepare_refined(revision, source, face_map, material, bindings, 0)
}
pub fn prepare_refined(
    revision: &Revision,
    source: &[u8],
    face_map: &[u8],
    material: OrthotropicElastic,
    bindings: &[AnalysisCaseBinding],
    level: u8,
) -> Result<PreparedNative, String> {
    prepare_meshed(
        revision,
        source,
        face_map,
        material,
        bindings,
        "uniform_hex_dyadic_v1",
        level,
    )
}
pub fn prepare_meshed(
    revision: &Revision,
    source: &[u8],
    face_map: &[u8],
    material: OrthotropicElastic,
    bindings: &[AnalysisCaseBinding],
    method: &str,
    level: u8,
) -> Result<PreparedNative, String> {
    if bindings.is_empty() || bindings.len() > 64 {
        return Err("NATIVE_PREP_CASE_COUNT".into());
    }
    let base = native_prism::build(revision, source, face_map)?;
    let geometry = match method {
        "uniform_hex_dyadic_v1" => geometry(base, level)?,
        "swept_triangle_median_v1" => swept_geometry(base, level)?,
        _ => return Err("NATIVE_PREP_MESH_METHOD_UNSUPPORTED".into()),
    };
    let mut cases = Vec::new();
    let mut evidence = Vec::new();
    let mut names = BTreeSet::new();
    for binding in bindings {
        if !names.insert(&binding.name) || binding.load_case_name == binding.support_case_name {
            return Err("NATIVE_PREP_CASE_IDENTITY".into());
        }
        let select = |name: &str| {
            revision
                .study
                .load_cases
                .iter()
                .find(|c| c.name == name)
                .ok_or("NATIVE_PREP_CAPTURED_CASE_UNKNOWN".to_owned())
        };
        let load = select(&binding.load_case_name)?;
        let support = select(&binding.support_case_name)?;
        if load.fixed_dofs.iter().any(|x| *x)
            || support.force_n.iter().any(|x| *x != 0.0)
            || !support.fixed_dofs.iter().any(|x| *x)
        {
            return Err("NATIVE_PREP_MIXED_OR_EMPTY_BOUNDARY_CASE".into());
        }
        let region = |name: &str| {
            geometry
                .regions
                .iter()
                .find(|r| r.name == name)
                .ok_or("NATIVE_PREP_REGION_UNKNOWN".to_owned())
        };
        let lr = region(&load.region)?;
        let sr = region(&support.region)?;
        if lr.role != RegionRole::Load
            || sr.role != RegionRole::Support
            || lr.face_index == sr.face_index
        {
            return Err("NATIVE_PREP_REGION_ROLE_OR_OVERLAP".into());
        }
        let face = geometry
            .native_faces
            .iter()
            .find(|f| f.face_index == lr.face_index)
            .ok_or("NATIVE_PREP_FACE_UNKNOWN")?;
        let p = &face.reference_centroid_m_rational;
        let centroid = [number(&p[0])?, number(&p[1])?, number(&p[2])?];
        let transferred = surface::integrate(
            &geometry.mesh,
            &SurfaceLoad {
                faces: lr.exterior_quads.clone(),
                resultant_n: load.force_n,
                moment_origin_m: [0.0; 3],
            },
        )?;
        let moment = cross(centroid, load.force_n);
        if !(0..3).all(|j| {
            matches(transferred.total_force_n[j], load.force_n[j], 1e-10)
                && matches(transferred.total_moment_nm[j], moment[j], 1e-11)
        }) {
            return Err("NATIVE_PREP_FORCE_OR_MOMENT_TRANSFER_EXCEEDED".into());
        }
        let constraints = sr
            .nodes
            .iter()
            .flat_map(|node| {
                support
                    .fixed_dofs
                    .iter()
                    .enumerate()
                    .filter(|(_, fixed)| **fixed)
                    .map(move |(axis, _)| Constraint {
                        node: *node,
                        axis,
                        displacement_m: 0.0,
                    })
            })
            .collect();
        cases.push(NamedHexCase {
            name: binding.name.clone(),
            constraints,
            forces: transferred.forces.clone(),
        });
        evidence.push(BoundaryCase {
            name: binding.name.clone(),
            load_case_name: binding.load_case_name.clone(),
            support_case_name: binding.support_case_name.clone(),
            load_region: load.region.clone(),
            support_region: support.region.clone(),
            load_face_index: lr.face_index,
            support_face_index: sr.face_index,
            support_nodes: sr.nodes.clone(),
            fixed_dofs: support.fixed_dofs,
            moment_origin_m: [0.0; 3],
            reference_centroid_m: centroid,
            expected_force_n: load.force_n,
            expected_moment_nm: moment,
            transferred,
        });
    }
    let study = HexStudy {
        schema_version: 1,
        mesh: geometry.mesh.clone(),
        material,
        cases,
    };
    // Only the mesh method recomputed above selects the caps; other methods keep defaults.
    validate_block_study_with(&study, BlockLimits::for_native_method(method))?;
    let boundary = BoundaryEvidence {
        schema_version: 1,
        adapter: geometry.boundary_adapter,
        revision_sha256: geometry.revision_sha256.clone(),
        mesh_sha256: digest(&serde_json::to_vec(&study.mesh).map_err(|e| e.to_string())?),
        cases: evidence,
        force_absolute_tolerance_n: 1e-10,
        moment_absolute_tolerance_nm: 1e-11,
        nonzero_relative_tolerance: 1e-10,
        analysis_admitted: false,
    };
    Ok(PreparedNative {
        study,
        geometry_bytes: geometry.bytes,
        boundary_bytes: canonical(&boundary)?,
    })
}
fn descriptor(bytes: &[u8], role: &str) -> Artifact {
    Artifact {
        digest: digest(bytes),
        bytes: bytes.len() as u64,
        media_type: "application/json".into(),
        role: role.into(),
    }
}
/// Recompute source geometry and physical transfer, comparing the complete input
/// and both expected evidence descriptors. Caller-supplied evidence flags are unused.
pub fn bind(
    request: &AnalysisRequest,
    revision: &Revision,
    input: &[u8],
    source: &[u8],
    face_map: &[u8],
) -> Result<crate::request_binding::NativeEvidence, String> {
    request.bind_revision(revision)?;
    let study: HexStudy = parse_artifact(&request.input, input, "analysis_input")?;
    let prepared = prepare_meshed(
        revision,
        source,
        face_map,
        study.material.clone(),
        &request.cases,
        request
            .native_refinement
            .as_ref()
            .map_or("uniform_hex_dyadic_v1", |r| r.method.as_str()),
        request.native_refinement.as_ref().map_or(0, |r| r.level),
    )?;
    if canonical(&study)? != canonical(&prepared.study)? {
        return Err("NATIVE_PREP_NUMERICAL_INPUT_MISMATCH".into());
    }
    if request
        .geometry_evidence
        .as_ref()
        .map(canonical)
        .transpose()?
        != Some(canonical(&descriptor(
            &prepared.geometry_bytes,
            "analysis_geometry_evidence",
        ))?)
        || request
            .boundary_evidence
            .as_ref()
            .map(canonical)
            .transpose()?
            != Some(canonical(&descriptor(
                &prepared.boundary_bytes,
                "analysis_boundary_evidence",
            ))?)
    {
        return Err("NATIVE_PREP_EVIDENCE_DESCRIPTOR_MISMATCH".into());
    }
    Ok(crate::request_binding::NativeEvidence {
        geometry_bytes: prepared.geometry_bytes,
        boundary_bytes: prepared.boundary_bytes,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::profile::AnalysisProfile;
    const SOURCE: &[u8] = include_bytes!("../testdata/native-prism/source.json");
    const MAP: &[u8] = include_bytes!("../testdata/native-prism/face-map.json");
    fn fixture() -> (Revision, OrthotropicElastic, Vec<AnalysisCaseBinding>) {
        let r = gendesign_contracts::analysis_contract::parse_revision(include_bytes!(
            "../testdata/native-prism/revision.json"
        ))
        .unwrap();
        let p = AnalysisProfile {
            schema_version: 1,
            material_card: r.study.material_card.clone().unwrap(),
            material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            process_sha256: digest(&canonical(&r.study.process_profile).unwrap()),
            calibration: None,
        };
        let m = p
            .assess(
                &canonical(&r.study.process_profile).unwrap(),
                None,
                r.study.service_temperature_k,
                r.study.load_duration_s,
            )
            .unwrap()
            .material;
        (
            r,
            m,
            vec![AnalysisCaseBinding {
                name: "native".into(),
                load_case_name: "load".into(),
                support_case_name: "support".into(),
            }],
        )
    }
    #[test]
    fn source_derived_force_moment_and_full_face_supports() {
        let (r, m, c) = fixture();
        let p = prepare(&r, SOURCE, MAP, m, &c).unwrap();
        assert_eq!(p.study.mesh.cells.len(), 32);
        let b: serde_json::Value = serde_json::from_slice(&p.boundary_bytes).unwrap();
        let expected = &b["cases"][0]["expected_force_n"];
        assert_eq!(
            [
                expected[0].as_f64(),
                expected[1].as_f64(),
                expected[2].as_f64()
            ],
            [Some(0.0), Some(-10.0), Some(0.0)]
        );
        assert_eq!(b["analysis_admitted"], false);
        let nodes: BTreeSet<_> = p.study.cases[0]
            .constraints
            .iter()
            .map(|c| c.node)
            .collect();
        assert_eq!(p.study.cases[0].constraints.len(), 3 * nodes.len());
        assert!(
            p.study.cases[0]
                .constraints
                .iter()
                .all(|c| c.displacement_m == 0.0 && p.study.mesh.nodes_m[c.node][2] == 0.0)
        );
        assert!(
            p.study.cases[0]
                .forces
                .iter()
                .all(|f| f.force_n[0] == 0.0 && f.force_n[2] == 0.0 && f.force_n[1] < 0.0)
        );
    }
    #[test]
    fn named_case_ambiguity_and_mixed_definitions_refused() {
        let (r, m, mut c) = fixture();
        c[0].load_case_name = "absent".into();
        assert!(prepare(&r, SOURCE, MAP, m.clone(), &c).is_err());
        let (r, _, mut c) = fixture();
        c[0].support_case_name = "load".into();
        assert!(prepare(&r, SOURCE, MAP, m.clone(), &c).is_err());
        let (r, _, mut c) = fixture();
        c.push(AnalysisCaseBinding {
            name: c[0].name.clone(),
            load_case_name: "load".into(),
            support_case_name: "support".into(),
        });
        assert!(prepare(&r, SOURCE, MAP, m, &c).is_err());
    }
}
