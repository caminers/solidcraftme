//! Stage 3 M4 generation setup: body roles, faces, load cases and print settings kept
//! in the study (`Study::generation`), and the generation request built from it against
//! the current capture. Faces become the generator's `plane` / `cylinder` selectors
//! (`solidcraft_io::gendesign_capture::face_selector`).
use super::{definition, error};
use crate::{Result, Sel, Session};
use gendesign_contracts::Study;
use gendesign_contracts::generation::{
    BodyRole, BodySource, GENERATION_SCHEMA_VERSION, GenerationBody, GenerationLoad, GenerationLoadCase, GenerationMaterial, GenerationOrientation,
    GenerationRequest, GenerationSetup, GenerationSupport, MODELLED_SPEC_KEYS, SetupBody, SetupFace, SetupLoadCase,
};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The capture chord (mm) when the setup gives none; also the generator's default `chord_mm`.
pub const DEFAULT_CHORD_MM: f64 = 0.005;

fn setup_of(study: &Study) -> GenerationSetup {
    study.generation.clone().unwrap_or_else(|| GenerationSetup::new(None))
}

/// Resolve with the generator's shared material model, including its positive-definite
/// stiffness check. GenerationMaterial deliberately excludes file-based material loading.
fn validate_material(material: &GenerationMaterial) -> Result<()> {
    let spec = serde_json::from_value::<gendesign_analysis::generation_material::MaterialSpec>(serde_json::to_value(material).map_err(error)?)
        .map_err(error)?;
    gendesign_analysis::generation_material::resolve(&spec, std::path::Path::new("."), &mut Vec::new()).map_err(error)?;
    Ok(())
}

fn save(s: &mut Session, study: Study, setup: GenerationSetup) -> Result<Value> {
    setup.validate().map_err(error)?;
    validate_material(&setup.material)?;
    let study = Study { generation: Some(setup), ..study };
    // Stored in canonical form (a zero is the integer 0 in its JSON values), as the service
    // keeps it, so a captured revision's study equals the design's.
    let study: Study = serde_json::from_slice(&gendesign_contracts::canonical(&study).map_err(error)?).map_err(error)?;
    study.validate_for_capture().map_err(error)?;
    s.doc_mut().gendesign_study = Some(study);
    Ok(crate::study::describe(s))
}

fn role_word(role: Option<BodyRole>) -> &'static str {
    match role {
        Some(BodyRole::DesignSpace) => "Design space",
        Some(BodyRole::Preserve) => "Keep",
        Some(BodyRole::Obstacle) => "Keep out",
        None => "no role",
    }
}

fn body_names(s: &Session) -> Result<Vec<String>> {
    Ok(s.world_state()?.bodies.iter().map(|b| b.name.clone()).collect())
}

/// Bodies named by `bodies` or, without it, the selected bodies and the bodies of selected faces.
fn chosen_bodies(s: &Session, p: &Value) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    if let Some(list) = p.get("bodies") {
        let list: Vec<String> = serde_json::from_value(list.clone()).map_err(error)?;
        out = list;
    } else {
        for sel in &s.selection {
            let name = match sel {
                Sel::Body { name } => Some(name.clone()),
                Sel::Face { body, .. } | Sel::Edge { body, .. } | Sel::Vertex { body, .. } => Some(body.clone()),
                _ => None,
            };
            if let Some(n) = name
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
    }
    if out.is_empty() {
        return Err(error("SELECT_BODIES_FIRST: select a body (or a face of it) in the view first"));
    }
    let known = body_names(s)?;
    if let Some(missing) = out.iter().find(|b| !known.contains(b)) {
        return Err(error(format!("BODY_UNKNOWN: {missing}")));
    }
    Ok(out)
}

/// `study.generation_body_role`: role design_space | preserve | obstacle | none.
pub fn body_role(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let mut setup = setup_of(&study);
    let role = match p.get("role").and_then(Value::as_str) {
        Some("none") => None,
        Some(r) => Some(serde_json::from_value::<BodyRole>(json!(r)).map_err(error)?),
        None => return Err(error("role required: design_space, preserve, obstacle or none")),
    };
    for body in chosen_bodies(s, p)? {
        if role != Some(BodyRole::Preserve)
            && let Some(face) = setup.faces.iter().find(|f| f.body.as_deref() == Some(body.as_str()))
        {
            return Err(error(format!(
                "BODY_HAS_FACES: {body} carries the face {} (a support, load or exact face); remove its faces before making it {}",
                face.name,
                role_word(role)
            )));
        }
        setup.bodies.retain(|b| b.body != body);
        if let Some(role) = role {
            setup.bodies.push(SetupBody { body, role, box_mm: None });
        }
    }
    save(s, study, setup)
}

