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
    #[serde(default)]
    pub bvh_refit_ms: f64,
    #[serde(default)]
    pub bvh_rebuild_count: u32,
    #[serde(default)]
    pub bvh_refit_count: u32,
    pub texture_pack_ms: f64,
    pub render_submit_ms: f64,
    pub gpu_wait_ms: f64,
    #[serde(default)]
    pub spp_requested: u32,
    #[serde(default)]
    pub spp_effective_avg: f32,
    #[serde(default)]
    pub spp_chunks: u32,
    #[serde(default)]
    pub spp_chunk_ms: Vec<f64>,
    #[serde(default)]
    pub temporal_enabled: bool,
    #[serde(default)]
    pub temporal_history_reset: bool,
    #[serde(default)]
    pub temporal_valid_ratio: f32,
    pub denoise_ms: f64,
    pub screen_fx_ms: f64,
    pub post_ms: f64,
    pub readback_ms: f64,
    pub total_ms: f64,
    /// M14: Large-world draw call, GPU instancing, culling, LOD, and peak process RSS telemetry.
    #[serde(default)]
    pub draw_calls: u32,
    #[serde(default)]
    pub instances_total: u32,
    #[serde(default)]
    pub instances_visible: u32,
    #[serde(default)]
    pub culled_frustum: u32,
    #[serde(default)]
    pub culled_distance_lod: u32,
    #[serde(default)]
    pub culled_screen_size: u32,
    #[serde(default)]
    pub peak_rss_mb: f64,
}

/// M14/M15: Aggregated multi-frame performance & memory statistics for diagnostic & acceptance reports.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimingSummaryStats {
    pub frame_count: usize,
    pub cold_prepare_ms: f64,
    pub world_cache_hits: usize,
    pub frame_mean_ms: f64,
    pub frame_p50_ms: f64,
    pub frame_p95_ms: f64,
    pub peak_rss_mb: f64,
    pub avg_draw_calls: f64,
    pub avg_instances_visible: f64,
    pub avg_culled_total: f64,
}

/// Queries the current process peak resident set size (RSS) in MiB using OS `getrusage`.
#[cfg(unix)]
pub fn current_peak_rss_mb() -> f64 {
    #[repr(C)]
    struct TimeVal {
        tv_sec: i64,
        tv_usec: i64,
    }
    #[repr(C)]
    struct RUsage {
        ru_utime: TimeVal,
        ru_stime: TimeVal,
        ru_maxrss: i64,
        _rest: [i64; 13],
    }
    extern "C" {
        fn getrusage(who: i32, usage: *mut RUsage) -> i32;
    }
    const RUSAGE_SELF: i32 = 0;
    let mut ru = std::mem::MaybeUninit::<RUsage>::zeroed();
    let rc = unsafe { getrusage(RUSAGE_SELF, ru.as_mut_ptr()) };
    if rc != 0 {
        return 0.0;
    }
    let maxrss = unsafe { ru.assume_init().ru_maxrss }.max(0) as f64;
    // On macOS/BSD ru_maxrss is in bytes; on Linux it is in KiB.
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
    let mb = maxrss / (1024.0 * 1024.0);
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "freebsd")))]
    let mb = maxrss / 1024.0;
    (mb * 100.0).round() / 100.0
}

#[cfg(not(unix))]
pub fn current_peak_rss_mb() -> f64 {
    0.0
}

