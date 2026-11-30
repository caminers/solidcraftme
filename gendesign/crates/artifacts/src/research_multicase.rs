//! Read-only verification of a staged experimental multi-case Hex8 study.
//! This does not authenticate workers or publish results, and assumes outputs
//! cannot be concurrently mutated during verification.
use crate::{
    Store,
    research_field_import::{
        NamedHexIdentity, import_named_hex, require_input_mesh, verify_named_hex,
    },
};
use gendesign_analysis::{
    fem::{ElasticCase, HexMesh},
    multicase::{HexStudy, NamedHexCase},
};
use gendesign_contracts::{MAX_ARTIFACT, digest, field::FieldManifest, valid_digest};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema_version: u32,
    revision_id: String,
    source_surface_sha256: String,
    process_sha256: String,
    experimental_unqualified: bool,
    #[serde(default)]
    attempt: Option<Attempt>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "gendesign_contracts::research_boundary::deserialize_present"
    )]
    boundary_evidence: Option<Vec<gendesign_contracts::research_boundary::BoundaryEvidence>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "gendesign_contracts::research_mesh_policy::deserialize_present"
    )]
    mesh_screen_policy: Option<gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "gendesign_contracts::research_cuboid_guard::deserialize_present"
    )]
    captured_cuboid_guard: Option<gendesign_contracts::research_cuboid_guard::CapturedCuboidGuard>,
    study: HexStudy,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Attempt {
    job_id: String,
    generation: u64,
}
fn read_file(dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    gendesign_analysis::worker_input::read_file_no_symlink(
        &dir.join(name),
        MAX_ARTIFACT as u64,
        "MULTICASE_FILE_INVALID",
    )
}

/// Reconcile untrusted result fields with frozen loads and constraints. This
/// checks consistency, not whether the reactions or solver are correct.
fn check_equilibrium_consistency(
    mesh: &HexMesh,
    case: &NamedHexCase,
    reactions: &[[f64; 3]],
    summary: &Value,
) -> Result<(), String> {
    let n = mesh.nodes_m.len();
    if reactions.len() != n {
        return Err("MULTICASE_EQUILIBRIUM_INPUT_INVALID".into());
    }
    let mut loads = vec![[0.0_f64; 3]; n];
    let mut corrections = vec![[0.0_f64; 3]; n];
    let mut fixed = vec![[false; 3]; n];
    for c in &case.constraints {
        if c.node >= n || c.axis >= 3 {
            return Err("MULTICASE_EQUILIBRIUM_INPUT_INVALID".into());
        }
        fixed[c.node][c.axis] = true;
    }
    for load in &case.forces {
        if load.node >= n {
            return Err("MULTICASE_EQUILIBRIUM_INPUT_INVALID".into());
        }
        for axis in 0..3 {
            let old = loads[load.node][axis];
            let value = load.force_n[axis];
            let next = old + value;
            corrections[load.node][axis] += if old.abs() >= value.abs() {
                (old - next) + value
            } else {
                (value - next) + old
            };
            loads[load.node][axis] = next;
        }
    }
    let (mut force, mut moment, mut force_scale, mut moment_scale) =
        ([0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3]);
    for node in 0..n {
        let mut f = [0.0; 3];
        for axis in 0..3 {
            let load = loads[node][axis] + corrections[node][axis];
            let reaction = reactions[node][axis];
            if !load.is_finite() || !reaction.is_finite() || (!fixed[node][axis] && reaction != 0.0)
            {
                return Err("MULTICASE_REACTION_INVALID".into());
            }
            f[axis] = load + reaction;
            force[axis] += f[axis];
            force_scale[axis] += load.abs() + reaction.abs();
        }
        let p = mesh.nodes_m[node];
        let terms = [
            [p[1] * f[2], p[2] * f[1]],
            [p[2] * f[0], p[0] * f[2]],
            [p[0] * f[1], p[1] * f[0]],
        ];
        for axis in 0..3 {
            moment[axis] += terms[axis][0] - terms[axis][1];
            moment_scale[axis] += terms[axis][0].abs() + terms[axis][1].abs();
        }
    }
    for (key, actual, scale) in [
        ("force_imbalance_n", force, force_scale),
        ("moment_imbalance_nm", moment, moment_scale),
    ] {
        let reported = summary[key]
            .as_array()
            .ok_or("MULTICASE_EQUILIBRIUM_SUMMARY_INVALID")?;
        if reported.len() != 3 {
            return Err("MULTICASE_EQUILIBRIUM_SUMMARY_INVALID".into());
        }
        for axis in 0..3 {
            let value = reported[axis]
                .as_f64()
                .ok_or("MULTICASE_EQUILIBRIUM_SUMMARY_INVALID")?;
            if !value.is_finite()
                || !actual[axis].is_finite()
                || !scale[axis].is_finite()
                || (value - actual[axis]).abs() > 1e-10 * scale[axis].max(1e-300)
            {
                return Err("MULTICASE_EQUILIBRIUM_SUMMARY_MISMATCH".into());
            }
        }
    }
    Ok(())
}

