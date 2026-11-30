//! Map the M4 host generation request (`gendesign_contracts::generation`) to
//! and from a `generate` spec, so a host run and a CLI run of the same spec
//! are the same run. Captured bodies become 3MF mesh bodies of
//! [`CAPTURED_SURFACE_FILE`] next to the spec.
use crate::spec::Spec;
use gendesign_contracts::generation::{
    BodyRole, BodySource, CAPTURED_SURFACE_FILE, GENERATION_SCHEMA_VERSION, GenerationBody,
    GenerationLoad, GenerationLoadCase, GenerationMaterial, GenerationOrientation,
    GenerationRequest, GenerationSupport, MODELLED_SPEC_KEYS,
};
use serde_json::{Map, Value, json};

fn invalid(m: impl std::fmt::Display) -> String {
    format!("GENERATION_SPEC_INVALID: {m}")
}

/// The spec a request runs. Captured bodies read `CAPTURED_SURFACE_FILE`
/// relative to the spec's directory.
pub fn spec_from_request(req: &GenerationRequest) -> Result<Spec, String> {
    req.validate()?;
    let mut o = Map::new();
    o.insert("name".into(), json!(req.name));
    if let Some(d) = &req.description {
        o.insert("description".into(), json!(d));
    }
    let mut boxes: [Vec<Value>; 3] = Default::default();
    let mut meshes: [Vec<Value>; 3] = Default::default();
    for b in &req.bodies {
        let slot = match b.role {
            BodyRole::DesignSpace => 0,
            BodyRole::Preserve => 1,
            BodyRole::Obstacle => 2,
        };
        match &b.source {
            BodySource::Box { min, max } => {
                boxes[slot].push(json!({"name": b.name, "min": min, "max": max}));
            }
            BodySource::Captured { object_id } => meshes[slot].push(
                json!({"name": b.name, "file": CAPTURED_SURFACE_FILE, "object_id": object_id}),
            ),
        }
    }
    for (i, key) in ["design_space", "preserve", "obstacles"].iter().enumerate() {
        if !boxes[i].is_empty() {
            o.insert((*key).into(), Value::Array(std::mem::take(&mut boxes[i])));
        }
    }
    for (i, key) in ["mesh_design_space", "mesh_preserve", "mesh_obstacles"]
        .iter()
        .enumerate()
    {
        if !meshes[i].is_empty() {
            o.insert((*key).into(), Value::Array(std::mem::take(&mut meshes[i])));
        }
    }
    o.insert(
        "regions".into(),
        serde_json::to_value(&req.regions).map_err(invalid)?,
    );
    o.insert(
        "load_cases".into(),
        Value::Array(
            req.load_cases
                .iter()
                .map(|c| {
                    json!({
                        "name": c.name,
                        "weight": c.weight,
                        "loads": c.loads,
                        "supports": c.supports,
                    })
                })
                .collect(),
        ),
    );
    if !req.interfaces.is_empty() {
        o.insert("interfaces".into(), json!(req.interfaces));
    }
    o.insert(
        "orientation".into(),
        serde_json::to_value(&req.orientation).map_err(invalid)?,
    );
    o.insert(
        "material".into(),
        serde_json::to_value(&req.material).map_err(invalid)?,
    );
    o.insert("voxel_mm".into(), json!(req.voxel_mm));
    if let Some(m) = req.min_feature_mm {
        o.insert("min_feature_mm".into(), json!(m));
    }
    o.insert("volume_fraction".into(), json!(req.volume_fraction));
    let mut settings = req.settings.clone();
    let mut strength = match settings.remove("strength") {
        Some(Value::Object(m)) => Some(m),
        None => None,
        Some(_) => return Err(invalid("settings.strength is not an object")),
    };
    for (key, v) in [
        ("target_sf", req.target_sf.map(|v| json!(v))),
        ("auto_strengthen", req.auto_strengthen.map(|v| json!(v))),
    ] {
        if let Some(v) = v {
            let s = strength.get_or_insert_with(Map::new);
            if s.contains_key(key) {
                return Err(invalid(format!("strength.{key} given twice")));
            }
            s.insert(key.into(), v);
        }
    }
    if let Some(s) = strength {
        o.insert("strength".into(), Value::Object(s));
    }
    for (k, v) in settings {
        o.insert(k, v);
    }
    serde_json::from_value(Value::Object(o)).map_err(|e| format!("SPEC_PARSE: {e}"))
}

