//! Writes the Stage 3 reference part: a NEMA 17 side mount on 2020 extrusion.
//! Bodies are STLs at the 0.005 mm chord, next to a `spec.json`.
//!
//! M3 (load-bearing) spec: the belt force acts at the belt line on the pulley
//! (`at_mm`), gravity at the motor's centre of mass, a bolt-clamp support variant
//! for the strength check, and auto-strengthen to SF 4. Two access volumes are new
//! or longer than in M2 (the M3 run without them closed both): a `belt` keep-out (the
//! belt leaving the pulley along +-X or up +Z) and M5 driver access up to the top of
//! the envelope. The interface bodies (plate, foot, holes) are those of M2.
//!
//!   cargo run --release -p gendesign-topopt --example make_nema17_mount -- OUT_DIR
//!
//! Part frame: motor shaft along Y, motor on the -Y side, mating face at y = 0,
//! extrusion below z = 0. Dimensions are from the Stage 3 M2 brief; they are
//! values chosen for the project, not measurements of a particular motor.
use gendesign_meshops::TriMesh;
use gendesign_meshops::boolean::{Boolmesh, MeshBoolean};
use gendesign_meshops::primitives::{box_mesh, cylinder};
use serde_json::{Value, json};
use std::path::Path;

const CHORD: f64 = 0.005;
const SHAFT_Z: f64 = 61.0;
const M3_HALF_PITCH: f64 = 15.5;
const M5_X: f64 = 20.0;
const M5_Y: f64 = 22.0;
/// Belt line: 17.5 mm out from the motor face along +Y, on the shaft axis.
const BELT_Y: f64 = 17.5;
/// Motor centre of mass: a 48 mm NEMA 17 body behind the mating face.
const MOTOR_COM_Y: f64 = -24.0;
/// Half side of the square bolt-clamp footprint on the foot underside. 9 x 9 mm has
/// about the area of an M5 washer (10 mm outside diameter).
const CLAMP_HALF: f64 = 4.5;
/// Belt band along Y: a 6 mm GT2 belt centred on `BELT_Y`, 1 mm clear each side.
const BELT_HALF_WIDTH: f64 = 4.0;
/// Pulley envelope radius (26 mm diameter): the strands leave inside it.
const PULLEY_R: f64 = 13.0;
/// Top of the M5 driver access: above the design envelope (z = 82).
const M5_ACCESS_TOP: f64 = 83.0;

fn along_y(x: f64, z: f64, y: [f64; 2], d: f64) -> Result<TriMesh, String> {
    cylinder([x, y[0], z], [x, y[1], z], 0.5 * d, CHORD)
}

fn along_z(x: f64, y: f64, z: [f64; 2], d: f64) -> Result<TriMesh, String> {
    cylinder([x, y, z[0]], [x, y, z[1]], 0.5 * d, CHORD)
}

/// Disjoint closed shells in one file.
fn shells(parts: Vec<TriMesh>) -> Result<TriMesh, String> {
    let mut m = TriMesh::new();
    for p in &parts {
        m.append(p)?;
    }
    Ok(m)
}

fn write_stl(dir: &Path, name: &str, mesh: &TriMesh) -> Result<(), String> {
    gendesign_meshops::stl::write_binary_file(mesh, name, &dir.join(name))
}

/// The belt's space off the pulley: the pulley envelope swept along +-X (belt to an
/// idler either side) and up +Z, over the belt band in Y. Down is the foot and rail.
fn belt_envelope(b: &Boolmesh) -> Result<TriMesh, String> {
    let (y0, y1) = (BELT_Y - BELT_HALF_WIDTH, BELT_Y + BELT_HALF_WIDTH);
    let along_x = box_mesh(
        [-31.0, y0, SHAFT_Z - PULLEY_R],
        [31.0, y1, SHAFT_Z + PULLEY_R],
    )?;
    let up = box_mesh([-PULLEY_R, y0, SHAFT_Z], [PULLEY_R, y1, 83.0])?;
    b.union(&along_x, &up)
}

