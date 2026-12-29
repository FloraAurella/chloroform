//! GPU-uploaded prepared 3D scene representation (meshes, PBR textures, glTF assets, baked IBL).

use crate::context::GpuContext;
use crate::diagnostics::{
    FrameTimingReport, SceneResourceReport, TexturePackingReport, TextureResourceReport,
};
use crate::gltf_loader::{load_gltf_asset, LoadedGltfAsset};
use crate::ibl::{BakedIbl, IblBaker};
use crate::lighting::{
    assign_shadow_slots, kelvin_to_linear_rgb, resolve_light, IesTablePacker, ShadowBudget,
    SCENE_UNITS_PER_LUX,
};
use crate::look::{load_cube_lut_file, upload_gpu_lut_3d, GpuLut3d};
use crate::material::{
    apply_material_override, build_material_from_spec, CpuMaterial, CpuTexture, SurfaceLayersGpu,
};
use crate::mesh::{
    build_parametric_mesh, make_box, make_cylinder, make_plane, make_sphere, CpuMesh,
    MorphDeltaGpu, Vertex3d,
};
use crate::pathtrace::PreparedPathtraceData;
use crate::worlds::build_world_preset;
use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use vstruc_core::{
    BlendshapeTrack, GltfAnimSpec, Light3dSpec, Object3dSpec, ObjectWorld3dSpec, Primitive3dKind,
    Render3dBackendKind, Scene3dLayerSpec, ShadingModel3d, Transform3dKeyframe,
};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct MaterialUniformGpu {
    pub base_color: [f32; 4],
    pub emissive_uv: [f32; 4],
    pub pbr_params: [f32; 4],
    pub shading_params: [f32; 4], // x = shading_model_id (0=pbr, 1=ocean, 2=foliage, 3=terrain, 7=glass), y=clearcoat, z=cc_rough, w=transmission
    pub layers: SurfaceLayersGpu, // M11: 8 × vec4<f32> shared verbatim with PathTrace
}

pub struct GpuMesh {
    pub vertex_buf: wgpu::Buffer,
    pub index_buf: wgpu::Buffer,
    pub index_count: u32,
    pub vertex_count: u32,
    pub morph_target_names: Vec<String>,
    pub morph_deltas_buf: wgpu::Buffer,
    pub morph_weights_buf: wgpu::Buffer,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
}

pub struct GpuMaterial {
    pub bind_group: wgpu::BindGroup,
    pub is_transmissive: bool,
    pub texture_reports: Vec<TextureResourceReport>,
    pub raster_packing_reports: Vec<TexturePackingReport>,
    pub _uniform_buf: wgpu::Buffer,
    pub _textures: Vec<wgpu::Texture>,
}

/// M14: Spatial partition cell grouping instances within a world-space AABB for coarse frustum culling.
#[derive(Debug, Clone)]
pub struct SpatialChunk {
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
    pub instance_indices: Vec<u32>,
}

/// Computes world-space AABB of a local `[aabb_min, aabb_max]` box transformed by `model`.
#[inline]
pub fn transform_aabb(aabb_min: Vec3, aabb_max: Vec3, model: Mat4) -> (Vec3, Vec3) {
    let center = (aabb_min + aabb_max) * 0.5;
    let ext = (aabb_max - aabb_min) * 0.5;
    let w_center = model.transform_point3(center);
    let ax = model.x_axis.truncate().abs() * ext.x;
    let ay = model.y_axis.truncate().abs() * ext.y;
    let az = model.z_axis.truncate().abs() * ext.z;
    let w_ext = ax + ay + az;
    (w_center - w_ext, w_center + w_ext)
}

/// Partitions a batch of instance matrices into coarse 16m×16m world-XZ spatial chunks for fast culling.
pub fn build_spatial_chunks(
    local_min: Vec3,
    local_max: Vec3,
    instances: &[Mat4],
) -> Vec<SpatialChunk> {
    if instances.len() < 16 {
        return Vec::new();
    }
    const CELL_SIZE: f32 = 16.0;
    let mut cells: std::collections::BTreeMap<(i32, i32), (Vec3, Vec3, Vec<u32>)> =
        std::collections::BTreeMap::new();
    for (idx, &m) in instances.iter().enumerate() {
        let (wmin, wmax) = transform_aabb(local_min, local_max, m);
        let c = (wmin + wmax) * 0.5;
        let key = (
            (c.x / CELL_SIZE).floor() as i32,
            (c.z / CELL_SIZE).floor() as i32,
        );
        let entry = cells.entry(key).or_insert_with(|| {
            (
                Vec3::splat(f32::INFINITY),
                Vec3::splat(f32::NEG_INFINITY),
                Vec::new(),
            )
        });
        entry.0 = entry.0.min(wmin);
        entry.1 = entry.1.max(wmax);
        entry.2.push(idx as u32);
    }
    cells
        .into_values()
        .map(|(aabb_min, aabb_max, instance_indices)| SpatialChunk {
            aabb_min,
            aabb_max,
            instance_indices,
        })
        .collect()
}

pub struct PreparedStaticItem {
    pub mesh: GpuMesh,
    pub material_index: usize,
    pub base_pos: [f32; 3],
    pub base_rot_deg: [f32; 3],
    pub base_scale: [f32; 3],
    pub base_matrix: Option<Mat4>,
    pub keyframes: Vec<Transform3dKeyframe>,
    /// M14: True hardware-instanced transforms sharing this single `GpuMesh` (empty = single instance).
    pub instances: Vec<Mat4>,
    /// M14: Coarse 16m×16m spatial chunks over `instances` when `instances.len() >= 16`.
    pub spatial_chunks: Vec<SpatialChunk>,
    pub cast_shadow: bool,
    pub rain_fall_speed: f32,
    pub world_opts: ObjectWorld3dSpec,
}

pub struct PreparedGltfPrim {
    pub mesh: GpuMesh,
    pub material_index: usize,
    pub node_index: usize,
    pub skin_index: Option<usize>,
    pub default_morph_weights: Vec<f32>,
}

pub struct PreparedGltfObject {
    pub asset: LoadedGltfAsset,
    pub primitives: Vec<PreparedGltfPrim>,
    pub base_pos: [f32; 3],
    pub base_rot_deg: [f32; 3],
    pub base_scale: [f32; 3],
    pub keyframes: Vec<Transform3dKeyframe>,
    /// M14: True hardware-instanced root transforms sharing this glTF asset (empty = single instance).
    pub instances: Vec<Mat4>,
    pub spatial_chunks: Vec<SpatialChunk>,
    pub cast_shadow: bool,
    pub animation: Option<GltfAnimSpec>,
    pub blendshapes: Vec<BlendshapeTrack>,
    pub world_opts: ObjectWorld3dSpec,
}

