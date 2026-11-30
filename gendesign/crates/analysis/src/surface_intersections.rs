//! Bounded exact-dyadic pair diagnostic for an inspected triangle surface.
//! This is not an admission decision, CAD-fidelity check, or clearance test.
use crate::geometry::SurfaceInspection;
use num_bigint::{BigInt, Sign};
use serde::{Deserialize, Serialize};

const MAX_POINTS: usize = 100_000;
const MAX_TRIANGLES: usize = 100_000;
const MAX_SWEEP_VISITS: usize = 4_000_000;
const MAX_CANDIDATE_PAIRS: usize = 1_000_000;
const MAX_SPATIAL_WORK: usize = 40_000_000;
const MAX_EXPONENT_SPAN: i32 = 256;
type V = [BigInt; 3];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SurfaceIntersectionReport {
    pub broad_phase: String,
    pub work_limit: usize,
    pub triangle_count: usize,
    pub sweep_visits: usize,
    pub aabb_candidate_pairs: usize,
    pub shared_pairs: usize,
    pub intersecting_pairs: usize,
    pub first_intersections: Vec<[usize; 2]>,
    pub qualification: String,
    pub analysis_ready: bool,
}
fn sub(a: &V, b: &V) -> V {
    std::array::from_fn(|i| &a[i] - &b[i])
}
fn cross(a: &V, b: &V) -> V {
    [
        &a[1] * &b[2] - &a[2] * &b[1],
        &a[2] * &b[0] - &a[0] * &b[2],
        &a[0] * &b[1] - &a[1] * &b[0],
    ]
}
fn dot(a: &V, b: &V) -> BigInt {
    &a[0] * &b[0] + &a[1] * &b[1] + &a[2] * &b[2]
}
fn zero(a: &V) -> bool {
    a.iter().all(|x| x.sign() == Sign::NoSign)
}
fn member(ray: &V, a: &V, b: &V, normal: &V) -> bool {
    dot(normal, &cross(a, ray)).sign() != Sign::Minus
        && dot(normal, &cross(ray, b)).sign() != Sign::Minus
}
fn triangle_normal(p: &[V], t: &[usize; 3]) -> V {
    cross(&sub(&p[t[1]], &p[t[0]]), &sub(&p[t[2]], &p[t[0]]))
}
fn shared_intersection(p: &[V], a: &[usize; 3], b: &[usize; 3], shared: &[usize]) -> bool {
    if shared.len() == 3 {
        return true;
    }
    let origin = &p[shared[0]];
    let aa: Vec<_> = a
        .iter()
        .filter(|i| !shared.contains(i))
        .map(|&i| sub(&p[i], origin))
        .collect();
    let bb: Vec<_> = b
        .iter()
        .filter(|i| !shared.contains(i))
        .map(|&i| sub(&p[i], origin))
        .collect();
    if shared.len() == 2 {
        let edge = sub(&p[shared[1]], origin);
        let na = cross(&edge, &aa[0]);
        let nb = cross(&edge, &bb[0]);
        return zero(&cross(&na, &nb)) && dot(&na, &nb).sign() == Sign::Plus;
    }
    let na = cross(&aa[0], &aa[1]);
    let nb = cross(&bb[0], &bb[1]);
    let line = cross(&na, &nb);
    if !zero(&line) {
        let opposite = std::array::from_fn(|i| -&line[i]);
        return [&line, &opposite]
            .iter()
            .any(|ray| member(ray, &aa[0], &aa[1], &na) && member(ray, &bb[0], &bb[1], &nb));
    }
    aa.iter().any(|ray| member(ray, &bb[0], &bb[1], &nb))
        || bb.iter().any(|ray| member(ray, &aa[0], &aa[1], &na))
}
fn nonshared_intersection(p: &[V], a: &[usize; 3], b: &[usize; 3]) -> bool {
    let ea: Vec<_> = (0..3).map(|i| sub(&p[a[(i + 1) % 3]], &p[a[i]])).collect();
    let eb: Vec<_> = (0..3).map(|i| sub(&p[b[(i + 1) % 3]], &p[b[i]])).collect();
    let na = cross(&ea[0], &ea[1]);
    let nb = cross(&eb[0], &eb[1]);
    let mut axes = vec![na.clone(), nb.clone()];
    for x in &ea {
        for y in &eb {
            axes.push(cross(x, y));
        }
    }
    for e in &ea {
        axes.push(cross(&na, e));
    }
    for e in &eb {
        axes.push(cross(&nb, e));
    }
    for axis in axes {
        if zero(&axis) {
            continue;
        }
        let pa: Vec<_> = a.iter().map(|&i| dot(&axis, &p[i])).collect();
        let pb: Vec<_> = b.iter().map(|&i| dot(&axis, &p[i])).collect();
        if pa.iter().max() < pb.iter().min() || pb.iter().max() < pa.iter().min() {
            return false;
        }
    }
    true
}
type BoundingBox = (usize, [f64; 3], [f64; 3]);
fn overlaps(a: &BoundingBox, b: &BoundingBox) -> bool {
    (0..3).all(|axis| a.1[axis] <= b.2[axis] && b.1[axis] <= a.2[axis])
}
fn count_work(visits: &mut usize, limit: usize) -> Result<(), String> {
    *visits += 1;
    if *visits > limit {
        return Err("SURFACE_PAIR_WORK_LIMIT".into());
    }
    Ok(())
}
fn push_pair(pairs: &mut Vec<(usize, usize)>, a: usize, b: usize) -> Result<(), String> {
    if pairs.len() >= MAX_CANDIDATE_PAIRS {
        return Err("SURFACE_PAIR_CANDIDATE_LIMIT".into());
    }
    pairs.push((a.min(b), a.max(b)));
    Ok(())
}
fn sweep_pairs(boxes: &mut [BoundingBox]) -> Result<(usize, Vec<(usize, usize)>), String> {
    boxes.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]).then(a.0.cmp(&b.0)));
    let mut visits = 0;
    let mut pairs = Vec::new();
    for i in 0..boxes.len() {
        for j in i + 1..boxes.len() {
            if boxes[j].1[0] > boxes[i].2[0] {
                break;
            }
            count_work(&mut visits, MAX_SWEEP_VISITS)?;
            if overlaps(&boxes[i], &boxes[j]) {
                push_pair(&mut pairs, boxes[i].0, boxes[j].0)?;
            }
        }
    }
    Ok((visits, pairs))
}
#[derive(Clone)]
struct SpatialNode {
    bounds: BoundingBox,
    start: usize,
    end: usize,
    children: Option<(usize, usize)>,
}
fn build_tree(boxes: &mut [BoundingBox], start: usize, nodes: &mut Vec<SpatialNode>) -> usize {
    let end = start + boxes.len();
    let lo = std::array::from_fn(|a| boxes.iter().map(|b| b.1[a]).fold(f64::INFINITY, f64::min));
    let hi = std::array::from_fn(|a| {
        boxes
            .iter()
            .map(|b| b.2[a])
            .fold(f64::NEG_INFINITY, f64::max)
    });
    let index = nodes.len();
    nodes.push(SpatialNode {
        bounds: (0, lo, hi),
        start,
        end,
        children: None,
    });
    if boxes.len() > 2 {
        let axis = (0..3)
            .max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b])))
            .unwrap_or(0);
        boxes.sort_by(|a, b| {
            (a.1[axis] * 0.5 + a.2[axis] * 0.5)
                .total_cmp(&(b.1[axis] * 0.5 + b.2[axis] * 0.5))
                .then(a.0.cmp(&b.0))
        });
        let mid = boxes.len() / 2;
        let (left, right) = boxes.split_at_mut(mid);
        let a = build_tree(left, start, nodes);
        let b = build_tree(right, start + mid, nodes);
        nodes[index].children = Some((a, b));
    }
    index
}
fn spatial_pairs(
    boxes: &mut [BoundingBox],
    limit: usize,
) -> Result<(usize, Vec<(usize, usize)>), String> {
    let mut nodes = Vec::new();
    let root = build_tree(boxes, 0, &mut nodes);
    let mut pending = vec![(root, root)];
    let mut visits = 0;
    let mut pairs = Vec::new();
    while let Some((i, j)) = pending.pop() {
        count_work(&mut visits, limit)?;
        let a = &nodes[i];
        let b = &nodes[j];
        if !overlaps(&a.bounds, &b.bounds) {
            continue;
        }
        if i == j {
            if let Some((l, r)) = a.children {
                pending.extend([(l, l), (l, r), (r, r)]);
            } else {
                for x in a.start..a.end {
                    for y in x + 1..a.end {
                        count_work(&mut visits, limit)?;
                        if overlaps(&boxes[x], &boxes[y]) {
                            push_pair(&mut pairs, boxes[x].0, boxes[y].0)?;
                        }
                    }
                }
            }
        } else if a.children.is_none() && b.children.is_none() {
            for x in a.start..a.end {
                for y in b.start..b.end {
                    count_work(&mut visits, limit)?;
                    if overlaps(&boxes[x], &boxes[y]) {
                        push_pair(&mut pairs, boxes[x].0, boxes[y].0)?;
                    }
                }
            }
        } else if a.children.is_some()
            && (b.children.is_none() || a.end - a.start >= b.end - b.start)
        {
            if let Some((l, r)) = a.children {
                pending.extend([(l, j), (r, j)]);
            }
        } else if let Some((l, r)) = b.children {
            pending.extend([(i, l), (i, r)]);
        }
    }
    Ok((visits, pairs))
}
/// Complete bounded sweep over candidate triangle pairs. All decisions are for
/// the exact parsed binary64 coordinates, not the original CAD surfaces.
pub fn inspect(s: &SurfaceInspection) -> Result<SurfaceIntersectionReport, String> {
    inspect_impl(s, false, MAX_SWEEP_VISITS)
}

