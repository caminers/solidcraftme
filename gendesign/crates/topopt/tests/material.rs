//! Material sources (Stage 3 M3): the datasheet rule, the kitchen-table beam
//! fit on synthetic data with a known modulus, and a spec that references the
//! tuned preset file.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use gendesign_topopt::material::{
    self, BeamInput, BeamOrientation, BeamPoint, Datasheet, MaterialSource, PLA_NOMINAL_V1,
};
use gendesign_topopt::problem;
use gendesign_topopt::spec::{MaterialSpec, Spec};
use serde_json::json;
use std::path::{Path, PathBuf};

fn fixture_dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs()
}

#[test]
fn datasheet_rule() {
    let base = Datasheet {
        e_xy_pa: 3.5e9,
        tensile_xy_pa: 60e6,
        e_z_pa: None,
        tensile_z_pa: None,
        nu: None,
        density_kg_m3: None,
        label: Some("Test PLA+".into()),
    };
    // No Z values: S_z = S_zshear = 0.5 S_xy, E_z = 0.85 E_xy.
    let mut w = Vec::new();
    let m = material::from_datasheet(&base, &mut w).unwrap();
    assert_eq!(m.source, MaterialSource::Datasheet);
    assert_eq!(m.s_xy_pa, 60e6);
    assert_eq!(m.s_z_pa, 30e6);
    assert_eq!(m.s_zshear_pa, 30e6);
    assert!(rel(m.e_z_pa, 0.85 * 3.5e9) < 1e-15);
    assert!(rel(m.g_xy_pa, 3.5e9 / 2.7) < 1e-15);
    assert_eq!(m.safety_factor, 4.0);
    assert_eq!(m.density_kg_m3, 1240.0);
    assert!(w[0].starts_with("MATERIAL_DATASHEET_Z"));
    m.validate().unwrap();
    // A datasheet "vertical" value above the knockdown is capped...
    let mut w = Vec::new();
    let m = material::from_datasheet(
        &Datasheet {
            tensile_z_pa: Some(45e6),
            e_z_pa: Some(3.2e9),
            ..base.clone()
        },
        &mut w,
    )
    .unwrap();
    assert_eq!(m.s_z_pa, 30e6);
    assert_eq!(m.e_z_pa, 3.2e9);
    assert!(w[0].contains("usually not interlayer tension"), "{w:?}");
    // ...and one below it is kept.
    let m = material::from_datasheet(
        &Datasheet {
            tensile_z_pa: Some(18e6),
            ..base.clone()
        },
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(m.s_z_pa, 18e6);
    assert_eq!(m.s_zshear_pa, 18e6);
    // Invalid values are refused.
    assert!(
        material::from_datasheet(
            &Datasheet {
                e_xy_pa: -1.0,
                ..base.clone()
            },
            &mut Vec::new()
        )
        .is_err()
    );
    // Through a spec, with a safety factor override; exactly one source.
    let spec = MaterialSpec {
        preset: None,
        datasheet: Some(base.clone()),
        file: None,
        safety_factor: Some(3.0),
    };
    let m = material::resolve(&spec, Path::new("."), &mut Vec::new()).unwrap();
    assert_eq!(m.safety_factor, 3.0);
    let both = MaterialSpec {
        preset: Some(PLA_NOMINAL_V1.into()),
        ..spec
    };
    let e = material::resolve(&both, Path::new("."), &mut Vec::new()).unwrap_err();
    assert!(e.starts_with("SPEC_MATERIAL_INVALID"), "{e}");
    // The built-in preset comes back unchanged.
    let m = material::resolve(&MaterialSpec::default(), Path::new("."), &mut Vec::new()).unwrap();
    assert_eq!(m, material::preset(PLA_NOMINAL_V1).unwrap());
}

/// delta = F L^3 / (3 E I) for a 100 x 10 x 3 mm beam.
fn beam(orientation: BeamOrientation, e_pa: f64, noise: &[f64]) -> BeamInput {
    let (l, w, t) = (100.0, 10.0, 3.0);
    let i = w * t * t * t / 12.0;
    let points = [2.0, 4.9, 9.8, 14.7]
        .iter()
        .zip(noise)
        .map(|(f, n)| BeamPoint {
            load_n: *f,
            deflection_mm: f * l * l * l / (3.0 * (e_pa / 1e6) * i) * (1.0 + n),
        })
        .collect();
    BeamInput {
        base: MaterialSpec::default(),
        orientation,
        length_mm: l,
        width_mm: w,
        thickness_mm: t,
        points,
        id: None,
        label: None,
    }
}

#[test]
fn tune_beam_recovers_a_known_modulus() {
    let pla = material::preset(PLA_NOMINAL_V1).unwrap();
    // Flat beam, softer than nominal: E_xy and G_xy scale, S_xy drops by the
    // same factor and S_z follows the knockdown rule.
    let m = material::tune_beam(
        &beam(BeamOrientation::Flat, 1.9e9, &[0.0; 4]),
        Path::new("."),
    )
    .unwrap();
    let t = m.tuning.as_ref().unwrap();
    let s = 1.9 / 2.3;
    assert_eq!(m.source, MaterialSource::KitchenTableTuned);
    assert_eq!(m.id, "pla-nominal-v1-tuned-flat");
    assert!(rel(m.e_xy_pa, 1.9e9) < 1e-12, "{}", m.e_xy_pa);
    assert!(rel(t.scale, s) < 1e-12);
    assert!(t.residual_rms_mm < 1e-12 && t.residual_relative < 1e-12);
    assert!(rel(m.g_xy_pa, pla.g_xy_pa * s) < 1e-12);
    // E_z and G_xz follow at the base ratio (never left above E_xy).
    assert!(rel(m.e_z_pa, pla.e_z_pa * s) < 1e-12);
    assert!(rel(m.g_xz_pa, pla.g_xz_pa * s) < 1e-12);
    assert!(
        t.warnings
            .iter()
            .any(|w| w.starts_with("TUNE_Z_SCALED_WITH_XY"))
    );
    assert!(
        t.warnings
            .iter()
            .any(|w| w.starts_with("TUNE_ALLOWABLES_FINAL"))
    );
    assert!(rel(m.s_xy_pa, 40e6 * s) < 1e-12);
    assert!(rel(m.s_z_pa, 0.5 * 40e6 * s) < 1e-12);
    assert!(t.strength_scaled);
    // Upright beam, stiffer than nominal E_z: E_z and G_xz rise, strengths
    // are never raised.
    let m = material::tune_beam(
        &beam(BeamOrientation::Upright, 2.2e9, &[0.0; 4]),
        Path::new("."),
    )
    .unwrap();
    assert!(rel(m.e_z_pa, 2.2e9) < 1e-12);
    assert!(rel(m.g_xz_pa, pla.g_xz_pa * 2.2e9 / pla.e_z_pa) < 1e-12);
    assert_eq!(m.e_xy_pa, pla.e_xy_pa);
    assert_eq!((m.s_xy_pa, m.s_z_pa, m.s_zshear_pa), (40e6, 20e6, 20e6));
    assert!(!m.tuning.as_ref().unwrap().strength_scaled);
    // With +-1% measurement noise the fit stays within 1% and reports the
    // residual.
    let m = material::tune_beam(
        &beam(BeamOrientation::Flat, 2.1e9, &[0.01, -0.01, 0.01, -0.01]),
        Path::new("."),
    )
    .unwrap();
    let t = m.tuning.as_ref().unwrap();
    assert!(rel(m.e_xy_pa, 2.1e9) < 0.01, "{}", m.e_xy_pa);
    assert!(
        t.residual_relative > 1e-3 && t.residual_relative < 0.02,
        "{}",
        t.residual_relative
    );
    // One point is not a fit.
    let mut one = beam(BeamOrientation::Flat, 2.1e9, &[0.0; 4]);
    one.points.truncate(1);
    assert!(material::tune_beam(&one, Path::new(".")).is_err());
}

#[test]
fn spec_references_a_tuned_preset_file() {
    let dir = fixture_dir("material_file");
    let input = dir.join("beam.json");
    std::fs::write(
        &input,
        serde_json::to_string(&beam(BeamOrientation::Flat, 1.9e9, &[0.0; 4])).unwrap(),
    )
    .unwrap();
    let out = dir.join("tuned.json");
    material::tune_beam_cli(&[
        "--input".into(),
        input.display().to_string(),
        "--out".into(),
        out.display().to_string(),
    ])
    .unwrap();
    let tuned = material::read_preset_file(&out).unwrap();
    assert!(rel(tuned.e_xy_pa, 1.9e9) < 1e-12);
    let spec: Spec = serde_json::from_value(json!({
        "name": "plate",
        "design_space": [{"name": "d", "min": [0, 0, 0], "max": [8, 4, 4]}],
        "preserve": [{"name": "p", "min": [0, 0, 0], "max": [1, 4, 4]},
                     {"name": "q", "min": [7, 0, 0], "max": [8, 4, 4]}],
        "regions": {
            "fix": {"min": [0, 0, 0], "max": [0, 4, 4]},
            "tip": {"min": [8, 0, 0], "max": [8, 4, 4]}
        },
        "load_cases": [{"name": "c", "loads": [{"region": "tip", "force_n": [0, 0, -1]}],
                        "supports": [{"region": "fix"}]}],
        "material": {"file": "tuned.json", "safety_factor": 5},
        "voxel_mm": 1.0,
        "volume_fraction": 0.5
    }))
    .unwrap();
    let (_, setup) = problem::build_in(&spec, &dir).unwrap();
    assert_eq!(setup.material.e_xy_pa, tuned.e_xy_pa);
    assert_eq!(setup.material.safety_factor, 5.0);
    assert_eq!(setup.material.source, MaterialSource::KitchenTableTuned);
    // A missing file is a clear error.
    let e = problem::build_in(&spec, Path::new("."))
        .err()
        .expect("missing file accepted");
    assert!(e.starts_with("MATERIAL_FILE_READ"), "{e}");
}
