//! CPU geometric multigrid preconditioned CG (Stage 3 M1b).
//!
//! **Hierarchy.** Level 0 is the voxel grid, applied matrix-free as
//! `s_e * KE0`. Each coarser level halves the cell count along every axis that
//! still has at least two cells (odd counts round up; the missing fine
//! children are empty). Coarsening stops at `coarse_max_dofs`.
//!
//! **Element-Galerkin coarse operators.** Coarse element E gets
//! `sum_i Z_c P_i^T Z_i K_i Z_i P_i Z_c` over its (up to eight) children i:
//! `P_i` is trilinear interpolation restricted to child i, `Z` zeroes fixed
//! DOFs and `K_i` is the child's element matrix (`s_i KE0` on level 1, where
//! the products `P_i^T KE0 P_i` are precomputed). This is exactly the global
//! Galerkin product `P~^T A P~` with `P~ = Z_f P Z_c`, so thin stiff members
//! are not smeared the way rediscretized averaged densities are. The element
//! matrices are built and kept in FP64 (packed upper triangle) whatever the
//! V-cycle precision: rounding them to FP32 breaks their rigid-body null
//! spaces, and a weakly held part (an island on a thin link) then makes the
//! coarsest operator indefinite. Only the smoothing operators are cast to `T`.
//!
//! **Fixed DOFs on coarse levels** come from the `fixed_dofs` passed to
//! `setup`: a coarse DOF is fixed only when every fine DOF it interpolates
//! onto is fixed (fixed everywhere; its column of `P~` is zero). Supports
//! and pinned void nodes therefore enter coarse levels through `Z` in the
//! Galerkin products, and coarse nodes next to a support or a void boundary
//! stay free, so rigid motions of the material next to them stay
//! representable. (Fixing a coarse DOF whenever its coincident fine DOF is
//! fixed, the injection rule, cost up to 8x more iterations on the camera
//! bracket, 123 vs 16 per cold solve at beta 1, because its access tunnels
//! are frozen void.) Every level treats fixed rows and columns as zero, so
//! the coarse operators stay SPD on the free DOFs. `frozen_void` cells keep
//! the Emin scale they are given; their nodes that touch no active cell are
//! already fixed by the problem builder.
//!
//! **Cycle.** A V-cycle with Chebyshev smoothing on 3x3 block Jacobi
//! (degree `degree` before and after) and a banded FP64 Cholesky on the
//! coarsest level. The Chebyshev upper bound of level 0 is the element bound
//! `lambda_max(blockdiag(KE0)^-1 KE0)`, which holds for any element scales
//! and fixed DOFs; coarser levels use warm-started power iterations at
//! `update`. The V-cycle runs in `T` (FP32 by default); the outer flexible
//! CG, its operator, vectors and the convergence test (on the FP64 true
//! residual) are FP64. A solve that cannot use the V-cycle (it stays
//! indefinite, or the last `update` could not build it) falls back to the
//! M1 block-Jacobi PCG and is counted.
//!
//! Every kernel is a per-cell or per-node gather or a fixed-chunk
//! reduction, so results are bit-identical for any thread count.
#![allow(clippy::needless_range_loop)] // dense 24x24 kernels read clearer with indices

use crate::banded::BandCholesky;
use crate::grid::{CORNERS, StructuredGrid, local_corner};
use crate::ke::Ke0;
use crate::operator::{HexOperator, invert3};
use crate::par;
use crate::solver::{FUSED_CHUNK, SolveStats, SolverBackend, jacobi_pcg, update_xr};
use rayon::prelude::*;
use serde::Serialize;
use std::ops::{Add, AddAssign, Mul, Sub, SubAssign};
use std::sync::Mutex;

/// Floating-point type of the V-cycle.
pub trait Real:
    Copy
    + Send
    + Sync
    + Default
    + PartialOrd
    + std::fmt::Debug
    + 'static
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + AddAssign
    + SubAssign
{
    const ZERO: Self;
    const LABEL: &'static str;
    fn from_f64(v: f64) -> Self;
    fn to_f64(self) -> f64;
}

impl Real for f32 {
    const ZERO: f32 = 0.0;
    const LABEL: &'static str = "fp32";
    #[inline]
    fn from_f64(v: f64) -> f32 {
        v as f32
    }
    #[inline]
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
}

impl Real for f64 {
    const ZERO: f64 = 0.0;
    const LABEL: &'static str = "fp64";
    #[inline]
    fn from_f64(v: f64) -> f64 {
        v
    }
    #[inline]
    fn to_f64(self) -> f64 {
        self
    }
}

/// How coarse levels (1 and up) store their smoothing operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CoarseStorage {
    /// Matrix-free over one 24x24 matrix per coarse element.
    Element,
    /// Assembled 27-point stencil of 3x3 blocks per node.
    Assembled,
}

#[derive(Clone, Debug, Serialize)]
pub struct GmgConfig {
    /// Chebyshev degree of each pre- and post-smoothing sweep on level 0.
    pub degree: usize,
    /// The same on coarser levels (cheap: each level has 1/8 of the nodes).
    pub coarse_degree: usize,
    /// Chebyshev interval is [lambda_max / smoothing_range, lambda_max].
    pub smoothing_range: f64,
    /// Coarse levels: lambda_max = safety * power-iteration estimate (level 0
    /// uses the element bound).
    pub safety: f64,
    /// Power iterations at the first `update` (from a fixed start vector).
    pub power_iterations_first: usize,
    /// Power iterations at later updates (warm-started from the last vector).
    pub power_iterations: usize,
    /// Stop coarsening once a level has at most this many DOFs.
    pub coarse_max_dofs: usize,
    pub storage: CoarseStorage,
}

/// Defaults chosen by measurement (outputs/stage3-m1b-20261029/README.md):
/// fine degree 2 beat 1 and 3 on robustness per unit time, coarse degree 4
/// cut iterations at little cost, and assembled stencils made solves
/// 1.3-1.8x faster than per-element matrices. Two warm power iterations
/// underestimate coarse lambda_max by up to about 25% after beta steps
/// (measured in the M1b review), so the coarse safety factor is 1.3; a
/// solve that still finds the V-cycle indefinite re-estimates and restarts,
/// which costs a few PCG iterations.
impl Default for GmgConfig {
    fn default() -> Self {
        Self {
            degree: 2,
            coarse_degree: 4,
            smoothing_range: 15.0,
            safety: 1.3,
            power_iterations_first: 12,
            power_iterations: 2,
            coarse_max_dofs: 5000,
            storage: CoarseStorage::Assembled,
        }
    }
}

/// Nodes per parallel work item.
const NODE_CHUNK: usize = 512;
/// Cells per parallel work item of the fine element pass.
const CELL_CHUNK: usize = 256;
/// Entries of one 24x24 element matrix.
const EM: usize = 576;
/// Entries of its packed upper triangle.
const SYM: usize = 300;
/// Entries of one 27-point stencil of 3x3 blocks.
const ST: usize = 243;
const MAX_LEVELS: usize = 12;
/// Level-0 Chebyshev bound = element bound times this (FP32 rounding of
/// the operator and the block inverses).
const FINE_BOUND_MARGIN: f64 = 1.01;
/// A coarse bound falls by at most this factor per update (a collapsed
/// warm power estimate cannot pull it far below the last one).
const BOUND_DECAY: f64 = 0.9;

const fn sym_tables() -> ([u16; EM], [u16; SYM]) {
    let mut full = [0u16; EM];
    let mut upper = [0u16; SYM];
    let mut k = 0;
    let mut r = 0;
    while r < 24 {
        let mut c = r;
        while c < 24 {
            full[24 * r + c] = k as u16;
            full[24 * c + r] = k as u16;
            upper[k] = (24 * r + c) as u16;
            k += 1;
            c += 1;
        }
        r += 1;
    }
    (full, upper)
}
const SYM_TABLES: ([u16; EM], [u16; SYM]) = sym_tables();
/// Full row-major index -> packed index.
const FULL_TO_SYM: [u16; EM] = SYM_TABLES.0;
/// Packed index -> full row-major index (upper triangle).
const SYM_TO_FULL: [u16; SYM] = SYM_TABLES.1;

#[inline]
fn unpack(p: &[f64]) -> [f64; EM] {
    let mut k = [0.0; EM];
    for i in 0..EM {
        k[i] = p[FULL_TO_SYM[i] as usize];
    }
    k
}

#[derive(Clone, Debug, Serialize)]
pub struct GmgInfo {
    pub precision: &'static str,
    /// Cell dims per level, fine first.
    pub levels: Vec<[usize; 3]>,
    pub coarse_dofs: usize,
    pub coarse_bandwidth: usize,
    /// `tau` of the last coarsest factorization of `A + tau diag(A)`
    /// (0: the coarsest operator factored as is).
    pub coarse_shift: f64,
    /// Updates whose coarsest factorization needed a shift.
    pub shifted_factorizations: usize,
    /// Chebyshev upper bounds per smoothed level (last update or recovery);
    /// level 0 is the element bound.
    pub lambda_max: Vec<f64>,
    /// Solves that found the V-cycle indefinite (r.z <= 0) and re-estimated
    /// the coarse Chebyshev bounds with a larger factor (reset at the next
    /// update).
    pub recoveries: usize,
    /// Solves done by block-Jacobi PCG because the V-cycle stayed
    /// indefinite or non-finite, or the last update could not build it.
    pub jacobi_fallback_solves: usize,
    /// Updates that could not build the hierarchy (their solves fell back).
    pub failed_updates: usize,
    /// Why the last fallback happened.
    pub last_fallback_reason: Option<String>,
    pub config: GmgConfig,
}

struct Level<T> {
    grid: StructuredGrid,
    offs: [usize; 8],
    /// Axes halved from the finer level (unused on level 0).
    coarsen: [bool; 3],
    /// Child interpolation nonzeros (fine corner, coarse corner, weight) per
    /// child sub-position `a + 2b + 4c` (empty if that child cannot exist).
    pnz: Vec<Vec<(usize, usize, f64)>>,
    fixed: Vec<bool>,
    node_fixed: Vec<bool>,
    /// FP64 element matrices (levels >= 1), packed upper triangle per cell.
    elem: Vec<f64>,
    /// `T` copy, row-major 24x24 per cell (smoothed levels, `Element` only).
    elem_t: Vec<T>,
    /// Assembled stencil (smoothed levels >= 1, `Assembled` only).
    stencil: Vec<T>,
    dinv: Vec<[T; 9]>,
}