/// Bounded spatial hierarchy over triangle AABBs; still a research diagnostic.
pub fn inspect_spatial(s: &SurfaceInspection) -> Result<SurfaceIntersectionReport, String> {
    inspect_impl(s, true, MAX_SWEEP_VISITS)
}

/// Explicit opt-in budget for the spatial diagnostic; still bounded and non-admitting.
pub fn inspect_spatial_with_budget(
    s: &SurfaceInspection,
    budget: usize,
) -> Result<SurfaceIntersectionReport, String> {
    if budget == 0 || budget > MAX_SPATIAL_WORK {
        return Err("SURFACE_PAIR_BUDGET_INVALID".into());
    }
    inspect_impl(s, true, budget)
}
fn inspect_impl(
    s: &SurfaceInspection,
    spatial: bool,
    limit: usize,
) -> Result<SurfaceIntersectionReport, String> {
    if s.points_m.is_empty()
        || s.points_m.len() > MAX_POINTS
        || s.triangles.is_empty()
        || s.triangles.len() > MAX_TRIANGLES
    {
        return Err("SURFACE_PAIR_INPUT_LIMIT".into());
    }
    let mut parts = Vec::with_capacity(s.points_m.len());
    let (mut low, mut high) = (i32::MAX, i32::MIN);
    for point in &s.points_m {
        let mut values = [(0_i64, 0_i32); 3];
        for i in 0..3 {
            let (m, e) = crate::exact_jacobian::components(point[i])
                .map_err(|_| "SURFACE_PAIR_NONFINITE")?;
            values[i] = (m, e);
            if m != 0 {
                low = low.min(e);
                high = high.max(e);
            }
        }
        parts.push(values);
    }
    if low == i32::MAX {
        return Err("SURFACE_PAIR_DEGENERATE".into());
    }
    if high - low > MAX_EXPONENT_SPAN {
        return Err("SURFACE_PAIR_EXPONENT_LIMIT".into());
    }
    let p: Vec<V> = parts
        .iter()
        .map(|v| {
            std::array::from_fn(|i| {
                if v[i].0 == 0 {
                    BigInt::from(0)
                } else {
                    BigInt::from(v[i].0) << ((v[i].1 - low) as usize)
                }
            })
        })
        .collect();
    let mut boxes = Vec::with_capacity(s.triangles.len());
    for (i, tri) in s.triangles.iter().enumerate() {
        let t = tri.vertices;
        let mut sorted = t;
        sorted.sort_unstable();
        if sorted[2] >= p.len() || sorted[0] == sorted[1] || sorted[1] == sorted[2] {
            return Err("SURFACE_PAIR_CONNECTIVITY_INVALID".into());
        }
        if zero(&triangle_normal(&p, &t)) {
            return Err("SURFACE_PAIR_DEGENERATE".into());
        }
        let min: [f64; 3] = std::array::from_fn(|axis| {
            t.iter()
                .map(|&v| s.points_m[v][axis])
                .fold(f64::INFINITY, f64::min)
        });
        let max: [f64; 3] = std::array::from_fn(|axis| {
            t.iter()
                .map(|&v| s.points_m[v][axis])
                .fold(f64::NEG_INFINITY, f64::max)
        });
        boxes.push((i, min, max));
    }
    let (visits, pairs) = if spatial {
        spatial_pairs(&mut boxes, limit)?
    } else {
        sweep_pairs(&mut boxes)?
    };
    let (mut shared_count, mut intersections) = (0usize, 0usize);
    let mut first = Vec::new();
    for (ai, bi) in &pairs {
        let a = s.triangles[*ai].vertices;
        let b = s.triangles[*bi].vertices;
        let mut shared: Vec<_> = a.iter().copied().filter(|v| b.contains(v)).collect();
        shared.sort_unstable();
        let hit = if shared.is_empty() {
            nonshared_intersection(&p, &a, &b)
        } else {
            shared_count += 1;
            shared_intersection(&p, &a, &b, &shared)
        };
        if hit {
            intersections += 1;
            if first.len() < 25 {
                first.push([(*ai).min(*bi), (*ai).max(*bi)]);
            }
        }
    }
    Ok(SurfaceIntersectionReport {
        broad_phase: if spatial {
            "spatial_hierarchy"
        } else {
            "axis_sweep"
        }
        .into(),
        work_limit: limit,
        triangle_count: s.triangles.len(),
        sweep_visits: visits,
        aabb_candidate_pairs: pairs.len(),
        shared_pairs: shared_count,
        intersecting_pairs: intersections,
        first_intersections: first,
        qualification: "research_only_exact_parsed_binary64".into(),
        analysis_ready: false,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::geometry::TaggedTriangle;
    use std::collections::BTreeMap;
    fn fixture(points: Vec<[f64; 3]>, a: [usize; 3], b: [usize; 3]) -> SurfaceInspection {
        SurfaceInspection {
            object_id: 1,
            points_m: points,
            triangles: vec![
                TaggedTriangle {
                    vertices: a,
                    face_index: 0,
                },
                TaggedTriangle {
                    vertices: b,
                    face_index: 1,
                },
            ],
            area_by_face_m2: BTreeMap::new(),
            signed_volume_m3: 1.,
            bounds_min_m: [0.; 3],
            bounds_max_m: [1.; 3],
            weld_tolerance_m: 1e-9,
            max_weld_displacement_m: 0.,
            self_intersections_checked: false,
        }
    }
    #[test]
    fn pair_cases_include_contacts_and_adjacent_overlaps() {
        let s = fixture(
            vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [0., 1., 0.],
                [2., 0., 0.],
                [3., 0., 0.],
                [2., 1., 0.],
            ],
            [0, 1, 2],
            [3, 4, 5],
        );
        assert_eq!(inspect(&s).unwrap().intersecting_pairs, 0);
        let mut hit = s.clone();
        hit.points_m[3] = [0.25, 0.25, -1.];
        hit.points_m[4] = [0.25, 0.25, 1.];
        hit.points_m[5] = [0.75, 0.25, 0.];
        assert_eq!(inspect(&hit).unwrap().intersecting_pairs, 1);
        let edge = fixture(
            vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., -1., 0.]],
            [0, 1, 2],
            [0, 1, 3],
        );
        assert_eq!(inspect(&edge).unwrap().intersecting_pairs, 0);
        let mut overlap = edge.clone();
        overlap.points_m[3] = [0.25, 0.5, 0.];
        assert_eq!(inspect(&overlap).unwrap().intersecting_pairs, 1);
        let mut duplicate = edge;
        duplicate.triangles[1].vertices = [2, 1, 0];
        assert_eq!(inspect(&duplicate).unwrap().intersecting_pairs, 1);
        let mut invalid = duplicate;
        invalid.points_m[0][0] = f64::NAN;
        assert!(inspect(&invalid).is_err());
    }

    #[test]
    fn spatial_budget_is_explicit_and_bounded() {
        let surface = fixture(
            vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [1., 1., 0.]],
            [0, 1, 2],
            [1, 3, 2],
        );
        assert_eq!(
            inspect_spatial_with_budget(&surface, 0).unwrap_err(),
            "SURFACE_PAIR_BUDGET_INVALID"
        );
        assert_eq!(
            inspect_spatial_with_budget(&surface, MAX_SPATIAL_WORK + 1).unwrap_err(),
            "SURFACE_PAIR_BUDGET_INVALID"
        );
        assert_eq!(
            inspect_spatial_with_budget(&surface, 1).unwrap_err(),
            "SURFACE_PAIR_WORK_LIMIT"
        );
        assert_eq!(
            inspect_spatial_with_budget(&surface, 10)
                .unwrap()
                .work_limit,
            10
        );
    }

    #[test]
    fn spatial_hierarchy_matches_brute_force_box_pairs() {
        let mut seed = 17_u64;
        let mut boxes = Vec::new();
        for id in 0..240 {
            let mut low = [0.; 3];
            let mut high = [0.; 3];
            for axis in 0..3 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                low[axis] = ((seed >> 32) % 19) as f64 - 9.;
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                high[axis] = low[axis] + ((seed >> 32) % 6) as f64;
            }
            boxes.push((id, low, high));
        }
        let mut expected = Vec::new();
        for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                if overlaps(&boxes[i], &boxes[j]) {
                    expected.push((i, j));
                }
            }
        }
        let (_, mut spatial) = spatial_pairs(&mut boxes.clone(), MAX_SWEEP_VISITS).unwrap();
        let (_, mut sweep) = sweep_pairs(&mut boxes).unwrap();
        expected.sort_unstable();
        spatial.sort_unstable();
        sweep.sort_unstable();
        assert_eq!(spatial, expected);
        assert_eq!(sweep, expected);
    }

    #[test]
    fn refuses_degenerate_exponent_and_sweep_overflow() {
        let mut degenerate = fixture(
            vec![[0., 0., 0.], [1., 0., 0.], [2., 0., 0.], [0., 1., 0.]],
            [0, 1, 2],
            [0, 1, 3],
        );
        assert_eq!(inspect(&degenerate).unwrap_err(), "SURFACE_PAIR_DEGENERATE");
        degenerate.points_m[2] = [0., 1., 0.];
        degenerate.points_m[3] = [0., 0., f64::MIN_POSITIVE];
        assert_eq!(
            inspect(&degenerate).unwrap_err(),
            "SURFACE_PAIR_EXPONENT_LIMIT"
        );
        let mut many = fixture(Vec::new(), [0, 1, 2], [3, 4, 5]);
        many.triangles.clear();
        for i in 0..3_000 {
            let start = many.points_m.len();
            let y = (i * 2) as f64;
            many.points_m
                .extend([[0., y, 0.], [1., y, 0.], [0., y + 1., 0.]]);
            many.triangles.push(TaggedTriangle {
                vertices: [start, start + 1, start + 2],
                face_index: 0,
            });
        }
        assert_eq!(inspect(&many).unwrap_err(), "SURFACE_PAIR_WORK_LIMIT");
    }
}
