//! M12 Physical Photometry, Kelvin Color Temperature, IES Profiles, World-Locked CSM,
//! Omnidirectional Point Shadow Math, and Budget-Driven Multi-Light Shadow Allocation.
//!
//! Shared identically across `raster_pbr`, `pathtrace`, `vfx`, and `diagnostics` so both
//! rendering backends consume the exact same physical light units and attenuation semantics.

use crate::diagnostics::{LightDiagnosticReport, ShadowBudgetReport};
use crate::math::EvaluatedCamera;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use std::f32::consts::PI;
use std::path::Path;
use vstruc_core::{Light3dSpec, Quality3dPreset};

/// Unified photometric scene-referred calibration scale:
/// `1.0 scene_unit = 10.0 lux` (equivalently `10.0 cd` at 1 m, or `10.0 cd/m²` for AreaRect).
/// Calibrated so real-world indoor lamps (`lumens: 800`) and spots (`lumens: 1200`) land cleanly
/// in AgX mid-high tones at `exposure_ev = 0.0`, while maintaining exact SI relative ratios.
pub const PHOTOMETRIC_LUX_PER_SCENE_UNIT: f32 = 10.0;
pub const SCENE_UNITS_PER_LUX: f32 = 1.0 / PHOTOMETRIC_LUX_PER_SCENE_UNIT;

pub const MAX_CSM_CASCADES: usize = 3;
pub const MAX_LOCAL_SHADOWS: usize = 8;
pub const MAX_POINT_SHADOWS: usize = 4;
pub const MAX_IES_PROFILES: usize = 8;
pub const IES_LUT_BINS: usize = 64;

/// GPU uniform buffer storing up to `MAX_IES_PROFILES` 1D vertical-angle candela LUTs
/// (`64` floats = `16 × vec4<f32>` per profile, indexed by `theta / PI` where `0 = nadir/-Y or spot axis`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct IesLutBufferGpu {
    pub profiles: [[[f32; 4]; IES_LUT_BINS / 4]; MAX_IES_PROFILES],
}

impl Default for IesLutBufferGpu {
    fn default() -> Self {
        Self {
            profiles: [[[1.0; 4]; IES_LUT_BINS / 4]; MAX_IES_PROFILES],
        }
    }
}

/// Evaluates correlated blackbody color temperature in Kelvin `[1500..20000]` to linear sRGB,
/// normalized so `6500K` (D65 daylight) maps cleanly to `[1.0, 1.0, 1.0]`.
pub fn kelvin_to_linear_rgb(kelvin: f32) -> [f32; 3] {
    fn raw_srgb(k: f32) -> [f32; 3] {
        let t = k.clamp(1500.0, 20000.0) / 100.0;
        let r = if t <= 66.0 {
            1.0
        } else {
            (329.69873 * (t - 60.0).powf(-0.13320476) / 255.0).clamp(0.0, 1.0)
        };
        let g = if t <= 66.0 {
            ((99.4708 * t.ln() - 161.11957) / 255.0).clamp(0.0, 1.0)
        } else {
            (288.12216 * (t - 60.0).powf(-0.07551485) / 255.0).clamp(0.0, 1.0)
        };
        let b = if t >= 66.0 {
            1.0
        } else if t <= 19.0 {
            0.0
        } else {
            ((138.51773 * (t - 10.0).ln() - 305.0448) / 255.0).clamp(0.0, 1.0)
        };
        [r, g, b]
    }

    fn srgb_to_linear(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    let s = raw_srgb(kelvin);
    let d65 = raw_srgb(6500.0);
    let mut lin = [
        srgb_to_linear(s[0]) / srgb_to_linear(d65[0]).max(1e-4),
        srgb_to_linear(s[1]) / srgb_to_linear(d65[1]).max(1e-4),
        srgb_to_linear(s[2]) / srgb_to_linear(d65[2]).max(1e-4),
    ];
    // Preserve luminance-neutral chromaticity normalization (max channel <= 1.0 when warm/cool)
    let lum = (0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]).max(1e-4);
    lin[0] /= lum;
    lin[1] /= lum;
    lin[2] /= lum;
    lin
}

/// Evaluates built-in architectural IES photometric distributions or parses an IESNA LM-63 `.ies` file
/// into a normalized 64-bin 1D vertical-angle LUT over `theta ∈ [0°, 180°]` (where `0°` is nadir `-Y` / spot axis).
pub fn load_ies_profile_lut(profile: &str, base_dir: &Path) -> ([f32; IES_LUT_BINS], String) {
    let key = profile.trim().to_ascii_lowercase();
    let mut lut = [1.0f32; IES_LUT_BINS];

    let builtin = match key.as_str() {
        "downlight_narrow" => {
            for (i, v) in lut.iter_mut().enumerate() {
                let deg = (i as f32 / (IES_LUT_BINS - 1) as f32) * 180.0;
                // Crisp 24° architectural beam with soft cosine-power skirt & slight scallop ring
                let c = (deg.to_radians()).cos().max(0.0);
                let core = c.powf(14.0);
                let skirt = (1.0 - ((deg - 24.0) / 14.0).powi(2)).max(0.0) * 0.22;
                *v = (core + skirt).clamp(0.0, 1.0);
            }
            Some("builtin:downlight_narrow")
        }
        "downlight_wide" => {
            for (i, v) in lut.iter_mut().enumerate() {
                let deg = (i as f32 / (IES_LUT_BINS - 1) as f32) * 180.0;
                let c = (deg.to_radians()).cos().max(0.0);
                let core = c.powf(3.2);
                let cutoff = 1.0 - smoothstep_f32(52.0, 74.0, deg);
                *v = (core * cutoff).clamp(0.0, 1.0);
            }
            Some("builtin:downlight_wide")
        }
        "wall_washer" => {
            for (i, v) in lut.iter_mut().enumerate() {
                let deg = (i as f32 / (IES_LUT_BINS - 1) as f32) * 180.0;
                // Classic asymmetric gallery wall-washer dual-lobe scallop
                let main_lobe = (-((deg - 32.0) / 21.0).powi(2)).exp();
                let nadir_fill = (-((deg - 6.0) / 18.0).powi(2)).exp() * 0.52;
                let upper_cutoff = 1.0 - smoothstep_f32(68.0, 88.0, deg);
                *v = ((main_lobe + nadir_fill) * upper_cutoff).clamp(0.0, 1.0);
            }
            Some("builtin:wall_washer")
        }
        "street_cobra" => {
            for (i, v) in lut.iter_mut().enumerate() {
                let deg = (i as f32 / (IES_LUT_BINS - 1) as f32) * 180.0;
                // Batwing roadway luminaire: peaks around 45°–58° off nadir, sharp cutoff above 78°
                let batwing = (-((deg - 48.0) / 22.0).powi(2)).exp();
                let center = (-((deg) / 36.0).powi(2)).exp() * 0.58;
                let cutoff = 1.0 - smoothstep_f32(72.0, 84.0, deg);
                *v = ((batwing + center) * cutoff).clamp(0.0, 1.0);
            }
            Some("builtin:street_cobra")
        }
        "pendant_cone" => {
            for (i, v) in lut.iter_mut().enumerate() {
                let deg = (i as f32 / (IES_LUT_BINS - 1) as f32) * 180.0;
                // Metal pendant shade: strong downward cone + subtle top-vent uplight halo
                let down = (1.0 - smoothstep_f32(46.0, 64.0, deg))
                    * (0.75 + 0.25 * deg.to_radians().cos().max(0.0));
                let vent = smoothstep_f32(138.0, 165.0, deg) * 0.24;
                *v = (down + vent).clamp(0.0, 1.0);
            }
            Some("builtin:pendant_cone")
        }
        _ => None,
    };

    if let Some(tag) = builtin {
        normalize_ies_lut(&mut lut);
        return (lut, tag.to_string());
    }

    // Attempt to parse an external IESNA LM-63 .ies file relative to base_dir
    let p = Path::new(profile);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(p)
    };
    if let Ok(text) = std::fs::read_to_string(&abs) {
        if let Some(parsed) = parse_ies_lm63(&text) {
            return (parsed, format!("file:{}", profile));
        }
    }

    ([1.0; IES_LUT_BINS], format!("fallback_uniform:{profile}"))
}

fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn normalize_ies_lut(lut: &mut [f32; IES_LUT_BINS]) {
    let peak = lut.iter().copied().fold(0.0f32, f32::max);
    if peak > 1e-5 {
        for v in lut.iter_mut() {
            *v = (*v / peak).clamp(0.0, 1.0);
        }
    }
}

/// Minimal compliant IESNA LM-63-1995/2002 parser extracting vertical angles & averaged candela table.
pub fn parse_ies_lm63(text: &str) -> Option<[f32; IES_LUT_BINS]> {
    let mut lines = text.lines();
    let mut found_tilt = false;
    for line in lines.by_ref() {
        let trimmed = line.trim();
        if trimmed.to_ascii_uppercase().starts_with("TILT=") {
            found_tilt = true;
            if !trimmed.to_ascii_uppercase().contains("NONE") {
                // Skip 4 TILT=INCLUDE header lines if present
                for _ in 0..4 {
                    let _ = lines.next();
                }
            }
            break;
        }
    }
    if !found_tilt {
        return None;
    }

    let nums: Vec<f32> = lines
        .flat_map(|l| l.split_whitespace())
        .filter_map(|tok| tok.parse::<f32>().ok())
        .collect();
    // LM-63 numeric header: 10 fields + 3 ballast/wattage fields = 13 numbers before angle lists
    if nums.len() < 15 {
        return None;
    }
    let num_v = nums[3].round() as usize;
    let num_h = nums[4].round() as usize;
    if num_v < 2 || num_h < 1 {
        return None;
    }
    let v_start = 13usize;
    let h_start = v_start + num_v;
    let cd_start = h_start + num_h;
    if nums.len() < cd_start + num_v * num_h {
        return None;
    }

    let v_angles = &nums[v_start..h_start];
    let mut avg_cd = vec![0.0f32; num_v];
    for h in 0..num_h {
        let row = &nums[cd_start + h * num_v..cd_start + (h + 1) * num_v];
        for vi in 0..num_v {
            avg_cd[vi] += row[vi].max(0.0);
        }
    }
    for c in &mut avg_cd {
        *c /= num_h as f32;
    }

    let mut lut = [0.0f32; IES_LUT_BINS];
    for (bi, out) in lut.iter_mut().enumerate() {
        let deg = (bi as f32 / (IES_LUT_BINS - 1) as f32) * 180.0;
        if deg <= v_angles[0] {
            *out = avg_cd[0];
        } else if deg >= v_angles[num_v - 1] {
            // Outside declared vertical span (e.g. 0..90° hemisphere) falls off to 0
            *out = if v_angles[num_v - 1] < 175.0 {
                0.0
            } else {
                avg_cd[num_v - 1]
            };
        } else {
            let mut val = 0.0;
            for k in 0..num_v - 1 {
                if deg >= v_angles[k] && deg <= v_angles[k + 1] {
                    let span = (v_angles[k + 1] - v_angles[k]).max(1e-4);
                    let t = (deg - v_angles[k]) / span;
                    val = avg_cd[k] + (avg_cd[k + 1] - avg_cd[k]) * t;
                    break;
                }
            }
            *out = val;
        }
    }
    normalize_ies_lut(&mut lut);
    Some(lut)
}

/// Packs up to `MAX_IES_PROFILES` distinct IES profiles into a single uniform buffer.
pub struct IesTablePacker {
    entries: Vec<(String, [f32; IES_LUT_BINS])>,
}

impl Default for IesTablePacker {
    fn default() -> Self {
        Self::new()
    }
}

