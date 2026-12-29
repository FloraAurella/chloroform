//! Milestone 4 + Milestone 13 Primary Path Tracing Backend: `PathTraceBackend`
//! Implements `RenderBackend` using WGSL GPU Compute SAH-BVH Monte Carlo Path Tracing:
//! - Static/Dynamic split BVH (permanent static SAH BVH + O(N) bottom-up refit dynamic BVH)
//! - Local irradiance-weighted multi-light IS + 64x32 HDRI/sky 2D CDF IS + Veach MIS
//! - Two-pass variance-guided adaptive SPP with Metal-safe chunk batching
//! - SVGF-style temporal reprojection + disocclusion rejection + 3x3 variance clipping + variance-guided À-Trous
//! - Shared Dual-Kawase Bloom + AgX Tone Mapping via `PostProcessor`

pub mod atlas;
pub mod bvh;

use crate::backend::{FrameRenderRequest, RenderBackend};
use crate::context::GpuContext;
use crate::diagnostics::{
    current_peak_rss_mb, encode_linear_depth_px, encode_normal_px, encode_roughness_px,
    linear_to_srgb_u8, neutral_post_spec, AovKind, FrameDiagnosticOutput, FrameDiagnosticRequest,
};
use crate::lighting::{resolve_light, IesLutBufferGpu, IesTablePacker, ResolvedLightKind};
use crate::math::{evaluate_camera, evaluate_object_transform};
use crate::pathtrace::atlas::{pack_pt_material_atlas, PackedPtAtlas};
use crate::pathtrace::bvh::{
    append_mesh_triangles, append_mesh_triangles_with_wind, build_sah_bvh, DynamicBvhState,
    DynamicBvhUpdateKind, GpuBvhNode, GpuPtTri,
};
use crate::post::{PostProcessor, PostRenderInput, PostTargets};
use crate::scene::{
    compute_lightning_flash, select_active_lights, PreparedGltfObject, PreparedScene,
    PreparedStaticItem, PreparedWorld,
};
use crate::vfx::SceneVfxPipeline;
use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::Instant;
use vstruc_core::Quality3dPreset;
use wgpu::util::DeviceExt;