/// Computes P50/Mean/P95 render times, peak RSS, and average culling stats across a sequence of frames.
pub fn summarize_timings(
    frames: &[FrameTimingReport],
    world_cache_hits: usize,
) -> TimingSummaryStats {
    if frames.is_empty() {
        return TimingSummaryStats {
            world_cache_hits,
            peak_rss_mb: current_peak_rss_mb(),
            ..Default::default()
        };
    }
    let mut totals: Vec<f64> = frames.iter().map(|f| f.total_ms).collect();
    totals.sort_by(|a, b| a.total_cmp(b));
    let n = totals.len();
    let mean = totals.iter().sum::<f64>() / n as f64;
    let p50 = totals[n / 2];
    let p95_idx = ((n as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(n - 1);
    let p95 = totals[p95_idx];
    let cold_prepare_ms = frames.iter().map(|f| f.prepare_ms).fold(0.0f64, f64::max);
    let peak_rss_mb = frames
        .iter()
        .map(|f| f.peak_rss_mb)
        .fold(current_peak_rss_mb(), f64::max);
    let avg_draw_calls = frames.iter().map(|f| f.draw_calls as f64).sum::<f64>() / n as f64;
    let avg_instances_visible = frames
        .iter()
        .map(|f| f.instances_visible as f64)
        .sum::<f64>()
        / n as f64;
    let avg_culled_total = frames
        .iter()
        .map(|f| (f.culled_frustum + f.culled_distance_lod + f.culled_screen_size) as f64)
        .sum::<f64>()
        / n as f64;

    TimingSummaryStats {
        frame_count: n,
        cold_prepare_ms: (cold_prepare_ms * 100.0).round() / 100.0,
        world_cache_hits,
        frame_mean_ms: (mean * 100.0).round() / 100.0,
        frame_p50_ms: (p50 * 100.0).round() / 100.0,
        frame_p95_ms: (p95 * 100.0).round() / 100.0,
        peak_rss_mb: (peak_rss_mb * 100.0).round() / 100.0,
        avg_draw_calls: (avg_draw_calls * 100.0).round() / 100.0,
        avg_instances_visible: (avg_instances_visible * 100.0).round() / 100.0,
        avg_culled_total: (avg_culled_total * 100.0).round() / 100.0,
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LightDiagnosticReport {
    pub index: usize,
    pub kind: String,
    pub input_unit: String,
    pub input_value: f32,
    pub resolved_physical_value: f32,
    pub resolved_physical_unit: String,
    pub scene_intensity: f32,
    pub conversion_note: String,
    pub temperature_k: Option<f32>,
    pub resolved_rgb: [f32; 3],
    pub radius_m: f32,
    pub area_m2: Option<f32>,
    pub attenuation_model: String,
    pub ies_profile: Option<String>,
    pub cast_shadow_requested: bool,
    pub shadow_budget_assigned: String,
    pub shadow_skip_reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShadowBudgetReport {
    pub csm_cascades_used: usize,
    pub csm_cascades_max: usize,
    pub csm_resolution: u32,
    pub local_slots_used: usize,
    pub local_slots_max: usize,
    pub local_resolution: u32,
    pub point_slots_used: usize,
    pub point_slots_max: usize,
    pub point_resolution: u32,
    pub skipped_casters: usize,
}

/// M12: Quantitative neutral-frame parity metric comparing `raster_pbr` vs `pathtrace` reference.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackendParityMetric {
    pub shot_id: String,
    pub timestamp_sec: f32,
    pub width: u32,
    pub height: u32,
    pub pathtrace_spp: u32,
    pub rgb_rmse: f64,
    pub rgb_mae: f64,
    pub luma_rmse: f64,
    pub raster_mean_luma: f64,
    pub pathtrace_mean_luma: f64,
    pub luma_ratio: f64,
    pub dark_region_mae: f64,
    pub bright_region_mae: f64,
}

/// Computes per-pixel sRGB and luma parity metrics between two same-size RGBA8 neutral beauty frames.
pub fn compute_rgba_parity_metric(
    shot_id: impl Into<String>,
    timestamp_sec: f32,
    width: u32,
    height: u32,
    pathtrace_spp: u32,
    raster_rgba: &[u8],
    pathtrace_rgba: &[u8],
) -> BackendParityMetric {
    let n_px = (raster_rgba.len().min(pathtrace_rgba.len()) / 4).max(1);
    let mut rgb_sq = 0.0f64;
    let mut rgb_abs = 0.0f64;
    let mut luma_sq = 0.0f64;
    let mut r_luma_sum = 0.0f64;
    let mut p_luma_sum = 0.0f64;
    let mut dark_abs = 0.0f64;
    let mut dark_n = 0usize;
    let mut bright_abs = 0.0f64;
    let mut bright_n = 0usize;

    for i in 0..n_px {
        let o = i * 4;
        let rr = raster_rgba[o] as f64 / 255.0;
        let rg = raster_rgba[o + 1] as f64 / 255.0;
        let rb = raster_rgba[o + 2] as f64 / 255.0;
        let pr = pathtrace_rgba[o] as f64 / 255.0;
        let pg = pathtrace_rgba[o + 1] as f64 / 255.0;
        let pb = pathtrace_rgba[o + 2] as f64 / 255.0;

        let dr = rr - pr;
        let dg = rg - pg;
        let db = rb - pb;
        rgb_sq += (dr * dr + dg * dg + db * db) / 3.0;
        let px_mae = (dr.abs() + dg.abs() + db.abs()) / 3.0;
        rgb_abs += px_mae;

        let rl = 0.2126 * rr + 0.7152 * rg + 0.0722 * rb;
        let pl = 0.2126 * pr + 0.7152 * pg + 0.0722 * pb;
        r_luma_sum += rl;
        p_luma_sum += pl;
        luma_sq += (rl - pl) * (rl - pl);

        if pl < 0.25 {
            dark_abs += (rl - pl).abs();
            dark_n += 1;
        } else if pl > 0.55 {
            bright_abs += (rl - pl).abs();
            bright_n += 1;
        }
    }

    let nf = n_px as f64;
    let raster_mean_luma = r_luma_sum / nf;
    let pathtrace_mean_luma = p_luma_sum / nf;
    BackendParityMetric {
        shot_id: shot_id.into(),
        timestamp_sec,
        width,
        height,
        pathtrace_spp,
        rgb_rmse: (rgb_sq / nf).sqrt(),
        rgb_mae: rgb_abs / nf,
        luma_rmse: (luma_sq / nf).sqrt(),
        raster_mean_luma,
        pathtrace_mean_luma,
        luma_ratio: raster_mean_luma / pathtrace_mean_luma.max(1e-5),
        dark_region_mae: if dark_n > 0 {
            dark_abs / dark_n as f64
        } else {
            0.0
        },
        bright_region_mae: if bright_n > 0 {
            bright_abs / bright_n as f64
        } else {
            0.0
        },
    }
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
    #[serde(default)]
    pub lights: Vec<LightDiagnosticReport>,
    #[serde(default)]
    pub shadow_budget: ShadowBudgetReport,
    pub warnings: Vec<String>,
}

// ============================================================================
// Unified AOV RGBA8 Visualization Encoders (shared by RasterPbr & PathTrace)
// ============================================================================

#[inline]
pub fn linear_to_srgb_u8(v: f32) -> u8 {
    let x = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let s = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
pub fn unorm_u8(v: f32) -> u8 {
    let x = if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    };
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
            lights: Vec::new(),
            shadow_budget: ShadowBudgetReport::default(),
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