fn face_index_by_name(s: &mut Session, body: &str, name: &str) -> Result<usize> {
    let reply = s.execute("model.faces", &json!({"body":body}))?;
    reply["faces"]
        .as_array()
        .and_then(|fs| fs.iter().find(|f| f["name"].as_str() == Some(name)))
        .and_then(|f| f["index"].as_u64())
        .map(|i| i as usize)
        .ok_or_else(|| error(format!("FACE_MISSING: the face {name} of {body} is gone; pick it again")))
}

/// The selector of one face, from the current geometry. An exact body's round face takes
/// its exact cylinder.
fn derive(
    s: &mut Session,
    body: &str,
    index: Option<usize>,
    point: Option<[f64; 3]>,
    chord: f64,
) -> Result<(Value, &'static str, String, Option<String>)> {
    let state = s.world_state()?;
    let b = state.bodies.iter().find(|b| b.name == body).ok_or_else(|| error(format!("BODY_UNKNOWN: {body}")))?;
    let mesh = b.body.is_mesh();
    let fs = solidcraft_io::gendesign_capture::face_selector(&b.body, if mesh { None } else { index }, point, chord).map_err(error)?;
    let mut selector = fs.selector;
    let mut name = None;
    if !mesh && let Some(index) = index {
        let reply = s.execute("model.faces", &json!({"body":body}))?;
        let face = reply["faces"].as_array().and_then(|f| f.iter().find(|f| f["index"].as_u64() == Some(index as u64))).cloned();
        if let Some(face) = face {
            name = face["name"].as_str().map(str::to_owned);
            if fs.kind == "round"
                && let Some(c) = face.get("cylinder").filter(|c| c.is_object())
                && let (Some(r), Some(axis), Some(origin)) = (c["radius"].as_f64(), c.get("axis"), c.get("origin"))
            {
                selector["cylinder"] = json!({"point": origin, "axis": axis, "radius_mm": r});
            }
        }
        if name.is_none() {
            return Err(error("FACE_UNNAMED"));
        }
    }
    let selector = serde_json::from_slice(&gendesign_contracts::canonical(&selector).map_err(error)?).map_err(error)?;
    Ok((selector, fs.kind, fs.description, name))
}

fn free_name(setup: &GenerationSetup, base: &str) -> String {
    (1..).map(|n| format!("{base} {n}")).find(|n| !setup.faces.iter().any(|f| &f.name == n)).unwrap_or_else(|| base.to_owned())
}

/// `study.generation_face`: use support | interface | load for the selected faces.
/// support: dofs ("xyz" default). load: case, force_n?, moment_nm?, at_mm?.
pub fn bind_face(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let mut setup = setup_of(&study);
    let usage = p.get("use").and_then(Value::as_str).ok_or_else(|| error("use required: support, interface or load"))?;
    if !matches!(usage, "support" | "interface" | "load") {
        return Err(error("use must be support, interface or load"));
    }
    let chord = setup.capture_chord_mm.unwrap_or(DEFAULT_CHORD_MM);
    let vec3 = |key: &str| -> Result<Option<[f64; 3]>> {
        p.get(key).filter(|v| !v.is_null()).map(|v| serde_json::from_value(v.clone()).map_err(error)).transpose()
    };
    let (force, moment, at) = (vec3("force_n")?, vec3("moment_nm")?, vec3("at_mm")?);
    if usage == "load" {
        let size = |v: &Option<[f64; 3]>| v.map(|v| v.iter().map(|x| x * x).sum::<f64>()).unwrap_or(0.0);
        if size(&force) == 0.0 && size(&moment) == 0.0 {
            return Err(error("LOAD_EMPTY: enter a force (N) or a twist (N m) first"));
        }
        if at.is_some() && force.is_none() {
            return Err(error("LOAD_AT_NEEDS_FORCE: a point of action needs a force"));
        }
    }
    let dofs = p.get("dofs").and_then(Value::as_str).unwrap_or("xyz").to_owned();
    let picks: Vec<(String, usize, [f64; 3])> = s
        .selection
        .iter()
        .filter_map(|sel| match sel {
            Sel::Face { body, index, point } => Some((body.clone(), *index, [point.x, point.y, point.z])),
            _ => None,
        })
        .collect();
    if picks.is_empty() {
        return Err(error("SELECT_FACES_FIRST: select one or more faces in the view first"));
    }
    let mut named = Vec::new();
    for (body, index, point) in picks {
        match setup.role_of(&body) {
            Some(BodyRole::Preserve) => {}
            None => setup.bodies.push(SetupBody { body: body.clone(), role: BodyRole::Preserve, box_mm: None }),
            other => {
                return Err(error(format!(
                    "FACE_NOT_ON_KEPT_BODY: supports, loads and exact faces must be faces of a Keep body; {body} is {}",
                    role_word(other)
                )));
            }
        }
        let mesh = s.world_state()?.bodies.iter().find(|b| b.name == body).is_some_and(|b| b.body.is_mesh());
        let (selector, kind, _, face_name) = derive(s, &body, Some(index), Some(point), chord)?;
        let name = if let Some(existing) = setup.faces.iter().find(|f| f.body.as_deref() == Some(body.as_str()) && f.selector == selector) {
            existing.name.clone()
        } else {
            let name = match p.get("name").and_then(Value::as_str) {
                Some(n) if !setup.faces.iter().any(|f| f.name == n) => n.to_owned(),
                _ => free_name(&setup, &format!("{body} {kind}")),
            };
            setup.faces.push(SetupFace { name: name.clone(), body: Some(body.clone()), face: face_name, point_mm: mesh.then_some(point), selector });
            name
        };
        match usage {
            "support" => {
                setup.supports.retain(|x| x.region != name);
                setup.supports.push(GenerationSupport { region: name.clone(), dofs: dofs.clone() });
            }
            "interface" => {
                if !setup.interfaces.contains(&name) {
                    setup.interfaces.push(name.clone());
                }
            }
            _ => {
                let case_name = p
                    .get("case")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| setup.load_cases.first().map(|c| c.name.clone()))
                    .unwrap_or_else(|| "case 1".into());
                if !setup.load_cases.iter().any(|c| c.name == case_name) {
                    setup.load_cases.push(SetupLoadCase { name: case_name.clone(), weight: 1.0, loads: Vec::new() });
                }
                if let Some(case) = setup.load_cases.iter_mut().find(|c| c.name == case_name) {
                    case.loads.push(GenerationLoad { region: name.clone(), force_n: force, moment_nm: moment, at_mm: at });
                }
            }
        }
        named.push(name);
    }
    let mut out = save(s, study, setup)?;
    out["bound"] = json!(named);
    Ok(out)
}