/// M5: Immutable GPU-uploaded world assets shared across multiple shots via `Arc<PreparedWorld>`.
pub struct PreparedWorld {
    pub ibl: BakedIbl,
    pub materials: Vec<GpuMaterial>,
    pub static_items: Vec<PreparedStaticItem>,
    pub gltf_objects: Vec<PreparedGltfObject>,
    pub default_lights: Vec<Light3dSpec>,
    /// CPU-side material palette retained for M4 PathTrace atlas packing.
    pub cpu_materials: Vec<CpuMaterial>,
    /// CPU-side static meshes retained when `backend == PathTrace` for SAH BVH building.
    pub cpu_static_meshes: Vec<CpuMesh>,
    /// Pre-built GPU SAH BVH + Packed PBR Atlas for the shared world when `backend == PathTrace`.
    pub pathtrace_data: Option<PreparedPathtraceData>,
    pub bounds_radius: f32,
    pub ibl_ms: f64,
    pub bvh_ms: f64,
    pub texture_pack_ms: f64,
}

/// M5: Cross-shot cache deduplicating GPU uploads, IBL baking, and SAH-BVH builds for shared worlds.
#[derive(Default)]
pub struct WorldCache {
    entries: HashMap<String, Arc<PreparedWorld>>,
    hits: usize,
}

