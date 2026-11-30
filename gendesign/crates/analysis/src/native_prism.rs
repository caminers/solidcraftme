//! Bounded native literal-polygon/extrusion adapter, independent of display tessellation.
//! Source bytes, study, fingerprint, face identities and geometric error are checked.
//! This supplies geometry/region evidence, not material or engineering admission.
use crate::{
    exact_jacobian::components,
    global_median::{self, ReferenceCone, gcd},
    median_hex::{self, MedianHexConstruction},
    tetra::TetraMesh,
};
use gendesign_contracts::{
    Artifact, RegionRole, Revision, Study, analysis_contract::parse_unique,
    analysis_selection::AnalysisSelection, canonical, digest, valid_digest, valid_id,
};
use num_bigint::{BigInt, Sign};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MAX_SOURCE: usize = 8 * 1024 * 1024;
const MAX_MAP: usize = 1024 * 1024;
/// Versioned codec qualification, independent of the currently installed host.
/// Deliberately still 506f79c0 after the 2026-11-04 host move to f8a98eed: the new host writes
/// `solidcraft/51` designs and this codec is qualified only for `solidcraft/42`.
pub const SUPPORTED_HOST_COMMIT: &str = "506f79c0922c1c25d0b3159f2b42485a1f2bccdb";
const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
type Point = [BigInt; 3];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    gendesign_study: Study,
    gendesign_analysis: Option<AnalysisSelection>,
    format: String,
    #[serde(default)]
    format_pending: Vec<String>,
    name: Option<String>,
    units: String,
    params: Vec<Value>,
    features: [Value; 2],
    next_id: Option<u64>,
    next_component_color_index: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SketchFeature {
    id: u64,
    name: Option<String>,
    suppressed: bool,
    #[serde(rename = "type")]
    kind: String,
    plane: Plane,
    sketch: Sketch,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plane {
    #[serde(rename = "type")]
    kind: String,
    name: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sketch {
    points: Vec<SketchPoint>,
    curves: Vec<Curve>,
    constraints: Vec<Value>,
    counters: Option<Counters>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Counters {
    k: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SketchPoint {
    id: String,
    pos: [f64; 2],
    fixed: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Curve {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    a: usize,
    b: usize,
    construction: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtrudeFeature {
    id: u64,
    name: Option<String>,
    suppressed: bool,
    body_names: Vec<String>,
    param_names: Option<Vec<String>>,
    #[serde(rename = "type")]
    kind: String,
    sketch: u64,
    profiles: Profiles,
    extent: Extent,
    operation: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profiles {
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Extent {
    distance: String,
    convention: String,
    direction: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FaceMap {
    schema_version: u32,
    bindings: Vec<Binding>,
    tessellation: Tessellation,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tessellation {
    mode: String,
    certified_cad_error_bound: bool,
    tolerance_mm: Option<f64>,
    weld: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    area_mm2: f64,
    body: String,
    exact: bool,
    face: String,
    face_index: usize,
    object_id: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct NativeFace {
    pub body: String,
    pub face: String,
    pub face_index: usize,
    /// Native scientific vertices, not host tessellation vertex indices.
    pub vertices: Vec<usize>,
    pub reference_centroid_m_rational: [String; 3],
    pub exterior_quads: Vec<[usize; 4]>,
}
#[derive(Clone, Debug, Serialize)]
pub struct ResolvedRegion {
    pub name: String,
    pub role: RegionRole,
    pub body: String,
    pub face: String,
    pub face_index: usize,
    pub exterior_quads: Vec<[usize; 4]>,
    pub nodes: Vec<usize>,
}
#[derive(Clone, Debug, Serialize)]
pub struct NativePrismMesh {
    pub schema_version: u32,
    pub adapter: &'static str,
    pub revision_id: String,
    pub revision_sha256: String,
    pub source_sha256: String,
    pub face_map_sha256: String,
    pub geometry_fingerprint: String,
    pub body: String,
    pub reference: ReferenceCone,
    pub construction: MedianHexConstruction,
    pub global_geometry: global_median::GlobalMedianReport,
    pub native_faces: Vec<NativeFace>,
    pub regions: Vec<ResolvedRegion>,
    pub native_source_semantics_checked: bool,
    pub source_to_reference_error_m: &'static str,
    pub maximum_source_to_mesh_distance_m: &'static str,
    pub display_surface_used_as_scientific_input: bool,
    pub captured_surface_correspondence_checked: bool,
    pub analysis_admitted: bool,
}
fn ensure(ok: bool, error: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(error.into()) }
}
fn text(s: &str, limit: usize) -> bool {
    !s.is_empty() && s.trim() == s && s.len() <= limit && !s.chars().any(char::is_control)
}
fn counter(n: u64) -> bool {
    n < (1_u64 << 53)
}
fn metadata_name(s: &Option<String>) -> bool {
    s.as_ref()
        .is_none_or(|s| s.len() <= 256 && !s.chars().any(char::is_control))
}
fn artifact(
    a: &Artifact,
    bytes: &[u8],
    role: &str,
    media: &str,
    limit: usize,
) -> Result<(), String> {
    ensure(
        a.role == role
            && a.media_type == media
            && a.bytes > 0
            && a.bytes as usize <= limit
            && bytes.len() as u64 == a.bytes
            && digest(bytes) == a.digest
            && valid_digest(&a.digest),
        "NATIVE_PRISM_ARTIFACT_BINDING",
    )
}
fn dyadic(x: f64, maximum: f64) -> Result<(i64, i32), String> {
    ensure(
        x.is_finite() && x.abs() <= maximum,
        "NATIVE_PRISM_NUMERIC_RANGE",
    )?;
    let (mut n, mut e) = components(x)?;
    while n != 0 && n % 2 == 0 {
        n /= 2;
        e += 1;
    }
    ensure(n == 0 || e >= -256, "NATIVE_PRISM_EXPONENT_RANGE")?;
    Ok((n, e))
}
fn distance(text: &str) -> Result<f64, String> {
    let value = text
        .strip_suffix(" mm")
        .ok_or("NATIVE_PRISM_LITERAL_MM_DISTANCE_REQUIRED")?;
    let value = value.strip_prefix('+').unwrap_or(value);
    ensure(
        !value.is_empty()
            && value.len() <= 80
            && value.bytes().any(|b| b.is_ascii_digit())
            && value.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && value.bytes().filter(|b| *b == b'.').count() <= 1,
        "NATIVE_PRISM_LITERAL_MM_DISTANCE_REQUIRED",
    )?;
    let h = value.parse::<f64>().map_err(|e| e.to_string())?;
    ensure((1e-6..=1e6).contains(&h), "NATIVE_PRISM_HEIGHT_RANGE")?;
    // Match the pinned host's lineage::extrude_cap_role. A cap inside its
    // start-plane tolerance cannot be assigned a distinct native "top" name.
    ensure(h > 1e-6 * (1.0 + h), "NATIVE_PRISM_CAP_NAME_AMBIGUOUS")?;
    dyadic(h, 1e6)?;
    Ok(h)
}
fn rational(n: BigInt, d: BigInt) -> String {
    let div = gcd(n.clone(), d.clone());
    let (n, d) = (n / &div, d / div);
    if d == BigInt::from(1) {
        n.to_string()
    } else {
        format!("{n}/{d}")
    }
}
fn float(text: &str) -> Result<f64, String> {
    let fields: Vec<_> = text.split('/').collect();
    let n = fields[0].parse::<f64>().map_err(|e| e.to_string())?;
    let d = if fields.len() == 2 {
        fields[1].parse::<f64>().map_err(|e| e.to_string())?
    } else {
        1.0
    };
    let x = n / d;
    ensure(x.is_finite(), "NATIVE_PRISM_SI_CONVERSION_NONFINITE")?;
    Ok(x)
}
fn sub(a: &Point, b: &Point) -> Point {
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
fn sorted(mut tri: [usize; 3]) -> [usize; 3] {
    tri.sort_unstable();
    tri
}

fn reported_area(
    binding: &Binding,
    vertices: &[usize],
    points: &[Point],
    scale: &BigInt,
) -> Result<(), String> {
    let mut vector: Point = std::array::from_fn(|_| BigInt::from(0));
    for i in 1..vertices.len() - 1 {
        let v = cross(
            &sub(&points[vertices[i]], &points[vertices[0]]),
            &sub(&points[vertices[i + 1]], &points[vertices[0]]),
        );
        for j in 0..3 {
            vector[j] += &v[j];
        }
    }
    let (n, e) = dyadic(binding.area_mm2, 4e12)?;
    ensure(n > 0, "NATIVE_PRISM_REPORTED_AREA_INVALID")?;
    let (num, den) = if e >= 0 {
        (BigInt::from(n) << (e as usize), BigInt::from(1))
    } else {
        (BigInt::from(n), BigInt::from(1) << ((-e) as usize))
    };
    let tolerance = BigInt::from(1_000_000_000_000_u64);
    let left = &num * &num * 4 * scale.pow(4) * &tolerance * &tolerance;
    let base = dot(&vector, &vector) * &den * &den;
    ensure(
        left >= &base * (&tolerance - BigInt::from(1)).pow(2)
            && left <= base * (&tolerance + BigInt::from(1)).pow(2),
        "NATIVE_PRISM_REPORTED_AREA_MISMATCH",
    )
}

fn centroid(vertices: &[usize], points: &[Point], si_den: &BigInt) -> Result<[String; 3], String> {
    let normal = cross(
        &sub(&points[vertices[1]], &points[vertices[0]]),
        &sub(&points[vertices[2]], &points[vertices[0]]),
    );
    let axis = (0..3)
        .find(|j| normal[*j].sign() != Sign::NoSign)
        .ok_or("NATIVE_PRISM_CENTROID_DEGENERATE")?;
    let mut area = BigInt::from(0);
    let mut moment: Point = std::array::from_fn(|_| BigInt::from(0));
    for i in 1..vertices.len() - 1 {
        let ids = [vertices[0], vertices[i], vertices[i + 1]];
        let a = cross(
            &sub(&points[ids[1]], &points[ids[0]]),
            &sub(&points[ids[2]], &points[ids[0]]),
        )[axis]
            .clone();
        area += &a;
        for j in [0, 1, 2] {
            moment[j] += &a * ids.iter().map(|i| &points[*i][j]).sum::<BigInt>();
        }
    }
    let mut den: BigInt = area * 3 * si_den;
    ensure(
        den.sign() != Sign::NoSign,
        "NATIVE_PRISM_CENTROID_AREA_ZERO",
    )?;
    if den.sign() == Sign::Minus {
        den = -den;
        moment = moment.map(|x| -x);
    }
    Ok(moment.map(|x| rational(x, den.clone())))
}

/// Derive scientific geometry directly from bound native features, not display 3MF.
/// Literal features and exact named regions are a bounded adapter capability.
pub fn build(
    revision: &Revision,
    source_bytes: &[u8],
    face_map_bytes: &[u8],
) -> Result<NativePrismMesh, String> {
    ensure(
        revision.schema_version == 1
            && valid_id(&revision.revision_id)
            && revision.host_commit == SUPPORTED_HOST_COMMIT
            && revision.source_units == "millimeter"
            && revision.source_to_analysis_scale == 0.001
            && revision.analysis_units == "m,kg,s,N,Pa,K; right-handed Z-up"
            && revision.surface.role == "engineering_surface"
            && revision.surface.media_type == "model/3mf"
            && valid_digest(&revision.surface.digest)
            && revision.surface.bytes > 0
            && revision.surface.bytes <= gendesign_contracts::MAX_ARTIFACT as u64,
        "NATIVE_PRISM_REVISION_UNSUPPORTED",
    )?;
    revision.study.validate_for_capture()?;
    artifact(
        &revision.source,
        source_bytes,
        "source_cad",
        "application/vnd.solidcraft+json",
        MAX_SOURCE,
    )?;
    artifact(
        &revision.face_map,
        face_map_bytes,
        "region_map",
        "application/json",
        MAX_MAP,
    )?;
    let mut raw: Value = parse_unique(source_bytes, MAX_SOURCE)?;
    let doc: Document = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
    ensure(
        canonical(&doc.gendesign_study)? == canonical(&revision.study)?,
        "NATIVE_PRISM_STUDY_BINDING",
    )?;
    ensure(
        doc.format == "solidcraft/42" && doc.units == "mm" && doc.params.is_empty(),
        "NATIVE_PRISM_FORMAT_UNITS_PARAMETERS",
    )?;
    ensure(
        metadata_name(&doc.name)
            && doc.next_id.is_none_or(counter)
            && doc.next_component_color_index.is_none_or(counter),
        "NATIVE_PRISM_METADATA_INVALID",
    )?;
    let pending: BTreeSet<_> = doc.format_pending.iter().map(String::as_str).collect();
    ensure(
        pending.len() == doc.format_pending.len()
            && pending.iter().all(|p| {
                [
                    "generative-study",
                    "generative-analysis-selection",
                    "linked-body-properties",
                ]
                .contains(p)
            }),
        "NATIVE_PRISM_PENDING_FORMAT_UNSUPPORTED",
    )?;
    if let Some(selection) = &doc.gendesign_analysis {
        selection.validate()?;
        ensure(
            pending.contains("generative-analysis-selection")
                && selection.project_id == revision.study.project_id
                && selection.study_id == revision.study.study_id,
            "NATIVE_PRISM_SELECTION_SCOPE",
        )?;
    }
    let object = raw.as_object_mut().ok_or("NATIVE_PRISM_DOCUMENT_OBJECT")?;
    object.remove("gendesign_study");
    object.remove("gendesign_analysis");
    ensure(
        digest(&canonical(&raw)?) == revision.geometry_fingerprint,
        "NATIVE_PRISM_GEOMETRY_FINGERPRINT",
    )?;
    let sketch: SketchFeature =
        serde_json::from_value(doc.features[0].clone()).map_err(|e| e.to_string())?;
    let extrude: ExtrudeFeature =
        serde_json::from_value(doc.features[1].clone()).map_err(|e| e.to_string())?;
    ensure(
        sketch.id > 0
            && extrude.id > 0
            && counter(sketch.id)
            && counter(extrude.id)
            && sketch.id != extrude.id
            && sketch.kind == "sketch"
            && extrude.kind == "extrude"
            && !sketch.suppressed
            && !extrude.suppressed
            && extrude.sketch == sketch.id
            && metadata_name(&sketch.name)
            && metadata_name(&extrude.name),
        "NATIVE_PRISM_FEATURE_IDENTITY",
    )?;
    ensure(
        sketch.plane.kind == "origin"
            && sketch.plane.name == "XY"
            && extrude.profiles.kind == "all"
            && extrude.operation == "new_body"
            && extrude.extent.convention == "total_distance"
            && extrude.extent.direction == "positive",
        "NATIVE_PRISM_OPERATION_UNSUPPORTED",
    )?;
    ensure(
        extrude.body_names.len() == 1
            && text(&extrude.body_names[0], 128)
            && extrude
                .param_names
                .as_ref()
                .is_none_or(|p| p.len() == 1 && text(&p[0], 128)),
        "NATIVE_PRISM_BODY_IDENTITY",
    )?;
    let body = &extrude.body_names[0];
    let height = distance(&extrude.extent.distance)?;
    let data = &sketch.sketch;
    let n = data.curves.len();
    ensure(
        (3..=64).contains(&n)
            && (n..=n + 1).contains(&data.points.len())
            && data.constraints.is_empty()
            && data
                .counters
                .as_ref()
                .is_none_or(|c| c.k.is_none_or(counter)),
        "NATIVE_PRISM_SKETCH_DOMAIN",
    )?;
    let mut point_ids = BTreeSet::new();
    let mut source_parts = Vec::new();
    let mut low = 0_i32;
    for p in &data.points {
        ensure(
            p.fixed && text(&p.id, 128) && point_ids.insert(&p.id),
            "NATIVE_PRISM_FIXED_POINT_IDENTITY",
        )?;
        let parts = [dyadic(p.pos[0], 1e6)?, dyadic(p.pos[1], 1e6)?];
        for (num, e) in parts {
            if num != 0 {
                low = low.min(e);
            }
        }
        source_parts.push(parts);
    }
    let h = dyadic(height, 1e6)?;
    low = low.min(h.1);
    let scale = BigInt::from(1) << ((-low) as usize);
    let scaled = |(num, e): (i64, i32)| {
        if num == 0 {
            BigInt::from(0)
        } else {
            BigInt::from(num) << ((e - low) as usize)
        }
    };
    let source_points: Vec<Point> = source_parts
        .iter()
        .map(|p| [scaled(p[0]), scaled(p[1]), BigInt::from(0)])
        .collect();
    let mut curves = BTreeSet::new();
    for (i, c) in data.curves.iter().enumerate() {
        ensure(
            !c.id.is_empty()
                && c.id.len() <= 64
                && c.id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                && curves.insert(&c.id)
                && c.kind == "line"
                && !c.construction
                && c.a < data.points.len()
                && c.b < data.points.len()
                && c.a != c.b
                && c.b == data.curves[(i + 1) % n].a,
            "NATIVE_PRISM_ORDERED_LINE_PERIMETER",
        )?;
    }
    let used: BTreeSet<_> = data.curves.iter().map(|c| c.a).collect();
    let polygon: Vec<Point> = data
        .curves
        .iter()
        .map(|c| source_points[c.a].clone())
        .collect();
    ensure(
        used.len() == n && polygon.iter().cloned().collect::<BTreeSet<_>>().len() == n,
        "NATIVE_PRISM_DISTINCT_POLYGON_VERTICES",
    )?;
    for (i, p) in source_points
        .iter()
        .enumerate()
        .filter(|(i, _)| !used.contains(i))
    {
        ensure(
            data.points[i].id == "origin" && p.iter().all(|x| x.sign() == Sign::NoSign),
            "NATIVE_PRISM_UNUSED_POINT",
        )?;
    }
    for i in 0..n {
        for j in 0..n {
            if j != i && j != (i + 1) % n {
                ensure(
                    cross(
                        &sub(&polygon[(i + 1) % n], &polygon[i]),
                        &sub(&polygon[j], &polygon[i]),
                    )[2]
                    .sign()
                        == Sign::Plus,
                    "NATIVE_PRISM_POLYGON_NOT_STRICTLY_CONVEX",
                )?;
            }
        }
    }
    let h = scaled(h);
    let mut points = polygon.clone();
    points.extend(
        polygon
            .iter()
            .map(|p| [p[0].clone(), p[1].clone(), h.clone()]),
    );
    let si_den: BigInt = &scale * 1000;
    let mut reference_nodes: Vec<[String; 3]> = points
        .iter()
        .map(|p| p.clone().map(|x| rational(x, si_den.clone())))
        .collect();
    let center = reference_nodes.len();
    let center_sum: Point = std::array::from_fn(|j| points.iter().map(|p| &p[j]).sum());
    reference_nodes.push(center_sum.map(|x| rational(x, &si_den * center)));
    let mut polygons: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    polygons.insert(format!("F{}:start", extrude.id), (0..n).rev().collect());
    polygons.insert(format!("F{}:top", extrude.id), (n..2 * n).collect());
    for (i, c) in data.curves.iter().enumerate() {
        let next = (i + 1) % n;
        polygons.insert(
            format!("F{}:side:{}", extrude.id, c.id),
            vec![i, next, next + n, i + n],
        );
    }
    let map: FaceMap = parse_unique(face_map_bytes, MAX_MAP)?;
    ensure(
        map.schema_version == 1
            && map.bindings.len() == n + 2
            && !map.tessellation.certified_cad_error_bound,
        "NATIVE_PRISM_FACE_MAP_SCHEMA",
    )?;
    ensure(
        match map.tessellation.mode.as_str() {
            "host_standard" => {
                map.tessellation.tolerance_mm.is_none() && map.tessellation.weld.is_none()
            }
            "experimental_explicit_tolerance" => {
                map.tessellation
                    .tolerance_mm
                    .is_some_and(|v| (0.00025..=1.0).contains(&v))
                    && map.tessellation.weld.as_deref() == Some("host_size_scaled")
            }
            _ => false,
        },
        "NATIVE_PRISM_TESSELLATION_METADATA",
    )?;
    let mut indices = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut native_faces = Vec::new();
    let mut cells = Vec::new();
    let mut triangle_faces = BTreeMap::new();
    for binding in map.bindings {
        ensure(
            binding.body == *body
                && binding.exact
                && binding.object_id == 2
                && binding.face_index < n + 2
                && indices.insert(binding.face_index)
                && names.insert(binding.face.clone()),
            "NATIVE_PRISM_FACE_IDENTITY",
        )?;
        let vertices = polygons
            .get(&binding.face)
            .ok_or("NATIVE_PRISM_NATIVE_FACE_UNKNOWN")?;
        reported_area(&binding, vertices, &points, &scale)?;
        for i in 1..vertices.len() - 1 {
            let tri = [vertices[0], vertices[i], vertices[i + 1]];
            triangle_faces.insert(sorted(tri), binding.face_index);
            cells.push([tri[0], tri[2], tri[1], center]);
        }
        native_faces.push(NativeFace {
            body: body.clone(),
            face: binding.face,
            face_index: binding.face_index,
            vertices: vertices.clone(),
            reference_centroid_m_rational: centroid(vertices, &points, &si_den)?,
            exterior_quads: Vec::new(),
        });
    }
    ensure(
        names == polygons.keys().cloned().collect(),
        "NATIVE_PRISM_FACE_MAP_INCOMPLETE",
    )?;
    let reference = ReferenceCone {
        schema_version: 1,
        nodes_m_rational: reference_nodes,
        cells,
        interior_node: center,
    };
    let mut nodes_m = Vec::new();
    for p in &reference.nodes_m_rational {
        nodes_m.push([float(&p[0])?, float(&p[1])?, float(&p[2])?]);
    }
    let construction = median_hex::construct(&TetraMesh {
        nodes_m,
        cells: reference.cells.clone(),
    })?;
    let global_geometry = global_median::inspect(&reference, &construction)?;
    let error = &global_geometry.maximum_node_error_squared_m2;
    let num = error
        .numerator
        .parse::<BigInt>()
        .map_err(|e| e.to_string())?;
    let den = error
        .denominator
        .parse::<BigInt>()
        .map_err(|e| e.to_string())?;
    ensure(
        num * BigInt::from(4_000_000_u64).pow(2) <= den,
        "NATIVE_PRISM_SOURCE_MESH_DISTANCE_EXCEEDED",
    )?;
    let mut quads: BTreeMap<usize, Vec<[usize; 4]>> = BTreeMap::new();
    for boundary in &construction.boundary {
        let tag = *triangle_faces
            .get(&sorted(boundary.parent_face))
            .ok_or("NATIVE_PRISM_BOUNDARY_ANCESTRY_UNRESOLVED")?;
        quads
            .entry(tag)
            .or_default()
            .push(FACES[boundary.local_face].map(|j| construction.mesh.cells[boundary.cell][j]));
    }
    for face in &mut native_faces {
        face.exterior_quads = quads
            .remove(&face.face_index)
            .ok_or("NATIVE_PRISM_FACE_WITHOUT_QUADS")?;
    }
    ensure(quads.is_empty(), "NATIVE_PRISM_EXTRA_BOUNDARY_QUADS")?;
    let mut regions = Vec::new();
    let mut selected_faces = BTreeSet::new();
    for region in &revision.study.regions {
        ensure(text(&region.name, 128), "NATIVE_PRISM_REGION_NAME_INVALID")?;
        ensure(
            selected_faces.insert((&region.body, &region.face)),
            "NATIVE_PRISM_REGION_PATCH_OVERLAP",
        )?;
        let face = native_faces
            .iter()
            .find(|f| f.body == region.body && f.face == region.face)
            .ok_or("NATIVE_PRISM_REGION_UNRESOLVED")?;
        let nodes = face
            .exterior_quads
            .iter()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        regions.push(ResolvedRegion {
            name: region.name.clone(),
            role: region.role.clone(),
            body: region.body.clone(),
            face: region.face.clone(),
            face_index: face.face_index,
            exterior_quads: face.exterior_quads.clone(),
            nodes,
        });
    }
    Ok(NativePrismMesh {
        schema_version: 1,
        adapter: "solidcraft42_fixed_xy_convex_line_polygon_positive_literal_extrude_v1",
        revision_id: revision.revision_id.clone(),
        revision_sha256: digest(&canonical(revision)?),
        source_sha256: revision.source.digest.clone(),
        face_map_sha256: revision.face_map.digest.clone(),
        geometry_fingerprint: revision.geometry_fingerprint.clone(),
        body: body.clone(),
        reference,
        construction,
        global_geometry,
        native_faces,
        regions,
        native_source_semantics_checked: true,
        source_to_reference_error_m: "0",
        maximum_source_to_mesh_distance_m: "1/4000000",
        display_surface_used_as_scientific_input: false,
        captured_surface_correspondence_checked: false,
        analysis_admitted: false,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    const SOURCE: &[u8] = include_bytes!("../testdata/native-prism/source.json");
    const MAP: &[u8] = include_bytes!("../testdata/native-prism/face-map.json");
    const REVISION: &[u8] = include_bytes!("../testdata/native-prism/revision.json");
    fn revision() -> Revision {
        gendesign_contracts::analysis_contract::parse_revision(REVISION).unwrap()
    }
    fn rebound(value: &Value) -> (Revision, Vec<u8>) {
        let bytes = serde_json::to_vec(value).unwrap();
        let mut revision = revision();
        revision.source.digest = digest(&bytes);
        revision.source.bytes = bytes.len() as u64;
        let mut geometry = value.clone();
        geometry.as_object_mut().unwrap().remove("gendesign_study");
        geometry
            .as_object_mut()
            .unwrap()
            .remove("gendesign_analysis");
        revision.geometry_fingerprint = digest(&canonical(&geometry).unwrap());
        (revision, bytes)
    }
    #[test]
    fn captured_source_generates_global_mesh_and_exact_named_regions() {
        let result = build(&revision(), SOURCE, MAP).unwrap();
        assert_eq!(result.native_faces.len(), 5);
        assert_eq!(result.construction.mesh.cells.len(), 32);
        assert_eq!(result.regions.len(), 2);
        assert!(
            result.native_source_semantics_checked
                && result.global_geometry.global_map_injectivity_certified
        );
        assert!(!result.analysis_admitted && !result.display_surface_used_as_scientific_input);
        assert_eq!(result.regions[0].face, "F2:start");
        assert!(!result.regions[0].nodes.is_empty());
    }
    #[test]
    fn host_updates_do_not_expand_native_codec_qualification() {
        let mut r = revision();
        assert_ne!(gendesign_contracts::HOST_COMMIT, SUPPORTED_HOST_COMMIT);
        r.host_commit = gendesign_contracts::HOST_COMMIT.into();
        assert_eq!(
            build(&r, SOURCE, MAP).unwrap_err(),
            "NATIVE_PRISM_REVISION_UNSUPPORTED"
        );
        for format in [
            "solidcraft/58",
            "solidcraft/75",
            "solidcraft/76",
            "solidcraft/77",
        ] {
            let mut source: Value = serde_json::from_slice(SOURCE).unwrap();
            source["format"] = format.into();
            let (r, bytes) = rebound(&source);
            assert!(
                build(&r, &bytes, MAP).is_err(),
                "{format} needs separate codec qualification"
            );
        }
    }
    #[test]
    fn rebinding_hashes_cannot_authorize_unsupported_native_semantics() {
        let base: Value = serde_json::from_slice(SOURCE).unwrap();
        let mut variants = Vec::new();
        let mut v = base.clone();
        v["features"][0]["sketch"]["points"][1]["fixed"] = false.into();
        variants.push(v);
        let mut v = base.clone();
        v["features"][1]["extent"]["distance"] = "d1 mm".into();
        variants.push(v);
        let mut v = base.clone();
        v["features"][1]["extent"]["taper"] = "1 deg".into();
        variants.push(v);
        let mut v = base.clone();
        v["features"][0]["plane"]["name"] = "YZ".into();
        variants.push(v);
        let mut v = base.clone();
        v["features"][1]["operation"] = "join".into();
        variants.push(v);
        for value in variants {
            let (r, b) = rebound(&value);
            assert!(build(&r, &b, MAP).is_err());
        }
    }
    #[test]
    fn artifact_study_fingerprint_and_face_corruption_are_refused() {
        let mut r = revision();
        r.geometry_fingerprint = "0".repeat(64);
        assert!(build(&r, SOURCE, MAP).is_err());
        let mut r = revision();
        r.study.title = "changed".into();
        assert!(build(&r, SOURCE, MAP).is_err());
        let mut bytes = SOURCE.to_vec();
        bytes.push(b' ');
        assert!(build(&revision(), &bytes, MAP).is_err());
        let mut map: Value = serde_json::from_slice(MAP).unwrap();
        map["bindings"][0]["exact"] = false.into();
        let bytes = serde_json::to_vec(&map).unwrap();
        let mut r = revision();
        r.face_map.digest = digest(&bytes);
        r.face_map.bytes = bytes.len() as u64;
        assert!(build(&r, SOURCE, &bytes).is_err());
        map["bindings"][0]["exact"] = true.into();
        map["bindings"][0]["area_mm2"] = 1.0.into();
        let bytes = serde_json::to_vec(&map).unwrap();
        r.face_map.digest = digest(&bytes);
        r.face_map.bytes = bytes.len() as u64;
        assert!(build(&r, SOURCE, &bytes).is_err());
    }
    #[test]
    fn duplicate_json_and_nonliteral_distances_refused() {
        let source = std::str::from_utf8(SOURCE).unwrap();
        let bad = source.replacen('{', "{\"units\":\"mm\",", 1).into_bytes();
        let mut r = revision();
        r.source.digest = digest(&bad);
        r.source.bytes = bad.len() as u64;
        assert!(
            build(&r, &bad, MAP)
                .err()
                .unwrap()
                .contains("DUPLICATE_KEY")
        );
        for bad in [
            "1e2 mm",
            "-1 mm",
            "1 cm",
            "0 mm",
            "NaN mm",
            "1 + 2 mm",
            "0.000001 mm",
        ] {
            assert!(distance(bad).is_err());
        }
        assert_eq!(distance("+1.25 mm").unwrap(), 1.25);
    }
}