const MAX_LIGHTS: usize = 32;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PtUniformsGpu {
    cam_pos_focal: [f32; 4],
    cam_right_aperture: [f32; 4],
    cam_up_focus: [f32; 4],
    cam_fwd_fov: [f32; 4],
    res_spp: [u32; 4],
    trace_cfg: [u32; 4],
    env_params: [f32; 4],
    fog_color_time: [f32; 4],
    sky_fx_params: [f32; 4],
    weather_params: [f32; 4],
    prev_view_proj: [[f32; 4]; 4],
    m13_cfg: [f32; 4],
    m13_flags: [u32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GpuPtLight {
    pos_type: [f32; 4],
    dir_range: [f32; 4],
    color_int: [f32; 4],
    u_vec_p0: [f32; 4],
    v_vec_p1: [f32; 4],
    phys_params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PtLightBufferGpu {
    lights: [GpuPtLight; MAX_LIGHTS],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct DenoiseUniformsGpu {
    res_params: [f32; 4],
    cfg_params: [f32; 4],
    temporal_params: [f32; 4],
}

#[inline]
fn is_secondary_lod(opts: &vstruc_core::ObjectWorld3dSpec) -> bool {
    opts.min_distance_m.unwrap_or(0.0) > 0.01
}

#[inline]
fn is_static_item_dynamic(item: &PreparedStaticItem) -> bool {
    !item.keyframes.is_empty() || item.rain_fall_speed > 0.01 || item.world_opts.wind_sway.is_some()
}

#[inline]
fn is_gltf_dynamic(go: &PreparedGltfObject) -> bool {
    !go.keyframes.is_empty()
        || go.animation.is_some()
        || !go.blendshapes.is_empty()
        || go.world_opts.wind_sway.is_some()
}

/// GPU-resident permanent Static SAH BVH + Packed PBR Atlas built once for a `PreparedWorld` or `PreparedScene`.
/// Dynamic objects are tracked separately in `PathTraceBackend::dyn_bvh` via O(N) bottom-up refit!
pub struct PreparedPathtraceData {
    pub bvh_nodes_buf: wgpu::Buffer,
    pub tris_buf: wgpu::Buffer,
    pub mats_buf: wgpu::Buffer,
    pub atlas: PackedPtAtlas,
    pub tri_count: usize,
    pub has_dynamic_geometry: bool,
    pub bvh_ms: f64,
    pub texture_pack_ms: f64,
}

impl PreparedPathtraceData {
    pub fn build_from_world(
        ctx: &GpuContext,
        world: &PreparedWorld,
        quality: Quality3dPreset,
        _progress: f32,
        _time_sec: f32,
    ) -> Self {
        let t_pack = Instant::now();
        let atlas = pack_pt_material_atlas(ctx, &world.cpu_materials, quality);
        let texture_pack_ms = t_pack.elapsed().as_secs_f64() * 1000.0;
        let t_bvh = Instant::now();
        let (nodes, tris, has_dyn, total_tris) = flatten_static_world_bvh(
            &world.static_items,
            &world.cpu_static_meshes,
            &world.gltf_objects,
        );
        let bvh_ms = t_bvh.elapsed().as_secs_f64() * 1000.0;
        Self::upload(
            ctx,
            atlas,
            nodes,
            tris,
            total_tris,
            has_dyn,
            bvh_ms,
            texture_pack_ms,
        )
    }

    pub fn build(
        ctx: &GpuContext,
        scene: &PreparedScene,
        quality: Quality3dPreset,
        _progress: f32,
        _time_sec: f32,
    ) -> Self {
        let all_mats = scene.combined_cpu_materials();
        let t_pack = Instant::now();
        let atlas = pack_pt_material_atlas(ctx, &all_mats, quality);
        let texture_pack_ms = t_pack.elapsed().as_secs_f64() * 1000.0;
        let t_bvh = Instant::now();
        let (nodes, tris, has_dyn, total_tris) = flatten_static_scene_bvh(scene);
        let bvh_ms = t_bvh.elapsed().as_secs_f64() * 1000.0;
        Self::upload(
            ctx,
            atlas,
            nodes,
            tris,
            total_tris,
            has_dyn,
            bvh_ms,
            texture_pack_ms,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn upload(
        ctx: &GpuContext,
        atlas: PackedPtAtlas,
        nodes: Vec<GpuBvhNode>,
        tris: Vec<GpuPtTri>,
        total_tris: usize,
        has_dyn: bool,
        bvh_ms: f64,
        texture_pack_ms: f64,
    ) -> Self {
        let bvh_nodes_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pt-static-bvh-nodes"),
                contents: bytemuck::cast_slice(&nodes),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let tris_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pt-static-tris"),
                contents: bytemuck::cast_slice(&tris),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let mats_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pt-materials"),
                contents: bytemuck::cast_slice(&atlas.materials),
                usage: wgpu::BufferUsages::STORAGE,
            });
        Self {
            bvh_nodes_buf,
            tris_buf,
            mats_buf,
            atlas,
            tri_count: total_tris,
            has_dynamic_geometry: has_dyn,
            bvh_ms,
            texture_pack_ms,
        }
    }
}

fn flatten_static_world_bvh(
    static_items: &[PreparedStaticItem],
    cpu_static_meshes: &[crate::mesh::CpuMesh],
    gltf_objects: &[PreparedGltfObject],
) -> (Vec<GpuBvhNode>, Vec<GpuPtTri>, bool, usize) {
    let mut raw_tris = Vec::new();
    let mut has_dyn = false;
    let mut dyn_tri_est = 0usize;

    for (idx, item) in static_items.iter().enumerate() {
        if is_secondary_lod(&item.world_opts) {
            continue;
        }
        let Some(cpu_mesh) = cpu_static_meshes.get(idx) else {
            continue;
        };
        if is_static_item_dynamic(item) {
            has_dyn = true;
            dyn_tri_est += (cpu_mesh.indices.len() / 3) * item.instances.len().max(1);
            continue;
        }
        if item.instances.is_empty() {
            let model = if let Some(m) = item.base_matrix {
                m
            } else {
                evaluate_object_transform(
                    item.base_pos,
                    item.base_rot_deg,
                    item.base_scale,
                    &[],
                    0.0,
                )
            };
            append_mesh_triangles(
                &mut raw_tris,
                cpu_mesh,
                model,
                item.material_index as u32,
                0,
            );
        } else {
            for &m in &item.instances {
                append_mesh_triangles(&mut raw_tris, cpu_mesh, m, item.material_index as u32, 0);
            }
        }
    }

    for go in gltf_objects {
        if is_secondary_lod(&go.world_opts) {
            continue;
        }
        if is_gltf_dynamic(go) {
            has_dyn = true;
            let mult = go.instances.len().max(1);
            for prim in &go.asset.primitives {
                dyn_tri_est += (prim.mesh.indices.len() / 3) * mult;
            }
            continue;
        }
        let (node_worlds, _, _) = go.asset.evaluate_pose(None, 0.0, true);
        if go.instances.is_empty() {
            let root_model =
                evaluate_object_transform(go.base_pos, go.base_rot_deg, go.base_scale, &[], 0.0);
            for (pi, prim) in go.primitives.iter().enumerate() {
                if let Some(asset_prim) = go.asset.primitives.get(pi) {
                    let nw = node_worlds
                        .get(prim.node_index)
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    append_mesh_triangles(
                        &mut raw_tris,
                        &asset_prim.mesh,
                        root_model * nw,
                        prim.material_index as u32,
                        0,
                    );
                }
            }
        } else {
            for &root_model in &go.instances {
                for (pi, prim) in go.primitives.iter().enumerate() {
                    if let Some(asset_prim) = go.asset.primitives.get(pi) {
                        let nw = node_worlds
                            .get(prim.node_index)
                            .copied()
                            .unwrap_or(Mat4::IDENTITY);
                        append_mesh_triangles(
                            &mut raw_tris,
                            &asset_prim.mesh,
                            root_model * nw,
                            prim.material_index as u32,
                            0,
                        );
                    }
                }
            }
        }
    }

    let static_tris_count = raw_tris.len();
    let built = build_sah_bvh(raw_tris);
    (
        built.nodes,
        built.triangles,
        has_dyn,
        static_tris_count + dyn_tri_est,
    )
}

fn flatten_static_scene_bvh(
    scene: &PreparedScene,
) -> (Vec<GpuBvhNode>, Vec<GpuPtTri>, bool, usize) {
    let mut raw_tris = Vec::new();
    let mut has_dyn = false;
    let mut dyn_tri_est = 0usize;

    for (idx, item) in scene.all_static_items().enumerate() {
        if is_secondary_lod(&item.world_opts) {
            continue;
        }
        let Some(cpu_mesh) = scene.static_cpu_mesh(idx) else {
            continue;
        };
        if is_static_item_dynamic(item) {
            has_dyn = true;
            dyn_tri_est += (cpu_mesh.indices.len() / 3) * item.instances.len().max(1);
            continue;
        }
        if item.instances.is_empty() {
            let model = if let Some(m) = item.base_matrix {
                m
            } else {
                evaluate_object_transform(
                    item.base_pos,
                    item.base_rot_deg,
                    item.base_scale,
                    &[],
                    0.0,
                )
            };
            append_mesh_triangles(
                &mut raw_tris,
                cpu_mesh,
                model,
                item.material_index as u32,
                0,
            );
        } else {
            for &m in &item.instances {
                append_mesh_triangles(&mut raw_tris, cpu_mesh, m, item.material_index as u32, 0);
            }
        }
    }

    for go in scene.all_gltf_objects() {
        if is_secondary_lod(&go.world_opts) {
            continue;
        }
        if is_gltf_dynamic(go) {
            has_dyn = true;
            let mult = go.instances.len().max(1);
            for prim in &go.asset.primitives {
                dyn_tri_est += (prim.mesh.indices.len() / 3) * mult;
            }
            continue;
        }
        let (node_worlds, _, _) = go.asset.evaluate_pose(None, 0.0, true);
        if go.instances.is_empty() {
            let root_model =
                evaluate_object_transform(go.base_pos, go.base_rot_deg, go.base_scale, &[], 0.0);
            for (pi, prim) in go.primitives.iter().enumerate() {
                if let Some(asset_prim) = go.asset.primitives.get(pi) {
                    let nw = node_worlds
                        .get(prim.node_index)
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    append_mesh_triangles(
                        &mut raw_tris,
                        &asset_prim.mesh,
                        root_model * nw,
                        prim.material_index as u32,
                        0,
                    );
                }
            }
        } else {
            for &root_model in &go.instances {
                for (pi, prim) in go.primitives.iter().enumerate() {
                    if let Some(asset_prim) = go.asset.primitives.get(pi) {
                        let nw = node_worlds
                            .get(prim.node_index)
                            .copied()
                            .unwrap_or(Mat4::IDENTITY);
                        append_mesh_triangles(
                            &mut raw_tris,
                            &asset_prim.mesh,
                            root_model * nw,
                            prim.material_index as u32,
                            0,
                        );
                    }
                }
            }
        }
    }

    let static_tris_count = raw_tris.len();
    let built = build_sah_bvh(raw_tris);
    (
        built.nodes,
        built.triangles,
        has_dyn,
        static_tris_count + dyn_tri_est,
    )
}

/// Evaluates all dynamic (keyframed, falling, wind-swaying, skinned, or morphing) geometry in `scene` for the current frame.
/// Returns `(raw_triangles, current_object_models)` where index 0 is `Mat4::IDENTITY` (static) and `1..` are dynamic object IDs.
fn extract_dynamic_geometry(
    scene: &PreparedScene,
    progress: f32,
    time_sec: f32,
) -> (Vec<GpuPtTri>, Vec<Mat4>) {
    let mut raw_tris = Vec::new();
    let mut cur_models = vec![Mat4::IDENTITY]; // slot 0 = static world
    let wind_dir = scene.spec.environment.wind_direction;
    let wind_speed = scene.spec.environment.wind_speed.max(0.0);
    let wind_gust = scene.spec.environment.wind_gust.clamp(0.0, 1.5);

    for (idx, item) in scene.all_static_items().enumerate() {
        if is_secondary_lod(&item.world_opts) || !is_static_item_dynamic(item) {
            continue;
        }
        let Some(cpu_mesh) = scene.static_cpu_mesh(idx) else {
            continue;
        };
        let wind_sway = item.world_opts.wind_sway.as_ref();
        if item.instances.is_empty() {
            let mut model = if let Some(m) = item.base_matrix {
                m
            } else {
                evaluate_object_transform(
                    item.base_pos,
                    item.base_rot_deg,
                    item.base_scale,
                    &item.keyframes,
                    progress,
                )
            };
            if item.rain_fall_speed > 0.01 {
                let mut col = model.w_axis;
                col.y = (col.y - time_sec * item.rain_fall_speed).rem_euclid(9.0);
                model.w_axis = col;
            }
            let obj_id = (cur_models.len().min(65535)) as u32;
            cur_models.push(model);
            append_mesh_triangles_with_wind(
                &mut raw_tris,
                cpu_mesh,
                model,
                item.material_index as u32,
                obj_id,
                wind_sway,
                wind_dir,
                wind_speed,
                wind_gust,
                time_sec,
            );
        } else {
            for &model in &item.instances {
                let obj_id = (cur_models.len().min(65535)) as u32;
                cur_models.push(model);
                append_mesh_triangles_with_wind(
                    &mut raw_tris,
                    cpu_mesh,
                    model,
                    item.material_index as u32,
                    obj_id,
                    wind_sway,
                    wind_dir,
                    wind_speed,
                    wind_gust,
                    time_sec,
                );
            }
        }
    }

    for go in scene.all_gltf_objects() {
        if is_secondary_lod(&go.world_opts) || !is_gltf_dynamic(go) {
            continue;
        }
        let wind_sway = go.world_opts.wind_sway.as_ref();
        let (clip_name, anim_time, loop_anim) = if let Some(a) = &go.animation {
            (
                a.clip_name.as_deref(),
                a.start_sec + time_sec * a.speed,
                a.loop_anim,
            )
        } else {
            (None, time_sec, true)
        };
        let (node_worlds, _, _) = go.asset.evaluate_pose(clip_name, anim_time, loop_anim);
        let root_models: Vec<Mat4> = if go.instances.is_empty() {
            vec![evaluate_object_transform(
                go.base_pos,
                go.base_rot_deg,
                go.base_scale,
                &go.keyframes,
                progress,
            )]
        } else {
            go.instances.clone()
        };
        for root_model in root_models {
            for (pi, prim) in go.primitives.iter().enumerate() {
                if let Some(asset_prim) = go.asset.primitives.get(pi) {
                    let nw = node_worlds
                        .get(prim.node_index)
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    let model = root_model * nw;
                    let obj_id = (cur_models.len().min(65535)) as u32;
                    cur_models.push(model);
                    append_mesh_triangles_with_wind(
                        &mut raw_tris,
                        &asset_prim.mesh,
                        model,
                        prim.material_index as u32,
                        obj_id,
                        wind_sway,
                        wind_dir,
                        wind_speed,
                        wind_gust,
                        time_sec,
                    );
                }
            }
        }
    }

    (raw_tris, cur_models)
}

/// Reusable GPU storage buffers + CPU `DynamicBvhState` for zero-reallocation frame-to-frame dynamic BVH refit.
struct DynamicGpuBvh {
    scene_key: u64,
    state: DynamicBvhState,
    nodes_buf: wgpu::Buffer,
    nodes_cap: usize,
    tris_buf: wgpu::Buffer,
    tris_cap: usize,
    reproj_buf: wgpu::Buffer,
    reproj_cap: usize,
    prev_models: Vec<Mat4>,
}

impl DynamicGpuBvh {
    fn new(device: &wgpu::Device) -> Self {
        let init_node = [GpuBvhNode::zeroed()];
        let init_tri = [GpuPtTri::zeroed()];
        let init_mat = [Mat4::IDENTITY.to_cols_array_2d()];
        let nodes_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("pt-dyn-bvh-nodes"),
            contents: bytemuck::cast_slice(&init_node),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let tris_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("pt-dyn-tris"),
            contents: bytemuck::cast_slice(&init_tri),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let reproj_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("pt-dyn-reproj-mats"),
            contents: bytemuck::cast_slice(&init_mat),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        Self {
            scene_key: 0,
            state: DynamicBvhState::default(),
            nodes_buf,
            nodes_cap: 1,
            tris_buf,
            tris_cap: 1,
            reproj_buf,
            reproj_cap: 1,
            prev_models: vec![Mat4::IDENTITY],
        }
    }

    fn reset_history(&mut self) {
        self.prev_models.clear();
        self.prev_models.push(Mat4::IDENTITY);
    }

    fn upload_reproj_mats(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cur_models: &[Mat4],
        history_valid: bool,
    ) -> u32 {
        let count = cur_models.len().max(1);
        let mut mats = Vec::with_capacity(count);
        for (i, cur_m) in cur_models.iter().enumerate() {
            if i == 0 || !history_valid {
                mats.push(Mat4::IDENTITY.to_cols_array_2d());
            } else if let Some(&prev_m) = self.prev_models.get(i) {
                let reproj = prev_m * cur_m.inverse();
                mats.push(reproj.to_cols_array_2d());
            } else {
                mats.push(Mat4::IDENTITY.to_cols_array_2d());
            }
        }
        if mats.is_empty() {
            mats.push(Mat4::IDENTITY.to_cols_array_2d());
        }
        if mats.len() > self.reproj_cap {
            let new_cap = mats.len().next_power_of_two().max(16);
            self.reproj_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pt-dyn-reproj-mats"),
                size: (new_cap * std::mem::size_of::<[[f32; 4]; 4]>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.reproj_cap = new_cap;
        }
        queue.write_buffer(&self.reproj_buf, 0, bytemuck::cast_slice(&mats));
        mats.len() as u32
    }

    fn update_for_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene_key: u64,
        scene: &PreparedScene,
        progress: f32,
        time_sec: f32,
        history_valid: bool,
    ) -> (DynamicBvhUpdateKind, u32, u32, Vec<Mat4>) {
        if self.scene_key != scene_key {
            self.scene_key = scene_key;
            self.state = DynamicBvhState::default();
            self.reset_history();
        }
        let (raw_tris, cur_models) = extract_dynamic_geometry(scene, progress, time_sec);
        let kind = self.state.update(raw_tris);
        let active_tris = self.state.active_tri_count();
        let reproj_count = self.upload_reproj_mats(device, queue, &cur_models, history_valid);

        if active_tris > 0 {
            let nodes = &self.state.nodes;
            if nodes.len() > self.nodes_cap {
                let new_cap = nodes.len().next_power_of_two().max(64);
                self.nodes_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("pt-dyn-bvh-nodes"),
                    size: (new_cap * std::mem::size_of::<GpuBvhNode>()) as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.nodes_cap = new_cap;
            }
            queue.write_buffer(&self.nodes_buf, 0, bytemuck::cast_slice(nodes));

            let tris = &self.state.triangles;
            if tris.len() > self.tris_cap {
                let new_cap = tris.len().next_power_of_two().max(64);
                self.tris_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("pt-dyn-tris"),
                    size: (new_cap * std::mem::size_of::<GpuPtTri>()) as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.tris_cap = new_cap;
            }
            queue.write_buffer(&self.tris_buf, 0, bytemuck::cast_slice(tris));
        }

        (kind, active_tris, reproj_count, cur_models)
    }
}

struct TemporalHistoryState {
    scene_key: u64,
    width: u32,
    height: u32,
    prev_view_proj: Mat4,
    prev_cam_pos: Vec3,
    prev_cam_fwd: Vec3,
    prev_time_sec: f32,
    slot: usize,
    frame_index: u32,
    valid: bool,
}

impl Default for TemporalHistoryState {
    fn default() -> Self {
        Self {
            scene_key: 0,
            width: 0,
            height: 0,
            prev_view_proj: Mat4::IDENTITY,
            prev_cam_pos: Vec3::ZERO,
            prev_cam_fwd: Vec3::NEG_Z,
            prev_time_sec: -1e6,
            slot: 0,
            frame_index: 0,
            valid: false,
        }
    }
}

fn compute_scene_key(scene: &PreparedScene) -> u64 {
    let mut h = DefaultHasher::new();
    (Arc::as_ptr(&scene.world) as usize).hash(&mut h);
    scene
        .pathtrace_data()
        .map(|p| p.tri_count)
        .unwrap_or(0)
        .hash(&mut h);
    scene.spec.seed.hash(&mut h);
    scene.spec.world_id.hash(&mut h);
    scene.spec.world_preset.hash(&mut h);
    scene.spec.objects.len().hash(&mut h);
    scene.lights.len().hash(&mut h);
    std::mem::discriminant(&scene.spec.environment.sky).hash(&mut h);
    scene.spec.pathtrace.denoise.hash(&mut h);
    scene.spec.pathtrace.temporal_denoise.hash(&mut h);
    h.finish()
}

struct PtTargets {
    width: u32,
    height: u32,
    accum_buf: wgpu::Buffer,
    albedo_aov_buf: wgpu::Buffer,
    nrm_depth_aov_buf: wgpu::Buffer,
    motion_obj_aov_buf: wgpu::Buffer,
    moments_buf: wgpu::Buffer,
    hist_illum_tex: [wgpu::Texture; 2],
    hist_illum_view: [wgpu::TextureView; 2],
    _hist_moments_tex: [wgpu::Texture; 2],
    hist_moments_view: [wgpu::TextureView; 2],
    _hist_nrm_depth_tex: [wgpu::Texture; 2],
    hist_nrm_depth_view: [wgpu::TextureView; 2],
    _ping_tex: wgpu::Texture,
    ping_view: wgpu::TextureView,
    _pong_tex: wgpu::Texture,
    pong_view: wgpu::TextureView,
    _final_hdr_tex: wgpu::Texture,
    final_hdr_view: wgpu::TextureView,
    _linear_depth_tex: wgpu::Texture,
    linear_depth_view: wgpu::TextureView,
    post_targets: PostTargets,
}

impl PtTargets {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let px_bytes = (width as u64) * (height as u64) * 16;
        let make_sb = |label: &str| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: px_bytes.max(64),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let make_rt = |label: &str, copy_src: bool| {
            let mut usage =
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            if copy_src {
                usage |= wgpu::TextureUsages::COPY_SRC;
            }
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (t, v)
        };
        let (hi0, hiv0) = make_rt("pt-hist-illum-0", true);
        let (hi1, hiv1) = make_rt("pt-hist-illum-1", true);
        let (hm0, hmv0) = make_rt("pt-hist-moments-0", false);
        let (hm1, hmv1) = make_rt("pt-hist-moments-1", false);
        let (hn0, hnv0) = make_rt("pt-hist-nrm-depth-0", false);
        let (hn1, hnv1) = make_rt("pt-hist-nrm-depth-1", false);
        let (ping_tex, ping_view) = make_rt("pt-denoise-ping", false);
        let (pong_tex, pong_view) = make_rt("pt-denoise-pong", false);
        let (final_hdr_tex, final_hdr_view) = make_rt("pt-final-hdr", false);
        let linear_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pt-linear-depth-r32f"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let linear_depth_view = linear_depth_tex.create_view(&Default::default());
        Self {
            width,
            height,
            accum_buf: make_sb("pt-accum-buf"),
            albedo_aov_buf: make_sb("pt-albedo-aov"),
            nrm_depth_aov_buf: make_sb("pt-nrm-depth-aov"),
            motion_obj_aov_buf: make_sb("pt-motion-obj-aov"),
            moments_buf: make_sb("pt-moments-buf"),
            hist_illum_tex: [hi0, hi1],
            hist_illum_view: [hiv0, hiv1],
            _hist_moments_tex: [hm0, hm1],
            hist_moments_view: [hmv0, hmv1],
            _hist_nrm_depth_tex: [hn0, hn1],
            hist_nrm_depth_view: [hnv0, hnv1],
            _ping_tex: ping_tex,
            ping_view,
            _pong_tex: pong_tex,
            pong_view,
            _final_hdr_tex: final_hdr_tex,
            final_hdr_view,
            _linear_depth_tex: linear_depth_tex,
            linear_depth_view,
            post_targets: PostTargets::new(device, width, height),
        }
    }
}

pub struct PathTraceBackend {
    ctx: Arc<GpuContext>,
    pt_bgl: wgpu::BindGroupLayout,
    pt_pipe: wgpu::ComputePipeline,
    denoise_bgl: wgpu::BindGroupLayout,
    reproj_pipe: wgpu::RenderPipeline,
    var_pipe: wgpu::RenderPipeline,
    atrous_pipe: wgpu::RenderPipeline,
    remod_pipe: wgpu::RenderPipeline,
    raw_pipe: wgpu::RenderPipeline,
    pt_ubuf: wgpu::Buffer,
    lights_ubuf: wgpu::Buffer,
    ies_lut_ubuf: wgpu::Buffer,
    denoise_ubuf: wgpu::Buffer,
    atlas_sampler: wgpu::Sampler,
    dummy_rgba16_view: wgpu::TextureView,
    _dummy_tex: wgpu::Texture,
    dyn_bvh: DynamicGpuBvh,
    temporal: TemporalHistoryState,
    vfx: SceneVfxPipeline,
    post: PostProcessor,
    targets: Option<PtTargets>,
}

impl PathTraceBackend {
    pub fn new(ctx: Arc<GpuContext>) -> Self {
        let device = &ctx.device;
        let pt_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-m13-pathtrace-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/pathtrace.wgsl").into()),
        });
        let dn_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-m13-denoise-shader"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../shaders/pathtrace_denoise.wgsl").into(),
            ),
        });

        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("pt-atlas-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let pt_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pt-compute-bgl"),
            entries: &[
                cs_u(0),
                cs_u(1),
                cs_sb(2, true),
                cs_sb(3, true),
                cs_sb(4, true),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                cs_tex2d_array(7),
                cs_tex2d_array(8),
                cs_tex2d_array(9),
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                cs_sb(11, false),
                cs_sb(12, false),
                cs_sb(13, false),
                cs_u(14),
                cs_sb(15, true),  // M13: dyn_bvh_nodes
                cs_sb(16, true),  // M13: dyn_tris
                cs_sb(17, true),  // M13: env_cdf
                cs_sb(18, true),  // M13: dyn_reproj_mats
                cs_sb(19, false), // M13: motion_obj_aov
                cs_sb(20, false), // M13: moments_buf
            ],
        });
        let pt_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pt-compute-layout"),
            bind_group_layouts: &[&pt_bgl],
            push_constant_ranges: &[],
        });
        let pt_pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("pt-compute-pipe"),
            layout: Some(&pt_layout),
            module: &pt_sh,
            entry_point: Some("cs_pathtrace"),
            compilation_options: Default::default(),
            cache: None,
        });

        let denoise_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pt-denoise-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                fs_sb_ro(1),
                fs_sb_ro(2),
                fs_sb_ro(3),
                fs_tex2d(4),
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                fs_sb_ro(6),  // M13: motion_obj_buf
                fs_sb_ro(7),  // M13: moments_buf
                fs_tex2d(8),  // M13: prev_illum_tex
                fs_tex2d(9),  // M13: prev_moments_tex
                fs_tex2d(10), // M13: prev_nrm_depth_tex
            ],
        });
        let dn_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pt-denoise-layout"),
            bind_group_layouts: &[&denoise_bgl],
            push_constant_ranges: &[],
        });

        let rgba16_target = Some(wgpu::ColorTargetState {
            format: wgpu::TextureFormat::Rgba16Float,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        });

        let make_dn_single = |label: &str, entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&dn_layout),
                vertex: wgpu::VertexState {
                    module: &dn_sh,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &dn_sh,
                    entry_point: Some(entry),
                    targets: &[rgba16_target.clone()],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let make_dn_remod = |label: &str, entry: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&dn_layout),
                vertex: wgpu::VertexState {
                    module: &dn_sh,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &dn_sh,
                    entry_point: Some(entry),
                    targets: &[
                        rgba16_target.clone(),
                        Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::R32Float,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                    ],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let reproj_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pt-temporal-reproj"),
            layout: Some(&dn_layout),
            vertex: wgpu::VertexState {
                module: &dn_sh,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &dn_sh,
                entry_point: Some("fs_temporal_reproject"),
                targets: &[
                    rgba16_target.clone(),
                    rgba16_target.clone(),
                    rgba16_target.clone(),
                ],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let var_pipe = make_dn_single("pt-variance-est", "fs_variance_estimate");
        let atrous_pipe = make_dn_single("pt-atrous", "fs_atrous");
        let remod_pipe = make_dn_remod("pt-remod", "fs_remodulate");
        let raw_pipe = make_dn_remod("pt-raw-resolve", "fs_raw_resolve");

        let pt_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pt-ubuf"),
            size: std::mem::size_of::<PtUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lights_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pt-lights-ubuf"),
            size: std::mem::size_of::<PtLightBufferGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ies_lut_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pt-ies-lut-ubuf"),
            size: std::mem::size_of::<IesLutBufferGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let denoise_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pt-denoise-ubuf"),
            size: std::mem::size_of::<DenoiseUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pt-dummy-rgba16"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_rgba16_view = dummy_tex.create_view(&Default::default());

        let dyn_bvh = DynamicGpuBvh::new(device);
        let vfx = SceneVfxPipeline::new(&ctx);
        let post = PostProcessor::new(&ctx);
        Self {
            ctx,
            pt_bgl,
            pt_pipe,
            denoise_bgl,
            reproj_pipe,
            var_pipe,
            atrous_pipe,
            remod_pipe,
            raw_pipe,
            pt_ubuf,
            lights_ubuf,
            ies_lut_ubuf,
            denoise_ubuf,
            atlas_sampler,
            dummy_rgba16_view,
            _dummy_tex: dummy_tex,
            dyn_bvh,
            temporal: TemporalHistoryState::default(),
            vfx,
            post,
            targets: None,
        }
    }

    /// M13: Explicitly clears SVGF temporal accumulation & dynamic reprojection history (e.g. on shot cut).
    pub fn reset_history(&mut self) {
        self.temporal.valid = false;
        self.temporal.frame_index = 0;
        self.dyn_bvh.reset_history();
    }

    fn ensure_targets(&mut self, width: u32, height: u32) {
        let rebuild = match &self.targets {
            Some(t) => t.width != width || t.height != height,
            None => true,
        };
        if rebuild {
            self.targets = Some(PtTargets::new(&self.ctx.device, width, height));
            self.temporal.valid = false;
            self.temporal.frame_index = 0;
        }
    }
}