/// Per-level vectors and the smoother's eigenvalue state. It sits behind the
/// backend's mutex because `solve` (which takes `&self`) may re-estimate.
struct Work<T> {
    /// Chebyshev upper bound in use (levels below the coarsest).
    lambda_max: f64,
    /// `safety * estimate` (after the decay limit), before `boost`.
    lambda_base: f64,
    /// Recovery factor on `lambda_base`; reset to 1 at every update.
    boost: f64,
    /// Power-iteration vector, warm start for the next estimate.
    eig: Vec<T>,
    b: Vec<T>,
    x: Vec<T>,
    r: Vec<T>,
    d: Vec<T>,
    s64: Vec<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Set,
    Sub,
}

struct Hierarchy<T> {
    cfg: GmgConfig,
    levels: Vec<Level<T>>,
    /// KE0 transposed (column j contiguous), in `T` and FP64.
    ket: Box<[[T; 24]; 24]>,
    ket64: Box<[[f64; 24]; 24]>,
    ke64: Box<[f64; EM]>,
    scale: Vec<T>,
    /// Fine cells whose eight nodes are all fixed (never read by a free node).
    dead: Vec<bool>,
    /// Level-0 Chebyshev upper bound (element bound with margin).
    fine_bound: f64,
    /// `P_i^T KE0 P_i` per child sub-position for level 1.
    g1: Vec<[f64; EM]>,
    /// Level-1 elements with no fixed DOF on any child or on themselves.
    plain1: Vec<bool>,
    band: BandCholesky,
    /// Coarsest-level node -> band node.
    order: Vec<usize>,
    updates: usize,
    shifted: usize,
}

#[inline]
fn for_incident<F: FnMut(usize, usize, usize)>(g: &StructuredGrid, n: usize, mut f: F) {
    let [i, j, k] = g.node_ijk(n);
    for dz in 0..2 {
        if k < dz || k - dz >= g.nz {
            continue;
        }
        for dy in 0..2 {
            if j < dy || j - dy >= g.ny {
                continue;
            }
            for dx in 0..2 {
                if i < dx || i - dx >= g.nx {
                    continue;
                }
                let (ex, ey, ez) = (i - dx, j - dy, k - dz);
                f(
                    g.cell(ex, ey, ez),
                    local_corner(dx, dy, dz),
                    g.node(ex, ey, ez),
                );
            }
        }
    }
}

/// Per-node kernel: `y = f(n)` (Set) or `y -= f(n)` (Sub); fixed DOFs of `y`
/// are zero (Set) or left alone (Sub).
fn node_kernel<T: Real, F: Fn(usize) -> [T; 3] + Sync>(
    y: &mut [T],
    fixed: &[bool],
    node_fixed: &[bool],
    mode: Mode,
    f: F,
) {
    y.par_chunks_mut(3 * NODE_CHUNK)
        .enumerate()
        .for_each(|(c, yc)| {
            for (l, yn) in yc.chunks_mut(3).enumerate() {
                let n = c * NODE_CHUNK + l;
                if node_fixed[n] {
                    if mode == Mode::Set {
                        yn.fill(T::ZERO);
                    }
                    continue;
                }
                let acc = f(n);
                for d in 0..3 {
                    if fixed[3 * n + d] {
                        if mode == Mode::Set {
                            yn[d] = T::ZERO;
                        }
                    } else if mode == Mode::Set {
                        yn[d] = acc[d];
                    } else {
                        yn[d] -= acc[d];
                    }
                }
            }
        });
}

/// Fine operator `y = A x` (Set) or `y -= A x` (Sub), `A = sum_e s_e KE0`,
/// zero on fixed rows; `x` must be zero on fixed DOFs. Pass 1 forms each
/// live cell's `s_e KE0 x_e` into `ye` (column-wise, so it vectorizes
/// without reordering any sum); pass 2 sums the incident cells of each node
/// in fixed order.
#[allow(clippy::too_many_arguments)]
fn fine_apply<T: Real>(
    g: &StructuredGrid,
    ket: &[[T; 24]; 24],
    scale: &[T],
    dead: &[bool],
    fixed: &[bool],
    node_fixed: &[bool],
    x: &[T],
    ye: &mut [[T; 24]],
    y: &mut [T],
    mode: Mode,
) {
    let offs = g.corner_offsets();
    ye.par_chunks_mut(CELL_CHUNK)
        .enumerate()
        .for_each(|(c, yc)| {
            for (l, out) in yc.iter_mut().enumerate() {
                let e = c * CELL_CHUNK + l;
                if dead[e] {
                    continue;
                }
                let [i, j, k] = g.cell_ijk(e);
                let base = g.node(i, j, k);
                let mut ue = [T::ZERO; 24];
                for b in 0..8 {
                    let m = 3 * (base + offs[b]);
                    ue[3 * b] = x[m];
                    ue[3 * b + 1] = x[m + 1];
                    ue[3 * b + 2] = x[m + 2];
                }
                let mut acc = [T::ZERO; 24];
                for jj in 0..24 {
                    let u = ue[jj];
                    let col = &ket[jj];
                    for r in 0..24 {
                        acc[r] += col[r] * u;
                    }
                }
                let s = scale[e];
                for r in 0..24 {
                    out[r] = s * acc[r];
                }
            }
        });
    let ye = &*ye;
    node_kernel(y, fixed, node_fixed, mode, |n| {
        let mut acc = [T::ZERO; 3];
        for_incident(g, n, |e, loc, _| {
            let v = &ye[e];
            acc[0] += v[3 * loc];
            acc[1] += v[3 * loc + 1];
            acc[2] += v[3 * loc + 2];
        });
        acc
    });
}

/// Fine nodes (index, weight) that coarse node index `c` interpolates onto
/// along one axis with `nf` fine nodes.
#[inline]
fn axis_support(c: usize, coarsen: bool, nf: usize) -> ([(usize, f64); 3], usize) {
    let mut out = [(0, 0.0); 3];
    if !coarsen {
        out[0] = (c, 1.0);
        return (out, 1);
    }
    let mut k = 0;
    for (f, w) in [
        (2 * c as isize - 1, 0.5),
        (2 * c as isize, 1.0),
        (2 * c as isize + 1, 0.5),
    ] {
        if f >= 0 && (f as usize) < nf {
            out[k] = (f as usize, w);
            k += 1;
        }
    }
    (out, k)
}

/// Coarse nodes (index, weight) interpolating onto fine node index `f`.
#[inline]
fn axis_parents(f: usize, coarsen: bool) -> ([(usize, f64); 2], usize) {
    if !coarsen {
        ([(f, 1.0), (0, 0.0)], 1)
    } else if f.is_multiple_of(2) {
        ([(f / 2, 1.0), (0, 0.0)], 1)
    } else {
        ([((f - 1) / 2, 0.5), (f.div_ceil(2), 0.5)], 2)
    }
}

fn child_interpolation(coarsen: [bool; 3]) -> Vec<Vec<(usize, usize, f64)>> {
    (0..8)
        .map(|sub| {
            let s = [sub & 1, (sub >> 1) & 1, (sub >> 2) & 1];
            if (0..3).any(|a| s[a] == 1 && !coarsen[a]) {
                return Vec::new();
            }
            let mut v = Vec::new();
            for f in 0..8 {
                let pos = [0, 1, 2].map(|a| {
                    if coarsen[a] {
                        (s[a] + CORNERS[f][a]) as f64 * 0.5
                    } else {
                        CORNERS[f][a] as f64
                    }
                });
                for c in 0..8 {
                    let w: f64 = (0..3)
                        .map(|a| {
                            if CORNERS[c][a] == 0 {
                                1.0 - pos[a]
                            } else {
                                pos[a]
                            }
                        })
                        .product();
                    if w != 0.0 {
                        v.push((f, c, w));
                    }
                }
            }
            v
        })
        .collect()
}

/// `acc += scale * P^T K P` with P given by its nonzeros.
fn triple_add(acc: &mut [f64; EM], k: &[f64; EM], pnz: &[(usize, usize, f64)], scale: f64) {
    let mut t = [0.0f64; EM];
    for r in 0..24 {
        let kr = &k[24 * r..24 * r + 24];
        let tr = &mut t[24 * r..24 * r + 24];
        for &(f, c, w) in pnz {
            for d in 0..3 {
                tr[3 * c + d] += w * kr[3 * f + d];
            }
        }
    }
    for &(f, c, w) in pnz {
        let ws = w * scale;
        for d in 0..3 {
            let src = &t[24 * (3 * f + d)..24 * (3 * f + d) + 24];
            let dst = &mut acc[24 * (3 * c + d)..24 * (3 * c + d) + 24];
            for j in 0..24 {
                dst[j] += ws * src[j];
            }
        }
    }
}

fn level_grid(dims: [usize; 3]) -> StructuredGrid {
    StructuredGrid {
        nx: dims[0],
        ny: dims[1],
        nz: dims[2],
        h_mm: 1.0,
        origin_mm: [0.0; 3],
    }
}

fn new_level<T: Real>(
    grid: StructuredGrid,
    coarsen: [bool; 3],
    fixed: Vec<bool>,
    with_elem: bool,
) -> Level<T> {
    let node_fixed = fixed.chunks(3).map(|f| f.iter().all(|v| *v)).collect();
    let nodes = grid.nodes();
    let cells = grid.cells();
    Level {
        offs: grid.corner_offsets(),
        pnz: child_interpolation(coarsen),
        coarsen,
        node_fixed,
        elem: if with_elem {
            vec![0.0; cells * SYM]
        } else {
            Vec::new()
        },
        elem_t: Vec::new(),
        stencil: Vec::new(),
        dinv: vec![[T::ZERO; 9]; nodes],
        fixed,
        grid,
    }
}

/// Fixed mask of the coarse level: a coarse DOF is fixed only when every
/// fine DOF it interpolates onto is fixed (its column of `P~` is zero).
fn coarse_fixed(
    fg: &StructuredGrid,
    ffixed: &[bool],
    cg: &StructuredGrid,
    coarsen: [bool; 3],
) -> Vec<bool> {
    let fnodes = [fg.nx + 1, fg.ny + 1, fg.nz + 1];
    (0..cg.dofs())
        .into_par_iter()
        .map(|dof| {
            let (n, d) = (dof / 3, dof % 3);
            let c = cg.node_ijk(n);
            let (lx, nx) = axis_support(c[0], coarsen[0], fnodes[0]);
            let (ly, ny) = axis_support(c[1], coarsen[1], fnodes[1]);
            let (lz, nz) = axis_support(c[2], coarsen[2], fnodes[2]);
            for &(fk, _) in &lz[..nz] {
                for &(fj, _) in &ly[..ny] {
                    for &(fi, _) in &lx[..nx] {
                        if !ffixed[3 * fg.node(fi, fj, fk) + d] {
                            return false;
                        }
                    }
                }
            }
            true
        })
        .collect()
}

