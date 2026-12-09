//! Material presets in the printer frame (Z = build direction).
//!
//! Three sources (SPEC.md "Material"): the built-in published-nominal preset
//! (`pla-nominal-v1`), a datasheet entered in the spec ([`from_datasheet`]),
//! and a preset file written by `material-tune-beam`
//! ([`tune_beam`], labelled `kitchen_table_tuned`). [`resolve`] turns a spec's
//! `material` into the preset the optimizer and the strength check use.

use crate::{Matrix6, OrthotropicElastic};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialSource {
    Datasheet,
    PublishedNominal,
    KitchenTableTuned,
}

/// Transversely isotropic solid-print material. Axes 1, 2 are printer X, Y
/// (in-plane) and axis 3 is printer Z (interlayer). Moduli and strengths in Pa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialPreset {
    pub id: String,
    pub label: String,
    pub source: MaterialSource,
    pub e_xy_pa: f64,
    pub e_z_pa: f64,
    /// In-plane Poisson ratio (stress along X, contraction along Y).
    pub nu_xy: f64,
    /// Stress along X (or Y), contraction along Z.
    pub nu_xz: f64,
    pub g_xy_pa: f64,
    pub g_xz_pa: f64,
    pub s_xy_pa: f64,
    pub s_xy_comp_pa: Option<f64>,
    pub s_z_pa: f64,
    pub s_zshear_pa: f64,
    pub z_knockdown: f64,
    pub safety_factor: f64,
    pub density_kg_m3: f64,
    pub basis: String,
    /// The beam fit of a `kitchen_table_tuned` preset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tuning: Option<BeamTuning>,
}

/// The print the numbers assume. Printed in every report.
pub const SOLID_PRINT_ASSUMPTION: &str = "Material assumption: solid print (100% infill, 4 walls, \
0.2 mm layers, 0.4 mm nozzle). The stiffness and strength values are for solid printed plastic; \
sparse infill invalidates the numbers.";

/// Interlayer knockdown of the datasheet rule `S_z = min(datasheet Z, k S_xy)`.
pub const Z_KNOCKDOWN: f64 = 0.5;
/// `E_z = this * E_xy` when a datasheet gives no Z modulus.
pub const E_Z_RATIO: f64 = 0.85;
pub const DEFAULT_NU: f64 = 0.35;
pub const DEFAULT_SAFETY_FACTOR: f64 = 4.0;
pub const DEFAULT_DENSITY_KG_M3: f64 = 1240.0;

pub const PLA_NOMINAL_V1: &str = "pla-nominal-v1";

/// Names of the built-in presets.
pub fn preset_ids() -> &'static [&'static str] {
    &[PLA_NOMINAL_V1]
}

/// Built-in preset by id.
pub fn preset(id: &str) -> Option<MaterialPreset> {
    match id {
        PLA_NOMINAL_V1 => {
            let e_xy = 2.3e9;
            let e_z = 0.85 * e_xy;
            let nu = 0.35;
            let s_xy = 40e6;
            Some(MaterialPreset {
                id: PLA_NOMINAL_V1.into(),
                label: "PLA, published nominal (F0/F1-nominal, not calibrated)".into(),
                source: MaterialSource::PublishedNominal,
                e_xy_pa: e_xy,
                e_z_pa: e_z,
                nu_xy: nu,
                nu_xz: nu,
                g_xy_pa: e_xy / (2.0 * (1.0 + nu)),
                g_xz_pa: e_z / (2.0 * (1.0 + nu)),
                s_xy_pa: s_xy,
                s_xy_comp_pa: None,
                s_z_pa: 0.5 * s_xy,
                s_zshear_pa: 0.5 * s_xy,
                z_knockdown: 0.5,
                safety_factor: 4.0,
                density_kg_m3: 1240.0,
                basis: "E_xy 2.3 GPa (Prusament PLA TDS, printed); E_z = 0.85 E_xy nominal; \
                        nu 0.35, G = E/(2(1+nu)); S_xy 40 MPa (conservative vs TDS 51 MPa); \
                        S_z = S_zshear = 0.5 S_xy; SF 4; 1.24 g/cm3. Solid print assumed."
                    .into(),
                tuning: None,
            })
        }
        _ => None,
    }
}

