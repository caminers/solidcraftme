//! 3MF: a core-spec writer (millimetres; each triangle carries its tag as the
//! optional `ft:face` attribute that `inspect_3mf` requires, which other readers
//! ignore) and a reader for files with several objects.
use crate::TriMesh;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;

const CORE_NAMESPACE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
const TAG_NAMESPACE: &str = "https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10";
const MAX_MODEL_BYTES: u64 = 512 * 1024 * 1024;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>
"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>
"#;

/// One object of a 3MF file.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreeMfObject {
    pub id: u64,
    pub name: Option<String>,
    /// Millimetres, part frame (any build-item transform already applied).
    /// Tags come from `ft:face` if present, else 0.
    pub mesh: TriMesh,
}

/// Write one object with id 1. Coordinates keep full f64 precision.
pub fn write(mesh: &TriMesh, name: &str) -> Result<Vec<u8>, String> {
    write_objects(&[(1, name, mesh)])
}

/// Write several objects, each with one untransformed build item.
pub fn write_objects(objects: &[(u64, &str, &TriMesh)]) -> Result<Vec<u8>, String> {
    let mut xml = String::new();
    let _ = write!(
        xml,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"{CORE_NAMESPACE}\" xmlns:ft=\"{TAG_NAMESPACE}\"><resources>"
    );
    for (id, name, mesh) in objects {
        if mesh.triangles.is_empty() {
            return Err(format!("3MF_EMPTY_OBJECT: {id}"));
        }
        let mut m = (*mesh).clone();
        m.compact();
        let faces = m.tags.iter().copied().max().unwrap_or(0) as u64 + 1;
        let _ = write!(
            xml,
            "<object id=\"{id}\" type=\"model\" name=\"{}\" ft:faces=\"{faces}\"><mesh><vertices>",
            escape(name)
        );
        for p in &m.positions {
            if p.iter().any(|x| !x.is_finite()) {
                return Err(format!("3MF_NONFINITE_VERTEX: object {id}"));
            }
            // `{}` on f64 is the shortest text that round-trips exactly.
            let _ = write!(
                xml,
                "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
                p[0], p[1], p[2]
            );
        }
        xml.push_str("</vertices><triangles>");
        for (t, tag) in m.triangles.iter().zip(&m.tags) {
            let _ = write!(
                xml,
                "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\" ft:face=\"{tag}\"/>",
                t[0], t[1], t[2]
            );
        }
        xml.push_str("</triangles></mesh></object>");
    }
    xml.push_str("</resources><build>");
    for (id, _, _) in objects {
        let _ = write!(xml, "<item objectid=\"{id}\"/>");
    }
    xml.push_str("</build></model>\n");

    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // A fixed timestamp keeps the bytes reproducible.
    let opts = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for (name, body) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", RELS),
        ("3D/3dmodel.model", xml.as_str()),
    ] {
        zip.start_file(name, opts)
            .map_err(|e| format!("3MF_ZIP: {e}"))?;
        zip.write_all(body.as_bytes())
            .map_err(|e| format!("3MF_ZIP: {e}"))?;
    }
    let out = zip.finish().map_err(|e| format!("3MF_ZIP: {e}"))?;
    Ok(out.into_inner())
}

pub fn write_file(mesh: &TriMesh, name: &str, path: &std::path::Path) -> Result<(), String> {
    std::fs::write(path, write(mesh, name)?).map_err(|e| format!("3MF_WRITE: {e}"))
}

/// Read every mesh object in the root model, in file order. Unwelded input is
/// returned as stored; objects made only of components are refused when they
/// have a build item, and otherwise skipped.
pub fn read(bytes: &[u8]) -> Result<Vec<ThreeMfObject>, String> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("3MF_ZIP_INVALID: {e}"))?;
    let mut xml = Vec::new();
    zip.by_name("3D/3dmodel.model")
        .map_err(|_| "3MF_MODEL_MISSING".to_string())?
        .take(MAX_MODEL_BYTES + 1)
        .read_to_end(&mut xml)
        .map_err(|e| format!("3MF_READ: {e}"))?;
    if xml.len() as u64 > MAX_MODEL_BYTES {
        return Err("3MF_MODEL_TOO_LARGE".into());
    }
    let text = std::str::from_utf8(&xml).map_err(|_| "3MF_NOT_UTF8".to_string())?;
    parse_model(text)
}