/// `study.generation_case`: name; weight?; rename?; remove?: true.
pub fn edit_case(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let mut setup = setup_of(&study);
    let name = p.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).ok_or_else(|| error("name required"))?.to_owned();
    if p.get("remove") == Some(&json!(true)) {
        let before = setup.load_cases.len();
        setup.load_cases.retain(|c| c.name != name);
        if before == setup.load_cases.len() {
            return Err(error(format!("LOAD_CASE_UNKNOWN: {name}")));
        }
        return save(s, study, setup);
    }
    if !setup.load_cases.iter().any(|c| c.name == name) {
        setup.load_cases.push(SetupLoadCase { name: name.clone(), weight: 1.0, loads: Vec::new() });
    }
    let rename = p.get("rename").and_then(Value::as_str).map(str::to_owned);
    if let Some(r) = &rename
        && setup.load_cases.iter().any(|c| &c.name == r)
    {
        return Err(error(format!("LOAD_CASE_EXISTS: {r}")));
    }
    if let Some(case) = setup.load_cases.iter_mut().find(|c| c.name == name) {
        if let Some(w) = p.get("weight").and_then(Value::as_f64) {
            case.weight = w;
        }
        if let Some(r) = rename {
            case.name = r;
        }
    }
    save(s, study, setup)
}

/// `study.generation_remove`: face (and every use of it), or case + load (index), or
/// support (face name), or interface (face name).
pub fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let mut setup = setup_of(&study);
    let text = |k: &str| p.get(k).and_then(Value::as_str).map(str::to_owned);
    if let Some(face) = text("face") {
        if !setup.faces.iter().any(|f| f.name == face) {
            return Err(error(format!("FACE_UNKNOWN: {face}")));
        }
        setup.faces.retain(|f| f.name != face);
        setup.supports.retain(|x| x.region != face);
        setup.interfaces.retain(|x| x != &face);
        for c in &mut setup.load_cases {
            c.loads.retain(|l| l.region != face);
        }
    } else if let Some(case) = text("case") {
        let index = p.get("load").and_then(Value::as_u64).ok_or_else(|| error("load (index) required with case"))? as usize;
        let c = setup.load_cases.iter_mut().find(|c| c.name == case).ok_or_else(|| error(format!("LOAD_CASE_UNKNOWN: {case}")))?;
        if index >= c.loads.len() {
            return Err(error("LOAD_UNKNOWN"));
        }
        c.loads.remove(index);
    } else if let Some(face) = text("support") {
        setup.supports.retain(|x| x.region != face);
    } else if let Some(face) = text("interface") {
        setup.interfaces.retain(|x| x != &face);
    } else {
        return Err(error("give face, case + load, support or interface"));
    }
    save(s, study, setup)
}

