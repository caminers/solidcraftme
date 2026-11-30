//! Taubin (lambda|mu) smoothing with a locked-vertex mask.
use crate::TriMesh;

/// Default Taubin weights (pass band about 0.1).
pub const TAUBIN_LAMBDA: f64 = 0.5;
pub const TAUBIN_MU: f64 = -0.53;

/// Run `passes` of a lambda step then a mu step with the uniform Laplacian.
/// Topology never changes; vertices with `locked[v]` never move. Order
/// independent (Jacobi updates).
pub fn taubin(
    mesh: &mut TriMesh,
    passes: usize,
    lambda: f64,
    mu: f64,
    locked: Option<&[bool]>,
) -> Result<(), String> {
    let nv = mesh.positions.len();
    if let Some(l) = locked
        && l.len() != nv
    {
        return Err(format!("SMOOTH_MASK_LENGTH: {} != {nv}", l.len()));
    }
    let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(6 * mesh.triangles.len());
    for t in &mesh.triangles {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            pairs.push((a, b));
            pairs.push((b, a));
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    let mut start = vec![0usize; nv + 1];
    for &(a, _) in &pairs {
        start[a as usize + 1] += 1;
    }
    for i in 0..nv {
        start[i + 1] += start[i];
    }
    let mut next = mesh.positions.clone();
    for _ in 0..passes {
        for w in [lambda, mu] {
            for v in 0..nv {
                let nb = &pairs[start[v]..start[v + 1]];
                if nb.is_empty() || locked.is_some_and(|l| l[v]) {
                    next[v] = mesh.positions[v];
                    continue;
                }
                let mut sum = [0.0; 3];
                for &(_, u) in nb {
                    let p = mesh.positions[u as usize];
                    for a in 0..3 {
                        sum[a] += p[a];
                    }
                }
                let p = mesh.positions[v];
                let k = nb.len() as f64;
                next[v] = [0, 1, 2].map(|a| p[a] + w * (sum[a] / k - p[a]));
            }
            std::mem::swap(&mut mesh.positions, &mut next);
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::check;
    use crate::primitives::{box_mesh, uv_sphere};

    #[test]
    fn locked_vertices_stay_and_volume_holds() {
        let mut m = uv_sphere([0.0; 3], 10.0, 48, 24).unwrap();
        // Add high-frequency noise.
        for (i, p) in m.positions.iter_mut().enumerate() {
            let s = 1.0 + 0.02 * if i % 2 == 0 { 1.0 } else { -1.0 };
            *p = p.map(|x| x * s);
        }
        let before = m.clone();
        let locked: Vec<bool> = m.positions.iter().map(|p| p[2] > 8.0).collect();
        taubin(&mut m, 10, TAUBIN_LAMBDA, TAUBIN_MU, Some(&locked)).unwrap();
        for (v, &is_locked) in locked.iter().enumerate() {
            if is_locked {
                assert_eq!(m.positions[v], before.positions[v]);
            }
        }
        assert!(check(&m).watertight);
        let ratio = m.signed_volume() / before.signed_volume();
        assert!((ratio - 1.0).abs() < 0.03, "volume ratio {ratio}");
        // Noise on the free vertices, away from the locked boundary.
        let rough = |x: &TriMesh| -> f64 {
            x.positions
                .iter()
                .filter(|p| p[2] < 6.0)
                .map(|p| ((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 10.0).abs())
                .fold(0.0, f64::max)
        };
        assert!(rough(&m) < rough(&before));
        let mut c = box_mesh([0.0; 3], [1.0; 3]).unwrap();
        assert!(taubin(&mut c, 1, 0.5, -0.53, Some(&[true])).is_err());
    }
}