impl PathTraceBackend {
    fn render_internal(
        &mut self,
        scene: &PreparedScene,
        req: FrameRenderRequest,
        diag: Option<&FrameDiagnosticRequest>,
    ) -> Result<FrameDiagnosticOutput> {
        let t_total = Instant::now();
        let quality = req.quality_override.unwrap_or(scene.spec.quality);
        self.ensure_targets(req.width, req.height);
        let device = &self.ctx.device;
        let queue = &self.ctx.queue;

        let mut timing = scene.prepare_timing();
        let scene_key = compute_scene_key(scene);

        // 1. Obtain permanent static BVH + Atlas (never repacks textures or rebuilds static BVH per animation frame!)
        let fallback_pt;
        let pt_data = if let Some(cached) = scene.pathtrace_data() {
            cached
        } else {
            fallback_pt =
                PreparedPathtraceData::build(&self.ctx, scene, quality, req.progress, req.time_sec);
            timing.bvh_ms += fallback_pt.bvh_ms;
            timing.texture_pack_ms += fallback_pt.texture_pack_ms;
            &fallback_pt
        };

        // 2. Evaluate physical camera & determine temporal validity / automatic history reset
        let aspect = req.width as f32 / req.height.max(1) as f32;
        let cam = evaluate_camera(
            &scene.spec.camera,
            req.progress,
            req.time_sec,
            aspect,
            scene.spec.seed,
        );
        let fwd = (cam.target - cam.pos).normalize_or(Vec3::NEG_Z);
        let right = fwd.cross(cam.up).normalize_or(Vec3::X);
        let up = right.cross(fwd).normalize();
        let tan_half_fov_y = (cam.fov_y_rad * 0.5).tan();
        let aperture_radius_m = if cam.aperture_fstop > 0.1 {
            (cam.focal_length_mm / cam.aperture_fstop) * 0.0005
        } else {
            0.0
        };
        let cur_view_proj = Mat4::perspective_rh(cam.fov_y_rad, aspect, 0.05, 2000.0)
            * Mat4::look_to_rh(cam.pos, fwd, up);

        let enable_denoise = scene.spec.pathtrace.denoise;
        let temporal_enabled = enable_denoise && scene.spec.pathtrace.temporal_denoise;
        let dt = req.time_sec - self.temporal.prev_time_sec;
        let cam_move_dist = (cam.pos - self.temporal.prev_cam_pos).length();
        let cam_angle_dot = fwd.dot(self.temporal.prev_cam_fwd);

        let history_valid = temporal_enabled
            && self.temporal.valid
            && self.temporal.scene_key == scene_key
            && self.temporal.width == req.width
            && self.temporal.height == req.height
            && dt > 1e-5
            && dt <= 0.15
            && cam_move_dist <= 2.5
            && cam_angle_dot >= 0.7;

        let history_reset = !history_valid;
        if history_reset {
            self.dyn_bvh.reset_history();
        }
        let prev_view_proj = if history_valid {
            self.temporal.prev_view_proj
        } else {
            cur_view_proj
        };
        let frame_index = if history_reset {
            0
        } else {
            self.temporal.frame_index.wrapping_add(1)
        };

        // 3. M13: Update Dynamic BVH via O(N) bottom-up refit (or rebuild only on topology/bloat change)
        let t_dyn = Instant::now();
        let (dyn_tri_count, dyn_reproj_count, next_dyn_models) = if pt_data.has_dynamic_geometry {
            let (kind, active_tris, reproj_count, cur_models) = self.dyn_bvh.update_for_frame(
                device,
                queue,
                scene_key,
                scene,
                req.progress,
                req.time_sec,
                history_valid,
            );
            match kind {
                DynamicBvhUpdateKind::Refit => timing.bvh_refit_count += 1,
                DynamicBvhUpdateKind::Rebuild => timing.bvh_rebuild_count += 1,
                DynamicBvhUpdateKind::Empty => {}
            }
            (active_tris, reproj_count, Some(cur_models))
        } else {
            (0u32, 1u32, None)
        };
        timing.bvh_refit_ms = t_dyn.elapsed().as_secs_f64() * 1000.0;

        // 4. Upload up to 32 proximity-culled scene lights using shared M12 physical photometry + IES LUT
        let mut gpu_lights = [GpuPtLight::zeroed(); MAX_LIGHTS];
        let active_lights = select_active_lights(&scene.lights, cam.pos, fwd, MAX_LIGHTS);
        let light_count = active_lights.len().min(MAX_LIGHTS);
        let lightning_flash = compute_lightning_flash(
            req.time_sec,
            scene.spec.environment.lightning_intensity,
            scene.spec.environment.lightning_seed,
        );
        let mut ies_packer = IesTablePacker::new();
        for (li, l) in active_lights.iter().take(MAX_LIGHTS).enumerate() {
            let rl = resolve_light(
                l,
                li,
                req.progress,
                req.time_sec,
                lightning_flash,
                &scene.base_dir,
                &mut ies_packer,
            );
            let kind_f = match rl.kind {
                ResolvedLightKind::Directional => 0.0,
                ResolvedLightKind::Point => 1.0,
                ResolvedLightKind::Spot => 2.0,
                ResolvedLightKind::AreaRect => 3.0,
            };
            let (u_vec_p0, v_vec_p1, phys_params) = match rl.kind {
                ResolvedLightKind::Directional => {
                    ([0.0; 4], [0.0; 4], [rl.angular_radius_rad, 0.0, -1.0, 0.0])
                }
                ResolvedLightKind::Point => (
                    [0.0; 4],
                    [0.0; 4],
                    [
                        rl.radius_m,
                        if rl.use_physical_falloff { 1.0 } else { 0.0 },
                        rl.ies_slot as f32,
                        0.0,
                    ],
                ),
                ResolvedLightKind::Spot => (
                    [rl.cos_inner, rl.cos_outer, 0.0, 0.0],
                    [0.0; 4],
                    [
                        rl.radius_m,
                        if rl.use_physical_falloff { 1.0 } else { 0.0 },
                        rl.ies_slot as f32,
                        0.0,
                    ],
                ),
                ResolvedLightKind::AreaRect => (
                    [
                        rl.u_axis_half.x,
                        rl.u_axis_half.y,
                        rl.u_axis_half.z,
                        rl.width,
                    ],
                    [
                        rl.v_axis_half.x,
                        rl.v_axis_half.y,
                        rl.v_axis_half.z,
                        rl.height,
                    ],
                    [rl.radius_m, 1.0, -1.0, 0.0],
                ),
            };
            gpu_lights[li] = GpuPtLight {
                pos_type: [rl.pos.x, rl.pos.y, rl.pos.z, kind_f],
                dir_range: [rl.dir.x, rl.dir.y, rl.dir.z, rl.range],
                color_int: [
                    rl.linear_color[0],
                    rl.linear_color[1],
                    rl.linear_color[2],
                    rl.scene_intensity,
                ],
                u_vec_p0,
                v_vec_p1,
                phys_params,
            };
        }
        let ies_gpu = ies_packer.build_gpu_buffer();
        queue.write_buffer(
            &self.lights_ubuf,
            0,
            bytemuck::bytes_of(&PtLightBufferGpu { lights: gpu_lights }),
        );
        queue.write_buffer(&self.ies_lut_ubuf, 0, bytemuck::bytes_of(&ies_gpu));

        // 5. Determine SPP, adaptive sampling config & Metal-safe chunk batching
        let default_spp = match quality {
            Quality3dPreset::Preview => 8u32,
            Quality3dPreset::Standard => 24u32,
            Quality3dPreset::Cinema => 64u32,
            Quality3dPreset::Reference => 96u32,
        };
        let total_spp = match req.quality_override {
            Some(Quality3dPreset::Preview) => {
                scene.spec.pathtrace.spp.unwrap_or(default_spp).min(12)
            }
            _ => scene
                .spec
                .pathtrace
                .spp
                .unwrap_or(default_spp)
                .clamp(1, 256),
        };
        let max_bounces = scene.spec.pathtrace.max_bounces.clamp(2, 12);
        let firefly_clamp = scene.spec.pathtrace.firefly_clamp.max(2.0);
        let time_ms_key = (req.time_sec * 1000.0).round() as i64 as u32;
        let frame_seed = ((scene.spec.seed as u32) ^ time_ms_key.wrapping_mul(374761393)) | 1;

        let enable_adaptive = scene.spec.pathtrace.adaptive_sampling && total_spp > 8;
        let adaptive_thresh = scene
            .spec
            .pathtrace
            .adaptive_noise_threshold
            .clamp(0.005, 0.25);
        let min_adaptive_spp = if total_spp >= 24 { 8u32 } else { 4u32 };
        let enable_env_mis = scene.spec.environment.ibl_intensity >= 0.15;

        let targets = self.targets.as_ref().expect("pt targets");
        let pt_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pt-compute-bg"),
            layout: &self.pt_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.pt_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.lights_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: pt_data.bvh_nodes_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: pt_data.tris_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: pt_data.mats_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&scene.ibl().env_cube_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::Sampler(&scene.ibl().sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&pt_data.atlas.albedo_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&pt_data.atlas.normal_view),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::TextureView(&pt_data.atlas.orm_view),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: wgpu::BindingResource::Sampler(&self.atlas_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: targets.accum_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: targets.albedo_aov_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: targets.nrm_depth_aov_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: self.ies_lut_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: self.dyn_bvh.nodes_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 16,
                    resource: self.dyn_bvh.tris_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 17,
                    resource: scene.ibl().env_cdf_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 18,
                    resource: self.dyn_bvh.reproj_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 19,
                    resource: targets.motion_obj_aov_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 20,
                    resource: targets.moments_buf.as_entire_binding(),
                },
            ],
        });

        let wg_x = req.width.div_ceil(8);
        let wg_y = req.height.div_ceil(8);
        let px_total = (req.width as u64) * (req.height as u64);
        let chunk_size = if px_total <= 1280 * 720 { 8u32 } else { 4u32 };
        let chunks_per_sync = if px_total <= 1280 * 720 { 2u32 } else { 1u32 };

        let mut done_spp = 0u32;
        let mut chunk_idx = 0u32;
        let mut pending_chunks = 0u32;
        let mut render_submit_ms = 0.0f64;
        let mut gpu_wait_ms = 0.0f64;
        let mut chunk_ms = Vec::new();

        while done_spp < total_spp {
            let cur_chunk = if done_spp == 0 && enable_adaptive {
                min_adaptive_spp.min(total_spp)
            } else {
                (total_spp - done_spp).min(chunk_size)
            };
            let t_chunk = Instant::now();
            let t_sub = Instant::now();
            let pt_u = PtUniformsGpu {
                cam_pos_focal: [cam.pos.x, cam.pos.y, cam.pos.z, cam.focal_length_mm],
                cam_right_aperture: [right.x, right.y, right.z, aperture_radius_m],
                cam_up_focus: [up.x, up.y, up.z, cam.focus_distance],
                cam_fwd_fov: [fwd.x, fwd.y, fwd.z, tan_half_fov_y],
                res_spp: [req.width, req.height, done_spp, cur_chunk],
                trace_cfg: [max_bounces, light_count as u32, frame_seed, total_spp],
                env_params: [
                    scene.spec.environment.ibl_intensity,
                    firefly_clamp,
                    scene.spec.environment.fog_density,
                    scene.spec.environment.fog_height_falloff,
                ],
                fog_color_time: [
                    scene.spec.environment.fog_color[0],
                    scene.spec.environment.fog_color[1],
                    scene.spec.environment.fog_color[2],
                    req.time_sec,
                ],
                sky_fx_params: [
                    scene.spec.environment.starfield_intensity,
                    scene.spec.environment.aurora_intensity,
                    lightning_flash,
                    scene.spec.environment.water_current[0],
                ],
                weather_params: [
                    scene.spec.environment.rain_intensity,
                    scene.spec.environment.rain_ripples,
                    1.0,
                    scene.spec.environment.water_current[1],
                ],
                prev_view_proj: prev_view_proj.to_cols_array_2d(),
                m13_cfg: [
                    dyn_tri_count as f32,
                    adaptive_thresh,
                    min_adaptive_spp as f32,
                    if history_valid { 1.0 } else { 0.0 },
                ],
                m13_flags: [
                    if enable_adaptive { 1 } else { 0 },
                    if enable_env_mis { 1 } else { 0 },
                    dyn_reproj_count,
                    frame_index,
                ],
            };
            queue.write_buffer(&self.pt_ubuf, 0, bytemuck::bytes_of(&pt_u));

            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pt-chunk-enc"),
            });
            {
                let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("pt-compute-pass"),
                    timestamp_writes: None,
                });
                cpass.set_pipeline(&self.pt_pipe);
                cpass.set_bind_group(0, &pt_bg, &[]);
                cpass.dispatch_workgroups(wg_x, wg_y, 1);
            }
            queue.submit(Some(enc.finish()));
            render_submit_ms += t_sub.elapsed().as_secs_f64() * 1000.0;

            done_spp += cur_chunk;
            chunk_idx += 1;
            pending_chunks += 1;

            // Sync in Metal-safe batches (or on the final chunk) to prevent watchdog timeouts without per-4-SPP bubbles
            if pending_chunks >= chunks_per_sync || done_spp >= total_spp {
                let t_wait = Instant::now();
                device.poll(wgpu::Maintain::Wait);
                gpu_wait_ms += t_wait.elapsed().as_secs_f64() * 1000.0;
                pending_chunks = 0;
            }
            chunk_ms.push((t_chunk.elapsed().as_secs_f64() * 10000.0).round() / 10.0);
        }
        timing.render_submit_ms = render_submit_ms;
        timing.gpu_wait_ms = gpu_wait_ms;
        timing.spp_requested = total_spp;
        timing.spp_effective_avg = total_spp as f32;
        timing.spp_chunks = chunk_idx;
        timing.spp_chunk_ms = chunk_ms;
        timing.temporal_enabled = temporal_enabled;
        timing.temporal_history_reset = history_reset;

        // 6. M13 SVGF Temporal Reprojection + Variance Estimation + 4-Pass À-Trous + Remodulate
        let t_dn = Instant::now();
        let inv_spp = 1.0 / total_spp as f32;
        let read_slot = self.temporal.slot;
        let write_slot = 1 - read_slot;
        let alpha_min = scene.spec.pathtrace.temporal_alpha_min.clamp(0.04, 0.5);

        let make_dn_bg = |src_view: &wgpu::TextureView,
                          prev_illum: &wgpu::TextureView,
                          prev_moments: &wgpu::TextureView,
                          prev_nd: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("pt-denoise-bg"),
                layout: &self.denoise_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.denoise_ubuf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: targets.accum_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: targets.albedo_aov_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: targets.nrm_depth_aov_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(src_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(&self.atlas_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: targets.motion_obj_aov_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: targets.moments_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: wgpu::BindingResource::TextureView(prev_illum),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: wgpu::BindingResource::TextureView(prev_moments),
                    },
                    wgpu::BindGroupEntry {
                        binding: 10,
                        resource: wgpu::BindingResource::TextureView(prev_nd),
                    },
                ],
            })
        };

        let temporal_vec = [
            if history_valid { 1.0 } else { 0.0 },
            alpha_min,
            16.0,
            if history_valid { cam_move_dist } else { 0.0 },
        ];

        if enable_denoise {
            // Pass 0: SVGF Temporal Reprojection + Demodulate -> hist_*[write_slot]
            {
                let u_val = DenoiseUniformsGpu {
                    res_params: [req.width as f32, req.height as f32, inv_spp, 1.0],
                    cfg_params: [52.0, 0.07, 3.2, 1.0],
                    temporal_params: temporal_vec,
                };
                queue.write_buffer(&self.denoise_ubuf, 0, bytemuck::bytes_of(&u_val));
                let bg = make_dn_bg(
                    &self.dummy_rgba16_view,
                    &targets.hist_illum_view[read_slot],
                    &targets.hist_moments_view[read_slot],
                    &targets.hist_nrm_depth_view[read_slot],
                );
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("pt-reproj-enc"),
                });
                {
                    let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("pt-reproj-pass"),
                        color_attachments: &[
                            Some(wgpu::RenderPassColorAttachment {
                                view: &targets.hist_illum_view[write_slot],
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                    store: wgpu::StoreOp::Store,
                                },
                            }),
                            Some(wgpu::RenderPassColorAttachment {
                                view: &targets.hist_moments_view[write_slot],
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                    store: wgpu::StoreOp::Store,
                                },
                            }),
                            Some(wgpu::RenderPassColorAttachment {
                                view: &targets.hist_nrm_depth_view[write_slot],
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                    store: wgpu::StoreOp::Store,
                                },
                            }),
                        ],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    rpass.set_pipeline(&self.reproj_pipe);
                    rpass.set_bind_group(0, &bg, &[]);
                    rpass.draw(0..3, 0..1);
                }
                queue.submit(Some(enc.finish()));
            }

            // Pass 1: Variance Estimation (hist_*[write_slot] -> ping)
            {
                let u_val = DenoiseUniformsGpu {
                    res_params: [req.width as f32, req.height as f32, inv_spp, 1.0],
                    cfg_params: [52.0, 0.07, 3.2, 1.0],
                    temporal_params: temporal_vec,
                };
                queue.write_buffer(&self.denoise_ubuf, 0, bytemuck::bytes_of(&u_val));
                let bg = make_dn_bg(
                    &targets.hist_illum_view[write_slot],
                    &self.dummy_rgba16_view,
                    &targets.hist_moments_view[write_slot],
                    &self.dummy_rgba16_view,
                );
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("pt-var-enc"),
                });
                {
                    let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("pt-var-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &targets.ping_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    rpass.set_pipeline(&self.var_pipe);
                    rpass.set_bind_group(0, &bg, &[]);
                    rpass.draw(0..3, 0..1);
                }
                queue.submit(Some(enc.finish()));
            }

            // Passes 2..5: Variance-Guided 4-Pass À-Trous Wavelet Filter (step = 1, 2, 4, 8) ping <-> pong
            for (pass_i, step) in [1.0f32, 2.0, 4.0, 8.0].into_iter().enumerate() {
                let (src, dst) = if pass_i % 2 == 0 {
                    (&targets.ping_view, &targets.pong_view)
                } else {
                    (&targets.pong_view, &targets.ping_view)
                };
                let u_val = DenoiseUniformsGpu {
                    res_params: [req.width as f32, req.height as f32, inv_spp, step],
                    cfg_params: [52.0, 0.07, 3.2, 1.0],
                    temporal_params: temporal_vec,
                };
                queue.write_buffer(&self.denoise_ubuf, 0, bytemuck::bytes_of(&u_val));
                let bg = make_dn_bg(
                    src,
                    &self.dummy_rgba16_view,
                    &self.dummy_rgba16_view,
                    &self.dummy_rgba16_view,
                );
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("pt-atrous-enc"),
                });
                {
                    let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("pt-atrous-pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: dst,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    rpass.set_pipeline(&self.atrous_pipe);
                    rpass.set_bind_group(0, &bg, &[]);
                    rpass.draw(0..3, 0..1);
                }
                queue.submit(Some(enc.finish()));
            }

            // Final Remodulate: ping -> (final_hdr, linear_depth_r32f)
            {
                let u_val = DenoiseUniformsGpu {
                    res_params: [req.width as f32, req.height as f32, inv_spp, 1.0],
                    cfg_params: [52.0, 0.07, 3.2, 1.0],
                    temporal_params: temporal_vec,
                };
                queue.write_buffer(&self.denoise_ubuf, 0, bytemuck::bytes_of(&u_val));
                let bg = make_dn_bg(
                    &targets.ping_view,
                    &self.dummy_rgba16_view,
                    &self.dummy_rgba16_view,
                    &self.dummy_rgba16_view,
                );
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("pt-remod-enc"),
                });
                {
                    let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("pt-remod-pass"),
                        color_attachments: &[
                            Some(wgpu::RenderPassColorAttachment {
                                view: &targets.final_hdr_view,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                    store: wgpu::StoreOp::Store,
                                },
                            }),
                            Some(wgpu::RenderPassColorAttachment {
                                view: &targets.linear_depth_view,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color {
                                        r: 1000.0,
                                        g: 0.0,
                                        b: 0.0,
                                        a: 1.0,
                                    }),
                                    store: wgpu::StoreOp::Store,
                                },
                            }),
                        ],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    rpass.set_pipeline(&self.remod_pipe);
                    rpass.set_bind_group(0, &bg, &[]);
                    rpass.draw(0..3, 0..1);
                }
                queue.submit(Some(enc.finish()));
            }
        } else {
            // Raw Monte Carlo resolve (uses per-pixel moments_buf.z + writes exact linear depth for VFX)
            let u_val = DenoiseUniformsGpu {
                res_params: [req.width as f32, req.height as f32, inv_spp, 1.0],
                cfg_params: [52.0, 0.07, 3.2, 0.0],
                temporal_params: [0.0; 4],
            };
            queue.write_buffer(&self.denoise_ubuf, 0, bytemuck::bytes_of(&u_val));
            let bg = make_dn_bg(
                &self.dummy_rgba16_view,
                &self.dummy_rgba16_view,
                &self.dummy_rgba16_view,
                &self.dummy_rgba16_view,
            );
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pt-raw-resolve-enc"),
            });
            {
                let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pt-raw-resolve-pass"),
                    color_attachments: &[
                        Some(wgpu::RenderPassColorAttachment {
                            view: &targets.final_hdr_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        }),
                        Some(wgpu::RenderPassColorAttachment {
                            view: &targets.linear_depth_view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: 1000.0,
                                    g: 0.0,
                                    b: 0.0,
                                    a: 1.0,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        }),
                    ],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rpass.set_pipeline(&self.raw_pipe);
                rpass.set_bind_group(0, &bg, &[]);
                rpass.draw(0..3, 0..1);
            }
            queue.submit(Some(enc.finish()));
        }

        if diag.is_some() {
            device.poll(wgpu::Maintain::Wait);
        }
        timing.denoise_ms = t_dn.elapsed().as_secs_f64() * 1000.0;

        // 7. Milestone 5: Unified Depth-Tested 3D Venue VFX
        if !scene.spec.vfx.is_empty() {
            let mut vfx_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pt-vfx-enc"),
            });
            self.vfx.encode(
                device,
                queue,
                &mut vfx_enc,
                &targets.final_hdr_view,
                &targets.linear_depth_view,
                true,
                &cam,
                &active_lights,
                &scene.spec.vfx,
                req.time_sec,
                req.progress,
                req.width,
                req.height,
                scene.spec.seed,
                scene.spec.environment.ibl_intensity,
            );
            queue.submit(Some(vfx_enc.finish()));
        }

        let want_post = diag.map(|d| d.include_post_beauty).unwrap_or(true);
        let want_neutral = diag.map(|d| d.include_neutral_beauty).unwrap_or(false);

        let mut beauty_post = None;
        let mut beauty_neutral = None;
        let mut post_ms = 0.0f64;
        let mut readback_ms = 0.0f64;

        if want_post {
            let t_p = Instant::now();
            let mut post_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pt-post-enc"),
            });
            self.post.encode_post_and_copy(
                device,
                &mut post_enc,
                &targets.post_targets,
                PostRenderInput {
                    hdr_view: &targets.final_hdr_view,
                    depth_r32_view: &targets.linear_depth_view,
                    is_linear_depth: true,
                    cam: &cam,
                    prev_view_proj: if history_valid {
                        Some(prev_view_proj)
                    } else {
                        None
                    },
                    post: &scene.spec.post,
                    post_end: scene.spec.post_end.as_ref(),
                    progress: req.progress,
                    time_sec: req.time_sec,
                    seed: scene.spec.seed,
                    lut: scene.lut_3d.as_ref(),
                },
            );
            queue.submit(Some(post_enc.finish()));
            post_ms += t_p.elapsed().as_secs_f64() * 1000.0;
            let t_rb = Instant::now();
            beauty_post = Some(self.post.readback_rgba(device, &targets.post_targets)?);
            readback_ms += t_rb.elapsed().as_secs_f64() * 1000.0;
        }

        if want_neutral {
            let t_p = Instant::now();
            let neutral_post = neutral_post_spec(&scene.spec.post);
            let mut post_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pt-post-neutral-enc"),
            });
            self.post.encode_post_and_copy(
                device,
                &mut post_enc,
                &targets.post_targets,
                PostRenderInput {
                    hdr_view: &targets.final_hdr_view,
                    depth_r32_view: &targets.linear_depth_view,
                    is_linear_depth: true,
                    cam: &cam,
                    prev_view_proj: None,
                    post: &neutral_post,
                    post_end: None,
                    progress: req.progress,
                    time_sec: req.time_sec,
                    seed: scene.spec.seed,
                    lut: None,
                },
            );
            queue.submit(Some(post_enc.finish()));
            post_ms += t_p.elapsed().as_secs_f64() * 1000.0;
            let t_rb = Instant::now();
            beauty_neutral = Some(self.post.readback_rgba(device, &targets.post_targets)?);
            readback_ms += t_rb.elapsed().as_secs_f64() * 1000.0;
        }

        // 8. M8/M13 Diagnostic AOV + Adaptive/Temporal Telemetry Readback
        let mut aovs = BTreeMap::new();
        if let Some(dreq) = diag {
            let t_rb = Instant::now();
            let px_count = (req.width as usize) * (req.height as usize);
            let byte_size = (px_count * 16) as u64;

            if enable_adaptive {
                if let Ok(mom_raw) =
                    readback_vec4_f32_buf(device, queue, &targets.moments_buf, byte_size)
                {
                    let sum_spp: f64 = mom_raw
                        .iter()
                        .take(px_count)
                        .map(|v| (v[2] as f64).max(1.0))
                        .sum();
                    timing.spp_effective_avg =
                        (((sum_spp / px_count.max(1) as f64) * 100.0).round() / 100.0) as f32;
                }
            }
            if history_valid && enable_denoise {
                if let Ok(ratio) = readback_rgba16f_history_ratio(
                    device,
                    queue,
                    &targets.hist_illum_tex[write_slot],
                    req.width,
                    req.height,
                ) {
                    timing.temporal_valid_ratio = ((ratio * 1000.0).round() / 1000.0) as f32;
                }
            }

            if dreq.wants(AovKind::Albedo) {
                let raw = readback_vec4_f32_buf(device, queue, &targets.albedo_aov_buf, byte_size)?;
                let mut out = vec![0u8; px_count * 4];
                for (i, v) in raw.iter().take(px_count).enumerate() {
                    let o = i * 4;
                    out[o] = linear_to_srgb_u8(v[0]);
                    out[o + 1] = linear_to_srgb_u8(v[1]);
                    out[o + 2] = linear_to_srgb_u8(v[2]);
                    out[o + 3] = 255;
                }
                aovs.insert(AovKind::Albedo, out);
            }

            if dreq.wants(AovKind::Normal) || dreq.wants(AovKind::Depth) {
                let raw =
                    readback_vec4_f32_buf(device, queue, &targets.nrm_depth_aov_buf, byte_size)?;
                if dreq.wants(AovKind::Normal) {
                    let mut out = vec![0u8; px_count * 4];
                    for (i, v) in raw.iter().take(px_count).enumerate() {
                        let px = encode_normal_px(v[0], v[1], v[2]);
                        out[i * 4..i * 4 + 4].copy_from_slice(&px);
                    }
                    aovs.insert(AovKind::Normal, out);
                }
                if dreq.wants(AovKind::Depth) {
                    let mut out = vec![0u8; px_count * 4];
                    for (i, v) in raw.iter().take(px_count).enumerate() {
                        let px = encode_linear_depth_px(v[3]);
                        out[i * 4..i * 4 + 4].copy_from_slice(&px);
                    }
                    aovs.insert(AovKind::Depth, out);
                }
            }

            if dreq.wants(AovKind::Roughness) {
                let raw = readback_vec4_f32_buf(device, queue, &targets.accum_buf, byte_size)?;
                let mut out = vec![0u8; px_count * 4];
                for (i, v) in raw.iter().take(px_count).enumerate() {
                    let px = encode_roughness_px(v[3]);
                    out[i * 4..i * 4 + 4].copy_from_slice(&px);
                }
                aovs.insert(AovKind::Roughness, out);
            }
            readback_ms += t_rb.elapsed().as_secs_f64() * 1000.0;
        }

        // 9. Advance temporal history & dynamic transform cache for the next sequential frame
        if let Some(models) = next_dyn_models {
            self.dyn_bvh.prev_models = models;
        }
        if enable_denoise && temporal_enabled {
            self.temporal = TemporalHistoryState {
                scene_key,
                width: req.width,
                height: req.height,
                prev_view_proj: cur_view_proj,
                prev_cam_pos: cam.pos,
                prev_cam_fwd: fwd,
                prev_time_sec: req.time_sec,
                slot: write_slot,
                frame_index,
                valid: true,
            };
        } else {
            self.temporal.valid = false;
            self.temporal.frame_index = 0;
        }

        timing.post_ms = post_ms;
        timing.readback_ms = readback_ms;
        timing.total_ms = t_total.elapsed().as_secs_f64() * 1000.0;
        timing.peak_rss_mb = current_peak_rss_mb();

        Ok(FrameDiagnosticOutput {
            width: req.width,
            height: req.height,
            beauty_post,
            beauty_neutral,
            aovs,
            timing,
        })
    }
}

