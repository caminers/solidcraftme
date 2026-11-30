//! Stage 3 density-based topology optimization on a structured voxel grid in
//! the printer frame (Z = build direction). See docs/stage-3-plan.md.
//!
//! M1 scope: box-domain specs, a matrix-free Hex8 operator, Jacobi-PCG behind
//! [`solver::SolverBackend`], SIMP + density filter + Heaviside projection +
//! OC, frozen masks, box/plane selectors, VTI output and a blocky voxel STL.
//! M1b adds the CPU geometric multigrid PCG backend ([`gmg`]). M2 adds mesh
//! bodies: [`intake`], [`classify_mesh`], [`selector`], [`exact`], and the exact
//! output stage in [`mtet`] and [`exact_output`]. M5 adds the overhang filter
//! ([`am_filter`]), the orientation sweep and the variants gallery ([`sweep`]).
//! Results are F0/F1-nominal and are never labelled calibrated.
#![forbid(unsafe_code)]

pub mod am_filter;
pub mod banded;
pub mod bc;
pub mod boundary;
pub mod check;
pub mod classify;
pub mod classify_mesh;
pub mod cuda;
pub mod exact;
pub mod exact_output;
pub mod extract;
pub mod filter;
pub mod generation;
pub mod gmg;
pub mod grid;
pub mod intake;
pub mod ke;
pub mod material;
pub mod mtet;
pub mod oc;
pub mod operator;
pub mod optimize;
pub mod par;
pub mod printability;
pub mod problem;
pub mod projection;
pub mod reactions;
pub mod render;
pub mod report;
pub mod run;
pub mod selector;
pub mod solver;
pub mod spec;
pub mod strength;
pub mod sweep;
pub mod vti;
pub mod worker;

/// Build a rayon pool with exactly `threads` workers (0 = all cores).
pub fn thread_pool(threads: usize) -> Result<rayon::ThreadPool, String> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|e| format!("THREAD_POOL: {e}"))
}
