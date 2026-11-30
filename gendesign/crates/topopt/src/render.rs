//! Small software renders of a part for the M5 gallery and orientation sweep:
//! orthographic, z-buffered, flat-shaded per triangle (so facets and any
//! stair-steps stay visible), 2x2 supersampled, with overhang triangles
//! (steeper than 45 degrees from vertical, off the bed) in orange. The PNG
//! writer is self-contained (fixed-Huffman deflate with run-length matches),
//! so no image dependency is needed. Output is deterministic.
use gendesign_meshops::TriMesh;
use std::path::Path;

/// A view: the direction from the part towards the eye (printer frame, +Z up).
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub name: &'static str,
    pub towards_eye: [f64; 3],
    pub title: &'static str,
}

pub const ISO_FRONT: View = View {
    name: "iso",
    towards_eye: [0.8, -1.0, 0.6],
    title: "as printed, from front-right above",
};
pub const BELOW: View = View {
    name: "below",
    towards_eye: [0.6, -0.8, -0.9],
    title: "from below (overhangs face you)",
};
pub const ISO_BACK: View = View {
    name: "iso_back",
    towards_eye: [-0.8, 1.0, 0.6],
    title: "as printed, from back-left above",
};

/// Overhang: unit n_z below -sin(45 deg), not on the bed (printability rule).
pub fn is_overhang(tri: &[[f64; 3]; 3]) -> bool {
    let n = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
    let len = dot(n, n).sqrt();
    if len <= 0.0 {
        return false;
    }
    let nz = n[2] / len;
    nz < -(45f64.to_radians().sin()) && !tri.iter().all(|p| p[2].abs() < 1e-3)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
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
fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Screen axes (right, up, towards eye) of a view with printer +Z up.
fn axes(view: &View) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let d = unit(view.towards_eye);
    let r = unit(cross([0.0, 0.0, 1.0], d));
    let u = cross(d, r);
    (r, u, d)
}

