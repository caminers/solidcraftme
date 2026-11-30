//! Exact global geometry certificate for median Hex maps of convex cone partitions.
//!
//! Recomputes a rational reference's complete convex hull, boundary complex and
//! median ancestry, then bounds the actual rounding displacement globally.
//! See docs/research/median-global-map-proof.md. Native-source authority,
//! geometry-error limits, material/solve qualification and admission are separate.
use crate::{
    boundary_separation::{Certificate, pair},
    exact_cell_injectivity::BITS,
    exact_jacobian::components,
    median_hex::MedianHexConstruction,
};
use num_bigint::{BigInt, Sign};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_NODES: usize = 20_000;
const MAX_TETS: usize = 2_500;
const MAX_LATTICE_BITS: u64 = 2_048;
const MAX_HULL_DOTS: usize = 40_000_000;
const MAX_HULL_TRIPLES: usize = 1_000_000;
const MAX_PAIR_VISITS: usize = 1_000_000;
const MAX_EXPONENT_SPAN: i32 = 256;
pub(crate) const ORDERS: [[usize; 4]; 4] = [[0, 1, 2, 3], [1, 2, 0, 3], [2, 0, 1, 3], [3, 1, 0, 2]];
const SUBSETS: [&[usize]; 8] = [
    &[0],
    &[0, 1],
    &[0, 1, 2],
    &[0, 2],
    &[0, 3],
    &[0, 1, 3],
    &[0, 1, 2, 3],
    &[0, 2, 3],
];
const HEX_FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
const TET_FACES: [[usize; 3]; 4] = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
type Point = [BigInt; 3];
type Matrix = [Point; 3];
type Plane = [BigInt; 4];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceCone {
    pub schema_version: u32,
    /// Reduced integer or numerator/positive-denominator SI coordinates.
    pub nodes_m_rational: Vec<[String; 3]>,
    /// Positive tetrahedra, each with exactly one occurrence of interior_node.
    pub cells: Vec<[usize; 4]>,
    pub interior_node: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ExactBound {
    pub numerator: String,
    pub denominator: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct GlobalMedianReport {
    pub schema_version: u32,
    pub reference_sha256: String,
    pub actual_mesh_sha256: String,
    pub parent_tetrahedra: usize,
    pub hex_cells: usize,
    pub reference_boundary_triangles: usize,
    pub reference_convex_hull_facets: usize,
    pub reference_triangle_pairs: usize,
    pub reference_axis_tests: usize,
    pub hull_dot_products: usize,
    pub hull_candidate_triples: usize,
    pub continuous_internal_quad_faces: usize,
    pub cell_displacement_lipschitz_bounds: Vec<ExactBound>,
    pub maximum_displacement_lipschitz_bound: ExactBound,
    /// Bounds matching-parameter displacement throughout every trilinear cell.
    pub maximum_node_error_squared_m2: ExactBound,
    pub global_map_injectivity_certified: bool,
    pub native_source_authority_checked: bool,
    pub analysis_admitted: bool,
    pub qualification: &'static str,
}

fn abs(x: BigInt) -> BigInt {
    if x.sign() == Sign::Minus { -x } else { x }
}
pub(crate) fn gcd(mut a: BigInt, mut b: BigInt) -> BigInt {
    a = abs(a);
    b = abs(b);
    while b.sign() != Sign::NoSign {
        let r = &a % &b;
        a = b;
        b = r;
    }
    a
}
pub(crate) fn sub(a: &Point, b: &Point) -> Point {
    std::array::from_fn(|i| &a[i] - &b[i])
}
fn cross(a: &Point, b: &Point) -> Point {
    [
        &a[1] * &b[2] - &a[2] * &b[1],
        &a[2] * &b[0] - &a[0] * &b[2],
        &a[0] * &b[1] - &a[1] * &b[0],
    ]
}
fn dot(a: &Point, b: &Point) -> BigInt {
    &a[0] * &b[0] + &a[1] * &b[1] + &a[2] * &b[2]
}
pub(crate) fn det(a: &Matrix) -> BigInt {
    dot(&a[0], &cross(&a[1], &a[2]))
}
pub(crate) fn adjugate(a: &Matrix) -> Matrix {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let r: Vec<_> = (0..3).filter(|k| *k != j).collect();
            let c: Vec<_> = (0..3).filter(|k| *k != i).collect();
            let v = &a[r[0]][c[0]] * &a[r[1]][c[1]] - &a[r[0]][c[1]] * &a[r[1]][c[0]];
            if (i + j) % 2 == 0 { v } else { -v }
        })
    })
}
fn sorted<const N: usize>(mut a: [usize; N]) -> [usize; N] {
    a.sort_unstable();
    a
}
fn integer(text: &str, positive: bool) -> Result<BigInt, String> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty()
        || digits.len() > 80
        || !digits.bytes().all(|x| x.is_ascii_digit())
        || digits.len() > 1 && digits.starts_with('0')
        || positive && (text.starts_with('-') || text == "0")
        || text == "-0"
    {
        return Err("GLOBAL_MEDIAN_RATIONAL_INTEGER_INVALID".into());
    }
    BigInt::parse_bytes(text.as_bytes(), 10).ok_or("GLOBAL_MEDIAN_RATIONAL_PARSE".into())
}
fn rational(text: &str) -> Result<(BigInt, BigInt), String> {
    if text.len() > 161 {
        return Err("GLOBAL_MEDIAN_RATIONAL_LIMIT".into());
    }
    let fields: Vec<_> = text.split('/').collect();
    if fields.is_empty() || fields.len() > 2 {
        return Err("GLOBAL_MEDIAN_RATIONAL_INVALID".into());
    }
    let n = integer(fields[0], false)?;
    let d = if fields.len() == 2 {
        integer(fields[1], true)?
    } else {
        BigInt::from(1)
    };
    if gcd(n.clone(), d.clone()) != BigInt::from(1) {
        return Err("GLOBAL_MEDIAN_RATIONAL_NOT_REDUCED".into());
    }
    if abs(n.clone()) > &d * 1_000_000 {
        return Err("GLOBAL_MEDIAN_COORDINATE_LIMIT".into());
    }
    Ok((n, d))
}
fn grow_scale(scale: &mut BigInt, denominator: &BigInt) -> Result<(), String> {
    *scale = (&*scale / gcd(scale.clone(), denominator.clone())) * denominator;
    if scale.bits() > MAX_LATTICE_BITS {
        return Err("GLOBAL_MEDIAN_LATTICE_PRECISION_LIMIT".into());
    }
    Ok(())
}
pub(crate) struct Lattice {
    pub parent: Vec<Point>,
    pub actual: Vec<Point>,
    pub scale: BigInt,
}
fn lattice(reference: &ReferenceCone, con: &MedianHexConstruction) -> Result<Lattice, String> {
    lattice_points(reference, &con.mesh.nodes_m, 1)
}
pub(crate) fn lattice_points(
    reference: &ReferenceCone,
    nodes: &[[f64; 3]],
    extra_denominator: u32,
) -> Result<Lattice, String> {
    let mut scale = BigInt::from(1);
    let mut refs = Vec::new();
    for p in &reference.nodes_m_rational {
        let mut row = Vec::new();
        for x in p {
            let q = rational(x)?;
            grow_scale(&mut scale, &q.1)?;
            row.push(q);
        }
        refs.push(row);
    }
    let (mut low, mut high) = (i32::MAX, i32::MIN);
    let mut actual = Vec::new();
    for point in nodes {
        let mut row = Vec::new();
        for x in point {
            if !x.is_finite() || x.abs() > 1e6 {
                return Err("GLOBAL_MEDIAN_ACTUAL_COORDINATE_INVALID".into());
            }
            let p = components(*x)?;
            if p.0 != 0 {
                low = low.min(p.1);
                high = high.max(p.1);
            }
            row.push(p);
        }
        actual.push(row);
    }
    if low == i32::MAX || high - low > MAX_EXPONENT_SPAN {
        return Err("GLOBAL_MEDIAN_EXPONENT_SPAN_UNSUPPORTED".into());
    }
    if low < 0 {
        grow_scale(&mut scale, &(BigInt::from(1) << ((-low) as usize)))?;
    }
    // Multiplying by 12 also makes every subset mean (sizes 1..4) integral.
    scale *= 12;
    scale *= extra_denominator;
    let parent: Vec<Point> = refs
        .into_iter()
        .map(|row| std::array::from_fn(|j| &row[j].0 * (&scale / &row[j].1)))
        .collect();
    let actual: Vec<Point> = actual
        .into_iter()
        .map(|row| {
            std::array::from_fn(|j| {
                let (n, e) = row[j];
                if n == 0 {
                    BigInt::from(0)
                } else if e >= 0 {
                    (&scale * n) << (e as usize)
                } else {
                    (&scale / (BigInt::from(1) << ((-e) as usize))) * n
                }
            })
        })
        .collect();
    Ok(Lattice {
        parent,
        actual,
        scale,
    })
}
fn normalized_plane(a: &Point, b: &Point, c: &Point) -> Result<Plane, String> {
    let n = cross(&sub(b, a), &sub(c, a));
    let mut divisor = BigInt::from(0);
    for x in &n {
        divisor = gcd(divisor, x.clone());
    }
    if divisor.sign() == Sign::NoSign {
        return Err("GLOBAL_MEDIAN_REFERENCE_DEGENERATE_TRIANGLE".into());
    }
    let offset = dot(&n, a);
    divisor = gcd(divisor, offset.clone());
    Ok([
        &n[0] / &divisor,
        &n[1] / &divisor,
        &n[2] / &divisor,
        offset / divisor,
    ])
}
fn plane_value(plane: &Plane, p: &Point) -> BigInt {
    &plane[0] * &p[0] + &plane[1] * &p[1] + &plane[2] * &p[2] - &plane[3]
}
fn orient(a: &[BigInt; 2], b: &[BigInt; 2], c: &[BigInt; 2]) -> BigInt {
    (&b[0] - &a[0]) * (&c[1] - &a[1]) - (&b[1] - &a[1]) * (&c[0] - &a[0])
}
fn hull_area(mut points: Vec<[BigInt; 2]>) -> BigInt {
    points.sort();
    points.dedup();
    let mut halves = Vec::new();
    for seq in [points.clone(), points.into_iter().rev().collect()] {
        let mut chain: Vec<[BigInt; 2]> = Vec::new();
        for p in seq {
            while chain.len() >= 2
                && orient(&chain[chain.len() - 2], &chain[chain.len() - 1], &p).sign() != Sign::Plus
            {
                chain.pop();
            }
            chain.push(p);
        }
        chain.pop();
        halves.extend(chain);
    }
    let mut twice_area = BigInt::from(0);
    for i in 0..halves.len() {
        let a = &halves[i];
        let b = &halves[(i + 1) % halves.len()];
        twice_area += &a[0] * &b[1] - &a[1] * &b[0];
    }
    abs(twice_area)
}

