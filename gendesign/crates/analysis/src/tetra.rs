//! Experimental linear tetrahedral elasticity. Mesh/source qualification and
//! safe integration into the durable service are separate Stage 2 gates.
use crate::{
    Matrix6, OrthotropicElastic,
    fem::{Constraint, NodalForce, accumulate_forces, stable_l2},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TetraMesh {
    pub nodes_m: Vec<[f64; 3]>,
    pub cells: Vec<[usize; 4]>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TetraCase {
    pub mesh: TetraMesh,
    pub material: OrthotropicElastic,
    pub constraints: Vec<Constraint>,
    pub forces: Vec<NodalForce>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TetraField {
    pub cell: usize,
    pub strain: [f64; 6],
    pub stress_pa: [f64; 6],
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TetraSolution {
    pub displacement_m: Vec<[f64; 3]>,
    pub reactions_n: Vec<[f64; 3]>,
    pub fields: Vec<TetraField>,
    pub relative_residual: f64,
    pub strain_energy_j: f64,
    /// Final applied-force dot displacement, not time-integrated work.
    pub applied_work_j: f64,
    /// Final support-reaction dot prescribed displacement.
    pub constraint_work_j: f64,
    /// Twice the strain energy minus applied and support force dot displacement.
    pub energy_balance_error_j: f64,
    pub force_imbalance_n: [f64; 3],
    pub moment_imbalance_nm: [f64; 3],
    pub iterations: usize,
}
const MAX_NODES: usize = 100_000;
const MAX_CELLS: usize = 500_000;
const MAX_ITERATIONS: usize = 20_000;
type BMatrix = [[f64; 12]; 6];
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[allow(clippy::needless_range_loop)]
fn strain_matrix(mesh: &TetraMesh, cell: &[usize; 4]) -> Result<(BMatrix, f64), String> {
    let a = mesh.nodes_m[cell[0]];
    let edge = [
        sub(mesh.nodes_m[cell[1]], a),
        sub(mesh.nodes_m[cell[2]], a),
        sub(mesh.nodes_m[cell[3]], a),
    ];
    let cross12 = cross(edge[1], edge[2]);
    let cross20 = cross(edge[2], edge[0]);
    let cross01 = cross(edge[0], edge[1]);
    let det = dot3(edge[0], cross12);
    let size = edge.iter().flatten().fold(0.0_f64, |m, x| m.max(x.abs()));
    if !det.is_finite() || size == 0.0 || det <= 1e-12 * size.powi(3) {
        return Err("TETRA_BAD_JACOBIAN".into());
    }
    let grad1 = cross12.map(|x| x / det);
    let grad2 = cross20.map(|x| x / det);
    let grad3 = cross01.map(|x| x / det);
    let grad0 = std::array::from_fn(|i| -(grad1[i] + grad2[i] + grad3[i]));
    let g = [grad0, grad1, grad2, grad3];
    let mut b = [[0.0; 12]; 6];
    for n in 0..4 {
        b[0][3 * n] = g[n][0];
        b[1][3 * n + 1] = g[n][1];
        b[2][3 * n + 2] = g[n][2];
        b[3][3 * n] = g[n][1];
        b[3][3 * n + 1] = g[n][0];
        b[4][3 * n + 1] = g[n][2];
        b[4][3 * n + 2] = g[n][1];
        b[5][3 * n] = g[n][2];
        b[5][3 * n + 2] = g[n][0];
    }
    Ok((b, det / 6.0))
}
#[allow(clippy::needless_range_loop)]
fn validate(case: &TetraCase) -> Result<BTreeMap<usize, f64>, String> {
    let m = &case.mesh;
    if m.nodes_m.len() < 4
        || m.nodes_m.len() > MAX_NODES
        || m.cells.is_empty()
        || m.cells.len() > MAX_CELLS
    {
        return Err("TETRA_SIZE_UNSUPPORTED".into());
    }
    if m.nodes_m
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > 1e6)
    {
        return Err("TETRA_COORDINATE_INVALID".into());
    }
    let mut used = BTreeSet::new();
    let mut cells = BTreeSet::new();
    let mut faces = BTreeMap::<[usize; 3], Vec<usize>>::new();
    let face_defs = [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]];
    for (i, c) in m.cells.iter().enumerate() {
        let mut local = BTreeSet::new();
        for &n in c {
            if n >= m.nodes_m.len() || !local.insert(n) {
                return Err("TETRA_CONNECTIVITY_INVALID".into());
            }
            used.insert(n);
        }
        let mut key = *c;
        key.sort_unstable();
        if !cells.insert(key) {
            return Err("TETRA_DUPLICATE_CELL".into());
        }
        strain_matrix(m, c)?;
        for f in face_defs {
            let mut face = f.map(|j| c[j]);
            face.sort_unstable();
            let owners = faces.entry(face).or_default();
            owners.push(i);
            if owners.len() > 2 {
                return Err("TETRA_NONMANIFOLD_FACE".into());
            }
        }
    }
    if used.len() != m.nodes_m.len() {
        return Err("TETRA_UNUSED_NODE".into());
    }
    let mut neighbors = vec![Vec::new(); m.cells.len()];
    for owners in faces.values() {
        if owners.len() == 2 {
            neighbors[owners[0]].push(owners[1]);
            neighbors[owners[1]].push(owners[0]);
        }
    }
    let mut visited = BTreeSet::new();
    let mut stack = vec![0];
    while let Some(i) = stack.pop() {
        if visited.insert(i) {
            stack.extend(neighbors[i].iter().copied());
        }
    }
    if visited.len() != m.cells.len() {
        return Err("TETRA_NOT_FACE_CONNECTED".into());
    }
    if case.constraints.len() > m.nodes_m.len() * 3 || case.forces.len() > m.nodes_m.len() * 8 {
        return Err("TETRA_LOAD_LIMIT".into());
    }
    let mut fixed = BTreeMap::new();
    for c in &case.constraints {
        if c.node >= m.nodes_m.len() || c.axis >= 3 || !c.displacement_m.is_finite() {
            return Err("CONSTRAINT_INVALID".into());
        }
        if fixed
            .insert(c.node * 3 + c.axis, c.displacement_m)
            .is_some()
        {
            return Err("CONSTRAINT_DUPLICATE".into());
        }
    }
    for f in &case.forces {
        if f.node >= m.nodes_m.len() || f.force_n.iter().any(|x| !x.is_finite() || x.abs() > 1e12) {
            return Err("FORCE_INVALID".into());
        }
    }
    // Check rigid-body modes; geometrically overlapping elements and self-intersection
    // are separate mesh-qualification checks, not guaranteed by this test.
    let mut center = [0.0; 3];
    for p in &m.nodes_m {
        for i in 0..3 {
            center[i] += p[i] / m.nodes_m.len() as f64;
        }
    }
    let mut extent = 0.0_f64;
    for p in &m.nodes_m {
        for i in 0..3 {
            extent = extent.max((p[i] - center[i]).abs());
        }
    }
    if extent == 0.0 {
        return Err("TETRA_DEGENERATE".into());
    }
    let mut gram = [[0.0; 6]; 6];
    for &dof in fixed.keys() {
        let p = m.nodes_m[dof / 3];
        let q = std::array::from_fn::<_, 3, _>(|i| (p[i] - center[i]) / extent);
        let modes = [
            [1., 0., 0., 0., q[2], -q[1]],
            [0., 1., 0., -q[2], 0., q[0]],
            [0., 0., 1., q[1], -q[0], 0.],
        ];
        let v = modes[dof % 3];
        for i in 0..6 {
            for j in 0..6 {
                gram[i][j] += v[i] * v[j];
            }
        }
    }
    let mut l = [[0.0; 6]; 6];
    for i in 0..6 {
        for j in 0..=i {
            let mut v = gram[i][j];
            for k in 0..j {
                v -= l[i][k] * l[j][k];
            }
            if i == j {
                if !v.is_finite() || v <= 1e-10 {
                    return Err("CONSTRAINT_RIGID_MODE".into());
                }
                l[i][j] = v.sqrt();
            } else {
                l[i][j] = v / l[j][j];
            }
        }
    }
    Ok(fixed)
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn matvec(rows: &[BTreeMap<usize, f64>], x: &[f64]) -> Vec<f64> {
    rows.iter()
        .map(|r| r.iter().map(|(i, v)| x[*i] * v).sum())
        .collect()
}
#[allow(clippy::needless_range_loop)]
fn assemble(m: &TetraMesh, c: &Matrix6) -> Result<Vec<BTreeMap<usize, f64>>, String> {
    let mut rows = vec![BTreeMap::new(); m.nodes_m.len() * 3];
    for cell in &m.cells {
        let (b, volume) = strain_matrix(m, cell)?;
        let mut cb = [[0.0; 12]; 6];
        for i in 0..6 {
            for j in 0..12 {
                for k in 0..6 {
                    cb[i][j] += c[i][k] * b[k][j];
                }
            }
        }
        for i in 0..12 {
            let row = cell[i / 3] * 3 + i % 3;
            for j in 0..12 {
                let col = cell[j / 3] * 3 + j % 3;
                let mut k = 0.0;
                for a in 0..6 {
                    k += b[a][i] * cb[a][j];
                }
                *rows[row].entry(col).or_insert(0.0) += k * volume;
            }
        }
    }
    if rows.iter().flat_map(|r| r.values()).any(|v| !v.is_finite()) {
        return Err("ASSEMBLY_OVERFLOW".into());
    }
    Ok(rows)
}
/// Full integration is exact for linear tetrahedra with constant constitutive
/// properties. This routine is experimental and not a production backend.
#[allow(clippy::needless_range_loop)]
pub fn solve(case: &TetraCase) -> Result<TetraSolution, String> {
    let fixed = validate(case)?;
    let c = case.material.part_stiffness()?;
    let rows = assemble(&case.mesh, &c)?;
    let n = rows.len();
    let force = accumulate_forces(case.mesh.nodes_m.len(), &case.forces)?;
    let mut u = vec![0.0; n];
    for (&i, &v) in &fixed {
        u[i] = v;
    }
    let initial = matvec(&rows, &u);
    let mut rhs = vec![0.0; n];
    for i in 0..n {
        if !fixed.contains_key(&i) {
            rhs[i] = force[i] - initial[i];
        }
    }
    let magnitude = stable_l2(&rhs);
    if !magnitude.is_finite() {
        return Err("SOLVE_OVERFLOW".into());
    }
    let mut r = rhs;
    let mut z = vec![0.0; n];
    let mut diag = vec![1.0; n];
    for i in 0..n {
        if !fixed.contains_key(&i) {
            diag[i] = *rows[i].get(&i).ok_or("SOLVE_ZERO_DIAGONAL")?;
            if !diag[i].is_finite() || diag[i] <= 0.0 {
                return Err("SOLVE_BAD_DIAGONAL".into());
            }
            z[i] = r[i] / diag[i];
        }
    }
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let mut iterations = 0;
    while magnitude > 0.0 && stable_l2(&r) / magnitude > 1e-10 {
        if iterations >= MAX_ITERATIONS {
            return Err("SOLVE_NONCONVERGED".into());
        }
        let mut ap = matvec(&rows, &p);
        for i in fixed.keys() {
            ap[*i] = 0.0;
        }
        let pap = dot(&p, &ap);
        if !pap.is_finite() || pap <= 0.0 || !rz.is_finite() || rz <= 0.0 {
            return Err("SOLVE_BREAKDOWN".into());
        }
        let alpha = rz / pap;
        for i in 0..n {
            u[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
            z[i] = r[i] / diag[i];
        }
        let next = dot(&r, &z);
        if !next.is_finite() {
            return Err("SOLVE_OVERFLOW".into());
        }
        if next <= 0.0 {
            if stable_l2(&r) / magnitude > 1e-10 {
                return Err("SOLVE_UNDERFLOW".into());
            }
            iterations += 1;
            break;
        }
        let beta = next / rz;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        rz = next;
        iterations += 1;
    }
    let internal = matvec(&rows, &u);
    let mut err = 0.0_f64;
    let mut scale = 0.0_f64;
    for i in 0..n {
        if !fixed.contains_key(&i) {
            err = err.hypot(internal[i] - force[i]);
            scale = scale.hypot(force[i]).hypot(initial[i]);
        }
    }
    let residual = err / scale.max(1e-30);
    if !residual.is_finite() || residual > 1e-8 {
        return Err("SOLVE_RESIDUAL_FAILED".into());
    }
    let energy = 0.5 * dot(&u, &internal);
    let work = dot(&u, &force);
    let mut displacement = vec![[0.0; 3]; case.mesh.nodes_m.len()];
    let mut reactions = displacement.clone();
    for i in 0..n {
        displacement[i / 3][i % 3] = u[i];
        if fixed.contains_key(&i) {
            reactions[i / 3][i % 3] = internal[i] - force[i];
        }
    }
    let constraint_work: f64 = displacement
        .iter()
        .zip(&reactions)
        .map(|(u, r)| u.iter().zip(r).map(|(x, f)| x * f).sum::<f64>())
        .sum();
    let energy_balance_error = 2.0 * energy - work - constraint_work;
    if !constraint_work.is_finite() || !energy_balance_error.is_finite() {
        return Err("SOLVE_OVERFLOW".into());
    }
    let mut total = [0.0; 3];
    let mut moment = [0.0; 3];
    for (i, pos) in case.mesh.nodes_m.iter().enumerate() {
        let f = std::array::from_fn::<_, 3, _>(|j| force[i * 3 + j] + reactions[i][j]);
        let torque = cross(*pos, f);
        for j in 0..3 {
            total[j] += f[j];
            moment[j] += torque[j];
        }
    }
    let mut fields = Vec::with_capacity(case.mesh.cells.len());
    for (i, cell) in case.mesh.cells.iter().enumerate() {
        let (b, _) = strain_matrix(&case.mesh, cell)?;
        let mut strain = [0.0; 6];
        let mut stress = [0.0; 6];
        for k in 0..6 {
            for j in 0..12 {
                strain[k] += b[k][j] * u[3 * cell[j / 3] + j % 3];
            }
        }
        for k in 0..6 {
            for j in 0..6 {
                stress[k] += c[k][j] * strain[j];
            }
        }
        fields.push(TetraField {
            cell: i,
            strain,
            stress_pa: stress,
        });
    }
    Ok(TetraSolution {
        displacement_m: displacement,
        reactions_n: reactions,
        fields,
        relative_residual: residual,
        strain_energy_j: energy,
        applied_work_j: work,
        constraint_work_j: constraint_work,
        energy_balance_error_j: energy_balance_error,
        force_imbalance_n: total,
        moment_imbalance_nm: moment,
        iterations,
    })
}

/// Per-node result of uniform traction over selected exterior tetrahedron faces.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TetraSurfaceLoad {
    pub faces: Vec<[usize; 3]>,
    pub resultant_n: [f64; 3],
    pub moment_origin_m: [f64; 3],
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntegratedTetraLoad {
    pub forces: Vec<NodalForce>,
    pub area_m2: f64,
    pub centroid_m: [f64; 3],
    pub total_force_n: [f64; 3],
    pub total_moment_nm: [f64; 3],
}
/// Integrate a prescribed resultant on actual exterior triangles. This checks
/// mesh incidence, not whether these facets represent the intended CAD region.
pub fn integrate_surface(
    mesh: &TetraMesh,
    load: &TetraSurfaceLoad,
) -> Result<IntegratedTetraLoad, String> {
    if mesh.nodes_m.len() > MAX_NODES
        || mesh.cells.len() > MAX_CELLS
        || load.faces.is_empty()
        || load.faces.len() > MAX_CELLS * 4
        || load
            .resultant_n
            .iter()
            .chain(&load.moment_origin_m)
            .any(|v| !v.is_finite())
    {
        return Err("LOAD_PATCH_INVALID".into());
    }
    let mut incidence = BTreeMap::<[usize; 3], usize>::new();
    let definitions = [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]];
    for cell in &mesh.cells {
        if cell.iter().any(|i| *i >= mesh.nodes_m.len()) {
            return Err("TETRA_CONNECTIVITY_INVALID".into());
        }
        for definition in definitions {
            let mut key = definition.map(|j| cell[j]);
            key.sort_unstable();
            *incidence.entry(key).or_default() += 1;
        }
    }
    let mut seen = BTreeSet::new();
    let mut weights = BTreeMap::<usize, f64>::new();
    let mut area = 0.0;
    let mut first = [0.0; 3];
    for face in &load.faces {
        let mut key = *face;
        key.sort_unstable();
        if !seen.insert(key) {
            return Err("LOAD_FACE_DUPLICATE".into());
        }
        if incidence.get(&key) != Some(&1) {
            return Err("LOAD_FACE_NOT_EXTERIOR".into());
        }
        let [a, b, c] = face.map(|i| mesh.nodes_m[i]);
        if [a, b, c].iter().flatten().any(|v| !v.is_finite()) {
            return Err("TETRA_COORDINATE_INVALID".into());
        }
        let n = cross(sub(b, a), sub(c, a));
        let tri_area = 0.5 * dot3(n, n).sqrt();
        if !tri_area.is_finite() || tri_area <= 0.0 {
            return Err("LOAD_FACE_DEGENERATE".into());
        }
        area += tri_area;
        for i in 0..3 {
            first[i] += tri_area * (a[i] + b[i] + c[i]) / 3.0;
        }
        for &i in face {
            *weights.entry(i).or_default() += tri_area / 3.0;
        }
    }
    if !area.is_finite() || area <= 0.0 {
        return Err("LOAD_AREA_INVALID".into());
    }
    let centroid = first.map(|x| x / area);
    let mut forces = Vec::new();
    let mut total = [0.0; 3];
    let mut moment = [0.0; 3];
    for (node, w) in weights {
        let force = load.resultant_n.map(|v| v * w / area);
        let torque = cross(sub(mesh.nodes_m[node], load.moment_origin_m), force);
        for i in 0..3 {
            total[i] += force[i];
            moment[i] += torque[i];
        }
        forces.push(NodalForce {
            node,
            force_n: force,
        });
    }
    if total.iter().chain(&moment).any(|v| !v.is_finite()) {
        return Err("LOAD_INTEGRATION_OVERFLOW".into());
    }
    Ok(IntegratedTetraLoad {
        forces,
        area_m2: area,
        centroid_m: centroid,
        total_force_n: total,
        total_moment_nm: moment,
    })
}