impl IesTablePacker {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn get_or_insert(&mut self, profile: &str, base_dir: &Path) -> (i32, String) {
        let (lut, tag) = load_ies_profile_lut(profile, base_dir);
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &tag) {
            return (pos as i32, tag);
        }
        if self.entries.len() >= MAX_IES_PROFILES {
            return (-1, format!("over_budget:{tag}"));
        }
        let idx = self.entries.len() as i32;
        self.entries.push((tag.clone(), lut));
        (idx, tag)
    }

    pub fn build_gpu_buffer(&self) -> IesLutBufferGpu {
        let mut buf = IesLutBufferGpu::default();
        for (pi, (_, lut)) in self.entries.iter().enumerate().take(MAX_IES_PROFILES) {
            for g in 0..(IES_LUT_BINS / 4) {
                buf.profiles[pi][g] = [lut[g * 4], lut[g * 4 + 1], lut[g * 4 + 2], lut[g * 4 + 3]];
            }
        }
        buf
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedLightKind {
    Directional,
    Point,
    Spot,
    AreaRect,
}

#[derive(Debug, Clone)]
pub struct ResolvedLight {
    pub index: usize,
    pub kind: ResolvedLightKind,
    pub pos: Vec3,
    pub dir: Vec3,
    pub u_axis_half: Vec3,
    pub v_axis_half: Vec3,
    pub width: f32,
    pub height: f32,
    pub linear_color: [f32; 3],
    pub scene_intensity: f32,
    pub range: f32,
    pub cos_inner: f32,
    pub cos_outer: f32,
    pub outer_rad: f32,
    pub radius_m: f32,
    /// When true, shaders use physical `dist^2 + radius^2`; when false (legacy unitless lights), keeps `dist^2 + 0.35`.
    pub use_physical_falloff: bool,
    pub angular_radius_rad: f32,
    pub cast_shadow: bool,
    pub shadow_priority: f32,
    pub ies_slot: i32,
    pub report: LightDiagnosticReport,
}

fn lerp_rgb(a: [f32; 3], b: Option<[f32; 3]>, t: f32) -> [f32; 3] {
    match b {
        Some(end) => {
            let p = t.clamp(0.0, 1.0);
            [
                a[0] + (end[0] - a[0]) * p,
                a[1] + (end[1] - a[1]) * p,
                a[2] + (end[2] - a[2]) * p,
            ]
        }
        None => a,
    }
}

fn eval_flicker(strength: f32, time_sec: f32, seed: f32) -> f32 {
    if strength <= 0.001 {
        return 1.0;
    }
    let s = (time_sec * 17.3 + seed).sin() * 0.5
        + (time_sec * 43.7 + seed * 1.7).sin() * 0.3
        + (time_sec * 97.1 + seed * 3.1).cos() * 0.2;
    let dip = if s < -0.58 { 0.35 } else { 1.0 + s * 0.12 };
    1.0 - strength.clamp(0.0, 1.0) * (1.0 - dip)
}

/// Resolves a declarative `Light3dSpec` into calibrated GPU-ready photometry and a diagnostic report.
pub fn resolve_light(
    light: &Light3dSpec,
    index: usize,
    progress: f32,
    time_sec: f32,
    lightning_flash: f32,
    base_dir: &Path,
    ies_packer: &mut IesTablePacker,
) -> ResolvedLight {
    match light {
        Light3dSpec::Directional {
            direction,
            color,
            intensity,
            lux,
            temperature_k,
            angular_diameter_deg,
            cast_shadow,
            shadow_priority,
        } => {
            let dir = Vec3::from_array(*direction).normalize_or(Vec3::NEG_Y);
            let temp_rgb = temperature_k
                .map(kelvin_to_linear_rgb)
                .unwrap_or([1.0, 1.0, 1.0]);
            let mut lin_col = [
                color[0] * temp_rgb[0],
                color[1] * temp_rgb[1],
                color[2] * temp_rgb[2],
            ];
            let (input_unit, input_val, phys_val, base_scene_int, note) = if let Some(lx) = lux {
                let lx_c = lx.max(0.0);
                let si = lx_c * SCENE_UNITS_PER_LUX;
                (
                    "lux".to_string(),
                    lx_c,
                    lx_c,
                    si,
                    format!(
                        "{lx_c:.2} lux / {PHOTOMETRIC_LUX_PER_SCENE_UNIT:.0} = {si:.3} scene_units"
                    ),
                )
            } else {
                let i_c = intensity.max(0.0);
                (
                    "legacy_intensity".to_string(),
                    i_c,
                    i_c * PHOTOMETRIC_LUX_PER_SCENE_UNIT,
                    i_c,
                    format!(
                        "legacy intensity {i_c:.3} (~{:.1} lux eq.)",
                        i_c * PHOTOMETRIC_LUX_PER_SCENE_UNIT
                    ),
                )
            };

            let eff_int = base_scene_int + lightning_flash * 4.5;
            if lightning_flash > 0.02 {
                let f = (lightning_flash * 0.65).clamp(0.0, 0.85);
                lin_col = [
                    lin_col[0] * (1.0 - f) + 0.82 * f,
                    lin_col[1] * (1.0 - f) + 0.90 * f,
                    lin_col[2] * (1.0 - f) + 1.0 * f,
                ];
            }
            let ang_deg = angular_diameter_deg.unwrap_or(0.53).clamp(0.05, 18.0);
            let ang_rad = (ang_deg * 0.5).to_radians();

            ResolvedLight {
                index,
                kind: ResolvedLightKind::Directional,
                pos: Vec3::ZERO,
                dir,
                u_axis_half: Vec3::ZERO,
                v_axis_half: Vec3::ZERO,
                width: 0.0,
                height: 0.0,
                linear_color: lin_col,
                scene_intensity: eff_int,
                range: 0.0,
                cos_inner: 0.0,
                cos_outer: 0.0,
                outer_rad: 0.0,
                radius_m: 0.0,
                use_physical_falloff: lux.is_some(),
                angular_radius_rad: ang_rad,
                cast_shadow: *cast_shadow,
                shadow_priority: shadow_priority.unwrap_or(1.0).max(0.01),
                ies_slot: -1,
                report: LightDiagnosticReport {
                    index,
                    kind: "directional".into(),
                    input_unit,
                    input_value: input_val,
                    resolved_physical_value: phys_val,
                    resolved_physical_unit: "lux".into(),
                    scene_intensity: base_scene_int,
                    conversion_note: note,
                    temperature_k: *temperature_k,
                    resolved_rgb: lin_col,
                    radius_m: 0.0,
                    area_m2: None,
                    attenuation_model: "parallel_infinite".into(),
                    ies_profile: None,
                    cast_shadow_requested: *cast_shadow,
                    shadow_budget_assigned: "none".into(),
                    shadow_skip_reason: None,
                },
            }
        }
        Light3dSpec::Point {
            pos,
            color,
            color_end,
            intensity,
            lumens,
            candela,
            temperature_k,
            radius,
            range,
            cast_shadow,
            ies_profile,
            shadow_priority,
            flicker,
        } => {
            let base_c = lerp_rgb(*color, *color_end, progress);
            let temp_rgb = temperature_k
                .map(kelvin_to_linear_rgb)
                .unwrap_or([1.0, 1.0, 1.0]);
            let lin_col = [
                base_c[0] * temp_rgb[0],
                base_c[1] * temp_rgb[1],
                base_c[2] * temp_rgb[2],
            ];
            let fl = eval_flicker(*flicker, time_sec, index as f32 * 3.17);

            let (input_unit, input_val, cd, base_scene_int, has_phys, note) = if let Some(c) =
                candela
            {
                let cd_c = c.max(0.0);
                let si = cd_c * SCENE_UNITS_PER_LUX;
                (
                    "candela".to_string(),
                    cd_c,
                    cd_c,
                    si,
                    true,
                    format!(
                        "{cd_c:.2} cd / {PHOTOMETRIC_LUX_PER_SCENE_UNIT:.0} = {si:.3} scene_units"
                    ),
                )
            } else if let Some(lm) = lumens {
                let lm_c = lm.max(0.0);
                let cd_c = lm_c / (4.0 * PI);
                let si = cd_c * SCENE_UNITS_PER_LUX;
                (
                        "lumens".to_string(),
                        lm_c,
                        cd_c,
                        si,
                        true,
                        format!(
                            "{lm_c:.1} lm / 4π = {cd_c:.2} cd -> {si:.3} scene_units (1 unit = {PHOTOMETRIC_LUX_PER_SCENE_UNIT:.0} lux)"
                        ),
                    )
            } else {
                let i_c = intensity.max(0.0);
                let cd_eq = i_c * PHOTOMETRIC_LUX_PER_SCENE_UNIT;
                (
                    "legacy_intensity".to_string(),
                    i_c,
                    cd_eq,
                    i_c,
                    false,
                    format!("legacy intensity {i_c:.3} (~{cd_eq:.1} cd eq.)"),
                )
            };

            let use_phys = has_phys || radius.is_some();
            let eff_radius =
                radius
                    .map(|r| r.clamp(0.015, 2.0))
                    .unwrap_or(if has_phys { 0.045 } else { 0.18 });
            let (ies_slot, ies_tag) = if let Some(prof) = ies_profile {
                let (slot, tag) = ies_packer.get_or_insert(prof, base_dir);
                (slot, Some(tag))
            } else {
                (-1, None)
            };

            ResolvedLight {
                index,
                kind: ResolvedLightKind::Point,
                pos: Vec3::from_array(*pos),
                dir: Vec3::NEG_Y,
                u_axis_half: Vec3::ZERO,
                v_axis_half: Vec3::ZERO,
                width: 0.0,
                height: 0.0,
                linear_color: lin_col,
                scene_intensity: base_scene_int * fl,
                range: range.max(0.5),
                cos_inner: 0.0,
                cos_outer: 0.0,
                outer_rad: 0.0,
                radius_m: eff_radius,
                use_physical_falloff: use_phys,
                angular_radius_rad: 0.0,
                cast_shadow: *cast_shadow,
                shadow_priority: shadow_priority.unwrap_or(1.0).max(0.01),
                ies_slot,
                report: LightDiagnosticReport {
                    index,
                    kind: "point".into(),
                    input_unit,
                    input_value: input_val,
                    resolved_physical_value: cd,
                    resolved_physical_unit: "candela".into(),
                    scene_intensity: base_scene_int,
                    conversion_note: note,
                    temperature_k: *temperature_k,
                    resolved_rgb: lin_col,
                    radius_m: eff_radius,
                    area_m2: Some(4.0 * PI * eff_radius * eff_radius),
                    attenuation_model: if use_phys {
                        format!("inverse_square(d^2 + r^2, r={eff_radius:.3}m)")
                    } else {
                        "legacy_inverse_square(d^2 + 0.35)".into()
                    },
                    ies_profile: ies_tag,
                    cast_shadow_requested: *cast_shadow,
                    shadow_budget_assigned: "none".into(),
                    shadow_skip_reason: None,
                },
            }
        }
        Light3dSpec::Spot {
            pos,
            target,
            color,
            color_end,
            intensity,
            lumens,
            candela,
            temperature_k,
            radius,
            range,
            inner_cone_deg,
            outer_cone_deg,
            cast_shadow,
            ies_profile,
            shadow_priority,
            flicker,
        } => {
            let p = Vec3::from_array(*pos);
            let tgt = Vec3::from_array(*target);
            let dir = (tgt - p).normalize_or(Vec3::NEG_Y);
            let base_c = lerp_rgb(*color, *color_end, progress);
            let temp_rgb = temperature_k
                .map(kelvin_to_linear_rgb)
                .unwrap_or([1.0, 1.0, 1.0]);
            let lin_col = [
                base_c[0] * temp_rgb[0],
                base_c[1] * temp_rgb[1],
                base_c[2] * temp_rgb[2],
            ];
            let fl = eval_flicker(*flicker, time_sec, index as f32 * 5.23);
            let outer_rad = outer_cone_deg.clamp(5.0, 82.0).to_radians();
            let inner_rad = inner_cone_deg.clamp(1.0, outer_cone_deg - 0.5).to_radians();
            let solid_angle = (2.0 * PI * (1.0 - outer_rad.cos())).max(0.05);

            let (input_unit, input_val, cd, base_scene_int, has_phys, note) = if let Some(c) =
                candela
            {
                let cd_c = c.max(0.0);
                let si = cd_c * SCENE_UNITS_PER_LUX;
                (
                    "candela".to_string(),
                    cd_c,
                    cd_c,
                    si,
                    true,
                    format!(
                        "{cd_c:.2} cd / {PHOTOMETRIC_LUX_PER_SCENE_UNIT:.0} = {si:.3} scene_units"
                    ),
                )
            } else if let Some(lm) = lumens {
                let lm_c = lm.max(0.0);
                let cd_c = lm_c / solid_angle;
                let si = cd_c * SCENE_UNITS_PER_LUX;
                (
                        "lumens".to_string(),
                        lm_c,
                        cd_c,
                        si,
                        true,
                        format!(
                            "{lm_c:.1} lm / Ω({solid_angle:.3} sr) = {cd_c:.1} cd -> {si:.3} scene_units"
                        ),
                    )
            } else {
                let i_c = intensity.max(0.0);
                let cd_eq = i_c * PHOTOMETRIC_LUX_PER_SCENE_UNIT;
                (
                    "legacy_intensity".to_string(),
                    i_c,
                    cd_eq,
                    i_c,
                    false,
                    format!("legacy intensity {i_c:.3} (~{cd_eq:.1} cd eq.)"),
                )
            };

            let use_phys = has_phys || radius.is_some();
            let eff_radius =
                radius
                    .map(|r| r.clamp(0.015, 2.0))
                    .unwrap_or(if has_phys { 0.06 } else { 0.16 });
            let (ies_slot, ies_tag) = if let Some(prof) = ies_profile {
                let (slot, tag) = ies_packer.get_or_insert(prof, base_dir);
                (slot, Some(tag))
            } else {
                (-1, None)
            };

            ResolvedLight {
                index,
                kind: ResolvedLightKind::Spot,
                pos: p,
                dir,
                u_axis_half: Vec3::ZERO,
                v_axis_half: Vec3::ZERO,
                width: 0.0,
                height: 0.0,
                linear_color: lin_col,
                scene_intensity: base_scene_int * fl,
                range: range.max(0.5),
                cos_inner: inner_rad.cos(),
                cos_outer: outer_rad.cos(),
                outer_rad,
                radius_m: eff_radius,
                use_physical_falloff: use_phys,
                angular_radius_rad: 0.0,
                cast_shadow: *cast_shadow,
                shadow_priority: shadow_priority.unwrap_or(1.0).max(0.01),
                ies_slot,
                report: LightDiagnosticReport {
                    index,
                    kind: "spot".into(),
                    input_unit,
                    input_value: input_val,
                    resolved_physical_value: cd,
                    resolved_physical_unit: "candela".into(),
                    scene_intensity: base_scene_int,
                    conversion_note: note,
                    temperature_k: *temperature_k,
                    resolved_rgb: lin_col,
                    radius_m: eff_radius,
                    area_m2: Some(PI * eff_radius * eff_radius),
                    attenuation_model: if use_phys {
                        format!("inverse_square(d^2 + r^2, r={eff_radius:.3}m)")
                    } else {
                        "legacy_inverse_square(d^2 + 0.35)".into()
                    },
                    ies_profile: ies_tag,
                    cast_shadow_requested: *cast_shadow,
                    shadow_budget_assigned: "none".into(),
                    shadow_skip_reason: None,
                },
            }
        }
        Light3dSpec::AreaRect {
            pos,
            target,
            width,
            height,
            color,
            intensity,
            lumens,
            nits,
            temperature_k,
            range,
            cast_shadow,
            shadow_priority,
            ..
        } => {
            let p = Vec3::from_array(*pos);
            let tgt = Vec3::from_array(*target);
            let dir = (tgt - p).normalize_or(Vec3::NEG_Y);
            let w = width.max(0.05);
            let h = height.max(0.05);
            let area = w * h;
            let up_l = if dir.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
            let u_ax = dir.cross(up_l).normalize_or(Vec3::X) * (w * 0.5);
            let v_ax = u_ax.normalize().cross(dir).normalize_or(Vec3::Y) * (h * 0.5);
            let temp_rgb = temperature_k
                .map(kelvin_to_linear_rgb)
                .unwrap_or([1.0, 1.0, 1.0]);
            let lin_col = [
                color[0] * temp_rgb[0],
                color[1] * temp_rgb[1],
                color[2] * temp_rgb[2],
            ];

            let (input_unit, input_val, nit_val, base_scene_int, has_phys, note) = if let Some(nt) =
                nits
            {
                let n_c = nt.max(0.0);
                let si = n_c * SCENE_UNITS_PER_LUX;
                (
                        "nits".to_string(),
                        n_c,
                        n_c,
                        si,
                        true,
                        format!("{n_c:.2} cd/m² / {PHOTOMETRIC_LUX_PER_SCENE_UNIT:.0} = {si:.3} scene_units (area={area:.2} m²)"),
                    )
            } else if let Some(lm) = lumens {
                let lm_c = lm.max(0.0);
                let n_c = lm_c / (PI * area);
                let si = n_c * SCENE_UNITS_PER_LUX;
                (
                    "lumens".to_string(),
                    lm_c,
                    n_c,
                    si,
                    true,
                    format!(
                        "{lm_c:.1} lm / (π·{area:.2} m²) = {n_c:.2} nits -> {si:.3} scene_units"
                    ),
                )
            } else {
                let i_c = intensity.max(0.0);
                let nit_eq = i_c * PHOTOMETRIC_LUX_PER_SCENE_UNIT;
                (
                    "legacy_intensity".to_string(),
                    i_c,
                    nit_eq,
                    i_c,
                    false,
                    format!("legacy intensity {i_c:.3} (~{nit_eq:.1} nits eq., area={area:.2} m²)"),
                )
            };

            let eff_range = range.unwrap_or(24.0).max(2.0);
            let eq_radius = (area / PI).sqrt().clamp(0.05, 4.0);

            ResolvedLight {
                index,
                kind: ResolvedLightKind::AreaRect,
                pos: p,
                dir,
                u_axis_half: u_ax,
                v_axis_half: v_ax,
                width: w,
                height: h,
                linear_color: lin_col,
                scene_intensity: base_scene_int,
                range: eff_range,
                cos_inner: 0.0,
                cos_outer: 0.0,
                outer_rad: 2.1 * 0.5,
                radius_m: eq_radius,
                use_physical_falloff: has_phys,
                angular_radius_rad: 0.0,
                cast_shadow: *cast_shadow,
                shadow_priority: shadow_priority.unwrap_or(1.0).max(0.01),
                ies_slot: -1,
                report: LightDiagnosticReport {
                    index,
                    kind: "area_rect".into(),
                    input_unit,
                    input_value: input_val,
                    resolved_physical_value: nit_val,
                    resolved_physical_unit: "cd/m2".into(),
                    scene_intensity: base_scene_int,
                    conversion_note: note,
                    temperature_k: *temperature_k,
                    resolved_rgb: lin_col,
                    radius_m: eq_radius,
                    area_m2: Some(area),
                    attenuation_model: format!("area_rect_inverse_square({w:.2}m x {h:.2}m)"),
                    ies_profile: None,
                    cast_shadow_requested: *cast_shadow,
                    shadow_budget_assigned: "none".into(),
                    shadow_skip_reason: None,
                },
            }
        }
    }
}

/// Quality-driven shadow map resource budget (eliminates hardcoded single-spot slots).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShadowBudget {
    pub csm_cascades: usize,
    pub csm_size: u32,
    pub max_local_shadows: usize,
    pub local_shadow_size: u32,
    pub max_point_shadows: usize,
    pub point_shadow_size: u32,
}