fn run(out: &Path) -> Result<(), String> {
    let bodies = out.join("bodies");
    std::fs::create_dir_all(&bodies).map_err(|e| e.to_string())?;
    let b = Boolmesh::default();

    let m3: Vec<[f64; 2]> = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .iter()
        .map(|(sx, sz)| [sx * M3_HALF_PITCH, SHAFT_Z + sz * M3_HALF_PITCH])
        .collect();
    let m5 = [[-M5_X, M5_Y], [M5_X, M5_Y]];

    // Preserve bodies, with clearance holes cut by tools running past the faces.
    let mut plate = box_mesh([-21.0, 0.0, 40.0], [21.0, 5.0, 82.0])?;
    plate = b.subtract(&plate, &along_y(0.0, SHAFT_Z, [-1.0, 6.0], 23.0)?)?;
    for p in &m3 {
        plate = b.subtract(&plate, &along_y(p[0], p[1], [-1.0, 6.0], 3.4)?)?;
    }
    let mut foot = box_mesh([-30.0, 12.0, 0.0], [30.0, 32.0, 5.0])?;
    for p in &m5 {
        foot = b.subtract(&foot, &along_z(p[0], p[1], [-1.0, 6.0], 5.5)?)?;
    }
    write_stl(&bodies, "motor_plate.stl", &plate)?;
    write_stl(&bodies, "foot.stl", &foot)?;

    // Obstacles: mating envelopes and tool access.
    let obstacles: Vec<(&str, TriMesh)> = vec![
        (
            "motor_body",
            box_mesh([-21.5, -40.0, 39.5], [21.5, 0.0, 82.5])?,
        ),
        ("pilot_core", along_y(0.0, SHAFT_Z, [0.0, 5.0], 22.9)?),
        ("shaft_pulley", along_y(0.0, SHAFT_Z, [5.0, 30.0], 26.0)?),
        (
            "m3_shank",
            shells(
                m3.iter()
                    .map(|p| along_y(p[0], p[1], [0.0, 5.0], 3.3))
                    .collect::<Result<_, _>>()?,
            )?,
        ),
        (
            "m3_access",
            shells(
                m3.iter()
                    .map(|p| along_y(p[0], p[1], [5.0, 40.0], 7.0))
                    .collect::<Result<_, _>>()?,
            )?,
        ),
        (
            "m5_shank",
            shells(
                m5.iter()
                    .map(|p| along_z(p[0], p[1], [0.0, 5.0], 5.4))
                    .collect::<Result<_, _>>()?,
            )?,
        ),
        (
            "m5_access",
            shells(
                m5.iter()
                    .map(|p| along_z(p[0], p[1], [5.0, M5_ACCESS_TOP], 11.0))
                    .collect::<Result<_, _>>()?,
            )?,
        ),
        ("belt", belt_envelope(&b)?),
        (
            "extrusion",
            box_mesh([-60.0, 12.0, -20.0], [60.0, 32.0, 0.0])?,
        ),
    ];
    for (name, mesh) in &obstacles {
        write_stl(&bodies, &format!("{name}.stl"), mesh)?;
    }

    let spec = spec_json(&m3, &m5, &obstacles);
    let text = serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())? + "\n";
    std::fs::write(out.join("spec.json"), text).map_err(|e| e.to_string())?;
    Ok(())
}

