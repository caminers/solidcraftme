//! Mesh body intake for the mesh pipeline: read, tolerance-weld, refuse what is
//! not a closed oriented solid, and check preserve against obstacle by boolean.
//! Everything here is in the part frame.
use crate::spec::{MeshBody, NamedBox, Spec};
use gendesign_meshops::boolean::overlap_volume;
use gendesign_meshops::primitives::box_mesh;
use gendesign_meshops::spatial::TriBvh;
use gendesign_meshops::surface::split_components;
use gendesign_meshops::weld::{default_tolerance, orient_outward, weld_tolerance};
use gendesign_meshops::{Boolmesh, TriMesh, check, stl, threemf};
use serde::Serialize;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BodyRole {
    Design,
    Preserve,
    Obstacle,
}

impl BodyRole {
    pub fn as_str(self) -> &'static str {
        match self {
            BodyRole::Design => "design_space",
            BodyRole::Preserve => "preserve",
            BodyRole::Obstacle => "obstacle",
        }
    }
}

/// What intake found about one body.
#[derive(Clone, Debug, Serialize)]
pub struct BodyIntake {
    pub role: BodyRole,
    pub name: String,
    /// The file, or "box" for a converted box primitive.
    pub source: String,
    pub vertices: usize,
    pub triangles: usize,
    pub shells: usize,
    pub volume_mm3: f64,
    pub area_mm2: f64,
    /// Part frame.
    pub bbox_min_mm: [f64; 3],
    pub bbox_max_mm: [f64; 3],
    pub weld_tolerance_mm: f64,
    pub weld_merged_vertices: usize,
    pub weld_collapsed_triangles: usize,
    pub flipped: bool,
}

pub struct Body {
    pub role: BodyRole,
    pub name: String,
    pub mesh: TriMesh,
    pub intake: BodyIntake,
}

/// Measured preserve/obstacle overlap of one pair whose boxes overlap.
#[derive(Clone, Debug, Serialize)]
pub struct OverlapRecord {
    pub preserve: String,
    pub obstacle: String,
    pub volume_mm3: f64,
    pub limit_mm3: f64,
}

fn read_body(body: &MeshBody, base_dir: &Path) -> Result<TriMesh, String> {
    let path = base_dir.join(&body.file);
    let is_3mf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
    if is_3mf {
        let objects = threemf::read_file(&path)?;
        Ok(threemf::select(objects, body.object_id)?.mesh)
    } else if body.object_id.is_some() {
        Err("MESH_OBJECT_ID_ON_STL: object_id applies to 3MF files only".into())
    } else {
        stl::read_any_file(&path)
    }
}

/// In a body of several shells, a negative-volume shell is a cavity only if it
/// lies inside a positive one. Elsewhere it is a shell written inside out, which
/// every later step would take for a hole in space.
fn check_shell_orientation(mesh: &TriMesh, label: &str) -> Result<(), String> {
    let shells = split_components(mesh);
    if shells.len() < 2 {
        return Ok(());
    }
    let solids: Vec<TriBvh> = shells
        .iter()
        .filter(|s| s.signed_volume() > 0.0)
        .map(TriBvh::new)
        .collect();
    for s in shells.iter().filter(|s| s.signed_volume() < 0.0) {
        let nested = s
            .positions
            .first()
            .is_some_and(|&p| solids.iter().any(|b| b.contains(p)));
        if !nested {
            let (lo, hi) = s.bbox().unwrap_or(([0.0; 3], [0.0; 3]));
            return Err(format!(
                "MESH_BODY_SHELL_INVERTED [{label}]: the shell in box {lo:?} to {hi:?} has negative \
                 volume ({:.3} mm3) and is not inside another shell; fix its winding",
                s.signed_volume()
            ));
        }
    }
    Ok(())
}