/// `material.datasheet` in a spec: what a filament datasheet gives. Pa and
/// kg/m^3. Only the XY (in-plane) modulus and tensile strength are required.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Datasheet {
    pub e_xy_pa: f64,
    pub tensile_xy_pa: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e_z_pa: Option<f64>,
    /// A datasheet "Z", "vertical" or "XZ" tensile value. Usually not true
    /// interlayer tension; the rule caps it at `Z_KNOCKDOWN * tensile_xy_pa`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tensile_z_pa: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nu: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density_kg_m3: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// The datasheet rule: S_xy = datasheet XY tensile; S_z = S_zshear =
/// min(datasheet Z, 0.5 S_xy); E_z = datasheet Z modulus or 0.85 E_xy;
/// G = E / (2 (1 + nu)), nu default 0.35; SF 4; density default 1240 kg/m^3.
pub fn from_datasheet(d: &Datasheet, warnings: &mut Vec<String>) -> Result<MaterialPreset, String> {
    let bad = |f: &str| {
        Err(format!(
            "SPEC_MATERIAL_INVALID: datasheet.{f} must be finite and > 0"
        ))
    };
    if !positive(d.e_xy_pa) {
        return bad("e_xy_pa");
    }
    if !positive(d.tensile_xy_pa) {
        return bad("tensile_xy_pa");
    }
    for (f, v) in [
        ("e_z_pa", d.e_z_pa),
        ("tensile_z_pa", d.tensile_z_pa),
        ("density_kg_m3", d.density_kg_m3),
    ] {
        if let Some(v) = v
            && !positive(v)
        {
            return bad(f);
        }
    }
    let nu = d.nu.unwrap_or(DEFAULT_NU);
    if !(nu > 0.0 && nu < 0.5) {
        return Err(format!(
            "SPEC_MATERIAL_INVALID: datasheet.nu {nu} not in (0, 0.5)"
        ));
    }
    let e_xy = d.e_xy_pa;
    let e_z = d.e_z_pa.unwrap_or(E_Z_RATIO * e_xy);
    let s_xy = d.tensile_xy_pa;
    let cap = Z_KNOCKDOWN * s_xy;
    let s_z = d.tensile_z_pa.map_or(cap, |z| z.min(cap));
    match d.tensile_z_pa {
        Some(z) => warnings.push(format!(
            "MATERIAL_DATASHEET_Z: a datasheet \"vertical\", \"Z\" or \"XZ\" tensile value is \
             usually not interlayer tension (the test bar often has its layers along the load); \
             S_z = min({:.1} MPa, {Z_KNOCKDOWN} x S_xy = {:.1} MPa) = {:.1} MPa",
            z / 1e6,
            cap / 1e6,
            s_z / 1e6
        )),
        None => warnings.push(format!(
            "MATERIAL_DATASHEET_Z: no Z tensile value given; S_z = S_zshear = {Z_KNOCKDOWN} x S_xy \
             = {:.1} MPa",
            s_z / 1e6
        )),
    }
    let label = d
        .label
        .clone()
        .unwrap_or_else(|| "datasheet material".into());
    Ok(MaterialPreset {
        id: "datasheet".into(),
        label: format!("{label} (datasheet, not calibrated)"),
        source: MaterialSource::Datasheet,
        e_xy_pa: e_xy,
        e_z_pa: e_z,
        nu_xy: nu,
        nu_xz: nu,
        g_xy_pa: e_xy / (2.0 * (1.0 + nu)),
        g_xz_pa: e_z / (2.0 * (1.0 + nu)),
        s_xy_pa: s_xy,
        s_xy_comp_pa: None,
        s_z_pa: s_z,
        s_zshear_pa: s_z,
        z_knockdown: Z_KNOCKDOWN,
        safety_factor: DEFAULT_SAFETY_FACTOR,
        density_kg_m3: d.density_kg_m3.unwrap_or(DEFAULT_DENSITY_KG_M3),
        basis: format!(
            "Datasheet: E_xy {:.3} GPa, tensile XY {:.1} MPa{}{}; S_z = S_zshear = min(datasheet Z, \
             {Z_KNOCKDOWN} S_xy); nu {nu}, G = E/(2(1+nu)); SF {DEFAULT_SAFETY_FACTOR}. Solid print \
             assumed.",
            e_xy / 1e9,
            s_xy / 1e6,
            d.e_z_pa
                .map(|v| format!(", E_z {:.3} GPa", v / 1e9))
                .unwrap_or_else(|| format!(", E_z = {E_Z_RATIO} E_xy")),
            d.tensile_z_pa
                .map(|v| format!(", tensile Z {:.1} MPa", v / 1e6))
                .unwrap_or_default()
        ),
        tuning: None,
    })
}