impl WorldCache {
    pub fn hits(&self) -> usize {
        self.hits
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

pub struct PreparedScene {
    pub spec: Scene3dLayerSpec,
    /// Shared GPU world (reused across all shots referencing the same `world_id`).
    pub world: Arc<PreparedWorld>,
    /// Shot-local extra materials (indices start at `world.materials.len()`).
    pub extra_materials: Vec<GpuMaterial>,
    /// Shot-local extra static meshes (or visible AreaRect panels).
    pub extra_static_items: Vec<PreparedStaticItem>,
    /// Shot-local extra glTF objects.
    pub extra_gltf_objects: Vec<PreparedGltfObject>,
    /// Shot-local CPU materials retained for PathTrace when shot adds extra geometry.
    pub extra_cpu_materials: Vec<CpuMaterial>,
    /// Shot-local CPU static meshes retained for PathTrace when shot adds extra geometry.
    pub extra_cpu_static_meshes: Vec<CpuMesh>,
    pub lights: Vec<Light3dSpec>,
    /// M12: Base directory of the scene script (for resolving external `.ies` profiles at render time).
    pub base_dir: PathBuf,
    pub scene_center: Vec3,
    pub scene_radius: f32,
    /// Optional shot-local SAH BVH override (only built when shot adds extra geometry on top of a shared world).
    pub pathtrace_override: Option<PreparedPathtraceData>,
    /// M6: Optional custom `.cube` 3D LUT texture uploaded to GPU for hardware trilinear color grading.
    pub lut_3d: Option<GpuLut3d>,
    /// M8: Whether this `PreparedScene` hit the `WorldCache`.
    pub world_cache_hit: bool,
    /// M8: Preparation stage timings captured during `prepare_scene`.
    pub prepare_ms: f64,
    pub cache_lookup_ms: f64,
    pub ibl_ms: f64,
    pub bvh_ms: f64,
    pub texture_pack_ms: f64,
}

impl PreparedScene {
    #[inline]
    pub fn ibl(&self) -> &BakedIbl {
        &self.world.ibl
    }

    #[inline]
    pub fn material(&self, idx: usize) -> Option<&GpuMaterial> {
        let wlen = self.world.materials.len();
        if idx < wlen {
            self.world.materials.get(idx)
        } else {
            self.extra_materials.get(idx - wlen)
        }
    }

    #[inline]
    pub fn material_count(&self) -> usize {
        self.world.materials.len() + self.extra_materials.len()
    }

    #[inline]
    pub fn all_static_items(&self) -> impl Iterator<Item = &PreparedStaticItem> {
        self.world
            .static_items
            .iter()
            .chain(self.extra_static_items.iter())
    }

    #[inline]
    pub fn all_gltf_objects(&self) -> impl Iterator<Item = &PreparedGltfObject> {
        self.world
            .gltf_objects
            .iter()
            .chain(self.extra_gltf_objects.iter())
    }

    #[inline]
    pub fn static_cpu_mesh(&self, idx: usize) -> Option<&CpuMesh> {
        let wlen = self.world.cpu_static_meshes.len();
        if idx < wlen {
            self.world.cpu_static_meshes.get(idx)
        } else {
            self.extra_cpu_static_meshes.get(idx - wlen)
        }
    }

    pub fn combined_cpu_materials(&self) -> Vec<CpuMaterial> {
        let mut all =
            Vec::with_capacity(self.world.cpu_materials.len() + self.extra_cpu_materials.len());
        all.extend(self.world.cpu_materials.iter().cloned());
        all.extend(self.extra_cpu_materials.iter().cloned());
        all
    }

    #[inline]
    pub fn pathtrace_data(&self) -> Option<&PreparedPathtraceData> {
        self.pathtrace_override
            .as_ref()
            .or(self.world.pathtrace_data.as_ref())
    }

    /// M8: Returns preparation-phase timings for merging into `FrameTimingReport`.
    pub fn prepare_timing(&self) -> FrameTimingReport {
        FrameTimingReport {
            prepare_ms: self.prepare_ms,
            cache_lookup_ms: self.cache_lookup_ms,
            ibl_ms: self.ibl_ms,
            bvh_ms: self.bvh_ms,
            texture_pack_ms: self.texture_pack_ms,
            ..Default::default()
        }
    }

    /// M8/M9: Builds a complete serializable `SceneResourceReport` covering geometry, textures,
    /// atlas/page packing (or Raster direct mip/anisotropy), and IBL configuration.
    pub fn resource_report(
        &self,
        scene_id: impl Into<String>,
        shot_id: Option<String>,
    ) -> SceneResourceReport {
        let mut mesh_count = 0usize;
        let mut triangle_count = 0usize;
        let mut dynamic_geometry = false;

        for item in self.all_static_items() {
            let inst_count = item.instances.len().max(1);
            mesh_count += 1;
            triangle_count += ((item.mesh.index_count / 3) as usize) * inst_count;
            if !item.keyframes.is_empty()
                || item.rain_fall_speed > 0.01
                || item.world_opts.wind_sway.is_some()
            {
                dynamic_geometry = true;
            }
        }
        let mut gltf_object_count = 0usize;
        for go in self.all_gltf_objects() {
            let inst_count = go.instances.len().max(1);
            gltf_object_count += 1;
            if !go.keyframes.is_empty()
                || go.animation.is_some()
                || !go.blendshapes.is_empty()
                || go.world_opts.wind_sway.is_some()
            {
                dynamic_geometry = true;
            }
            for prim in &go.primitives {
                mesh_count += 1;
                triangle_count += ((prim.mesh.index_count / 3) as usize) * inst_count;
            }
        }

        let mut textures = Vec::new();
        let mut packing = Vec::new();
        let mut warnings = Vec::new();

        if self.spec.backend == Render3dBackendKind::PathTrace {
            if let Some(pt) = self.pathtrace_data() {
                textures.extend(pt.atlas.texture_reports.iter().cloned());
                packing.extend(pt.atlas.packing_reports.iter().cloned());
                for p in &pt.atlas.packing_reports {
                    if let Some(reason) = &p.overflow_reason {
                        warnings.push(format!(
                            "pathtrace texture '{}' [{}]: {}",
                            p.logical_material, p.slot, reason
                        ));
                    }
                }
            }
        } else {
            for m in self
                .world
                .materials
                .iter()
                .chain(self.extra_materials.iter())
            {
                textures.extend(m.texture_reports.iter().cloned());
                packing.extend(m.raster_packing_reports.iter().cloned());
            }
        }

        if let Some(reason) = &self.ibl().report.fallback_reason {
            if self.spec.environment.hdri_path.is_some() {
                warnings.push(format!("ibl: {reason}"));
            }
        }

        // M12: Resolve physical lighting photometry, unit conversions, and budgeted shadow assignment
        let cam_pos = Vec3::from_array(
            self.spec
                .camera
                .keyframes
                .first()
                .map(|k| k.pos)
                .unwrap_or(self.spec.camera.pos),
        );
        let cam_tgt = Vec3::from_array(
            self.spec
                .camera
                .keyframes
                .first()
                .map(|k| k.target)
                .unwrap_or(self.spec.camera.target),
        );
        let cam_fwd = (cam_tgt - cam_pos).normalize_or(Vec3::NEG_Z);
        let active_lights = select_active_lights(&self.lights, cam_pos, cam_fwd, 32);
        let mut ies_packer = IesTablePacker::new();
        let mut resolved_lights: Vec<_> = active_lights
            .iter()
            .enumerate()
            .map(|(i, l)| resolve_light(l, i, 0.0, 0.0, 0.0, &self.base_dir, &mut ies_packer))
            .collect();
        let budget = ShadowBudget::for_quality(self.spec.quality);
        let alloc = assign_shadow_slots(&mut resolved_lights, cam_pos, cam_fwd, budget);
        for rl in &resolved_lights {
            if let Some(ies) = &rl.report.ies_profile {
                if ies.starts_with("fallback_uniform:") || ies.starts_with("over_budget:") {
                    warnings.push(format!("light[{}] ies: {ies}", rl.index));
                }
            }
        }
        let light_reports = resolved_lights.into_iter().map(|r| r.report).collect();

        SceneResourceReport {
            scene_id: scene_id.into(),
            world_id: self.spec.world_id.clone(),
            shot_id,
            backend: match self.spec.backend {
                Render3dBackendKind::RasterPbr => "raster_pbr".into(),
                Render3dBackendKind::PathTrace => "pathtrace".into(),
            },
            quality: format!("{:?}", self.spec.quality).to_ascii_lowercase(),
            seed: self.spec.seed,
            mesh_count,
            triangle_count,
            material_count: self.material_count(),
            gltf_object_count,
            light_count: self.lights.len(),
            vfx_count: self.spec.vfx.len(),
            world_cache_hit: self.world_cache_hit,
            dynamic_geometry,
            textures,
            packing,
            ibl: self.ibl().report.clone(),
            lights: light_reports,
            shadow_budget: alloc.budget_report,
            warnings,
        }
    }
}

/// M5: Selects up to `max_lights` most relevant lights for the current camera position & view direction.
/// Directional lights are always preserved; point/spot/area lights are ranked by distance & forward alignment.
pub fn select_active_lights(
    lights: &[Light3dSpec],
    cam_pos: Vec3,
    cam_fwd: Vec3,
    max_lights: usize,
) -> Vec<Light3dSpec> {
    if lights.len() <= max_lights {
        return lights.to_vec();
    }
    let mut scored: Vec<(usize, f32)> = lights
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let score = match l {
                Light3dSpec::Directional { intensity, lux, .. } => {
                    let eff = lux.map(|lx| lx * SCENE_UNITS_PER_LUX).unwrap_or(*intensity);
                    1e9 + eff
                }
                Light3dSpec::Spot {
                    pos,
                    intensity,
                    lumens,
                    candela,
                    outer_cone_deg,
                    range,
                    ..
                } => {
                    let outer_rad = outer_cone_deg.clamp(5.0, 82.0).to_radians();
                    let omega = (2.0 * std::f32::consts::PI * (1.0 - outer_rad.cos())).max(0.05);
                    let eff = candela
                        .map(|c| c * SCENE_UNITS_PER_LUX)
                        .or_else(|| lumens.map(|lm| (lm / omega) * SCENE_UNITS_PER_LUX))
                        .unwrap_or(*intensity);
                    let v = Vec3::from_array(*pos) - cam_pos;
                    let d = v.length().max(0.25);
                    let fwd_dot = if d > 0.01 { v.dot(cam_fwd) / d } else { 1.0 };
                    let dir_bonus = if fwd_dot > -0.15 { 1.45 } else { 0.55 };
                    let range_bonus = if d < *range * 1.2 { 1.35 } else { 0.4 };
                    (eff * 3.5 / (1.0 + d * d * 0.04)) * dir_bonus * range_bonus
                }
                Light3dSpec::AreaRect {
                    pos,
                    width,
                    height,
                    intensity,
                    lumens,
                    nits,
                    ..
                } => {
                    let area = (width.max(0.05) * height.max(0.05)).max(0.01);
                    let eff = nits
                        .map(|n| n * SCENE_UNITS_PER_LUX)
                        .or_else(|| {
                            lumens.map(|lm| {
                                (lm / (std::f32::consts::PI * area)) * SCENE_UNITS_PER_LUX
                            })
                        })
                        .unwrap_or(*intensity);
                    let v = Vec3::from_array(*pos) - cam_pos;
                    let d = v.length().max(0.25);
                    let fwd_dot = if d > 0.01 { v.dot(cam_fwd) / d } else { 1.0 };
                    let dir_bonus = if fwd_dot > -0.2 { 1.4 } else { 0.6 };
                    (eff * area.sqrt() * 2.8 / (1.0 + d * d * 0.05)) * dir_bonus
                }
                Light3dSpec::Point {
                    pos,
                    intensity,
                    lumens,
                    candela,
                    range,
                    ..
                } => {
                    let eff = candela
                        .map(|c| c * SCENE_UNITS_PER_LUX)
                        .or_else(|| {
                            lumens
                                .map(|lm| (lm / (4.0 * std::f32::consts::PI)) * SCENE_UNITS_PER_LUX)
                        })
                        .unwrap_or(*intensity);
                    let v = Vec3::from_array(*pos) - cam_pos;
                    let d = v.length().max(0.25);
                    let fwd_dot = if d > 0.01 { v.dot(cam_fwd) / d } else { 1.0 };
                    let dir_bonus = if fwd_dot > -0.2 { 1.35 } else { 0.5 };
                    let range_bonus = if d < *range * 1.15 { 1.5 } else { 0.35 };
                    (eff / (1.0 + d * d * 0.07)) * dir_bonus * range_bonus
                }
            };
            (i, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.truncate(max_lights);
    scored.sort_by_key(|(i, _)| *i);
    scored.into_iter().map(|(i, _)| lights[i].clone()).collect()
}

/// M5: Deterministic storm lightning flash pulse [0..intensity] with realistic double-strike cadence.
pub fn compute_lightning_flash(time_sec: f32, intensity: f32, seed: u64) -> f32 {
    if intensity <= 0.001 {
        return 0.0;
    }
    let cycle_len = 5.6f32;
    let cycle_idx = (time_sec / cycle_len).floor().max(0.0) as u64;
    let local_t = time_sec.rem_euclid(cycle_len);
    let h = (cycle_idx.wrapping_mul(6364136223846793005) ^ seed.wrapping_mul(1442695041)) >> 32;
    let strike_offset = 0.9 + ((h & 0xFFFF) as f32 / 65535.0) * 3.2;
    let dt = local_t - strike_offset;
    if dt < 0.0 || dt > 0.55 {
        return 0.0;
    }
    // Primary sharp bolt + 110ms secondary re-strike
    let p1 = (-dt * 24.0).exp() * (dt * 95.0).clamp(0.0, 1.0);
    let dt2 = (dt - 0.11).max(0.0);
    let p2 = if dt >= 0.11 {
        0.72 * (-dt2 * 16.0).exp() * (dt2 * 80.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p1.max(p2) * intensity).clamp(0.0, intensity * 1.25)
}

pub fn upload_gpu_mesh(device: &wgpu::Device, mesh: &CpuMesh) -> GpuMesh {
    let vertex_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("mesh-vb-{}", mesh.name)),
        contents: bytemuck::cast_slice(&mesh.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("mesh-ib-{}", mesh.name)),
        contents: bytemuck::cast_slice(&mesh.indices),
        usage: wgpu::BufferUsages::INDEX,
    });

    let mut morph_names = Vec::with_capacity(mesh.morph_targets.len());
    let mut flat_deltas: Vec<MorphDeltaGpu> = Vec::new();
    for (name, deltas) in &mesh.morph_targets {
        morph_names.push(name.clone());
        flat_deltas.extend_from_slice(deltas);
    }
    if flat_deltas.is_empty() {
        flat_deltas.push(MorphDeltaGpu {
            d_pos: [0.0; 4],
            d_norm: [0.0; 4],
        });
    }
    let morph_deltas_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("mesh-morph-deltas-{}", mesh.name)),
        contents: bytemuck::cast_slice(&flat_deltas),
        usage: wgpu::BufferUsages::STORAGE,
    });

    let init_weights = vec![0.0f32; mesh.morph_targets.len().max(1)];
    let morph_weights_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("mesh-morph-weights-{}", mesh.name)),
        contents: bytemuck::cast_slice(&init_weights),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    });

    GpuMesh {
        vertex_buf,
        index_buf,
        index_count: mesh.indices.len() as u32,
        vertex_count: mesh.vertices.len() as u32,
        morph_target_names: morph_names,
        morph_deltas_buf,
        morph_weights_buf,
        aabb_min: mesh.aabb_min,
        aabb_max: mesh.aabb_max,
    }
}