/// Weld and validate. `mesh` comes back closed, manifold and outward-facing.
fn finish_body(
    role: BodyRole,
    name: &str,
    source: String,
    mut mesh: TriMesh,
    warnings: &mut Vec<String>,
) -> Result<Body, String> {
    let label = format!("{}/{name}", role.as_str());
    if mesh.triangles.is_empty() {
        return Err(format!("MESH_BODY_EMPTY [{label}]"));
    }
    let tolerance = default_tolerance(&mesh);
    let weld =
        weld_tolerance(&mut mesh, tolerance).map_err(|e| format!("MESH_WELD [{label}]: {e}"))?;
    let flipped = orient_outward(&mut mesh);
    if flipped {
        warnings.push(format!(
            "MESH_BODY_INVERTED [{label}]: signed volume was negative; all triangles flipped"
        ));
    }
    let c = check(&mesh);
    if !c.watertight {
        return Err(format!(
            "MESH_BODY_NOT_CLOSED_SOLID [{label}]: boundary edges {}, non-manifold edges {}, \
             misoriented edges {}, non-manifold vertices {}, degenerate triangles {}, volume {} \
             mm3 (welded at {tolerance:.3e} mm)",
            c.boundary_edges,
            c.nonmanifold_edges,
            c.misoriented_edges,
            c.nonmanifold_vertices,
            c.degenerate_triangles,
            c.volume
        ));
    }
    check_shell_orientation(&mesh, &label)?;
    Ok(Body {
        role,
        name: name.to_string(),
        intake: BodyIntake {
            role,
            name: name.to_string(),
            source,
            vertices: c.vertices,
            triangles: c.triangles,
            shells: c.components,
            volume_mm3: c.volume,
            area_mm2: c.area,
            bbox_min_mm: c.bbox_min,
            bbox_max_mm: c.bbox_max,
            weld_tolerance_mm: tolerance,
            weld_merged_vertices: weld.merged_vertices,
            weld_collapsed_triangles: weld.collapsed_triangles,
            flipped,
        },
        mesh,
    })
}

/// All bodies of the spec, box primitives first within each role.
pub fn load_bodies(
    spec: &Spec,
    base_dir: &Path,
    warnings: &mut Vec<String>,
) -> Result<Vec<Body>, String> {
    let roles: [(BodyRole, &[NamedBox], &[MeshBody]); 3] = [
        (
            BodyRole::Design,
            &spec.design_space,
            &spec.mesh_design_space,
        ),
        (BodyRole::Preserve, &spec.preserve, &spec.mesh_preserve),
        (BodyRole::Obstacle, &spec.obstacles, &spec.mesh_obstacles),
    ];
    let mut bodies = Vec::new();
    for (role, boxes, meshes) in roles {
        let mut names: Vec<&str> = boxes
            .iter()
            .map(|b| b.name.as_str())
            .chain(meshes.iter().map(|m| m.name.as_str()))
            .collect();
        names.sort_unstable();
        if let Some(pair) = names.windows(2).find(|w| w[0] == w[1]) {
            return Err(format!(
                "SPEC_BODY_NAME_DUPLICATE [{}]: {}",
                role.as_str(),
                pair[0]
            ));
        }
        for b in boxes {
            let mesh = box_mesh(b.min, b.max)
                .map_err(|e| format!("SPEC_BOX_INVALID [{}/{}]: {e}", role.as_str(), b.name))?;
            bodies.push(finish_body(role, &b.name, "box".into(), mesh, warnings)?);
        }
        for m in meshes {
            let mesh = read_body(m, base_dir).map_err(|e| {
                format!(
                    "MESH_BODY_READ [{}/{}] {}: {e}",
                    role.as_str(),
                    m.name,
                    m.file
                )
            })?;
            bodies.push(finish_body(role, &m.name, m.file.clone(), mesh, warnings)?);
        }
    }
    Ok(bodies)
}

/// Preserve and obstacle must not share volume. Touching is fine. Pairs whose
/// boxes share no volume are skipped; the others are returned with their
/// measured overlap.
pub fn check_preserve_obstacle(bodies: &[Body]) -> Result<Vec<OverlapRecord>, String> {
    let backend = Boolmesh::default();
    let mut records = Vec::new();
    for p in bodies.iter().filter(|b| b.role == BodyRole::Preserve) {
        for o in bodies.iter().filter(|b| b.role == BodyRole::Obstacle) {
            let (pi, oi) = (&p.intake, &o.intake);
            let separate = (0..3).any(|a| {
                pi.bbox_max_mm[a].min(oi.bbox_max_mm[a]) <= pi.bbox_min_mm[a].max(oi.bbox_min_mm[a])
            });
            if separate {
                continue;
            }
            let volume = overlap_volume(&backend, &p.mesh, &o.mesh)
                .map_err(|e| format!("PRESERVE_OBSTACLE_BOOLEAN [{} / {}]: {e}", p.name, o.name))?;
            let limit = 1e-3 + 1e-8 * (pi.area_mm2 + oi.area_mm2);
            if volume > limit {
                return Err(format!(
                    "PRESERVE_OBSTACLE_OVERLAP [{} / {}]: {volume:.6} mm3 > {limit:.6} mm3; a \
                     preserve body must have its holes cut and clear every obstacle",
                    p.name, o.name
                ));
            }
            records.push(OverlapRecord {
                preserve: p.name.clone(),
                obstacle: o.name.clone(),
                volume_mm3: volume,
                limit_mm3: limit,
            });
        }
    }
    Ok(records)
}
