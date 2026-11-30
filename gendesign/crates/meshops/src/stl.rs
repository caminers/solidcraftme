//! Binary STL (little-endian, f32) writer and reader; ASCII STL reader.
use crate::{TriMesh, cross, sub};
use std::io::{Read, Write};

/// Write a binary STL. Coordinates are written as f32 in the mesh's units;
/// bit-identical f64 vertices map to bit-identical f32 vertices, so a welded
/// watertight mesh stays watertight after a read-back weld.
pub fn write_binary<W: Write>(mesh: &TriMesh, header: &str, out: &mut W) -> Result<(), String> {
    let count = u32::try_from(mesh.triangles.len()).map_err(|_| "STL_TOO_MANY_TRIANGLES")?;
    let mut buf = Vec::with_capacity(84 + 50 * mesh.triangles.len());
    let mut head = [b' '; 80];
    for (dst, src) in head.iter_mut().zip(header.bytes()) {
        *dst = src;
    }
    // A header starting with "solid" can confuse ASCII detection in readers.
    if head.starts_with(b"solid") {
        head[0] = b'_';
    }
    buf.extend_from_slice(&head);
    buf.extend_from_slice(&count.to_le_bytes());
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|v| mesh.positions[v as usize]);
        let n = cross(sub(b, a), sub(c, a));
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let n = if len > 0.0 {
            n.map(|x| x / len)
        } else {
            [0.0; 3]
        };
        for x in n.iter().chain(&a).chain(&b).chain(&c) {
            buf.extend_from_slice(&(*x as f32).to_le_bytes());
        }
        buf.extend_from_slice(&0u16.to_le_bytes());
    }
    out.write_all(&buf).map_err(|e| format!("STL_WRITE: {e}"))
}

pub fn write_binary_file(
    mesh: &TriMesh,
    header: &str,
    path: &std::path::Path,
) -> Result<(), String> {
    let mut f = std::fs::File::create(path).map_err(|e| format!("STL_CREATE: {e}"))?;
    write_binary(mesh, header, &mut f)
}

/// Read a binary STL into an unwelded mesh (three vertices per triangle);
/// call [`TriMesh::weld_exact`] before topology checks.
pub fn read_binary<R: Read>(input: &mut R) -> Result<TriMesh, String> {
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .map_err(|e| format!("STL_READ: {e}"))?;
    if bytes.len() < 84 {
        return Err("STL_TRUNCATED".into());
    }
    let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    if bytes.len() != 84 + 50 * count {
        return Err("STL_SIZE_MISMATCH".into());
    }
    let f = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let mut mesh = TriMesh::new();
    for t in 0..count {
        let base = 84 + 50 * t + 12;
        let mut ids = [0u32; 3];
        for (v, id) in ids.iter_mut().enumerate() {
            let o = base + 12 * v;
            *id = mesh.push_vertex([f(o) as f64, f(o + 4) as f64, f(o + 8) as f64])?;
        }
        mesh.push_triangle(ids, 0);
    }
    Ok(mesh)
}

pub fn read_binary_file(path: &std::path::Path) -> Result<TriMesh, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("STL_OPEN: {e}"))?;
    read_binary(&mut f)
}

