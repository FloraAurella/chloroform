//! PBR material definitions, external texture decoding, and procedural real-world PBR texture synthesis.

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use vstruc_core::{
    AssetQualityTier, Material3dSpec, ProceduralMaterialKind, ResolvedSurfaceLayers,
    ShadingModel3d, SurfaceLayerPreset,
};

/// M11: Bit-identical 8 × `vec4<f32>` (128-byte) GPU payload shared verbatim between
/// `MaterialUniformGpu` (`pbr.wgsl` / `glass.wgsl`) and `GpuPtMaterial` (`pathtrace.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SurfaceLayersGpu {
    pub layer_macro: [f32; 4], // [macro_scale, macro_albedo_var, macro_rough_var, micro_fade_dist]
    pub layer_micro: [f32; 4], // [micro_scale, micro_normal_str, micro_rough_var, alpha_cutoff]
    pub layer_wear: [f32; 4],  // [wear_str, wear_edge_bias, wear_rough, wear_metallic]
    pub layer_wear_col: [f32; 4], // [wear_r, wear_g, wear_b, cavity_dirt_str]
    pub layer_dirt: [f32; 4],  // [dirt_str, dust_up_str, wall_foot_h, wall_foot_str]
    pub layer_dirt_col: [f32; 4], // [dirt_r, dirt_g, dirt_b, dirt_rough]
    pub layer_wet: [f32; 4],   // [wetness, rain_exposure, puddle_str, porosity]
    pub layer_wet_extra: [f32; 4], // [puddle_level, 0, 0, 0]
}

impl SurfaceLayersGpu {
    pub fn from_layers(l: &ResolvedSurfaceLayers, alpha_cutoff: f32) -> Self {
        Self {
            layer_macro: [
                l.macro_scale,
                l.macro_albedo_var,
                l.macro_roughness_var,
                l.micro_fade_distance,
            ],
            layer_micro: [
                l.micro_scale,
                l.micro_normal_strength,
                l.micro_roughness_var,
                alpha_cutoff.clamp(0.0, 1.0),
            ],
            layer_wear: [
                l.wear_strength,
                l.wear_edge_bias,
                l.wear_roughness,
                l.wear_metallic,
            ],
            layer_wear_col: [
                l.wear_color[0],
                l.wear_color[1],
                l.wear_color[2],
                l.cavity_dirt_strength,
            ],
            layer_dirt: [
                l.dirt_strength,
                l.dust_up_strength,
                l.wall_foot_height,
                l.wall_foot_strength,
            ],
            layer_dirt_col: [
                l.dirt_color[0],
                l.dirt_color[1],
                l.dirt_color[2],
                l.dirt_roughness,
            ],
            layer_wet: [l.wetness, l.rain_exposure, l.puddle_strength, l.porosity],
            layer_wet_extra: [l.puddle_level, 0.0, 0.0, 0.0],
        }
    }
}

impl Default for SurfaceLayersGpu {
    fn default() -> Self {
        Self::from_layers(&ResolvedSurfaceLayers::default(), 0.0)
    }
}

#[derive(Debug, Clone)]
pub struct CpuTexture {
    pub width: u32,
    pub height: u32,
    pub srgb: bool,
    pub rgba: Vec<u8>,
}

impl CpuTexture {
    pub fn solid_rgba(r: u8, g: u8, b: u8, a: u8, srgb: bool) -> Self {
        Self {
            width: 1,
            height: 1,
            srgb,
            rgba: vec![r, g, b, a],
        }
    }

    pub fn white_srgb() -> Self {
        Self::solid_rgba(255, 255, 255, 255, true)
    }

    pub fn flat_normal() -> Self {
        Self::solid_rgba(128, 128, 255, 255, false)
    }

    pub fn default_orm() -> Self {
        // R = AO (1.0), G = Roughness (1.0, multiplied by factor), B = Metallic (1.0, multiplied by factor)
        Self::solid_rgba(255, 255, 255, 255, false)
    }
}

#[derive(Debug, Clone)]
pub struct CpuMaterial {
    pub name: String,
    pub shading_model: ShadingModel3d,
    pub base_color: [f32; 4],
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: [f32; 3],
    pub uv_scale: f32,
    pub ior: f32,
    pub transmission: f32,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub absorption_distance: f32,
    pub alpha_cutoff: f32,
    /// M11: Resolved 7-layer physical surface parameters (Macro / Micro / Wear / Dirt / Wetness).
    pub layers: ResolvedSurfaceLayers,
    /// M9: Asset quality tier (`preview|standard|high|hero|cinema|reference`).
    pub quality_tier: AssetQualityTier,
    /// M9: Explicitly protect 2K/4K hero fidelity in PathTrace tiered texture pages.
    pub hero: bool,
    /// M9: Optional logical catalog asset ID.
    pub asset_id: Option<String>,
    /// M8/M9: Source path / URI per slot `[albedo, normal, orm, emissive]`.
    pub texture_sources: [Option<String>; 4],
    /// M8/M9: On-disk or encoded source byte size per slot `[albedo, normal, orm, emissive]`.
    pub texture_source_bytes: [u64; 4],
    pub albedo_tex: CpuTexture,
    pub normal_tex: CpuTexture,
    /// Packed ORM texture: R = Ambient Occlusion, G = Roughness, B = Metallic (glTF 2.0 convention!).
    pub orm_tex: CpuTexture,
    pub emissive_tex: CpuTexture,
}

impl Default for CpuMaterial {
    fn default() -> Self {
        Self {
            name: "default".into(),
            shading_model: ShadingModel3d::StandardPbr,
            base_color: [0.8, 0.8, 0.8, 1.0],
            roughness: 0.55,
            metallic: 0.0,
            emissive: [0.0, 0.0, 0.0],
            uv_scale: 1.0,
            ior: 1.5,
            transmission: 0.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.08,
            absorption_distance: 0.25,
            alpha_cutoff: 0.0,
            layers: ResolvedSurfaceLayers::default(),
            quality_tier: AssetQualityTier::Standard,
            hero: false,
            asset_id: None,
            texture_sources: [None, None, None, None],
            texture_source_bytes: [0; 4],
            albedo_tex: CpuTexture::white_srgb(),
            normal_tex: CpuTexture::flat_normal(),
            orm_tex: CpuTexture::default_orm(),
            emissive_tex: CpuTexture::white_srgb(),
        }
    }
}

pub fn build_material_from_spec(
    name: impl Into<String>,
    spec: &Material3dSpec,
    base_dir: &Path,
) -> Result<CpuMaterial> {
    let mut mat = if let Some(kind) = spec.procedural {
        let mut pm = generate_procedural_pbr(kind, 1024);
        let tag = format!("procedural://{:?}", kind);
        pm.texture_sources = [
            Some(format!("{tag}#albedo")),
            Some(format!("{tag}#normal")),
            Some(format!("{tag}#orm")),
            None,
        ];
        pm.texture_source_bytes = [
            pm.albedo_tex.rgba.len() as u64,
            pm.normal_tex.rgba.len() as u64,
            pm.orm_tex.rgba.len() as u64,
            0,
        ];
        pm
    } else {
        CpuMaterial::default()
    };
    mat.name = name.into();
    mat.shading_model = spec.shading_model;
    mat.uv_scale = spec.uv_scale.max(0.01);
    mat.ior = spec.ior.clamp(1.0, 2.8);
    mat.transmission = spec.transmission.clamp(0.0, 1.0);
    mat.clearcoat = spec.clearcoat.clamp(0.0, 1.0);
    mat.clearcoat_roughness = spec.clearcoat_roughness.clamp(0.02, 0.6);
    mat.absorption_distance = spec.absorption_distance.max(0.01);
    if spec.alpha_cutoff > 0.0 {
        mat.alpha_cutoff = spec.alpha_cutoff.clamp(0.0, 1.0);
    }
    if spec.surface_preset != SurfaceLayerPreset::None || spec.layers.is_some() {
        mat.layers = spec.surface_preset.resolve(spec.layers.as_ref());
    }
    if let Some(qt) = spec.quality_tier {
        mat.quality_tier = qt;
    }
    mat.hero = spec.hero || mat.quality_tier.is_hero_priority();
    if spec.asset_id.is_some() {
        mat.asset_id = spec.asset_id.clone();
    }
    mat.emissive = [
        spec.emissive[0] * spec.emissive_strength,
        spec.emissive[1] * spec.emissive_strength,
        spec.emissive[2] * spec.emissive_strength,
    ];

    if spec.procedural.is_none() {
        mat.base_color = spec.base_color;
        mat.roughness = spec.roughness.clamp(0.02, 1.0);
        mat.metallic = spec.metallic.clamp(0.0, 1.0);
    } else {
        let is_default_tint = (spec.base_color[0] - 0.8).abs() < 1e-3
            && (spec.base_color[1] - 0.8).abs() < 1e-3
            && (spec.base_color[2] - 0.8).abs() < 1e-3;
        if !is_default_tint {
            mat.base_color = spec.base_color;
        }
    }

    if let Some(p) = &spec.albedo_map {
        let resolved = resolve_path(p, base_dir);
        let (tex, bytes) = load_texture_file_with_size(&resolved, true)?;
        mat.albedo_tex = tex;
        mat.texture_sources[0] = Some(resolved.display().to_string());
        mat.texture_source_bytes[0] = bytes;
    }
    if let Some(p) = &spec.normal_map {
        let resolved = resolve_path(p, base_dir);
        let (tex, bytes) = load_texture_file_with_size(&resolved, false)?;
        mat.normal_tex = tex;
        mat.texture_sources[1] = Some(resolved.display().to_string());
        mat.texture_source_bytes[1] = bytes;
    }
    if let Some(p) = &spec.roughness_metallic_map {
        let resolved = resolve_path(p, base_dir);
        let (tex, bytes) = load_texture_file_with_size(&resolved, false)?;
        mat.orm_tex = tex;
        mat.texture_sources[2] = Some(resolved.display().to_string());
        mat.texture_source_bytes[2] = bytes;
    }
    Ok(mat)
}

