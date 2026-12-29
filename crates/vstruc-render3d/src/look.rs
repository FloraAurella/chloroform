//! Milestone 6: Cinema Atmospheric Look Presets, Smooth Long-Take Mood Interpolation,
//! and Industry-Standard `.cube` 3D LUT Parser & GPU 3D Texture Uploader.

use crate::context::GpuContext;
use anyhow::{bail, Context, Result};
use std::path::Path;
use vstruc_core::{CinemaLookPreset, Post3dSpec, ToneMapMode};

/// Fully resolved per-frame GPU atmospheric grading & optical filter parameters.
#[derive(Debug, Clone)]
pub struct ResolvedPost3d {
    pub tone_map: ToneMapMode,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    pub vignette: f32,
    pub vignette_color: [f32; 3],
    pub chromatic_aberration: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub temperature: f32,
    pub tint: f32,
    pub vibrance: f32,
    pub black_lift: f32,
    pub clarity: f32,
    pub shadow_tint: [f32; 3],
    pub shadow_tint_strength: f32,
    pub highlight_tint: [f32; 3],
    pub highlight_tint_strength: f32,
    pub lift: [f32; 3],
    pub gamma: [f32; 3],
    pub gain: [f32; 3],
    pub halation_intensity: f32,
    pub promist_intensity: f32,
    pub anamorphic_flare: f32,
    pub anamorphic_tint: [f32; 3],
    pub lens_distortion: f32,
    pub film_grain: f32,
    pub aerial_density: f32,
    pub aerial_start_m: f32,
    pub aerial_tint: [f32; 3],
    pub lut_intensity: f32,
}