fn check_work_consistency(
    mesh: &HexMesh,
    case: &NamedHexCase,
    displacement: &[[f64; 3]],
    reactions: &[[f64; 3]],
    summary: &Value,
) -> Result<(), String> {
    let n = mesh.nodes_m.len();
    if displacement.len() != n || reactions.len() != n {
        return Err("MULTICASE_WORK_INPUT_INVALID".into());
    }
    for c in &case.constraints {
        if c.node >= n
            || c.axis >= 3
            || !c.displacement_m.is_finite()
            || displacement[c.node][c.axis] != c.displacement_m
        {
            return Err("MULTICASE_PRESCRIBED_DISPLACEMENT_MISMATCH".into());
        }
    }
    let mut loads = vec![[0.0_f64; 3]; n];
    let mut corrections = vec![[0.0_f64; 3]; n];
    for load in &case.forces {
        if load.node >= n {
            return Err("MULTICASE_WORK_INPUT_INVALID".into());
        }
        for axis in 0..3 {
            let old = loads[load.node][axis];
            let value = load.force_n[axis];
            let next = old + value;
            corrections[load.node][axis] += if old.abs() >= value.abs() {
                (old - next) + value
            } else {
                (value - next) + old
            };
            loads[load.node][axis] = next;
        }
    }
    let (mut applied, mut support, mut applied_scale, mut support_scale) =
        (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for node in 0..n {
        for axis in 0..3 {
            let u = displacement[node][axis];
            let f = loads[node][axis] + corrections[node][axis];
            let r = reactions[node][axis];
            if !u.is_finite() || !f.is_finite() || !r.is_finite() {
                return Err("MULTICASE_WORK_INPUT_INVALID".into());
            }
            let a = u * f;
            let b = u * r;
            applied += a;
            support += b;
            applied_scale += a.abs();
            support_scale += b.abs();
        }
    }
    for (key, actual, scale, required) in [
        ("applied_work_j", applied, applied_scale, true),
        ("constraint_work_j", support, support_scale, false),
    ] {
        if !required && summary.get(key).is_none() {
            continue;
        }
        let reported = summary[key]
            .as_f64()
            .ok_or("MULTICASE_WORK_SUMMARY_INVALID")?;
        if !reported.is_finite()
            || !actual.is_finite()
            || !scale.is_finite()
            || (reported - actual).abs() > 1e-10 * scale.max(1e-300)
        {
            return Err("MULTICASE_WORK_SUMMARY_MISMATCH".into());
        }
    }
    Ok(())
}

/// Streaming verification keeps memory bounded by two individual field chunks.
struct TensorReader<'a> {
    dir: &'a Path,
    name: &'static str,
    manifest: FieldManifest,
    chunk: usize,
    position: usize,
    bytes: Vec<u8>,
}
impl<'a> TensorReader<'a> {
    fn new(dir: &'a Path, top: &Value, name: &'static str, count: usize) -> Result<Self, String> {
        let bytes = read_file(dir, &format!("{name}.manifest.json"))?;
        if top["chunked_fields"][name]["sha256"].as_str() != Some(&digest(&bytes)) {
            return Err("MULTICASE_FIELD_DIGEST_MISMATCH".into());
        }
        let manifest: FieldManifest =
            serde_json::from_slice(&bytes).map_err(|_| "MULTICASE_FIELD_INVALID")?;
        manifest.validate()?;
        if manifest.record_count != count as u64
            || top["mesh_sha256"].as_str() != Some(manifest.mesh_sha256.as_str())
            || top["ordering_sha256"].as_str() != Some(manifest.ordering_sha256.as_str())
            || !matches!(
                (name, &manifest.quantity),
                ("stress", gendesign_contracts::field::Quantity::Stress)
                    | ("strain", gendesign_contracts::field::Quantity::Strain)
            )
        {
            return Err("MULTICASE_FIELD_INVALID".into());
        }
        Ok(Self {
            dir,
            name,
            manifest,
            chunk: 0,
            position: 0,
            bytes: Vec::new(),
        })
    }
    fn next(&mut self) -> Result<[f64; 6], String> {
        if self.position == self.bytes.len() {
            let bytes = read_file(self.dir, &format!("{}-{:06}.bin", self.name, self.chunk))?;
            self.manifest.verify_chunk(self.chunk, &bytes)?;
            self.bytes = bytes;
            self.chunk += 1;
            self.position = 0;
        }
        let record = self
            .bytes
            .get(self.position..self.position + 48)
            .ok_or("MULTICASE_FIELD_INVALID")?;
        let mut values = [0.; 6];
        for axis in 0..6 {
            let mut raw = [0_u8; 8];
            raw.copy_from_slice(&record[axis * 8..axis * 8 + 8]);
            values[axis] = f64::from_le_bytes(raw);
        }
        self.position += 48;
        Ok(values)
    }
}