/// Read an ASCII STL into an unwelded mesh (several `solid` blocks are
/// concatenated). Numbers keep their full precision as f64.
pub fn read_ascii(text: &str) -> Result<TriMesh, String> {
    let mut mesh = TriMesh::new();
    let mut tokens = text.split_ascii_whitespace();
    if !tokens
        .next()
        .is_some_and(|t| t.eq_ignore_ascii_case("solid"))
    {
        return Err("STL_ASCII_INVALID: no solid".into());
    }
    let mut pending: Vec<u32> = Vec::with_capacity(3);
    let mut in_facet = false;
    while let Some(tok) = tokens.next() {
        if tok.eq_ignore_ascii_case("facet") {
            if in_facet {
                return Err("STL_ASCII_INVALID: nested facet".into());
            }
            in_facet = true;
            pending.clear();
        } else if tok.eq_ignore_ascii_case("vertex") {
            if !in_facet || pending.len() == 3 {
                return Err("STL_ASCII_INVALID: stray vertex".into());
            }
            let mut p = [0.0; 3];
            for x in &mut p {
                *x = tokens
                    .next()
                    .and_then(|t| t.parse::<f64>().ok())
                    .filter(|v| v.is_finite())
                    .ok_or("STL_ASCII_INVALID: bad vertex")?;
            }
            pending.push(mesh.push_vertex(p)?);
        } else if tok.eq_ignore_ascii_case("endfacet") {
            let &[a, b, c] = pending.as_slice() else {
                return Err("STL_ASCII_INVALID: facet without 3 vertices".into());
            };
            mesh.push_triangle([a, b, c], 0);
            in_facet = false;
        }
    }
    if in_facet {
        return Err("STL_ASCII_TRUNCATED".into());
    }
    if mesh.triangles.is_empty() {
        return Err("STL_ASCII_EMPTY".into());
    }
    Ok(mesh)
}

/// Read binary or ASCII. A file is binary when its size matches its triangle
/// count (a binary header may start with \"solid\"), otherwise ASCII if it says
/// `solid`.
pub fn read_any(bytes: &[u8]) -> Result<TriMesh, String> {
    if bytes.len() >= 84 {
        let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        if count.checked_mul(50).and_then(|x| x.checked_add(84)) == Some(bytes.len()) {
            return read_binary(&mut &*bytes);
        }
    }
    let head = bytes.get(..bytes.len().min(512)).unwrap_or_default();
    let starts_solid = String::from_utf8_lossy(head)
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("solid");
    if !starts_solid {
        return read_binary(&mut &*bytes);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "STL_ASCII_INVALID: not UTF-8")?;
    read_ascii(text)
}

/// [`read_any`] on a file.
pub fn read_any_file(path: &std::path::Path) -> Result<TriMesh, String> {
    read_any(&std::fs::read(path).map_err(|e| format!("STL_OPEN: {e}"))?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{check, tests::cube};

    #[test]
    fn round_trip_cube() {
        let m = cube(1.5);
        let mut bytes = Vec::new();
        write_binary(&m, "solid test", &mut bytes).unwrap();
        assert_eq!(bytes.len(), 84 + 50 * 12);
        assert_eq!(bytes[0], b'_');
        let mut back = read_binary(&mut bytes.as_slice()).unwrap();
        assert_eq!(back.positions.len(), 36);
        back.weld_exact();
        let c = check(&back);
        assert!(c.watertight);
        assert!((c.volume - 1.5f64.powi(3)).abs() < 1e-6);
        assert!(read_binary(&mut &bytes[..90]).is_err());
    }

    #[test]
    fn ascii_and_autodetect() {
        let m = cube(1.5);
        let mut text = String::from("solid x\n");
        for t in &m.triangles {
            text.push_str(" facet normal 0 0 0\n  outer loop\n");
            for v in t {
                let p = m.positions[*v as usize];
                text.push_str(&format!("   vertex {:e} {} {}\n", p[0], p[1], p[2]));
            }
            text.push_str("  endloop\n endfacet\n");
        }
        text.push_str("endsolid x\n");
        let mut a = read_any(text.as_bytes()).unwrap();
        a.weld_exact();
        assert!(check(&a).watertight);
        assert_eq!(a.positions.len(), 8);

        // A binary file whose header starts with "solid" is still binary.
        let mut bytes = Vec::new();
        write_binary(&m, "x", &mut bytes).unwrap();
        bytes[..5].copy_from_slice(b"solid");
        assert_eq!(read_any(&bytes).unwrap().triangles.len(), 12);

        assert!(read_ascii("nonsense").is_err());
        assert!(read_ascii("solid x\nendsolid x").is_err());
        assert!(read_ascii("solid x facet normal 0 0 1 outer loop vertex 0 0 0").is_err());
        assert!(
            read_ascii(
                "solid x facet outer loop vertex 0 0 nan vertex 1 0 0 vertex 0 1 0 endloop endfacet"
            )
            .is_err()
        );
        assert!(read_any(b"short").is_err());
    }
}