/// `study.generation_options`: up, rotate_z_deg, material or material_preset, safety_factor (target SF),
/// auto_strengthen, voxel_mm, volume_fraction, min_feature_mm, capture_chord_mm, name,
/// settings (spec keys passed through; null removes one).
pub fn options(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let mut g = setup_of(&study);
    let num = |k: &str| p.get(k).and_then(Value::as_f64);
    if let Some(up) = p.get("up").and_then(Value::as_str) {
        if !["+X", "-X", "+Y", "-Y", "+Z", "-Z"].contains(&up) {
            return Err(error("up must be +X, -X, +Y, -Y, +Z or -Z"));
        }
        if g.orientation.up != up {
            g.orientation.rationale = None;
        }
        g.orientation.up = up.into();
    }
    if let Some(r) = p.get("rotate_z_deg").and_then(Value::as_i64) {
        if ![0, 90, 180, 270].contains(&r) {
            return Err(error("rotate_z_deg must be 0, 90, 180 or 270"));
        }
        g.orientation.rotate_z_deg = r as i32;
    }
    if p.get("material").is_some() && p.get("material_preset").is_some() {
        return Err(error("SPEC_MATERIAL_INVALID: give material or material_preset, not both"));
    }
    if let Some(m) = p.get("material") {
        g.material = serde_json::from_value::<GenerationMaterial>(m.clone()).map_err(error)?;
    } else if let Some(m) = p.get("material_preset") {
        let m = m.as_str().ok_or_else(|| error("SPEC_MATERIAL_INVALID: material_preset must be text"))?;
        g.material = GenerationMaterial { preset: Some(m.into()), datasheet: None, safety_factor: g.material.safety_factor };
    }
    if let Some(v) = num("safety_factor") {
        if !(1.0..=10.0).contains(&v) {
            return Err(error("SAFETY_FACTOR_INVALID: use 1 to 10 (4 is the project default)"));
        }
        g.target_sf = Some(v);
    }
    if let Some(v) = p.get("auto_strengthen").and_then(Value::as_bool) {
        g.auto_strengthen = Some(v);
    }
    if let Some(v) = num("voxel_mm") {
        if !(0.1..=10.0).contains(&v) {
            return Err(error("VOXEL_INVALID: use 0.1 to 10 mm"));
        }
        g.voxel_mm = v;
    }
    if let Some(v) = num("volume_fraction") {
        if !(0.01..=1.0).contains(&v) {
            return Err(error("MATERIAL_AMOUNT_INVALID: use 0.01 to 1"));
        }
        g.volume_fraction = v;
    }
    if let Some(v) = p.get("min_feature_mm") {
        g.min_feature_mm = v.as_f64();
    }
    if let Some(v) = p.get("capture_chord_mm") {
        g.capture_chord_mm = v.as_f64();
    }
    if let Some(n) = p.get("name") {
        g.name = n.as_str().map(str::to_owned).filter(|n| !n.trim().is_empty());
    }
    if let Some(Value::Object(m)) = p.get("settings") {
        for (k, v) in m {
            if v.is_null() {
                g.settings.remove(k);
            } else {
                g.settings.insert(k.clone(), v.clone());
            }
        }
    }
    save(s, study, g)
}