fn check_constitutive_record(
    stiffness: &gendesign_analysis::Matrix6,
    strain: [f64; 6],
    stress: [f64; 6],
) -> Result<(), String> {
    for axis in 0..6 {
        let (mut expected, mut scale) = (0.0_f64, 0.0_f64);
        for (j, value) in strain.iter().enumerate() {
            let term = stiffness[axis][j] * value;
            expected += term;
            scale += term.abs();
        }
        if !expected.is_finite()
            || !scale.is_finite()
            || !stress[axis].is_finite()
            || (stress[axis] - expected).abs() > 1e-9 * scale.max(1e-300)
        {
            return Err("MULTICASE_CONSTITUTIVE_MISMATCH".into());
        }
    }
    Ok(())
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

type StrainGeometry = ([[f64; 3]; 8], f64, [f64; 6]);

fn check_strain_record(
    mesh: &HexMesh,
    cell: &[usize; 8],
    displacement: &[[f64; 3]],
    natural: [f64; 3],
    actual: [f64; 6],
) -> Result<StrainGeometry, String> {
    const SIGNS: [[f64; 3]; 8] = [
        [-1., -1., -1.],
        [1., -1., -1.],
        [1., 1., -1.],
        [-1., 1., -1.],
        [-1., -1., 1.],
        [1., -1., 1.],
        [1., 1., 1.],
        [-1., 1., 1.],
    ];
    if cell
        .iter()
        .any(|&i| i >= mesh.nodes_m.len() || i >= displacement.len())
    {
        return Err("MULTICASE_STRAIN_MESH_INVALID".into());
    }
    let mut derivatives = [[0.0; 3]; 8];
    let mut tangent = [[0.0; 3]; 3];
    for a in 0..8 {
        for j in 0..3 {
            let s = SIGNS[a];
            derivatives[a][j] = s[j]
                * (1.0 + s[(j + 1) % 3] * natural[(j + 1) % 3])
                * (1.0 + s[(j + 2) % 3] * natural[(j + 2) % 3])
                / 8.0;
            for (k, value) in tangent[j].iter_mut().enumerate() {
                *value += (mesh.nodes_m[cell[a]][k] - mesh.nodes_m[cell[0]][k]) * derivatives[a][j];
            }
        }
    }
    let reciprocal = [
        cross(tangent[1], tangent[2]),
        cross(tangent[2], tangent[0]),
        cross(tangent[0], tangent[1]),
    ];
    let det = (0..3)
        .map(|k| tangent[0][k] * reciprocal[0][k])
        .sum::<f64>();
    let size = tangent
        .iter()
        .flatten()
        .fold(0.0_f64, |a, x| a.max(x.abs()));
    if !det.is_finite() || !size.is_finite() || size == 0.0 || det <= 1e-12 * size.powi(3) {
        return Err("MULTICASE_STRAIN_JACOBIAN_INVALID".into());
    }
    let (mut grad, mut scale) = ([[0.0_f64; 3]; 3], [[0.0_f64; 3]; 3]);
    let mut gradients = [[0.0; 3]; 8];
    for a in 0..8 {
        let mut shape_grad = [0.0; 3];
        for k in 0..3 {
            shape_grad[k] = (0..3)
                .map(|j| derivatives[a][j] * reciprocal[j][k] / det)
                .sum();
        }
        gradients[a] = shape_grad;
        for i in 0..3 {
            for j in 0..3 {
                let term = displacement[cell[a]][i] * shape_grad[j];
                grad[i][j] += term;
                scale[i][j] += term.abs();
            }
        }
    }
    let expected = [
        grad[0][0],
        grad[1][1],
        grad[2][2],
        grad[0][1] + grad[1][0],
        grad[1][2] + grad[2][1],
        grad[2][0] + grad[0][2],
    ];
    let scales = [
        scale[0][0],
        scale[1][1],
        scale[2][2],
        scale[0][1] + scale[1][0],
        scale[1][2] + scale[2][1],
        scale[2][0] + scale[0][2],
    ];
    for i in 0..6 {
        if !actual[i].is_finite()
            || !expected[i].is_finite()
            || !scales[i].is_finite()
            || (actual[i] - expected[i]).abs() > 1e-9 * scales[i].max(1e-300)
        {
            return Err("MULTICASE_STRAIN_DISPLACEMENT_MISMATCH".into());
        }
    }
    Ok((gradients, det, scales))
}

fn check_integrated_equilibrium(
    case: &NamedHexCase,
    internal: &[[f64; 3]],
    internal_abs: &[[f64; 3]],
    roundoff_bound: &[[f64; 3]],
    prescribed_internal: &[[f64; 3]],
    reactions: &[[f64; 3]],
    summary: &Value,
) -> Result<(), String> {
    let n = internal.len();
    if internal_abs.len() != n
        || roundoff_bound.len() != n
        || prescribed_internal.len() != n
        || reactions.len() != n
    {
        return Err("MULTICASE_INTEGRATED_INPUT_INVALID".into());
    }
    let mut loads = vec![[0.0_f64; 3]; n];
    let mut correction = vec![[0.0_f64; 3]; n];
    let mut fixed = vec![[false; 3]; n];
    for c in &case.constraints {
        if c.node >= n || c.axis >= 3 {
            return Err("MULTICASE_INTEGRATED_INPUT_INVALID".into());
        }
        fixed[c.node][c.axis] = true;
    }
    for load in &case.forces {
        if load.node >= n {
            return Err("MULTICASE_INTEGRATED_INPUT_INVALID".into());
        }
        for axis in 0..3 {
            let old = loads[load.node][axis];
            let v = load.force_n[axis];
            let next = old + v;
            correction[load.node][axis] += if old.abs() >= v.abs() {
                (old - next) + v
            } else {
                (v - next) + old
            };
            loads[load.node][axis] = next;
        }
    }
    let mut case_force_scale = 0.0_f64;
    for node in 0..n {
        for axis in 0..3 {
            case_force_scale +=
                (loads[node][axis] + correction[node][axis]).abs() + reactions[node][axis].abs();
        }
    }
    if !case_force_scale.is_finite() {
        return Err("MULTICASE_INTEGRATED_INPUT_INVALID".into());
    }
    let (mut residual, mut scale) = (0.0_f64, 0.0_f64);
    for node in 0..n {
        for axis in 0..3 {
            let f = loads[node][axis] + correction[node][axis];
            let p = internal[node][axis];
            let q = prescribed_internal[node][axis];
            let r = reactions[node][axis];
            let a = internal_abs[node][axis];
            let bound = roundoff_bound[node][axis];
            if [f, p, q, r, a, bound].iter().any(|x| !x.is_finite()) || bound < 0.0 {
                return Err("MULTICASE_INTEGRATED_INPUT_INVALID".into());
            }
            if fixed[node][axis] {
                let tol = 1e-8 * (a + f.abs() + r.abs()).max(1e-300)
                    + (128.0 * f64::EPSILON * bound).min(1e-8 * case_force_scale);
                if !tol.is_finite() || (p - f - r).abs() > tol {
                    return Err("MULTICASE_INTEGRATED_REACTION_MISMATCH".into());
                }
            } else {
                residual = residual.hypot(p - f);
                scale = scale.hypot(f).hypot(q);
            }
        }
    }
    let relative = if scale > 0.0 {
        residual / scale
    } else if residual == 0.0 {
        0.0
    } else {
        return Err("MULTICASE_INTEGRATED_RESIDUAL_MISMATCH".into());
    };
    let reported = summary["free_relative_residual"]
        .as_f64()
        .ok_or("MULTICASE_INTEGRATED_RESIDUAL_INVALID")?;
    if !residual.is_finite()
        || !scale.is_finite()
        || !relative.is_finite()
        || !reported.is_finite()
        || relative > 1e-8
        || (reported - relative).abs() > 1e-8
    {
        return Err("MULTICASE_INTEGRATED_RESIDUAL_MISMATCH".into());
    }
    Ok(())
}

fn check_integrated_energy(energy: f64, scale: f64, summary: &Value) -> Result<(), String> {
    let reported = summary["strain_energy_j"]
        .as_f64()
        .ok_or("MULTICASE_INTEGRATED_ENERGY_INVALID")?;
    if !reported.is_finite()
        || !energy.is_finite()
        || !scale.is_finite()
        || scale < 0.0
        || (reported - energy).abs() > 1e-8 * scale.max(1e-300)
    {
        return Err("MULTICASE_INTEGRATED_ENERGY_MISMATCH".into());
    }
    Ok(())
}

fn verify_constitutive_fields(
    dir: &Path,
    study: &HexStudy,
    case: &NamedHexCase,
) -> Result<(), String> {
    let top: Value = serde_json::from_slice(&read_file(dir, "manifest.json")?)
        .map_err(|_| "MULTICASE_MANIFEST_INVALID")?;
    let count = study
        .mesh
        .cells
        .len()
        .checked_mul(8)
        .ok_or("MULTICASE_FIELD_INVALID")?;
    let stiffness = study.material.part_stiffness()?;
    let displacement = read_nodal_field(dir, &top, "displacement", study.mesh.nodes_m.len())?;
    let reactions = read_nodal_field(dir, &top, "reaction", study.mesh.nodes_m.len())?;
    let summary: Value = serde_json::from_slice(&read_file(dir, "summary.json")?)
        .map_err(|_| "MULTICASE_INTEGRATED_RESIDUAL_INVALID")?;
    let n = study.mesh.nodes_m.len();
    let mut prescribed = vec![[0.0; 3]; n];
    for c in &case.constraints {
        if c.node >= n || c.axis >= 3 {
            return Err("MULTICASE_INTEGRATED_INPUT_INVALID".into());
        }
        prescribed[c.node][c.axis] = c.displacement_m;
    }
    let mut internal = vec![[0.0; 3]; n];
    let mut internal_abs = vec![[0.0; 3]; n];
    let mut roundoff_bound = vec![[0.0; 3]; n];
    let mut prescribed_internal = vec![[0.0; 3]; n];
    let (mut energy, mut energy_scale) = (0.0_f64, 0.0_f64);
    let mut strain = TensorReader::new(dir, &top, "strain", count)?;
    let mut stress = TensorReader::new(dir, &top, "stress", count)?;
    let g = 1.0 / 3.0_f64.sqrt();
    for cell in &study.mesh.cells {
        for x in [-g, g] {
            for y in [-g, g] {
                for z in [-g, g] {
                    let e = strain.next()?;
                    let (gradients, det, strain_scale) =
                        check_strain_record(&study.mesh, cell, &displacement, [x, y, z], e)?;
                    let sigma = stress.next()?;
                    check_constitutive_record(&stiffness, e, sigma)?;
                    let stress_bound: [f64; 6] = std::array::from_fn(|i| {
                        (0..6)
                            .map(|j| stiffness[i][j].abs() * strain_scale[j])
                            .sum()
                    });
                    for axis in 0..6 {
                        let term = 0.5 * det * e[axis] * sigma[axis];
                        energy += term;
                        energy_scale += term.abs();
                    }
                    let mut d = [[0.0; 3]; 3];
                    for a in 0..8 {
                        for i in 0..3 {
                            for j in 0..3 {
                                d[i][j] += prescribed[cell[a]][i] * gradients[a][j];
                            }
                        }
                    }
                    let prescribed_strain = [
                        d[0][0],
                        d[1][1],
                        d[2][2],
                        d[0][1] + d[1][0],
                        d[1][2] + d[2][1],
                        d[2][0] + d[0][2],
                    ];
                    let mut ps = [0.0; 6];
                    for i in 0..6 {
                        ps[i] = (0..6).map(|j| stiffness[i][j] * prescribed_strain[j]).sum();
                    }
                    for a in 0..8 {
                        let [gx, gy, gz] = gradients[a];
                        let force = |s: [f64; 6]| {
                            [
                                det * (gx * s[0] + gy * s[3] + gz * s[5]),
                                det * (gx * s[3] + gy * s[1] + gz * s[4]),
                                det * (gx * s[5] + gy * s[4] + gz * s[2]),
                            ]
                        };
                        let f = force(sigma);
                        let pf = force(ps);
                        let [gx, gy, gz] = [gx.abs(), gy.abs(), gz.abs()];
                        let bound = [
                            det * (gx * stress_bound[0]
                                + gy * stress_bound[3]
                                + gz * stress_bound[5]),
                            det * (gx * stress_bound[3]
                                + gy * stress_bound[1]
                                + gz * stress_bound[4]),
                            det * (gx * stress_bound[5]
                                + gy * stress_bound[4]
                                + gz * stress_bound[2]),
                        ];
                        let node = cell[a];
                        for axis in 0..3 {
                            internal[node][axis] += f[axis];
                            internal_abs[node][axis] += f[axis].abs();
                            roundoff_bound[node][axis] += bound[axis];
                            prescribed_internal[node][axis] += pf[axis];
                        }
                    }
                }
            }
        }
    }
    check_integrated_energy(energy, energy_scale, &summary)?;
    check_integrated_equilibrium(
        case,
        &internal,
        &internal_abs,
        &roundoff_bound,
        &prescribed_internal,
        &reactions,
        &summary,
    )
}

/// Shared numerical checks for an already identity-checked private case snapshot.
/// This does not authenticate execution or qualify CAD/material applicability.
pub(crate) fn verify_case_numerics(
    dir: &Path,
    study: &HexStudy,
    case: &NamedHexCase,
) -> Result<gendesign_analysis::equilibrium::GlobalEquilibriumReport, String> {
    verify_constitutive_fields(dir, study, case)?;
    verify_equilibrium_consistency(dir, &study.mesh, case)
}

fn read_nodal_field(
    dir: &Path,
    top: &Value,
    name: &str,
    nodes: usize,
) -> Result<Vec<[f64; 3]>, String> {
    let field_bytes = read_file(dir, &format!("{name}.manifest.json"))?;
    if top["chunked_fields"][name]["sha256"].as_str() != Some(&digest(&field_bytes)) {
        return Err("MULTICASE_EQUILIBRIUM_DIGEST_MISMATCH".into());
    }
    let field: FieldManifest =
        serde_json::from_slice(&field_bytes).map_err(|_| "MULTICASE_REACTION_INVALID")?;
    field.validate()?;
    if field.record_count != nodes as u64
        || !matches!(
            (name, &field.quantity),
            ("reaction", gendesign_contracts::field::Quantity::Reaction)
                | (
                    "displacement",
                    gendesign_contracts::field::Quantity::Displacement
                )
        )
    {
        return Err("MULTICASE_REACTION_INVALID".into());
    }
    let mut records = Vec::with_capacity(nodes);
    for i in 0..field.chunks.len() {
        let bytes = read_file(dir, &format!("{name}-{i:06}.bin"))?;
        field.verify_chunk(i, &bytes)?;
        for record in bytes.as_chunks::<24>().0 {
            let mut values = [0.0; 3];
            for axis in 0..3 {
                let mut raw = [0_u8; 8];
                raw.copy_from_slice(&record[axis * 8..axis * 8 + 8]);
                values[axis] = f64::from_le_bytes(raw);
            }
            records.push(values);
        }
    }
    Ok(records)
}

fn verify_equilibrium_consistency(
    dir: &Path,
    mesh: &HexMesh,
    case: &NamedHexCase,
) -> Result<gendesign_analysis::equilibrium::GlobalEquilibriumReport, String> {
    let top: Value = serde_json::from_slice(&read_file(dir, "manifest.json")?)
        .map_err(|_| "MULTICASE_MANIFEST_INVALID")?;
    let summary_bytes = read_file(dir, "summary.json")?;
    if top["summary_sha256"].as_str() != Some(&digest(&summary_bytes)) {
        return Err("MULTICASE_EQUILIBRIUM_DIGEST_MISMATCH".into());
    }
    let summary: Value = serde_json::from_slice(&summary_bytes)
        .map_err(|_| "MULTICASE_EQUILIBRIUM_SUMMARY_INVALID")?;
    let reactions = read_nodal_field(dir, &top, "reaction", mesh.nodes_m.len())?;
    let displacement = read_nodal_field(dir, &top, "displacement", mesh.nodes_m.len())?;
    check_equilibrium_consistency(mesh, case, &reactions, &summary)?;
    let report = gendesign_analysis::equilibrium::check(mesh, &case.forces, &reactions)?;
    check_work_consistency(mesh, case, &displacement, &reactions, &summary)?;
    Ok(report)
}
/// `frozen_input` and `expected_input_sha` must be obtained from the owning
/// job's immutable record. The result is not publication authorization.
pub fn verify(dir: &Path, frozen_input: &[u8], expected_input_sha: &str) -> Result<Value, String> {
    run(None, dir, frozen_input, expected_input_sha)
}
/// Stage verified blobs without creating project references or publishing a job result.
/// A failure can leave unreferenced blobs. A caller must fence and commit separately.
pub fn import(
    store: &Store,
    dir: &Path,
    frozen_input: &[u8],
    expected_input_sha: &str,
) -> Result<Value, String> {
    run(Some(store), dir, frozen_input, expected_input_sha)
}
fn run(
    store: Option<&Store>,
    dir: &Path,
    frozen_input: &[u8],
    expected_input_sha: &str,
) -> Result<Value, String> {
    if frozen_input.is_empty()
        || frozen_input.len() > MAX_ARTIFACT
        || !valid_digest(expected_input_sha)
        || digest(frozen_input) != expected_input_sha
    {
        return Err("MULTICASE_FROZEN_INPUT_MISMATCH".into());
    }
    let req: Request =
        serde_json::from_slice(frozen_input).map_err(|_| "MULTICASE_INPUT_INVALID")?;
    if req.schema_version != 1
        || req.revision_id.is_empty()
        || req.revision_id.len() > 128
        || !valid_digest(&req.source_surface_sha256)
        || !valid_digest(&req.process_sha256)
        || req
            .attempt
            .as_ref()
            .is_some_and(|a| !gendesign_contracts::valid_id(&a.job_id) || a.generation == 0)
        || !req.experimental_unqualified
    {
        return Err("MULTICASE_INPUT_INVALID".into());
    }
    req.study.validate_identity()?;
    if let Some(policy) = &req.mesh_screen_policy {
        gendesign_analysis::mesh_policy::enforce(&req.study.mesh, policy)?;
    }
    if let Some(guard) = &req.captured_cuboid_guard {
        gendesign_analysis::mesh_policy::enforce_captured_cuboid(
            &req.study.mesh,
            guard,
            &req.source_surface_sha256,
        )?;
    }
    if req
        .captured_cuboid_guard
        .as_ref()
        .is_some_and(|guard| guard.require_complete_boundary_replay)
    {
        let evidence = req
            .boundary_evidence
            .as_ref()
            .ok_or("BOUNDARY_EVIDENCE_REPLAY_INCOMPLETE")?;
        gendesign_contracts::research_boundary::require_complete_replay(
            evidence,
            &serde_json::to_value(&req.study).map_err(|e| e.to_string())?,
        )?;
    }
    if let Some(evidence) = &req.boundary_evidence {
        gendesign_contracts::research_boundary::validate_boundary_evidence(
            evidence,
            &serde_json::to_value(&req.study).map_err(|e| e.to_string())?,
        )?;
    }
    // A result with consistent zero fields can otherwise hide unconstrained
    // rigid motion. Independently apply the worker's bounded input refusals
    // before inspecting or staging any output artifacts.
    gendesign_analysis::fem::validate_block_study(&req.study)?;
    let raw = read_file(dir, "manifest.json")?;
    let top: Value = serde_json::from_slice(&raw).map_err(|_| "MULTICASE_MANIFEST_INVALID")?;
    let cases = top["cases"]
        .as_array()
        .ok_or("MULTICASE_MANIFEST_INVALID")?;
    if top["schema_version"] != 1
        || top["input_sha256"].as_str() != Some(expected_input_sha)
        || top["revision_id"].as_str() != Some(&req.revision_id)
        || top["qualification"] != "research_only_unqualified"
        || cases.len() != req.study.cases.len()
    {
        return Err("MULTICASE_STUDY_IDENTITY_MISMATCH".into());
    }
    let mut verified = Vec::new();
    let mesh_digest = digest(&serde_json::to_vec(&req.study.mesh).map_err(|e| e.to_string())?);
    let mut study_artifacts = Vec::new();
    if let Some(store) = store {
        study_artifacts.push(store.put(
            "research_study_input",
            "application/json",
            frozen_input,
        )?);
        study_artifacts.push(store.put("research_study_manifest", "application/json", &raw)?);
    }
    for (i, (case, entry)) in req.study.cases.iter().zip(cases).enumerate() {
        let input_name = format!("case-{i:03}.input.json");
        let dir_name = format!("case-{i:03}");
        let expected=serde_json::to_vec(&json!({"schema_version":1,"revision_id":req.revision_id,"source_surface_sha256":req.source_surface_sha256,"process_sha256":req.process_sha256,"experimental_unqualified":true,"case_id":case.name,"case":ElasticCase{mesh:req.study.mesh.clone(),material:req.study.material.clone(),constraints:case.constraints.clone(),forces:case.forces.clone()}})).map_err(|e|e.to_string())?;
        let expected_sha = digest(&expected);
        if entry["name"].as_str() != Some(&case.name)
            || entry["input_file"].as_str() != Some(&input_name)
            || entry["directory"].as_str() != Some(&dir_name)
            || entry["input_sha256"].as_str() != Some(&expected_sha)
            || read_file(dir, &input_name)? != expected
        {
            return Err("MULTICASE_CHILD_INPUT_MISMATCH".into());
        }
        let child = dir.join(&dir_name);
        let meta = fs::symlink_metadata(&child).map_err(|e| e.to_string())?;
        if !meta.is_dir() {
            return Err("MULTICASE_CHILD_DIRECTORY_INVALID".into());
        }
        let child_manifest = read_file(&child, "manifest.json")?;
        if entry["manifest_sha256"].as_str() != Some(&digest(&child_manifest)) {
            return Err("MULTICASE_CHILD_MANIFEST_MISMATCH".into());
        }
        let identity = NamedHexIdentity {
            revision: &req.revision_id,
            input_sha: &expected_sha,
            surface_sha: &req.source_surface_sha256,
            process_sha: &req.process_sha256,
            case_id: &case.name,
        };
        let receipt = if let Some(store) = store {
            study_artifacts.push(store.put(
                "research_case_input",
                "application/json",
                &expected,
            )?);
            import_named_hex(store, &child, &identity)?
        } else {
            verify_named_hex(&child, &identity)?
        };
        require_input_mesh(&receipt, &mesh_digest)?;
        let global_equilibrium = verify_equilibrium_consistency(&child, &req.study.mesh, case)?;
        verify_constitutive_fields(&child, &req.study, case)?;
        #[cfg(feature = "test-hooks")]
        if store.is_some()
            && i == 0
            && let Some(marker) = std::env::var_os("GENDESIGN_TEST_RESEARCH_IMPORT_READY")
        {
            use std::io::Write;
            let mut file = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(marker)
                .map_err(|e| e.to_string())?;
            let bytes = serde_json::to_vec(&json!({"boundary":"first_case_imported_before_second_case", "case_id":case.name,"artifacts":receipt["artifacts"]})).map_err(|e|e.to_string())?;
            file.write_all(&bytes)
                .and_then(|_| file.sync_all())
                .map_err(|e| e.to_string())?;
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
        let imported_manifest = receipt["artifacts"]
            .as_array()
            .ok_or("MULTICASE_RECEIPT_INVALID")?
            .iter()
            .filter(|a| a["role"] == "research_worker_manifest")
            .collect::<Vec<_>>();
        if imported_manifest.len() != 1
            || imported_manifest[0]["digest"].as_str() != entry["manifest_sha256"].as_str()
        {
            return Err("MULTICASE_CHILD_MANIFEST_CHANGED".into());
        }
        verified.push(
            json!({"case_id":case.name,"receipt":receipt,"global_equilibrium":global_equilibrium}),
        );
    }
    Ok(
        json!({"schema_version":1,"status":"verified_research_study_not_published","input_sha256":expected_input_sha,"outer_manifest_sha256":digest(&raw),"cases":verified,"study_artifacts":study_artifacts,"qualification":"research_only_unqualified"}),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod equilibrium_tests {
    use super::{
        check_constitutive_record, check_equilibrium_consistency, check_integrated_energy,
        check_integrated_equilibrium, check_strain_record, check_work_consistency,
    };
    use gendesign_analysis::{
        fem::{Constraint, HexMesh, NodalForce},
        multicase::NamedHexCase,
    };
    use serde_json::json;

    #[test]
    fn verifier_refuses_invalid_cases_before_reading_worker_artifacts() {
        let dir = tempfile::tempdir().unwrap();
        let mut input = json!({"schema_version":1,"revision_id":"revision","source_surface_sha256":"a".repeat(64),"process_sha256":"b".repeat(64),"experimental_unqualified":true,
            "study":{"schema_version":1,"mesh":{"nodes_m":[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]],"cells":[[0,1,2,3,4,5,6,7]]},
            "material":{"young_moduli_pa":[1e9,1e9,1e9],"shear_moduli_pa":[4e8,4e8,4e8],"poisson_ratios":[0.2,0.2,0.2],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},
            "cases":[{"name":"first","constraints":[],"forces":[]}]}});
        let verify = |value: &serde_json::Value| {
            let bytes = gendesign_contracts::canonical(value).unwrap();
            super::verify(dir.path(), &bytes, &gendesign_contracts::digest(&bytes))
        };
        assert_eq!(
            verify(&input).unwrap_err(),
            "MULTICASE_CASE_INVALID [first]: CONSTRAINT_RIGID_MODE"
        );
        let fixed: Vec<_> = [0, 3, 4, 7]
            .into_iter()
            .flat_map(|node| {
                (0..3).map(move |axis| json!({"node":node,"axis":axis,"displacement_m":0.}))
            })
            .collect();
        input["study"]["cases"][0]["constraints"] = json!(fixed);
        input["study"]["cases"][0]["forces"] = json!([{"node":99,"force_n":[0.,0.,0.]}]);
        assert_eq!(
            verify(&input).unwrap_err(),
            "MULTICASE_CASE_INVALID [first]: FORCE_INVALID"
        );
        input["study"]["cases"][0]["forces"] = json!([]);
        input["study"]["cases"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":"second","constraints":[],"forces":[]}));
        assert_eq!(
            verify(&input).unwrap_err(),
            "MULTICASE_CASE_INVALID [second]: CONSTRAINT_RIGID_MODE"
        );
        input["study"]["cases"].as_array_mut().unwrap().pop();
        input["study"]["material"]["young_moduli_pa"][0] = json!(-1.);
        assert!(
            verify(&input)
                .unwrap_err()
                .starts_with("MULTICASE_CASE_INVALID [first]: ")
        );
    }

    #[test]
    fn reconstructs_equilibrium_and_rejects_inconsistent_or_free_reactions() {
        let mesh = HexMesh {
            nodes_m: vec![[0., 0., 0.], [1., 0., 0.]],
            cells: vec![],
        };
        let mut case = NamedHexCase {
            name: "synthetic".into(),
            constraints: vec![Constraint {
                node: 0,
                axis: 1,
                displacement_m: 0.,
            }],
            forces: vec![NodalForce {
                node: 1,
                force_n: [0., 2., 0.],
            }],
        };
        let mut reactions = vec![[0., -2., 0.], [0., 0., 0.]];
        let mut summary = json!({"force_imbalance_n":[0.,0.,0.],"moment_imbalance_nm":[0.,0.,2.]});
        assert!(check_equilibrium_consistency(&mesh, &case, &reactions, &summary).is_ok());
        summary["moment_imbalance_nm"][2] = json!(1.);
        assert_eq!(
            check_equilibrium_consistency(&mesh, &case, &reactions, &summary).unwrap_err(),
            "MULTICASE_EQUILIBRIUM_SUMMARY_MISMATCH"
        );
        summary["moment_imbalance_nm"][2] = json!(2.);
        reactions[1][0] = 1e-20;
        assert_eq!(
            check_equilibrium_consistency(&mesh, &case, &reactions, &summary).unwrap_err(),
            "MULTICASE_REACTION_INVALID"
        );
        reactions[1][0] = 0.;
        case.forces[0].force_n[1] = 1e-200;
        reactions[0][1] = -1e-200;
        summary["moment_imbalance_nm"][2] = json!(1e-200);
        assert!(check_equilibrium_consistency(&mesh, &case, &reactions, &summary).is_ok());
        summary["moment_imbalance_nm"][2] = json!(2e-200);
        assert_eq!(
            check_equilibrium_consistency(&mesh, &case, &reactions, &summary).unwrap_err(),
            "MULTICASE_EQUILIBRIUM_SUMMARY_MISMATCH"
        );
    }

    #[test]
    fn checks_prescribed_displacements_and_both_work_terms() {
        let mesh = HexMesh {
            nodes_m: vec![[0., 0., 0.], [1., 0., 0.]],
            cells: vec![],
        };
        let case = NamedHexCase {
            name: "synthetic".into(),
            constraints: vec![Constraint {
                node: 0,
                axis: 1,
                displacement_m: 0.1,
            }],
            forces: vec![NodalForce {
                node: 1,
                force_n: [0., 2., 0.],
            }],
        };
        let mut u = vec![[0., 0.1, 0.], [0., 0.2, 0.]];
        let reactions = [[0., -2., 0.], [0., 0., 0.]];
        let mut summary = json!({"applied_work_j":0.4,"constraint_work_j":-0.2});
        assert!(check_work_consistency(&mesh, &case, &u, &reactions, &summary).is_ok());
        u[0][1] = 0.11;
        assert_eq!(
            check_work_consistency(&mesh, &case, &u, &reactions, &summary).unwrap_err(),
            "MULTICASE_PRESCRIBED_DISPLACEMENT_MISMATCH"
        );
        u[0][1] = 0.1;
        summary["applied_work_j"] = json!(0.5);
        assert_eq!(
            check_work_consistency(&mesh, &case, &u, &reactions, &summary).unwrap_err(),
            "MULTICASE_WORK_SUMMARY_MISMATCH"
        );
        summary["applied_work_j"] = json!(0.4);
        summary["constraint_work_j"] = json!(-0.3);
        assert_eq!(
            check_work_consistency(&mesh, &case, &u, &reactions, &summary).unwrap_err(),
            "MULTICASE_WORK_SUMMARY_MISMATCH"
        );
        summary.as_object_mut().unwrap().remove("constraint_work_j");
        assert!(check_work_consistency(&mesh, &case, &u, &reactions, &summary).is_ok());
        u[1][1] = 1e-200;
        summary["applied_work_j"] = json!(2e-200);
        assert!(check_work_consistency(&mesh, &case, &u, &reactions, &summary).is_ok());
        summary["applied_work_j"] = json!(4e-200);
        assert_eq!(
            check_work_consistency(&mesh, &case, &u, &reactions, &summary).unwrap_err(),
            "MULTICASE_WORK_SUMMARY_MISMATCH"
        );
    }

    #[test]
    fn work_keeps_small_load_after_cancelling_contributions() {
        let mesh = HexMesh {
            nodes_m: vec![[0., 0., 0.]],
            cells: vec![],
        };
        let case = NamedHexCase {
            name: "cancel".into(),
            constraints: vec![],
            forces: [1e16, 1., -1e16]
                .into_iter()
                .map(|force| NodalForce {
                    node: 0,
                    force_n: [force, 0., 0.],
                })
                .collect(),
        };
        let summary = json!({"applied_work_j":2.0,"constraint_work_j":0.0});
        assert!(
            check_work_consistency(&mesh, &case, &[[2., 0., 0.]], &[[0., 0., 0.]], &summary)
                .is_ok()
        );
    }

    #[test]
    fn checks_constitutive_components_and_tiny_scales() {
        let mut stiffness = [[0.0; 6]; 6];
        for (i, row) in stiffness.iter_mut().enumerate() {
            row[i] = 2.0;
        }
        stiffness[0][1] = 1.0;
        let strain = [1., 2., 3., 4., 5., 6.];
        let stress = [4., 4., 6., 8., 10., 12.];
        assert!(check_constitutive_record(&stiffness, strain, stress).is_ok());
        let mut wrong = stress;
        wrong[3] += 1.0;
        assert_eq!(
            check_constitutive_record(&stiffness, strain, wrong).unwrap_err(),
            "MULTICASE_CONSTITUTIVE_MISMATCH"
        );
        assert!(check_constitutive_record(&stiffness, [0.; 6], [0.; 6]).is_ok());
        let tiny = [1e-200, 0., 0., 0., 0., 0.];
        assert!(check_constitutive_record(&stiffness, tiny, [2e-200, 0., 0., 0., 0., 0.]).is_ok());
        assert!(check_constitutive_record(&stiffness, tiny, [3e-200, 0., 0., 0., 0., 0.]).is_err());
    }

    #[test]
    fn reconstructs_affine_and_rigid_strain_on_distorted_element() {
        let xyz = [
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [1., 0., 1.],
            [1., 1., 1.],
            [0., 1., 1.],
        ];
        let nodes: Vec<_> = xyz
            .iter()
            .map(|p| {
                [
                    100. + p[0] + 0.2 * p[1],
                    -40. + p[1] + 0.3 * p[2],
                    30. + p[2],
                ]
            })
            .collect();
        let cell = [0, 1, 2, 3, 4, 5, 6, 7];
        let mesh = HexMesh {
            nodes_m: nodes.clone(),
            cells: vec![cell],
        };
        let u: Vec<_> = nodes
            .iter()
            .map(|p| {
                [
                    2e-4 * p[0] + 1e-4 * p[1] + 2e-4 * p[2],
                    3e-4 * p[1] - 1e-4 * p[2],
                    4e-4 * p[2] - 2e-4 * p[1] + 5e-4 * p[0],
                ]
            })
            .collect();
        let expected = [2e-4, 3e-4, 4e-4, 1e-4, -3e-4, 7e-4];
        let g = 1. / 3.0_f64.sqrt();
        for x in [-g, g] {
            for y in [-g, g] {
                for z in [-g, g] {
                    assert!(check_strain_record(&mesh, &cell, &u, [x, y, z], expected).is_ok());
                    assert!(
                        check_strain_record(
                            &mesh,
                            &cell,
                            &[[0.4, -0.7, 0.2]; 8],
                            [x, y, z],
                            [0.; 6]
                        )
                        .is_ok()
                    );
                    let mut wrong = expected;
                    wrong[3] += 1e-4;
                    assert_eq!(
                        check_strain_record(&mesh, &cell, &u, [x, y, z], wrong).unwrap_err(),
                        "MULTICASE_STRAIN_DISPLACEMENT_MISMATCH"
                    );
                }
            }
        }
        let mut collapsed = mesh.clone();
        collapsed.nodes_m[4] = collapsed.nodes_m[0];
        collapsed.nodes_m[5] = collapsed.nodes_m[1];
        collapsed.nodes_m[6] = collapsed.nodes_m[2];
        collapsed.nodes_m[7] = collapsed.nodes_m[3];
        assert_eq!(
            check_strain_record(&collapsed, &cell, &u, [0., 0., 0.], [0.; 6]).unwrap_err(),
            "MULTICASE_STRAIN_JACOBIAN_INVALID"
        );
    }

    #[test]
    fn rejects_unbalanced_integrated_forces_and_wrong_reaction() {
        let case = NamedHexCase {
            name: "force".into(),
            constraints: vec![Constraint {
                node: 0,
                axis: 0,
                displacement_m: 0.,
            }],
            forces: vec![NodalForce {
                node: 1,
                force_n: [1., 0., 0.],
            }],
        };
        let mut internal = [[-1., 0., 0.], [1., 0., 0.]];
        let abs = [[1., 0., 0.], [1., 0., 0.]];
        let prescribed = [[0.; 3]; 2];
        let mut reactions = [[-1., 0., 0.], [0.; 3]];
        let summary = json!({"free_relative_residual":0.0});
        assert!(
            check_integrated_equilibrium(
                &case,
                &internal,
                &abs,
                &abs,
                &prescribed,
                &reactions,
                &summary
            )
            .is_ok()
        );
        internal[1][0] = 0.;
        assert_eq!(
            check_integrated_equilibrium(
                &case,
                &internal,
                &abs,
                &abs,
                &prescribed,
                &reactions,
                &summary
            )
            .unwrap_err(),
            "MULTICASE_INTEGRATED_RESIDUAL_MISMATCH"
        );
        internal[1][0] = 1.;
        reactions[0][0] = 0.;
        assert_eq!(
            check_integrated_equilibrium(
                &case,
                &internal,
                &abs,
                &abs,
                &prescribed,
                &reactions,
                &summary
            )
            .unwrap_err(),
            "MULTICASE_INTEGRATED_REACTION_MISMATCH"
        );
    }

    #[test]
    fn refuses_tiny_unbalanced_force_without_absolute_scale_floor() {
        let case = NamedHexCase {
            name: "tiny".into(),
            constraints: vec![],
            forces: vec![NodalForce {
                node: 0,
                force_n: [1e-40, 0., 0.],
            }],
        };
        assert_eq!(
            check_integrated_equilibrium(
                &case,
                &[[0.; 3]],
                &[[0.; 3]],
                &[[0.; 3]],
                &[[0.; 3]],
                &[[0.; 3]],
                &json!({"free_relative_residual":0.})
            )
            .unwrap_err(),
            "MULTICASE_INTEGRATED_RESIDUAL_MISMATCH"
        );
        let zero = NamedHexCase {
            name: "zero".into(),
            constraints: vec![],
            forces: vec![],
        };
        assert!(
            check_integrated_equilibrium(
                &zero,
                &[[0.; 3]],
                &[[0.; 3]],
                &[[0.; 3]],
                &[[0.; 3]],
                &[[0.; 3]],
                &json!({"free_relative_residual":0.})
            )
            .is_ok()
        );
        assert_eq!(
            check_integrated_equilibrium(
                &zero,
                &[[1e-40, 0., 0.]],
                &[[1e-40, 0., 0.]],
                &[[1e-40, 0., 0.]],
                &[[0.; 3]],
                &[[0.; 3]],
                &json!({"free_relative_residual":0.})
            )
            .unwrap_err(),
            "MULTICASE_INTEGRATED_RESIDUAL_MISMATCH"
        );
    }
    #[test]
    fn bounded_reaction_roundoff_preserves_near_zero_check() {
        let case = NamedHexCase {
            name: "roundoff".into(),
            constraints: vec![
                Constraint {
                    node: 0,
                    axis: 0,
                    displacement_m: 0.,
                },
                Constraint {
                    node: 0,
                    axis: 1,
                    displacement_m: 0.,
                },
            ],
            forces: vec![NodalForce {
                node: 0,
                force_n: [100., 0., 0.],
            }],
        };
        let internal = [[0.; 3]];
        let abs = [[0.; 3]];
        let prescribed = [[0.; 3]];
        let bound = [[100., 100., 0.]];
        let mut reactions = [[-100., 8e-16, 0.]];
        let summary = json!({"free_relative_residual":0.});
        assert!(
            check_integrated_equilibrium(
                &case,
                &internal,
                &abs,
                &bound,
                &prescribed,
                &reactions,
                &summary
            )
            .is_ok()
        );
        reactions[0][1] = 1e-5;
        assert_eq!(
            check_integrated_equilibrium(
                &case,
                &internal,
                &abs,
                &[[1e100; 3]],
                &prescribed,
                &reactions,
                &summary
            )
            .unwrap_err(),
            "MULTICASE_INTEGRATED_REACTION_MISMATCH"
        );
        assert!(
            check_integrated_equilibrium(
                &case,
                &internal,
                &abs,
                &[[f64::INFINITY; 3]],
                &prescribed,
                &reactions,
                &summary
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_overflowing_integrated_residual_scale() {
        let case = NamedHexCase {
            name: "overflow".into(),
            constraints: vec![],
            forces: vec![],
        };
        let internal = [[1., 0., 0.], [0.; 3]];
        let abs = [[1., 0., 0.], [0.; 3]];
        let prescribed = [[f64::MAX, 0., 0.], [f64::MAX, 0., 0.]];
        let reactions = [[0.; 3]; 2];
        assert_eq!(
            check_integrated_equilibrium(
                &case,
                &internal,
                &abs,
                &abs,
                &prescribed,
                &reactions,
                &json!({"free_relative_residual":0.0})
            )
            .unwrap_err(),
            "MULTICASE_INTEGRATED_RESIDUAL_MISMATCH"
        );
    }

    #[test]
    fn integrated_energy_handles_zero_tiny_and_mismatched_values() {
        assert!(check_integrated_energy(0., 0., &json!({"strain_energy_j":0.})).is_ok());
        assert!(
            check_integrated_energy(1e-200, 1e-200, &json!({"strain_energy_j":1e-200})).is_ok()
        );
        assert_eq!(
            check_integrated_energy(1e-200, 1e-200, &json!({"strain_energy_j":2e-200}))
                .unwrap_err(),
            "MULTICASE_INTEGRATED_ENERGY_MISMATCH"
        );
        assert!(
            check_integrated_energy(f64::INFINITY, 1., &json!({"strain_energy_j":1.})).is_err()
        );
    }
}