fn spec_json(m3: &[[f64; 2]], m5: &[[f64; 2]], obstacles: &[(&str, TriMesh)]) -> Value {
    let mut regions = json!({
        "mating_face": {
            "plane": {"point": [0, 0, 0], "normal": [0, -1, 0]},
            "body": "motor_plate"
        },
        "foot_underside": {
            "plane": {"point": [0, 0, 0], "normal": [0, 0, -1]},
            "body": "foot"
        },
        "pilot_bore": {
            "cylinder": {"point": [0.0, 0.0, SHAFT_Z], "axis": [0, 1, 0], "radius_mm": 11.5},
            "body": "motor_plate"
        },
    });
    let mut interfaces = vec!["pilot_bore".to_string()];
    for (i, p) in m3.iter().enumerate() {
        let name = format!("m3_wall_{i}");
        regions[&name] = json!({
            "cylinder": {"point": [p[0], 0.0, p[1]], "axis": [0, 1, 0], "radius_mm": 1.7},
            "body": "motor_plate"
        });
        interfaces.push(name);
    }
    for (i, p) in m5.iter().enumerate() {
        let name = format!("m5_wall_{i}");
        regions[&name] = json!({
            "cylinder": {"point": [p[0], p[1], 0.0], "axis": [0, 0, 1], "radius_mm": 2.75},
            "body": "foot"
        });
        interfaces.push(name);
        regions[&format!("m5_clamp_{i}")] = json!({
            "plane": {"point": [0, 0, 0], "normal": [0, 0, -1]},
            "body": "foot",
            "within": {
                "min": [p[0] - CLAMP_HALF, p[1] - CLAMP_HALF, -1.0],
                "max": [p[0] + CLAMP_HALF, p[1] + CLAMP_HALF, 1.0]
            }
        });
    }
    let support = json!([{"region": "foot_underside", "dofs": "xyz"}]);
    let belt = json!([0.0, BELT_Y, SHAFT_Z]);
    let com = json!([0.0, MOTOR_COM_Y, SHAFT_Z]);
    let mesh_obstacles: Vec<Value> = obstacles
        .iter()
        .map(|(n, _)| json!({"name": n, "file": format!("bodies/{n}.stl")}))
        .collect();
    json!({
        "name": "nema17-mount",
        "description": "NEMA 17 side mount on 2020 extrusion, load-bearing (M3): checked to SF 4 against a 40 N belt at the pulley, the motor's weight and its holding torque, bonded and bolt-clamped. Dimensions and loads are chosen for the project, not owner-supplied or measured.",
        "design_space": [{"name": "envelope", "min": [-30, 0, 0], "max": [30, 40, 82]}],
        "mesh_preserve": [
            {"name": "motor_plate", "file": "bodies/motor_plate.stl"},
            {"name": "foot", "file": "bodies/foot.stl"}
        ],
        "mesh_obstacles": mesh_obstacles,
        "output": "exact",
        "chord_mm": CHORD,
        "regions": regions,
        "interfaces": interfaces,
        "load_cases": [
            {"name": "belt_x", "weight": 1.0,
             "loads": [{"region": "mating_face", "force_n": [40, 0, 0], "at_mm": belt}],
             "supports": support},
            {"name": "belt_z", "weight": 1.0,
             "loads": [{"region": "mating_face", "force_n": [0, 0, 40], "at_mm": belt}],
             "supports": support},
            {"name": "gravity", "weight": 0.2,
             "loads": [{"region": "mating_face", "force_n": [0.0, 0.0, -3.5], "at_mm": com}],
             "supports": support},
            {"name": "holding_torque", "weight": 0.5,
             "loads": [{"region": "mating_face", "moment_nm": [0.0, 0.45, 0.0]}], "supports": support}
        ],
        "support_variants": [{
            "name": "bolt_clamp",
            "description": "Two M5 bolts into the rail: hole walls hold the foot in-plane (bearing), the underside under each washer holds it normal to the face. Linear: no lift-off.",
            "supports": [
                {"region": "m5_wall_0", "dofs": "xy"},
                {"region": "m5_wall_1", "dofs": "xy"},
                {"region": "m5_clamp_0", "dofs": "z"},
                {"region": "m5_clamp_1", "dofs": "z"}
            ]
        }],
        "strength": {"target_sf": 4, "auto_strengthen": true},
        "orientation": {
            "up": "+Y",
            "rationale": "Mating face y = 0 on the bed, so it prints flat. Pilot and M3 axes are vertical and print round. M5 axes are horizontal at 5.5 mm, under 8 mm, so no teardrop is needed."
        },
        "voxel_mm": 1.0,
        "obstacle_dilation_mm": 1.0,
        "volume_fraction": 0.15,
        // Tuned on this part. The default 1.5 mm radius left unloaded one-voxel fins
        // at the plate's top edge, and 500 iterations did not remove them.
        "filter_radius_mm": 2.5,
        "smooth_passes": 30,
        "optimizer": {"max_iterations": 500}
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, out] = args.as_slice() else {
        eprintln!("usage: make_nema17_mount OUT_DIR");
        std::process::exit(2);
    };
    if let Err(e) = run(Path::new(out)) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