pub fn read_file(path: &std::path::Path) -> Result<Vec<ThreeMfObject>, String> {
    read(&std::fs::read(path).map_err(|e| format!("3MF_OPEN: {e}"))?)
}

/// Select one object: `object_id` is required when the file holds several.
pub fn select(
    objects: Vec<ThreeMfObject>,
    object_id: Option<u64>,
) -> Result<ThreeMfObject, String> {
    match object_id {
        Some(id) => objects
            .into_iter()
            .find(|o| o.id == id)
            .ok_or_else(|| format!("3MF_OBJECT_NOT_FOUND: {id}")),
        None if objects.len() == 1 => objects
            .into_iter()
            .next()
            .ok_or_else(|| "3MF_NO_OBJECTS".to_string()),
        None => Err(format!(
            "3MF_OBJECT_ID_REQUIRED: file holds {} objects",
            objects.len()
        )),
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

struct Tag<'a> {
    name: &'a str,
    attrs: Vec<(&'a str, &'a str)>,
    closing: bool,
    self_closing: bool,
}

impl<'a> Tag<'a> {
    /// Attribute by exact name (so `ft:face` and `face` stay distinct).
    fn attr(&self, name: &str) -> Option<&'a str> {
        self.attrs.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
    }
    fn number<T: std::str::FromStr>(&self, name: &str) -> Result<T, String> {
        self.attr(name)
            .and_then(|v| v.trim().parse().ok())
            .ok_or_else(|| format!("3MF_ATTRIBUTE_INVALID: <{} {name}>", self.name))
    }
}

/// A minimal XML tag scanner: enough for the 3MF core model, no entities beyond
/// the predefined five, no DOCTYPE. Text content is ignored.
struct Scanner<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Scanner<'a> {
    fn next(&mut self) -> Result<Option<Tag<'a>>, String> {
        loop {
            let rest = self.s.get(self.i..).unwrap_or("");
            let Some(start) = rest.find('<') else {
                return Ok(None);
            };
            self.i += start;
            let rest = &self.s[self.i..];
            if rest.starts_with("<?") {
                let end = rest.find("?>").ok_or("3MF_XML_INVALID")?;
                self.i += end + 2;
                continue;
            }
            if rest.starts_with("<!--") {
                let end = rest.find("-->").ok_or("3MF_XML_INVALID")?;
                self.i += end + 3;
                continue;
            }
            if rest.starts_with("<!") {
                return Err("3MF_XML_DOCTYPE_FORBIDDEN".into());
            }
            // Find the closing '>', respecting quotes.
            let bytes = rest.as_bytes();
            let mut quote = 0u8;
            let mut end = None;
            for (k, &b) in bytes.iter().enumerate() {
                if quote != 0 {
                    if b == quote {
                        quote = 0;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = b;
                } else if b == b'>' {
                    end = Some(k);
                    break;
                }
            }
            let end = end.ok_or("3MF_XML_INVALID")?;
            let mut body = &rest[1..end];
            self.i += end + 1;
            let closing = body.starts_with('/');
            if closing {
                body = &body[1..];
            }
            let self_closing = body.ends_with('/');
            if self_closing {
                body = &body[..body.len() - 1];
            }
            let name_end = body
                .find(|c: char| c.is_ascii_whitespace())
                .unwrap_or(body.len());
            let name = &body[..name_end];
            let mut attrs = Vec::new();
            let mut a = body[name_end..].trim_start();
            while !a.is_empty() {
                let eq = a.find('=').ok_or("3MF_XML_INVALID")?;
                let key = a[..eq].trim();
                let v = a[eq + 1..].trim_start();
                let q = v.chars().next().ok_or("3MF_XML_INVALID")?;
                if q != '"' && q != '\'' {
                    return Err("3MF_XML_INVALID".into());
                }
                let close = v[1..].find(q).ok_or("3MF_XML_INVALID")?;
                attrs.push((key, &v[1..1 + close]));
                a = v[close + 2..].trim_start();
            }
            return Ok(Some(Tag {
                name,
                attrs,
                closing,
                self_closing,
            }));
        }
    }
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn unit_scale(unit: &str) -> Result<f64, String> {
    Ok(match unit {
        "micron" => 0.001,
        "millimeter" => 1.0,
        "centimeter" => 10.0,
        "inch" => 25.4,
        "foot" => 304.8,
        "meter" => 1000.0,
        other => return Err(format!("3MF_UNIT_UNSUPPORTED: {other}")),
    })
}

