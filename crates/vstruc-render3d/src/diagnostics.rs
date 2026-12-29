//! M8 & M9 Quality Diagnostics, Resource Reporting, and Unified AOV Encoding.
//! Provides structured, serializable reports for scene geometry, textures, atlas packing,
//! HDRI/IBL baking, and per-stage CPU/GPU timings across both `raster_pbr` and `pathtrace`.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::str::FromStr;
use vstruc_core::{CinemaLookPreset, Post3dSpec, ToneMapMode};

/// First-batch unified AOV outputs supported across both `raster_pbr` and `pathtrace`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AovKind {
    Beauty,
    Albedo,
    Normal,
    Roughness,
    Depth,
}

impl AovKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AovKind::Beauty => "beauty",
            AovKind::Albedo => "albedo",
            AovKind::Normal => "normal",
            AovKind::Roughness => "roughness",
            AovKind::Depth => "depth",
        }
    }

    pub fn all() -> &'static [AovKind] {
        &[
            AovKind::Beauty,
            AovKind::Albedo,
            AovKind::Normal,
            AovKind::Roughness,
            AovKind::Depth,
        ]
    }
}

impl FromStr for AovKind {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "beauty" => Ok(AovKind::Beauty),
            "albedo" => Ok(AovKind::Albedo),
            "normal" => Ok(AovKind::Normal),
            "roughness" => Ok(AovKind::Roughness),
            "depth" => Ok(AovKind::Depth),
            other => bail!(
                "Unknown AOV '{other}'. Supported AOVs: beauty, albedo, normal, roughness, depth"
            ),
        }
    }
}

/// Parses a comma-separated AOV list into deduplicated `AovKind`s, failing on unknown names.
pub fn parse_aov_list(spec: &str) -> Result<Vec<AovKind>> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let kind = AovKind::from_str(trimmed)?;
        if !out.contains(&kind) {
            out.push(kind);
        }
    }
    if out.is_empty() {
        bail!("AOV list cannot be empty. Supported AOVs: beauty, albedo, normal, roughness, depth");
    }
    Ok(out)
}

/// Sorts and deduplicates diagnostic timestamps (in seconds), clamping negatives to 0.0.
pub fn normalize_diagnostic_timestamps(raw: &[f32]) -> Vec<f32> {
    let mut vals: Vec<f32> = raw
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(|v| v.max(0.0))
        .collect();
    vals.sort_by(|a, b| a.total_cmp(b));
    let mut dedup: Vec<f32> = Vec::with_capacity(vals.len());
    for v in vals {
        if dedup.last().is_none_or(|prev| (v - *prev).abs() > 1e-4) {
            dedup.push(v);
        }
    }
    dedup
}

/// Builds a neutral, physically-inspectable copy of `Post3dSpec` without mutating the source spec.
/// Disables LUT, cinema look presets, bloom, halation, Pro-Mist, anamorphic streaks, vignette,
/// chromatic aberration, film grain, aerial tint, and color grading while keeping AgX tone mapping.
pub fn neutral_post_spec(orig: &Post3dSpec) -> Post3dSpec {
    Post3dSpec {
        tone_map: ToneMapMode::Agx,
        bloom_intensity: 0.0,
        bloom_threshold: orig.bloom_threshold,
        vignette: 0.0,
        chromatic_aberration: 0.0,
        saturation: 1.0,
        contrast: 1.0,
        gtao_intensity: orig.gtao_intensity,
        ssr_intensity: orig.ssr_intensity,
        max_dof_blur_px: 0.0,
        look: CinemaLookPreset::Neutral,
        look_strength: 0.0,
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
        vignette_color: [0.0, 0.0, 0.0],
        aerial_density: 0.0,
        aerial_start_m: orig.aerial_start_m,
        aerial_tint: orig.aerial_tint,
        lut_path: None,
        lut_intensity: 0.0,
    }
}

/// Optional per-frame diagnostic capture request passed to `RenderBackend::render_frame_diagnosed`.
#[derive(Debug, Clone)]
pub struct FrameDiagnosticRequest {
    pub aovs: Vec<AovKind>,
    pub include_neutral_beauty: bool,
    pub include_post_beauty: bool,
}