impl Default for ResolvedPost3d {
    fn default() -> Self {
        Self {
            tone_map: ToneMapMode::Agx,
            bloom_intensity: 0.22,
            bloom_threshold: 1.05,
            vignette: 0.26,
            vignette_color: [0.0, 0.0, 0.0],
            chromatic_aberration: 0.0012,
            saturation: 1.0,
            contrast: 1.0,
            temperature: 0.0,
            tint: 0.0,
            vibrance: 0.0,
            black_lift: 0.0,
            clarity: 0.0,
            shadow_tint: [1.0, 1.0, 1.0],
            shadow_tint_strength: 0.0,
            highlight_tint: [1.0, 1.0, 1.0],
            highlight_tint_strength: 0.0,
            lift: [0.0, 0.0, 0.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
            halation_intensity: 0.0,
            promist_intensity: 0.0,
            anamorphic_flare: 0.0,
            anamorphic_tint: [0.42, 0.74, 1.0],
            lens_distortion: 0.0,
            film_grain: 0.0,
            aerial_density: 0.0,
            aerial_start_m: 10.0,
            aerial_tint: [0.24, 0.38, 0.56],
            lut_intensity: 0.0,
        }
    }
}

fn preset_baseline(look: CinemaLookPreset) -> ResolvedPost3d {
    let mut r = ResolvedPost3d::default();
    match look {
        CinemaLookPreset::Neutral => {}
        CinemaLookPreset::NordicWinter => {
            r.temperature = -0.22;
            r.tint = -0.02;
            r.contrast = 1.07;
            r.vibrance = 0.15;
            r.black_lift = 0.014;
            r.shadow_tint = [0.40, 0.62, 0.96];
            r.shadow_tint_strength = 0.40;
            r.highlight_tint = [1.0, 0.90, 0.72];
            r.highlight_tint_strength = 0.22;
            r.promist_intensity = 0.22;
            r.aerial_density = 0.28;
            r.aerial_start_m = 10.0;
            r.aerial_tint = [0.16, 0.30, 0.54];
            r.vignette = 0.28;
            r.vignette_color = [0.01, 0.025, 0.06];
        }
        CinemaLookPreset::Kodak2383 => {
            r.temperature = 0.16;
            r.tint = 0.04;
            r.contrast = 1.13;
            r.saturation = 1.02;
            r.vibrance = 0.16;
            r.black_lift = 0.024;
            r.shadow_tint = [0.34, 0.70, 0.76];
            r.shadow_tint_strength = 0.36;
            r.highlight_tint = [1.0, 0.87, 0.64];
            r.highlight_tint_strength = 0.36;
            r.halation_intensity = 0.52;
            r.promist_intensity = 0.24;
            r.film_grain = 0.16;
            r.vignette = 0.30;
            r.vignette_color = [0.03, 0.015, 0.01];
        }
        CinemaLookPreset::FujiEterna => {
            r.temperature = -0.05;
            r.tint = -0.08;
            r.contrast = 0.93;
            r.saturation = 0.94;
            r.vibrance = 0.16;
            r.black_lift = 0.036;
            r.clarity = -0.14;
            r.shadow_tint = [0.48, 0.78, 0.76];
            r.shadow_tint_strength = 0.30;
            r.highlight_tint = [1.0, 0.96, 0.88];
            r.highlight_tint_strength = 0.20;
            r.promist_intensity = 0.34;
            r.aerial_density = 0.18;
            r.aerial_start_m = 12.0;
            r.aerial_tint = [0.30, 0.46, 0.52];
            r.film_grain = 0.10;
            r.vignette = 0.20;
        }
        CinemaLookPreset::BladeRunner => {
            r.temperature = -0.08;
            r.tint = -0.04;
            r.contrast = 1.18;
            r.saturation = 1.04;
            r.vibrance = 0.22;
            r.black_lift = 0.012;
            r.shadow_tint = [0.14, 0.68, 0.84];
            r.shadow_tint_strength = 0.50;
            r.highlight_tint = [1.0, 0.62, 0.24];
            r.highlight_tint_strength = 0.44;
            r.halation_intensity = 0.36;
            r.promist_intensity = 0.22;
            r.anamorphic_flare = 0.82;
            r.anamorphic_tint = [0.34, 0.78, 1.0];
            r.aerial_density = 0.26;
            r.aerial_start_m = 11.0;
            r.aerial_tint = [0.08, 0.30, 0.44];
            r.vignette = 0.34;
            r.vignette_color = [0.01, 0.03, 0.05];
        }
        CinemaLookPreset::WongKarWai => {
            r.temperature = 0.14;
            r.tint = -0.18;
            r.contrast = 1.09;
            r.saturation = 1.08;
            r.vibrance = 0.18;
            r.black_lift = 0.030;
            r.clarity = -0.18;
            r.shadow_tint = [0.22, 0.76, 0.54];
            r.shadow_tint_strength = 0.48;
            r.highlight_tint = [1.0, 0.76, 0.30];
            r.highlight_tint_strength = 0.40;
            r.halation_intensity = 0.62;
            r.promist_intensity = 0.44;
            r.film_grain = 0.22;
            r.vignette = 0.32;
            r.vignette_color = [0.01, 0.04, 0.02];
        }
        CinemaLookPreset::GoldenNostalgia => {
            r.temperature = 0.34;
            r.tint = 0.08;
            r.contrast = 1.04;
            r.vibrance = 0.18;
            r.black_lift = 0.028;
            r.shadow_tint = [0.66, 0.52, 0.72];
            r.shadow_tint_strength = 0.26;
            r.highlight_tint = [1.0, 0.80, 0.44];
            r.highlight_tint_strength = 0.46;
            r.halation_intensity = 0.32;
            r.promist_intensity = 0.36;
            r.aerial_density = 0.22;
            r.aerial_start_m = 12.0;
            r.aerial_tint = [0.64, 0.44, 0.28];
            r.film_grain = 0.12;
            r.vignette = 0.28;
            r.vignette_color = [0.04, 0.02, 0.01];
        }
        CinemaLookPreset::MoonlitNoir => {
            r.temperature = -0.24;
            r.contrast = 1.24;
            r.saturation = 0.46;
            r.clarity = 0.28;
            r.shadow_tint = [0.34, 0.50, 0.78];
            r.shadow_tint_strength = 0.36;
            r.highlight_tint = [0.88, 0.94, 1.0];
            r.highlight_tint_strength = 0.22;
            r.promist_intensity = 0.14;
            r.film_grain = 0.20;
            r.vignette = 0.42;
            r.vignette_color = [0.0, 0.01, 0.03];
        }
        CinemaLookPreset::DreamyAnime => {
            r.temperature = -0.04;
            r.tint = 0.06;
            r.contrast = 1.04;
            r.saturation = 1.08;
            r.vibrance = 0.36;
            r.bloom_intensity = 0.34;
            r.shadow_tint = [0.40, 0.68, 1.0];
            r.shadow_tint_strength = 0.32;
            r.highlight_tint = [1.0, 0.92, 0.82];
            r.highlight_tint_strength = 0.26;
            r.promist_intensity = 0.42;
            r.aerial_density = 0.24;
            r.aerial_start_m = 11.0;
            r.aerial_tint = [0.34, 0.56, 0.88];
            r.vignette = 0.16;
        }
        CinemaLookPreset::EerieLiminal => {
            r.temperature = -0.14;
            r.tint = -0.28;
            r.contrast = 1.12;
            r.saturation = 0.74;
            r.black_lift = 0.022;
            r.shadow_tint = [0.26, 0.58, 0.44];
            r.shadow_tint_strength = 0.46;
            r.highlight_tint = [0.84, 0.96, 0.74];
            r.highlight_tint_strength = 0.28;
            r.halation_intensity = 0.28;
            r.promist_intensity = 0.22;
            r.lens_distortion = 0.08;
            r.film_grain = 0.26;
            r.vignette = 0.40;
            r.vignette_color = [0.0, 0.03, 0.02];
        }
    }
    r
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

fn is_close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn is_close3(a: [f32; 3], b: [f32; 3]) -> bool {
    is_close(a[0], b[0]) && is_close(a[1], b[1]) && is_close(a[2], b[2])
}

/// Resolves a single `Post3dSpec` by blending its `CinemaLookPreset` (`look_strength`)
/// and then applying any explicit per-field user overrides on top.
pub fn resolve_single_post(spec: &Post3dSpec, has_lut: bool) -> ResolvedPost3d {
    let neutral = ResolvedPost3d::default();
    let def_spec = Post3dSpec::default();
    let raw_preset = preset_baseline(spec.look);
    let s = spec.look_strength.clamp(0.0, 1.5);

    let mut out = ResolvedPost3d {
        tone_map: spec.tone_map,
        bloom_intensity: lerp(neutral.bloom_intensity, raw_preset.bloom_intensity, s),
        bloom_threshold: spec.bloom_threshold.max(0.1),
        vignette: lerp(neutral.vignette, raw_preset.vignette, s),
        vignette_color: lerp3(
            neutral.vignette_color,
            raw_preset.vignette_color,
            s.min(1.0),
        ),
        chromatic_aberration: spec.chromatic_aberration.clamp(0.0, 0.025),
        saturation: lerp(neutral.saturation, raw_preset.saturation, s),
        contrast: lerp(neutral.contrast, raw_preset.contrast, s),
        temperature: raw_preset.temperature * s,
        tint: raw_preset.tint * s,
        vibrance: raw_preset.vibrance * s,
        black_lift: raw_preset.black_lift * s,
        clarity: raw_preset.clarity * s,
        shadow_tint: raw_preset.shadow_tint,
        shadow_tint_strength: raw_preset.shadow_tint_strength * s,
        highlight_tint: raw_preset.highlight_tint,
        highlight_tint_strength: raw_preset.highlight_tint_strength * s,
        lift: lerp3(neutral.lift, raw_preset.lift, s),
        gamma: lerp3(neutral.gamma, raw_preset.gamma, s),
        gain: lerp3(neutral.gain, raw_preset.gain, s),
        halation_intensity: raw_preset.halation_intensity * s,
        promist_intensity: raw_preset.promist_intensity * s,
        anamorphic_flare: raw_preset.anamorphic_flare * s,
        anamorphic_tint: raw_preset.anamorphic_tint,
        lens_distortion: raw_preset.lens_distortion * s,
        film_grain: raw_preset.film_grain * s,
        aerial_density: raw_preset.aerial_density * s,
        aerial_start_m: raw_preset.aerial_start_m,
        aerial_tint: raw_preset.aerial_tint,
        lut_intensity: if has_lut {
            spec.lut_intensity.clamp(0.0, 1.0)
        } else {
            0.0
        },
    };

    // Layer explicit user overrides (any field differing from Post3dSpec::default())
    if !is_close(spec.bloom_intensity, def_spec.bloom_intensity) {
        out.bloom_intensity = spec.bloom_intensity;
    }
    if !is_close(spec.vignette, def_spec.vignette) {
        out.vignette = spec.vignette;
    }
    if !is_close3(spec.vignette_color, def_spec.vignette_color) {
        out.vignette_color = spec.vignette_color;
    }
    if !is_close(spec.saturation, def_spec.saturation) {
        out.saturation *= spec.saturation;
    }
    if !is_close(spec.contrast, def_spec.contrast) {
        out.contrast *= spec.contrast;
    }
    if !is_close(spec.temperature, 0.0) {
        out.temperature += spec.temperature;
    }
    if !is_close(spec.tint, 0.0) {
        out.tint += spec.tint;
    }
    if !is_close(spec.vibrance, 0.0) {
        out.vibrance += spec.vibrance;
    }
    if !is_close(spec.black_lift, 0.0) {
        out.black_lift = spec.black_lift;
    }
    if !is_close(spec.clarity, 0.0) {
        out.clarity += spec.clarity;
    }
    if !is_close3(spec.shadow_tint, def_spec.shadow_tint) {
        out.shadow_tint = spec.shadow_tint;
    }
    if !is_close(spec.shadow_tint_strength, 0.0) {
        out.shadow_tint_strength = spec.shadow_tint_strength;
    }
    if !is_close3(spec.highlight_tint, def_spec.highlight_tint) {
        out.highlight_tint = spec.highlight_tint;
    }
    if !is_close(spec.highlight_tint_strength, 0.0) {
        out.highlight_tint_strength = spec.highlight_tint_strength;
    }
    if !is_close3(spec.lift, [0.0, 0.0, 0.0]) {
        out.lift = [
            out.lift[0] + spec.lift[0],
            out.lift[1] + spec.lift[1],
            out.lift[2] + spec.lift[2],
        ];
    }
    if !is_close3(spec.gamma, [1.0, 1.0, 1.0]) {
        out.gamma = spec.gamma;
    }
    if !is_close3(spec.gain, [1.0, 1.0, 1.0]) {
        out.gain = spec.gain;
    }
    if !is_close(spec.halation_intensity, 0.0) {
        out.halation_intensity = spec.halation_intensity;
    }
    if !is_close(spec.promist_intensity, 0.0) {
        out.promist_intensity = spec.promist_intensity;
    }
    if !is_close(spec.anamorphic_flare, 0.0) {
        out.anamorphic_flare = spec.anamorphic_flare;
    }
    if !is_close3(spec.anamorphic_tint, def_spec.anamorphic_tint) {
        out.anamorphic_tint = spec.anamorphic_tint;
    }
    if !is_close(spec.lens_distortion, 0.0) {
        out.lens_distortion = spec.lens_distortion;
    }
    if !is_close(spec.film_grain, 0.0) {
        out.film_grain = spec.film_grain;
    }
    if !is_close(spec.aerial_density, 0.0) {
        out.aerial_density = spec.aerial_density;
    }
    if !is_close(spec.aerial_start_m, def_spec.aerial_start_m) {
        out.aerial_start_m = spec.aerial_start_m;
    }
    if !is_close3(spec.aerial_tint, def_spec.aerial_tint) {
        out.aerial_tint = spec.aerial_tint;
    }

    // Clamp to safe physical ranges
    out.bloom_intensity = out.bloom_intensity.clamp(0.0, 2.5);
    out.vignette = out.vignette.clamp(0.0, 1.0);
    out.saturation = out.saturation.clamp(0.0, 2.2);
    out.contrast = out.contrast.clamp(0.5, 1.9);
    out.temperature = out.temperature.clamp(-1.0, 1.0);
    out.tint = out.tint.clamp(-1.0, 1.0);
    out.vibrance = out.vibrance.clamp(-1.0, 1.2);
    out.black_lift = out.black_lift.clamp(0.0, 0.16);
    out.clarity = out.clarity.clamp(-0.6, 1.0);
    out.shadow_tint_strength = out.shadow_tint_strength.clamp(0.0, 1.0);
    out.highlight_tint_strength = out.highlight_tint_strength.clamp(0.0, 1.0);
    out.halation_intensity = out.halation_intensity.clamp(0.0, 1.6);
    out.promist_intensity = out.promist_intensity.clamp(0.0, 1.0);
    out.anamorphic_flare = out.anamorphic_flare.clamp(0.0, 1.8);
    out.lens_distortion = out.lens_distortion.clamp(-0.25, 0.25);
    out.film_grain = out.film_grain.clamp(0.0, 1.0);
    out.aerial_density = out.aerial_density.clamp(0.0, 1.0);
    out.aerial_start_m = out.aerial_start_m.clamp(0.5, 120.0);
    out
}

/// Resolves effective per-frame `ResolvedPost3d`, smoothly interpolating `post -> post_end` across `progress`.
pub fn resolve_effective_post(
    post: &Post3dSpec,
    post_end: Option<&Post3dSpec>,
    progress: f32,
    has_lut: bool,
) -> ResolvedPost3d {
    let a = resolve_single_post(post, has_lut);
    let Some(end_spec) = post_end else {
        return a;
    };
    let b = resolve_single_post(end_spec, has_lut);
    let p = progress.clamp(0.0, 1.0);
    let t = p * p * (3.0 - 2.0 * p); // smoothstep

    ResolvedPost3d {
        tone_map: if t < 0.5 { a.tone_map } else { b.tone_map },
        bloom_intensity: lerp(a.bloom_intensity, b.bloom_intensity, t),
        bloom_threshold: lerp(a.bloom_threshold, b.bloom_threshold, t),
        vignette: lerp(a.vignette, b.vignette, t),
        vignette_color: lerp3(a.vignette_color, b.vignette_color, t),
        chromatic_aberration: lerp(a.chromatic_aberration, b.chromatic_aberration, t),
        saturation: lerp(a.saturation, b.saturation, t),
        contrast: lerp(a.contrast, b.contrast, t),
        temperature: lerp(a.temperature, b.temperature, t),
        tint: lerp(a.tint, b.tint, t),
        vibrance: lerp(a.vibrance, b.vibrance, t),
        black_lift: lerp(a.black_lift, b.black_lift, t),
        clarity: lerp(a.clarity, b.clarity, t),
        shadow_tint: lerp3(a.shadow_tint, b.shadow_tint, t),
        shadow_tint_strength: lerp(a.shadow_tint_strength, b.shadow_tint_strength, t),
        highlight_tint: lerp3(a.highlight_tint, b.highlight_tint, t),
        highlight_tint_strength: lerp(a.highlight_tint_strength, b.highlight_tint_strength, t),
        lift: lerp3(a.lift, b.lift, t),
        gamma: lerp3(a.gamma, b.gamma, t),
        gain: lerp3(a.gain, b.gain, t),
        halation_intensity: lerp(a.halation_intensity, b.halation_intensity, t),
        promist_intensity: lerp(a.promist_intensity, b.promist_intensity, t),
        anamorphic_flare: lerp(a.anamorphic_flare, b.anamorphic_flare, t),
        anamorphic_tint: lerp3(a.anamorphic_tint, b.anamorphic_tint, t),
        lens_distortion: lerp(a.lens_distortion, b.lens_distortion, t),
        film_grain: lerp(a.film_grain, b.film_grain, t),
        aerial_density: lerp(a.aerial_density, b.aerial_density, t),
        aerial_start_m: lerp(a.aerial_start_m, b.aerial_start_m, t),
        aerial_tint: lerp3(a.aerial_tint, b.aerial_tint, t),
        lut_intensity: lerp(a.lut_intensity, b.lut_intensity, t),
    }
}

/// CPU representation of a parsed `.cube` 3D LUT (R-fastest, then G, then B).
#[derive(Debug, Clone)]
pub struct ParsedCubeLut {
    pub size: u32,
    pub rgba8: Vec<u8>,
}

/// GPU-uploaded 3D LUT texture (`TextureDimension::D3`, hardware trilinear interpolation).
pub struct GpuLut3d {
    pub size: u32,
    pub _tex: wgpu::Texture,
    pub view: wgpu::TextureView,
}

/// Parses an Adobe / DaVinci Resolve `.cube` 3D LUT string into an RGBA8 3D volume.
pub fn parse_cube_lut_str(src: &str) -> Result<ParsedCubeLut> {
    let mut size: Option<u32> = None;
    let mut domain_min = [0.0f32; 3];
    let mut domain_max = [1.0f32; 3];
    let mut entries: Vec<[f32; 3]> = Vec::new();

    for raw_line in src.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        match parts[0] {
            "TITLE" | "LUT_1D_SIZE" => continue,
            "LUT_3D_SIZE" => {
                let n: u32 = parts
                    .get(1)
                    .context("Missing LUT_3D_SIZE value")?
                    .parse()
                    .context("Invalid LUT_3D_SIZE integer")?;
                if !(2..=65).contains(&n) {
                    bail!("Unsupported LUT_3D_SIZE {} (expected 2..=65)", n);
                }
                size = Some(n);
                entries.reserve((n * n * n) as usize);
            }
            "DOMAIN_MIN" if parts.len() >= 4 => {
                domain_min = [
                    parts[1].parse().unwrap_or(0.0),
                    parts[2].parse().unwrap_or(0.0),
                    parts[3].parse().unwrap_or(0.0),
                ];
            }
            "DOMAIN_MAX" if parts.len() >= 4 => {
                domain_max = [
                    parts[1].parse().unwrap_or(1.0),
                    parts[2].parse().unwrap_or(1.0),
                    parts[3].parse().unwrap_or(1.0),
                ];
            }
            _ if parts.len() >= 3 => {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    parts[0].parse::<f32>(),
                    parts[1].parse::<f32>(),
                    parts[2].parse::<f32>(),
                ) {
                    entries.push([r, g, b]);
                }
            }
            _ => {}
        }
    }