/// `study.generation_from_spec`: path to a `gendesign generate` spec. Its mesh bodies name host
/// bodies (imported under the same names); a box body names a host body of that name or stays a
/// box. Regions, load cases (one shared support set), interfaces and settings are taken as they are.
pub fn from_spec(s: &mut Session, p: &Value) -> Result<Value> {
    let path = p.get("path").and_then(Value::as_str).ok_or_else(|| error("path required"))?;
    let bytes = std::fs::read(path).map_err(|e| error(format!("SPEC_READ: {e}")))?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(error("INPUT_LIMIT"));
    }
    let Value::Object(mut spec) = serde_json::from_slice::<Value>(&bytes).map_err(|e| error(format!("SPEC_PARSE: {e}")))? else {
        return Err(error("SPEC_PARSE: not an object"));
    };
    let study = definition(s)?;
    let known = body_names(s)?;
    let mut g = GenerationSetup::new(None);
    let mut missing = Vec::new();
    for (key, role, mesh) in [
        ("design_space", BodyRole::DesignSpace, false),
        ("preserve", BodyRole::Preserve, false),
        ("obstacles", BodyRole::Obstacle, false),
        ("mesh_design_space", BodyRole::DesignSpace, true),
        ("mesh_preserve", BodyRole::Preserve, true),
        ("mesh_obstacles", BodyRole::Obstacle, true),
    ] {
        let Some(list) = spec.remove(key) else { continue };
        for b in list.as_array().cloned().unwrap_or_default() {
            let name = b["name"].as_str().ok_or_else(|| error("SPEC_BODY_UNNAMED"))?.to_owned();
            let in_host = known.contains(&name);
            let box_mm = if in_host {
                None
            } else if mesh {
                missing.push(name.clone());
                continue;
            } else {
                Some([serde_json::from_value(b["min"].clone()).map_err(error)?, serde_json::from_value(b["max"].clone()).map_err(error)?])
            };
            g.bodies.push(SetupBody { body: name, role, box_mm });
        }
    }
    if !missing.is_empty() {
        return Err(error(format!("SPEC_BODIES_NOT_IN_DESIGN: import these bodies under the same names first: {}", missing.join(", "))));
    }
    if let Some(Value::Object(regions)) = spec.remove("regions") {
        for (name, sel) in regions {
            let Value::Object(mut sel) = sel else { return Err(error(format!("SPEC_REGION_INVALID: {name}"))) };
            let body = sel.remove("body").and_then(|b| b.as_str().map(str::to_owned));
            g.faces.push(SetupFace { name, body, face: None, point_mm: None, selector: Value::Object(sel) });
        }
    }
    let mut shared: Option<Vec<GenerationSupport>> = None;
    for c in spec.remove("load_cases").and_then(|v| v.as_array().cloned()).unwrap_or_default() {
        let supports: Vec<GenerationSupport> = serde_json::from_value(c["supports"].clone()).map_err(error)?;
        if shared.as_ref().is_some_and(|s| s != &supports) {
            return Err(error("SPEC_SUPPORTS_DIFFER: every load case must use the same supports (other sets go in support_variants)"));
        }
        shared = Some(supports);
        g.load_cases.push(SetupLoadCase {
            name: c["name"].as_str().ok_or_else(|| error("SPEC_CASE_UNNAMED"))?.into(),
            weight: c["weight"].as_f64().unwrap_or(1.0),
            loads: serde_json::from_value(c["loads"].clone()).map_err(error)?,
        });
    }
    g.supports = shared.unwrap_or_default();
    let text = |v: Option<Value>| v.and_then(|v| v.as_str().map(str::to_owned));
    g.name = text(spec.remove("name"));
    g.description = text(spec.remove("description"));
    if let Some(v) = spec.remove("interfaces") {
        g.interfaces = serde_json::from_value(v).map_err(error)?;
    }
    if let Some(v) = spec.remove("orientation") {
        g.orientation = serde_json::from_value::<GenerationOrientation>(v).map_err(error)?;
    }
    if let Some(v) = spec.remove("material") {
        g.material = serde_json::from_value::<GenerationMaterial>(v).map_err(|e| error(format!("SPEC_MATERIAL_UNSUPPORTED: {e}")))?;
    }
    g.voxel_mm = spec.remove("voxel_mm").and_then(|v| v.as_f64()).ok_or_else(|| error("SPEC_VOXEL_MISSING"))?;
    g.volume_fraction = spec.remove("volume_fraction").and_then(|v| v.as_f64()).ok_or_else(|| error("SPEC_VOLUME_FRACTION_MISSING"))?;
    g.min_feature_mm = spec.remove("min_feature_mm").and_then(|v| v.as_f64());
    g.capture_chord_mm = spec.remove("chord_mm").and_then(|v| v.as_f64());
    g.target_sf = None;
    g.auto_strengthen = None;
    if let Some(Value::Object(mut st)) = spec.remove("strength") {
        g.target_sf = st.remove("target_sf").and_then(|v| v.as_f64());
        g.auto_strengthen = st.remove("auto_strengthen").and_then(|v| v.as_bool());
        if !st.is_empty() {
            spec.insert("strength".into(), Value::Object(st));
        }
    }
    if let Some(k) = spec.keys().find(|k| MODELLED_SPEC_KEYS.contains(&k.as_str())) {
        return Err(error(format!("SPEC_KEY_UNSUPPORTED: {k}")));
    }
    g.settings = spec;
    save(s, study, g)
}

/// The study's part name, usable as a file name.
fn part_name(study: &Study, setup: &GenerationSetup) -> String {
    let raw = setup.name.clone().unwrap_or_else(|| study.title.clone());
    let clean: String = raw.chars().map(|c| if c == '/' || c == '\\' || c.is_control() { '-' } else { c }).take(128).collect();
    if clean.trim().is_empty() { "part".into() } else { clean }
}

