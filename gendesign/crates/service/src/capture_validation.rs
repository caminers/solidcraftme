//! Validate captured format, unit, and snapshot-bound triangle/face identity before publication.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub fn validate(c: &Capture) -> Result<()> {
    let mut native: Value = serde_json::from_slice(&c.source.bytes).map_err(err)?;
    if canonical(
        native
            .get("gendesign_study")
            .ok_or("SOURCE_STUDY_MISSING")?,
    )? != canonical(&c.study)?
    {
        return Err("SOURCE_STUDY_MISMATCH".into());
    }
    if let Some(value) = native.get("gendesign_analysis").filter(|v| !v.is_null()) {
        let selected: gendesign_contracts::analysis_selection::AnalysisSelection =
            serde_json::from_value(value.clone()).map_err(err)?;
        selected.validate()?;
        if selected.project_id != c.study.project_id || selected.study_id != c.study.study_id {
            return Err("SOURCE_ANALYSIS_SELECTION_SCOPE_INVALID".into());
        }
    }
    native
        .as_object_mut()
        .ok_or("SOURCE_INVALID")?
        .remove("gendesign_analysis");
    native
        .as_object_mut()
        .ok_or("SOURCE_INVALID")?
        .remove("gendesign_study");
    if digest(&canonical(&native)?) != c.geometry_fingerprint {
        return Err("SOURCE_FINGERPRINT_MISMATCH".into());
    }
    if c.surface.bytes.len() > MAX_ARTIFACT || c.source.bytes.len() > MAX_ARTIFACT {
        return Err("ARTIFACT_SIZE_LIMIT".into());
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&c.surface.bytes)).map_err(err)?;
    if zip.len() > 32 {
        return Err("SURFACE_PACKAGE_LIMIT".into());
    }
    gendesign_contracts::three_mf_package::validate_directory(&c.surface.bytes, zip.len())?;
    let mut xml = Vec::new();
    zip.by_name("3D/3dmodel.model")
        .map_err(err)?
        .take(MAX_ARTIFACT as u64 + 1)
        .read_to_end(&mut xml)
        .map_err(err)?;
    if xml.len() > MAX_ARTIFACT {
        return Err("SURFACE_EXPANSION_LIMIT".into());
    }
    let mut reader = quick_xml::Reader::from_reader(xml.as_slice());
    let mut faces = BTreeMap::<(u64, u64), usize>::new();
    let mut objects = BTreeMap::<u64, u64>::new();
    let mut object = None;
    let mut vertices = 0usize;
    let mut model = false;
    let mut stack = Vec::<Vec<u8>>::new();
    let mut mesh_sections = BTreeMap::<u64, [usize; 3]>::new();
    let mut build_items = BTreeMap::<u64, usize>::new();
    loop {
        let event = reader.read_event().map_err(err)?;
        let is_start = matches!(&event, quick_xml::events::Event::Start(_));
        match event {
            quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                if stack.is_empty() && (model || e.local_name().as_ref() != b"model") {
                    return Err("SURFACE_XML_ROOT_INVALID".into());
                }
                let mut attrs = BTreeMap::new();
                for a in e.attributes() {
                    let a = a.map_err(err)?;
                    if attrs
                        .insert(
                            String::from_utf8(a.key.0.to_vec()).map_err(err)?,
                            String::from_utf8(a.value.into_owned()).map_err(err)?,
                        )
                        .is_some()
                    {
                        return Err("SURFACE_XML_DUPLICATE_ATTRIBUTE".into());
                    }
                }
                let local = e.local_name();
                if matches!(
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
                ) && e.name().as_ref() != local.as_ref()
                {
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
                            || !stack.is_empty()
                            || !is_start
                            || attrs.get("xmlns").map(String::as_str)
                                != Some("http://schemas.microsoft.com/3dmanufacturing/core/2015/02")
                            || attrs.get("unit").map(String::as_str) != Some("millimeter")
                            || attrs.get("xmlns:ft").map(String::as_str)
                                != Some(
                                    "https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10",
                                )
                        {
                            return Err("SURFACE_UNITS_OR_TAG_NAMESPACE".into());
                        }
                        model = true;
                    }
                    b"object" => {
                        if stack.as_slice() != [b"model".to_vec(), b"resources".to_vec()]
                            || !is_start
                        {
                            return Err("SURFACE_OBJECT_LOCATION_INVALID".into());
                        }
                        let id = number(&attrs, "id")?;
                        let count = number(&attrs, "ft:faces")?;
                        if count == 0 || objects.insert(id, count).is_some() {
                            return Err("SURFACE_OBJECT_INVALID".into());
                        }
                        object = Some(id);
                        vertices = 0;
                        mesh_sections.insert(id, [0; 3]);
                    }
                    b"mesh" | b"vertices" | b"triangles" => {
                        let id = object.ok_or("SURFACE_OBJECT_MISSING")?;
                        let (index, expected): (usize, &[&[u8]]) = match local.as_ref() {
                            b"mesh" => (0, &[b"model", b"resources", b"object"]),
                            b"vertices" => (1, &[b"model", b"resources", b"object", b"mesh"]),
                            _ => (2, &[b"model", b"resources", b"object", b"mesh"]),
                        };
                        if !is_start || stack.iter().map(Vec::as_slice).ne(expected.iter().copied())
                        {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                        let counts = mesh_sections.get_mut(&id).ok_or("SURFACE_OBJECT_MISSING")?;
                        counts[index] += 1;
                        if counts[index] != 1 {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                    }
                    b"vertex" => {
                        if stack.iter().map(Vec::as_slice).ne([
                            b"model".as_slice(),
                            b"resources",
                            b"object",
                            b"mesh",
                            b"vertices",
                        ]) {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                        for k in ["x", "y", "z"] {
                            let v: f64 =
                                attrs.get(k).ok_or("VERTEX_INVALID")?.parse().map_err(err)?;
                            if !v.is_finite() || v.abs() > 1e9 {
                                return Err("VERTEX_INVALID".into());
                            }
                        }
                        vertices += 1;
                        if vertices > 1_000_000 {
                            return Err("VERTEX_LIMIT".into());
                        }
                    }
                    b"triangle" => {
                        if stack.iter().map(Vec::as_slice).ne([
                            b"model".as_slice(),
                            b"resources",
                            b"object",
                            b"mesh",
                            b"triangles",
                        ]) {
                            return Err("SURFACE_MESH_STRUCTURE_INVALID".into());
                        }
                        let object = object.ok_or("SURFACE_OBJECT_MISSING")?;
                        let face = number(&attrs, "ft:face")?;
                        if face >= *objects.get(&object).ok_or("SURFACE_OBJECT_MISSING")? {
                            return Err("SURFACE_FACE_INVALID".into());
                        }
                        let a = number(&attrs, "v1")?;
                        let b = number(&attrs, "v2")?;
                        let d = number(&attrs, "v3")?;
                        if a == b
                            || b == d
                            || a == d
                            || [a, b, d].iter().any(|v| *v >= vertices as u64)
                        {
                            return Err("SURFACE_TRIANGLE_INVALID".into());
                        }
                        *faces.entry((object, face)).or_default() += 1;
                    }
                    b"component" => return Err("SURFACE_COMPONENT_UNSUPPORTED".into()),
                    b"item" => {
                        if stack.as_slice() != [b"model".to_vec(), b"build".to_vec()] {
                            return Err("SURFACE_BUILD_ITEM_LOCATION_INVALID".into());
                        }
                        if attrs.contains_key("transform") {
                            return Err("SURFACE_BUILD_TRANSFORM_UNSUPPORTED".into());
                        }
                        *build_items.entry(number(&attrs, "objectid")?).or_default() += 1;
                    }
                    _ => {}
                }
                if is_start {
                    if stack.len() >= 128 {
                        return Err("SURFACE_XML_DEPTH_LIMIT".into());
                    }
                    stack.push(local.as_ref().to_vec());
                }
            }
            quick_xml::events::Event::End(e) => {
                if e.local_name().as_ref() == b"object" {
                    object = None;
                }
                stack.pop().ok_or("SURFACE_XML_INVALID")?;
            }
            quick_xml::events::Event::DocType(_) => return Err("XML_DOCTYPE_FORBIDDEN".into()),
            quick_xml::events::Event::Eof => {
                if !stack.is_empty() {
                    return Err("SURFACE_XML_INVALID".into());
                }
                break;
            }
            _ => {}
        }
    }
    if !model || faces.is_empty() {
        return Err("SURFACE_EMPTY".into());
    }
    let bindings = c
        .face_map
        .get("bindings")
        .and_then(Value::as_array)
        .ok_or("FACE_MAP_INVALID")?;
    let mut mapped = BTreeSet::new();
    for b in bindings {
        let object = b["object_id"].as_u64().ok_or("FACE_MAP_INVALID")?;
        let face = b["face_index"].as_u64().ok_or("FACE_MAP_INVALID")?;
        if face >= *objects.get(&object).ok_or("FACE_MAP_OBJECT_INVALID")?
            || !mapped.insert((object, face))
        {
            return Err("FACE_MAP_DUPLICATE_OR_INVALID".into());
        }
        if mesh_sections.get(&object) != Some(&[1, 1, 1]) || build_items.get(&object) != Some(&1) {
            return Err("SURFACE_BUILD_OBJECT_NOT_UNIQUE".into());
        }
    }
    for r in &c.study.regions {
        let b = bindings
            .iter()
            .find(|b| b["body"].as_str() == Some(&r.body) && b["face"].as_str() == Some(&r.face))
            .ok_or("REGION_UNMAPPED")?;
        if !faces.contains_key(&(
            b["object_id"].as_u64().ok_or("FACE_MAP_INVALID")?,
            b["face_index"].as_u64().ok_or("FACE_MAP_INVALID")?,
        )) {
            return Err("REGION_HAS_NO_TRIANGLES".into());
        }
    }
    Ok(())
}
fn number(attrs: &BTreeMap<String, String>, key: &str) -> Result<u64> {
    attrs
        .get(key)
        .ok_or_else(|| format!("SURFACE_ATTRIBUTE_MISSING: {key}"))?
        .parse()
        .map_err(err)
}
