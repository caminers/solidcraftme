//! Explicit-tolerance tagged surface export for experimental study captures.
use crate::{IoError, MeshObject, Result, write_3mf};
use solidcraft_doc::ModelState;

/// Tolerance is an explicit millimetre chord parameter; the tessellator's
/// behavior is not a certified global CAD-distance bound.
pub fn tagged_surface(state: &ModelState, tolerance_mm: f64) -> Result<Vec<u8>> {
    if !tolerance_mm.is_finite() || !(0.00025..=1.0).contains(&tolerance_mm) {
        return Err(IoError::Invalid("study tessellation tolerance must be 0.00025..=1 mm".into()));
    }
    if state.bodies.is_empty() || state.bodies.len() > 1024 {
        return Err(IoError::Invalid("study body count invalid".into()));
    }
    let mut objects = Vec::with_capacity(state.bodies.len());
    let mut total_triangles = 0usize;
    for body in &state.bodies {
        let (positions, triangles, tri_faces, faces) =
            solidcraft_kernel::study_capture::tagged_surface(&body.body, tolerance_mm).map_err(capture_error)?;
        total_triangles = total_triangles.checked_add(triangles.len()).ok_or_else(|| IoError::Invalid("study mesh size overflow".into()))?;
        if positions.len() > 1_000_000 || total_triangles > 2_000_000 || triangles.len() != tri_faces.len() {
            return Err(IoError::Invalid("study mesh size or tags invalid".into()));
        }
        objects.push(MeshObject { name: body.name.clone(), positions, triangles, tri_faces, faces, ..Default::default() });
    }
    let bytes = write_3mf(&objects)?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(IoError::Invalid("study surface exceeds artifact limit".into()));
    }
    Ok(bytes)
}

/// A generation selector for one picked face (Stage 3 M4): the `plane` or
/// `cylinder` region the gendesign generator resolves on the captured surface
/// (`crates/topopt/SPEC.md`, "Selectors"), cut to the face's box with `within`.
/// It describes the exported surface for the external generator, so it is
/// worked out on the same tessellation the capture exports.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceSelector {
    /// `{"plane": {..}, "within": {..}}` or `{"cylinder": {..}, "within": {..}}`.
    pub selector: serde_json::Value,
    /// "flat" or "round".
    pub kind: &'static str,
    pub area_mm2: f64,
    /// Plain words, for example "flat, facing -Z, 60.0 x 25.0 mm".
    pub description: String,
}

fn capture_error(error: solidcraft_kernel::KernelError) -> IoError {
    match error {
        solidcraft_kernel::KernelError::Invalid(reason) => IoError::Invalid(reason),
        error => IoError::from(error),
    }
}

type P3 = [f64; 3];
fn axis_name(a: P3) -> String {
    for (k, n) in ["X", "Y", "Z"].iter().enumerate() {
        let d = a[k];
        if (d - 1.0).abs() < 1e-9 {
            return format!("+{n}");
        }
        if (d + 1.0).abs() < 1e-9 {
            return format!("-{n}");
        }
    }
    format!("({:.3}, {:.3}, {:.3})", a[0], a[1], a[2])
}