/// The generation request of the study's setup against the current geometry. The capture must
/// be current (the caller checks), so body order and object ids match the capture's face map.
pub fn request(s: &mut Session) -> Result<GenerationRequest> {
    let study = definition(s)?;
    let setup = study.generation.clone().ok_or_else(|| error("GENERATION_SETUP_MISSING: give the bodies roles first"))?;
    setup.validate().map_err(error)?;
    validate_material(&setup.material)?;
    if !setup.bodies.iter().any(|b| b.role == BodyRole::DesignSpace) {
        return Err(error("NO_DESIGN_SPACE: mark at least one body as Design space (the room the part may fill)"));
    }
    if !setup.bodies.iter().any(|b| b.role == BodyRole::Preserve) {
        return Err(error("NO_KEPT_BODY: mark the bodies that must stay as they are (mounting plates, bosses) as Keep"));
    }
    if setup.supports.is_empty() {
        return Err(error("NO_SUPPORT: select the faces that are bolted or held still and press Fixed support"));
    }
    if setup.load_cases.is_empty() {
        return Err(error("NO_LOAD_CASE: add a load case and put a load on a face"));
    }
    if let Some(c) = setup.load_cases.iter().find(|c| c.loads.is_empty()) {
        return Err(error(format!("LOAD_CASE_EMPTY: the load case {} has no load; add one or remove the case", c.name)));
    }
    let names = body_names(s)?;
    let chord = setup.capture_chord_mm.unwrap_or(DEFAULT_CHORD_MM);
    let mut bodies = Vec::new();
    for b in &setup.bodies {
        let source = if let Some([min, max]) = b.box_mm {
            BodySource::Box { min, max }
        } else {
            let i = names.iter().position(|n| n == &b.body).ok_or_else(|| error(format!("BODY_MISSING: {} is no longer in the design", b.body)))?;
            BodySource::Captured { object_id: i as u64 + 2 }
        };
        bodies.push(GenerationBody { name: b.body.clone(), role: b.role, source });
    }
    let mut regions = BTreeMap::new();
    for f in &setup.faces {
        let mut selector = f.selector.clone();
        // A picked face is worked out again on the geometry being captured.
        if let Some(body) = &f.body
            && (f.face.is_some() || f.point_mm.is_some())
        {
            let index = match &f.face {
                Some(name) => Some(face_index_by_name(s, body, name)?),
                None => None,
            };
            selector = derive(s, body, index, f.point_mm, chord)?.0;
        }
        if let (Some(body), Value::Object(m)) = (&f.body, &mut selector) {
            m.insert("body".into(), json!(body));
        }
        regions.insert(f.name.clone(), selector);
    }
    let load_cases = setup
        .load_cases
        .iter()
        .map(|c| GenerationLoadCase { name: c.name.clone(), weight: c.weight, loads: c.loads.clone(), supports: setup.supports.clone() })
        .collect();
    let mut settings: Map<String, Value> = setup.settings.clone();
    if let Some(c) = setup.capture_chord_mm {
        settings.entry("chord_mm").or_insert(json!(c));
    }
    let req = GenerationRequest {
        schema_version: GENERATION_SCHEMA_VERSION,
        name: part_name(&study, &setup),
        description: setup.description.clone(),
        bodies,
        regions,
        load_cases,
        interfaces: setup.interfaces.clone(),
        orientation: setup.orientation.clone(),
        material: setup.material.clone(),
        target_sf: setup.target_sf,
        auto_strengthen: setup.auto_strengthen,
        voxel_mm: setup.voxel_mm,
        min_feature_mm: setup.min_feature_mm,
        volume_fraction: setup.volume_fraction,
        settings,
    };
    req.validate().map_err(error)?;
    Ok(req)
}