impl ShadowBudget {
    pub fn for_quality(q: Quality3dPreset) -> Self {
        match q {
            Quality3dPreset::Preview => Self {
                csm_cascades: 2,
                csm_size: 1024,
                max_local_shadows: 2,
                local_shadow_size: 512,
                max_point_shadows: 1,
                point_shadow_size: 512,
            },
            Quality3dPreset::Standard => Self {
                csm_cascades: 3,
                csm_size: 2048,
                max_local_shadows: 4,
                local_shadow_size: 1024,
                max_point_shadows: 2,
                point_shadow_size: 512,
            },
            Quality3dPreset::Cinema => Self {
                csm_cascades: 3,
                csm_size: 2048,
                max_local_shadows: 8,
                local_shadow_size: 1024,
                max_point_shadows: 4,
                point_shadow_size: 1024,
            },
            Quality3dPreset::Reference => Self {
                csm_cascades: 3,
                csm_size: 4096,
                max_local_shadows: 8,
                local_shadow_size: 1024,
                max_point_shadows: 4,
                point_shadow_size: 1024,
            },
        }
    }
}

/// Shadow assignment for an active light in `raster_pbr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadowAssignment {
    None,
    DirCsm,
    LocalAtlas(usize),
    PointCube(usize),
}

pub struct ShadowAllocationPlan {
    pub assignments: Vec<ShadowAssignment>,
    pub dir_csm_light_idx: Option<usize>,
    pub local_light_indices: Vec<usize>,
    pub point_light_indices: Vec<usize>,
    pub budget_report: ShadowBudgetReport,
}