/// A preset file (`material: {"file": ...}`, as `material-tune-beam` writes).
pub fn read_preset_file(path: &Path) -> Result<MaterialPreset, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("MATERIAL_FILE_READ {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("MATERIAL_FILE_PARSE {}: {e}", path.display()))
}

/// A spec's `material`: exactly one of `preset`, `datasheet` or `file`
/// (relative to `base_dir`), then the optional `safety_factor` (1-10).
/// Every preset is checked (positive values, SPD stiffness), and the interlayer
/// rule S_z, S_zshear <= z_knockdown S_xy is applied with a warning if a file
/// breaks it. Built-in presets already satisfy it and come back unchanged.
pub fn resolve(
    spec: &MaterialSpec,
    base_dir: &Path,
    warnings: &mut Vec<String>,
) -> Result<MaterialPreset, String> {
    let mut m = match (&spec.preset, &spec.datasheet, &spec.file) {
        (Some(id), None, None) => preset(id).ok_or_else(|| {
            format!(
                "SPEC_MATERIAL_UNKNOWN: {id} (built-in presets: {})",
                preset_ids().join(", ")
            )
        })?,
        (None, Some(d), None) => from_datasheet(d, warnings)?,
        (None, None, Some(f)) => {
            let mut m = read_preset_file(&base_dir.join(f))?;
            let cap = m.z_knockdown * m.s_xy_pa;
            if m.s_z_pa > cap || m.s_zshear_pa > cap {
                warnings.push(format!(
                    "MATERIAL_S_Z_CAPPED [{f}]: S_z {:.1} MPa / S_zshear {:.1} MPa above \
                     z_knockdown {} x S_xy = {:.1} MPa; capped",
                    m.s_z_pa / 1e6,
                    m.s_zshear_pa / 1e6,
                    m.z_knockdown,
                    cap / 1e6
                ));
                m.s_z_pa = m.s_z_pa.min(cap);
                m.s_zshear_pa = m.s_zshear_pa.min(cap);
            }
            m
        }
        _ => {
            return Err(
                "SPEC_MATERIAL_INVALID: give exactly one of material.preset, material.datasheet \
                 or material.file"
                    .into(),
            );
        }
    };
    if let Some(sf) = spec.safety_factor {
        if !(1.0..=10.0).contains(&sf) {
            return Err("SPEC_SAFETY_FACTOR_INVALID".into());
        }
        m.safety_factor = sf;
    }
    m.validate()?;
    Ok(m)
}