fn dot_t<T: Real>(a: &[T], b: &[T]) -> f64 {
    let partials: Vec<f64> = a
        .par_chunks(par::CHUNK)
        .zip(b.par_chunks(par::CHUNK))
        .map(|(x, y)| {
            x.iter()
                .zip(y)
                .map(|(p, q)| p.to_f64() * q.to_f64())
                .sum::<f64>()
        })
        .collect();
    partials.iter().sum()
}

#[inline]
fn block_mul<T: Real>(m: &[T; 9], r: &[T]) -> [T; 3] {
    [
        m[0] * r[0] + m[1] * r[1] + m[2] * r[2],
        m[3] * r[0] + m[4] * r[1] + m[5] * r[2],
        m[6] * r[0] + m[7] * r[1] + m[8] * r[2],
    ]
}

/// Largest eigenvalue of a symmetric 24x24 matrix (cyclic Jacobi).
fn sym_max_eigenvalue(mut a: [[f64; 24]; 24]) -> f64 {
    for _ in 0..100 {
        let mut off = 0.0;
        let mut diag = 0.0;
        for p in 0..24 {
            diag += a[p][p] * a[p][p];
            for q in p + 1..24 {
                off += a[p][q] * a[p][q];
            }
        }
        if off <= 1e-30 * diag {
            break;
        }
        for p in 0..24 {
            for q in p + 1..24 {
                if a[p][q] == 0.0 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..24 {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..24 {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
            }
        }
    }
    (0..24).map(|p| a[p][p]).fold(f64::NEG_INFINITY, f64::max)
}

/// `lambda_max(blockdiag(K)^-1 K)` for an element matrix K with 3x3 node
/// blocks. Since `A = sum_e s_e Z K Z` and its block diagonal is
/// `sum_e s_e Z blockdiag(K) Z`, this bounds `lambda_max(D^-1 A)` of the
/// fine level for any element scales and fixed DOFs.
fn element_bound(k: &[[f64; 24]; 24]) -> Result<f64, String> {
    // L^-1 per node block, from the Cholesky factor of the diagonal block.
    let mut linv = [[[0.0f64; 3]; 3]; 8];
    for c in 0..8 {
        let a = |r: usize, q: usize| k[3 * c + r][3 * c + q];
        let l00 = a(0, 0).sqrt();
        let l10 = a(1, 0) / l00;
        let l20 = a(2, 0) / l00;
        let l11 = (a(1, 1) - l10 * l10).sqrt();
        let l21 = (a(2, 1) - l20 * l10) / l11;
        let l22 = (a(2, 2) - l20 * l20 - l21 * l21).sqrt();
        if !(l00 > 0.0 && l11 > 0.0 && l22 > 0.0) {
            return Err("GMG_ELEMENT_BLOCK_NOT_SPD".into());
        }
        let m = &mut linv[c];
        m[0][0] = 1.0 / l00;
        m[1][1] = 1.0 / l11;
        m[2][2] = 1.0 / l22;
        m[1][0] = -l10 * m[0][0] / l11;
        m[2][1] = -l21 * m[1][1] / l22;
        m[2][0] = -(l20 * m[0][0] + l21 * m[1][0]) / l22;
    }
    let mut m = [[0.0f64; 24]; 24];
    for a in 0..24 {
        for b in 0..24 {
            let (ca, ra) = (a / 3, a % 3);
            let (cb, rb) = (b / 3, b % 3);
            let mut s = 0.0;
            for i in 0..3 {
                for j in 0..3 {
                    s += linv[ca][ra][i] * k[3 * ca + i][3 * cb + j] * linv[cb][rb][j];
                }
            }
            m[a][b] = s;
        }
    }
    for a in 0..24 {
        for b in a + 1..24 {
            let s = 0.5 * (m[a][b] + m[b][a]);
            m[a][b] = s;
            m[b][a] = s;
        }
    }
    let lam = sym_max_eigenvalue(m);
    if !(lam.is_finite() && lam > 0.0) {
        return Err(format!("GMG_ELEMENT_BOUND_FAILED: {lam}"));
    }
    Ok(lam)
}

impl<T: Real> Hierarchy<T> {
    fn new(
        grid: &StructuredGrid,
        fixed: &[bool],
        ke0: &Ke0,
        cfg: GmgConfig,
    ) -> Result<Self, String> {
        let mut levels: Vec<Level<T>> = vec![new_level(
            level_grid(grid.dims()),
            [false; 3],
            fixed.to_vec(),
            false,
        )];
        while levels.len() < MAX_LEVELS {
            let Some(f) = levels.last() else { break };
            if f.grid.dofs() <= cfg.coarse_max_dofs {
                break;
            }
            let fd = f.grid.dims();
            let coarsen = fd.map(|n| n >= 2);
            if !coarsen.iter().any(|c| *c) {
                break;
            }
            let cd = [0, 1, 2].map(|a| if coarsen[a] { fd[a].div_ceil(2) } else { fd[a] });
            let cg = level_grid(cd);
            let cf = coarse_fixed(&f.grid, &f.fixed, &cg, coarsen);
            levels.push(new_level(cg, coarsen, cf, true));
        }
        let nl = levels.len();
        for (l, lv) in levels.iter_mut().enumerate() {
            if l + 1 < nl && l >= 1 {
                match cfg.storage {
                    CoarseStorage::Assembled => {
                        lv.stencil = vec![T::ZERO; lv.grid.nodes() * ST];
                    }
                    CoarseStorage::Element => {
                        lv.elem_t = vec![T::ZERO; lv.grid.cells() * EM];
                    }
                }
            }
        }
        let mut ke64 = Box::new([0.0f64; EM]);
        let mut ket = Box::new([[T::ZERO; 24]; 24]);
        let mut ket64 = Box::new([[0.0f64; 24]; 24]);
        for r in 0..24 {
            for c in 0..24 {
                ke64[24 * r + c] = ke0.k[r][c];
                ket[c][r] = T::from_f64(ke0.k[r][c]);
                ket64[c][r] = ke0.k[r][c];
            }
        }
        let fine_bound = FINE_BOUND_MARGIN * element_bound(&ke0.k)?;
        let f0 = &levels[0];
        let dead: Vec<bool> = (0..grid.cells())
            .into_par_iter()
            .map(|e| f0.grid.cell_nodes(e).iter().all(|&n| f0.node_fixed[n]))
            .collect();
        let mut g1 = Vec::new();
        let mut plain1 = Vec::new();
        if nl > 1 {
            let c = &levels[1];
            for sub in 0..8 {
                let mut acc = [0.0; EM];
                triple_add(&mut acc, &ke64, &c.pnz[sub], 1.0);
                g1.push(acc);
            }
            let f = &levels[0];
            plain1 = (0..c.grid.cells())
                .into_par_iter()
                .map(|ec| {
                    let cn = c.grid.cell_nodes(ec);
                    if cn.iter().any(|&n| (0..3).any(|d| c.fixed[3 * n + d])) {
                        return false;
                    }
                    let ci = c.grid.cell_ijk(ec);
                    for sub in 0..8 {
                        let Some(ef) = child_cell(&f.grid, ci, c.coarsen, sub) else {
                            continue;
                        };
                        let fnodes = f.grid.cell_nodes(ef);
                        if fnodes.iter().any(|&n| (0..3).any(|d| f.fixed[3 * n + d])) {
                            return false;
                        }
                    }
                    true
                })
                .collect();
        }
        // Coarsest level: band ordering with the two smallest axes fastest.
        let cl = &levels[nl - 1];
        let nn = [cl.grid.nx + 1, cl.grid.ny + 1, cl.grid.nz + 1];
        let mut p = [0usize, 1, 2];
        p.sort_by_key(|&a| (nn[a], a));
        let order: Vec<usize> = (0..cl.grid.nodes())
            .map(|n| {
                let c = cl.grid.node_ijk(n);
                c[p[0]] + nn[p[0]] * (c[p[1]] + nn[p[1]] * c[p[2]])
            })
            .collect();
        let bw = 3 * (1 + nn[p[0]] + nn[p[0]] * nn[p[1]]) + 2;
        let ndof = cl.grid.dofs();
        let band = BandCholesky::new(ndof, bw.min(ndof.saturating_sub(1)));
        Ok(Self {
            cfg,
            ket,
            ket64,
            ke64,
            scale: vec![T::ZERO; grid.cells()],
            dead,
            fine_bound,
            g1,
            plain1,
            band,
            order,
            updates: 0,
            shifted: 0,
            levels,
        })
    }

    fn work(&self) -> Vec<Work<T>> {
        let nl = self.levels.len();
        self.levels
            .iter()
            .enumerate()
            .map(|(l, lv)| {
                let n = lv.grid.dofs();
                Work {
                    lambda_max: 1.0,
                    lambda_base: 0.0,
                    boost: 1.0,
                    eig: if l >= 1 && l + 1 < nl {
                        self.eig_start(l)
                    } else {
                        Vec::new()
                    },
                    b: vec![T::ZERO; n],
                    x: vec![T::ZERO; n],
                    r: vec![T::ZERO; n],
                    d: vec![T::ZERO; n],
                    s64: if l + 1 == nl {
                        vec![0.0; n]
                    } else {
                        Vec::new()
                    },
                }
            })
            .collect()
    }

    /// Fixed pseudo-random start vector of the power iteration on level `l`.
    fn eig_start(&self, l: usize) -> Vec<T> {
        self.levels[l]
            .fixed
            .par_iter()
            .enumerate()
            .map(|(i, f)| {
                let h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40;
                if *f {
                    T::ZERO
                } else {
                    T::from_f64(0.5 + (h % 1000) as f64 / 1000.0)
                }
            })
            .collect()
    }

    /// `y = A_l x` (Set) or `y -= A_l x` (Sub), zero on fixed rows. `ye` is
    /// the level-0 element scratch (unused on coarse levels).
    fn apply(&self, l: usize, x: &[T], y: &mut [T], mode: Mode, ye: &mut [[T; 24]]) {
        let lv = &self.levels[l];
        if l == 0 {
            fine_apply(
                &lv.grid,
                &self.ket,
                &self.scale,
                &self.dead,
                &lv.fixed,
                &lv.node_fixed,
                x,
                ye,
                y,
                mode,
            );
        } else {
            self.apply_coarse(l, x, y, mode);
        }
    }

    fn apply_coarse(&self, l: usize, x: &[T], y: &mut [T], mode: Mode) {
        let lv = &self.levels[l];
        let g = &lv.grid;
        let offs = lv.offs;
        if !lv.stencil.is_empty() {
            let st = &lv.stencil;
            let (sx, sy, sz) = (g.nx + 1, g.ny + 1, g.nz + 1);
            node_kernel(y, &lv.fixed, &lv.node_fixed, mode, |n| {
                let [i, j, k] = g.node_ijk(n);
                let s = &st[ST * n..ST * n + ST];
                let mut acc = [T::ZERO; 3];
                for dk in 0..3 {
                    if k + dk < 1 || k + dk > sz {
                        continue;
                    }
                    for dj in 0..3 {
                        if j + dj < 1 || j + dj > sy {
                            continue;
                        }
                        for di in 0..3 {
                            if i + di < 1 || i + di > sx {
                                continue;
                            }
                            let m = 3 * ((i + di - 1) + sx * ((j + dj - 1) + sy * (k + dk - 1)));
                            let o = 9 * (di + 3 * dj + 9 * dk);
                            let blk = &s[o..o + 9];
                            let (u0, u1, u2) = (x[m], x[m + 1], x[m + 2]);
                            acc[0] += blk[0] * u0 + blk[1] * u1 + blk[2] * u2;
                            acc[1] += blk[3] * u0 + blk[4] * u1 + blk[5] * u2;
                            acc[2] += blk[6] * u0 + blk[7] * u1 + blk[8] * u2;
                        }
                    }
                }
                acc
            });
        } else {
            let elem = &lv.elem_t;
            node_kernel(y, &lv.fixed, &lv.node_fixed, mode, |n| {
                let mut acc = [T::ZERO; 3];
                for_incident(g, n, |e, loc, base| {
                    let ke = &elem[EM * e..EM * e + EM];
                    for (b, off) in offs.iter().enumerate() {
                        let m = 3 * (base + off);
                        let (u0, u1, u2) = (x[m], x[m + 1], x[m + 2]);
                        for d in 0..3 {
                            let r = &ke[24 * (3 * loc + d) + 3 * b..24 * (3 * loc + d) + 3 * b + 3];
                            acc[d] += r[0] * u0 + r[1] * u1 + r[2] * u2;
                        }
                    }
                });
                acc
            });
        }
    }

    /// FP64 element matrices of level `l >= 1` from level `l - 1` (and the
    /// `T` copy for `Element` storage).
    fn build_elems(&mut self, l: usize, scale64: &[f64]) {
        let (fl, cl) = self.levels.split_at_mut(l);
        let fine = &fl[l - 1];
        let Level {
            grid: cg,
            coarsen,
            pnz,
            fixed: cfixed,
            elem,
            elem_t,
            ..
        } = &mut cl[0];
        let (cg, coarsen, pnz, cfixed) = (&*cg, *coarsen, &*pnz, &*cfixed);
        let (ke64, g1, plain1) = (&*self.ke64, &self.g1, &self.plain1);
        elem.par_chunks_mut(SYM).enumerate().for_each(|(ec, out)| {
            let ci = cg.cell_ijk(ec);
            let mut acc = [0.0f64; EM];
            for sub in 0..8 {
                let Some(ef) = child_cell(&fine.grid, ci, coarsen, sub) else {
                    continue;
                };
                if l == 1 {
                    let s = scale64[ef];
                    if plain1[ec] {
                        for (a, g) in acc.iter_mut().zip(g1[sub].iter()) {
                            *a += s * g;
                        }
                    } else {
                        let mut k = *ke64;
                        mask_element(&mut k, &fine.grid.cell_nodes(ef), &fine.fixed);
                        triple_add(&mut acc, &k, &pnz[sub], s);
                    }
                } else {
                    let k = unpack(&fine.elem[SYM * ef..SYM * ef + SYM]);
                    triple_add(&mut acc, &k, &pnz[sub], 1.0);
                }
            }
            mask_element(&mut acc, &cg.cell_nodes(ec), cfixed);
            for (o, &i) in out.iter_mut().zip(SYM_TO_FULL.iter()) {
                *o = acc[i as usize];
            }
        });
        if !elem_t.is_empty() {
            let elem = &*elem;
            elem_t.par_chunks_mut(EM).enumerate().for_each(|(ec, out)| {
                let k = unpack(&elem[SYM * ec..SYM * ec + SYM]);
                for (o, v) in out.iter_mut().zip(k.iter()) {
                    *o = T::from_f64(*v);
                }
            });
        }
    }

    fn assemble_stencil(&mut self, l: usize) {
        let Level {
            grid,
            elem,
            stencil,
            ..
        } = &mut self.levels[l];
        let g = &*grid;
        let elem = &*elem;
        stencil.par_chunks_mut(ST).enumerate().for_each(|(n, st)| {
            let mut acc = [0.0f64; ST];
            for_incident(g, n, |e, loc, _| {
                let ke = &elem[SYM * e..SYM * e + SYM];
                for b in 0..8 {
                    let s = (CORNERS[b][0] + 1 - CORNERS[loc][0])
                        + 3 * (CORNERS[b][1] + 1 - CORNERS[loc][1])
                        + 9 * (CORNERS[b][2] + 1 - CORNERS[loc][2]);
                    for r in 0..3 {
                        for c in 0..3 {
                            acc[9 * s + 3 * r + c] +=
                                ke[FULL_TO_SYM[24 * (3 * loc + r) + 3 * b + c] as usize];
                        }
                    }
                }
            });
            for (o, a) in st.iter_mut().zip(acc.iter()) {
                *o = T::from_f64(*a);
            }
        });
    }

    /// Inverse 3x3 diagonal blocks of the fine level (the same sums, in the
    /// same order, as `HexOperator::block_diagonal_inverse`).
    fn fine_dinv(&mut self, scale64: &[f64]) -> Result<(), String> {
        let ke64 = &*self.ke64;
        let Level {
            grid,
            dinv,
            fixed,
            node_fixed,
            ..
        } = &mut self.levels[0];
        let (g, fixed, node_fixed) = (&*grid, &*fixed, &*node_fixed);
        dinv.par_iter_mut()
            .enumerate()
            .try_for_each(|(n, out)| -> Result<(), String> {
                if node_fixed[n] {
                    *out = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(T::from_f64);
                    return Ok(());
                }
                let mut a = [[0.0f64; 3]; 3];
                for_incident(g, n, |e, loc, _| {
                    let s = scale64[e];
                    for (r, row) in a.iter_mut().enumerate() {
                        for (c, v) in row.iter_mut().enumerate() {
                            *v += s * ke64[24 * (3 * loc + r) + 3 * loc + c];
                        }
                    }
                });
                for d in (0..3).filter(|d| fixed[3 * n + d]) {
                    a[d] = [0.0; 3];
                    for row in a.iter_mut() {
                        row[d] = 0.0;
                    }
                    a[d][d] = 1.0;
                }
                let inv = invert3(&a)
                    .ok_or_else(|| format!("GMG_SINGULAR_DIAGONAL_BLOCK level 0 node {n}"))?;
                *out = inv.map(T::from_f64);
                Ok(())
            })
    }

    /// Inverse 3x3 diagonal blocks of level `l >= 1` from its element matrices.
    fn coarse_dinv(&mut self, l: usize) -> Result<(), String> {
        let Level {
            grid,
            elem,
            dinv,
            fixed,
            node_fixed,
            ..
        } = &mut self.levels[l];
        let (g, elem, fixed, node_fixed) = (&*grid, &*elem, &*fixed, &*node_fixed);
        dinv.par_iter_mut()
            .enumerate()
            .try_for_each(|(n, out)| -> Result<(), String> {
                let mut a = [[0.0f64; 3]; 3];
                if !node_fixed[n] {
                    for_incident(g, n, |e, loc, _| {
                        let ke = &elem[SYM * e..SYM * e + SYM];
                        for r in 0..3 {
                            for c in 0..3 {
                                a[r][c] +=
                                    ke[FULL_TO_SYM[24 * (3 * loc + r) + 3 * loc + c] as usize];
                            }
                        }
                    });
                }
                for d in 0..3 {
                    if fixed[3 * n + d] {
                        a[d] = [0.0; 3];
                        for row in a.iter_mut() {
                            row[d] = 0.0;
                        }
                        a[d][d] = 1.0;
                    }
                }
                let inv = invert3(&a)
                    .ok_or_else(|| format!("GMG_SINGULAR_DIAGONAL_BLOCK level {l} node {n}"))?;
                *out = inv.map(T::from_f64);
                Ok(())
            })
    }

    /// Power iteration on D^-1 A of coarse level `l`; returns the D-norm
    /// Rayleigh quotient, a lower bound of lambda_max.
    fn power(&self, l: usize, v: &mut [T], iters: usize, w: &mut [T], z: &mut [T]) -> f64 {
        let lv = &self.levels[l];
        let norm = dot_t(v, v).sqrt();
        if norm > 0.0 {
            let inv = T::from_f64(1.0 / norm);
            v.par_iter_mut().for_each(|a| *a = *a * inv);
        }
        self.apply_coarse(l, v, w, Mode::Set);
        let mut lambda = 0.0;
        for _ in 0..iters {
            let dinv = &lv.dinv;
            z.par_chunks_mut(3)
                .zip(w.par_chunks(3))
                .enumerate()
                .for_each(|(n, (zn, wn))| zn.copy_from_slice(&block_mul(&dinv[n], wn)));
            let nz = dot_t(z, z).sqrt();
            if !(nz > 0.0 && nz.is_finite()) {
                break;
            }
            // v' = z / |z| and D v' = w / |z|.
            let vdv = dot_t(z, w) / (nz * nz);
            let inv = T::from_f64(1.0 / nz);
            v.par_iter_mut()
                .zip(z.par_iter())
                .for_each(|(a, b)| *a = *b * inv);
            self.apply_coarse(l, v, w, Mode::Set);
            let vav = dot_t(v, w);
            if vdv > 0.0 {
                lambda = vav / vdv;
            }
        }
        lambda
    }

    /// Chebyshev bounds: level 0 gets the element bound; each coarse
    /// smoothed level `iters` power iterations warm-started from its last
    /// vector, times `safety`, never below `BOUND_DECAY` times its last
    /// bound, times its `boost`.
    fn estimate(&self, work: &mut [Work<T>], iters: usize) -> Result<(), String> {
        let nl = self.levels.len();
        if nl > 1 {
            work[0].lambda_base = self.fine_bound;
            work[0].lambda_max = self.fine_bound;
        }
        for l in 1..nl.saturating_sub(1) {
            let w = &mut work[l];
            let mut est = self.power(l, &mut w.eig, iters, &mut w.r, &mut w.d);
            if !(est.is_finite() && est > 0.0) {
                // A broken warm vector (e.g. after a failed update): restart.
                w.eig = self.eig_start(l);
                est = self.power(
                    l,
                    &mut w.eig,
                    self.cfg.power_iterations_first.max(iters),
                    &mut w.r,
                    &mut w.d,
                );
            }
            if !(est.is_finite() && est > 0.0) {
                return Err(format!("GMG_EIGEN_ESTIMATE_FAILED level {l}: {est}"));
            }
            w.lambda_base = (self.cfg.safety * est).max(BOUND_DECAY * w.lambda_base);
            w.lambda_max = w.lambda_base * w.boost;
        }
        Ok(())
    }

    fn update(&mut self, scale64: &[f64], work: &mut [Work<T>]) -> Result<(), String> {
        let nl = self.levels.len();
        self.scale
            .par_iter_mut()
            .zip(scale64.par_iter())
            .for_each(|(o, s)| *o = T::from_f64(*s));
        self.fine_dinv(scale64)?;
        for l in 1..nl {
            self.build_elems(l, scale64);
            if l + 1 < nl {
                if self.cfg.storage == CoarseStorage::Assembled {
                    self.assemble_stencil(l);
                }
                self.coarse_dinv(l)?;
            }
        }
        let iters = if self.updates == 0 {
            self.cfg.power_iterations_first
        } else {
            self.cfg.power_iterations
        };
        for w in work.iter_mut() {
            w.boost = 1.0;
        }
        self.estimate(work, iters)?;
        self.factor_coarsest(scale64)?;
        if self.band.shift > 0.0 {
            self.shifted += 1;
        }
        self.updates += 1;
        Ok(())
    }

    fn factor_coarsest(&mut self, scale64: &[f64]) -> Result<(), String> {
        let nl = self.levels.len();
        let lv = &self.levels[nl - 1];
        let band = &mut self.band;
        band.clear();
        let g = &lv.grid;
        for e in 0..g.cells() {
            let nodes = g.cell_nodes(e);
            let k = if nl == 1 {
                let mut k = [0.0f64; EM];
                for (o, v) in k.iter_mut().zip(self.ke64.iter()) {
                    *o = scale64[e] * v;
                }
                k
            } else {
                unpack(&lv.elem[SYM * e..SYM * e + SYM])
            };
            let dof = |a: usize| {
                (
                    3 * nodes[a / 3] + a % 3,
                    3 * self.order[nodes[a / 3]] + a % 3,
                )
            };
            for a in 0..24 {
                let (fa, ga) = dof(a);
                if lv.fixed[fa] {
                    continue;
                }
                for b in 0..24 {
                    let (fb, gb) = dof(b);
                    if gb > ga || lv.fixed[fb] {
                        continue;
                    }
                    band.add(ga, gb, k[24 * a + b]);
                }
            }
        }
        for n in 0..g.nodes() {
            for d in 0..3 {
                if lv.fixed[3 * n + d] {
                    let gd = 3 * self.order[n] + d;
                    band.add(gd, gd, 1.0);
                }
            }
        }
        band.factor()
    }

    fn coarse_solve(&self, w: &mut Work<T>) {
        let lv = &self.levels[self.levels.len() - 1];
        let n_nodes = lv.grid.nodes();
        for n in 0..n_nodes {
            for d in 0..3 {
                w.s64[3 * self.order[n] + d] = w.b[3 * n + d].to_f64();
            }
        }
        self.band.solve(&mut w.s64);
        for n in 0..n_nodes {
            for d in 0..3 {
                let i = 3 * n + d;
                w.x[i] = if lv.fixed[i] {
                    T::ZERO
                } else {
                    T::from_f64(w.s64[3 * self.order[n] + d])
                };
            }
        }
    }

    /// Chebyshev smoothing of level `l` on block Jacobi: `w.r` is the
    /// residual of `w.x` on entry. With `final_residual`, `w.r` is updated
    /// to the residual of the result.
    fn chebyshev(&self, l: usize, w: &mut Work<T>, ye: &mut [[T; 24]], final_residual: bool) {
        let lv = &self.levels[l];
        let deg = if l == 0 {
            self.cfg.degree
        } else {
            self.cfg.coarse_degree
        }
        .max(1);
        let lmax = w.lambda_max;
        let lmin = lmax / self.cfg.smoothing_range;
        let theta = 0.5 * (lmax + lmin);
        let delta = 0.5 * (lmax - lmin);
        let sigma = theta / delta;
        let mut rho = 1.0 / sigma;
        let dinv = &lv.dinv;
        let c = T::from_f64(1.0 / theta);
        w.d.par_chunks_mut(3)
            .zip(w.r.par_chunks(3))
            .enumerate()
            .for_each(|(n, (dn, rn))| {
                let z = block_mul(&dinv[n], rn);
                for k in 0..3 {
                    dn[k] = c * z[k];
                }
            });
        for k in 0..deg {
            let last = k + 1 == deg;
            if last && !final_residual {
                w.x.par_iter_mut()
                    .zip(w.d.par_iter())
                    .for_each(|(x, d)| *x += *d);
                break;
            }
            self.apply(l, &w.d, &mut w.r, Mode::Sub, ye);
            if last {
                w.x.par_iter_mut()
                    .zip(w.d.par_iter())
                    .for_each(|(x, d)| *x += *d);
                break;
            }
            let rho_new = 1.0 / (2.0 * sigma - rho);
            let c1 = T::from_f64(rho_new * rho);
            let c2 = T::from_f64(2.0 * rho_new / delta);
            w.x.par_chunks_mut(3)
                .zip(w.d.par_chunks_mut(3))
                .zip(w.r.par_chunks(3))
                .enumerate()
                .for_each(|(n, ((xn, dn), rn))| {
                    let z = block_mul(&dinv[n], rn);
                    for k in 0..3 {
                        xn[k] += dn[k];
                        dn[k] = c1 * dn[k] + c2 * z[k];
                    }
                });
            rho = rho_new;
        }
    }

    /// `bc = P~^T r` from level `l` to `l + 1`.
    fn restrict(&self, l: usize, r: &[T], bc: &mut [T]) {
        let (fine, coarse) = (&self.levels[l], &self.levels[l + 1]);
        let (fg, cg) = (&fine.grid, &coarse.grid);
        let fnodes = [fg.nx + 1, fg.ny + 1, fg.nz + 1];
        let coarsen = coarse.coarsen;
        let cfixed = &coarse.fixed;
        bc.par_chunks_mut(3 * NODE_CHUNK)
            .enumerate()
            .for_each(|(ch, out)| {
                for (loc, o) in out.chunks_mut(3).enumerate() {
                    let n = ch * NODE_CHUNK + loc;
                    let c = cg.node_ijk(n);
                    let (lx, nx) = axis_support(c[0], coarsen[0], fnodes[0]);
                    let (ly, ny) = axis_support(c[1], coarsen[1], fnodes[1]);
                    let (lz, nz) = axis_support(c[2], coarsen[2], fnodes[2]);
                    let mut acc = [T::ZERO; 3];
                    for &(fk, wk) in &lz[..nz] {
                        for &(fj, wj) in &ly[..ny] {
                            for &(fi, wi) in &lx[..nx] {
                                let w = T::from_f64(wi * wj * wk);
                                let m = 3 * fg.node(fi, fj, fk);
                                for d in 0..3 {
                                    acc[d] += w * r[m + d];
                                }
                            }
                        }
                    }
                    for d in 0..3 {
                        o[d] = if cfixed[3 * n + d] { T::ZERO } else { acc[d] };
                    }
                }
            });
    }

    /// `xf += P~ xc` from level `l + 1` to `l`.
    fn prolong_add(&self, l: usize, xc: &[T], xf: &mut [T]) {
        let (fine, coarse) = (&self.levels[l], &self.levels[l + 1]);
        let (fg, cg) = (&fine.grid, &coarse.grid);
        let coarsen = coarse.coarsen;
        let ffixed = &fine.fixed;
        xf.par_chunks_mut(3 * NODE_CHUNK)
            .enumerate()
            .for_each(|(ch, out)| {
                for (loc, o) in out.chunks_mut(3).enumerate() {
                    let n = ch * NODE_CHUNK + loc;
                    if fine.node_fixed[n] {
                        continue;
                    }
                    let f = fg.node_ijk(n);
                    let (lx, nx) = axis_parents(f[0], coarsen[0]);
                    let (ly, ny) = axis_parents(f[1], coarsen[1]);
                    let (lz, nz) = axis_parents(f[2], coarsen[2]);
                    let mut acc = [T::ZERO; 3];
                    for &(ck, wk) in &lz[..nz] {
                        for &(cj, wj) in &ly[..ny] {
                            for &(ci, wi) in &lx[..nx] {
                                let w = T::from_f64(wi * wj * wk);
                                let m = 3 * cg.node(ci, cj, ck);
                                for d in 0..3 {
                                    acc[d] += w * xc[m + d];
                                }
                            }
                        }
                    }
                    for d in 0..3 {
                        if !ffixed[3 * n + d] {
                            o[d] += acc[d];
                        }
                    }
                }
            });
    }

    /// One V-cycle: `work[0].x = M^-1 work[0].b`.
    fn vcycle(&self, work: &mut [Work<T>], ye: &mut [[T; 24]]) {
        let last = self.levels.len() - 1;
        for l in 0..last {
            let (a, b) = work.split_at_mut(l + 1);
            let wl = &mut a[l];
            wl.x.fill(T::ZERO);
            wl.r.copy_from_slice(&wl.b);
            self.chebyshev(l, wl, ye, true);
            self.restrict(l, &wl.r, &mut b[0].b);
        }
        self.coarse_solve(&mut work[last]);
        for l in (0..last).rev() {
            let (a, b) = work.split_at_mut(l + 1);
            let wl = &mut a[l];
            self.prolong_add(l, &b[0].x, &mut wl.x);
            wl.r.copy_from_slice(&wl.b);
            self.apply(l, &wl.x, &mut wl.r, Mode::Sub, ye);
            self.chebyshev(l, wl, ye, false);
        }
    }

    /// `z = M^-1 r` in FP64 vectors; returns `(r . z, q . z)`.
    fn precondition(
        &self,
        r: &[f64],
        z: &mut [f64],
        q: Option<&[f64]>,
        work: &mut [Work<T>],
        ye: &mut [[T; 24]],
    ) -> (f64, f64) {
        let fixed = &self.levels[0].fixed;
        work[0]
            .b
            .par_iter_mut()
            .zip(r.par_iter())
            .zip(fixed.par_iter())
            .for_each(|((o, r), f)| *o = if *f { T::ZERO } else { T::from_f64(*r) });
        self.vcycle(work, ye);
        let x = &work[0].x;
        let partials: Vec<(f64, f64)> = z
            .par_chunks_mut(FUSED_CHUNK)
            .zip(x.par_chunks(FUSED_CHUNK))
            .zip(r.par_chunks(FUSED_CHUNK))
            .enumerate()
            .map(|(c, ((zc, xc), rc))| {
                let (mut rz, mut qz) = (0.0, 0.0);
                let qc = q.map(|q| &q[c * FUSED_CHUNK..(c * FUSED_CHUNK + zc.len())]);
                for (i, (z, x)) in zc.iter_mut().zip(xc).enumerate() {
                    *z = x.to_f64();
                    rz += rc[i] * *z;
                    if let Some(qc) = qc {
                        qz += qc[i] * *z;
                    }
                }
                (rz, qz)
            })
            .collect();
        partials
            .iter()
            .fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1))
    }

    /// FP64 fine operator `y = K x` (zero on fixed rows; `x` zero there).
    fn outer_apply(&self, scale64: &[f64], x: &[f64], y: &mut [f64], ye64: &mut [[f64; 24]]) {
        let lv = &self.levels[0];
        fine_apply(
            &lv.grid,
            &self.ket64,
            scale64,
            &self.dead,
            &lv.fixed,
            &lv.node_fixed,
            x,
            ye64,
            y,
            Mode::Set,
        );
    }

    /// `r = b - K x` on free DOFs, zero on fixed DOFs; returns `r . r`.
    fn true_residual(
        &self,
        scale64: &[f64],
        b: &[f64],
        x: &[f64],
        r: &mut [f64],
        ye64: &mut [[f64; 24]],
    ) -> f64 {
        self.outer_apply(scale64, x, r, ye64);
        let fixed = &self.levels[0].fixed;
        r.par_iter_mut()
            .zip(b.par_iter())
            .zip(fixed.par_iter())
            .for_each(|((r, b), f)| *r = if *f { 0.0 } else { b - *r });
        par::dot(r, r)
    }
}