/// Assigns budgeted CSM, Spot/Area atlas, and Point cubemap shadow slots purely from light importance
/// relative to the active camera (zero scene special-casing).
pub fn assign_shadow_slots(
    resolved: &mut [ResolvedLight],
    cam_pos: Vec3,
    cam_fwd: Vec3,
    budget: ShadowBudget,
) -> ShadowAllocationPlan {
    let mut assignments = vec![ShadowAssignment::None; resolved.len()];

    // 1. Directional CSM (pick strongest shadow-casting directional light)
    let mut dir_candidates: Vec<(usize, f32)> = resolved
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind == ResolvedLightKind::Directional && l.cast_shadow)
        .map(|(i, l)| (i, l.scene_intensity * l.shadow_priority))
        .collect();
    dir_candidates.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut dir_csm_light_idx = None;
    for (rank, (li, _)) in dir_candidates.iter().enumerate() {
        if rank == 0 && budget.csm_cascades > 0 {
            assignments[*li] = ShadowAssignment::DirCsm;
            dir_csm_light_idx = Some(*li);
            resolved[*li].report.shadow_budget_assigned =
                format!("dir_csm({}x{}^2)", budget.csm_cascades, budget.csm_size);
        } else {
            resolved[*li].report.shadow_skip_reason =
                Some("secondary directional light exceeded 1 CSM slot".into());
        }
    }

    // 2. Spot & AreaRect local shadow atlas slots
    let mut local_candidates: Vec<(usize, f32)> = resolved
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            matches!(
                l.kind,
                ResolvedLightKind::Spot | ResolvedLightKind::AreaRect
            ) && l.cast_shadow
        })
        .map(|(i, l)| {
            let v = l.pos - cam_pos;
            let d = v.length().max(0.5);
            let fwd_dot = (v / d).dot(cam_fwd);
            let frustum_w = if fwd_dot > -0.2 { 1.5 } else { 0.55 };
            let area_boost = if l.kind == ResolvedLightKind::AreaRect {
                (l.width * l.height).sqrt().max(1.0)
            } else {
                1.0
            };
            let score = (l.scene_intensity * area_boost * l.shadow_priority * frustum_w)
                / (1.0 + d * d * 0.03);
            (i, score)
        })
        .collect();
    local_candidates.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut local_light_indices = Vec::new();
    for (rank, (li, _)) in local_candidates.iter().enumerate() {
        if rank < budget.max_local_shadows.min(MAX_LOCAL_SHADOWS) {
            let slot = local_light_indices.len();
            assignments[*li] = ShadowAssignment::LocalAtlas(slot);
            local_light_indices.push(*li);
            let kind_tag = if resolved[*li].kind == ResolvedLightKind::AreaRect {
                "area_atlas"
            } else {
                "spot_atlas"
            };
            resolved[*li].report.shadow_budget_assigned =
                format!("{kind_tag}[{slot}]({}^2)", budget.local_shadow_size);
        } else {
            resolved[*li].report.shadow_skip_reason = Some(format!(
                "exceeded local shadow atlas budget ({} slots)",
                budget.max_local_shadows
            ));
        }
    }

    // 3. Point omnidirectional cubemap shadow slots
    let mut point_candidates: Vec<(usize, f32)> = resolved
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind == ResolvedLightKind::Point && l.cast_shadow)
        .map(|(i, l)| {
            let v = l.pos - cam_pos;
            let d = v.length().max(0.5);
            let fwd_dot = (v / d).dot(cam_fwd);
            let frustum_w = if fwd_dot > -0.25 { 1.45 } else { 0.60 };
            let in_range_w = if d < l.range * 1.35 { 1.4 } else { 0.35 };
            let score = (l.scene_intensity * l.shadow_priority * frustum_w * in_range_w)
                / (1.0 + d * d * 0.05);
            (i, score)
        })
        .collect();
    point_candidates.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut point_light_indices = Vec::new();
    for (rank, (li, _)) in point_candidates.iter().enumerate() {
        if rank < budget.max_point_shadows.min(MAX_POINT_SHADOWS) {
            let slot = point_light_indices.len();
            assignments[*li] = ShadowAssignment::PointCube(slot);
            point_light_indices.push(*li);
            resolved[*li].report.shadow_budget_assigned =
                format!("point_cube[{slot}](6x{}^2)", budget.point_shadow_size);
        } else {
            resolved[*li].report.shadow_skip_reason = Some(format!(
                "exceeded point cubemap shadow budget ({} slots)",
                budget.max_point_shadows
            ));
        }
    }

    let skipped_count = resolved
        .iter()
        .filter(|l| l.report.shadow_skip_reason.is_some())
        .count();

    let budget_report = ShadowBudgetReport {
        csm_cascades_used: if dir_csm_light_idx.is_some() {
            budget.csm_cascades
        } else {
            0
        },
        csm_cascades_max: budget.csm_cascades,
        csm_resolution: budget.csm_size,
        local_slots_used: local_light_indices.len(),
        local_slots_max: budget.max_local_shadows,
        local_resolution: budget.local_shadow_size,
        point_slots_used: point_light_indices.len(),
        point_slots_max: budget.max_point_shadows,
        point_resolution: budget.point_shadow_size,
        skipped_casters: skipped_count,
    };

    ShadowAllocationPlan {
        assignments,
        dir_csm_light_idx,
        local_light_indices,
        point_light_indices,
        budget_report,
    }
}