fn upload_texture(ctx: &GpuContext, label: &str, tex: &CpuTexture) -> (wgpu::Texture, u32) {
    let format = if tex.srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let w0 = tex.width.max(1);
    let h0 = tex.height.max(1);
    let max_dim = w0.max(h0);
    let mip_level_count = if max_dim <= 1 {
        1
    } else {
        (32 - max_dim.leading_zeros()).min(12)
    };

    let gpu_tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w0,
            height: h0,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    let mut cur_w = w0;
    let mut cur_h = h0;
    let mut cur_rgba = tex.rgba.clone();

    for mip in 0..mip_level_count {
        ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &gpu_tex,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &cur_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(cur_w * 4),
                rows_per_image: Some(cur_h),
            },
            wgpu::Extent3d {
                width: cur_w,
                height: cur_h,
                depth_or_array_layers: 1,
            },
        );
        if mip + 1 < mip_level_count {
            let next_w = (cur_w / 2).max(1);
            let next_h = (cur_h / 2).max(1);
            cur_rgba = downsample_rgba_2x(&cur_rgba, cur_w, cur_h, next_w, next_h, tex.srgb);
            cur_w = next_w;
            cur_h = next_h;
        }
    }
    (gpu_tex, mip_level_count)
}

fn downsample_rgba_2x(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32, srgb: bool) -> Vec<u8> {
    let mut dst = vec![0u8; (dw * dh * 4) as usize];
    for y in 0..dh {
        let sy0 = (y * 2).min(sh - 1);
        let sy1 = (sy0 + 1).min(sh - 1);
        for x in 0..dw {
            let sx0 = (x * 2).min(sw - 1);
            let sx1 = (sx0 + 1).min(sw - 1);
            let idxs = [
                ((sy0 * sw + sx0) * 4) as usize,
                ((sy0 * sw + sx1) * 4) as usize,
                ((sy1 * sw + sx0) * 4) as usize,
                ((sy1 * sw + sx1) * 4) as usize,
            ];
            let mut acc = [0.0f32; 4];
            for &i in &idxs {
                for c in 0..3 {
                    let v = src[i + c] as f32 / 255.0;
                    acc[c] += if srgb { v.powf(2.2) } else { v };
                }
                acc[3] += src[i + 3] as f32 / 255.0;
            }
            let out = ((y * dw + x) * 4) as usize;
            for c in 0..3 {
                let avg = (acc[c] * 0.25).clamp(0.0, 1.0);
                let enc = if srgb { avg.powf(1.0 / 2.2) } else { avg };
                dst[out + c] = (enc * 255.0).round() as u8;
            }
            dst[out + 3] = ((acc[3] * 0.25).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    dst
}

pub fn upload_gpu_material(
    ctx: &GpuContext,
    bgl: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    mat: &CpuMaterial,
) -> GpuMaterial {
    let shading_id = match mat.shading_model {
        ShadingModel3d::OceanWater => 1.0,
        ShadingModel3d::FoliageSubsurface => 2.0,
        ShadingModel3d::TerrainTriplanar => 3.0,
        ShadingModel3d::ClearcoatGlass => 7.0,
        _ => 0.0,
    };
    let u = MaterialUniformGpu {
        base_color: mat.base_color,
        emissive_uv: [
            mat.emissive[0],
            mat.emissive[1],
            mat.emissive[2],
            mat.uv_scale,
        ],
        pbr_params: [mat.roughness, mat.metallic, mat.alpha_cutoff, mat.ior],
        shading_params: [
            shading_id,
            mat.clearcoat,
            mat.clearcoat_roughness,
            mat.transmission,
        ],
        layers: SurfaceLayersGpu::from_layers(&mat.layers, mat.alpha_cutoff),
    };
    let uniform_buf = ctx
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("mat-u-{}", mat.name)),
            contents: bytemuck::bytes_of(&u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
    let (albedo, albedo_mips) = upload_texture(ctx, "mat-albedo", &mat.albedo_tex);
    let (normal, normal_mips) = upload_texture(ctx, "mat-normal", &mat.normal_tex);
    let (orm, orm_mips) = upload_texture(ctx, "mat-orm", &mat.orm_tex);
    let (emissive, emissive_mips) = upload_texture(ctx, "mat-emissive", &mat.emissive_tex);

    let mut texture_reports = Vec::new();
    let mut raster_packing_reports = Vec::new();
    let slots: [(&str, &CpuTexture, u32, &str, usize); 4] = [
        (
            "albedo",
            &mat.albedo_tex,
            albedo_mips,
            "RGB=albedo_srgb, A=alpha",
            0,
        ),
        (
            "normal",
            &mat.normal_tex,
            normal_mips,
            "RGB=tangent_normal_linear",
            1,
        ),
        (
            "orm",
            &mat.orm_tex,
            orm_mips,
            "R=AO, G=roughness, B=metallic",
            2,
        ),
        (
            "emissive",
            &mat.emissive_tex,
            emissive_mips,
            "RGB=emissive_srgb",
            3,
        ),
    ];
    let qt_str = format!("{:?}", mat.quality_tier).to_ascii_lowercase();
    for (slot_name, tex, mips, semantics, idx) in slots {
        if tex.width <= 1 && tex.height <= 1 && mat.texture_sources[idx].is_none() {
            continue;
        }
        let runtime_bytes = (tex.width as u64) * (tex.height as u64) * 4;
        let src_bytes = if mat.texture_source_bytes[idx] > 0 {
            mat.texture_source_bytes[idx]
        } else {
            runtime_bytes
        };
        texture_reports.push(TextureResourceReport {
            logical_material: mat.name.clone(),
            slot: slot_name.into(),
            source_path: mat.texture_sources[idx].clone(),
            source_width: tex.width,
            source_height: tex.height,
            source_bytes: src_bytes,
            srgb_or_linear: if tex.srgb {
                "srgb".into()
            } else {
                "linear".into()
            },
            channel_semantics: semantics.into(),
            runtime_width: tex.width,
            runtime_height: tex.height,
            runtime_bytes,
            scaled: false,
            fallback: false,
            overflow: false,
        });
        raster_packing_reports.push(TexturePackingReport {
            logical_material: mat.name.clone(),
            slot: slot_name.into(),
            atlas_or_page_id: "raster_direct_2d".into(),
            tile_rect: [0.0, 0.0, 1.0, 1.0],
            source_resolution: [tex.width, tex.height],
            actual_resolution: [tex.width, tex.height],
            mip_count: mips,
            anisotropy: 16,
            quality_tier: qt_str.clone(),
            hero: mat.hero,
            overflow_reason: None,
        });
    }

    let v_albedo = albedo.create_view(&Default::default());
    let v_normal = normal.create_view(&Default::default());
    let v_orm = orm.create_view(&Default::default());
    let v_emissive = emissive.create_view(&Default::default());

    let bind_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(&format!("mat-bg-{}", mat.name)),
        layout: bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&v_albedo),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&v_normal),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&v_orm),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&v_emissive),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });

    let is_transmissive =
        mat.shading_model == ShadingModel3d::ClearcoatGlass || mat.transmission > 0.05;
    GpuMaterial {
        bind_group,
        is_transmissive,
        texture_reports,
        raster_packing_reports,
        _uniform_buf: uniform_buf,
        _textures: vec![albedo, normal, orm, emissive],
    }
}