fn parse_model(text: &str) -> Result<Vec<ThreeMfObject>, String> {
    let mut sc = Scanner { s: text, i: 0 };
    let mut scale = 1.0;
    let mut seen_model = false;
    let mut objects: Vec<ThreeMfObject> = Vec::new();
    let mut component_only: Vec<u64> = Vec::new();
    let mut current: Option<ThreeMfObject> = None;
    let mut in_mesh = false;
    let mut items: BTreeMap<u64, Vec<Option<String>>> = BTreeMap::new();
    while let Some(tag) = sc.next()? {
        let name = local(tag.name);
        if tag.closing {
            match name {
                "object" => {
                    if let Some(o) = current.take() {
                        objects.push(o);
                    }
                }
                "mesh" => in_mesh = false,
                _ => {}
            }
            continue;
        }
        match name {
            "model" => {
                seen_model = true;
                scale = unit_scale(tag.attr("unit").unwrap_or("millimeter"))?;
            }
            "object" => {
                let id = tag.number::<u64>("id")?;
                if objects.iter().any(|o| o.id == id) {
                    return Err(format!("3MF_OBJECT_DUPLICATE: {id}"));
                }
                let o = ThreeMfObject {
                    id,
                    name: tag.attr("name").map(unescape),
                    mesh: TriMesh::new(),
                };
                if tag.self_closing {
                    objects.push(o);
                } else {
                    current = Some(o);
                }
            }
            "mesh" if current.is_some() => in_mesh = !tag.self_closing,
            "component" => {
                if let Some(o) = current.take() {
                    component_only.push(o.id);
                }
            }
            "vertex" if in_mesh => {
                if let Some(o) = current.as_mut() {
                    let p = [
                        tag.number::<f64>("x")? * scale,
                        tag.number::<f64>("y")? * scale,
                        tag.number::<f64>("z")? * scale,
                    ];
                    if p.iter().any(|x| !x.is_finite()) {
                        return Err(format!("3MF_VERTEX_INVALID: object {}", o.id));
                    }
                    o.mesh.push_vertex(p)?;
                }
            }
            "triangle" if in_mesh => {
                if let Some(o) = current.as_mut() {
                    let t = [
                        tag.number::<u32>("v1")?,
                        tag.number::<u32>("v2")?,
                        tag.number::<u32>("v3")?,
                    ];
                    if t.iter().any(|&v| v as usize >= o.mesh.positions.len()) {
                        return Err(format!("3MF_TRIANGLE_INVALID: object {}", o.id));
                    }
                    let tag_value = match tag.attr("ft:face") {
                        Some(_) => tag.number::<u32>("ft:face")?,
                        None => 0,
                    };
                    o.mesh.push_triangle(t, tag_value);
                }
            }
            "item" => {
                let id = tag.number::<u64>("objectid")?;
                items
                    .entry(id)
                    .or_default()
                    .push(tag.attr("transform").map(str::to_string));
            }
            _ => {}
        }
    }
    if !seen_model {
        return Err("3MF_MODEL_ELEMENT_MISSING".into());
    }
    for id in &component_only {
        if items.contains_key(id) {
            return Err(format!("3MF_COMPONENT_UNSUPPORTED: object {id}"));
        }
    }
    for o in &mut objects {
        let Some(list) = items.get(&o.id) else {
            continue;
        };
        if list.len() > 1 {
            return Err(format!("3MF_OBJECT_INSTANCED: object {}", o.id));
        }
        if let Some(Some(t)) = list.first() {
            // A translation written in the model's unit, so scale it too.
            apply_transform(&mut o.mesh, t, scale)?;
        }
    }
    Ok(objects)
}