struct ReferenceReport {
    triangles: Vec<[usize; 3]>,
    facets: usize,
    pairs: usize,
    axes: usize,
    dots: usize,
    triples: usize,
}
fn reference_partition(
    reference: &ReferenceCone,
    points: &[Point],
) -> Result<ReferenceReport, String> {
    if points.iter().cloned().collect::<BTreeSet<_>>().len() != points.len() {
        return Err("GLOBAL_MEDIAN_REFERENCE_COINCIDENT_NODES".into());
    }
    let center = reference.interior_node;
    let mut used = BTreeSet::new();
    let mut tetrahedra = BTreeSet::new();
    let mut triangles = Vec::new();
    let mut planes: BTreeMap<Plane, Vec<[usize; 3]>> = BTreeMap::new();
    let mut dots = 0;
    for tet in &reference.cells {
        let key = sorted(*tet);
        if key[3] >= points.len() || key.windows(2).any(|w| w[0] == w[1]) || !tet.contains(&center)
        {
            return Err("GLOBAL_MEDIAN_REFERENCE_CONE_CONNECTIVITY".into());
        }
        if !tetrahedra.insert(key) {
            return Err("GLOBAL_MEDIAN_REFERENCE_DUPLICATE_TET".into());
        }
        used.extend(tet.iter().copied());
        let edges = [1, 2, 3].map(|j| sub(&points[tet[j]], &points[tet[0]]));
        if det(&edges).sign() != Sign::Plus {
            return Err("GLOBAL_MEDIAN_REFERENCE_NONPOSITIVE_TET".into());
        }
        let local = TET_FACES
            .iter()
            .find(|f| f.iter().all(|i| tet[*i] != center))
            .ok_or("GLOBAL_MEDIAN_REFERENCE_CONE_FACE")?;
        let tri = local.map(|i| tet[i]);
        let plane = normalized_plane(&points[tri[0]], &points[tri[1]], &points[tri[2]])?;
        for p in points {
            dots += 1;
            if dots > MAX_HULL_DOTS {
                return Err("GLOBAL_MEDIAN_HULL_WORK_LIMIT".into());
            }
            if plane_value(&plane, p).sign() == Sign::Plus {
                return Err("GLOBAL_MEDIAN_REFERENCE_NOT_CONVEX".into());
            }
        }
        if plane_value(&plane, &points[center]).sign() != Sign::Minus {
            return Err("GLOBAL_MEDIAN_REFERENCE_CENTER_NOT_STRICT".into());
        }
        planes.entry(plane).or_default().push(tri);
        triangles.push(tri);
    }
    if used.len() != points.len() {
        return Err("GLOBAL_MEDIAN_REFERENCE_UNUSED_NODE".into());
    }
    let mut edges: BTreeMap<[usize; 2], Vec<[usize; 2]>> = BTreeMap::new();
    for t in &triangles {
        for [a, b] in [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]] {
            edges.entry(sorted([a, b])).or_default().push([a, b]);
        }
    }
    if edges
        .values()
        .any(|e| e.len() != 2 || e[0] != [e[1][1], e[1][0]])
    {
        return Err("GLOBAL_MEDIAN_REFERENCE_OPEN_OR_NONMANIFOLD_EDGE".into());
    }
    let boundary: Vec<_> = (0..points.len()).filter(|i| *i != center).collect();
    let n = boundary.len();
    let triples = n
        .checked_mul(n - 1)
        .and_then(|v| v.checked_mul(n - 2))
        .map(|v| v / 6)
        .filter(|v| *v <= MAX_HULL_TRIPLES)
        .ok_or("GLOBAL_MEDIAN_HULL_TRIPLE_LIMIT")?;
    let pairs = triangles.len() * (triangles.len() - 1) / 2;
    if pairs > MAX_PAIR_VISITS {
        return Err("GLOBAL_MEDIAN_REFERENCE_PAIR_LIMIT".into());
    }
    let mut axes = 0;
    for i in 0..triangles.len() {
        for j in i + 1..triangles.len() {
            if matches!(
                pair(&triangles[i], &triangles[j], points, &mut axes)?,
                Certificate::Inconclusive
            ) {
                return Err("GLOBAL_MEDIAN_REFERENCE_CONTACT_INCONCLUSIVE".into());
            }
        }
    }
    // Enumerate every supporting plane, not only the supplied triangle planes.
    // This prevents silently omitting a convex-hull facet from the reference.
    let mut hull = BTreeSet::new();
    for i in 0..boundary.len() {
        for j in i + 1..boundary.len() {
            for k in j + 1..boundary.len() {
                let Ok(mut plane) = normalized_plane(
                    &points[boundary[i]],
                    &points[boundary[j]],
                    &points[boundary[k]],
                ) else {
                    continue;
                };
                let (mut positive, mut negative) = (false, false);
                for node in &boundary {
                    dots += 1;
                    if dots > MAX_HULL_DOTS {
                        return Err("GLOBAL_MEDIAN_HULL_WORK_LIMIT".into());
                    }
                    match plane_value(&plane, &points[*node]).sign() {
                        Sign::Plus => positive = true,
                        Sign::Minus => negative = true,
                        Sign::NoSign => (),
                    }
                    if positive && negative {
                        break;
                    }
                }
                if positive && negative {
                    continue;
                }
                if positive {
                    plane = plane.map(|x| -x);
                }
                hull.insert(plane);
            }
        }
    }
    if hull != planes.keys().cloned().collect() {
        return Err("GLOBAL_MEDIAN_REFERENCE_HULL_FACET_COVERAGE".into());
    }
    for (plane, tris) in &planes {
        let axis = (0..3)
            .find(|i| plane[*i].sign() != Sign::NoSign)
            .ok_or("GLOBAL_MEDIAN_REFERENCE_PLANE_INVALID")?;
        let keep: Vec<_> = (0..3).filter(|i| *i != axis).collect();
        let project = |p: &Point| [p[keep[0]].clone(), p[keep[1]].clone()];
        let outline = hull_area(
            boundary
                .iter()
                .filter(|i| plane_value(plane, &points[**i]).sign() == Sign::NoSign)
                .map(|i| project(&points[*i]))
                .collect(),
        );
        let actual: BigInt = tris
            .iter()
            .map(|t| {
                abs(orient(
                    &project(&points[t[0]]),
                    &project(&points[t[1]]),
                    &project(&points[t[2]]),
                ))
            })
            .sum();
        if outline.sign() != Sign::Plus || actual != outline {
            return Err("GLOBAL_MEDIAN_REFERENCE_FACET_AREA_COVERAGE".into());
        }
    }
    Ok(ReferenceReport {
        triangles,
        facets: planes.len(),
        pairs,
        axes,
        dots,
        triples,
    })
}