/// Stabilized multi-cascade directional shadow set with world-origin-anchored texel snapping.
#[derive(Debug, Clone, Copy)]
pub struct CsmCascadeSet {
    pub count: usize,
    pub light_vps: [Mat4; MAX_CSM_CASCADES],
    /// View-space far distance of each cascade (`[split0, split1, split2, count]`).
    pub split_depths: [f32; 4],
    /// World-space texel width for each cascade (`[tex0, tex1, tex2, angular_rad]`).
    pub texel_world_sizes: [f32; 4],
}

/// Computes world-origin-locked, rotation-invariant bounding-sphere CSM cascades.
///
/// Key stability guarantees:
/// 1. Each cascade's orthographic half-extent `R` is derived ONLY from `(fov_y, aspect, z0, z1)`,
///    never from camera yaw/pitch/roll — so rotating the camera NEVER changes texel size.
/// 2. The frustum slice center is snapped onto the integer texel grid anchored at world `(0, 0, 0)`
///    along the fixed light basis `(light_right, light_up)` — so translating or panning the camera
///    NEVER produces sub-texel shadow swimming or edge crawling!
pub fn compute_csm_cascades(
    cam: &EvaluatedCamera,
    aspect: f32,
    light_dir: Vec3,
    scene_radius: f32,
    csm_size: u32,
    cascade_count: usize,
    angular_radius_rad: f32,
) -> CsmCascadeSet {
    let count = cascade_count.clamp(1, MAX_CSM_CASCADES);
    let max_shadow_dist = (scene_radius * 2.4).clamp(24.0, 96.0).min(cam.far);
    let near = cam.near.max(0.05);

    // Practical logarithmic/linear cascade splits (lambda = 0.65)
    let mut splits = [max_shadow_dist; MAX_CSM_CASCADES];
    for c in 0..count {
        let p = (c + 1) as f32 / count as f32;
        let log_s = near * (max_shadow_dist / near).powf(p);
        let lin_s = near + (max_shadow_dist - near) * p;
        let s = (0.65 * log_s + 0.35 * lin_s).clamp(near + 2.5, max_shadow_dist);
        splits[c] = s;
    }
    // Ensure near cascade gives tight millimeter-scale detail for foreground tables/props
    if count >= 2 {
        splits[0] = splits[0].min(10.0).max(near + 3.5);
    }
    if count >= 3 {
        splits[1] = splits[1].min(28.0).max(splits[0] + 6.0);
    }

    let l_dir = light_dir.normalize_or(Vec3::NEG_Y);
    let world_up = if l_dir.y.abs() > 0.96 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let l_right = l_dir.cross(world_up).normalize();
    let l_up = l_right.cross(l_dir).normalize();
    let cam_fwd = (cam.target - cam.pos).normalize_or(Vec3::NEG_Z);

    let tan_half_y = (cam.fov_y_rad * 0.5).tan();
    let tan_half_x = tan_half_y * aspect.max(0.2);

    let mut light_vps = [Mat4::IDENTITY; MAX_CSM_CASCADES];
    let mut texel_world = [0.02f32; 4];
    texel_world[3] = angular_radius_rad;

    let mut prev_z = near;
    for c in 0..count {
        let z0 = prev_z;
        let z1 = splits[c];
        prev_z = z1;

        // Exact minimal bounding sphere radius of the perspective frustum slice [z0, z1]:
        // Completely independent of camera orientation!
        let k = (tan_half_x * tan_half_x + tan_half_y * tan_half_y).sqrt();
        let (center_z, raw_radius) = if (z1 - z0) < (z1 + z0) * k * k {
            // Sphere center lies inside slice; far corners touch sphere
            let cz = 0.5 * (z0 + z1) + 0.5 * (z1 - z0) * k * k * ((z1 + z0) / (z1 - z0).max(1e-4));
            let cz_clamped = cz.clamp(z0, z1);
            let r = ((z1 - cz_clamped).powi(2) + (z1 * k).powi(2)).sqrt();
            (cz_clamped, r)
        } else {
            let cz = 0.5 * (z0 + z1);
            let r = ((0.5 * (z1 - z0)).powi(2) + (z1 * k).powi(2)).sqrt();
            (cz, r)
        };
        // Round radius up to a clean 0.25m multiple so tiny aspect/near perturbations never alter texel size
        let radius = ((raw_radius * 1.04) * 4.0).ceil() * 0.25;
        let texel = (2.0 * radius) / (csm_size.max(256) as f32);
        texel_world[c] = texel;

        let raw_center = cam.pos + cam_fwd * center_z;
        // Anchor texel grid strictly at World Origin (0,0,0) in fixed light basis!
        let lx = (raw_center.dot(l_right) / texel).floor() * texel;
        let ly = (raw_center.dot(l_up) / texel).floor() * texel;
        let lz = raw_center.dot(l_dir);
        let snapped_center = l_right * lx + l_up * ly + l_dir * lz;

        let back_dist = (radius * 2.5).max(scene_radius * 1.5).max(40.0);
        let eye = snapped_center - l_dir * back_dist;
        let l_view = Mat4::look_at_rh(eye, snapped_center, l_up);
        let l_proj = Mat4::orthographic_rh(
            -radius,
            radius,
            -radius,
            radius,
            0.25,
            back_dist + radius * 2.2,
        );
        light_vps[c] = l_proj * l_view;
    }

    CsmCascadeSet {
        count,
        light_vps,
        split_depths: [splits[0], splits[1], splits[2], count as f32],
        texel_world_sizes: texel_world,
    }
}