impl RenderBackend for PathTraceBackend {
    fn name(&self) -> &'static str {
        "pathtrace"
    }

    fn render_frame(&mut self, scene: &PreparedScene, req: FrameRenderRequest) -> Result<Vec<u8>> {
        let out = self.render_internal(scene, req, None)?;
        out.beauty_post
            .ok_or_else(|| anyhow!("PathTrace render_frame missing beauty output"))
    }

    fn render_frame_diagnosed(
        &mut self,
        scene: &PreparedScene,
        req: FrameRenderRequest,
        diag: &FrameDiagnosticRequest,
    ) -> Result<FrameDiagnosticOutput> {
        self.render_internal(scene, req, Some(diag))
    }
}

fn readback_vec4_f32_buf(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    src: &wgpu::Buffer,
    byte_size: u64,
) -> Result<Vec<[f32; 4]>> {
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("pt-aov-staging"),
        size: byte_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("pt-aov-copy"),
    });
    enc.copy_buffer_to_buffer(src, 0, &staging, 0, byte_size);
    queue.submit(Some(enc.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv()
        .map_err(|e| anyhow!("GPU AOV readback channel failed: {e}"))?
        .map_err(|e| anyhow!("GPU AOV map_async failed: {e:?}"))?;

    let mapped = slice.get_mapped_range();
    let floats: Vec<[f32; 4]> = bytemuck::cast_slice(&mapped).to_vec();
    drop(mapped);
    staging.unmap();
    Ok(floats)
}

#[inline]
fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) & 1) as u32;
    let exp = ((bits >> 10) & 0x1f) as u32;
    let mant = (bits & 0x3ff) as u32;
    let f_bits = if exp == 0 {
        if mant == 0 {
            sign << 31
        } else {
            // Subnormal
            let mut m = mant;
            let mut e = 127i32 - 14;
            while (m & 0x400) == 0 {
                m <<= 1;
                e -= 1;
            }
            (sign << 31) | ((e as u32) << 23) | ((m & 0x3ff) << 13)
        }
    } else if exp == 31 {
        (sign << 31) | (0xff << 23) | (mant << 13)
    } else {
        (sign << 31) | ((exp + 112) << 23) | (mant << 13)
    };
    f32::from_bits(f_bits)
}