pub(crate) fn bound(n: BigInt, d: BigInt) -> ExactBound {
    let divisor = gcd(n.clone(), d.clone());
    ExactBound {
        numerator: (n / &divisor).to_string(),
        denominator: (d / divisor).to_string(),
    }
}

/// Recompute geometry conditions; never consumes an external qualification flag.
/// Success certifies this actual global map, not native authority or an analysis.
pub fn inspect(
    reference: &ReferenceCone,
    con: &MedianHexConstruction,
) -> Result<GlobalMedianReport, String> {
    if reference.schema_version != 1
        || reference.nodes_m_rational.len() < 5
        || reference.nodes_m_rational.len() > MAX_NODES
        || reference.cells.is_empty()
        || reference.cells.len() > MAX_TETS
        || reference.interior_node >= reference.nodes_m_rational.len()
        || con.mesh.nodes_m.len() > MAX_NODES
        || con.mesh.nodes_m.len() != con.node_sources.len()
        || con.mesh.cells.len() != 4 * reference.cells.len()
        || con.cell_sources.len() != con.mesh.cells.len()
    {
        return Err("GLOBAL_MEDIAN_INPUT_LIMIT_OR_SCHEMA".into());
    }
    let Lattice {
        parent,
        actual,
        scale,
    } = lattice(reference, con)?;
    let reference_report = reference_partition(reference, &parent)?;
    let mut keys = BTreeSet::new();
    let mut ideal = Vec::new();
    for key in &con.node_sources {
        if key.is_empty()
            || key.len() > 4
            || key.iter().any(|i| *i >= parent.len())
            || key.windows(2).any(|w| w[0] >= w[1])
            || !keys.insert(key.clone())
        {
            return Err("GLOBAL_MEDIAN_NODE_ANCESTRY_INVALID".into());
        }
        let n = BigInt::from(key.len());
        let sum: Point = std::array::from_fn(|j| key.iter().map(|i| &parent[*i][j]).sum());
        if sum.iter().any(|x| x % &n != BigInt::from(0)) {
            return Err("GLOBAL_MEDIAN_REFERENCE_LATTICE_NOT_EXACT".into());
        }
        ideal.push(sum.map(|x| x / &n));
    }
    let delta: Vec<_> = actual.iter().zip(&ideal).map(|(a, b)| sub(a, b)).collect();
    let maximum_error_squared = delta
        .iter()
        .map(|p| dot(p, p))
        .max()
        .ok_or("GLOBAL_MEDIAN_NO_NODES")?;
    let mut used = BTreeSet::new();
    let mut bounds = Vec::new();
    let (mut maximum_n, mut maximum_d) = (BigInt::from(0), BigInt::from(1));
    let mut faces: BTreeMap<[usize; 4], Vec<[usize; 4]>> = BTreeMap::new();
    for (t, tet) in reference.cells.iter().enumerate() {
        for (corner, order) in ORDERS.iter().enumerate() {
            let index = 4 * t + corner;
            let ids = order.map(|i| tet[i]);
            let cell = con.mesh.cells[index];
            if cell.iter().any(|i| *i >= actual.len()) {
                return Err("GLOBAL_MEDIAN_CELL_INDEX_INVALID".into());
            }
            for (j, subset) in SUBSETS.iter().enumerate() {
                let mut expected: Vec<_> = subset.iter().map(|i| ids[*i]).collect();
                expected.sort_unstable();
                if con.node_sources[cell[j]] != expected {
                    return Err("GLOBAL_MEDIAN_CELL_ANCESTRY_MISMATCH".into());
                }
            }
            if con.cell_sources[index].tetrahedron != t
                || con.cell_sources[index].corner_node != ids[0]
            {
                return Err("GLOBAL_MEDIAN_CELL_SOURCE_MISMATCH".into());
            }
            used.extend(cell);
            let a: Matrix = std::array::from_fn(|i| {
                std::array::from_fn(|j| &parent[ids[j + 1]][i] - &parent[ids[0]][i])
            });
            let d = det(&a);
            if d.sign() != Sign::Plus {
                return Err("GLOBAL_MEDIAN_REFERENCE_AFFINE_ORIENTATION".into());
            }
            let adj = adjugate(&a);
            // This exact identity also guards the row/column convention.
            for (i, adj_row) in adj.iter().enumerate() {
                for j in [0, 1, 2] {
                    let value: BigInt = (0..3).map(|k| &adj_row[k] * &a[k][j]).sum();
                    if value != if i == j { d.clone() } else { BigInt::from(0) } {
                        return Err("GLOBAL_MEDIAN_INVERSE_IDENTITY_FAILED".into());
                    }
                }
            }
            let inverse_n = adj
                .iter()
                .map(|r| r.iter().cloned().map(abs).sum::<BigInt>())
                .max()
                .ok_or("GLOBAL_MEDIAN_EMPTY_MATRIX")?;
            let mut l = BigInt::from(0);
            for row in [0, 1, 2] {
                let mut row_bound = BigInt::from(0);
                for axis in 0..3 {
                    let mut edge_max = BigInt::from(0);
                    for (lo, bits) in BITS.iter().enumerate().filter(|(_, b)| b[axis] == 0) {
                        let mut high = *bits;
                        high[axis] = 1;
                        let hi = BITS
                            .iter()
                            .position(|b| *b == high)
                            .ok_or("GLOBAL_MEDIAN_CUBE_EDGE_INVALID")?;
                        edge_max = edge_max.max(abs(&delta[cell[hi]][row] - &delta[cell[lo]][row]));
                    }
                    row_bound += edge_max;
                }
                l = l.max(row_bound);
            }
            let n: BigInt = l * inverse_n * 12;
            if &n * 2 > d {
                return Err("GLOBAL_MEDIAN_ROUNDING_LIPSCHITZ_EXCEEDED".into());
            }
            if &n * &maximum_d > &maximum_n * &d {
                maximum_n = n.clone();
                maximum_d = d.clone();
            }
            bounds.push(bound(n, d));
            for face in HEX_FACES {
                let cycle = face.map(|i| cell[i]);
                faces.entry(sorted(cycle)).or_default().push(cycle);
            }
        }
    }
    if used.len() != actual.len() {
        return Err("GLOBAL_MEDIAN_UNUSED_ACTUAL_NODE".into());
    }
    let mut internal = 0;
    for cycles in faces.values() {
        if cycles.len() == 2 {
            let (a, b) = (cycles[0], cycles[1]);
            if !(0..4).any(|s| (0..4).all(|i| a[i] == b[(s + 4 - i) % 4])) {
                return Err("GLOBAL_MEDIAN_SHARED_PARAMETERIZATION_MISMATCH".into());
            }
            internal += 1;
        } else if cycles.len() != 1 {
            return Err("GLOBAL_MEDIAN_NONMANIFOLD_HEX_FACE".into());
        }
    }
    Ok(GlobalMedianReport {
        schema_version: 1,
        reference_sha256: gendesign_contracts::digest(
            &serde_json::to_vec(reference).map_err(|e| e.to_string())?,
        ),
        actual_mesh_sha256: gendesign_contracts::digest(
            &serde_json::to_vec(&con.mesh).map_err(|e| e.to_string())?,
        ),
        parent_tetrahedra: reference.cells.len(),
        hex_cells: con.mesh.cells.len(),
        reference_boundary_triangles: reference_report.triangles.len(),
        reference_convex_hull_facets: reference_report.facets,
        reference_triangle_pairs: reference_report.pairs,
        reference_axis_tests: reference_report.axes,
        hull_dot_products: reference_report.dots,
        hull_candidate_triples: reference_report.triples,
        continuous_internal_quad_faces: internal,
        cell_displacement_lipschitz_bounds: bounds,
        maximum_displacement_lipschitz_bound: bound(maximum_n, maximum_d),
        maximum_node_error_squared_m2: bound(maximum_error_squared, &scale * &scale),
        global_map_injectivity_certified: true,
        native_source_authority_checked: false,
        analysis_admitted: false,
        qualification: "exact_convex_reference_partition_and_global_rounding_lipschitz_at_most_one_half_v1",
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{median_hex, tetra::TetraMesh};

    fn fixture(a: [[i32; 3]; 3], b: [i32; 3]) -> (ReferenceCone, MedianHexConstruction) {
        let quarter_points = [[0, 0, 0], [4, 0, 0], [0, 4, 0], [0, 0, 4], [1, 1, 1]];
        let quarters: Vec<[i32; 3]> = quarter_points
            .iter()
            .map(|p| {
                std::array::from_fn(|i| (0..3).map(|j| a[i][j] * p[j]).sum::<i32>() + 4 * b[i])
            })
            .collect();
        let nodes_m_rational = quarters
            .iter()
            .map(|p| {
                p.map(|x| {
                    let n = BigInt::from(x);
                    let d = BigInt::from(4);
                    let div = gcd(n.clone(), d.clone());
                    if d == div {
                        (n / div).to_string()
                    } else {
                        format!("{}/{}", n / &div, d / div)
                    }
                })
            })
            .collect();
        let cells = vec![[0, 1, 2, 4], [0, 3, 1, 4], [0, 2, 3, 4], [1, 3, 2, 4]];
        let actual = TetraMesh {
            nodes_m: quarters
                .iter()
                .map(|p| p.map(|x| f64::from(x) / 4.0))
                .collect(),
            cells: cells.clone(),
        };
        (
            ReferenceCone {
                schema_version: 1,
                nodes_m_rational,
                cells,
                interior_node: 4,
            },
            median_hex::construct(&actual).unwrap(),
        )
    }
    fn ordinary() -> (ReferenceCone, MedianHexConstruction) {
        fixture([[1, 0, 0], [0, 1, 0], [0, 0, 1]], [0, 0, 0])
    }
    #[test]
    fn complete_reference_and_actual_global_map() {
        let (reference, construction) = ordinary();
        let r = inspect(&reference, &construction).unwrap();
        assert_eq!(
            (
                r.parent_tetrahedra,
                r.hex_cells,
                r.reference_convex_hull_facets,
                r.reference_triangle_pairs
            ),
            (4, 16, 4, 6)
        );
        assert!(r.global_map_injectivity_certified);
        assert!(!r.analysis_admitted);
        assert!(!r.native_source_authority_checked);
        let n = integer(&r.maximum_displacement_lipschitz_bound.numerator, false).unwrap();
        let d = integer(&r.maximum_displacement_lipschitz_bound.denominator, true).unwrap();
        assert!(n.sign() == Sign::Plus && n * 1_000_000 < d);
    }
    #[test]
    fn translated_sheared_reference_recomputes_hull_and_bounds() {
        let (reference, construction) = fixture([[2, 1, 0], [0, 3, 1], [1, 0, 2]], [3, -2, 5]);
        let r = inspect(&reference, &construction).unwrap();
        assert!(r.global_map_injectivity_certified);
        assert_eq!(r.reference_convex_hull_facets, 4);
        assert!(r.hull_dot_products > 0 && r.reference_axis_tests > 0);
    }
    #[test]
    fn missing_and_duplicate_parent_faces_do_not_define_a_partition() {
        let (mut reference, construction) = ordinary();
        let points = lattice(&reference, &construction).unwrap().parent;
        reference.cells.pop();
        assert_eq!(
            reference_partition(&reference, &points).err().unwrap(),
            "GLOBAL_MEDIAN_REFERENCE_OPEN_OR_NONMANIFOLD_EDGE"
        );
        reference.cells.push(reference.cells[0]);
        assert_eq!(
            reference_partition(&reference, &points).err().unwrap(),
            "GLOBAL_MEDIAN_REFERENCE_DUPLICATE_TET"
        );
    }
    #[test]
    fn excessive_actual_deformation_and_wrong_reference_ancestry_refused() {
        let (reference, mut construction) = ordinary();
        construction.mesh.nodes_m[0][0] += 1.0;
        assert_eq!(
            inspect(&reference, &construction).err().unwrap(),
            "GLOBAL_MEDIAN_ROUNDING_LIPSCHITZ_EXCEEDED"
        );
        let (_, mut construction) = ordinary();
        construction.mesh.cells[0].swap(1, 3);
        assert_eq!(
            inspect(&reference, &construction).err().unwrap(),
            "GLOBAL_MEDIAN_CELL_ANCESTRY_MISMATCH"
        );
        let (_, mut construction) = ordinary();
        construction.node_sources[1] = construction.node_sources[0].clone();
        assert_eq!(
            inspect(&reference, &construction).err().unwrap(),
            "GLOBAL_MEDIAN_NODE_ANCESTRY_INVALID"
        );
    }
    #[test]
    fn rational_precision_schema_and_nonfinite_inputs_refused() {
        for text in ["1/0", "2/4", "+1", "-0", "1/2/3", "NaN", "01", "0/2"] {
            assert!(rational(text).is_err());
        }
        let mut scale = BigInt::from(1);
        assert!(grow_scale(&mut scale, &(BigInt::from(1) << 2049)).is_err());
        let (mut reference, mut construction) = ordinary();
        reference.schema_version = 2;
        assert!(inspect(&reference, &construction).is_err());
        reference.schema_version = 1;
        construction.mesh.nodes_m[0][0] = f64::NAN;
        assert_eq!(
            inspect(&reference, &construction).err().unwrap(),
            "GLOBAL_MEDIAN_ACTUAL_COORDINATE_INVALID"
        );
    }
}