/// Fine cell of child `sub` of coarse cell `ci`, if it exists.
#[inline]
fn child_cell(
    fg: &StructuredGrid,
    ci: [usize; 3],
    coarsen: [bool; 3],
    sub: usize,
) -> Option<usize> {
    let s = [sub & 1, (sub >> 1) & 1, (sub >> 2) & 1];
    let mut f = [0usize; 3];
    let fd = fg.dims();
    for a in 0..3 {
        if !coarsen[a] && s[a] == 1 {
            return None;
        }
        f[a] = if coarsen[a] { 2 * ci[a] + s[a] } else { ci[a] };
        if f[a] >= fd[a] {
            return None;
        }
    }
    Some(fg.cell(f[0], f[1], f[2]))
}

/// Zero the rows and columns of fixed DOFs of an element matrix.
fn mask_element(k: &mut [f64; EM], nodes: &[usize; 8], fixed: &[bool]) {
    for a in 0..24 {
        if fixed[3 * nodes[a / 3] + a % 3] {
            for j in 0..24 {
                k[24 * a + j] = 0.0;
                k[24 * j + a] = 0.0;
            }
        }
    }
}

/// Multigrid-preconditioned CG. `T` is the V-cycle precision.
pub struct GmgPcg<T: Real> {
    cfg: GmgConfig,
    op: Option<HexOperator>,
    mg: Option<Hierarchy<T>>,
    state: Mutex<State<T>>,
    /// Why the last `update` could not build the hierarchy; its solves use
    /// block-Jacobi PCG with `fallback_dinv` until the next update.
    fallback: Option<String>,
    fallback_dinv: Vec<[f64; 9]>,
}