/// Describe an exact face or a picked mesh patch using kernel-computed geometry.
pub fn face_selector(body: &solidcraft_kernel::Body, face: Option<usize>, point: Option<P3>, chord_mm: f64) -> Result<FaceSelector> {
    if !chord_mm.is_finite() || !(0.00025..=1.0).contains(&chord_mm) {
        return Err(IoError::Invalid("selector chord must be 0.00025..=1 mm".into()));
    }
    use solidcraft_kernel::study_capture::{FaceRegion, FaceShape};
    let FaceRegion { min, max, area_mm2, shape } =
        solidcraft_kernel::study_capture::face_selector(body, face, point, chord_mm).map_err(capture_error)?;
    let within = serde_json::json!({"min": min, "max": max});
    let (selector, kind, description) = match shape {
        FaceShape::Plane { point, normal, dimensions_mm } => {
            let size_words = match dimensions_mm.as_slice() {
                [a, b] => format!("{a:.1} x {b:.1} mm"),
                _ => format!("{area_mm2:.0} mm2"),
            };
            (
                serde_json::json!({"plane": {"point": point, "normal": normal}, "within": within}),
                "flat",
                format!("flat, facing {}, {size_words}", axis_name(normal)),
            )
        }
        FaceShape::Cylinder { point, axis, radius_mm, diameter_mm, length_mm, hole } => (
            serde_json::json!({"cylinder": {"point": point, "axis": axis, "radius_mm": radius_mm}, "within": within}),
            "round",
            format!(
                "round {}, diameter {diameter_mm:.2} mm, axis {}, {length_mm:.1} mm long",
                if hole { "hole" } else { "boss" },
                axis_name(axis).trim_start_matches('+')
            ),
        ),
    };
    Ok(FaceSelector { selector, kind, area_mm2, description })
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcraft_doc::ModelBody;
    use solidcraft_kernel::{box_solid, cylinder};

    fn state(bodies: Vec<(&str, solidcraft_kernel::Body)>) -> ModelState {
        let mut s = ModelState::default();
        for (i, (name, body)) in bodies.into_iter().enumerate() {
            s.bodies.push(ModelBody::new(name.into(), body, i as u64));
        }
        s
    }

    /// Every B-rep face is tagged in the capture, for a box and a cylinder, so the
    /// mesher's switch from `tessellate(tol)` to `mesh(chord(tol))` lost no face.
    #[test]
    fn capture_tags_every_face() {
        let b = box_solid([0.0; 3].into(), [10.0, 20.0, 30.0].into()).unwrap();
        let c = cylinder([40.0, 0.0, 0.0].into(), [0.0, 0.0, 1.0].into(), 5.0, 12.0).unwrap();
        let faces = [b.face_count(), c.face_count()];
        let bytes = tagged_surface(&state(vec![("box", b), ("cyl", c)]), 0.01).unwrap();
        let (objects, _) = crate::read_3mf(&bytes).unwrap();
        assert_eq!(objects.len(), 2);
        // read_3mf drops the face tags; read them from the model part.
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("3D/3dmodel.model").unwrap(), &mut xml).unwrap();
        let parts: Vec<&str> = xml.split("<object ").skip(1).collect();
        assert_eq!(parts.len(), 2);
        for (part, f) in parts.iter().zip(faces) {
            for k in 0..f {
                assert!(part.contains(&format!("ft:face=\"{k}\"")), "face {k} of {f} untagged");
            }
            assert!(!part.contains(&format!("ft:face=\"{f}\"")));
        }
        assert!(tagged_surface(&state(vec![]), 0.01).is_err());
        let b = box_solid([0.0; 3].into(), [1.0, 1.0, 1.0].into()).unwrap();
        assert!(tagged_surface(&state(vec![("b", b)]), 2.0).is_err());
    }

    /// A picked planar face becomes a plane selector and a cylinder wall a
    /// cylinder selector, with the face's own geometry.
    #[test]
    fn face_selector_of_plane_and_cylinder() {
        let b = box_solid([0.0; 3].into(), [10.0, 20.0, 30.0].into()).unwrap();
        let mut planes = 0;
        for f in 0..b.face_count() {
            let s = face_selector(&b, Some(f), None, 0.01).unwrap();
            assert_eq!(s.kind, "flat", "{}", s.description);
            let n: Vec<f64> = s.selector["plane"]["normal"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            assert_eq!(n.iter().filter(|x| x.abs() == 1.0).count(), 1, "{n:?}");
            assert!([200.0, 300.0, 600.0].iter().any(|a| (s.area_mm2 - a).abs() < 1e-6), "{}", s.area_mm2);
            planes += 1;
        }
        assert_eq!(planes, 6);
        assert!(face_selector(&b, None, None, 0.01).is_err());

        let c = cylinder([0.0; 3].into(), [0.0, 0.0, 1.0].into(), 5.0, 12.0).unwrap();
        let round: Vec<FaceSelector> =
            (0..c.face_count()).filter_map(|f| face_selector(&c, Some(f), None, 0.01).ok()).filter(|s| s.kind == "round").collect();
        assert!(!round.is_empty());
        for s in &round {
            let r = s.selector["cylinder"]["radius_mm"].as_f64().unwrap();
            assert!((r - 5.0).abs() < 0.02, "{r}");
            let axis: Vec<f64> = s.selector["cylinder"]["axis"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            assert_eq!(axis, vec![0.0, 0.0, 1.0]);
            assert!(s.description.starts_with("round boss, diameter 10.0"), "{}", s.description);
        }
    }
}