/// How the tuning beam was printed and loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BeamOrientation {
    /// Printed lying flat (length and width in XY, thickness along Z), loaded
    /// across its thickness: bending stress along the layers, so it measures
    /// E_xy (and scales G_xy).
    Flat,
    /// Printed standing (length along Z), loaded across its thickness: bending
    /// stress across the layers, so it measures E_z (and scales G_xz).
    Upright,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeamPoint {
    pub load_n: f64,
    pub deflection_mm: f64,
}

/// `material-tune-beam --input FILE`: a cantilever clamped at one end with a
/// weight hung `length_mm` from the clamp edge; `thickness_mm` is the beam
/// depth along the load, `width_mm` across it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeamInput {
    /// The preset being tuned (`{"preset"}`, `{"datasheet"}` or `{"file"}`,
    /// the file relative to the input); default `pla-nominal-v1`.
    #[serde(default)]
    pub base: MaterialSpec,
    pub orientation: BeamOrientation,
    pub length_mm: f64,
    pub width_mm: f64,
    pub thickness_mm: f64,
    /// (load, deflection at the load point) pairs, deflection measured from
    /// the unloaded position.
    pub points: Vec<BeamPoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// The fit record kept in a `kitchen_table_tuned` preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeamTuning {
    pub base_id: String,
    pub orientation: BeamOrientation,
    pub length_mm: f64,
    pub width_mm: f64,
    pub thickness_mm: f64,
    pub points: Vec<BeamPoint>,
    /// I = w t^3 / 12.
    pub second_moment_mm4: f64,
    /// Fitted delta / F (least squares through the origin).
    pub compliance_mm_per_n: f64,
    pub base_modulus_pa: f64,
    /// E = L^3 / (3 I (delta/F)).
    pub fitted_modulus_pa: f64,
    /// fitted / base modulus (applied to E and G of the tuned axis).
    pub scale: f64,
    /// sqrt(mean (delta_i - c F_i)^2).
    pub residual_rms_mm: f64,
    /// residual_rms / sqrt(mean delta_i^2).
    pub residual_relative: f64,
    pub max_residual_mm: f64,
    /// Strength allowables scaled by `scale` (only when it is below 1).
    pub strength_scaled: bool,
    pub warnings: Vec<String>,
}