struct State<T> {
    work: Vec<Work<T>>,
    /// Fine element scratch of the V-cycle and of the FP64 outer operator.
    ye: Vec<[T; 24]>,
    ye64: Vec<[f64; 24]>,
    /// Outer CG vectors.
    r: Vec<f64>,
    z: Vec<f64>,
    p: Vec<f64>,
    q: Vec<f64>,
    recoveries: usize,
    fallback_solves: usize,
    failed_updates: usize,
    last_fallback_reason: Option<String>,
}

/// Power iterations of a recovery re-estimate.
const RECOVERY_POWER_ITERATIONS: usize = 30;
/// Boost factor per recovery, and its cap.
const RECOVERY_BOOST: f64 = 1.5;
const MAX_BOOST: f64 = 4.0;
/// Recoveries per solve before it falls back to block-Jacobi PCG.
const MAX_RECOVERIES: usize = 3;
/// A restart pass runs until its recurrence residual is below this factor
/// times its starting true residual (and rtol); if the true residual then
/// has not followed, the solve stops (round-off floor).
const PASS_MIN_REDUCTION: f64 = 0.5;

pub type GmgPcg32 = GmgPcg<f32>;
pub type GmgPcg64 = GmgPcg<f64>;

impl<T: Real> Default for GmgPcg<T> {
    fn default() -> Self {
        Self::with_config(GmgConfig::default())
    }
}