/// Computes the standard right-handed view-projection matrix for one of the 6 omnidirectional
/// point-shadow cubemap faces (`0:+X, 1:-X, 2:+Y, 3:-Y, 4:+Z, 5:-Z`) stored in a 2D array texture.
/// Matches `sample_point_shadow_face` in `pbr.wgsl` / `glass.wgsl` / `volumetric.wgsl` verbatim.
pub fn point_face_view_proj(pos: Vec3, near: f32, far: f32, face: usize) -> Mat4 {
    let (target_dir, up) = match face {
        0 => (Vec3::X, Vec3::Y),         // +X: s=+Z, u=+Y, f=+X
        1 => (Vec3::NEG_X, Vec3::Y),     // -X: s=-Z, u=+Y, f=-X
        2 => (Vec3::Y, Vec3::Z),         // +Y: s=+X, u=+Z, f=+Y
        3 => (Vec3::NEG_Y, Vec3::NEG_Z), // -Y: s=+X, u=-Z, f=-Y
        4 => (Vec3::Z, Vec3::Y),         // +Z: s=-X, u=+Y, f=+Z
        _ => (Vec3::NEG_Z, Vec3::Y),     // -Z: s=+X, u=+Y, f=-Z
    };
    let view = Mat4::look_at_rh(pos, pos + target_dir, up);
    let proj = Mat4::perspective_rh(PI * 0.5, 1.0, near.max(0.02), far.max(near + 0.5));
    proj * view
}

/// Builds a perspective shadow view-projection matrix for a `Spot` or `AreaRect` light.
pub fn local_light_shadow_vp(light: &ResolvedLight) -> Mat4 {
    let up = if light.dir.y.abs() > 0.96 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    match light.kind {
        ResolvedLightKind::Spot => {
            let view = Mat4::look_at_rh(light.pos, light.pos + light.dir, up);
            let fov = (light.outer_rad * 2.1).clamp(0.25, 2.65);
            let near = light.radius_m.clamp(0.08, 0.35);
            let proj = Mat4::perspective_rh(fov, 1.0, near, light.range.max(near + 1.0));
            proj * view
        }
        ResolvedLightKind::AreaRect => {
            // Pull virtual shadow frustum apex behind the rectangular panel so the entire
            // emitting surface fits inside the frustum cross-section, AND place `near` strictly
            // in front of the emitting plane (`pullback + 0.03`) so walls, window frames, or
            // ceilings behind the portal are clipped out and NEVER cast bogus self-occluding seams!
            let max_dim = light.width.max(light.height).max(0.25);
            let pullback = (max_dim * 0.55).clamp(0.18, 1.4);
            let virtual_eye = light.pos - light.dir * pullback;
            let view = Mat4::look_at_rh(virtual_eye, light.pos + light.dir, up);
            let fov = 2.25f32; // ~129° wide softbox coverage
            let near = (pullback + 0.03).max(0.12);
            let far = light.range.max(4.0) + pullback;
            let proj = Mat4::perspective_rh(fov, 1.0, near, far);
            proj * view
        }
        _ => Mat4::IDENTITY,
    }
}

