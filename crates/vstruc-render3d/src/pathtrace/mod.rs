//! Milestone 4 Primary Path Tracing Backend: `PathTraceBackend`
//! Implements `RenderBackend` using WGSL GPU Compute SAH-BVH Monte Carlo Path Tracing,
//! physical thin-lens DoF, dielectric glass refraction, NEE area lights, 4-pass À-Trous AOV denoising,
//! and shared Dual-Kawase Bloom + AgX Tone Mapping via `PostProcessor`.

pub mod atlas;
pub mod bvh;

use crate::backend::{FrameRenderRequest, RenderBackend};
use crate::context::GpuContext;
use crate::diagnostics::{
    encode_linear_depth_px, encode_normal_px, encode_roughness_px, linear_to_srgb_u8,
    neutral_post_spec, AovKind, FrameDiagnosticOutput, FrameDiagnosticRequest,
};
use crate::math::{evaluate_camera, evaluate_object_transform};
use crate::pathtrace::atlas::{pack_pt_material_atlas, PackedPtAtlas};
use crate::pathtrace::bvh::{append_mesh_triangles, build_sah_bvh, GpuBvhNode, GpuPtTri};
use crate::post::{PostProcessor, PostRenderInput, PostTargets};
use crate::scene::{
    compute_lightning_flash, select_active_lights, PreparedScene, PreparedWorld,
};
use crate::vfx::SceneVfxPipeline;
use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use vstruc_core::{Light3dSpec, Quality3dPreset};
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
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GpuPtLight {
    pos_type: [f32; 4],
    dir_range: [f32; 4],
    color_int: [f32; 4],
    u_vec_p0: [f32; 4],
    v_vec_p1: [f32; 4],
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
}

/// GPU-resident SAH BVH + Packed PBR Atlas built for a `PreparedScene`.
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
        progress: f32,
        time_sec: f32,
    ) -> Self {
        let t_pack = Instant::now();
        let atlas = pack_pt_material_atlas(ctx, &world.cpu_materials, quality);
        let texture_pack_ms = t_pack.elapsed().as_secs_f64() * 1000.0;
        let t_bvh = Instant::now();
        let (nodes, tris, has_dyn) = flatten_world_and_build_bvh(
            &world.static_items,
            &world.cpu_static_meshes,
            &world.gltf_objects,
            progress,
            time_sec,
        );
        let bvh_ms = t_bvh.elapsed().as_secs_f64() * 1000.0;
        Self::upload(ctx, atlas, nodes, tris, has_dyn, bvh_ms, texture_pack_ms)
    }

    pub fn build(
        ctx: &GpuContext,
        scene: &PreparedScene,
        quality: Quality3dPreset,
        progress: f32,
        time_sec: f32,
    ) -> Self {
        let all_mats = scene.combined_cpu_materials();
        let t_pack = Instant::now();
        let atlas = pack_pt_material_atlas(ctx, &all_mats, quality);
        let texture_pack_ms = t_pack.elapsed().as_secs_f64() * 1000.0;
        let t_bvh = Instant::now();
        let (nodes, tris, has_dyn) = flatten_and_build_bvh(scene, progress, time_sec);
        let bvh_ms = t_bvh.elapsed().as_secs_f64() * 1000.0;
        Self::upload(ctx, atlas, nodes, tris, has_dyn, bvh_ms, texture_pack_ms)
    }

    fn upload(
        ctx: &GpuContext,
        atlas: PackedPtAtlas,
        nodes: Vec<GpuBvhNode>,
        tris: Vec<GpuPtTri>,
        has_dyn: bool,
        bvh_ms: f64,
        texture_pack_ms: f64,
    ) -> Self {
        let tri_count = tris.len();
        let bvh_nodes_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pt-bvh-nodes"),
                contents: bytemuck::cast_slice(&nodes),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let tris_buf = ctx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pt-tris"),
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
            tri_count,
            has_dynamic_geometry: has_dyn,
            bvh_ms,
            texture_pack_ms,
        }
    }
}