/// Why the V-cycle path of a solve stopped without a result.
enum CycleFailure {
    /// The V-cycle stayed indefinite or turned non-finite: fall back.
    Unusable(String),
    Error(String),
}

impl<T: Real> GmgPcg<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_config(cfg: GmgConfig) -> Self {
        Self {
            cfg,
            op: None,
            mg: None,
            state: Mutex::new(State {
                work: Vec::new(),
                ye: Vec::new(),
                ye64: Vec::new(),
                r: Vec::new(),
                z: Vec::new(),
                p: Vec::new(),
                q: Vec::new(),
                recoveries: 0,
                fallback_solves: 0,
                failed_updates: 0,
                last_fallback_reason: None,
            }),
            fallback: None,
            fallback_dinv: Vec::new(),
        }
    }

    pub fn info(&self) -> Option<GmgInfo> {
        let mg = self.mg.as_ref()?;
        let st = self.state.lock().ok()?;
        let nl = mg.levels.len();
        Some(GmgInfo {
            precision: T::LABEL,
            levels: mg.levels.iter().map(|l| l.grid.dims()).collect(),
            coarse_dofs: mg.band.n(),
            coarse_bandwidth: mg.band.bandwidth(),
            coarse_shift: mg.band.shift,
            shifted_factorizations: mg.shifted,
            lambda_max: st.work[..nl.saturating_sub(1)]
                .iter()
                .map(|w| w.lambda_max)
                .collect(),
            recoveries: st.recoveries,
            jacobi_fallback_solves: st.fallback_solves,
            failed_updates: st.failed_updates,
            last_fallback_reason: st.last_fallback_reason.clone(),
            config: mg.cfg.clone(),
        })
    }

    /// The V-cycle-preconditioned flexible CG; restart passes from the FP64
    /// true residual until it meets rtol, `max_it` is reached or a restart
    /// pass fails to halve it.
    #[allow(clippy::too_many_arguments)]
    fn cycle_solve(
        op: &HexOperator,
        mg: &Hierarchy<T>,
        state: &mut State<T>,
        b: &[f64],
        b_norm: f64,
        x: &mut [f64],
        rtol: f64,
        max_it: usize,
    ) -> Result<SolveStats, (usize, CycleFailure)> {
        let State {
            work,
            ye,
            ye64,
            r,
            z,
            p,
            q,
            recoveries,
            ..
        } = state;
        let scale = &op.scale;
        let mut rel = mg.true_residual(scale, b, x, r, ye64).sqrt() / b_norm;
        let mut it = 0;
        let mut recovered = 0;
        let mut pass = 0;
        'pass: while rel > rtol && it < max_it {
            let pass_start = rel;
            // A restart pass must at least halve the true residual.
            let target = if pass == 0 {
                rtol
            } else {
                rtol.min(PASS_MIN_REDUCTION * pass_start)
            };
            let (mut rz, _) = mg.precondition(r, z, None, work, ye);
            p.copy_from_slice(z);
            loop {
                if !rz.is_finite() {
                    return Err((
                        it,
                        CycleFailure::Unusable(format!("non-finite r.z at iteration {it}")),
                    ));
                }
                if rz <= 0.0 {
                    // The V-cycle is indefinite: a coarse Chebyshev bound
                    // underestimates lambda_max (a warm power estimate is a
                    // lower bound). Re-estimate with more iterations and a
                    // larger factor (until the next update), then restart
                    // from the true residual.
                    if recovered >= MAX_RECOVERIES {
                        return Err((
                            it,
                            CycleFailure::Unusable(format!(
                                "indefinite after {recovered} recoveries at iteration {it} (r.z = {rz:e})"
                            )),
                        ));
                    }
                    recovered += 1;
                    *recoveries += 1;
                    for w in work.iter_mut().skip(1) {
                        w.boost = (w.boost * RECOVERY_BOOST).min(MAX_BOOST);
                    }
                    mg.estimate(work, RECOVERY_POWER_ITERATIONS)
                        .map_err(|e| (it, CycleFailure::Unusable(e)))?;
                    rel = mg.true_residual(scale, b, x, r, ye64).sqrt() / b_norm;
                    continue 'pass;
                }
                mg.outer_apply(scale, p, q, ye64);
                let pq = par::dot(p, q);
                if !(pq.is_finite() && pq > 0.0) {
                    return Err((
                        it,
                        CycleFailure::Error(format!(
                            "GMG_PCG_BREAKDOWN at iteration {it} (p.Kp = {pq}, r.z = {rz})"
                        )),
                    ));
                }
                let alpha = rz / pq;
                let rr = update_xr(alpha, x, r, p, q);
                it += 1;
                if rr.sqrt() / b_norm <= target || it >= max_it {
                    break;
                }
                let (rz_new, qz) = mg.precondition(r, z, Some(q), work, ye);
                // Polak-Ribiere (flexible) beta: robust to the slightly
                // nonsymmetric FP32 V-cycle.
                let beta = -alpha * qz / rz;
                rz = rz_new;
                p.par_iter_mut()
                    .zip(z.par_iter())
                    .for_each(|(p, z)| *p = z + beta * *p);
            }
            rel = mg.true_residual(scale, b, x, r, ye64).sqrt() / b_norm;
            if pass > 0 && rel > rtol && rel > PASS_MIN_REDUCTION * pass_start {
                break;
            }
            pass += 1;
        }
        if !rel.is_finite() {
            return Err((it, CycleFailure::Error("GMG_PCG_NONFINITE_RESIDUAL".into())));
        }
        Ok(SolveStats {
            iterations: it,
            relative_residual: rel,
            converged: rel <= rtol,
        })
    }
}

