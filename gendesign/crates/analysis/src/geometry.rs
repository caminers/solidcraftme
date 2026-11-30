//! Preliminary tagged-3MF surface inspection. This does not establish
//! self-intersection freedom or qualify a surface for volume meshing.
use quick_xml::{Reader, events::Event};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Cursor, Read},
};

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_VERTICES: usize = 1_000_000;
const MAX_TRIANGLES: usize = 2_000_000;
const TAG_NAMESPACE: &str = "https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10";
const CORE_NAMESPACE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaggedTriangle {
    pub vertices: [usize; 3],
    pub face_index: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurfaceInspection {
    pub object_id: u64,
    pub points_m: Vec<[f64; 3]>,
    pub triangles: Vec<TaggedTriangle>,
    pub area_by_face_m2: BTreeMap<u64, f64>,
    pub signed_volume_m3: f64,
    pub bounds_min_m: [f64; 3],
    pub bounds_max_m: [f64; 3],
    pub weld_tolerance_m: f64,
    pub max_weld_displacement_m: f64,
    /// Inspection is partial until self-intersections and other checks are performed.
    pub self_intersections_checked: bool,
}
fn number(attrs: &BTreeMap<String, String>, key: &str) -> Result<u64, String> {
    attrs
        .get(key)
        .ok_or_else(|| format!("SURFACE_ATTRIBUTE_MISSING: {key}"))?
        .parse()
        .map_err(|_| format!("SURFACE_ATTRIBUTE_INVALID: {key}"))
}
fn vector_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}
/// Inspect exactly one tagged object. Surface positions are converted from mm
/// to SI once; no STL unit inference or name matching occurs here.
pub fn inspect_3mf(
    bytes: &[u8],
    object_id: u64,
    tolerance_m: f64,
) -> Result<SurfaceInspection, String> {
    if bytes.len() > MAX_BYTES || !tolerance_m.is_finite() || !(1e-12..=1e-3).contains(&tolerance_m)
    {
        return Err("SURFACE_INPUT_LIMIT".into());
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "SURFACE_ZIP_INVALID")?;
    if zip.len() > 32 {
        return Err("SURFACE_PACKAGE_LIMIT".into());
    }
    gendesign_contracts::three_mf_package::validate_directory(bytes, zip.len())?;
    let mut xml = Vec::new();
    zip.by_name("3D/3dmodel.model")
        .map_err(|_| "SURFACE_MODEL_MISSING")?
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut xml)
        .map_err(|_| "SURFACE_READ_ERROR")?;
    if xml.len() > MAX_BYTES {
        return Err("SURFACE_EXPANSION_LIMIT".into());
    }
    let mut reader = Reader::from_reader(xml.as_slice());
    let mut model = false;
    let mut active = false;
    let mut found = false;
    let mut face_count = 0u64;
    let mut points = Vec::<[f64; 3]>::new();
    let mut original_to_welded = Vec::<usize>::new();
    let mut welded = BTreeMap::<[i64; 3], usize>::new();
    let mut triangles = Vec::new();
    let mut max_weld = 0.0_f64;
    let mut element_stack = Vec::<Vec<u8>>::new();
    let mut selected_build_items = 0usize;
    let mut selected_meshes = 0usize;
    let mut selected_vertices = 0usize;
    let mut selected_triangles = 0usize;
    loop {
        let event = reader.read_event().map_err(|_| "SURFACE_XML_INVALID")?;
        let is_start = matches!(&event, Event::Start(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                if element_stack.is_empty() && (model || e.local_name().as_ref() != b"model") {
                    return Err("SURFACE_XML_ROOT_INVALID".into());
                }
                let mut attrs = BTreeMap::new();
                for a in e.attributes() {
                    let a = a.map_err(|_| "SURFACE_XML_ATTRIBUTE")?;
                    let key =
                        String::from_utf8(a.key.0.to_vec()).map_err(|_| "SURFACE_XML_ATTRIBUTE")?;
                    let value = String::from_utf8(a.value.into_owned())
                        .map_err(|_| "SURFACE_XML_ATTRIBUTE")?;
                    if attrs.insert(key, value).is_some() {
                        return Err("SURFACE_XML_DUPLICATE_ATTRIBUTE".into());
                    }
                }
                let local = e.local_name();
                let core_element = matches!(
                    local.as_ref(),
                    b"model"
                        | b"resources"
                        | b"object"
                        | b"mesh"
                        | b"vertices"
                        | b"vertex"
                        | b"triangles"
                        | b"triangle"
                        | b"build"
                        | b"item"
                        | b"component"
                );
                if core_element && e.name().as_ref() != local.as_ref() {
                    return Err("SURFACE_PREFIXED_CORE_UNSUPPORTED".into());
                }
                if local.as_ref() != b"model"
                    && (attrs.contains_key("xmlns") || attrs.contains_key("xmlns:ft"))
                {
                    return Err("SURFACE_NAMESPACE_REBIND_UNSUPPORTED".into());
                }
                match e.local_name().as_ref() {
                    b"model" => {
                        if model
                            || !element_stack.is_empty()
                            || !is_start
                            || attrs.get("xmlns").map(String::as_str) != Some(CORE_NAMESPACE)
                            || attrs.get("unit").map(String::as_str) != Some("millimeter")
                            || attrs.get("xmlns:ft").map(String::as_str) != Some(TAG_NAMESPACE)
                        {
                            return Err("SURFACE_UNITS_OR_TAG_NAMESPACE".into());
                        }
                        model = true;
                    }
                    b"object" => {
                        if element_stack.as_slice() != [b"model".to_vec(), b"resources".to_vec()]
                            || !is_start
                        {
                            return Err("SURFACE_OBJECT_LOCATION_INVALID".into());
                        }
                        let id = number(&attrs, "id")?;
                        if id == object_id {
                            if found {
                                return Err("SURFACE_OBJECT_DUPLICATE".into());
                            }
                            found = true;
                            active = true;
                            face_count = number(&attrs, "ft:faces")?;
                            if face_count == 0 {
                                return Err("SURFACE_FACE_INVALID".into());
                            }
                        }
                    }
                    b"mesh" if active => {
                        if element_stack.as_slice()
                            != [b"model".to_vec(), b"resources".to_vec(), b"object".to_vec()]
                            || !is_start
                        {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                        selected_meshes += 1;
                    }
                    b"vertices" if active => {
                        if element_stack.as_slice()
                            != [
                                b"model".to_vec(),
                                b"resources".to_vec(),
                                b"object".to_vec(),
                                b"mesh".to_vec(),
                            ]
                            || !is_start
                        {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                        selected_vertices += 1;
                    }
                    b"triangles" if active => {
                        if element_stack.as_slice()
                            != [
                                b"model".to_vec(),
                                b"resources".to_vec(),
                                b"object".to_vec(),
                                b"mesh".to_vec(),
                            ]
                            || !is_start
                        {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                        selected_triangles += 1;
                    }
                    b"vertex" if active => {
                        if element_stack.as_slice()
                            != [
                                b"model".to_vec(),
                                b"resources".to_vec(),
                                b"object".to_vec(),
                                b"mesh".to_vec(),
                                b"vertices".to_vec(),
                            ]
                        {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                        if original_to_welded.len() >= MAX_VERTICES {
                            return Err("SURFACE_VERTEX_LIMIT".into());
                        }
                        let mut p = [0.0; 3];
                        let mut key = [0i64; 3];
                        for (i, k) in ["x", "y", "z"].iter().enumerate() {
                            let x: f64 = attrs
                                .get(*k)
                                .ok_or("SURFACE_VERTEX_INVALID")?
                                .parse()
                                .map_err(|_| "SURFACE_VERTEX_INVALID")?;
                            if !x.is_finite() || x.abs() > 1e9 {
                                return Err("SURFACE_VERTEX_INVALID".into());
                            }
                            p[i] = x * 0.001;
                            let scaled = p[i] / tolerance_m;
                            if scaled.abs() > i64::MAX as f64 / 2.0 {
                                return Err("SURFACE_QUANTIZATION_OVERFLOW".into());
                            }
                            key[i] = scaled.round() as i64;
                        }
                        let index = if let Some(&i) = welded.get(&key) {
                            let d = norm(vector_sub(points[i], p));
                            if d > tolerance_m {
                                return Err("SURFACE_WELD_DISPLACEMENT".into());
                            }
                            max_weld = max_weld.max(d);
                            i
                        } else {
                            let i = points.len();
                            points.push(p);
                            welded.insert(key, i);
                            i
                        };
                        original_to_welded.push(index);
                    }
                    b"triangle" if active => {
                        if element_stack.as_slice()
                            != [
                                b"model".to_vec(),
                                b"resources".to_vec(),
                                b"object".to_vec(),
                                b"mesh".to_vec(),
                                b"triangles".to_vec(),
                            ]
                        {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                        if triangles.len() >= MAX_TRIANGLES {
                            return Err("SURFACE_TRIANGLE_LIMIT".into());
                        }
                        let face = number(&attrs, "ft:face")?;
                        if face >= face_count {
                            return Err("SURFACE_FACE_INVALID".into());
                        }
                        let mut v = [0; 3];
                        for (i, key) in ["v1", "v2", "v3"].iter().enumerate() {
                            let n = usize::try_from(number(&attrs, key)?)
                                .map_err(|_| "SURFACE_TRIANGLE_INVALID")?;
                            v[i] = *original_to_welded
                                .get(n)
                                .ok_or("SURFACE_TRIANGLE_INVALID")?;
                        }
                        if v[0] == v[1] || v[1] == v[2] || v[2] == v[0] {
                            return Err("SURFACE_COLLAPSED_TRIANGLE".into());
                        }
                        triangles.push(TaggedTriangle {
                            vertices: v,
                            face_index: face,
                        });
                    }
                    b"component" if active => return Err("SURFACE_COMPONENT_UNSUPPORTED".into()),
                    // Captured models currently use untransformed build items.
                    // Refuse transforms until they are explicitly composed and
                    // recorded in the geometry/frame contract.
                    b"item" => {
                        if element_stack.as_slice() != [b"model".to_vec(), b"build".to_vec()] {
                            return Err("SURFACE_BUILD_ITEM_LOCATION_INVALID".into());
                        }
                        if attrs.contains_key("transform") {
                            return Err("SURFACE_BUILD_TRANSFORM_UNSUPPORTED".into());
                        }
                        if number(&attrs, "objectid")? == object_id {
                            selected_build_items += 1;
                        }
                    }
                    _ => {}
                }
                if is_start {
                    if element_stack.len() >= 128 {
                        return Err("SURFACE_XML_DEPTH_LIMIT".into());
                    }
                    element_stack.push(e.local_name().as_ref().to_vec());
                }
            }
            Event::End(e) => {
                if e.local_name().as_ref() == b"object" {
                    active = false;
                }
                element_stack.pop().ok_or("SURFACE_XML_INVALID")?;
            }
            Event::DocType(_) => return Err("SURFACE_DOCTYPE_FORBIDDEN".into()),
            Event::Eof => {
                if !element_stack.is_empty() {
                    return Err("SURFACE_XML_INVALID".into());
                }
                break;
            }
            _ => {}
        }
    }
    if !model || !found || points.is_empty() || triangles.is_empty() {
        return Err("SURFACE_EMPTY".into());
    }
    if selected_build_items != 1 {
        return Err("SURFACE_BUILD_OBJECT_NOT_UNIQUE".into());
    }
    if selected_meshes != 1 || selected_vertices != 1 || selected_triangles != 1 {
        return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
    }
    let mut edges = BTreeMap::<(usize, usize), (usize, i32)>::new();
    let mut vertex_links = BTreeMap::<usize, Vec<(usize, usize)>>::new();
    let mut used = BTreeSet::new();
    let mut areas = BTreeMap::<u64, f64>::new();
    let mut volume = 0.0;
    let mut volume_correction = 0.0;
    // Closed-surface volume is translation invariant. Referencing an actual
    // mesh point avoids subtracting large origin-based tetrahedral volumes.
    let volume_origin = points[0];
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut parent: Vec<usize> = (0..points.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for t in &triangles {
        let [a, b, c] = t.vertices;
        for (vertex, prev, next) in [(a, b, c), (b, c, a), (c, a, b)] {
            vertex_links.entry(vertex).or_default().push((prev, next));
        }
        used.extend([a, b, c]);
        let ra = root(&mut parent, a);
        let rb = root(&mut parent, b);
        parent[ra] = rb;
        let ra = root(&mut parent, a);
        let rc = root(&mut parent, c);
        parent[ra] = rc;
        let pa = points[a];
        let pb = points[b];
        let pc = points[c];
        let normal = cross(vector_sub(pb, pa), vector_sub(pc, pa));
        let area = 0.5 * norm(normal);
        if !area.is_finite() || area <= tolerance_m * tolerance_m {
            return Err("SURFACE_DEGENERATE_TRIANGLE".into());
        }
        *areas.entry(t.face_index).or_default() += area;
        let term = dot(
            vector_sub(pa, volume_origin),
            cross(vector_sub(pb, volume_origin), vector_sub(pc, volume_origin)),
        ) / 6.0;
        let next = volume + term;
        volume_correction += if volume.abs() >= term.abs() {
            (volume - next) + term
        } else {
            (term - next) + volume
        };
        volume = next;
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let key = (i.min(j), i.max(j));
            let entry = edges.entry(key).or_default();
            entry.0 += 1;
            entry.1 += if i < j { 1 } else { -1 };
        }
    }
    if used.len() != points.len() {
        return Err("SURFACE_UNUSED_VERTEX".into());
    }
    if edges
        .values()
        .any(|(count, direction)| *count != 2 || *direction != 0)
    {
        return Err("SURFACE_OPEN_NONMANIFOLD_OR_INCONSISTENT".into());
    }
    if vertex_links
        .values()
        .any(|link| !crate::mesh_topology::single_cycle(link))
    {
        return Err("SURFACE_NONMANIFOLD_VERTEX".into());
    }
    let roots: BTreeSet<usize> = (0..points.len()).map(|i| root(&mut parent, i)).collect();
    if roots.len() != 1 {
        return Err("SURFACE_MULTIPLE_COMPONENTS".into());
    }
    volume += volume_correction;
    if !volume.is_finite() || volume <= 0.0 {
        return Err("SURFACE_VOLUME_ORIENTATION_INVALID".into());
    }
    for p in &points {
        for i in 0..3 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    Ok(SurfaceInspection {
        object_id,
        points_m: points,
        triangles,
        area_by_face_m2: areas,
        signed_volume_m3: volume,
        bounds_min_m: min,
        bounds_max_m: max,
        weld_tolerance_m: tolerance_m,
        max_weld_displacement_m: max_weld,
        self_intersections_checked: false,
    })
}

/// A measured planar surface patch. This carries no proof that a volume mesh
/// preserves it; a mesher must perform and report that comparison separately.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanarRegion {
    pub object_id: u64,
    pub face_index: u64,
    pub triangle_indices: Vec<usize>,
    pub area_m2: f64,
    pub source_area_m2: f64,
    pub relative_area_difference: f64,
    pub centroid_m: [f64; 3],
    pub normal: [f64; 3],
    pub max_plane_deviation_m: f64,
}

/// Check a tag against a host-measured face area and a bounded planar fit.
/// Only an unambiguous one-component patch is accepted. Caller must separately
/// resolve the persistent body/face identity to this exact capture's tag.
#[allow(clippy::needless_range_loop)]
pub fn inspect_planar_region(
    surface: &SurfaceInspection,
    face_index: u64,
    source_area_m2: f64,
    max_relative_area_difference: f64,
    max_plane_deviation_m: f64,
) -> Result<PlanarRegion, String> {
    if !source_area_m2.is_finite()
        || source_area_m2 <= 0.0
        || !max_relative_area_difference.is_finite()
        || !(0.0..=1.0).contains(&max_relative_area_difference)
        || !max_plane_deviation_m.is_finite()
        || max_plane_deviation_m <= 0.0
    {
        return Err("REGION_TOLERANCE_INVALID".into());
    }
    let mut indices = Vec::new();
    let mut area = 0.0;
    let mut centroid = [0.0; 3];
    let mut area_normal = [0.0; 3];
    let mut points = BTreeSet::new();
    let mut edge_owner = BTreeMap::<(usize, usize), Vec<usize>>::new();
    for (i, t) in surface
        .triangles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.face_index == face_index)
    {
        let [a, b, c] = t.vertices;
        let pa = *surface.points_m.get(a).ok_or("REGION_MESH_INVALID")?;
        let pb = *surface.points_m.get(b).ok_or("REGION_MESH_INVALID")?;
        let pc = *surface.points_m.get(c).ok_or("REGION_MESH_INVALID")?;
        let n = cross(vector_sub(pb, pa), vector_sub(pc, pa));
        let triangle_area = 0.5 * norm(n);
        if !triangle_area.is_finite() || triangle_area <= 0.0 {
            return Err("REGION_TRIANGLE_DEGENERATE".into());
        }
        area += triangle_area;
        for j in 0..3 {
            centroid[j] += triangle_area * (pa[j] + pb[j] + pc[j]) / 3.0;
            area_normal[j] += 0.5 * n[j];
        }
        let local = indices.len();
        indices.push(i);
        points.extend([a, b, c]);
        for (x, y) in [(a, b), (b, c), (c, a)] {
            edge_owner
                .entry((x.min(y), x.max(y)))
                .or_default()
                .push(local);
        }
    }
    if indices.is_empty() || !area.is_finite() || area <= 0.0 {
        return Err("REGION_EMPTY".into());
    }
    let relative = (area / source_area_m2 - 1.0).abs();
    if relative > max_relative_area_difference {
        return Err("REGION_AREA_MISMATCH".into());
    }
    let mut adjacency = vec![Vec::new(); indices.len()];
    for owners in edge_owner.values() {
        if owners.len() > 2 {
            return Err("REGION_NONMANIFOLD".into());
        }
        if owners.len() == 2 {
            adjacency[owners[0]].push(owners[1]);
            adjacency[owners[1]].push(owners[0]);
        }
    }
    let mut visited = BTreeSet::new();
    let mut todo = vec![0];
    while let Some(i) = todo.pop() {
        if visited.insert(i) {
            todo.extend(adjacency[i].iter().copied());
        }
    }
    if visited.len() != indices.len() {
        return Err("REGION_DISCONNECTED".into());
    }
    let mut boundary_degree = BTreeMap::<usize, usize>::new();
    for (&(a, b), owners) in &edge_owner {
        if owners.len() == 1 {
            *boundary_degree.entry(a).or_default() += 1;
            *boundary_degree.entry(b).or_default() += 1;
        }
    }
    if boundary_degree.values().any(|degree| *degree != 2) {
        return Err("REGION_PINCHED_VERTEX".into());
    }
    let normal_length = norm(area_normal);
    if !normal_length.is_finite() || normal_length < area * 1e-6 {
        return Err("REGION_NORMAL_AMBIGUOUS".into());
    }
    let normal = area_normal.map(|v| v / normal_length);
    centroid = centroid.map(|v| v / area);
    let mut deviation = 0.0_f64;
    for i in points {
        deviation = deviation.max(dot(vector_sub(surface.points_m[i], centroid), normal).abs());
    }
    if !deviation.is_finite() || deviation > max_plane_deviation_m {
        return Err("REGION_NOT_PLANAR".into());
    }
    Ok(PlanarRegion {
        object_id: surface.object_id,
        face_index,
        triangle_indices: indices,
        area_m2: area,
        source_area_m2,
        relative_area_difference: relative,
        centroid_m: centroid,
        normal,
        max_plane_deviation_m: deviation,
    })
}