fn flatten_world_and_build_bvh(
    static_items: &[crate::scene::PreparedStaticItem],
    cpu_static_meshes: &[crate::mesh::CpuMesh],
    gltf_objects: &[crate::scene::PreparedGltfObject],
    progress: f32,
    time_sec: f32,
) -> (Vec<GpuBvhNode>, Vec<GpuPtTri>, bool) {
    let mut raw_tris = Vec::new();
    let mut has_dyn = false;
    for (idx, item) in static_items.iter().enumerate() {
        let Some(cpu_mesh) = cpu_static_meshes.get(idx) else {
            continue;
        };
        if !item.keyframes.is_empty() || item.rain_fall_speed > 0.01 {
            has_dyn = true;
        }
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
        append_mesh_triangles(
            &mut raw_tris,
            cpu_mesh,
            model,
            item.material_index as u32,
            0,
        );
    }
    for go in gltf_objects {
        if !go.keyframes.is_empty() || go.animation.is_some() || !go.blendshapes.is_empty() {
            has_dyn = true;
        }
        let root_model = evaluate_object_transform(
            go.base_pos,
            go.base_rot_deg,
            go.base_scale,
            &go.keyframes,
            progress,
        );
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
    let built = build_sah_bvh(raw_tris);
    (built.nodes, built.triangles, has_dyn)
}

fn flatten_and_build_bvh(
    scene: &PreparedScene,
    progress: f32,
    time_sec: f32,
) -> (Vec<GpuBvhNode>, Vec<GpuPtTri>, bool) {
    let mut raw_tris = Vec::new();
    let mut has_dyn = false;

    for (idx, item) in scene.all_static_items().enumerate() {
        let Some(cpu_mesh) = scene.static_cpu_mesh(idx) else {
            continue;
        };
        if !item.keyframes.is_empty() || item.rain_fall_speed > 0.01 {
            has_dyn = true;
        }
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
        append_mesh_triangles(
            &mut raw_tris,
            cpu_mesh,
            model,
            item.material_index as u32,
            0,
        );
    }

    for go in scene.all_gltf_objects() {
        if !go.keyframes.is_empty() || go.animation.is_some() || !go.blendshapes.is_empty() {
            has_dyn = true;
        }
        let root_model = evaluate_object_transform(
            go.base_pos,
            go.base_rot_deg,
            go.base_scale,
            &go.keyframes,
            progress,
        );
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

    let built = build_sah_bvh(raw_tris);
    (built.nodes, built.triangles, has_dyn)
}

struct PtTargets {
    width: u32,
    height: u32,
    accum_buf: wgpu::Buffer,
    albedo_aov_buf: wgpu::Buffer,
    nrm_depth_aov_buf: wgpu::Buffer,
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
        let make_rt = |label: &str| {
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
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (t, v)
        };
        let (ping_tex, ping_view) = make_rt("pt-denoise-ping");
        let (pong_tex, pong_view) = make_rt("pt-denoise-pong");
        let (final_hdr_tex, final_hdr_view) = make_rt("pt-final-hdr");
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
    demod_pipe: wgpu::RenderPipeline,
    atrous_pipe: wgpu::RenderPipeline,
    remod_pipe: wgpu::RenderPipeline,
    pt_ubuf: wgpu::Buffer,
    lights_ubuf: wgpu::Buffer,
    denoise_ubuf: wgpu::Buffer,
    atlas_sampler: wgpu::Sampler,
    dummy_rgba16_view: wgpu::TextureView,
    _dummy_tex: wgpu::Texture,
    vfx: SceneVfxPipeline,
    post: PostProcessor,
    targets: Option<PtTargets>,
}

impl PathTraceBackend {
    pub fn new(ctx: Arc<GpuContext>) -> Self {
        let device = &ctx.device;
        let pt_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-m4-pathtrace-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/pathtrace.wgsl").into()),
        });
        let dn_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-m4-denoise-shader"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let dn_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pt-denoise-layout"),
            bind_group_layouts: &[&denoise_bgl],
            push_constant_ranges: &[],
        });
        let make_dn = |label: &str, entry: &str| {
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
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let demod_pipe = make_dn("pt-demod", "fs_demodulate");
        let atrous_pipe = make_dn("pt-atrous", "fs_atrous");
        let remod_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pt-remod"),
            layout: Some(&dn_layout),
            vertex: wgpu::VertexState {
                module: &dn_sh,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &dn_sh,
                entry_point: Some("fs_remodulate"),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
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
        });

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

        let vfx = SceneVfxPipeline::new(&ctx);
        let post = PostProcessor::new(&ctx);
        Self {
            ctx,
            pt_bgl,
            pt_pipe,
            denoise_bgl,
            demod_pipe,
            atrous_pipe,
            remod_pipe,
            pt_ubuf,
            lights_ubuf,
            denoise_ubuf,
            atlas_sampler,
            dummy_rgba16_view,
            _dummy_tex: dummy_tex,
            vfx,
            post,
            targets: None,
        }
    }

    fn ensure_targets(&mut self, width: u32, height: u32) {
        let rebuild = match &self.targets {
            Some(t) => t.width != width || t.height != height,
            None => true,
        };
        if rebuild {
            self.targets = Some(PtTargets::new(&self.ctx.device, width, height));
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
        let targets = self.targets.as_ref().expect("pt targets");
        let device = &self.ctx.device;
        let queue = &self.ctx.queue;

        let mut timing = scene.prepare_timing();

        // 1. Obtain static BVH/Atlas (shared from PreparedWorld when possible!) or rebuild BVH for animated frames
        let dynamic_bvh;
        let pt_data = if let Some(cached) = scene.pathtrace_data() {
            if cached.has_dynamic_geometry && req.progress > 0.0001 {
                dynamic_bvh = PreparedPathtraceData::build(
                    &self.ctx,
                    scene,
                    quality,
                    req.progress,
                    req.time_sec,
                );
                timing.bvh_ms += dynamic_bvh.bvh_ms;
                timing.texture_pack_ms += dynamic_bvh.texture_pack_ms;
                &dynamic_bvh
            } else {
                cached
            }
        } else {
            dynamic_bvh = PreparedPathtraceData::build(
                &self.ctx,
                scene,
                quality,
                req.progress,
                req.time_sec,
            );
            timing.bvh_ms += dynamic_bvh.bvh_ms;
            timing.texture_pack_ms += dynamic_bvh.texture_pack_ms;
            &dynamic_bvh
        };

        // 2. Evaluate physical camera & thin-lens aperture radius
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
            // Physical thin-lens aperture radius in meters: (f_mm / fstop) * 0.5 / 1000
            (cam.focal_length_mm / cam.aperture_fstop) * 0.0005
        } else {
            0.0
        };

        // 3. Upload up to 32 proximity-culled scene lights (including physical AreaRect softboxes!)
        let mut gpu_lights = [GpuPtLight::zeroed(); MAX_LIGHTS];
        let active_lights = select_active_lights(&scene.lights, cam.pos, fwd, MAX_LIGHTS);
        let light_count = active_lights.len().min(MAX_LIGHTS);
        let lightning_flash = compute_lightning_flash(
            req.time_sec,
            scene.spec.environment.lightning_intensity,
            scene.spec.environment.lightning_seed,
        );
        for (li, l) in active_lights.iter().take(MAX_LIGHTS).enumerate() {
            match l {
                Light3dSpec::Directional {
                    direction,
                    color,
                    intensity,
                    ..
                } => {
                    let dir = Vec3::from_array(*direction).normalize_or(Vec3::NEG_Y);
                    gpu_lights[li] = GpuPtLight {
                        pos_type: [0.0, 0.0, 0.0, 0.0],
                        dir_range: [dir.x, dir.y, dir.z, 0.0],
                        color_int: [color[0], color[1], color[2], *intensity + lightning_flash * 4.5],
                        u_vec_p0: [0.0; 4],
                        v_vec_p1: [0.0; 4],
                    };
                }
                Light3dSpec::Point {
                    pos,
                    color,
                    color_end,
                    intensity,
                    range,
                    ..
                } => {
                    let c = lerp_rgb(*color, *color_end, req.progress);
                    gpu_lights[li] = GpuPtLight {
                        pos_type: [pos[0], pos[1], pos[2], 1.0],
                        dir_range: [0.0, -1.0, 0.0, *range],
                        color_int: [c[0], c[1], c[2], *intensity],
                        u_vec_p0: [0.0; 4],
                        v_vec_p1: [0.0; 4],
                    };
                }
                Light3dSpec::Spot {
                    pos,
                    target,
                    color,
                    color_end,
                    intensity,
                    range,
                    inner_cone_deg,
                    outer_cone_deg,
                    ..
                } => {
                    let p = Vec3::from_array(*pos);
                    let tgt = Vec3::from_array(*target);
                    let dir = (tgt - p).normalize_or(Vec3::NEG_Y);
                    let c = lerp_rgb(*color, *color_end, req.progress);
                    let outer = outer_cone_deg.clamp(5.0, 82.0).to_radians().cos();
                    let inner = inner_cone_deg.clamp(1.0, outer_cone_deg - 0.5).to_radians().cos();
                    gpu_lights[li] = GpuPtLight {
                        pos_type: [p.x, p.y, p.z, 2.0],
                        dir_range: [dir.x, dir.y, dir.z, *range],
                        color_int: [c[0], c[1], c[2], *intensity],
                        u_vec_p0: [inner, outer, 0.0, 0.0],
                        v_vec_p1: [0.0; 4],
                    };
                }
                Light3dSpec::AreaRect {
                    pos,
                    target,
                    width,
                    height,
                    color,
                    intensity,
                    ..
                } => {
                    let p = Vec3::from_array(*pos);
                    let tgt = Vec3::from_array(*target);
                    let dir = (tgt - p).normalize_or(Vec3::NEG_Y);
                    let up_l = if dir.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
                    let u_ax = dir.cross(up_l).normalize_or(Vec3::X) * (width.max(0.05) * 0.5);
                    let v_ax = u_ax.normalize().cross(dir).normalize_or(Vec3::Y) * (height.max(0.05) * 0.5);
                    gpu_lights[li] = GpuPtLight {
                        pos_type: [p.x, p.y, p.z, 3.0],
                        dir_range: [dir.x, dir.y, dir.z, 0.0],
                        color_int: [color[0], color[1], color[2], *intensity],
                        u_vec_p0: [u_ax.x, u_ax.y, u_ax.z, width.max(0.05)],
                        v_vec_p1: [v_ax.x, v_ax.y, v_ax.z, height.max(0.05)],
                    };
                }
            }
        }
        queue.write_buffer(
            &self.lights_ubuf,
            0,
            bytemuck::bytes_of(&PtLightBufferGpu { lights: gpu_lights }),
        );

        // 4. Determine SPP & chunked progressive dispatches (avoids macOS Metal GPU timeout!)
        let default_spp = match quality {
            Quality3dPreset::Preview => 8u32,
            Quality3dPreset::Standard => 24u32,
            Quality3dPreset::Cinema => 64u32,
            Quality3dPreset::Reference => 96u32,
        };
        let total_spp = match req.quality_override {
            Some(Quality3dPreset::Preview) => scene.spec.pathtrace.spp.unwrap_or(default_spp).min(12),
            _ => scene.spec.pathtrace.spp.unwrap_or(default_spp).clamp(1, 256),
        };
        let max_bounces = scene.spec.pathtrace.max_bounces.clamp(2, 12);
        let firefly_clamp = scene.spec.pathtrace.firefly_clamp.max(2.0);
        let frame_seed = ((scene.spec.seed as u32) ^ ((req.time_sec * 1000.0) as u32).wrapping_mul(374761393)) | 1;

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
            ],
        });

        let wg_x = req.width.div_ceil(8);
        let wg_y = req.height.div_ceil(8);
        let chunk_size = 4u32;
        let mut done_spp = 0u32;
        let mut render_submit_ms = 0.0f64;
        let mut gpu_wait_ms = 0.0f64;
        while done_spp < total_spp {
            let cur_chunk = (total_spp - done_spp).min(chunk_size);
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
                    0.0,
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
            // Flush GPU work cleanly per chunk so macOS Metal never trips its watchdog timer
            let t_wait = Instant::now();
            device.poll(wgpu::Maintain::Wait);
            gpu_wait_ms += t_wait.elapsed().as_secs_f64() * 1000.0;
            done_spp += cur_chunk;
        }
        timing.render_submit_ms = render_submit_ms;
        timing.gpu_wait_ms = gpu_wait_ms;

        // 5. Demodulate + 4-Pass À-Trous Edge-Aware Denoiser + Remodulate + Bloom/AgX Post
        let t_dn = Instant::now();
        let enable_denoise = scene.spec.pathtrace.denoise;
        let inv_spp = 1.0 / total_spp as f32;

        let make_dn_bg = |src_view: &wgpu::TextureView| {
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
                ],
            })
        };

        let run_dn = |pipe: &wgpu::RenderPipeline,
                      src_view: &wgpu::TextureView,
                      dst_view: &wgpu::TextureView,
                      u_val: DenoiseUniformsGpu| {
            queue.write_buffer(&self.denoise_ubuf, 0, bytemuck::bytes_of(&u_val));
            let bg = make_dn_bg(src_view);
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pt-dn-enc"),
            });
            {
                let mut rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pt-dn-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: dst_view,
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
                rpass.set_pipeline(pipe);
                rpass.set_bind_group(0, &bg, &[]);
                rpass.draw(0..3, 0..1);
            }
            queue.submit(Some(enc.finish()));
        };

        if enable_denoise {
            // Pass 0: Resolve / SPP + Demodulate Albedo -> ping
            run_dn(
                &self.demod_pipe,
                &self.dummy_rgba16_view,
                &targets.ping_view,
                DenoiseUniformsGpu {
                    res_params: [req.width as f32, req.height as f32, inv_spp, 1.0],
                    cfg_params: [48.0, 0.08, 1.15, 1.0],
                },
            );
            // Passes 1..4: À-Trous Wavelet Filter (step = 1, 2, 4, 8) ping <-> pong
            for (pass_i, step) in [1.0f32, 2.0, 4.0, 8.0].into_iter().enumerate() {
                let (src, dst) = if pass_i % 2 == 0 {
                    (&targets.ping_view, &targets.pong_view)
                } else {
                    (&targets.pong_view, &targets.ping_view)
                };
                run_dn(
                    &self.atrous_pipe,
                    src,
                    dst,
                    DenoiseUniformsGpu {
                        res_params: [req.width as f32, req.height as f32, inv_spp, step],
                        cfg_params: [52.0, 0.07, 1.10, 1.0],
                    },
                );
            }
            // Final Remodulate: ping -> (final_hdr, linear_depth_r32f)
            {
                let u_val = DenoiseUniformsGpu {
                    res_params: [req.width as f32, req.height as f32, inv_spp, 1.0],
                    cfg_params: [52.0, 0.07, 1.10, 1.0],
                };
                queue.write_buffer(&self.denoise_ubuf, 0, bytemuck::bytes_of(&u_val));
                let bg = make_dn_bg(&targets.ping_view);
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
            // Raw Monte Carlo output without denoiser -> final_hdr
            run_dn(
                &self.demod_pipe,
                &self.dummy_rgba16_view,
                &targets.final_hdr_view,
                DenoiseUniformsGpu {
                    res_params: [req.width as f32, req.height as f32, inv_spp, 1.0],
                    cfg_params: [48.0, 0.08, 1.15, 0.0],
                },
            );
            // Clear linear depth fallback to far plane so VFX still composites cleanly
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("pt-depth-clear-enc"),
            });
            {
                let _rpass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pt-depth-clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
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
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
            }
            queue.submit(Some(enc.finish()));
        }
        if diag.is_some() {
            device.poll(wgpu::Maintain::Wait);
        }
        timing.denoise_ms = t_dn.elapsed().as_secs_f64() * 1000.0;

        // 6. Milestone 5: Unified Depth-Tested 3D Venue VFX
        let t_post_start = Instant::now();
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
        let _ = t_post_start;

        // 7. M8 Optional AOV Readback directly from PathTrace primary-hit GPU storage buffers
        let mut aovs = BTreeMap::new();
        if let Some(dreq) = diag {
            let t_rb = Instant::now();
            let px_count = (req.width as usize) * (req.height as usize);
            let byte_size = (px_count * 16) as u64;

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

        timing.post_ms = post_ms;
        timing.readback_ms = readback_ms;
        timing.total_ms = t_total.elapsed().as_secs_f64() * 1000.0;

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