/// Applies a declarative `Material3dSpec` override on top of an existing glTF `CpuMaterial`,
/// preserving embedded PBR textures whenever no replacement texture path is specified.
pub fn apply_material_override(
    base: &CpuMaterial,
    spec: &Material3dSpec,
    base_dir: &Path,
) -> Result<CpuMaterial> {
    let mut mat = if let Some(kind) = spec.procedural {
        let mut pm = generate_procedural_pbr(kind, 1024);
        let tag = format!("procedural://{:?}", kind);
        pm.texture_sources = [
            Some(format!("{tag}#albedo")),
            Some(format!("{tag}#normal")),
            Some(format!("{tag}#orm")),
            None,
        ];
        pm.texture_source_bytes = [
            pm.albedo_tex.rgba.len() as u64,
            pm.normal_tex.rgba.len() as u64,
            pm.orm_tex.rgba.len() as u64,
            0,
        ];
        pm
    } else {
        base.clone()
    };
    mat.name = base.name.clone();
    mat.shading_model = spec.shading_model;
    mat.uv_scale = spec.uv_scale.max(0.01);
    mat.ior = spec.ior.clamp(1.0, 2.8);
    mat.transmission = spec.transmission.clamp(0.0, 1.0);
    mat.clearcoat = spec.clearcoat.clamp(0.0, 1.0);
    mat.clearcoat_roughness = spec.clearcoat_roughness.clamp(0.02, 0.6);
    mat.absorption_distance = spec.absorption_distance.max(0.01);
    if spec.alpha_cutoff > 0.0 {
        mat.alpha_cutoff = spec.alpha_cutoff.clamp(0.0, 1.0);
    }
    if spec.surface_preset != SurfaceLayerPreset::None || spec.layers.is_some() {
        mat.layers = spec.surface_preset.resolve(spec.layers.as_ref());
    }
    if let Some(qt) = spec.quality_tier {
        mat.quality_tier = qt;
    }
    if spec.hero || mat.quality_tier.is_hero_priority() {
        mat.hero = true;
    }
    if spec.asset_id.is_some() {
        mat.asset_id = spec.asset_id.clone();
    }

    let is_default_tint = (spec.base_color[0] - 0.8).abs() < 1e-3
        && (spec.base_color[1] - 0.8).abs() < 1e-3
        && (spec.base_color[2] - 0.8).abs() < 1e-3;
    if !is_default_tint {
        mat.base_color = spec.base_color;
    }
    if (spec.roughness - 0.55).abs() > 1e-3 {
        mat.roughness = spec.roughness.clamp(0.02, 1.0);
    }
    if spec.metallic > 1e-4 {
        mat.metallic = spec.metallic.clamp(0.0, 1.0);
    }
    if spec.emissive[0] > 0.0 || spec.emissive[1] > 0.0 || spec.emissive[2] > 0.0 {
        mat.emissive = [
            spec.emissive[0] * spec.emissive_strength,
            spec.emissive[1] * spec.emissive_strength,
            spec.emissive[2] * spec.emissive_strength,
        ];
    }
    if let Some(p) = &spec.albedo_map {
        let resolved = resolve_path(p, base_dir);
        let (tex, bytes) = load_texture_file_with_size(&resolved, true)?;
        mat.albedo_tex = tex;
        mat.texture_sources[0] = Some(resolved.display().to_string());
        mat.texture_source_bytes[0] = bytes;
        if is_default_tint {
            mat.base_color = [1.0, 1.0, 1.0, 1.0];
        }
    }
    if let Some(p) = &spec.normal_map {
        let resolved = resolve_path(p, base_dir);
        let (tex, bytes) = load_texture_file_with_size(&resolved, false)?;
        mat.normal_tex = tex;
        mat.texture_sources[1] = Some(resolved.display().to_string());
        mat.texture_source_bytes[1] = bytes;
    }
    if let Some(p) = &spec.roughness_metallic_map {
        let resolved = resolve_path(p, base_dir);
        let (tex, bytes) = load_texture_file_with_size(&resolved, false)?;
        mat.orm_tex = tex;
        mat.texture_sources[2] = Some(resolved.display().to_string());
        mat.texture_source_bytes[2] = bytes;
    }
    Ok(mat)
}

fn resolve_path(p: &Path, base_dir: &Path) -> std::path::PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(p)
    }
}

pub fn load_texture_file(path: &Path, srgb: bool) -> Result<CpuTexture> {
    Ok(load_texture_file_with_size(path, srgb)?.0)
}

pub fn load_texture_file_with_size(path: &Path, srgb: bool) -> Result<(CpuTexture, u64)> {
    let file_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let img = image::open(path)
        .with_context(|| format!("Failed to load 3D PBR texture {}", path.display()))?
        .to_rgba8();
    let (width, height) = img.dimensions();
    let rgba = img.into_raw();
    let bytes = if file_bytes > 0 {
        file_bytes
    } else {
        rgba.len() as u64
    };
    Ok((
        CpuTexture {
            width,
            height,
            srgb,
            rgba,
        },
        bytes,
    ))
}

/// Deterministic tileable hash & fBm noise for seamless real-world PBR textures.
#[inline]
fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374761393)
        .wrapping_add((y as u32).wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(1442695041));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0x00ff_ffff) as f32 / 16_777_215.0
}

fn tile_value_noise(u: f32, v: f32, period: i32, seed: u32) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - xi as f32;
    let yf = y - yi as f32;
    let sx = xf * xf * (3.0 - 2.0 * xf);
    let sy = yf * yf * (3.0 - 2.0 * yf);
    let x0 = xi.rem_euclid(period);
    let x1 = (xi + 1).rem_euclid(period);
    let y0 = yi.rem_euclid(period);
    let y1 = (yi + 1).rem_euclid(period);
    let n00 = hash2(x0, y0, seed);
    let n10 = hash2(x1, y0, seed);
    let n01 = hash2(x0, y1, seed);
    let n11 = hash2(x1, y1, seed);
    let nx0 = n00 + (n10 - n00) * sx;
    let nx1 = n01 + (n11 - n01) * sx;
    nx0 + (nx1 - nx0) * sy
}

fn tile_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut p = base_period.max(1);
    for o in 0..octaves {
        sum += amp * tile_value_noise(u, v, p, seed.wrapping_add(o * 97));
        norm += amp;
        amp *= 0.5;
        p *= 2;
    }
    sum / norm.max(1e-5)
}

/// Tileable Worley / Voronoi cellular noise returning `(f1_dist, f2_minus_f1_edge, cell_hash)`.
/// Gives stone aggregate, asphalt cracks, chipped plaster, and weathered masonry razor-crisp photoreal detail.
fn tile_voronoi(u: f32, v: f32, period: i32, seed: u32) -> (f32, f32, f32) {
    let p = period.max(1);
    let gx = u * p as f32;
    let gy = v * p as f32;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let mut f1 = 9.0f32;
    let mut f2 = 9.0f32;
    let mut cid = 0.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = ix + dx;
            let cy = iy + dy;
            let wx = cx.rem_euclid(p);
            let wy = cy.rem_euclid(p);
            let jx = hash2(wx, wy, seed);
            let jy = hash2(wx, wy, seed.wrapping_add(313));
            let px = cx as f32 + 0.12 + jx * 0.76;
            let py = cy as f32 + 0.12 + jy * 0.76;
            let d = ((gx - px) * (gx - px) + (gy - py) * (gy - py)).sqrt();
            if d < f1 {
                f2 = f1;
                f1 = d;
                cid = hash2(wx, wy, seed.wrapping_add(733));
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1, (f2 - f1).max(0.0), cid)
}