/// The screen-space box (right, up) of some meshes in a view, in mm, so
/// several parts can share one scale.
pub fn frame(meshes: &[&TriMesh], view: &View) -> Option<[f64; 4]> {
    let (r, u, _) = axes(view);
    let mut b = [f64::INFINITY, f64::INFINITY, -f64::INFINITY, -f64::INFINITY];
    for m in meshes {
        for p in &m.positions {
            let (x, y) = (dot(*p, r), dot(*p, u));
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    b[0].is_finite().then_some(b)
}

/// Render `mesh` (printer frame) in `view` to an RGB image `w` x `h`. The
/// frame, if given, is the screen box to fit (see [`frame`]); otherwise the
/// mesh is fitted alone.
pub fn render(
    mesh: &TriMesh,
    view: &View,
    w: usize,
    h: usize,
    frame_box: Option<[f64; 4]>,
) -> Vec<u8> {
    const SS: usize = 2;
    let (sw, sh) = (w * SS, h * SS);
    let (r, u, d) = axes(view);
    let fb = frame_box
        .or_else(|| frame(&[mesh], view))
        .unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let margin = 0.04;
    let span_x = (fb[2] - fb[0]).max(1e-9);
    let span_y = (fb[3] - fb[1]).max(1e-9);
    let scale =
        ((1.0 - 2.0 * margin) * sw as f64 / span_x).min((1.0 - 2.0 * margin) * sh as f64 / span_y);
    let cx = 0.5 * (fb[0] + fb[2]);
    let cy = 0.5 * (fb[1] + fb[3]);
    let to_px = |p: [f64; 3]| {
        (
            0.5 * sw as f64 + (dot(p, r) - cx) * scale,
            0.5 * sh as f64 - (dot(p, u) - cy) * scale,
            dot(p, d),
        )
    };
    let light = unit([
        d[0] + 0.6 * u[0] + 0.5 * r[0],
        d[1] + 0.6 * u[1] + 0.5 * r[1],
        d[2] + 0.6 * u[2] + 0.5 * r[2],
    ]);
    let mut depth = vec![f64::NEG_INFINITY; sw * sh];
    let mut rgb = vec![[1.0f64, 1.0, 1.0]; sw * sh];
    for tri in &mesh.triangles {
        let c = tri.map(|v| mesh.positions[v as usize]);
        let n = cross(sub(c[1], c[0]), sub(c[2], c[0]));
        let len = dot(n, n).sqrt();
        if len <= 0.0 {
            continue;
        }
        let n = [n[0] / len, n[1] / len, n[2] / len];
        if dot(n, d) <= 0.0 {
            continue;
        }
        let s = dot(n, light).clamp(0.0, 1.0);
        let col = if is_overhang(&c) {
            [0.45 + 0.5 * s, 0.25 + 0.35 * s, 0.05 + 0.1 * s]
        } else {
            [0.15 + 0.75 * s, 0.25 + 0.65 * s, 0.35 + 0.55 * s]
        };
        let p = c.map(to_px);
        let x0 = p
            .iter()
            .map(|q| q.0)
            .fold(f64::INFINITY, f64::min)
            .floor()
            .max(0.0) as usize;
        let y0 = p
            .iter()
            .map(|q| q.1)
            .fold(f64::INFINITY, f64::min)
            .floor()
            .max(0.0) as usize;
        let x1 = (p
            .iter()
            .map(|q| q.0)
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil() as isize)
            .min(sw as isize - 1);
        let y1 = (p
            .iter()
            .map(|q| q.1)
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil() as isize)
            .min(sh as isize - 1);
        if x1 < 0 || y1 < 0 {
            continue;
        }
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
        if area.abs() < 1e-12 {
            continue;
        }
        for y in y0..=y1 as usize {
            let py = y as f64 + 0.5;
            for x in x0..=x1 as usize {
                let px = x as f64 + 0.5;
                let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[2].0 - px) * (p[1].1 - py)) / area;
                let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[0].0 - px) * (p[2].1 - py)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                    continue;
                }
                let z = w0 * p[0].2 + w1 * p[1].2 + w2 * p[2].2;
                let i = y * sw + x;
                if z > depth[i] {
                    depth[i] = z;
                    rgb[i] = col;
                }
            }
        }
    }
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0; 3];
            for dy in 0..SS {
                for dx in 0..SS {
                    let c = rgb[(y * SS + dy) * sw + x * SS + dx];
                    for k in 0..3 {
                        acc[k] += c[k];
                    }
                }
            }
            for k in 0..3 {
                out[(y * w + x) * 3 + k] = (255.0 * acc[k] / (SS * SS) as f64)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Render and write a PNG.
pub fn render_png(
    mesh: &TriMesh,
    view: &View,
    w: usize,
    h: usize,
    frame_box: Option<[f64; 4]>,
    path: &Path,
) -> Result<(), String> {
    let rgb = render(mesh, view, w, h, frame_box);
    std::fs::write(path, encode_png(w, h, &rgb))
        .map_err(|e| format!("RENDER_WRITE {}: {e}", path.display()))
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, t) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *t = c;
    }
    let mut c = 0xFFFF_FFFFu32;
    for &b in bytes {
        c = table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in bytes.chunks(5552) {
        for &x in chunk {
            a += u32::from(x);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    /// `len` bits of `v`, least significant first (deflate data order).
    fn put(&mut self, v: u32, len: u32) {
        self.acc |= u64::from(v) << self.n;
        self.n += len;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    /// A Huffman code, most significant bit first.
    fn code(&mut self, code: u32, len: u32) {
        let mut r = 0;
        for i in 0..len {
            r |= ((code >> i) & 1) << (len - 1 - i);
        }
        self.put(r, len);
    }
    fn literal(&mut self, v: u32) {
        match v {
            0..=143 => self.code(0x30 + v, 8),
            144..=255 => self.code(0x190 + v - 144, 9),
            256..=279 => self.code(v - 256, 7),
            _ => self.code(0xC0 + v - 280, 8),
        }
    }
    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

const LBASE: [u32; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

/// zlib stream: one fixed-Huffman block, literals plus distance-1 runs.
pub fn zlib(data: &[u8]) -> Vec<u8> {
    let mut b = Bits {
        out: vec![0x78, 0x01],
        acc: 0,
        n: 0,
    };
    b.put(1, 1); // final block
    b.put(1, 2); // fixed Huffman
    let mut i = 0;
    while i < data.len() {
        let mut run = 0;
        if i > 0 {
            while run < 258 && i + run < data.len() && data[i + run] == data[i - 1] {
                run += 1;
            }
        }
        if run >= 3 {
            let len = run as u32;
            let k = LBASE.iter().rposition(|&l| l <= len).unwrap_or(0);
            b.literal(257 + k as u32);
            if LEXTRA[k] > 0 {
                b.put(len - LBASE[k], LEXTRA[k]);
            }
            b.code(0, 5); // distance 1
            i += run;
        } else {
            b.literal(u32::from(data[i]));
            i += 1;
        }
    }
    b.literal(256);
    let mut out = b.finish();
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// An 8-bit RGB PNG, each row Sub-filtered.
pub fn encode_png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(h * (1 + 3 * w));
    for y in 0..h {
        raw.push(1u8);
        let row = &rgb[y * 3 * w..(y + 1) * 3 * w];
        for (i, &v) in row.iter().enumerate() {
            raw.push(if i >= 3 {
                v.wrapping_sub(row[i - 3])
            } else {
                v
            });
        }
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        png.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(body);
        png.extend_from_slice(&c);
        png.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &zlib(&raw));
    chunk(b"IEND", &[]);
    png
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    /// Inflate a fixed-Huffman stream with literals and distance-1 runs only
    /// (what `zlib` emits), to check the encoder round-trips.
    fn inflate_fixed(z: &[u8]) -> Vec<u8> {
        let d = &z[2..z.len() - 4];
        let mut pos = 0usize;
        let mut bit = |n: u32| {
            let mut v = 0u32;
            for i in 0..n {
                let b = (d[pos / 8] >> (pos % 8)) & 1;
                v |= u32::from(b) << i;
                pos += 1;
            }
            v
        };
        assert_eq!(bit(3), 0b011);
        let mut out: Vec<u8> = Vec::new();
        loop {
            // Read the Huffman code MSB-first.
            let mut code = 0u32;
            let mut len = 0;
            let sym = loop {
                code = (code << 1) | bit(1);
                len += 1;
                match len {
                    7 if code <= 0x17 => break code + 256,
                    8 if (0x30..=0xBF).contains(&code) => break code - 0x30,
                    8 if (0xC0..=0xC7).contains(&code) => break code - 0xC0 + 280,
                    9 if (0x190..=0x1FF).contains(&code) => break code - 0x190 + 144,
                    _ => assert!(len < 9),
                }
            };
            match sym {
                0..=255 => out.push(sym as u8),
                256 => break,
                _ => {
                    let k = (sym - 257) as usize;
                    let len = LBASE[k] + bit(LEXTRA[k]);
                    let mut dcode = 0;
                    for _ in 0..5 {
                        dcode = (dcode << 1) | bit(1);
                    }
                    assert_eq!(dcode, 0);
                    for _ in 0..len {
                        out.push(*out.last().unwrap_or(&0));
                    }
                }
            }
        }
        assert_eq!(
            u32::from_be_bytes(z[z.len() - 4..].try_into().unwrap_or_default()),
            adler32(&out)
        );
        out
    }

    #[test]
    fn zlib_round_trips() {
        let mut data: Vec<u8> = (0..2000u32).map(|i| (i * 7 % 251) as u8).collect();
        data.extend(std::iter::repeat_n(0u8, 1000));
        data.extend(std::iter::repeat_n(200u8, 259));
        data.extend([5, 5, 5, 9, 9, 255, 255, 255, 255, 144, 143]);
        assert_eq!(inflate_fixed(&zlib(&data)), data);
        assert!(zlib(&vec![0u8; 100_000]).len() < 2_000);
    }

    #[test]
    fn render_marks_overhangs() {
        // A unit cube lifted off the bed: its bottom is an overhang.
        let mut m = gendesign_meshops::primitives::box_mesh([0.0, 0.0, 5.0], [10.0, 10.0, 15.0])
            .unwrap_or_default();
        let img = render(&m, &BELOW, 64, 48, None);
        let orange = img
            .chunks(3)
            .filter(|p| i32::from(p[0]) > i32::from(p[2]) + 60 && p[0] > 100)
            .count();
        assert!(orange > 200, "{orange}");
        // On the bed, the bottom is bed contact, not overhang.
        m.translate([0.0, 0.0, -5.0]);
        let img = render(&m, &BELOW, 64, 48, None);
        assert_eq!(
            img.chunks(3)
                .filter(|p| i32::from(p[0]) > i32::from(p[2]) + 60 && p[0] > 100)
                .count(),
            0
        );
        let png = encode_png(64, 48, &img);
        assert_eq!(&png[1..4], b"PNG");
    }
}