/// Fit E to the beam points and scale the base preset. Tuning may lower a
/// strength allowable (by the same factor as the modulus, when it drops) but
/// never raises one; the interlayer rule S_z <= z_knockdown S_xy is re-applied.
pub fn tune_beam(input: &BeamInput, base_dir: &Path) -> Result<MaterialPreset, String> {
    let mut base_warnings = Vec::new();
    let base = resolve(&input.base, base_dir, &mut base_warnings)?;
    let (l, w, t) = (input.length_mm, input.width_mm, input.thickness_mm);
    if !(positive(l) && positive(w) && positive(t)) {
        return Err("TUNE_BEAM_INVALID: length_mm, width_mm and thickness_mm must be > 0".into());
    }
    if input.points.len() < 2 {
        return Err("TUNE_BEAM_INVALID: need at least two (load_n, deflection_mm) points".into());
    }
    if input
        .points
        .iter()
        .any(|p| !(positive(p.load_n) && positive(p.deflection_mm)))
    {
        return Err("TUNE_BEAM_INVALID: every load_n and deflection_mm must be > 0".into());
    }
    let n = input.points.len() as f64;
    let sff: f64 = input.points.iter().map(|p| p.load_n * p.load_n).sum();
    let sfd: f64 = input
        .points
        .iter()
        .map(|p| p.load_n * p.deflection_mm)
        .sum();
    let c = sfd / sff;
    let i = w * t * t * t / 12.0;
    // N/mm^2 = MPa.
    let e_fit = l * l * l / (3.0 * i * c) * 1e6;
    let res: Vec<f64> = input
        .points
        .iter()
        .map(|p| p.deflection_mm - c * p.load_n)
        .collect();
    let rms = (res.iter().map(|r| r * r).sum::<f64>() / n).sqrt();
    let d_rms = (input
        .points
        .iter()
        .map(|p| p.deflection_mm * p.deflection_mm)
        .sum::<f64>()
        / n)
        .sqrt();
    let max_res = res.iter().fold(0.0f64, |a, r| a.max(r.abs()));
    let e_base = match input.orientation {
        BeamOrientation::Flat => base.e_xy_pa,
        BeamOrientation::Upright => base.e_z_pa,
    };
    let s = e_fit / e_base;
    let mut warnings = base_warnings;
    if input.points.len() < 3 {
        warnings.push("TUNE_FEW_POINTS: fewer than 3 points; the residual says little".into());
    }
    let max_d = input
        .points
        .iter()
        .fold(0.0f64, |a, p| a.max(p.deflection_mm));
    if max_d > 0.1 * l {
        warnings.push(format!(
            "TUNE_LARGE_DEFLECTION: {max_d:.2} mm is over 10% of the length; small-deflection \
             beam theory no longer holds"
        ));
    }
    if l < 10.0 * t {
        warnings.push(format!(
            "TUNE_SHORT_BEAM: length / thickness = {:.1} < 10; shear deflection and clamp \
             compliance make E read low",
            l / t
        ));
    }
    if rms > 0.05 * d_rms {
        warnings.push(format!(
            "TUNE_POOR_FIT: relative residual {:.3} > 0.05; check the clamp, the zero reading \
             and that the beam did not creep or yield",
            rms / d_rms
        ));
    }
    if !(0.5..=1.5).contains(&s) {
        warnings.push(format!(
            "TUNE_FAR_FROM_BASE: fitted modulus is {s:.2} x the base value; check the dimensions, \
             the clamp and the infill (the beam must be printed solid)"
        ));
    }
    let mut m = base.clone();
    let lower = s.min(1.0);
    match input.orientation {
        BeamOrientation::Flat => {
            m.e_xy_pa = e_fit;
            m.g_xy_pa *= s;
            m.s_xy_pa *= lower;
            m.s_xy_comp_pa = m.s_xy_comp_pa.map(|v| v * lower);
            // A softer print is softer across the layers too: keep the base
            // E_z / E_xy ratio when E drops (never raise E_z).
            if s < 1.0 {
                m.e_z_pa *= s;
                m.g_xz_pa *= s;
                warnings.push(format!(
                    "TUNE_Z_SCALED_WITH_XY: the flat beam measures E_xy only; E_z and G_xz were \
                     scaled by the same {s:.3} to keep the base ratio E_z / E_xy = {:.2} (E_z \
                     {:.3} GPa); tune an upright beam to measure E_z",
                    base.e_z_pa / base.e_xy_pa,
                    m.e_z_pa / 1e9
                ));
            }
        }
        BeamOrientation::Upright => {
            m.e_z_pa = e_fit;
            m.g_xz_pa *= s;
            m.s_z_pa *= lower;
            m.s_zshear_pa *= lower;
        }
    }
    if m.e_z_pa > m.e_xy_pa {
        warnings.push(format!(
            "TUNE_E_Z_ABOVE_E_XY: E_z {:.3} GPa > E_xy {:.3} GPa; a printed part is rarely stiffer \
             across its layers, so check the beam and its orientation",
            m.e_z_pa / 1e9,
            m.e_xy_pa / 1e9
        ));
    }
    let cap = m.z_knockdown * m.s_xy_pa;
    m.s_z_pa = m.s_z_pa.min(cap);
    m.s_zshear_pa = m.s_zshear_pa.min(cap);
    if m.s_z_pa != base.s_z_pa || m.s_xy_pa != base.s_xy_pa {
        warnings.push(format!(
            "TUNE_ALLOWABLES_FINAL: after tuning S_xy = {:.1} MPa, S_z = {:.1} MPa, S_zshear = \
             {:.1} MPa (any base-material note above gives the values before tuning)",
            m.s_xy_pa / 1e6,
            m.s_z_pa / 1e6,
            m.s_zshear_pa / 1e6
        ));
    }
    let orient = match input.orientation {
        BeamOrientation::Flat => "flat",
        BeamOrientation::Upright => "upright",
    };
    m.id = input
        .id
        .clone()
        .unwrap_or_else(|| format!("{}-tuned-{orient}", base.id));
    m.label = input.label.clone().unwrap_or_else(|| {
        format!(
            "{} (kitchen_table_tuned, {orient} beam: E {:.3} GPa)",
            base.label,
            e_fit / 1e9
        )
    });
    m.source = MaterialSource::KitchenTableTuned;
    m.basis = format!(
        "{} Tuned by a {orient} cantilever (L {l} mm, w {w} mm, t {t} mm, {} points): \
         delta = F L^3 / (3 E I) fitted through the origin, E {:.3} GPa = {s:.3} x base, relative \
         residual {:.4}; {}.",
        base.basis,
        input.points.len(),
        e_fit / 1e9,
        rms / d_rms,
        if s < 1.0 {
            "strength allowables of that axis scaled by the same factor"
        } else {
            "strength allowables not raised"
        }
    );
    m.tuning = Some(BeamTuning {
        base_id: base.id.clone(),
        orientation: input.orientation,
        length_mm: l,
        width_mm: w,
        thickness_mm: t,
        points: input.points.clone(),
        second_moment_mm4: i,
        compliance_mm_per_n: c,
        base_modulus_pa: e_base,
        fitted_modulus_pa: e_fit,
        scale: s,
        residual_rms_mm: rms,
        residual_relative: rms / d_rms,
        max_residual_mm: max_res,
        strength_scaled: s < 1.0,
        warnings,
    });
    m.validate()
        .map_err(|e| format!("TUNE_BEAM_RESULT_INVALID: {e}"))?;
    Ok(m)
}