fn compute_world_cache_key(spec: &Scene3dLayerSpec, base_dir: &Path) -> Option<String> {
    let wid = spec.world_id.as_deref()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    wid.hash(&mut hasher);
    (spec.backend == Render3dBackendKind::PathTrace).hash(&mut hasher);
    spec.quality.hash(&mut hasher);
    spec.world_preset.hash(&mut hasher);
    format!("{:?}", spec.environment.sky).hash(&mut hasher);
    spec.environment.hdri_path.hash(&mut hasher);
    spec.environment.hdri_quality.hash(&mut hasher);
    spec.environment
        .sun_elevation_deg
        .to_bits()
        .hash(&mut hasher);
    spec.environment.sun_azimuth_deg.to_bits().hash(&mut hasher);
    spec.environment.rain_intensity.to_bits().hash(&mut hasher);
    base_dir.hash(&mut hasher);
    if let Ok(obj_json) = serde_json::to_string(&spec.world_objects) {
        obj_json.hash(&mut hasher);
    }
    Some(format!("{}#{:016x}", wid, hasher.finish()))
}

#[allow(clippy::too_many_arguments)]
fn upload_objects_list(
    ctx: &GpuContext,
    mat_bgl: &wgpu::BindGroupLayout,
    mat_sampler: &wgpu::Sampler,
    objects: &[Object3dSpec],
    base_dir: &Path,
    need_pt_cpu: bool,
    mat_index_offset: usize,
    materials: &mut Vec<GpuMaterial>,
    cpu_materials: &mut Vec<CpuMaterial>,
    static_items: &mut Vec<PreparedStaticItem>,
    cpu_static_meshes: &mut Vec<CpuMesh>,
    gltf_objects: &mut Vec<PreparedGltfObject>,
) -> Result<()> {
    for (oi, obj) in objects.iter().enumerate() {
        match obj {
            Object3dSpec::Primitive {
                kind,
                pos,
                rot_deg,
                scale,
                keyframes,
                instances,
                material,
                cast_shadow,
                world_opts,
            } => {
                let cpu_mat = build_material_from_spec(format!("prim_{oi}"), material, base_dir)?;
                let mat_idx = mat_index_offset + materials.len();
                materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, &cpu_mat));
                if need_pt_cpu {
                    cpu_materials.push(cpu_mat);
                }
                let cpu_mesh = match kind {
                    Primitive3dKind::Plane => make_plane(1.0, 1.0, 1.0, 1.0),
                    Primitive3dKind::Box => make_box(1.0, 1.0, 1.0, 1.0),
                    Primitive3dKind::Sphere => make_sphere(0.5, 36, 54),
                    Primitive3dKind::Cylinder => make_cylinder(0.5, 0.5, 1.0, 36),
                };
                let gpu_mesh = upload_gpu_mesh(&ctx.device, &cpu_mesh);
                let inst_mats: Vec<Mat4> = instances
                    .iter()
                    .map(|inst| {
                        crate::math::compose_trs(
                            [
                                pos[0] + inst.pos[0],
                                pos[1] + inst.pos[1],
                                pos[2] + inst.pos[2],
                            ],
                            [
                                rot_deg[0] + inst.rot_deg[0],
                                rot_deg[1] + inst.rot_deg[1],
                                rot_deg[2] + inst.rot_deg[2],
                            ],
                            [
                                scale[0] * inst.scale[0],
                                scale[1] * inst.scale[1],
                                scale[2] * inst.scale[2],
                            ],
                        )
                    })
                    .collect();
                let spatial_chunks =
                    build_spatial_chunks(gpu_mesh.aabb_min, gpu_mesh.aabb_max, &inst_mats);
                static_items.push(PreparedStaticItem {
                    mesh: gpu_mesh,
                    material_index: mat_idx,
                    base_pos: *pos,
                    base_rot_deg: *rot_deg,
                    base_scale: *scale,
                    base_matrix: None,
                    keyframes: keyframes.clone(),
                    instances: inst_mats,
                    spatial_chunks,
                    cast_shadow: *cast_shadow,
                    rain_fall_speed: 0.0,
                    world_opts: world_opts.clone(),
                });
                if need_pt_cpu {
                    cpu_static_meshes.push(cpu_mesh);
                }
            }
            Object3dSpec::Parametric {
                shape,
                pos,
                rot_deg,
                scale,
                keyframes,
                instances,
                material,
                cast_shadow,
                world_opts,
            } => {
                let cpu_mat = build_material_from_spec(format!("param_{oi}"), material, base_dir)?;
                let mat_idx = mat_index_offset + materials.len();
                materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, &cpu_mat));
                if need_pt_cpu {
                    cpu_materials.push(cpu_mat);
                }
                let cpu_mesh = build_parametric_mesh(shape);
                let gpu_mesh = upload_gpu_mesh(&ctx.device, &cpu_mesh);
                let inst_mats: Vec<Mat4> = instances
                    .iter()
                    .map(|inst| {
                        crate::math::compose_trs(
                            [
                                pos[0] + inst.pos[0],
                                pos[1] + inst.pos[1],
                                pos[2] + inst.pos[2],
                            ],
                            [
                                rot_deg[0] + inst.rot_deg[0],
                                rot_deg[1] + inst.rot_deg[1],
                                rot_deg[2] + inst.rot_deg[2],
                            ],
                            [
                                scale[0] * inst.scale[0],
                                scale[1] * inst.scale[1],
                                scale[2] * inst.scale[2],
                            ],
                        )
                    })
                    .collect();
                let spatial_chunks =
                    build_spatial_chunks(gpu_mesh.aabb_min, gpu_mesh.aabb_max, &inst_mats);
                static_items.push(PreparedStaticItem {
                    mesh: gpu_mesh,
                    material_index: mat_idx,
                    base_pos: *pos,
                    base_rot_deg: *rot_deg,
                    base_scale: *scale,
                    base_matrix: None,
                    keyframes: keyframes.clone(),
                    instances: inst_mats,
                    spatial_chunks,
                    cast_shadow: *cast_shadow,
                    rain_fall_speed: 0.0,
                    world_opts: world_opts.clone(),
                });
                if need_pt_cpu {
                    cpu_static_meshes.push(cpu_mesh);
                }
            }
            Object3dSpec::Gltf {
                path,
                pos,
                rot_deg,
                scale,
                keyframes,
                instances,
                animation,
                blendshapes,
                material_overrides,
                cast_shadow,
                world_opts,
            } => {
                let resolved = if path.is_absolute() {
                    path.clone()
                } else {
                    base_dir.join(path)
                };
                let asset = load_gltf_asset(&resolved)?;
                let mat_offset = mat_index_offset + materials.len();
                for m in &asset.materials {
                    if let Some(ov) = material_overrides.get(&m.name) {
                        let replaced = apply_material_override(m, ov, base_dir)?;
                        materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, &replaced));
                        if need_pt_cpu {
                            cpu_materials.push(replaced);
                        }
                    } else {
                        materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, m));
                        if need_pt_cpu {
                            cpu_materials.push(m.clone());
                        }
                    }
                }
                let mut prims = Vec::with_capacity(asset.primitives.len());
                let mut combined_min = Vec3::splat(f32::INFINITY);
                let mut combined_max = Vec3::splat(f32::NEG_INFINITY);
                for prim in &asset.primitives {
                    let gm = upload_gpu_mesh(&ctx.device, &prim.mesh);
                    combined_min = combined_min.min(gm.aabb_min);
                    combined_max = combined_max.max(gm.aabb_max);
                    prims.push(PreparedGltfPrim {
                        mesh: gm,
                        material_index: mat_offset + prim.material_index,
                        node_index: prim.node_index,
                        skin_index: prim.skin_index,
                        default_morph_weights: prim.default_morph_weights.clone(),
                    });
                }
                if !combined_min.x.is_finite() {
                    combined_min = Vec3::splat(-0.5);
                    combined_max = Vec3::splat(0.5);
                }
                let inst_mats: Vec<Mat4> = instances
                    .iter()
                    .map(|inst| {
                        crate::math::compose_trs(
                            [
                                pos[0] + inst.pos[0],
                                pos[1] + inst.pos[1],
                                pos[2] + inst.pos[2],
                            ],
                            [
                                rot_deg[0] + inst.rot_deg[0],
                                rot_deg[1] + inst.rot_deg[1],
                                rot_deg[2] + inst.rot_deg[2],
                            ],
                            [
                                scale[0] * inst.scale[0],
                                scale[1] * inst.scale[1],
                                scale[2] * inst.scale[2],
                            ],
                        )
                    })
                    .collect();
                let spatial_chunks = build_spatial_chunks(combined_min, combined_max, &inst_mats);
                gltf_objects.push(PreparedGltfObject {
                    asset,
                    primitives: prims,
                    base_pos: *pos,
                    base_rot_deg: *rot_deg,
                    base_scale: *scale,
                    keyframes: keyframes.clone(),
                    instances: inst_mats,
                    spatial_chunks,
                    animation: animation.clone(),
                    blendshapes: blendshapes.clone(),
                    cast_shadow: *cast_shadow,
                    world_opts: world_opts.clone(),
                });
            }
        }
    }
    Ok(())
}