/// `study.generation_request`: the request `study.generate` would submit, without submitting.
pub fn preview_request(s: &mut Session, _: &Value) -> Result<Value> {
    let req = request(s)?;
    serde_json::to_value(&req).map_err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gendesign_contracts::{Objective, VERSION};

    /// Selectors are stored in canonical JSON, where a zero is the integer 0.
    fn nums(v: &Value) -> Vec<f64> {
        v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
    }

    fn session_with_study(s: &mut Session) {
        let study = Study {
            schema_version: VERSION,
            project_id: gendesign_contracts::id(),
            study_id: gendesign_contracts::id(),
            title: "plate".into(),
            regions: vec![],
            load_cases: vec![],
            process_profile: json!({"schema_version":1}),
            material_card: None,
            objective: Objective { kind: "minimum_compliance".into(), material_fraction: 0.5 },
            service_temperature_k: 293.15,
            load_duration_s: 0.,
            build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            generation: None,
        };
        s.execute("study.create", &json!({"study": study})).unwrap();
    }

    fn custom_material() -> Value {
        json!({"datasheet": {
            "label": "Measured PETG", "e_xy_pa": 1800000000.0, "e_z_pa": 1200000000.0,
            "tensile_xy_pa": 48000000.0, "tensile_z_pa": 18000000.0,
            "nu": 0.32, "density_kg_m3": 1270.0
        }})
    }

    #[test]
    fn custom_material_survives_save_reopen_and_generation_request() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("material-spec.json");
        let material = custom_material();
        let spec = json!({
            "name": "custom bracket",
            "design_space": [{"name":"Room", "min":[0,0,0], "max":[20,20,20]}],
            "preserve": [{"name":"Mount", "min":[0,0,0], "max":[2,20,20]}],
            "regions": {"mount": {"plane":{"point":[0,0,0],"normal":[-1,0,0]}}},
            "load_cases": [{"name":"push", "loads":[{"region":"mount","force_n":[10,0,0]}],
                "supports":[{"region":"mount","dofs":"xyz"}]}],
            "material": material, "voxel_mm":1.0, "volume_fraction":0.3
        });
        std::fs::write(&path, serde_json::to_vec(&spec).unwrap()).unwrap();
        let mut s = Session::default();
        session_with_study(&mut s);
        s.execute("study.generation_from_spec", &json!({"path":path})).unwrap();
        // Exercise the same options command as the editor, preserving the inline datasheet.
        s.execute("study.generation_options", &json!({"material":material,"safety_factor":3.5})).unwrap();
        let saved = dir.path().join("custom.solidcraft");
        s.execute("file.save_as", &json!({"path":saved})).unwrap();
        let mut reopened = Session::new(solidcraft_io::read_design(&std::fs::read(saved).unwrap()).unwrap());
        let request = reopened.execute("study.generation_request", &json!({})).unwrap();
        assert_eq!(gendesign_contracts::canonical(&request["material"]).unwrap(), gendesign_contracts::canonical(&material).unwrap());
        assert_eq!(request["target_sf"], 3.5);
        let spec: gendesign_analysis::generation_material::MaterialSpec = serde_json::from_value(request["material"].clone()).unwrap();
        let m = gendesign_analysis::generation_material::resolve(&spec, dir.path(), &mut Vec::new()).unwrap();
        assert_eq!(m.e_xy_pa, 1.8e9);
        assert_eq!(m.e_z_pa, 1.2e9);
        assert_eq!(m.s_z_pa, 18e6);
        assert_eq!(m.density_kg_m3, 1270.0);
        assert_eq!(m.label, "Measured PETG (datasheet, not calibrated)");
    }

    #[test]
    fn invalid_material_options_leave_the_whole_study_unchanged() {
        let mut s = Session::default();
        session_with_study(&mut s);
        s.execute("study.generation_options", &json!({"material":custom_material()})).unwrap();
        let before = s.doc.gendesign_study.clone();
        let mut invalid = Vec::new();
        for (field, value) in [
            ("e_xy_pa", json!(0)),
            ("e_z_pa", json!(-1)),
            ("tensile_xy_pa", json!(0)),
            ("tensile_z_pa", json!(-1)),
            ("nu", json!(0.5)),
            ("density_kg_m3", json!(0)),
            ("e_z_pa", json!(1e12)),
            ("e_xy_pa", json!("NaN")),
            ("unsupported", json!(1)),
        ] {
            let mut m = custom_material();
            m["datasheet"][field] = value;
            invalid.push(json!({"material":m,"up":"+X","safety_factor":6}));
        }
        invalid.extend([
            json!({"material":{"preset":"unknown"}}),
            json!({"material":{"preset":"pla-nominal-v1","datasheet":custom_material()["datasheet"]}}),
            json!({"material":{}}),
            json!({"material":{"file":"untrusted.json"}}),
            json!({"material_preset":42}),
            json!({"material":custom_material(),"material_preset":"pla-nominal-v1"}),
        ]);
        for params in invalid {
            assert!(s.execute("study.generation_options", &params).is_err(), "accepted {params}");
            assert_eq!(s.doc.gendesign_study, before, "mutated study on {params}");
        }
    }

    #[test]
    fn pla_preset_can_be_restored_without_changing_nominal_properties() {
        let mut s = Session::default();
        session_with_study(&mut s);
        s.execute("study.generation_options", &json!({"material":custom_material()})).unwrap();
        s.execute("study.generation_options", &json!({"material_preset":"pla-nominal-v1"})).unwrap();
        let material = s.doc.gendesign_study.as_ref().unwrap().generation.as_ref().unwrap().material.clone();
        assert_eq!(material, GenerationSetup::new(None).material);
        let spec = serde_json::from_value(serde_json::to_value(material).unwrap()).unwrap();
        let m = gendesign_analysis::generation_material::resolve(&spec, std::path::Path::new("."), &mut Vec::new()).unwrap();
        assert_eq!(m.e_xy_pa, 2.3e9);
        assert_eq!(m.e_z_pa, 0.85 * 2.3e9);
        assert_eq!(m.s_xy_pa, 40e6);
        assert_eq!(m.s_z_pa, 20e6);
        assert_eq!(m.safety_factor, 4.0);
    }

    /// A 40 x 30 x 10 mm plate with a 10 mm hole: its bottom face is a flat selector facing
    /// -Z, its hole wall a round one of radius 5 along Z.
    #[test]
    fn picked_faces_become_plane_and_cylinder_selectors() {
        let mut s = Session::default();
        s.execute("solid.box", &json!({"length": 40, "width": 30, "height": 10, "body_name": "Plate"})).unwrap();
        s.execute("solid.cylinder", &json!({"base": [20, 15, -1], "radius": 5, "height": 12, "body_name": "Drill"})).unwrap();
        s.execute("solid.combine", &json!({"target": "Plate", "tools": ["Drill"], "operation": "cut"})).unwrap();
        session_with_study(&mut s);
        let body = body_names(&s).unwrap()[0].clone();
        let faces = s.execute("model.faces", &json!({"body": body})).unwrap();
        let faces = faces["faces"].as_array().unwrap().clone();
        let bottom = faces.iter().find(|f| f["plane_normal"].as_array().is_some_and(|n| n[2].as_f64().unwrap() < -0.99)).unwrap();
        let hole = faces.iter().find(|f| f["cylinder"].is_object()).unwrap();
        for (face, usage) in [(bottom, "support"), (hole, "interface")] {
            s.execute("select.set", &json!({"items":[{"type":"face","body":body,"index":face["index"]}]})).unwrap();
            s.execute("study.generation_face", &json!({"use": usage})).unwrap();
        }
        s.execute("select.set", &json!({"items":[{"type":"face","body":body,"index":hole["index"]}]})).unwrap();
        s.execute("study.generation_face", &json!({"use":"load","case":"push","force_n":[10,0,0]})).unwrap();
        let g = s.doc.gendesign_study.clone().unwrap().generation.unwrap();
        assert_eq!(g.role_of(&body), Some(BodyRole::Preserve));
        assert_eq!(g.faces.len(), 2, "the hole is named once for its two uses");
        let plane = &g.faces[0].selector["plane"];
        assert_eq!(nums(&plane["normal"]), [0.0, 0.0, -1.0]);
        assert!(plane["point"][2].as_f64().unwrap().abs() < 1e-9);
        let cyl = &g.faces[1].selector["cylinder"];
        assert!((cyl["radius_mm"].as_f64().unwrap() - 5.0).abs() < 1e-6, "{cyl}");
        assert_eq!(g.supports.len(), 1);
        assert_eq!(g.interfaces.len(), 1);
        assert_eq!(g.load_cases[0].loads[0].region, g.faces[1].name);
        // Without a design space the request is refused in plain words.
        let e = request(&mut s).unwrap_err().to_string();
        assert!(e.contains("NO_DESIGN_SPACE"), "{e}");
        // A body with faces in use cannot leave the Keep role.
        s.execute("select.set", &json!({"items":[{"type":"body","name":body}]})).unwrap();
        assert!(s.execute("study.generation_body_role", &json!({"role":"obstacle"})).is_err());
    }

    /// A mesh body's facets are grouped from the picked point: the flat bottom of an
    /// imported box, and the round wall of an imported tube.
    #[test]
    fn mesh_body_facets_group_into_selectors() {
        let dir = std::env::temp_dir().join(format!("gendesign-setup-{}", gendesign_contracts::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stl = dir.join("tube.stl");
        // A closed 24-sided tube, r = 3, z 0..8, written as ASCII STL.
        let n = 24;
        let mut text = String::from("solid tube\n");
        let pt = |i: usize, z: f64| {
            let a = std::f64::consts::TAU * (i % n) as f64 / n as f64;
            [3.0 * a.cos(), 3.0 * a.sin(), z]
        };
        let mut facet = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
            text.push_str("facet normal 0 0 0\nouter loop\n");
            for p in [a, b, c] {
                text.push_str(&format!("vertex {} {} {}\n", p[0], p[1], p[2]));
            }
            text.push_str("endloop\nendfacet\n");
        };
        for i in 0..n {
            facet(pt(i, 0.), pt(i + 1, 0.), pt(i + 1, 8.));
            facet(pt(i, 0.), pt(i + 1, 8.), pt(i, 8.));
            facet([0., 0., 0.], pt(i + 1, 0.), pt(i, 0.));
            facet([0., 0., 8.], pt(i, 8.), pt(i + 1, 8.));
        }
        text.push_str("endsolid tube\n");
        std::fs::write(&stl, text).unwrap();
        let mut s = Session::default();
        s.execute("file.insert_mesh", &json!({"path": stl.to_string_lossy()})).unwrap();
        session_with_study(&mut s);
        let body = body_names(&s).unwrap()[0].clone();
        s.execute("select.set", &json!({"items":[{"type":"face","body":body,"point":[0.0, 0.0, 0.0]}]})).unwrap();
        s.execute("study.generation_face", &json!({"use":"support"})).unwrap();
        let wall = pt(3, 4.0);
        let inside = [wall[0] * 0.999, wall[1] * 0.999, 4.0];
        s.execute("select.set", &json!({"items":[{"type":"face","body":body,"point":inside}]})).unwrap();
        s.execute("study.generation_face", &json!({"use":"interface"})).unwrap();
        let g = s.doc.gendesign_study.clone().unwrap().generation.unwrap();
        assert_eq!(nums(&g.faces[0].selector["plane"]["normal"]), [0.0, 0.0, -1.0], "{:?}", g.faces[0]);
        let cyl = &g.faces[1].selector["cylinder"];
        assert_eq!(nums(&cyl["axis"]), [0.0, 0.0, 1.0], "{cyl}");
        assert!((cyl["radius_mm"].as_f64().unwrap() - 3.0).abs() < 1e-5, "{cyl}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