/// Evaluates whether a world point projects inside the given point shadow face's NDC (used by unit tests).
pub fn debug_project_point_face(
    pos: Vec3,
    near: f32,
    far: f32,
    face: usize,
    world_pt: Vec3,
) -> Vec4 {
    let vp = point_face_view_proj(pos, near, far, face);
    let clip = vp * world_pt.extend(1.0);
    Vec4::new(clip.x / clip.w, clip.y / clip.w, clip.z / clip.w, clip.w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::evaluate_camera;
    use vstruc_core::Camera3dSpec;

    #[test]
    fn kelvin_temperatures_match_warm_neutral_cool_expectations() {
        let warm = kelvin_to_linear_rgb(2700.0);
        let neutral = kelvin_to_linear_rgb(6500.0);
        let cool = kelvin_to_linear_rgb(10000.0);
        assert!(
            warm[0] > warm[1] && warm[1] > warm[2],
            "2700K should be warm: {warm:?}"
        );
        assert!(
            (neutral[0] - 1.0).abs() < 0.02
                && (neutral[1] - 1.0).abs() < 0.02
                && (neutral[2] - 1.0).abs() < 0.02,
            "6500K should normalize to D65 white: {neutral:?}"
        );
        assert!(cool[2] > cool[0], "10000K should be cool blue: {cool:?}");
    }

    #[test]
    fn photometric_units_convert_consistently_and_report_metadata() {
        let mut packer = IesTablePacker::new();
        let pt = Light3dSpec::Point {
            pos: [0.0, 2.0, 0.0],
            color: [1.0, 1.0, 1.0],
            color_end: None,
            intensity: 35.0,
            lumens: Some(800.0),
            candela: None,
            temperature_k: Some(2700.0),
            radius: Some(0.045),
            range: 14.0,
            cast_shadow: true,
            ies_profile: Some("wall_washer".into()),
            shadow_priority: None,
            flicker: 0.0,
        };
        let r_pt = resolve_light(&pt, 0, 0.0, 0.0, 0.0, Path::new("."), &mut packer);
        let expected_cd = 800.0 / (4.0 * PI);
        assert!((r_pt.report.resolved_physical_value - expected_cd).abs() < 0.05);
        assert!((r_pt.scene_intensity - expected_cd * SCENE_UNITS_PER_LUX).abs() < 0.01);
        assert!(r_pt.use_physical_falloff);
        assert_eq!(r_pt.ies_slot, 0);
        assert_eq!(r_pt.report.input_unit, "lumens");

        let area = Light3dSpec::AreaRect {
            pos: [2.0, 2.0, 0.0],
            target: [0.0, 1.0, 0.0],
            width: 2.0,
            height: 1.5,
            color: [1.0, 1.0, 1.0],
            intensity: 18.0,
            lumens: Some(1500.0),
            nits: None,
            temperature_k: Some(5600.0),
            range: Some(18.0),
            cast_shadow: true,
            shadow_priority: None,
            visible: false,
        };
        let r_area = resolve_light(&area, 1, 0.0, 0.0, 0.0, Path::new("."), &mut packer);
        let expected_nits = 1500.0 / (PI * 3.0);
        assert!((r_area.report.resolved_physical_value - expected_nits).abs() < 0.05);
        assert!((r_area.scene_intensity - expected_nits * SCENE_UNITS_PER_LUX).abs() < 0.01);
    }

    #[test]
    fn ies_lm63_parser_extracts_normalized_vertical_profile() {
        let sample = r#"IESNA:LM-63-2002
[TEST] Unit Test Downlight
TILT=NONE
1 1000 1.0 5 1 1 2 0.1 0.1 0.0
1.0 1.0 12.0
0 30 60 90 180
0
1000 700 200 0 0
"#;
        let lut = parse_ies_lm63(sample).expect("parse LM-63");
        assert!((lut[0] - 1.0).abs() < 1e-4, "nadir should normalize to 1.0");
        assert!(
            lut[10] > 0.5 && lut[10] < 0.9,
            "30 deg mid-falloff: {}",
            lut[10]
        );
        assert!(lut[32] < 0.05, "90 deg should be near zero: {}", lut[32]);
        assert!(lut[63] < 0.01, "180 deg should be zero: {}", lut[63]);
    }

    #[test]
    fn csm_world_origin_texel_snapping_is_invariant_under_camera_motion() {
        let light_dir = Vec3::new(-0.4, -0.8, -0.3).normalize();
        let mut cam_spec_a = Camera3dSpec::default();
        cam_spec_a.pos = [0.0, 2.0, 6.0];
        cam_spec_a.target = [0.0, 1.0, 0.0];
        let cam_a = evaluate_camera(&cam_spec_a, 0.0, 0.0, 16.0 / 9.0, 1);

        let mut cam_spec_b = cam_spec_a.clone();
        cam_spec_b.pos = [0.13, 2.04, 5.87];
        cam_spec_b.target = [0.52, 1.15, -0.3];
        let cam_b = evaluate_camera(&cam_spec_b, 0.0, 0.0, 16.0 / 9.0, 1);

        let csm_a = compute_csm_cascades(&cam_a, 16.0 / 9.0, light_dir, 24.0, 2048, 3, 0.005);
        let csm_b = compute_csm_cascades(&cam_b, 16.0 / 9.0, light_dir, 24.0, 2048, 3, 0.005);

        // Fixed-radius bounding sphere guarantees identical texel world size across camera rotation/translation!
        for c in 0..3 {
            assert!(
                (csm_a.texel_world_sizes[c] - csm_b.texel_world_sizes[c]).abs() < 1e-6,
                "cascade {c} texel size changed under camera motion!"
            );
            // Any fixed world point must shift in light NDC by an EXACT integer multiple of 1 texel (2 / 2048)!
            let world_pt = Vec3::new(1.23, 0.77, -0.91);
            let ndc_a = csm_a.light_vps[c].project_point3(world_pt);
            let ndc_b = csm_b.light_vps[c].project_point3(world_pt);
            let dx_texels = (ndc_b.x - ndc_a.x) * (2048.0 * 0.5);
            let dy_texels = (ndc_b.y - ndc_a.y) * (2048.0 * 0.5);
            assert!(
                (dx_texels - dx_texels.round()).abs() < 1e-3,
                "cascade {c} X shifted by non-integer texels: {dx_texels}"
            );
            assert!(
                (dy_texels - dy_texels.round()).abs() < 1e-3,
                "cascade {c} Y shifted by non-integer texels: {dy_texels}"
            );
        }
    }

    #[test]
    fn shadow_budget_allocator_respects_caps_and_records_skip_reasons() {
        let mut packer = IesTablePacker::new();
        let mut lights = Vec::new();
        for i in 0..6 {
            lights.push(resolve_light(
                &Light3dSpec::Point {
                    pos: [i as f32 * 2.0, 2.0, 0.0],
                    color: [1.0, 1.0, 1.0],
                    color_end: None,
                    intensity: 40.0,
                    lumens: Some(800.0 + i as f32 * 100.0),
                    candela: None,
                    temperature_k: None,
                    radius: Some(0.05),
                    range: 12.0,
                    cast_shadow: true,
                    ies_profile: None,
                    shadow_priority: None,
                    flicker: 0.0,
                },
                i,
                0.0,
                0.0,
                0.0,
                Path::new("."),
                &mut packer,
            ));
        }
        let budget = ShadowBudget::for_quality(Quality3dPreset::Standard);
        let plan = assign_shadow_slots(&mut lights, Vec3::new(0.0, 1.6, 5.0), Vec3::NEG_Z, budget);
        assert_eq!(plan.point_light_indices.len(), budget.max_point_shadows);
        assert_eq!(
            plan.budget_report.skipped_casters,
            6 - budget.max_point_shadows
        );
        let skipped = lights
            .iter()
            .filter(|l| l.report.shadow_skip_reason.is_some())
            .count();
        assert_eq!(skipped, 4);
    }

    #[test]
    fn point_face_projections_center_on_all_six_cardinal_axes() {
        let origin = Vec3::new(1.0, 2.0, -0.5);
        let axes = [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
        ];
        // Verify off-center points match the exact analytical WGSL face mapping!
        let test_offsets = [
            Vec3::new(3.0, 0.7, 0.9),  // +X
            Vec3::new(-3.0, 0.7, 0.9), // -X
            Vec3::new(0.7, 3.0, 0.9),  // +Y
            Vec3::new(0.7, -3.0, 0.9), // -Y
            Vec3::new(0.7, 0.9, 3.0),  // +Z
            Vec3::new(0.7, 0.9, -3.0), // -Z
        ];
        let near = 0.1f32;
        let far = 12.0f32;
        for (face, (axis, off)) in axes.iter().zip(test_offsets.iter()).enumerate() {
            let p = debug_project_point_face(origin, near, far, face, origin + *axis * 3.0);
            assert!(
                p.x.abs() < 1e-4 && p.y.abs() < 1e-4,
                "face {face} off-center: {p:?}"
            );
            assert!(
                p.z > 0.0 && p.z < 1.0,
                "face {face} depth out of range: {p:?}"
            );

            // Analytical WGSL formula check on off-center point:
            let q = debug_project_point_face(origin, near, far, face, origin + *off);
            let (xv, yv, zv) = match face {
                0 => (off.z, off.y, off.x),
                1 => (-off.z, off.y, -off.x),
                2 => (off.x, off.z, off.y),
                3 => (off.x, -off.z, -off.y),
                4 => (-off.x, off.y, off.z),
                _ => (off.x, off.y, -off.z),
            };
            let exp_x = xv / zv;
            let exp_y = yv / zv;
            let exp_z = (far / (far - near)) * (1.0 - near / zv);
            assert!(
                (q.x - exp_x).abs() < 1e-4
                    && (q.y - exp_y).abs() < 1e-4
                    && (q.z - exp_z).abs() < 1e-4,
                "face {face} WGSL analytical mismatch: proj=({},{},{}) vs expected=({exp_x},{exp_y},{exp_z})",
                q.x, q.y, q.z
            );
        }
    }
}