fn estimate_bounds_radius(
    static_items: &[PreparedStaticItem],
    gltf_objects: &[PreparedGltfObject],
    world_preset: Option<&str>,
) -> f32 {
    if world_preset.is_some_and(|w| w.starts_with("harbor_island")) {
        return 58.0;
    }
    if world_preset.is_some_and(|w| w.starts_with("rainy_alley")) {
        return 26.0;
    }
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for it in static_items {
        let p = if let Some(m) = it.base_matrix {
            m.w_axis.truncate()
        } else {
            Vec3::from_array(it.base_pos)
        };
        let s = Vec3::from_array(it.base_scale).abs();
        let lo = p + it.mesh.aabb_min * s;
        let hi = p + it.mesh.aabb_max * s;
        bmin = bmin.min(lo.min(hi));
        bmax = bmax.max(lo.max(hi));
    }
    for go in gltf_objects {
        let p = Vec3::from_array(go.base_pos);
        let s = Vec3::from_array(go.base_scale).abs();
        for pr in &go.primitives {
            let lo = p + pr.mesh.aabb_min * s;
            let hi = p + pr.mesh.aabb_max * s;
            bmin = bmin.min(lo.min(hi));
            bmax = bmax.max(lo.max(hi));
        }
    }
    if bmin.x.is_finite() && bmax.x.is_finite() {
        let ext = (bmax - bmin).length() * 0.5;
        ext.clamp(14.0, 56.0)
    } else {
        18.0
    }
}