    let n = size.context("Missing `LUT_3D_SIZE` header in .cube file")?;
    let expected = (n * n * n) as usize;
    if entries.len() != expected {
        bail!(
            "Invalid .cube LUT entry count: found {}, expected {} ({n}^3)",
            entries.len(),
            expected
        );
    }

    let inv_span = [
        1.0 / (domain_max[0] - domain_min[0]).max(1e-5),
        1.0 / (domain_max[1] - domain_min[1]).max(1e-5),
        1.0 / (domain_max[2] - domain_min[2]).max(1e-5),
    ];
    let mut rgba8 = Vec::with_capacity(expected * 4);
    for [r, g, b] in entries {
        let nr = ((r - domain_min[0]) * inv_span[0]).clamp(0.0, 1.0);
        let ng = ((g - domain_min[1]) * inv_span[1]).clamp(0.0, 1.0);
        let nb = ((b - domain_min[2]) * inv_span[2]).clamp(0.0, 1.0);
        rgba8.push((nr * 255.0).round() as u8);
        rgba8.push((ng * 255.0).round() as u8);
        rgba8.push((nb * 255.0).round() as u8);
        rgba8.push(255);
    }

    Ok(ParsedCubeLut { size: n, rgba8 })
}

pub fn load_cube_lut_file(path: &Path) -> Result<ParsedCubeLut> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("Failed reading .cube 3D LUT {}", path.display()))?;
    parse_cube_lut_str(&raw)
        .with_context(|| format!("Failed parsing .cube 3D LUT {}", path.display()))
}

pub fn upload_gpu_lut_3d(ctx: &GpuContext, label: &str, lut: &ParsedCubeLut) -> GpuLut3d {
    let n = lut.size;
    let tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: n,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    ctx.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &lut.rgba8,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(n * 4),
            rows_per_image: Some(n),
        },
        wgpu::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: n,
        },
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D3),
        ..Default::default()
    });
    GpuLut3d {
        size: n,
        _tex: tex,
        view,
    }
}

/// Creates a tiny 2x2x2 identity 3D LUT texture used as fallback when no `.cube` LUT is configured.
pub fn create_identity_lut_3d(ctx: &GpuContext) -> GpuLut3d {
    let mut rgba8 = Vec::with_capacity(8 * 4);
    for b in 0..2 {
        for g in 0..2 {
            for r in 0..2 {
                rgba8.push((r * 255) as u8);
                rgba8.push((g * 255) as u8);
                rgba8.push((b * 255) as u8);
                rgba8.push(255);
            }
        }
    }
    upload_gpu_lut_3d(
        ctx,
        "post-identity-lut3d",
        &ParsedCubeLut { size: 2, rgba8 },
    )
}
