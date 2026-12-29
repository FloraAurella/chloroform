//! glTF 2.0 / `.glb` asset importer with PBR materials, node hierarchy, skeletal skinning,
//! morph targets (Blendshapes), and TRS/morph keyframe animations.

use crate::material::{
    generate_procedural_pbr, load_texture_file_with_size, CpuMaterial, CpuTexture,
};
use crate::mesh::{
    bake_vertex_curvature_and_cavity, compute_aabb, compute_tangents, CpuMesh, MorphDeltaGpu,
    Vertex3d,
};
use anyhow::{Context, Result};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use vstruc_core::{
    AssetQualityTier, ProceduralMaterialKind, ResolvedSurfaceLayers, ShadingModel3d,
    SurfaceLayerPreset, SurfaceLayers3dSpec,
};

#[derive(Debug, Clone)]
pub struct LoadedGltfPrimitive {
    pub mesh: CpuMesh,
    pub material_index: usize,
    pub node_index: usize,
    pub skin_index: Option<usize>,
    pub default_morph_weights: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct GltfNodeData {
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

#[derive(Debug, Clone)]
pub struct GltfSkinData {
    pub joint_nodes: Vec<usize>,
    pub inverse_bind_matrices: Vec<Mat4>,
}

#[derive(Debug, Clone)]
pub enum GltfAnimOutput {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
    MorphWeights(Vec<Vec<f32>>),
}

#[derive(Debug, Clone)]
pub struct GltfAnimChannel {
    pub target_node: usize,
    pub times: Vec<f32>,
    pub output: GltfAnimOutput,
}

#[derive(Debug, Clone)]
pub struct GltfAnimationData {
    pub name: String,
    pub duration: f32,
    pub channels: Vec<GltfAnimChannel>,
}

#[derive(Debug, Clone)]
pub struct LoadedGltfAsset {
    pub primitives: Vec<LoadedGltfPrimitive>,
    pub materials: Vec<CpuMaterial>,
    pub nodes: Vec<GltfNodeData>,
    pub skins: Vec<GltfSkinData>,
    pub animations: Vec<GltfAnimationData>,
}

impl LoadedGltfAsset {
    /// Evaluates world transforms for all nodes + skinning joint matrices + morph weights at `time_sec`.
    pub fn evaluate_pose(
        &self,
        clip_name: Option<&str>,
        time_sec: f32,
        loop_anim: bool,
    ) -> (Vec<Mat4>, Vec<Vec<Mat4>>, HashMap<usize, Vec<f32>>) {
        let mut trs: Vec<(Vec3, Quat, Vec3)> = self
            .nodes
            .iter()
            .map(|n| (n.translation, n.rotation, n.scale))
            .collect();
        let mut morphs: HashMap<usize, Vec<f32>> = HashMap::new();

        let anim = if let Some(want) = clip_name {
            self.animations
                .iter()
                .find(|a| a.name == want)
                .or_else(|| {
                    want.parse::<usize>()
                        .ok()
                        .and_then(|i| self.animations.get(i))
                })
                .or_else(|| self.animations.first())
        } else {
            self.animations.first()
        };

        if let Some(anim) = anim {
            let t = if anim.duration > 1e-4 {
                if loop_anim {
                    time_sec.rem_euclid(anim.duration)
                } else {
                    time_sec.clamp(0.0, anim.duration)
                }
            } else {
                0.0
            };

            for ch in &anim.channels {
                if ch.target_node >= trs.len() || ch.times.is_empty() {
                    continue;
                }
                let (i0, i1, frac) = sample_keyframe_index(&ch.times, t);
                match &ch.output {
                    GltfAnimOutput::Translation(vals) => {
                        if let (Some(a), Some(b)) = (vals.get(i0), vals.get(i1)) {
                            trs[ch.target_node].0 = a.lerp(*b, frac);
                        }
                    }
                    GltfAnimOutput::Rotation(vals) => {
                        if let (Some(a), Some(b)) = (vals.get(i0), vals.get(i1)) {
                            trs[ch.target_node].1 = a.slerp(*b, frac).normalize();
                        }
                    }
                    GltfAnimOutput::Scale(vals) => {
                        if let (Some(a), Some(b)) = (vals.get(i0), vals.get(i1)) {
                            trs[ch.target_node].2 = a.lerp(*b, frac);
                        }
                    }
                    GltfAnimOutput::MorphWeights(frames) => {
                        if let (Some(a), Some(b)) = (frames.get(i0), frames.get(i1)) {
                            let w: Vec<f32> = a
                                .iter()
                                .zip(b.iter())
                                .map(|(va, vb)| va + (vb - va) * frac)
                                .collect();
                            morphs.insert(ch.target_node, w);
                        }
                    }
                }
            }
        }

        // Compute world matrices top-down (handles arbitrary parent order via memoized recursion)
        let mut world = vec![Mat4::IDENTITY; self.nodes.len()];
        let mut computed = vec![false; self.nodes.len()];
        fn resolve_world(
            idx: usize,
            nodes: &[GltfNodeData],
            trs: &[(Vec3, Quat, Vec3)],
            world: &mut [Mat4],
            computed: &mut [bool],
        ) -> Mat4 {
            if computed[idx] {
                return world[idx];
            }
            let (t, r, s) = trs[idx];
            let local = Mat4::from_scale_rotation_translation(s, r, t);
            let m = if let Some(p) = nodes[idx].parent {
                resolve_world(p, nodes, trs, world, computed) * local
            } else {
                local
            };
            world[idx] = m;
            computed[idx] = true;
            m
        }
        for i in 0..self.nodes.len() {
            resolve_world(i, &self.nodes, &trs, &mut world, &mut computed);
        }

        // Compute skin joint matrices (world_joint * inverse_bind)
        let mut skin_mats = Vec::with_capacity(self.skins.len());
        for skin in &self.skins {
            let mut mats = Vec::with_capacity(skin.joint_nodes.len());
            for (ji, &node_idx) in skin.joint_nodes.iter().enumerate() {
                let j_world = world.get(node_idx).copied().unwrap_or(Mat4::IDENTITY);
                let ibm = skin
                    .inverse_bind_matrices
                    .get(ji)
                    .copied()
                    .unwrap_or(Mat4::IDENTITY);
                mats.push(j_world * ibm);
            }
            skin_mats.push(mats);
        }

        (world, skin_mats, morphs)
    }
}

fn sample_keyframe_index(times: &[f32], t: f32) -> (usize, usize, f32) {
    if times.len() <= 1 || t <= times[0] {
        return (0, 0, 0.0);
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return (last, last, 0.0);
    }
    let pos = times.partition_point(|&x| x <= t);
    let i1 = pos.min(last);
    let i0 = i1.saturating_sub(1);
    let dt = (times[i1] - times[i0]).max(1e-6);
    (i0, i1, ((t - times[i0]) / dt).clamp(0.0, 1.0))
}

/// Imports a `.glb` or `.gltf` file from disk.
pub fn load_gltf_asset(path: &Path) -> Result<LoadedGltfAsset> {
    let (document, buffers, images) = gltf::import(path)
        .with_context(|| format!("Failed to import glTF/GLB asset {}", path.display()))?;
    parse_gltf_document(&document, &buffers, &images, path.parent(), Some(path))
}

/// Imports an in-memory `.glb` byte slice (also used by unit tests).
pub fn load_gltf_from_slice(bytes: &[u8]) -> Result<LoadedGltfAsset> {
    let (document, buffers, images) =
        gltf::import_slice(bytes).context("Failed to import in-memory GLB bytes")?;
    parse_gltf_document(&document, &buffers, &images, None, None)
}

fn convert_gltf_image(img: &gltf::image::Data, srgb: bool) -> CpuTexture {
    let mut rgba = Vec::with_capacity((img.width * img.height * 4) as usize);
    match img.format {
        gltf::image::Format::R8G8B8A8 => rgba.extend_from_slice(&img.pixels),
        gltf::image::Format::R8G8B8 => {
            for px in img.pixels.chunks_exact(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        gltf::image::Format::R8G8 => {
            for px in img.pixels.chunks_exact(2) {
                rgba.extend_from_slice(&[px[0], px[1], 0, 255]);
            }
        }
        gltf::image::Format::R8 => {
            for &px in &img.pixels {
                rgba.extend_from_slice(&[px, px, px, 255]);
            }
        }
        _ => {
            // 16-bit fallback: take high byte per channel
            let stride = match img.format {
                gltf::image::Format::R16 => 2,
                gltf::image::Format::R16G16 => 4,
                gltf::image::Format::R16G16B16 => 6,
                gltf::image::Format::R16G16B16A16 => 8,
                _ => 4,
            };
            for px in img.pixels.chunks_exact(stride) {
                let r = px.get(1).copied().unwrap_or(255);
                let g = px.get(3).copied().unwrap_or(r);
                let b = px.get(5).copied().unwrap_or(r);
                let a = px.get(7).copied().unwrap_or(255);
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }
    }
    CpuTexture {
        width: img.width,
        height: img.height,
        srgb,
        rgba,
    }
}

fn parse_gltf_document(
    document: &gltf::Document,
    buffers: &[gltf::buffer::Data],
    images: &[gltf::image::Data],
    base_dir: Option<&Path>,
    asset_path: Option<&Path>,
) -> Result<LoadedGltfAsset> {
    let asset_label = asset_path
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "memory://glb".to_string());
    // 1. Parse materials (+ index 0 fallback material)
    let mut materials = Vec::new();
    for (mi, mat) in document.materials().enumerate() {
        let pbr = mat.pbr_metallic_roughness();
        let has_albedo_img = pbr
            .base_color_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .is_some();
        let has_normal_img = mat
            .normal_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .is_some();
        let has_orm_img = pbr
            .metallic_roughness_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .is_some()
            || mat
                .occlusion_texture()
                .and_then(|t| images.get(t.texture().source().index()))
                .is_some();
        let has_emissive_img = mat
            .emissive_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .is_some();
        let albedo_tex = pbr
            .base_color_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .map(|img| convert_gltf_image(img, true))
            .unwrap_or_else(CpuTexture::white_srgb);
        let normal_tex = mat
            .normal_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .map(|img| convert_gltf_image(img, false))
            .unwrap_or_else(CpuTexture::flat_normal);
        let mr_tex = pbr
            .metallic_roughness_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .map(|img| convert_gltf_image(img, false));
        let ao_tex = mat
            .occlusion_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .map(|img| convert_gltf_image(img, false));

        // Pack AO (R), Roughness (G), Metallic (B) into single ORM texture
        let orm_tex = match (ao_tex, mr_tex) {
            (Some(ao), Some(mut mr)) if ao.width == mr.width && ao.height == mr.height => {
                for i in (0..mr.rgba.len()).step_by(4) {
                    mr.rgba[i] = ao.rgba[i];
                }
                mr
            }
            (None, Some(mut mr)) => {
                for i in (0..mr.rgba.len()).step_by(4) {
                    mr.rgba[i] = 255; // full AO
                }
                mr
            }
            (Some(ao), None) => {
                let mut out = ao;
                for i in (0..out.rgba.len()).step_by(4) {
                    out.rgba[i + 1] = 255;
                    out.rgba[i + 2] = 255;
                }
                out
            }
            _ => CpuTexture::default_orm(),
        };

        let emissive_tex = mat
            .emissive_texture()
            .and_then(|t| images.get(t.texture().source().index()))
            .map(|img| convert_gltf_image(img, true))
            .unwrap_or_else(CpuTexture::white_srgb);

        let mut alpha_cutoff = match mat.alpha_mode() {
            gltf::material::AlphaMode::Mask => mat.alpha_cutoff().unwrap_or(0.5),
            _ => 0.0,
        };
        let mut surface_preset = SurfaceLayerPreset::None;
        let mut surface_layers_override: Option<SurfaceLayers3dSpec> = None;

        // M5: Parse standard glTF 2.0 KHR PBR extensions emitted by Three.js GLTFExporter & Blender
        let em_strength = mat.emissive_strength().unwrap_or(1.0).max(0.0);
        let ef = mat.emissive_factor();
        let mut emissive = [
            ef[0] * em_strength,
            ef[1] * em_strength,
            ef[2] * em_strength,
        ];
        let mut ior = mat.ior().unwrap_or(1.5).clamp(1.0, 2.8);
        let mut transmission = mat
            .transmission()
            .map(|t| t.transmission_factor())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);
        let mut absorption_distance = mat
            .volume()
            .map(|v| v.attenuation_distance())
            .filter(|d| d.is_finite() && *d > 0.005)
            .unwrap_or(0.25);
        // KHR_texture_transform (offset / non-uniform scale / rotation) is baked directly onto primitive UVs below
        let mut uv_scale = 1.0f32;
        let mut clearcoat = 0.0f32;
        let mut clearcoat_roughness = 0.08f32;
        let mut shading_model = if transmission > 0.05 {
            ShadingModel3d::ClearcoatGlass
        } else {
            ShadingModel3d::StandardPbr
        };

        let mut base_color = pbr.base_color_factor();
        let mut roughness = pbr.roughness_factor().clamp(0.03, 1.0);
        let mut metallic = pbr.metallic_factor().clamp(0.0, 1.0);
        let mut final_albedo = albedo_tex;
        let mut final_normal = normal_tex;
        let mut final_orm = orm_tex;
        let mut quality_tier = AssetQualityTier::Standard;
        let mut hero = false;
        let mut asset_id: Option<String> = None;
        let mut texture_sources: [Option<String>; 4] = [
            if has_albedo_img {
                Some(format!("{asset_label}#mat_{mi}_albedo"))
            } else {
                None
            },
            if has_normal_img {
                Some(format!("{asset_label}#mat_{mi}_normal"))
            } else {
                None
            },
            if has_orm_img {
                Some(format!("{asset_label}#mat_{mi}_orm"))
            } else {
                None
            },
            if has_emissive_img {
                Some(format!("{asset_label}#mat_{mi}_emissive"))
            } else {
                None
            },
        ];
        let mut texture_source_bytes: [u64; 4] = [
            if has_albedo_img {
                final_albedo.rgba.len() as u64
            } else {
                0
            },
            if has_normal_img {
                final_normal.rgba.len() as u64
            } else {
                0
            },
            if has_orm_img {
                final_orm.rgba.len() as u64
            } else {
                0
            },
            if has_emissive_img {
                emissive_tex.rgba.len() as u64
            } else {
                0
            },
        ];

        // M5/M9: Parse optional Three.js `mat.userData.chl` extras hook (procedural PBR, shaders, external 2K/4K maps, hero tier)
        if let Some(raw_extras) = mat.extras().as_ref() {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_extras.get()) {
                let chl = val.get("chl").unwrap_or(&val);
                if let Some(proc_name) = chl.get("procedural").and_then(|v| v.as_str()) {
                    let proc_json = serde_json::Value::String(proc_name.to_string());
                    if let Ok(kind) = serde_json::from_value::<ProceduralMaterialKind>(proc_json) {
                        let proc_mat = generate_procedural_pbr(kind, 1024);
                        final_albedo = proc_mat.albedo_tex;
                        final_normal = proc_mat.normal_tex;
                        final_orm = proc_mat.orm_tex;
                        texture_sources[0] = Some(format!("procedural://{proc_name}#albedo"));
                        texture_sources[1] = Some(format!("procedural://{proc_name}#normal"));
                        texture_sources[2] = Some(format!("procedural://{proc_name}#orm"));
                        texture_source_bytes[0] = final_albedo.rgba.len() as u64;
                        texture_source_bytes[1] = final_normal.rgba.len() as u64;
                        texture_source_bytes[2] = final_orm.rgba.len() as u64;
                        // Keep base_color as tint multiplier when Three.js specified a non-white tint
                        roughness = 1.0;
                        metallic = 1.0;
                    } else {
                        eprintln!(
                            "[vstruc-render3d][warn] material '{}' uses unrecognized userData.chl.procedural='{}' (falling back to base glTF PBR; e.g. use 'woven_linen', 'walnut_furniture', 'dark_walnut_wood', 'wet_asphalt', 'weathered_concrete', 'tactile_fabric')",
                            mat.name().unwrap_or("unnamed"), proc_name
                        );
                    }
                }
                if let Some(qt_name) = chl.get("quality_tier").and_then(|v| v.as_str()) {
                    let qt_json = serde_json::Value::String(qt_name.to_string());
                    if let Ok(qt) = serde_json::from_value::<AssetQualityTier>(qt_json) {
                        quality_tier = qt;
                        if qt.is_hero_priority() {
                            hero = true;
                        }
                    }
                }
                if let Some(h_flag) = chl.get("hero").and_then(|v| v.as_bool()) {
                    hero = h_flag;
                }
                if let Some(aid) = chl.get("asset_id").and_then(|v| v.as_str()) {
                    asset_id = Some(aid.to_string());
                }
                let resolve_ext = |raw: &str| -> PathBuf {
                    let p = PathBuf::from(raw);
                    if p.is_absolute() {
                        p
                    } else if let Some(dir) = base_dir {
                        dir.join(p)
                    } else {
                        p
                    }
                };
                if let Some(albedo_p) = chl.get("albedo_map").and_then(|v| v.as_str()) {
                    let resolved = resolve_ext(albedo_p);
                    let (tex, bytes) = load_texture_file_with_size(&resolved, true)?;
                    final_albedo = tex;
                    texture_sources[0] = Some(resolved.display().to_string());
                    texture_source_bytes[0] = bytes;
                }
                if let Some(normal_p) = chl.get("normal_map").and_then(|v| v.as_str()) {
                    let resolved = resolve_ext(normal_p);
                    let (tex, bytes) = load_texture_file_with_size(&resolved, false)?;
                    final_normal = tex;
                    texture_sources[1] = Some(resolved.display().to_string());
                    texture_source_bytes[1] = bytes;
                }
                if let Some(orm_p) = chl
                    .get("roughness_metallic_map")
                    .or_else(|| chl.get("orm_map"))
                    .and_then(|v| v.as_str())
                {
                    let resolved = resolve_ext(orm_p);
                    let (tex, bytes) = load_texture_file_with_size(&resolved, false)?;
                    final_orm = tex;
                    texture_sources[2] = Some(resolved.display().to_string());
                    texture_source_bytes[2] = bytes;
                }
                if let Some(sm_name) = chl.get("shading_model").and_then(|v| v.as_str()) {
                    let sm_json = serde_json::Value::String(sm_name.to_string());
                    if let Ok(sm) = serde_json::from_value::<ShadingModel3d>(sm_json) {
                        shading_model = sm;
                    } else {
                        eprintln!(
                            "[vstruc-render3d][warn] material '{}' uses unrecognized userData.chl.shading_model='{}' (valid: standard_pbr, ocean_water, foliage_subsurface, terrain_triplanar, clearcoat_glass)",
                            mat.name().unwrap_or("unnamed"), sm_name
                        );
                    }
                }
                if let Some(v) = chl.get("uv_scale").and_then(|v| v.as_f64()) {
                    uv_scale = (v as f32).max(0.01);
                }
                if let Some(v) = chl.get("clearcoat").and_then(|v| v.as_f64()) {
                    clearcoat = (v as f32).clamp(0.0, 1.0);
                }
                if let Some(v) = chl.get("clearcoat_roughness").and_then(|v| v.as_f64()) {
                    clearcoat_roughness = (v as f32).clamp(0.02, 0.6);
                }
                if let Some(v) = chl.get("ior").and_then(|v| v.as_f64()) {
                    ior = (v as f32).clamp(1.0, 2.8);
                }
                if let Some(v) = chl.get("transmission").and_then(|v| v.as_f64()) {
                    transmission = (v as f32).clamp(0.0, 1.0);
                    if transmission > 0.05 && shading_model == ShadingModel3d::StandardPbr {
                        shading_model = ShadingModel3d::ClearcoatGlass;
                    }
                }
                if let Some(v) = chl.get("absorption_distance").and_then(|v| v.as_f64()) {
                    absorption_distance = (v as f32).max(0.01);
                }
                if let Some(v) = chl.get("emissive_strength").and_then(|v| v.as_f64()) {
                    let s = (v as f32).max(0.0);
                    emissive = [ef[0] * s, ef[1] * s, ef[2] * s];
                }
                if let Some(v) = chl.get("roughness").and_then(|v| v.as_f64()) {
                    roughness = (v as f32).clamp(0.02, 1.0);
                }
                if let Some(v) = chl.get("metallic").and_then(|v| v.as_f64()) {
                    metallic = (v as f32).clamp(0.0, 1.0);
                }
                if let Some(arr) = chl.get("base_color").and_then(|v| v.as_array()) {
                    if arr.len() >= 3 {
                        base_color[0] = arr[0].as_f64().unwrap_or(base_color[0] as f64) as f32;
                        base_color[1] = arr[1].as_f64().unwrap_or(base_color[1] as f64) as f32;
                        base_color[2] = arr[2].as_f64().unwrap_or(base_color[2] as f64) as f32;
                    }
                }
                if let Some(v) = chl.get("alpha_cutoff").and_then(|v| v.as_f64()) {
                    alpha_cutoff = (v as f32).clamp(0.0, 1.0);
                }
                if let Some(sp_name) = chl
                    .get("surface_preset")
                    .or_else(|| chl.get("surfacePreset"))
                    .and_then(|v| v.as_str())
                {
                    let sp_json = serde_json::Value::String(sp_name.to_string());
                    if let Ok(sp) = serde_json::from_value::<SurfaceLayerPreset>(sp_json) {
                        surface_preset = sp;
                    } else {
                        eprintln!(
                            "[vstruc-render3d][warn] material '{}' uses unrecognized userData.chl.surface_preset='{}' (valid: none, aged_concrete, weathered_wood, painted_rusted_metal, wet_asphalt_road, tactile_fabric, architectural_glass)",
                            mat.name().unwrap_or("unnamed"), sp_name
                        );
                    }
                }
                if let Some(layers_val) = chl.get("layers") {
                    if let Ok(parsed) =
                        serde_json::from_value::<SurfaceLayers3dSpec>(layers_val.clone())
                    {
                        surface_layers_override = Some(parsed);
                    }
                }
            }
        }
        let layers: ResolvedSurfaceLayers =
            surface_preset.resolve(surface_layers_override.as_ref());

        materials.push(CpuMaterial {
            name: mat
                .name()
                .map(str::to_string)
                .unwrap_or_else(|| format!("gltf_mat_{mi}")),
            shading_model,
            base_color,
            roughness,
            metallic,
            emissive,
            uv_scale,
            ior,
            transmission,
            clearcoat,
            clearcoat_roughness,
            absorption_distance,
            alpha_cutoff,
            layers,
            quality_tier,
            hero,
            asset_id,
            texture_sources,
            texture_source_bytes,
            albedo_tex: final_albedo,
            normal_tex: final_normal,
            orm_tex: final_orm,
            emissive_tex,
        });
    }
    let default_mat_idx = materials.len();
    materials.push(CpuMaterial::default());

    // 2. Parse node hierarchy
    let node_count = document.nodes().len();
    let mut nodes: Vec<GltfNodeData> = document
        .nodes()
        .map(|n| {
            let (t, r, s) = n.transform().decomposed();
            GltfNodeData {
                name: n
                    .name()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("node_{}", n.index())),
                parent: None,
                children: n.children().map(|c| c.index()).collect(),
                translation: Vec3::from_array(t),
                rotation: Quat::from_xyzw(r[0], r[1], r[2], r[3]).normalize(),
                scale: Vec3::from_array(s),
            }
        })
        .collect();
    for parent_idx in 0..node_count {
        let children = nodes[parent_idx].children.clone();
        for c in children {
            if c < node_count {
                nodes[c].parent = Some(parent_idx);
            }
        }
    }

    // 3. Parse skins
    let mut skins = Vec::new();
    for skin in document.skins() {
        let reader = skin.reader(|b| buffers.get(b.index()).map(|d| d.0.as_slice()));
        let ibms: Vec<Mat4> = reader
            .read_inverse_bind_matrices()
            .map(|iter| iter.map(|m| Mat4::from_cols_array_2d(&m)).collect())
            .unwrap_or_default();
        let joint_nodes: Vec<usize> = skin.joints().map(|j| j.index()).collect();
        skins.push(GltfSkinData {
            joint_nodes,
            inverse_bind_matrices: ibms,
        });
    }

    // 4. Parse animations
    let mut animations = Vec::new();
    for (ai, anim) in document.animations().enumerate() {
        let mut channels = Vec::new();
        let mut max_time = 0.0f32;
        for ch in anim.channels() {
            let reader = ch.reader(|b| buffers.get(b.index()).map(|d| d.0.as_slice()));
            let Some(times_iter) = reader.read_inputs() else {
                continue;
            };
            let times: Vec<f32> = times_iter.collect();
            if let Some(&last_t) = times.last() {
                max_time = max_time.max(last_t);
            }
            let Some(outputs) = reader.read_outputs() else {
                continue;
            };
            let output = match outputs {
                gltf::animation::util::ReadOutputs::Translations(it) => {
                    GltfAnimOutput::Translation(it.map(Vec3::from_array).collect())
                }
                gltf::animation::util::ReadOutputs::Rotations(it) => GltfAnimOutput::Rotation(
                    it.into_f32()
                        .map(|q| Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize())
                        .collect(),
                ),
                gltf::animation::util::ReadOutputs::Scales(it) => {
                    GltfAnimOutput::Scale(it.map(Vec3::from_array).collect())
                }
                gltf::animation::util::ReadOutputs::MorphTargetWeights(it) => {
                    let flat: Vec<f32> = it.into_f32().collect();
                    let k = times.len().max(1);
                    let stride = (flat.len() / k).max(1);
                    let frames = flat.chunks(stride).map(|c| c.to_vec()).collect();
                    GltfAnimOutput::MorphWeights(frames)
                }
            };
            channels.push(GltfAnimChannel {
                target_node: ch.target().node().index(),
                times,
                output,
            });
        }
        animations.push(GltfAnimationData {
            name: anim
                .name()
                .map(str::to_string)
                .unwrap_or_else(|| format!("anim_{ai}")),
            duration: max_time,
            channels,
        });
    }

    // 5. Parse mesh primitives per node
    let mut primitives = Vec::new();
    for node in document.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let skin_index = node.skin().map(|s| s.index());
        let mesh_weights: Vec<f32> = node
            .weights()
            .or_else(|| mesh.weights())
            .map(|w| w.to_vec())
            .unwrap_or_default();

        // Extract optional morph target names from mesh.extras.targetNames
        let target_names: Vec<String> = mesh
            .extras()
            .as_ref()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw.get()).ok())
            .and_then(|v| {
                v.get("targetNames")?.as_array().map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
            })
            .unwrap_or_default();

        for (pi, prim) in mesh.primitives().enumerate() {
            if prim.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = prim.reader(|b| buffers.get(b.index()).map(|d| d.0.as_slice()));
            let Some(positions_iter) = reader.read_positions() else {
                continue;
            };
            let positions: Vec<[f32; 3]> = positions_iter.collect();
            let vcount = positions.len();
            if vcount == 0 {
                continue;
            }

            let indices: Vec<u32> = reader
                .read_indices()
                .map(|r| r.into_u32().collect())
                .unwrap_or_else(|| (0..vcount as u32).collect());

            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_else(|| compute_smooth_normals(&positions, &indices));

            let mut uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|r| r.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; vcount]);

            // M7: Apply full glTF `KHR_texture_transform` (scale, rotation, offset) directly onto primitive UVs
            // so texture atlases, non-uniform repeats, and rotated decals work identically in raster_pbr & pathtrace!
            if let Some(xf) = prim
                .material()
                .pbr_metallic_roughness()
                .base_color_texture()
                .and_then(|t| t.texture_transform())
            {
                let sc = xf.scale();
                let off = xf.offset();
                let rot = xf.rotation();
                let (sr, cr) = rot.sin_cos();
                for uv in &mut uvs {
                    let su = uv[0] * sc[0];
                    let sv = uv[1] * sc[1];
                    let ru = su * cr - sv * sr;
                    let rv = su * sr + sv * cr;
                    uv[0] = ru + off[0];
                    uv[1] = rv + off[1];
                }
            }

            let tangents: Option<Vec<[f32; 4]>> = reader.read_tangents().map(|it| it.collect());
            let authored_colors: Option<Vec<[f32; 4]>> =
                reader.read_colors(0).map(|r| r.into_rgba_f32().collect());
            let joints: Vec<[u32; 4]> = reader
                .read_joints(0)
                .map(|r| {
                    r.into_u16()
                        .map(|j| [j[0] as u32, j[1] as u32, j[2] as u32, j[3] as u32])
                        .collect()
                })
                .unwrap_or_else(|| vec![[0, 0, 0, 0]; vcount]);
            let weights: Vec<[f32; 4]> = reader
                .read_weights(0)
                .map(|r| {
                    r.into_f32()
                        .map(|w| {
                            let s = w[0] + w[1] + w[2] + w[3];
                            if s > 1e-5 {
                                [w[0] / s, w[1] / s, w[2] / s, w[3] / s]
                            } else {
                                [1.0, 0.0, 0.0, 0.0]
                            }
                        })
                        .collect()
                })
                .unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 0.0]; vcount]);

            let mut vertices = Vec::with_capacity(vcount);
            for i in 0..vcount {
                let tan = tangents
                    .as_ref()
                    .and_then(|t| t.get(i).copied())
                    .unwrap_or([1.0, 0.0, 0.0, 1.0]);
                let col = authored_colors
                    .as_ref()
                    .and_then(|c| c.get(i).copied())
                    .unwrap_or([0.0, 0.0, 1.0, 1.0]);
                vertices.push(Vertex3d {
                    position: positions[i],
                    normal: normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]),
                    tangent: tan,
                    uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]),
                    joints: joints.get(i).copied().unwrap_or([0, 0, 0, 0]),
                    weights: weights.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]),
                    color: col,
                });
            }
            if tangents.is_none() {
                compute_tangents(&mut vertices, &indices);
            }
            // M11: Auto-bake geometric convex curvature (R) & concave cavity (G) whenever COLOR_0
            // is absent or left R/G untouched (so spatial masks painted in B/A still get geometric wear/cavity!).
            let has_explicit_rg = authored_colors
                .as_ref()
                .is_some_and(|cols| cols.iter().any(|c| c[0] > 0.002 || c[1] > 0.002));
            if !has_explicit_rg {
                bake_vertex_curvature_and_cavity(&mut vertices, &indices);
            }

            // Read Morph Targets (Blendshapes)
            let mut morph_targets = Vec::new();
            for (ti, (pos_disp, norm_disp, _tan_disp)) in reader.read_morph_targets().enumerate() {
                let dp: Vec<[f32; 3]> = pos_disp
                    .map(|it| it.collect())
                    .unwrap_or_else(|| vec![[0.0; 3]; vcount]);
                let dn: Vec<[f32; 3]> = norm_disp
                    .map(|it| it.collect())
                    .unwrap_or_else(|| vec![[0.0; 3]; vcount]);
                let mut deltas = Vec::with_capacity(vcount);
                for vi in 0..vcount {
                    let p = dp.get(vi).copied().unwrap_or([0.0; 3]);
                    let n = dn.get(vi).copied().unwrap_or([0.0; 3]);
                    deltas.push(MorphDeltaGpu {
                        d_pos: [p[0], p[1], p[2], 0.0],
                        d_norm: [n[0], n[1], n[2], 0.0],
                    });
                }
                let tname = target_names
                    .get(ti)
                    .cloned()
                    .unwrap_or_else(|| format!("morph_{ti}"));
                morph_targets.push((tname, deltas));
            }

            let (aabb_min, aabb_max) = compute_aabb(&vertices);
            let cpu_mesh = CpuMesh {
                name: format!(
                    "{}_p{pi}",
                    mesh.name().unwrap_or_else(|| node.name().unwrap_or("mesh"))
                ),
                vertices,
                indices,
                morph_targets,
                aabb_min,
                aabb_max,
            };

            let material_index = prim.material().index().unwrap_or(default_mat_idx);
            primitives.push(LoadedGltfPrimitive {
                mesh: cpu_mesh,
                material_index,
                node_index: node.index(),
                skin_index,
                default_morph_weights: mesh_weights.clone(),
            });
        }
    }

    Ok(LoadedGltfAsset {
        primitives,
        materials,
        nodes,
        skins,
        animations,
    })
}