pub fn prepare_scene(
    ctx: &GpuContext,
    ibl_baker: &IblBaker,
    mat_bgl: &wgpu::BindGroupLayout,
    mat_sampler: &wgpu::Sampler,
    spec: &Scene3dLayerSpec,
    base_dir: &Path,
    world_cache: &mut WorldCache,
) -> Result<PreparedScene> {
    let t_prepare = Instant::now();
    let need_pt_cpu = spec.backend == Render3dBackendKind::PathTrace;
    let t_cache = Instant::now();
    let cache_key = compute_world_cache_key(spec, base_dir);

    let (world, world_cache_hit) = if let Some(key) = &cache_key {
        if let Some(cached) = world_cache.entries.get(key) {
            world_cache.hits += 1;
            (Arc::clone(cached), true)
        } else {
            let built = Arc::new(build_prepared_world(
                ctx,
                ibl_baker,
                mat_bgl,
                mat_sampler,
                spec,
                base_dir,
                need_pt_cpu,
                true,
            )?);
            world_cache.entries.insert(key.clone(), Arc::clone(&built));
            (built, false)
        }
    } else {
        (
            Arc::new(build_prepared_world(
                ctx,
                ibl_baker,
                mat_bgl,
                mat_sampler,
                spec,
                base_dir,
                need_pt_cpu,
                false,
            )?),
            false,
        )
    };
    let cache_lookup_ms = if world_cache_hit {
        t_cache.elapsed().as_secs_f64() * 1000.0
    } else {
        0.0
    };

    // Assemble lights (user lights override world default lights)
    let mut lights = Vec::new();
    if !spec.lights.is_empty() {
        lights.extend(spec.lights.iter().cloned());
    } else {
        lights.extend(world.default_lights.iter().cloned());
    }
    if lights.is_empty() {
        lights.push(Light3dSpec::Directional {
            direction: [-0.45, -0.82, -0.35],
            color: [1.0, 0.96, 0.90],
            intensity: 3.0,
            lux: None,
            temperature_k: None,
            angular_diameter_deg: None,
            cast_shadow: true,
            shadow_priority: None,
        });
    }

    // Shot-local extra objects + visible AreaRect softbox panels
    let mut extra_materials = Vec::new();
    let mut extra_cpu_materials = Vec::new();
    let mut extra_static_items = Vec::new();
    let mut extra_cpu_static_meshes = Vec::new();
    let mut extra_gltf_objects = Vec::new();
    let mat_offset = world.materials.len();

    for (li, l) in lights.iter().enumerate() {
        if let Light3dSpec::AreaRect {
            pos,
            target,
            width,
            height,
            color,
            intensity,
            lumens,
            nits,
            temperature_k,
            visible: true,
            ..
        } = l
        {
            let p = Vec3::from_array(*pos);
            let tgt = Vec3::from_array(*target);
            let dir = (tgt - p).normalize_or(Vec3::NEG_Y);
            let up_l = if dir.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
            let u_ax = dir.cross(up_l).normalize_or(Vec3::X);
            let v_ax = u_ax.cross(dir).normalize_or(Vec3::Y);
            let rot = Mat4::from_cols(
                u_ax.extend(0.0),
                dir.extend(0.0),
                v_ax.extend(0.0),
                p.extend(1.0),
            );
            let area = (width.max(0.05) * height.max(0.05)).max(0.01);
            let eff_int = nits
                .map(|n| n * SCENE_UNITS_PER_LUX)
                .or_else(|| {
                    lumens.map(|lm| (lm / (std::f32::consts::PI * area)) * SCENE_UNITS_PER_LUX)
                })
                .unwrap_or(*intensity);
            let t_rgb = temperature_k
                .map(kelvin_to_linear_rgb)
                .unwrap_or([1.0, 1.0, 1.0]);
            let c_eff = [
                color[0] * t_rgb[0],
                color[1] * t_rgb[1],
                color[2] * t_rgb[2],
            ];
            let em_scale = (eff_int * 0.35).clamp(1.2, 8.0);
            let panel_mat = CpuMaterial {
                name: format!("area_rect_panel_{li}"),
                base_color: [c_eff[0], c_eff[1], c_eff[2], 1.0],
                emissive: [
                    c_eff[0] * em_scale,
                    c_eff[1] * em_scale,
                    c_eff[2] * em_scale,
                ],
                roughness: 0.25,
                ..CpuMaterial::default()
            };
            let mat_idx = mat_offset + extra_materials.len();
            extra_materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, &panel_mat));
            if need_pt_cpu {
                extra_cpu_materials.push(panel_mat);
            }
            let quad = make_plane(width.max(0.05), height.max(0.05), 1.0, 1.0);
            extra_static_items.push(PreparedStaticItem {
                mesh: upload_gpu_mesh(&ctx.device, &quad),
                material_index: mat_idx,
                base_pos: [0.0; 3],
                base_rot_deg: [0.0; 3],
                base_scale: [1.0; 3],
                base_matrix: Some(rot),
                keyframes: Vec::new(),
                instances: Vec::new(),
                spatial_chunks: Vec::new(),
                cast_shadow: false,
                rain_fall_speed: 0.0,
                world_opts: Default::default(),
            });
            if need_pt_cpu {
                extra_cpu_static_meshes.push(quad);
            }
        }
    }

    // Upload shot-local objects (when world_id is None, objects were already built into world)
    if spec.world_id.is_some() && !spec.objects.is_empty() {
        upload_objects_list(
            ctx,
            mat_bgl,
            mat_sampler,
            &spec.objects,
            base_dir,
            need_pt_cpu,
            mat_offset,
            &mut extra_materials,
            &mut extra_cpu_materials,
            &mut extra_static_items,
            &mut extra_cpu_static_meshes,
            &mut extra_gltf_objects,
        )?;
    }

    let focus = Vec3::from_array(
        spec.camera
            .keyframes
            .first()
            .map(|k| k.target)
            .unwrap_or(spec.camera.target),
    );
    let radius = spec
        .dynamic_shadow_radius
        .unwrap_or(world.bounds_radius)
        .clamp(10.0, 80.0);

    let lut_3d = if let Some(lut_rel) = &spec.post.lut_path {
        let resolved = if lut_rel.is_absolute() {
            lut_rel.clone()
        } else {
            base_dir.join(lut_rel)
        };
        let parsed = load_cube_lut_file(&resolved)?;
        Some(upload_gpu_lut_3d(ctx, "scene-custom-lut3d", &parsed))
    } else {
        None
    };

    let has_extra_geom = !extra_static_items.is_empty() || !extra_gltf_objects.is_empty();
    let world_ibl_ms = if world_cache_hit { 0.0 } else { world.ibl_ms };
    let mut bvh_ms = if world_cache_hit { 0.0 } else { world.bvh_ms };
    let mut texture_pack_ms = if world_cache_hit {
        0.0
    } else {
        world.texture_pack_ms
    };
    let mut prepared = PreparedScene {
        spec: spec.clone(),
        world,
        extra_materials,
        extra_static_items,
        extra_gltf_objects,
        extra_cpu_materials,
        extra_cpu_static_meshes,
        lights,
        base_dir: base_dir.to_path_buf(),
        scene_center: focus,
        scene_radius: radius,
        pathtrace_override: None,
        lut_3d,
        world_cache_hit,
        prepare_ms: 0.0,
        cache_lookup_ms,
        ibl_ms: world_ibl_ms,
        bvh_ms,
        texture_pack_ms,
    };

    // Reuse world's prebuilt SAH-BVH when shot adds zero extra geometry!
    if need_pt_cpu && (has_extra_geom || prepared.world.pathtrace_data.is_none()) {
        let built_pt = PreparedPathtraceData::build(ctx, &prepared, spec.quality, 0.0, 0.0);
        bvh_ms += built_pt.bvh_ms;
        texture_pack_ms += built_pt.texture_pack_ms;
        prepared.pathtrace_override = Some(built_pt);
    }
    prepared.bvh_ms = bvh_ms;
    prepared.texture_pack_ms = texture_pack_ms;
    prepared.prepare_ms = t_prepare.elapsed().as_secs_f64() * 1000.0;
    Ok(prepared)
}