/// Reads back `hist_illum_tex` (`Rgba16Float`) and returns the fraction of pixels with `history_len > 1.05`.
fn readback_rgba16f_history_ratio(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    width: u32,
    height: u32,
) -> Result<f64> {
    let unpadded_bpr = width * 8; // 4 x f16 = 8 bytes/pixel
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let total_bytes = (padded_bpr as u64) * (height as u64);
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("pt-hist-ratio-staging"),
        size: total_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("pt-hist-ratio-copy"),
    });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(enc.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv()
        .map_err(|e| anyhow!("GPU history readback channel failed: {e}"))?
        .map_err(|e| anyhow!("GPU history map_async failed: {e:?}"))?;

    let mapped = slice.get_mapped_range();
    let mut valid_px = 0usize;
    let total_px = (width as usize) * (height as usize);
    for y in 0..(height as usize) {
        let row_off = y * (padded_bpr as usize);
        let row = &mapped[row_off..row_off + (unpadded_bpr as usize)];
        for px in row.chunks_exact(8) {
            let a_bits = u16::from_le_bytes([px[6], px[7]]);
            if f16_bits_to_f32(a_bits) > 1.05 {
                valid_px += 1;
            }
        }
    }
    drop(mapped);
    staging.unmap();
    Ok(valid_px as f64 / total_px.max(1) as f64)
}

fn cs_u(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn cs_sb(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn cs_tex2d_array(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

fn fs_sb_ro(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn fs_tex2d(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