pub fn tune_beam_usage() -> &'static str {
    "usage: gendesign material-tune-beam --input BEAM_JSON --out PRESET_JSON  (fits E from \
     cantilever (load N, deflection mm) pairs, delta = F L^3 / (3 E I); writes a \
     kitchen_table_tuned preset that a spec uses as \"material\": {\"file\": \"PRESET_JSON\"}; \
     see crates/topopt/SPEC.md)"
}

/// `gendesign material-tune-beam --input FILE --out FILE`.
pub fn tune_beam_cli(args: &[String]) -> Result<(), String> {
    let (mut input, mut out) = (None, None);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--input" => input = args.get(i + 1).cloned(),
            "--out" => out = args.get(i + 1).cloned(),
            _ => return Err(tune_beam_usage().into()),
        }
        i += 2;
    }
    let (Some(input), Some(out)) = (input, out) else {
        return Err(tune_beam_usage().into());
    };
    let path = Path::new(&input);
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("TUNE_BEAM_READ {}: {e}", path.display()))?;
    let beam: BeamInput =
        serde_json::from_str(&text).map_err(|e| format!("TUNE_BEAM_PARSE: {e}"))?;
    let base_dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let m = tune_beam(&beam, base_dir)?;
    let text = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
    std::fs::write(&out, text + "\n").map_err(|e| format!("TUNE_BEAM_WRITE {out}: {e}"))?;
    let Some(t) = &m.tuning else {
        return Err("TUNE_BEAM_RESULT_INVALID: no tuning record".into());
    };
    println!(
        "{}: E {:.3} GPa ({:.3} x base {:.3} GPa), fit residual {:.4} mm rms ({:.2}% of the \
         deflections, max {:.4} mm) over {} points; {}; S_xy {:.1} MPa, S_z {:.1} MPa. Wrote {out}. \
         {}",
        m.id,
        t.fitted_modulus_pa / 1e9,
        t.scale,
        t.base_modulus_pa / 1e9,
        t.residual_rms_mm,
        100.0 * t.residual_relative,
        t.max_residual_mm,
        t.points.len(),
        if t.strength_scaled {
            "strength allowables lowered by the same factor"
        } else {
            "strength allowables unchanged (tuning never raises them)"
        },
        m.s_xy_pa / 1e6,
        m.s_z_pa / 1e6,
        SOLID_PRINT_ASSUMPTION
    );
    for w in &t.warnings {
        eprintln!("warning: {w}");
    }
    Ok(())
}