fn compute_smooth_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut acc = vec![Vec3::ZERO; positions.len()];
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
            continue;
        }
        let p0 = Vec3::from_array(positions[i0]);
        let p1 = Vec3::from_array(positions[i1]);
        let p2 = Vec3::from_array(positions[i2]);
        let fnrm = (p1 - p0).cross(p2 - p0);
        acc[i0] += fnrm;
        acc[i1] += fnrm;
        acc[i2] += fnrm;
    }
    acc.into_iter()
        .map(|n| n.normalize_or(Vec3::Y).to_array())
        .collect()
}

/// Helper to build a minimal valid in-memory `.glb` containing a skinned/morphed mesh (for tests).
pub fn build_test_glb_cube_with_morph() -> Vec<u8> {
    // 4 vertices (2 triangles = 1 quad) with 1 morph target shifting +Y by 0.5
    let positions: [[f32; 3]; 4] = [
        [-0.5, 0.0, -0.5],
        [0.5, 0.0, -0.5],
        [0.5, 1.0, -0.5],
        [-0.5, 1.0, -0.5],
    ];
    let normals: [[f32; 3]; 4] = [[0.0, 0.0, 1.0]; 4];
    let morph_dp: [[f32; 3]; 4] = [[0.0, 0.5, 0.0]; 4];
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];

    let mut bin = Vec::new();
    let pos_off = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&positions));
    let nrm_off = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&normals));
    let morph_off = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&morph_dp));
    let idx_off = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&indices));
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let json_str = serde_json::json!({
        "asset": { "version": "2.0" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": "TestMorphPanel", "mesh": 0 }],
        "materials": [{
            "name": "TestGold",
            "pbrMetallicRoughness": {
                "baseColorFactor": [0.95, 0.72, 0.30, 1.0],
                "metallicFactor": 0.9,
                "roughnessFactor": 0.25
            }
        }],
        "meshes": [{
            "name": "MorphQuad",
            "extras": { "targetNames": ["jawOpen"] },
            "weights": [0.0],
            "primitives": [{
                "attributes": { "POSITION": 0, "NORMAL": 1 },
                "targets": [{ "POSITION": 2 }],
                "indices": 3,
                "material": 0
            }]
        }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": 48 },
            { "buffer": 0, "byteOffset": nrm_off, "byteLength": 48 },
            { "buffer": 0, "byteOffset": morph_off, "byteLength": 48 },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": 12 }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [-0.5, 0.0, -0.5], "max": [0.5, 1.0, -0.5] },
            { "bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC3", "min": [0.0, 0.5, 0.0], "max": [0.0, 0.5, 0.0] },
            { "bufferView": 3, "componentType": 5123, "count": 6, "type": "SCALAR" }
        ]
    })
    .to_string();

    let mut json_bytes = json_str.into_bytes();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes()); // "glTF"
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    // JSON chunk
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // "JSON"
    glb.extend_from_slice(&json_bytes);
    // BIN chunk
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // "BIN\0"
    glb.extend_from_slice(&bin);
    glb
}