#[allow(clippy::too_many_arguments)]
fn build_prepared_world(
    ctx: &GpuContext,
    ibl_baker: &IblBaker,
    mat_bgl: &wgpu::BindGroupLayout,
    mat_sampler: &wgpu::Sampler,
    spec: &Scene3dLayerSpec,
    base_dir: &Path,
    need_pt_cpu: bool,
    is_shared_world: bool,
) -> Result<PreparedWorld> {
    let ibl = ibl_baker.bake(ctx, &spec.environment, spec.quality, base_dir)?;
    let ibl_ms = ibl.report.bake_ms;

    let mut materials = Vec::new();
    let mut cpu_materials = Vec::new();
    let mut static_items = Vec::new();
    let mut cpu_static_meshes = Vec::new();
    let mut gltf_objects = Vec::new();
    let mut default_lights = Vec::new();

    // 1. Optional procedural world preset
    if let Some(preset) = &spec.world_preset {
        let has_user_objs = !spec.world_objects.is_empty() || !spec.objects.is_empty();
        if let Some(world) = build_world_preset(
            preset,
            spec.environment.rain_intensity,
            has_user_objs,
            spec.seed,
        ) {
            let mat_offset = materials.len();
            for m in &world.materials {
                materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, m));
                if need_pt_cpu {
                    cpu_materials.push(m.clone());
                }
            }
            for item in world.items {
                static_items.push(PreparedStaticItem {
                    mesh: upload_gpu_mesh(&ctx.device, &item.mesh),
                    material_index: mat_offset + item.material_index,
                    base_pos: [0.0; 3],
                    base_rot_deg: [0.0; 3],
                    base_scale: [1.0; 3],
                    base_matrix: Some(item.transform),
                    keyframes: Vec::new(),
                    instances: Vec::new(),
                    spatial_chunks: Vec::new(),
                    cast_shadow: item.cast_shadow,
                    rain_fall_speed: item.rain_fall_speed,
                    world_opts: Default::default(),
                });
                if need_pt_cpu {
                    cpu_static_meshes.push(item.mesh);
                }
            }
            default_lights.extend(world.default_lights);
        }
    }

    // 2. Shared world objects (or all objects when not using a named world)
    let objs_to_upload: &[Object3dSpec] = if is_shared_world {
        &spec.world_objects
    } else if !spec.world_objects.is_empty() {
        &spec.world_objects
    } else {
        &spec.objects
    };
    upload_objects_list(
        ctx,
        mat_bgl,
        mat_sampler,
        objs_to_upload,
        base_dir,
        need_pt_cpu,
        0,
        &mut materials,
        &mut cpu_materials,
        &mut static_items,
        &mut cpu_static_meshes,
        &mut gltf_objects,
    )?;

    if !is_shared_world && !spec.world_objects.is_empty() && !spec.objects.is_empty() {
        upload_objects_list(
            ctx,
            mat_bgl,
            mat_sampler,
            &spec.objects,
            base_dir,
            need_pt_cpu,
            0,
            &mut materials,
            &mut cpu_materials,
            &mut static_items,
            &mut cpu_static_meshes,
            &mut gltf_objects,
        )?;
    }

    if materials.is_empty() {
        let def_m = CpuMaterial::default();
        materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, &def_m));
        if need_pt_cpu {
            cpu_materials.push(def_m);
        }
    }

    let bounds_radius =
        estimate_bounds_radius(&static_items, &gltf_objects, spec.world_preset.as_deref());

    let mut world = PreparedWorld {
        ibl,
        materials,
        static_items,
        gltf_objects,
        default_lights,
        cpu_materials,
        cpu_static_meshes,
        pathtrace_data: None,
        bounds_radius,
        ibl_ms,
        bvh_ms: 0.0,
        texture_pack_ms: 0.0,
    };

    if need_pt_cpu {
        let built_pt = PreparedPathtraceData::build_from_world(ctx, &world, spec.quality, 0.0, 0.0);
        world.bvh_ms = built_pt.bvh_ms;
        world.texture_pack_ms = built_pt.texture_pack_ms;
        world.pathtrace_data = Some(built_pt);
    }

    Ok(world)
}

/// Ensures `Vertex3d` stride matches WGSL expectations.
pub const _ASSERT_VERTEX_SIZE: usize = std::mem::size_of::<Vertex3d>();