impl MaterialPreset {
    /// The Stage 2 orthotropic material with identity material axes (the voxels
    /// are already in the printer frame). `poisson_ratios` follow the
    /// [nu12, nu23, nu31] convention; nu31 = nu13 * E3 / E1 by reciprocity.
    pub fn orthotropic(&self) -> OrthotropicElastic {
        OrthotropicElastic {
            young_moduli_pa: [self.e_xy_pa, self.e_xy_pa, self.e_z_pa],
            shear_moduli_pa: [self.g_xy_pa, self.g_xz_pa, self.g_xz_pa],
            poisson_ratios: [
                self.nu_xy,
                self.nu_xz,
                self.nu_xz * self.e_z_pa / self.e_xy_pa,
            ],
            material_to_part: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    /// Positive finite moduli, strengths, density and SF; Poisson ratios that
    /// give an SPD stiffness.
    pub fn validate(&self) -> Result<(), String> {
        let named = [
            ("e_xy_pa", self.e_xy_pa),
            ("e_z_pa", self.e_z_pa),
            ("g_xy_pa", self.g_xy_pa),
            ("g_xz_pa", self.g_xz_pa),
            ("s_xy_pa", self.s_xy_pa),
            ("s_z_pa", self.s_z_pa),
            ("s_zshear_pa", self.s_zshear_pa),
            ("z_knockdown", self.z_knockdown),
            ("safety_factor", self.safety_factor),
            ("density_kg_m3", self.density_kg_m3),
        ];
        for (f, v) in named {
            if !positive(v) {
                return Err(format!("MATERIAL_INVALID [{}]: {f} = {v}", self.id));
            }
        }
        if let Some(v) = self.s_xy_comp_pa
            && !positive(v)
        {
            return Err(format!(
                "MATERIAL_INVALID [{}]: s_xy_comp_pa = {v}",
                self.id
            ));
        }
        self.stiffness()
            .map(|_| ())
            .map_err(|e| format!("MATERIAL_INVALID [{}]: stiffness not SPD ({e})", self.id))
    }

    /// 6x6 stiffness in engineering Voigt order [xx, yy, zz, xy, yz, zx].
    pub fn stiffness(&self) -> Result<Matrix6, String> {
        self.orthotropic().part_stiffness()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn pla_preset_is_spd_and_transversely_isotropic() {
        let m = preset(PLA_NOMINAL_V1).unwrap();
        let c = m.stiffness().unwrap();
        assert!((c[0][0] - c[1][1]).abs() < 1e-3 * c[0][0]);
        assert!(c[2][2] < c[0][0]);
        assert!((c[4][4] - c[5][5]).abs() < 1e-6 * c[4][4]);
        // Uniaxial Z stress gives E_z.
        let s = m.orthotropic();
        assert!((s.young_moduli_pa[2] / s.young_moduli_pa[0] - 0.85).abs() < 1e-12);
        assert!(preset("nope").is_none());
    }
}

/// `material`: exactly one of `preset` (a built-in id), `datasheet` (values
/// from a filament datasheet, see [`from_datasheet`]) or
/// `file` (a preset JSON such as `material-tune-beam` writes, relative to the
/// spec), plus an optional safety factor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datasheet: Option<Datasheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_factor: Option<f64>,
}

impl Default for MaterialSpec {
    fn default() -> Self {
        Self {
            preset: Some(PLA_NOMINAL_V1.into()),
            datasheet: None,
            file: None,
            safety_factor: None,
        }
    }
}