impl FrameDiagnosticRequest {
    pub fn from_aovs(aovs: Vec<AovKind>) -> Self {
        let want_beauty = aovs.contains(&AovKind::Beauty);
        Self {
            aovs,
            include_neutral_beauty: want_beauty,
            include_post_beauty: want_beauty,
        }
    }

    pub fn wants(&self, kind: AovKind) -> bool {
        self.aovs.contains(&kind)
    }
}

/// Output bundle returned by `RenderBackend::render_frame_diagnosed`.
#[derive(Debug, Clone)]
pub struct FrameDiagnosticOutput {
    pub width: u32,
    pub height: u32,
    pub beauty_post: Option<Vec<u8>>,
    pub beauty_neutral: Option<Vec<u8>>,
    pub aovs: BTreeMap<AovKind, Vec<u8>>,
    pub timing: FrameTimingReport,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextureResourceReport {
    pub logical_material: String,
    pub slot: String,
    pub source_path: Option<String>,
    pub source_width: u32,
    pub source_height: u32,
    pub source_bytes: u64,
    pub srgb_or_linear: String,
    pub channel_semantics: String,
    pub runtime_width: u32,
    pub runtime_height: u32,
    pub runtime_bytes: u64,
    pub scaled: bool,
    pub fallback: bool,
    pub overflow: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TexturePackingReport {
    pub logical_material: String,
    pub slot: String,
    pub atlas_or_page_id: String,
    pub tile_rect: [f32; 4],
    pub source_resolution: [u32; 2],
    pub actual_resolution: [u32; 2],
    pub mip_count: u32,
    pub anisotropy: u16,
    pub quality_tier: String,
    pub hero: bool,
    pub overflow_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IblReport {
    pub source_path: Option<String>,
    pub source_width: u32,
    pub source_height: u32,
    pub source_format: String,
    pub use_hdri: bool,
    pub env_size: u32,
    pub irradiance_size: u32,
    pub prefilter_size: u32,
    pub prefilter_mips: u32,
    pub bake_ms: f64,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FrameTimingReport {
    pub prepare_ms: f64,
    pub cache_lookup_ms: f64,
    pub ibl_ms: f64,
    pub bvh_ms: f64,
    pub texture_pack_ms: f64,
    pub render_submit_ms: f64,
    pub gpu_wait_ms: f64,
    pub denoise_ms: f64,
    pub screen_fx_ms: f64,
    pub post_ms: f64,
    pub readback_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SceneResourceReport {
    pub scene_id: String,
    pub world_id: Option<String>,
    pub shot_id: Option<String>,
    pub backend: String,
    pub quality: String,
    pub seed: u64,
    pub mesh_count: usize,
    pub triangle_count: usize,
    pub material_count: usize,
    pub gltf_object_count: usize,
    pub light_count: usize,
    pub vfx_count: usize,
    pub world_cache_hit: bool,
    pub dynamic_geometry: bool,
    pub textures: Vec<TextureResourceReport>,
    pub packing: Vec<TexturePackingReport>,
    pub ibl: IblReport,
    pub warnings: Vec<String>,
}

// ============================================================================
// Unified AOV RGBA8 Visualization Encoders (shared by RasterPbr & PathTrace)
// ============================================================================

#[inline]
pub fn linear_to_srgb_u8(v: f32) -> u8 {
    let x = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let s = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
pub fn unorm_u8(v: f32) -> u8 {
    let x = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    (x * 255.0).round() as u8
}

/// Converts IEEE 754 half-precision float16 bits to f32.
#[inline]
pub fn f16_bits_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1f) as u32;
    let mant = (h & 0x03ff) as u32;
    let bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e = 127 - 14;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03ff;
            sign | (e << 23) | (m << 13)
        }
    } else if exp == 31 {
        sign | 0x7f80_0000 | (mant << 13)
    } else {
        sign | ((exp + 127 - 15) << 23) | (mant << 13)
    };
    f32::from_bits(bits)
}

/// Encodes a world-space normal into visualization RGB (`n * 0.5 + 0.5`), leaving sky sentinel `(0,0,0)` black.
#[inline]
pub fn encode_normal_px(nx: f32, ny: f32, nz: f32) -> [u8; 4] {
    let len2 = nx * nx + ny * ny + nz * nz;
    if !len2.is_finite() || len2 < 1e-4 {
        return [0, 0, 0, 255];
    }
    let inv = 1.0 / len2.sqrt();
    [
        unorm_u8(nx * inv * 0.5 + 0.5),
        unorm_u8(ny * inv * 0.5 + 0.5),
        unorm_u8(nz * inv * 0.5 + 0.5),
        255,
    ]
}

/// Encodes linear distance in meters into a high-contrast grayscale depth visualization
/// (bright = near camera, dark = distant, pure black = sky >= 900m).
#[inline]
pub fn encode_linear_depth_px(depth_m: f32) -> [u8; 4] {
    if !depth_m.is_finite() || depth_m >= 900.0 || depth_m < 0.0 {
        return [0, 0, 0, 255];
    }
    let v = (1.0 / (1.0 + depth_m * 0.14)).clamp(0.0, 1.0);
    let g = unorm_u8(v);
    [g, g, g, 255]
}

#[inline]
pub fn encode_roughness_px(roughness: f32) -> [u8; 4] {
    let g = unorm_u8(roughness);
    [g, g, g, 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_json_roundtrip_and_aov_parsing() {
        let rep = SceneResourceReport {
            scene_id: "material_chart".into(),
            world_id: Some("w0".into()),
            shot_id: Some("s01".into()),
            backend: "raster_pbr".into(),
            quality: "standard".into(),
            seed: 42,
            mesh_count: 12,
            triangle_count: 4800,
            material_count: 8,
            gltf_object_count: 1,
            light_count: 3,
            vfx_count: 0,
            world_cache_hit: false,
            dynamic_geometry: false,
            textures: vec![TextureResourceReport {
                logical_material: "hero_asphalt".into(),
                slot: "albedo".into(),
                source_path: Some("assets/materials/calibration_pbr_2k/albedo.png".into()),
                source_width: 2048,
                source_height: 2048,
                source_bytes: 2048 * 2048 * 4,
                srgb_or_linear: "srgb".into(),
                channel_semantics: "RGB=albedo, A=opacity".into(),
                runtime_width: 2048,
                runtime_height: 2048,
                runtime_bytes: 2048 * 2048 * 4,
                scaled: false,
                fallback: false,
                overflow: false,
            }],
            packing: Vec::new(),
            ibl: IblReport {
                source_path: Some("assets/hdri/studio_daylight_2k.hdr".into()),
                source_width: 2048,
                source_height: 1024,
                source_format: "Radiance HDR".into(),
                use_hdri: true,
                env_size: 512,
                irradiance_size: 32,
                prefilter_size: 256,
                prefilter_mips: 6,
                bake_ms: 12.5,
                fallback_reason: None,
            },
            warnings: Vec::new(),
        };
        let json = serde_json::to_string_pretty(&rep).expect("serialize");
        let parsed: SceneResourceReport = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.scene_id, "material_chart");
        assert_eq!(parsed.textures[0].source_width, 2048);
        assert!(parsed.ibl.use_hdri);

        let aovs = parse_aov_list("beauty,albedo,normal,roughness,depth,albedo").expect("parse");
        assert_eq!(aovs.len(), 5);
        assert!(parse_aov_list("beauty,invalid_pass").is_err());
        assert!(parse_aov_list("").is_err());
    }

    #[test]
    fn diagnostic_timestamps_sort_and_deduplicate() {
        let out = normalize_diagnostic_timestamps(&[2.5, 0.0, 1.0, 1.00001, -0.5, 2.5]);
        assert_eq!(out, vec![0.0, 1.0, 2.5]);
    }

    #[test]
    fn neutral_post_does_not_mutate_original_spec() {
        let mut orig = Post3dSpec::default();
        orig.look = CinemaLookPreset::WongKarWai;
        orig.halation_intensity = 0.8;
        orig.promist_intensity = 0.45;
        orig.anamorphic_flare = 0.6;
        orig.lut_path = Some(std::path::PathBuf::from("look.cube"));
        let neutral = neutral_post_spec(&orig);
        assert_eq!(orig.look, CinemaLookPreset::WongKarWai);
        assert_eq!(orig.halation_intensity, 0.8);
        assert!(orig.lut_path.is_some());
        assert_eq!(neutral.look, CinemaLookPreset::Neutral);
        assert_eq!(neutral.halation_intensity, 0.0);
        assert_eq!(neutral.promist_intensity, 0.0);
        assert_eq!(neutral.anamorphic_flare, 0.0);
        assert!(neutral.lut_path.is_none());
    }
}