/// 3MF 4x3 transform, row vectors: `x' = x m00 + y m10 + z m20 + m30`.
fn apply_transform(mesh: &mut TriMesh, text: &str, scale: f64) -> Result<(), String> {
    let v: Vec<f64> = text
        .split_ascii_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| format!("3MF_TRANSFORM_INVALID: {text}"))?;
    if v.len() != 12 || v.iter().any(|x| !x.is_finite()) {
        return Err(format!("3MF_TRANSFORM_INVALID: {text}"));
    }
    for p in &mut mesh.positions {
        let [x, y, z] = *p;
        *p = [0, 1, 2].map(|c| x * v[c] + y * v[3 + c] + z * v[6 + c] + v[9 + c] * scale);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::primitives::{box_mesh, cylinder};

    #[test]
    fn round_trip_exact_and_reproducible() {
        let m = cylinder([1.0, 2.0, 3.0], [4.0, 9.0, 11.0], 2.7, 0.005).unwrap();
        let bytes = write(&m, "a<b>").unwrap();
        assert_eq!(bytes, write(&m, "a<b>").unwrap());
        let objects = read(&bytes).unwrap();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].name.as_deref(), Some("a<b>"));
        assert_eq!(objects[0].mesh, m);
    }

    #[test]
    fn multi_object_select() {
        let a = box_mesh([0.0; 3], [1.0; 3]).unwrap();
        let b = box_mesh([2.0; 3], [5.0; 3]).unwrap();
        let bytes = write_objects(&[(3, "a", &a), (7, "b", &b)]).unwrap();
        let o = read(&bytes).unwrap();
        assert_eq!(o.iter().map(|x| x.id).collect::<Vec<_>>(), vec![3, 7]);
        assert!(select(o.clone(), None).unwrap_err().contains("REQUIRED"));
        assert!(select(o.clone(), Some(9)).is_err());
        assert_eq!(select(o, Some(7)).unwrap().mesh, b);
    }

    fn package(model: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("3D/3dmodel.model", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(model.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn foreign_files_units_prefix_transform_and_errors() {
        let verts = "<m:vertices><m:vertex x='1' y='0' z='0'/><m:vertex x='0' y='1' z='0'/><m:vertex x='0' y='0' z='1'/></m:vertices>";
        let tris = "<m:triangles><m:triangle v1='0' v2='1' v3='2'/></m:triangles>";
        let model = format!(
            "<?xml version='1.0'?><!-- c --><m:model unit='centimeter' xmlns:m='x'><m:resources><m:object id='5'><m:mesh>{verts}{tris}</m:mesh></m:object></m:resources><m:build><m:item objectid='5' transform='1 0 0 0 1 0 0 0 1 2 0 0'/></m:build></m:model>"
        );
        let o = read(&package(&model)).unwrap();
        // 1 cm -> 10 mm, plus a 2 cm translation.
        assert_eq!(o[0].mesh.positions[0], [30.0, 0.0, 0.0]);
        assert!(read(&package("<!DOCTYPE x><model/>")).is_err());
        assert!(read(&package("<nope/>")).is_err());
        assert!(read(b"not a zip").is_err());
        assert!(read(&package("<model><resources><object id='1'><mesh><vertices/><triangles><triangle v1='0' v2='1' v3='2'/></triangles></mesh></object></resources></model>")).is_err());
        let comp = "<model><resources><object id='1'><components><component objectid='2'/></components></object></resources><build><item objectid='1'/></build></model>";
        assert!(read(&package(comp)).unwrap_err().contains("COMPONENT"));
    }
}