/// The request that runs `spec` on a capture. Every mesh body must be an
/// object of [`CAPTURED_SURFACE_FILE`].
pub fn request_from_spec(spec: &Spec) -> Result<GenerationRequest, String> {
    let Value::Object(mut o) = serde_json::to_value(spec).map_err(invalid)? else {
        return Err(invalid("spec is not an object"));
    };
    let mut bodies = Vec::new();
    for (role, boxes, meshes) in [
        (
            BodyRole::DesignSpace,
            &spec.design_space,
            &spec.mesh_design_space,
        ),
        (BodyRole::Preserve, &spec.preserve, &spec.mesh_preserve),
        (BodyRole::Obstacle, &spec.obstacles, &spec.mesh_obstacles),
    ] {
        for b in boxes {
            bodies.push(GenerationBody {
                name: b.name.clone(),
                role,
                source: BodySource::Box {
                    min: b.min,
                    max: b.max,
                },
            });
        }
        for m in meshes {
            let object_id = m
                .object_id
                .filter(|_| m.file == CAPTURED_SURFACE_FILE)
                .ok_or_else(|| {
                    invalid(format!(
                        "mesh body {} is not an object of {CAPTURED_SURFACE_FILE}",
                        m.name
                    ))
                })?;
            bodies.push(GenerationBody {
                name: m.name.clone(),
                role,
                source: BodySource::Captured { object_id },
            });
        }
    }
    let regions = match o.remove("regions") {
        Some(Value::Object(m)) => m.into_iter().collect(),
        _ => return Err(invalid("regions")),
    };
    let load_cases = spec
        .load_cases
        .iter()
        .map(|c| GenerationLoadCase {
            name: c.name.clone(),
            weight: c.weight,
            loads: c
                .loads
                .iter()
                .map(|l| GenerationLoad {
                    region: l.region.clone(),
                    force_n: l.force_n,
                    moment_nm: l.moment_nm,
                    at_mm: l.at_mm,
                })
                .collect(),
            supports: c
                .supports
                .iter()
                .map(|s| GenerationSupport {
                    region: s.region.clone(),
                    dofs: s.dofs.clone(),
                })
                .collect(),
        })
        .collect();
    let (mut target_sf, mut auto_strengthen) = (None, None);
    if let Some(Value::Object(s)) = o.get_mut("strength") {
        target_sf = s.remove("target_sf").and_then(|v| v.as_f64());
        auto_strengthen = s.remove("auto_strengthen").and_then(|v| v.as_bool());
        if s.is_empty()
            && spec
                .strength
                .as_ref()
                .is_some_and(|st| *st != Default::default())
        {
            o.remove("strength");
        }
    }
    let material = GenerationMaterial {
        preset: spec.material.preset.clone(),
        datasheet: spec
            .material
            .datasheet
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(invalid)?,
        safety_factor: spec.material.safety_factor,
    };
    if spec.material.file.is_some() {
        return Err(invalid("material.file is not supported by a host request"));
    }
    for k in MODELLED_SPEC_KEYS {
        o.remove(*k);
    }
    Ok(GenerationRequest {
        schema_version: GENERATION_SCHEMA_VERSION,
        name: spec.name.clone(),
        description: spec.description.clone(),
        bodies,
        regions,
        load_cases,
        interfaces: spec.interfaces.clone(),
        orientation: GenerationOrientation {
            up: spec.orientation.up.clone(),
            rotate_z_deg: spec.orientation.rotate_z_deg,
            rationale: spec.orientation.rationale.clone(),
        },
        material,
        target_sf,
        auto_strengthen,
        voxel_mm: spec.voxel_mm,
        min_feature_mm: spec.min_feature_mm,
        volume_fraction: spec.volume_fraction,
        settings: o,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn captured(spec: &mut Spec) {
        for (m, id) in spec
            .mesh_design_space
            .iter_mut()
            .chain(spec.mesh_preserve.iter_mut())
            .chain(spec.mesh_obstacles.iter_mut())
            .zip(2..)
        {
            m.file = CAPTURED_SURFACE_FILE.into();
            m.object_id = Some(id);
        }
    }

    fn round_trip(text: &str) {
        let mut spec = Spec::from_json(text).unwrap();
        captured(&mut spec);
        let req = request_from_spec(&spec).unwrap();
        let wire = serde_json::to_string(&req).unwrap();
        let back: GenerationRequest = serde_json::from_str(&wire).unwrap();
        assert_eq!(back, req);
        assert_eq!(spec_from_request(&back).unwrap(), spec);
    }

    #[test]
    fn nema17_spec_round_trips() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let p = format!("{root}/outputs/stage3-m3-20261102/nema17-mount/spec.json");
        let Ok(text) = std::fs::read_to_string(&p) else {
            return; // the retained output is not part of a source checkout
        };
        round_trip(&text);
    }

    #[test]
    fn minimal_box_spec_round_trips() {
        round_trip(
            r#"{"name":"b","design_space":[{"name":"d","min":[0,0,0],"max":[10,4,4]}],
            "preserve":[{"name":"p","min":[0,0,0],"max":[1,4,4]}],
            "regions":{"fix":{"min":[0,0,0],"max":[0,4,4]},"tip":{"min":[10,0,0],"max":[10,4,4]}},
            "load_cases":[{"name":"c","loads":[{"region":"tip","force_n":[0,0,-1]}],
            "supports":[{"region":"fix","dofs":"xyz"}]}],"voxel_mm":1,"volume_fraction":0.3,
            "strength":{"target_sf":3,"max_attempts":2}}"#,
        );
    }

    #[test]
    fn refuses_files_outside_the_capture() {
        let mut spec = Spec::from_json(
            r#"{"name":"b","mesh_design_space":[{"name":"d","file":"d.stl"}],"regions":{},
            "load_cases":[],"voxel_mm":1,"volume_fraction":0.3}"#,
        )
        .unwrap();
        assert!(request_from_spec(&spec).is_err());
        captured(&mut spec);
        assert!(request_from_spec(&spec).is_ok());
    }
}