impl<T: Real> SolverBackend for GmgPcg<T> {
    fn name(&self) -> &'static str {
        "gmg-pcg"
    }

    fn description(&self) -> String {
        let Some(info) = self.info() else {
            return self.name().into();
        };
        let dims: Vec<String> = info
            .levels
            .iter()
            .map(|d| format!("{}x{}x{}", d[0], d[1], d[2]))
            .collect();
        format!(
            "gmg-pcg (FP64 flexible CG on the FP64 true residual, warm-started; {} V-cycle over {} levels {}; \
             FP64 element-Galerkin coarse operators ({:?} smoothing storage); Chebyshev degree {}/{} \
             (fine/coarse) on 3x3 block Jacobi; banded Cholesky coarsest level, {} DOF; {} indefinite-cycle \
             recoveries, {} block-Jacobi fallback solves)",
            info.precision,
            dims.len(),
            dims.join(" > "),
            info.config.storage,
            info.config.degree,
            info.config.coarse_degree,
            info.coarse_dofs,
            info.recoveries,
            info.jacobi_fallback_solves
        )
    }

    fn info(&self) -> serde_json::Value {
        GmgPcg::info(self)
            .and_then(|i| serde_json::to_value(i).ok())
            .unwrap_or(serde_json::Value::Null)
    }

    fn warnings(&self) -> Vec<String> {
        let Some(info) = GmgPcg::info(self) else {
            return Vec::new();
        };
        let mut w = Vec::new();
        if info.jacobi_fallback_solves > 0 {
            w.push(format!(
                "GMG_JACOBI_FALLBACK: {} solves used block-Jacobi PCG because the V-cycle was \
                 unusable ({} failed updates); see report.json solver_info",
                info.jacobi_fallback_solves, info.failed_updates
            ));
        }
        w
    }

    fn setup(
        &mut self,
        grid: &StructuredGrid,
        frozen_void: &[bool],
        fixed_dofs: &[bool],
        ke0: &Ke0,
    ) -> Result<(), String> {
        if frozen_void.len() != grid.cells() {
            return Err("SOLVER_FROZEN_MASK_SIZE".into());
        }
        self.op = Some(HexOperator::new(grid, ke0.k, fixed_dofs.to_vec())?);
        let mg = Hierarchy::new(grid, fixed_dofs, ke0, self.cfg.clone())?;
        let st = self.state.get_mut().map_err(|_| "GMG_STATE_POISONED")?;
        let n = grid.dofs();
        st.work = mg.work();
        st.ye = vec![[T::ZERO; 24]; grid.cells()];
        st.ye64 = vec![[0.0; 24]; grid.cells()];
        for v in [&mut st.r, &mut st.z, &mut st.p, &mut st.q] {
            *v = vec![0.0; n];
        }
        st.recoveries = 0;
        st.fallback_solves = 0;
        st.failed_updates = 0;
        st.last_fallback_reason = None;
        self.mg = Some(mg);
        self.update(&vec![1.0; grid.cells()])
    }

    fn update(&mut self, element_scale: &[f64]) -> Result<(), String> {
        let op = self.op.as_mut().ok_or("SOLVER_NOT_SET_UP")?;
        if element_scale.len() != op.scale.len()
            || element_scale.iter().any(|s| !s.is_finite() || *s <= 0.0)
        {
            return Err("SOLVER_SCALE_INVALID".into());
        }
        op.scale.copy_from_slice(element_scale);
        let mg = self.mg.as_mut().ok_or("SOLVER_NOT_SET_UP")?;
        let st = self.state.get_mut().map_err(|_| "GMG_STATE_POISONED")?;
        match mg.update(&op.scale, &mut st.work) {
            Ok(()) => {
                self.fallback = None;
                self.fallback_dinv = Vec::new();
            }
            Err(e) => {
                st.failed_updates += 1;
                st.last_fallback_reason = Some(format!("update: {e}"));
                self.fallback_dinv = op.block_diagonal_inverse()?;
                self.fallback = Some(e);
            }
        }
        Ok(())
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        if let Some(op) = &self.op {
            op.apply(x, y);
        }
    }

    fn element_energies(&self, x: &[f64], out: &mut [f64]) {
        if let Some(op) = &self.op {
            op.element_energies(x, out);
        }
    }

    fn solve(
        &self,
        b: &[f64],
        x: &mut [f64],
        rtol: f64,
        max_it: usize,
    ) -> Result<SolveStats, String> {
        let op = self.op.as_ref().ok_or("SOLVER_NOT_SET_UP")?;
        let mg = self.mg.as_ref().ok_or("SOLVER_NOT_SET_UP")?;
        let n = op.dofs();
        if b.len() != n || x.len() != n {
            return Err("SOLVER_VECTOR_SIZE".into());
        }
        let b_norm = par::dot(b, b).sqrt();
        if !b_norm.is_finite() {
            return Err("SOLVER_RHS_NONFINITE".into());
        }
        if b_norm == 0.0 {
            x.fill(0.0);
            return Ok(SolveStats {
                iterations: 0,
                relative_residual: 0.0,
                converged: true,
            });
        }
        let mut guard = self.state.lock().map_err(|_| "GMG_STATE_POISONED")?;
        let state = &mut *guard;
        if self.fallback.is_some() {
            state.fallback_solves += 1;
            return jacobi_pcg(op, &self.fallback_dinv, b, x, rtol, max_it);
        }
        match Self::cycle_solve(op, mg, state, b, b_norm, x, rtol, max_it) {
            Ok(st) => Ok(st),
            Err((_, CycleFailure::Error(e))) => Err(e),
            Err((it, CycleFailure::Unusable(why))) => {
                // x holds the last CG iterate (finite), a fine warm start.
                state.fallback_solves += 1;
                state.last_fallback_reason = Some(format!("solve: {why}"));
                let dinv = op.block_diagonal_inverse()?;
                let mut st = jacobi_pcg(op, &dinv, b, x, rtol, max_it)?;
                st.iterations += it;
                Ok(st)
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::ke::hex8_cube;
    use crate::material::{PLA_NOMINAL_V1, preset};
    use crate::solver::JacobiPcg;

    /// An odd-sized grid under SIMP contrast: a void (Emin) block with its
    /// interior nodes pinned, the x = 0 face clamped, a few roller DOFs and a
    /// random load on the x = max face.
    fn problem() -> (
        StructuredGrid,
        Ke0,
        Vec<bool>,
        Vec<bool>,
        Vec<f64>,
        Vec<f64>,
    ) {
        let g = level_grid([13, 7, 6]);
        let c = preset(PLA_NOMINAL_V1).unwrap().stiffness().unwrap();
        let ke0 = hex8_cube(1e-3, &c);
        let mut seed = 99u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let frozen: Vec<bool> = (0..g.cells())
            .map(|e| {
                let [i, j, _] = g.cell_ijk(e);
                (5..9).contains(&i) && j >= 4
            })
            .collect();
        let scale: Vec<f64> = (0..g.cells())
            .map(|e| {
                if frozen[e] {
                    1e-6
                } else {
                    let r: f64 = rnd();
                    1e-6 + r.powi(3) * (1.0 - 1e-6)
                }
            })
            .collect();
        let mut fixed = vec![false; g.dofs()];
        for n in 0..g.nodes() {
            let [i, j, k] = g.node_ijk(n);
            let mut active = false;
            for_incident(&g, n, |e, _, _| active |= !frozen[e]);
            if i == 0 || !active {
                fixed[3 * n..3 * n + 3].fill(true);
            }
            if i == 7 && k == 0 {
                fixed[3 * n + 2] = true;
            }
            let _ = j;
        }
        let mut b = vec![0.0; g.dofs()];
        for n in 0..g.nodes() {
            if g.node_ijk(n)[0] == g.nx {
                for d in 0..3 {
                    if !fixed[3 * n + d] {
                        b[3 * n + d] = rnd() - 0.5;
                    }
                }
            }
        }
        (g, ke0, frozen, fixed, scale, b)
    }

    fn solve_with<B: SolverBackend>(mut s: B, rtol: f64) -> (Vec<f64>, SolveStats) {
        let (g, ke0, frozen, fixed, scale, b) = problem();
        s.setup(&g, &frozen, &fixed, &ke0).unwrap();
        s.update(&scale).unwrap();
        let mut x = vec![0.0; g.dofs()];
        let st = s.solve(&b, &mut x, rtol, 20_000).unwrap();
        (x, st)
    }

    fn rel_diff(a: &[f64], b: &[f64]) -> f64 {
        let num: f64 = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum();
        let den: f64 = b.iter().map(|y| y * y).sum();
        (num / den).sqrt()
    }

    fn small_levels() -> GmgConfig {
        GmgConfig {
            coarse_max_dofs: 200,
            ..GmgConfig::default()
        }
    }

    /// GMG (FP32 and FP64 V-cycles, both coarse storages) reaches rtol 1e-8
    /// on the FP64 true residual and matches Jacobi-PCG.
    #[test]
    fn gmg_matches_jacobi() {
        let (reference, st) = solve_with(JacobiPcg::new(), 1e-12);
        assert!(st.converged);
        let (_, _, _, _, _, b) = problem();
        let c_ref: f64 = b.iter().zip(&reference).map(|(p, q)| p * q).sum();
        for storage in [CoarseStorage::Assembled, CoarseStorage::Element] {
            let cfg = GmgConfig {
                storage,
                ..small_levels()
            };
            let s32 = GmgPcg32::with_config(cfg.clone());
            let (x, st) = solve_with(s32, 1e-8);
            assert!(st.converged && st.relative_residual <= 1e-8, "{st:?}");
            let c: f64 = b.iter().zip(&x).map(|(p, q)| p * q).sum();
            let (err, cerr) = (rel_diff(&x, &reference), (c - c_ref).abs() / c_ref);
            eprintln!(
                "gmg fp32 {storage:?}: {} iterations, rel res {:.2e}, u error {err:.2e}, compliance error {cerr:.2e}",
                st.iterations, st.relative_residual
            );
            assert!(err < 1e-5 && cerr < 1e-7, "u {err} compliance {cerr}");
            let (x64, st64) = solve_with(GmgPcg64::with_config(cfg), 1e-8);
            assert!(st64.converged);
            assert!(rel_diff(&x64, &reference) < 1e-5);
            eprintln!("gmg fp64 {storage:?}: {} iterations", st64.iterations);
        }
    }

    /// The hierarchy coarsens odd axes, stops at coarse_max_dofs, and the
    /// coarse operator equals the explicit Galerkin product P~^T A P~.
    #[test]
    fn coarse_operator_is_galerkin_product() {
        let (g, ke0, frozen, fixed, scale, _) = problem();
        let mut s = GmgPcg64::with_config(GmgConfig {
            storage: CoarseStorage::Element,
            ..small_levels()
        });
        s.setup(&g, &frozen, &fixed, &ke0).unwrap();
        s.update(&scale).unwrap();
        let mg = s.mg.as_ref().unwrap();
        let dims: Vec<[usize; 3]> = mg.levels.iter().map(|l| l.grid.dims()).collect();
        assert_eq!(dims, vec![[13, 7, 6], [7, 4, 3], [4, 2, 2]]);
        let op = s.op.as_ref().unwrap();
        let nf = g.dofs();
        let nc = mg.levels[1].grid.dofs();
        // Columns of A_c by applying it to unit vectors, against
        // P~^T A P~ e_j via the transfer operators and the FP64 operator.
        let mut worst: f64 = 0.0;
        let mut scale_ref: f64 = 0.0;
        let cfixed = &mg.levels[1].fixed;
        assert!(!cfixed.iter().all(|f| *f));
        for j in (0..nc).step_by(7).filter(|&j| !cfixed[j]) {
            let mut ej = vec![0.0; nc];
            ej[j] = 1.0;
            let mut ac = vec![0.0; nc];
            mg.apply_coarse(1, &ej, &mut ac, Mode::Set);
            let mut pf = vec![0.0; nf];
            mg.prolong_add(0, &ej, &mut pf);
            let mut apf = vec![0.0; nf];
            op.apply(&pf, &mut apf);
            for i in 0..nf {
                if fixed[i] {
                    apf[i] = 0.0;
                }
            }
            let mut expected = vec![0.0; nc];
            mg.restrict(0, &apf, &mut expected);
            for i in 0..nc {
                worst = worst.max((ac[i] - expected[i]).abs());
                scale_ref = scale_ref.max(expected[i].abs());
            }
        }
        assert!(worst <= 1e-12 * scale_ref, "worst {worst} of {scale_ref}");
        // The assembled stencil applies the same operator.
        let mut sa = GmgPcg64::with_config(small_levels());
        sa.setup(&g, &frozen, &fixed, &ke0).unwrap();
        sa.update(&scale).unwrap();
        let ma = sa.mg.as_ref().unwrap();
        let x: Vec<f64> = (0..nc)
            .map(|i| ((i * 13 % 7) as f64 - 3.0) * 1e-3)
            .collect();
        let (mut ya, mut ye) = (vec![0.0; nc], vec![0.0; nc]);
        ma.apply_coarse(1, &x, &mut ya, Mode::Set);
        mg.apply_coarse(1, &x, &mut ye, Mode::Set);
        assert!(rel_diff(&ya, &ye) < 1e-12);
    }

    /// Bit-identical solves for 1 and 6 threads.
    #[test]
    fn gmg_thread_count_independent() {
        let run = |threads: usize| {
            crate::thread_pool(threads)
                .unwrap()
                .install(|| solve_with(GmgPcg32::with_config(small_levels()), 1e-8))
        };
        let (a, sa) = run(1);
        let (b, sb) = run(6);
        assert_eq!(sa, sb);
        assert!(a.iter().zip(&b).all(|(p, q)| p.to_bits() == q.to_bits()));
    }

    /// The review's island problem: a clamped solid root (i < 4), a solid
    /// block in Emin void tied to it by a 2x2-cell link of scale `link`
    /// (`EMIN`: no link, the block floats in void), loaded at its centre.
    fn island(
        link: f64,
    ) -> (
        StructuredGrid,
        Ke0,
        Vec<bool>,
        Vec<bool>,
        Vec<f64>,
        Vec<f64>,
    ) {
        const EMIN: f64 = 1e-6;
        let g = level_grid([40, 16, 16]);
        let c = preset(PLA_NOMINAL_V1).unwrap().stiffness().unwrap();
        let ke0 = hex8_cube(1e-3, &c);
        let scale: Vec<f64> = (0..g.cells())
            .map(|e| {
                let [i, j, k] = g.cell_ijk(e);
                let block = (20..30).contains(&i) && (4..12).contains(&j) && (4..12).contains(&k);
                let bar = (4..20).contains(&i) && (7..9).contains(&j) && (7..9).contains(&k);
                if i < 4 || block {
                    1.0
                } else if bar {
                    link
                } else {
                    EMIN
                }
            })
            .collect();
        let mut fixed = vec![false; g.dofs()];
        let mut b = vec![0.0; g.dofs()];
        for n in 0..g.nodes() {
            let [i, j, k] = g.node_ijk(n);
            if i == 0 {
                fixed[3 * n..3 * n + 3].fill(true);
            }
            if (i, j, k) == (25, 8, 8) {
                b[3 * n + 2] = -1.0;
            }
        }
        (g.clone(), ke0, vec![false; g.cells()], fixed, scale, b)
    }

    /// FP32 coarse element matrices made the coarsest operator of the
    /// floating island indefinite (BAND_CHOLESKY_NONFINITE) and the weakly
    /// linked one near-singular (NaN r.z). With FP64 coarse operators both
    /// factor without a shift and converge, in FP32 and FP64.
    #[test]
    fn weakly_held_island_converges() {
        for link in [1e-6, 1e-3, 1e-2] {
            let (g, ke0, frozen, fixed, scale, b) = island(link);
            let mut its = Vec::new();
            for fp64 in [false, true] {
                let mut s: Box<dyn SolverBackend> = if fp64 {
                    Box::new(GmgPcg64::new())
                } else {
                    Box::new(GmgPcg32::new())
                };
                s.setup(&g, &frozen, &fixed, &ke0).unwrap();
                s.update(&scale).unwrap();
                let mut x = vec![0.0; g.dofs()];
                let st = s.solve(&b, &mut x, 1e-8, 500).unwrap();
                let info = s.info();
                assert!(st.converged, "link {link} fp64 {fp64}: {st:?}");
                assert_eq!(info["coarse_shift"], 0.0, "{info}");
                assert_eq!(info["jacobi_fallback_solves"], 0, "{info}");
                its.push(st.iterations);
            }
            eprintln!("island link {link:e}: fp32 / fp64 iterations {its:?}");
        }
    }

    /// The level-0 Chebyshev bound (element bound) holds for a random SIMP
    /// field with masks: power iteration on D^-1 A stays below it.
    #[test]
    fn element_bound_bounds_fine_level() {
        let (g, ke0, frozen, fixed, scale, _) = problem();
        let mut s = GmgPcg64::with_config(small_levels());
        s.setup(&g, &frozen, &fixed, &ke0).unwrap();
        s.update(&scale).unwrap();
        let mg = s.mg.as_ref().unwrap();
        let bound = mg.fine_bound / FINE_BOUND_MARGIN;
        // PLA nominal: about 3.492 (M1b review).
        assert!((bound - 3.492).abs() < 2e-3, "{bound}");
        let lv = &mg.levels[0];
        let n = g.dofs();
        let mut ye = vec![[0.0; 24]; g.cells()];
        let mut v: Vec<f64> = (0..n)
            .map(|i| {
                if fixed[i] {
                    0.0
                } else {
                    ((i * 7919) % 101) as f64 - 50.0
                }
            })
            .collect();
        let (mut w, mut z) = (vec![0.0; n], vec![0.0; n]);
        let mut lambda = 0.0;
        for _ in 0..3000 {
            mg.apply(0, &v, &mut w, Mode::Set, &mut ye);
            for nd in 0..g.nodes() {
                let zz = block_mul(&lv.dinv[nd], &w[3 * nd..3 * nd + 3]);
                z[3 * nd..3 * nd + 3].copy_from_slice(&zz);
            }
            // v' = z / |z|, and D v' = w / |z|, so v'.Dv' = z.w / |z|^2.
            let nz: f64 = z.iter().map(|a| a * a).sum::<f64>().sqrt();
            let zw: f64 = z.iter().zip(&w).map(|(a, b)| a * b).sum();
            let vdv = zw / (nz * nz);
            for i in 0..n {
                v[i] = z[i] / nz;
            }
            mg.apply(0, &v, &mut w, Mode::Set, &mut ye);
            let vav: f64 = v.iter().zip(&w).map(|(a, b)| a * b).sum();
            lambda = vav / vdv;
        }
        eprintln!("fine lambda_max(D^-1 A) {lambda:.5} <= element bound {bound:.5}");
        assert!(lambda <= bound * (1.0 + 1e-9) && lambda > 0.5 * bound);
    }

    /// Coarse bounds far too low: the solve recovers or falls back to
    /// block-Jacobi PCG, and still converges.
    #[test]
    fn indefinite_cycle_recovers_or_falls_back() {
        let cfg = GmgConfig {
            safety: 0.05,
            ..small_levels()
        };
        let s = GmgPcg32::with_config(cfg);
        let (g, ke0, frozen, fixed, scale, b) = problem();
        let mut s = s;
        s.setup(&g, &frozen, &fixed, &ke0).unwrap();
        s.update(&scale).unwrap();
        let mut x = vec![0.0; g.dofs()];
        let st = s.solve(&b, &mut x, 1e-8, 20_000).unwrap();
        let info = s.info().unwrap();
        eprintln!(
            "safety 0.05: {st:?}, recoveries {}, fallbacks {}",
            info.recoveries, info.jacobi_fallback_solves
        );
        assert!(st.converged);
        assert!(info.recoveries >= 1);
        if info.jacobi_fallback_solves > 0 {
            assert!(!SolverBackend::warnings(&s).is_empty());
        }
    }

    /// An rtol below the FP64 residual floor stops after a pass that fails
    /// to halve the true residual, not at max_it.
    #[test]
    fn unreachable_rtol_stops_early() {
        let (g, ke0, frozen, fixed, scale, b) = problem();
        let mut s = GmgPcg32::with_config(small_levels());
        s.setup(&g, &frozen, &fixed, &ke0).unwrap();
        s.update(&scale).unwrap();
        let mut x = vec![0.0; g.dofs()];
        let st = s.solve(&b, &mut x, 1e-30, 5000).unwrap();
        eprintln!("rtol 1e-30: {st:?}");
        assert!(!st.converged && st.iterations < 1000, "{st:?}");
        assert!(st.relative_residual < 1e-10);
    }
}