fn height_to_normal_map_rect(heights: &[f32], w: u32, h: u32, strength: f32) -> CpuTexture {
    let sw = w as usize;
    let sh = h as usize;
    let mut rgba = vec![0u8; sw * sh * 4];
    for y in 0..sh {
        let ym = (y + sh - 1) % sh;
        let yp = (y + 1) % sh;
        for x in 0..sw {
            let xm = (x + sw - 1) % sw;
            let xp = (x + 1) % sw;
            let tl = heights[ym * sw + xm];
            let t = heights[ym * sw + x];
            let tr = heights[ym * sw + xp];
            let l = heights[y * sw + xm];
            let r = heights[y * sw + xp];
            let bl = heights[yp * sw + xm];
            let b = heights[yp * sw + x];
            let br = heights[yp * sw + xp];
            let dx = ((tr + 2.0 * r + br) - (tl + 2.0 * l + bl)) * 0.25;
            let dy = ((bl + 2.0 * b + br) - (tl + 2.0 * t + tr)) * 0.25;
            let nx = -dx * strength;
            let ny = -dy * strength;
            let nz = 1.0f32;
            let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();
            let idx = (y * sw + x) * 4;
            rgba[idx] = ((nx * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            rgba[idx + 1] = ((ny * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            rgba[idx + 2] = ((nz * inv * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }
    CpuTexture {
        width: w,
        height: h,
        srgb: false,
        rgba,
    }
}

fn height_to_normal_map(heights: &[f32], size: u32, strength: f32) -> CpuTexture {
    height_to_normal_map_rect(heights, size, size, strength)
}

/// Generates (and process-caches) seamless procedural real-world Albedo + Normal + ORM PBR materials.
pub fn generate_procedural_pbr(kind: ProceduralMaterialKind, size: u32) -> CpuMaterial {
    static CACHE: OnceLock<Mutex<HashMap<(u8, u32), CpuMaterial>>> = OnceLock::new();
    let kind_id = match kind {
        ProceduralMaterialKind::WetAsphalt => 0,
        ProceduralMaterialKind::WeatheredConcrete => 1,
        ProceduralMaterialKind::RedBrick => 2,
        ProceduralMaterialKind::BrushedMetal => 3,
        ProceduralMaterialKind::RustedIron => 4,
        ProceduralMaterialKind::WetWood => 5,
        ProceduralMaterialKind::StudioPlaster => 6,
        ProceduralMaterialKind::PolishedMarble => 7,
        ProceduralMaterialKind::DarkWalnutWood => 8,
        ProceduralMaterialKind::TerrazzoStone => 9,
        ProceduralMaterialKind::WovenLinen => 10,
        ProceduralMaterialKind::PackedSnow => 11,
        ProceduralMaterialKind::CeramicMosaicTile => 12,
        ProceduralMaterialKind::PaintedCastIron => 13,
        ProceduralMaterialKind::CorrugatedMetal => 14,
        ProceduralMaterialKind::GranitePaver => 15,
        ProceduralMaterialKind::VinylGrooves => 16,
        ProceduralMaterialKind::TactileFabric => 17,
        ProceduralMaterialKind::CrackedPlaster => 18,
        ProceduralMaterialKind::BrushedBrass => 19,
        ProceduralMaterialKind::WalnutFurniture => 20,
    };
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&(kind_id, size)) {
            return hit.clone();
        }
    }

    let s = size as usize;
    let mut albedo = vec![0u8; s * s * 4];
    let mut orm = vec![0u8; s * s * 4];
    let mut height = vec![0.0f32; s * s];
    let mut normal_strength = 2.4f32;

    for y in 0..s {
        let v = y as f32 / s as f32;
        for x in 0..s {
            let u = x as f32 / s as f32;
            let idx = (y * s + x) * 4;
            match kind {
                ProceduralMaterialKind::WetAsphalt => {
                    // M15+ upgraded: Pure isotropic multi-scale basalt mineral aggregate in UV space
                    // (removed periodic low-freq tar_patch that caused visible polka-dot grid tiling on long roads;
                    // organic non-repeating puddles & macro variation are driven in world space by eval_surface_layers!)
                    normal_strength = 2.0;
                    let agg_coarse = tile_fbm(u, v, 14, 4, 29);
                    let agg_fine = tile_fbm(u, v, 48, 3, 67);
                    let micro_speck = tile_value_noise(u, v, 128, 97);
                    let grain_h = hash2((u * 512.0) as i32, (v * 512.0) as i32, 83);
                    let pebble =
                        agg_coarse * 0.34 + agg_fine * 0.42 + micro_speck * 0.16 + grain_h * 0.08;

                    let base = 0.056 + pebble * 0.044 + (grain_h - 0.5) * 0.014;
                    let r = (base * 0.96).max(0.015);
                    let g = (base * 0.99).max(0.016);
                    let b = (base * 1.04).max(0.018);

                    let rough = (0.58 + (1.0 - agg_coarse) * 0.12 + (agg_fine - 0.5) * 0.10
                        - (grain_h - 0.5) * 0.05)
                        .clamp(0.32, 0.88);
                    let ao = (0.78 + pebble * 0.22).clamp(0.45, 1.0);
                    height[y * s + x] = pebble;

                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;

                    orm[idx] = (ao * 255.0) as u8;
                    orm[idx + 1] = (rough * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::WeatheredConcrete => {
                    // M15+ upgraded: Natural cast architectural concrete with subtle pores & softened panel joints
                    // (eliminates high-contrast repeating vertical barcode stripes on wide overpass spans)
                    normal_strength = 1.40;
                    let macro_n = tile_fbm(u, v, 4, 4, 101);
                    let mid_trowel = tile_fbm(u * 2.0, v * 2.0, 10, 3, 113);
                    let streaks = tile_fbm(u, v, 6, 4, 131);
                    let pores = tile_fbm(u, v, 56, 3, 173);

                    // Subtle architectural formwork joints (low contrast so long beams never show grid bars)
                    let seam_x = ((u * 2.0).fract() - 0.5).abs();
                    let seam_y = ((v * 2.0).fract() - 0.5).abs();
                    let seam = if seam_y > 0.493 || seam_x > 0.494 {
                        0.16
                    } else {
                        0.0
                    };
                    let hole_u = ((u * 2.0).fract() - 0.5).abs();
                    let hole_v = ((v * 2.0).fract() - 0.5).abs();
                    let tie_hole = if (hole_u * hole_u + hole_v * hole_v).sqrt() < 0.022 {
                        0.24
                    } else {
                        0.0
                    };

                    let rain_stain = ((streaks - 0.48) * 0.95).clamp(0.0, 1.0);
                    let grime = (1.0 - rain_stain * 0.18).clamp(0.76, 1.0);
                    let base =
                        (0.28 + macro_n * 0.075 + (mid_trowel - 0.5) * 0.045 + pores * 0.032
                            - seam * 0.05
                            - tie_hole * 0.07)
                            * grime;
                    let r = (base * 0.97).max(0.03);
                    let g = (base * 0.985).max(0.03);
                    let b = (base * 1.01).max(0.03);
                    let rough = (0.78 - rain_stain * 0.24 + (1.0 - macro_n) * 0.12 + seam * 0.12)
                        .clamp(0.32, 0.96);
                    let ao =
                        (0.80 + macro_n * 0.20 - seam * 0.38 - tie_hole * 0.48).clamp(0.24, 1.0);
                    height[y * s + x] = macro_n * 0.26 + mid_trowel * 0.24 + pores * 0.40
                        - seam * 0.65
                        - tie_hole * 0.78;

                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;

                    orm[idx] = (ao * 255.0) as u8;
                    orm[idx + 1] = (rough * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::RedBrick => {
                    normal_strength = 4.2;
                    let rows = 10.0;
                    let cols = 5.0;
                    let warp = tile_fbm(u, v, 16, 3, 209) * 0.008;
                    let row = ((v + warp) * rows).floor() as i32;
                    let u_off = u + warp + if row % 2 == 0 { 0.0 } else { 0.5 / cols };
                    let col = (u_off * cols).floor() as i32;
                    let fx = (u_off * cols).fract();
                    let fy = ((v + warp) * rows).fract();
                    let edge_x = fx.min(1.0 - fx);
                    let edge_y = fy.min(1.0 - fy);
                    let mortar = edge_x < 0.038 || edge_y < 0.068;
                    let bevel = ((edge_x - 0.038) / 0.055).clamp(0.0, 1.0)
                        * ((edge_y - 0.068) / 0.085).clamp(0.0, 1.0);

                    let brick_var = hash2(col.rem_euclid(5), row.rem_euclid(10), 211);
                    let brick_var2 = hash2(col.rem_euclid(5), row.rem_euclid(10), 251);
                    let grain = tile_fbm(u, v, 32, 4, 223);
                    let rain_streak = tile_fbm(u * 2.5, v * 0.35, 6, 3, 277);
                    let damp = ((rain_streak - 0.45) * 1.5).clamp(0.0, 1.0);

                    let (r, g, b, rough, h, ao) = if mortar {
                        let m = (0.20 + grain * 0.07) * (1.0 - damp * 0.35);
                        (
                            m,
                            m * 0.96,
                            m * 0.91,
                            0.92 - damp * 0.28,
                            0.10 + grain * 0.12,
                            0.44,
                        )
                    } else {
                        let kiln = 0.72 + brick_var * 0.52;
                        let soot = 1.0 - (brick_var2 * 0.25 + damp * 0.32);
                        let br = (0.26 * kiln + grain * 0.06) * soot;
                        let bg = (0.095 * kiln + grain * 0.03) * soot;
                        let bb = (0.062 * kiln + grain * 0.022) * soot;
                        let rgh = (0.76 + grain * 0.14 - damp * 0.38).clamp(0.24, 0.94);
                        (
                            br,
                            bg,
                            bb,
                            rgh,
                            0.36 + bevel * 0.54 + grain * 0.14,
                            0.68 + bevel * 0.30,
                        )
                    };
                    height[y * s + x] = h;
                    albedo[idx] = to_srgb_u8(r.clamp(0.02, 0.95));
                    albedo[idx + 1] = to_srgb_u8(g.clamp(0.02, 0.95));
                    albedo[idx + 2] = to_srgb_u8(b.clamp(0.02, 0.95));
                    albedo[idx + 3] = 255;
                    orm[idx] = (ao.clamp(0.2, 1.0) * 255.0) as u8;
                    orm[idx + 1] = (rough * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::BrushedMetal => {
                    normal_strength = 0.35;
                    let streak = tile_fbm(u * 0.5, v * 28.0, 10, 3, 307);
                    let micro = tile_value_noise(u, v, 32, 313);
                    let base = 0.64 + streak * 0.08 + micro * 0.015;
                    height[y * s + x] = streak * 0.85 + micro * 0.15;
                    albedo[idx] = to_srgb_u8(base * 0.97);
                    albedo[idx + 1] = to_srgb_u8(base * 0.985);
                    albedo[idx + 2] = to_srgb_u8(base * 1.01);
                    albedo[idx + 3] = 255;
                    orm[idx] = 245;
                    orm[idx + 1] = ((0.18 + streak * 0.14) * 255.0) as u8;
                    orm[idx + 2] = 244; // metallic
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::RustedIron => {
                    normal_strength = 2.6;
                    let rust_mask = tile_fbm(u, v, 5, 4, 401);
                    let grain = tile_fbm(u, v, 24, 3, 419);
                    let rust = ((rust_mask - 0.44) / 0.18).clamp(0.0, 1.0);
                    let r = 0.10 * (1.0 - rust) + (0.24 + grain * 0.10) * rust;
                    let g = 0.11 * (1.0 - rust) + (0.09 + grain * 0.04) * rust;
                    let b = 0.12 * (1.0 - rust) + 0.04 * rust;
                    let rough = 0.42 * (1.0 - rust) + 0.88 * rust;
                    let metal = 0.85 * (1.0 - rust) + 0.08 * rust;
                    height[y * s + x] = grain * 0.45 + rust * 0.45;
                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;
                    orm[idx] = ((0.75 + grain * 0.25) * 255.0) as u8;
                    orm[idx + 1] = (rough * 255.0) as u8;
                    orm[idx + 2] = (metal * 255.0) as u8;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::WetWood => {
                    normal_strength = 1.8;
                    let grain = tile_fbm(u * 0.5, v * 6.0, 6, 4, 509);
                    let plank_seam = ((u * 4.0).fract() < 0.03) as i32 as f32;
                    let r = (0.14 + grain * 0.09) * (1.0 - plank_seam * 0.6);
                    let g = (0.085 + grain * 0.05) * (1.0 - plank_seam * 0.6);
                    let b = (0.05 + grain * 0.025) * (1.0 - plank_seam * 0.6);
                    height[y * s + x] = grain * 0.6 - plank_seam * 0.6;
                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;
                    orm[idx] = ((0.92 - plank_seam * 0.4) * 255.0) as u8;
                    orm[idx + 1] = ((0.30 + grain * 0.22) * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::StudioPlaster => {
                    normal_strength = 0.55;
                    let n = tile_fbm(u, v, 8, 3, 613);
                    let base = 0.58 + n * 0.07;
                    height[y * s + x] = n;
                    albedo[idx] = to_srgb_u8(base);
                    albedo[idx + 1] = to_srgb_u8(base * 0.99);
                    albedo[idx + 2] = to_srgb_u8(base * 0.97);
                    albedo[idx + 3] = 255;
                    orm[idx] = 245;
                    orm[idx + 1] = ((0.68 + n * 0.14) * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::PolishedMarble => {
                    normal_strength = 0.16;
                    let w1 = tile_fbm(u, v, 3, 4, 1409);
                    let w2 = tile_fbm(u + w1 * 0.25, v + w1 * 0.22, 4, 4, 1423);
                    let vein_wave = ((u * 2.0 + v * 1.4 + w2 * 2.4) * std::f32::consts::TAU)
                        .sin()
                        .abs();
                    let vein_primary = (1.0 - vein_wave).powf(9.0);
                    let vein_soft = (1.0
                        - ((u * 3.0 - v * 2.0 + w1 * 2.2) * std::f32::consts::TAU)
                            .sin()
                            .abs())
                    .powf(5.0)
                        * 0.45;
                    let vein = (vein_primary + vein_soft).clamp(0.0, 1.0);
                    let base = 0.78 + w1 * 0.08;
                    let r = base * (1.0 - vein * 0.52) + 0.22 * vein * 0.52;
                    let g = (base * 0.985) * (1.0 - vein * 0.55) + 0.21 * vein * 0.55;
                    let b = (base * 0.955) * (1.0 - vein * 0.56) + 0.20 * vein * 0.56;
                    height[y * s + x] = w1 * 0.6 - vein * 0.35;
                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;
                    orm[idx] = 250;
                    orm[idx + 1] = ((0.09 + vein * 0.08 + w1 * 0.03) * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::DarkWalnutWood => {
                    // M11 upgraded: Staggered real hardwood plank boards with straight longitudinal grain & wood pores
                    // (eliminates wavy sinusoidal zebra artifacts on wide floors & tabletops!)
                    normal_strength = 1.05;
                    let planks_u = 6.0f32;
                    let plank_col = (u * planks_u).floor() as i32;
                    let plank_u = (u * planks_u).fract();
                    let col_wrap = plank_col.rem_euclid(6);
                    let butt_off = hash2(col_wrap, 17, 1511) * 0.75;
                    let v_shifted = (v * 2.0 + butt_off).fract();
                    let butt_row = ((v * 2.0 + butt_off).floor() as i32).rem_euclid(2);
                    let plank_id = hash2(col_wrap, butt_row * 7 + 3, 1531);
                    let plank_id2 = hash2(col_wrap, butt_row * 13 + 5, 1549);

                    // Crisp recessed plank joints & subtle beveled plank edges
                    let edge_u = plank_u.min(1.0 - plank_u);
                    let edge_v = v_shifted.min(1.0 - v_shifted);
                    let seam = (1.0 - (edge_u / 0.022).clamp(0.0, 1.0))
                        .max(1.0 - (edge_v / 0.012).clamp(0.0, 1.0));
                    let plank_bevel = ((edge_u - 0.022) / 0.045).clamp(0.0, 1.0)
                        * ((edge_v - 0.012) / 0.025).clamp(0.0, 1.0);

                    // Straight longitudinal timber fibers + gentle elongated cathedral grain per plank
                    let g_u = u + plank_id * 0.37;
                    let g_v = v + plank_id2 * 0.43;
                    let fine_fiber = tile_fbm(g_u * 8.0, g_v * 0.5, 12, 4, 1523);
                    let micro_pore = tile_value_noise(g_u * 16.0, g_v * 2.0, 32, 1559);
                    let gentle_ring = ((plank_u * 2.6
                        + plank_id * 3.1
                        + tile_fbm(g_u * 2.0, g_v * 0.5, 4, 3, 1571) * 0.48)
                        * std::f32::consts::TAU)
                        .sin()
                        * 0.5
                        + 0.5;
                    let grain = fine_fiber * 0.58 + gentle_ring * 0.24 + micro_pore * 0.18;

                    let plank_tone = 0.72 + plank_id * 0.42;
                    let warm_shift = 0.90 + plank_id2 * 0.22;
                    let k = plank_tone * (0.64 + grain * 0.46) * (1.0 - seam * 0.72);
                    let r = (0.175 * k * warm_shift).clamp(0.018, 0.75);
                    let g = (0.098 * k * (0.95 + plank_id2 * 0.10)).clamp(0.012, 0.65);
                    let b = (0.052 * k).clamp(0.008, 0.55);

                    height[y * s + x] =
                        (0.35 + plank_bevel * 0.40 + fine_fiber * 0.18 + micro_pore * 0.08)
                            * (1.0 - seam * 0.85);
                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;
                    let ao = (0.76 + plank_bevel * 0.22 - seam * 0.52).clamp(0.22, 1.0);
                    let rough = (0.34 + (1.0 - grain) * 0.20 + plank_id2 * 0.08 + seam * 0.34)
                        .clamp(0.18, 0.94);
                    orm[idx] = (ao * 255.0) as u8;
                    orm[idx + 1] = (rough * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::TerrazzoStone => {
                    normal_strength = 0.24;
                    let matrix = tile_fbm(u, v, 6, 3, 1601);
                    let mut r = 0.66 + matrix * 0.06;
                    let mut g = 0.64 + matrix * 0.055;
                    let mut b = 0.60 + matrix * 0.05;
                    let mut rough = 0.24 + matrix * 0.06;
                    let mut h = 0.55 + matrix * 0.1;

                    let grid = 14.0f32;
                    let gx = u * grid;
                    let gy = v * grid;
                    let cx = gx.floor() as i32;
                    let cy = gy.floor() as i32;
                    let mut best_d = 9.0f32;
                    let mut best_id = 0.0f32;
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let nx = (cx + dx).rem_euclid(14);
                            let ny = (cy + dy).rem_euclid(14);
                            let rx = hash2(nx, ny, 1613);
                            let ry = hash2(nx, ny, 1627);
                            let px = (cx + dx) as f32 + 0.18 + rx * 0.64;
                            let py = (cy + dy) as f32 + 0.18 + ry * 0.64;
                            let dist = ((gx - px).powi(2) + (gy - py).powi(2)).sqrt();
                            if dist < best_d {
                                best_d = dist;
                                best_id = hash2(nx, ny, 1657);
                            }
                        }
                    }
                    let chip_rad = 0.16 + (best_id * 17.0).fract() * 0.15;
                    if best_d < chip_rad && best_id > 0.36 {
                        if best_id < 0.58 {
                            r = 0.48;
                            g = 0.22;
                            b = 0.14;
                        } else if best_id < 0.78 {
                            r = 0.14;
                            g = 0.15;
                            b = 0.16;
                        } else {
                            r = 0.68;
                            g = 0.52;
                            b = 0.28;
                        }
                        rough = 0.16;
                        h = 0.62;
                    }
                    height[y * s + x] = h;
                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;
                    orm[idx] = 246;
                    orm[idx + 1] = (rough * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::WovenLinen => {
                    normal_strength = 0.45;
                    let warp = ((u * 64.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5) * 0.5;
                    let weft = ((v * 64.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5) * 0.5;
                    let slub = tile_fbm(u, v, 8, 3, 1709);
                    let weave = warp + weft;
                    let k = 0.84 + weave * 0.14 + (slub - 0.5) * 0.10;
                    height[y * s + x] = weave * 0.6 + slub * 0.4;
                    albedo[idx] = to_srgb_u8(0.68 * k);
                    albedo[idx + 1] = to_srgb_u8(0.63 * k);
                    albedo[idx + 2] = to_srgb_u8(0.55 * k);
                    albedo[idx + 3] = 255;
                    orm[idx] = ((0.82 + weave * 0.18) * 255.0) as u8;
                    orm[idx + 1] = ((0.82 + (1.0 - weave) * 0.10) * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::PackedSnow => {
                    normal_strength = 1.15;
                    // Wind-sculpted soft drift undulations + fine granular snow crust + micro-crystal glint
                    let drift = tile_fbm(u, v, 4, 4, 2027);
                    let grain = tile_fbm(u, v, 24, 3, 2113);
                    let spark_h =
                        hash2((x as i32).wrapping_mul(3), (y as i32).wrapping_mul(3), 7919);
                    let micro_glint = if spark_h > 0.986 { 1.0 } else { 0.0 };
                    let h_val = drift * 0.72 + grain * 0.25 + micro_glint * 0.08;
                    height[y * s + x] = h_val;
                    // Cool ice-blue crevices vs bright sunlit snow crests
                    let crest = (drift * 0.7 + grain * 0.3).clamp(0.0, 1.0);
                    let r = (0.76 + crest * 0.19 + micro_glint * 0.05).clamp(0.0, 1.0);
                    let g = (0.82 + crest * 0.15 + micro_glint * 0.03).clamp(0.0, 1.0);
                    let b = (0.91 + crest * 0.08 + micro_glint * 0.01).clamp(0.0, 1.0);
                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;
                    let ao = (0.78 + crest * 0.22).clamp(0.0, 1.0);
                    let rough = if micro_glint > 0.5 {
                        0.09
                    } else {
                        (0.46 + (1.0 - crest) * 0.32).clamp(0.15, 0.88)
                    };
                    orm[idx] = (ao * 255.0) as u8;
                    orm[idx + 1] = (rough * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::CeramicMosaicTile => {
                    normal_strength = 3.0;
                    let cols = 12.0;
                    let rows = 24.0;
                    let col = (u * cols).floor() as i32;
                    let row = (v * rows).floor() as i32;
                    let fx = (u * cols).fract();
                    let fy = (v * rows).fract();
                    let edge_x = fx.min(1.0 - fx);
                    let edge_y = fy.min(1.0 - fy);
                    let grout = edge_x < 0.065 || edge_y < 0.09;
                    let bevel = ((edge_x - 0.065) / 0.08).clamp(0.0, 1.0)
                        * ((edge_y - 0.09) / 0.11).clamp(0.0, 1.0);
                    let tid = hash2(col.rem_euclid(12), row.rem_euclid(24), 2401);
                    let streak = tile_fbm(u * 2.5, v * 0.3, 6, 4, 2417);
                    let grime =
                        (1.0 - ((streak - 0.38) * 1.4).clamp(0.0, 1.0) * 0.45).clamp(0.45, 1.0);

                    if grout {
                        let gcol = 0.09 + streak * 0.05;
                        height[y * s + x] = 0.12;
                        albedo[idx] = to_srgb_u8(gcol);
                        albedo[idx + 1] = to_srgb_u8(gcol * 1.02);
                        albedo[idx + 2] = to_srgb_u8(gcol * 1.04);
                        albedo[idx + 3] = 255;
                        orm[idx] = 128;
                        orm[idx + 1] = 228;
                        orm[idx + 2] = 0;
                        orm[idx + 3] = 255;
                    } else {
                        let base = (0.58 + tid * 0.14) * grime;
                        height[y * s + x] = 0.45 + bevel * 0.50 + (tid - 0.5) * 0.08;
                        albedo[idx] = to_srgb_u8((base * 0.96).clamp(0.05, 0.95));
                        albedo[idx + 1] = to_srgb_u8((base * 0.99).clamp(0.05, 0.95));
                        albedo[idx + 2] = to_srgb_u8((base * 1.01).clamp(0.05, 0.95));
                        albedo[idx + 3] = 255;
                        orm[idx] = ((0.76 + bevel * 0.24) * 255.0) as u8;
                        orm[idx + 1] =
                            ((0.14 + (1.0 - grime) * 0.26 + (1.0 - bevel) * 0.14) * 255.0) as u8;
                        orm[idx + 2] = 0;
                        orm[idx + 3] = 255;
                    }
                }
                ProceduralMaterialKind::PaintedCastIron => {
                    // M11 upgraded: Fine powder-coated hammered enamel micro-peel & subtle brushed sheen (no uniform polka-dot pinholes!)
                    normal_strength = 0.85;
                    let peel = tile_fbm(u, v, 36, 4, 2503);
                    let macro_wear = tile_fbm(u, v, 5, 3, 2521);
                    let scuff = tile_fbm(u * 2.5, v * 0.6, 12, 3, 2543);
                    let tone = 0.88 + (macro_wear - 0.5) * 0.14 + (scuff - 0.5) * 0.06;
                    height[y * s + x] = 0.52 + peel * 0.34 + macro_wear * 0.14;
                    albedo[idx] = to_srgb_u8((tone * 0.98).clamp(0.08, 1.0));
                    albedo[idx + 1] = to_srgb_u8((tone * 0.975).clamp(0.08, 1.0));
                    albedo[idx + 2] = to_srgb_u8((tone * 0.97).clamp(0.08, 1.0));
                    albedo[idx + 3] = 255;
                    orm[idx] = ((0.90 + peel * 0.10) * 255.0) as u8;
                    orm[idx + 1] = ((0.26 + macro_wear * 0.18 + (scuff - 0.5) * 0.08)
                        .clamp(0.14, 0.70)
                        * 255.0) as u8;
                    orm[idx + 2] = ((0.18 + macro_wear * 0.08) * 255.0) as u8;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::CorrugatedMetal => {
                    normal_strength = 3.8;
                    // Horizontal roll-up shutter corrugations + oil drip grime + metallic brushed ribs
                    let wave = (v * 18.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                    let ridge = wave.powf(0.8);
                    let streak = tile_fbm(u * 3.0, v * 0.5, 6, 4, 2609);
                    let scratch = tile_fbm(u * 20.0, v * 2.0, 12, 3, 2621);
                    let valley_grime = (1.0 - ridge) * (0.35 + streak * 0.45);
                    let base = (0.48 + ridge * 0.24 + scratch * 0.06 - valley_grime * 0.26)
                        .clamp(0.08, 0.92);

                    height[y * s + x] = ridge * 0.85 + scratch * 0.10;
                    albedo[idx] = to_srgb_u8(base * 0.97);
                    albedo[idx + 1] = to_srgb_u8(base * 0.99);
                    albedo[idx + 2] = to_srgb_u8(base * 1.02);
                    albedo[idx + 3] = 255;
                    orm[idx] = ((0.55 + ridge * 0.45) * 255.0) as u8;
                    orm[idx + 1] = ((0.24 + valley_grime * 0.50 + scratch * 0.10) * 255.0) as u8;
                    orm[idx + 2] = ((0.86 - valley_grime * 0.45) * 255.0) as u8;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::GranitePaver => {
                    normal_strength = 3.2;
                    let cols = 6.0;
                    let rows = 6.0;
                    let row = (v * rows).floor() as i32;
                    let u_off = u + if row % 2 == 0 { 0.0 } else { 0.5 / cols };
                    let col = (u_off * cols).floor() as i32;
                    let fx = (u_off * cols).fract();
                    let fy = (v * rows).fract();
                    let ex = fx.min(1.0 - fx);
                    let ey = fy.min(1.0 - fy);
                    let joint = ex < 0.028 || ey < 0.028;
                    let bevel = ((ex - 0.028) / 0.045).clamp(0.0, 1.0)
                        * ((ey - 0.028) / 0.045).clamp(0.0, 1.0);
                    let pid = hash2(col.rem_euclid(6), row.rem_euclid(6), 2707);
                    let mineral = tile_fbm(u, v, 36, 4, 2719);
                    let speck = hash2((u * 256.0) as i32, (v * 256.0) as i32, 2731);
                    let damp = tile_fbm(u, v, 4, 3, 2749);

                    if joint {
                        height[y * s + x] = 0.08;
                        albedo[idx] = to_srgb_u8(0.07);
                        albedo[idx + 1] = to_srgb_u8(0.075);
                        albedo[idx + 2] = to_srgb_u8(0.08);
                        albedo[idx + 3] = 255;
                        orm[idx] = 110;
                        orm[idx + 1] = 225;
                        orm[idx + 2] = 0;
                        orm[idx + 3] = 255;
                    } else {
                        let mica = if speck > 0.92 {
                            0.14
                        } else if speck < 0.12 {
                            -0.08
                        } else {
                            0.0
                        };
                        let base =
                            (0.30 + pid * 0.10 + mineral * 0.09 + mica) * (0.78 + damp * 0.25);
                        height[y * s + x] = 0.35 + bevel * 0.55 + mineral * 0.10;
                        albedo[idx] = to_srgb_u8((base * 0.96).clamp(0.04, 0.95));
                        albedo[idx + 1] = to_srgb_u8((base * 0.99).clamp(0.04, 0.95));
                        albedo[idx + 2] = to_srgb_u8((base * 1.04).clamp(0.04, 0.95));
                        albedo[idx + 3] = 255;
                        orm[idx] = ((0.64 + bevel * 0.34) * 255.0) as u8;
                        orm[idx + 1] = ((0.22 + (1.0 - damp) * 0.32
                            - if speck > 0.92 { 0.12 } else { 0.0 })
                        .clamp(0.08, 0.86)
                            * 255.0) as u8;
                        orm[idx + 2] = 0;
                        orm[idx + 3] = 255;
                    }
                }
                ProceduralMaterialKind::VinylGrooves => {
                    normal_strength = 1.9;
                    let dx = u - 0.5;
                    let dy = v - 0.5;
                    let r_dist = (dx * dx + dy * dy).sqrt();
                    let grooves = (r_dist * 260.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                    let track_gap = ((r_dist * 18.0).fract() < 0.045) as i32 as f32;
                    let micro = tile_value_noise(u, v, 96, 2803);
                    let base = 0.025 + grooves * 0.016 + track_gap * 0.012 + micro * 0.005;
                    height[y * s + x] = grooves * (1.0 - track_gap * 0.85);
                    albedo[idx] = to_srgb_u8(base);
                    albedo[idx + 1] = to_srgb_u8(base * 1.01);
                    albedo[idx + 2] = to_srgb_u8(base * 1.04);
                    albedo[idx + 3] = 255;
                    orm[idx] = 235;
                    orm[idx + 1] = ((0.09 + grooves * 0.12 - track_gap * 0.04).clamp(0.04, 0.30)
                        * 255.0) as u8;
                    orm[idx + 2] = 28;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::TactileFabric => {
                    normal_strength = 1.25;
                    let warp = (u * 92.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                    let weft = (v * 92.0 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                    let basket = warp * 0.55 + weft * 0.45;
                    let fold = tile_fbm(u, v, 4, 3, 2903);
                    let k = 0.82 + basket * 0.16 + (fold - 0.5) * 0.14;
                    height[y * s + x] = basket * 0.55 + fold * 0.45;
                    albedo[idx] = to_srgb_u8((k * 0.96).clamp(0.1, 1.0));
                    albedo[idx + 1] = to_srgb_u8((k * 0.96).clamp(0.1, 1.0));
                    albedo[idx + 2] = to_srgb_u8((k * 0.96).clamp(0.1, 1.0));
                    albedo[idx + 3] = 255;
                    orm[idx] = ((0.76 + basket * 0.24) * 255.0) as u8;
                    orm[idx + 1] = ((0.64 + (1.0 - basket) * 0.22 + (1.0 - fold) * 0.10)
                        .clamp(0.35, 0.95)
                        * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::CrackedPlaster => {
                    // M11 upgraded: Organic hand-troweled stucco plaster with sparse, localized hairline cracks
                    // (replaces uniform Voronoi polygon grid look!)
                    normal_strength = 1.45;
                    let trowel = tile_fbm(u * 1.5, v * 0.85, 4, 4, 3001);
                    let blotch = tile_fbm(u, v, 6, 3, 3011);
                    let fine_sand = tile_fbm(u, v, 48, 3, 3019);
                    let crack_zone = ((tile_fbm(u, v, 3, 3, 3049) - 0.54) / 0.22).clamp(0.0, 1.0);
                    let warp_u = tile_fbm(u, v, 8, 3, 3061) * 0.065;
                    let warp_v = tile_fbm(u + 0.37, v + 0.61, 8, 3, 3067) * 0.065;
                    let (_, edge, _) = tile_voronoi(u + warp_u, v + warp_v, 4, 3037);
                    let hairline = (1.0 - (edge / 0.018).clamp(0.0, 1.0)).powf(2.6) * crack_zone;
                    let base =
                        (0.58 + (trowel - 0.5) * 0.12 + (blotch - 0.5) * 0.08 + fine_sand * 0.035
                            - hairline * 0.20)
                            .clamp(0.08, 0.95);
                    height[y * s + x] = 0.62 + trowel * 0.24 + fine_sand * 0.12 - hairline * 0.45;
                    albedo[idx] = to_srgb_u8(base);
                    albedo[idx + 1] = to_srgb_u8(base * 0.975);
                    albedo[idx + 2] = to_srgb_u8(base * 0.935);
                    albedo[idx + 3] = 255;
                    orm[idx] = ((0.88 + fine_sand * 0.12 - hairline * 0.42).clamp(0.26, 1.0)
                        * 255.0) as u8;
                    orm[idx + 1] = ((0.74 + (1.0 - trowel) * 0.14 + hairline * 0.16)
                        .clamp(0.46, 0.96)
                        * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::BrushedBrass => {
                    normal_strength = 0.65;
                    let brush = tile_fbm(u * 0.4, v * 34.0, 10, 4, 3109);
                    let patina = tile_fbm(u, v, 5, 3, 3121);
                    let scratch = tile_fbm(u * 18.0, v * 4.0, 12, 2, 3137);
                    let dark_pat = ((patina - 0.56) * 1.8).clamp(0.0, 1.0);
                    let r = (0.82 + brush * 0.10 - dark_pat * 0.34).clamp(0.2, 1.0);
                    let g = (0.62 + brush * 0.08 - dark_pat * 0.28).clamp(0.15, 0.95);
                    let b = (0.28 + brush * 0.05 - dark_pat * 0.14).clamp(0.06, 0.65);
                    height[y * s + x] = brush * 0.65 + scratch * 0.25 - dark_pat * 0.2;
                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;
                    orm[idx] = ((0.90 - dark_pat * 0.20) * 255.0) as u8;
                    orm[idx + 1] =
                        ((0.16 + brush * 0.12 + dark_pat * 0.36).clamp(0.10, 0.72) * 255.0) as u8;
                    orm[idx + 2] = ((0.94 - dark_pat * 0.22) * 255.0) as u8;
                    orm[idx + 3] = 255;
                }
                ProceduralMaterialKind::WalnutFurniture => {
                    // M15+: Continuous hand-rubbed satin solid walnut grain for desks, chairs, cabinets & frames
                    // (zero rectangular floor-plank butt joints!)
                    normal_strength = 0.62;
                    let warp = tile_fbm(u, v, 3, 3, 3203) * 0.22;
                    let fine_fiber = tile_fbm(u * 10.0, v * 0.5, 10, 4, 3217);
                    let micro_pore = tile_value_noise(u * 24.0, v * 2.0, 32, 3251);
                    let ring_phase =
                        (u * 3.0 + warp * 2.4 + tile_fbm(u * 2.0, v * 0.5, 4, 3, 3271) * 0.42)
                            * std::f32::consts::TAU;
                    let cathedral = ring_phase.sin() * 0.5 + 0.5;
                    let heartwood = tile_fbm(u * 2.0, v, 3, 3, 3299);
                    let grain = fine_fiber * 0.52 + cathedral * 0.30 + micro_pore * 0.18;

                    let tone = (0.76 + heartwood * 0.28) * (0.70 + grain * 0.36);
                    let r = (0.205 * tone).clamp(0.024, 0.78);
                    let g = (0.118 * tone * (0.96 + heartwood * 0.08)).clamp(0.015, 0.68);
                    let b = (0.064 * tone).clamp(0.010, 0.58);

                    height[y * s + x] =
                        0.42 + fine_fiber * 0.34 + micro_pore * 0.16 + cathedral * 0.08;
                    albedo[idx] = to_srgb_u8(r);
                    albedo[idx + 1] = to_srgb_u8(g);
                    albedo[idx + 2] = to_srgb_u8(b);
                    albedo[idx + 3] = 255;
                    let ao = (0.86 + micro_pore * 0.14).clamp(0.65, 1.0);
                    let rough =
                        (0.28 + (1.0 - grain) * 0.18 + (1.0 - micro_pore) * 0.06).clamp(0.18, 0.68);
                    orm[idx] = (ao * 255.0) as u8;
                    orm[idx + 1] = (rough * 255.0) as u8;
                    orm[idx + 2] = 0;
                    orm[idx + 3] = 255;
                }
            }
        }
    }

    let normal_tex = height_to_normal_map(&height, size, normal_strength);
    let mat = CpuMaterial {
        name: format!("procedural_{kind:?}"),
        shading_model: ShadingModel3d::StandardPbr,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 1.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex,
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        ..CpuMaterial::default()
    };
    if let Ok(mut guard) = cache.lock() {
        guard.insert((kind_id, size), mat.clone());
    }
    mat
}

/// Generates a weathered illuminated retro Chinese shop signboard texture (beveled acrylic panel,
/// neon tube perimeter border, vertical CJK-inspired glowing strokes, fluorescent backing gradient,
/// and rain-streak grime edges) so street lightboxes never read as flat emissive slabs.
pub fn generate_retro_sign_material(
    name: &str,
    neon_rgb: [f32; 3],
    accent_rgb: [f32; 3],
    strength: f32,
    variant: u32,
) -> CpuMaterial {
    let w = 256u32;
    let h = 512u32;
    let mut albedo = vec![0u8; (w * h * 4) as usize];
    let mut emissive = vec![0u8; (w * h * 4) as usize];
    let mut orm = vec![0u8; (w * h * 4) as usize];
    let mut height = vec![0.5f32; (w * h) as usize];

    for y in 0..h {
        let v = y as f32 / h as f32;
        for x in 0..w {
            let u = x as f32 / w as f32;
            let idx = ((y * w + x) * 4) as usize;
            let grime = tile_fbm(u * 1.5, v * 0.8, 6, 3, 701 + variant * 19);
            let drip = tile_fbm(u * 4.0, v * 0.4, 5, 3, 733 + variant * 23);

            // Outer dark metallic rim
            let edge_x = u.min(1.0 - u);
            let edge_y = v.min(1.0 - v);
            let is_frame = edge_x < 0.055 || edge_y < 0.028;

            // Glowing inner neon perimeter strip
            let is_border = !is_frame
                && ((edge_x > 0.08 && edge_x < 0.115 && edge_y > 0.04)
                    || (edge_y > 0.04 && edge_y < 0.058 && edge_x > 0.08));

            // 3 stacked vertical CJK-like graphic blocks (stylized strokes inside acrylic face)
            let mut glyph = 0.0f32;
            if u > 0.22 && u < 0.78 && v > 0.12 && v < 0.88 {
                let cell_v = ((v - 0.12) / 0.76 * 3.0).fract();
                let cell_idx = ((v - 0.12) / 0.76 * 3.0).floor() as u32;
                let lu = (u - 0.22) / 0.56;
                let lv = cell_v;
                if lv > 0.10 && lv < 0.90 {
                    let hbar1 = (lv - 0.24).abs() < 0.065 && lu > 0.12 && lu < 0.88;
                    let hbar2 = (lv - 0.52).abs() < 0.06 && lu > 0.18 && lu < 0.82;
                    let hbar3 = (lv - 0.80).abs() < 0.065 && lu > 0.10 && lu < 0.90;
                    let vbar_c = (lu - 0.50).abs() < 0.065 && lv > 0.16 && lv < 0.84;
                    let vbar_l = (lu - 0.24).abs() < 0.055 && lv > 0.24 && lv < 0.78;
                    let vbar_r = (lu - 0.76).abs() < 0.055 && lv > 0.24 && lv < 0.78;
                    let hit = match (cell_idx + variant) % 3 {
                        0 => hbar1 || hbar2 || hbar3 || vbar_c,
                        1 => hbar1 || hbar3 || vbar_l || vbar_r || hbar2,
                        _ => hbar1 || vbar_l || vbar_c || hbar3,
                    };
                    if hit {
                        glyph = 1.0;
                    }
                }
            }

            // Internal fluorescent tube glow bands (slight brightness falloff near top/bottom grime)
            let tube = 0.72 + 0.28 * (1.0 - (u - 0.5).abs() * 1.4).clamp(0.0, 1.0);
            let dirt_mask = (1.0 - (grime * 0.28 + drip * 0.22)).clamp(0.45, 1.0);

            let (ar, ag, ab, er, eg, eb, rough, metal, hval) = if is_frame {
                (0.06, 0.065, 0.075, 0.0, 0.0, 0.0, 0.45, 0.8, 0.85)
            } else if is_border {
                (
                    accent_rgb[0],
                    accent_rgb[1],
                    accent_rgb[2],
                    accent_rgb[0] * 1.15 * dirt_mask,
                    accent_rgb[1] * 1.15 * dirt_mask,
                    accent_rgb[2] * 1.15 * dirt_mask,
                    0.18,
                    0.0,
                    0.65,
                )
            } else if glyph > 0.5 {
                // Dark crisp high-contrast lettering on illuminated acrylic lightbox
                let glow_bleed = 0.18 * dirt_mask;
                (
                    0.05,
                    0.05,
                    0.06,
                    neon_rgb[0] * glow_bleed,
                    neon_rgb[1] * glow_bleed,
                    neon_rgb[2] * glow_bleed,
                    0.22,
                    0.0,
                    0.56,
                )
            } else {
                let panel_g = tube * dirt_mask;
                (
                    neon_rgb[0] * 0.85,
                    neon_rgb[1] * 0.85,
                    neon_rgb[2] * 0.85,
                    neon_rgb[0] * panel_g,
                    neon_rgb[1] * panel_g,
                    neon_rgb[2] * panel_g,
                    0.14 + grime * 0.18,
                    0.0,
                    0.50,
                )
            };

            height[(y * w + x) as usize] = hval;
            albedo[idx] = to_srgb_u8(ar);
            albedo[idx + 1] = to_srgb_u8(ag);
            albedo[idx + 2] = to_srgb_u8(ab);
            albedo[idx + 3] = 255;
            emissive[idx] = to_srgb_u8(er);
            emissive[idx + 1] = to_srgb_u8(eg);
            emissive[idx + 2] = to_srgb_u8(eb);
            emissive[idx + 3] = 255;
            orm[idx] = 240;
            orm[idx + 1] = (rough * 255.0) as u8;
            orm[idx + 2] = (metal * 255.0) as u8;
            orm[idx + 3] = 255;
        }
    }

    let normal_tex = height_to_normal_map_rect(&height, w, h, 1.2);
    CpuMaterial {
        name: name.into(),
        shading_model: ShadingModel3d::StandardPbr,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 1.0,
        emissive: [strength, strength, strength],
        uv_scale: 1.0,
        ior: 1.5,
        alpha_cutoff: 0.0,
        albedo_tex: CpuTexture {
            width: w,
            height: h,
            srgb: true,
            rgba: albedo,
        },
        normal_tex,
        orm_tex: CpuTexture {
            width: w,
            height: h,
            srgb: false,
            rgba: orm,
        },
        emissive_tex: CpuTexture {
            width: w,
            height: h,
            srgb: true,
            rgba: emissive,
        },
        ..CpuMaterial::default()
    }
}

/// Generates a warm lived-in apartment window texture with draped curtain folds, ceiling-lamp
/// interior gradient, and dark window-sash crossbars.
pub fn generate_lit_window_material(
    name: &str,
    warm_rgb: [f32; 3],
    strength: f32,
    seed: u32,
) -> CpuMaterial {
    let size = 256u32;
    let mut albedo = vec![0u8; (size * size * 4) as usize];
    let mut emissive = vec![0u8; (size * size * 4) as usize];
    let mut orm = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;
            let idx = ((y * size + x) * 4) as usize;
            // Mullion bars (vertical center + horizontal transom)
            let is_mullion = (u - 0.5).abs() < 0.028 || (v - 0.32).abs() < 0.028;
            // Draped curtains along left and right edges with soft vertical pleats
            let curtain_w = 0.24 + 0.05 * (v * std::f32::consts::PI).sin();
            let in_curtain = u < curtain_w || u > (1.0 - curtain_w);
            let pleat = 0.65 + 0.35 * (u * 48.0 + seed as f32).sin();

            // Interior warm room light gradient (brighter ceiling lamp upper-center, dimmer floor)
            let dx = (u - 0.5) * 1.3;
            let dy = (v - 0.26) * 1.25;
            let lamp_glow = (1.0 - (dx * dx + dy * dy).sqrt()).clamp(0.18, 1.0);
            let room_n = tile_fbm(u, v, 4, 3, 911 + seed);

            let lum = if is_mullion {
                0.02
            } else if in_curtain {
                lamp_glow * (0.28 + 0.20 * pleat)
            } else {
                lamp_glow * (0.78 + 0.22 * room_n)
            };

            let r = warm_rgb[0] * lum;
            let g = warm_rgb[1] * lum * (0.94 + 0.06 * lamp_glow);
            let b = warm_rgb[2] * lum * (0.82 + 0.18 * lamp_glow);

            albedo[idx] = to_srgb_u8(r.min(1.0));
            albedo[idx + 1] = to_srgb_u8(g.min(1.0));
            albedo[idx + 2] = to_srgb_u8(b.min(1.0));
            albedo[idx + 3] = 255;
            emissive[idx] = to_srgb_u8(r.min(1.0));
            emissive[idx + 1] = to_srgb_u8(g.min(1.0));
            emissive[idx + 2] = to_srgb_u8(b.min(1.0));
            emissive[idx + 3] = 255;
            orm[idx] = 255;
            orm[idx + 1] = if is_mullion { 210 } else { 24 }; // glossy glass pane
            orm[idx + 2] = 0;
            orm[idx + 3] = 255;
        }
    }

    CpuMaterial {
        name: name.into(),
        shading_model: ShadingModel3d::StandardPbr,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 0.0,
        emissive: [strength, strength, strength],
        uv_scale: 1.0,
        ior: 1.52,
        alpha_cutoff: 0.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex: CpuTexture::flat_normal(),
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        emissive_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: emissive,
        },
        ..CpuMaterial::default()
    }
}

/// Generates a weathered Mediterranean terracotta barrel-tile roof PBR material (512x512).
pub fn generate_terracotta_tiles_material(size: u32) -> CpuMaterial {
    let s = size as usize;
    let mut albedo = vec![0u8; s * s * 4];
    let mut orm = vec![0u8; s * s * 4];
    let mut height = vec![0.0f32; s * s];

    for y in 0..s {
        let v = y as f32 / s as f32;
        for x in 0..s {
            let u = x as f32 / s as f32;
            let idx = (y * s + x) * 4;
            let cols = 10.0;
            let rows = 8.0;
            let col = (u * cols).floor() as i32;
            let row = (v * rows).floor() as i32;
            let fx = (u * cols).fract();
            let fy = (v * rows).fract();
            // Arched semicircular barrel clay tile cross-section + stepped overlap lip
            let arch = ((fx * std::f32::consts::PI).sin()).max(0.0);
            let lip = (1.0 - fy * 0.55).clamp(0.35, 1.0);
            let groove = if fy < 0.08 { 0.35 } else { 1.0 };
            let tile_var = hash2(col.rem_euclid(10), row.rem_euclid(8), 809);
            let lichen = tile_fbm(u, v, 8, 3, 821);

            let h = (arch * 0.72 + lip * 0.28) * groove;
            height[y * s + x] = h;

            let shade = (0.72 + tile_var * 0.34 - (1.0 - groove) * 0.35) * (0.85 + lichen * 0.2);
            let r = (0.42 * shade).clamp(0.05, 0.9);
            let g = (0.16 * shade + tile_var * 0.04).clamp(0.03, 0.8);
            let b = (0.09 * shade).clamp(0.02, 0.7);
            let ao = (0.45 + arch * 0.45) * groove;
            let rough = (0.72 + (1.0 - tile_var) * 0.16).clamp(0.5, 0.95);

            albedo[idx] = to_srgb_u8(r);
            albedo[idx + 1] = to_srgb_u8(g);
            albedo[idx + 2] = to_srgb_u8(b);
            albedo[idx + 3] = 255;
            orm[idx] = (ao.clamp(0.25, 1.0) * 255.0) as u8;
            orm[idx + 1] = (rough * 255.0) as u8;
            orm[idx + 2] = 0;
            orm[idx + 3] = 255;
        }
    }

    let normal_tex = height_to_normal_map(&height, size, 2.8);
    CpuMaterial {
        name: "terracotta_tiles".into(),
        shading_model: ShadingModel3d::StandardPbr,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 0.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex,
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        ..CpuMaterial::default()
    }
}

/// Generates weathered coastal ashlar harbor stone blocks (quay seawalls & stone cottages).
pub fn generate_harbor_stone_material(size: u32) -> CpuMaterial {
    let s = size as usize;
    let mut albedo = vec![0u8; s * s * 4];
    let mut orm = vec![0u8; s * s * 4];
    let mut height = vec![0.0f32; s * s];

    for y in 0..s {
        let v = y as f32 / s as f32;
        for x in 0..s {
            let u = x as f32 / s as f32;
            let idx = (y * s + x) * 4;
            let rows = 6.0;
            let cols = 3.0;
            let row = (v * rows).floor() as i32;
            let u_off = u + if row % 2 == 0 { 0.0 } else { 0.5 / cols };
            let col = (u_off * cols).floor() as i32;
            let fx = (u_off * cols).fract();
            let fy = (v * rows).fract();
            let grain = tile_fbm(u, v, 18, 4, 853);
            let edge_d = fx.min(1.0 - fx).min(fy.min(1.0 - fy) * 0.7);
            let mortar = edge_d < 0.045;
            let stone_v = hash2(col.rem_euclid(3), row.rem_euclid(6), 863);
            let moss = tile_fbm(u * 2.0, v * 2.0, 5, 3, 877);

            let (r, g, b, rough, h, ao) = if mortar {
                (0.16, 0.155, 0.145, 0.94, 0.18 + grain * 0.1, 0.48)
            } else {
                let warm = 0.28 + stone_v * 0.16 + grain * 0.08;
                let moss_mix = ((moss - 0.58) / 0.20).clamp(0.0, 0.35);
                let sr = warm * 1.04 * (1.0 - moss_mix) + 0.10 * moss_mix;
                let sg = warm * 0.98 * (1.0 - moss_mix) + 0.16 * moss_mix;
                let sb = warm * 0.88 * (1.0 - moss_mix) + 0.08 * moss_mix;
                (
                    sr,
                    sg,
                    sb,
                    (0.76 + grain * 0.16).clamp(0.55, 0.95),
                    0.72 + grain * 0.25 + (edge_d * 2.0).min(0.15),
                    0.82 + grain * 0.18,
                )
            };
            height[y * s + x] = h;
            albedo[idx] = to_srgb_u8(r);
            albedo[idx + 1] = to_srgb_u8(g);
            albedo[idx + 2] = to_srgb_u8(b);
            albedo[idx + 3] = 255;
            orm[idx] = (ao.clamp(0.25, 1.0) * 255.0) as u8;
            orm[idx + 1] = (rough * 255.0) as u8;
            orm[idx + 2] = 0;
            orm[idx + 3] = 255;
        }
    }

    let normal_tex = height_to_normal_map(&height, size, 2.4);
    CpuMaterial {
        name: "harbor_stone".into(),
        shading_model: ShadingModel3d::StandardPbr,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 0.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex,
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        ..CpuMaterial::default()
    }
}

/// Generates sun-baked weathered coastal lime plaster (warm cream / ochre / salmon walls).
pub fn generate_coastal_plaster_material(
    name: &str,
    tint: [f32; 3],
    size: u32,
    seed: u32,
) -> CpuMaterial {
    let s = size as usize;
    let mut albedo = vec![0u8; s * s * 4];
    let mut orm = vec![0u8; s * s * 4];
    let mut height = vec![0.0f32; s * s];

    for y in 0..s {
        let v = y as f32 / s as f32;
        for x in 0..s {
            let u = x as f32 / s as f32;
            let idx = (y * s + x) * 4;
            let patch = tile_fbm(u, v, 4, 3, 901 + seed);
            let grain = tile_value_noise(u, v, 24, 919 + seed);
            let damp_base = (1.0 - (1.0 - v).powf(4.0) * 0.22).clamp(0.74, 1.0);
            let k = (0.82 + patch * 0.20 + grain * 0.025) * damp_base;
            height[y * s + x] = patch * 0.80 + grain * 0.20;
            albedo[idx] = to_srgb_u8(tint[0] * k);
            albedo[idx + 1] = to_srgb_u8(tint[1] * k);
            albedo[idx + 2] = to_srgb_u8(tint[2] * k);
            albedo[idx + 3] = 255;
            orm[idx] = ((0.88 + patch * 0.12) * 255.0) as u8;
            orm[idx + 1] = ((0.76 + (1.0 - patch) * 0.14) * 255.0) as u8;
            orm[idx + 2] = 0;
            orm[idx + 3] = 255;
        }
    }

    let normal_tex = height_to_normal_map(&height, size, 0.55);
    CpuMaterial {
        name: name.into(),
        shading_model: ShadingModel3d::StandardPbr,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 0.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex,
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        ..CpuMaterial::default()
    }
}

/// Generates weathered red-and-white painted maritime lighthouse masonry bands.
pub fn generate_lighthouse_tower_material(size: u32) -> CpuMaterial {
    let s = size as usize;
    let mut albedo = vec![0u8; s * s * 4];
    let mut orm = vec![0u8; s * s * 4];
    let mut height = vec![0.0f32; s * s];

    for y in 0..s {
        let v = y as f32 / s as f32;
        for x in 0..s {
            let u = x as f32 / s as f32;
            let idx = (y * s + x) * 4;
            let wear = tile_fbm(u, v, 6, 3, 941);
            let grain = tile_value_noise(u, v, 24, 953);
            let streak = tile_fbm(u * 3.0, v * 0.5, 6, 3, 967);
            let band = ((v * 5.0).floor() as i32) % 2 == 1;
            let salt = (1.0 - streak * 0.18).clamp(0.76, 1.0);
            let (r, g, b) = if band {
                (0.58 * salt, 0.10 * salt, 0.08 * salt)
            } else {
                let w = (0.80 + wear * 0.10) * salt;
                (w, w * 0.97, w * 0.92)
            };
            height[y * s + x] = wear * 0.78 + grain * 0.22;
            albedo[idx] = to_srgb_u8(r);
            albedo[idx + 1] = to_srgb_u8(g);
            albedo[idx + 2] = to_srgb_u8(b);
            albedo[idx + 3] = 255;
            orm[idx] = ((0.86 + wear * 0.14) * 255.0) as u8;
            orm[idx + 1] = ((0.64 + wear * 0.20) * 255.0) as u8;
            orm[idx + 2] = 0;
            orm[idx + 3] = 255;
        }
    }

    let normal_tex = height_to_normal_map(&height, size, 0.55);
    CpuMaterial {
        name: "lighthouse_masonry".into(),
        shading_model: ShadingModel3d::StandardPbr,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 0.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex,
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        ..CpuMaterial::default()
    }
}

/// Generates weathered maritime painted fishing-boat hull (red anti-fouling lower hull + white/navy strakes).
pub fn generate_boat_hull_material(name: &str, top_rgb: [f32; 3], size: u32) -> CpuMaterial {
    let s = size as usize;
    let mut albedo = vec![0u8; s * s * 4];
    let mut orm = vec![0u8; s * s * 4];
    let mut height = vec![0.0f32; s * s];

    for y in 0..s {
        let v = y as f32 / s as f32; // 0 = port sheer, 0.5 = keel, 1 = stbd sheer
        let dist_keel = (v - 0.5).abs() * 2.0; // 0 = keel bottom, 1 = upper gunwale
        for x in 0..s {
            let u = x as f32 / s as f32;
            let idx = (y * s + x) * 4;
            let plank = ((dist_keel * 12.0).fract() < 0.07) as i32 as f32;
            let grain = tile_fbm(u * 4.0, v * 12.0, 6, 3, 977);
            let wear = tile_fbm(u, v, 5, 3, 983);

            let (r, g, b, rough) = if dist_keel < 0.42 {
                // Dark crimson anti-fouling bottom paint
                (0.32 + wear * 0.08, 0.07 + wear * 0.02, 0.06, 0.46)
            } else if dist_keel < 0.49 {
                // Crisp painted waterline accent stripe
                (0.82, 0.80, 0.75, 0.35)
            } else {
                // Weathered top painted strakes
                let k = (0.84 + grain * 0.18 - plank * 0.25).clamp(0.4, 1.05);
                (
                    top_rgb[0] * k,
                    top_rgb[1] * k,
                    top_rgb[2] * k,
                    0.40 + wear * 0.18,
                )
            };
            height[y * s + x] = grain * 0.5 - plank * 0.7;
            albedo[idx] = to_srgb_u8(r);
            albedo[idx + 1] = to_srgb_u8(g);
            albedo[idx + 2] = to_srgb_u8(b);
            albedo[idx + 3] = 255;
            orm[idx] = ((0.92 - plank * 0.3) * 255.0) as u8;
            orm[idx + 1] = (rough * 255.0) as u8;
            orm[idx + 2] = 0;
            orm[idx + 3] = 255;
        }
    }

    let normal_tex = height_to_normal_map(&height, size, 1.5);
    CpuMaterial {
        name: name.into(),
        shading_model: ShadingModel3d::StandardPbr,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 0.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex,
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        ..CpuMaterial::default()
    }
}

/// Generates Mediterranean coastal pine needle foliage with backlit subsurface shading.
pub fn generate_pine_foliage_material(size: u32) -> CpuMaterial {
    let s = size as usize;
    let mut albedo = vec![0u8; s * s * 4];
    let mut orm = vec![0u8; s * s * 4];
    let mut height = vec![0.0f32; s * s];

    for y in 0..s {
        let v = y as f32 / s as f32;
        for x in 0..s {
            let u = x as f32 / s as f32;
            let idx = (y * s + x) * 4;
            let clump = tile_fbm(u, v, 10, 4, 991);
            let needle = tile_value_noise(u * 2.0, v * 2.0, 48, 997);
            let lit = 0.65 + clump * 0.45 + needle * 0.15;
            height[y * s + x] = clump * 0.6 + needle * 0.4;
            albedo[idx] = to_srgb_u8(0.085 * lit);
            albedo[idx + 1] = to_srgb_u8(0.155 * lit);
            albedo[idx + 2] = to_srgb_u8(0.062 * lit);
            albedo[idx + 3] = 255;
            orm[idx] = ((0.55 + clump * 0.45) * 255.0) as u8;
            orm[idx + 1] = ((0.68 + needle * 0.22) * 255.0) as u8;
            orm[idx + 2] = 0;
            orm[idx + 3] = 255;
        }
    }

    let normal_tex = height_to_normal_map(&height, size, 2.2);
    CpuMaterial {
        name: "coastal_pine_foliage".into(),
        shading_model: ShadingModel3d::FoliageSubsurface,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 0.0,
        ior: 1.45,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex,
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        ..CpuMaterial::default()
    }
}

#[inline]
fn to_srgb_u8(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}
