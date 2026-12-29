//! Milestone 1 Primary Backend: `PbrRasterBackend`
//! Forward+ HDR PBR Rasterizer with MSAA, IBL, Directional + Spot Soft Shadows, GPU Skinning,
//! Morph Targets, Physical Skybox, Dual-Kawase Bloom, and AgX Filmic Tone Mapping.

use crate::backend::{FrameRenderRequest, RenderBackend};
use crate::context::GpuContext;
use crate::diagnostics::{
    current_peak_rss_mb, encode_linear_depth_px, encode_normal_px, encode_roughness_px,
    f16_bits_to_f32, linear_to_srgb_u8, neutral_post_spec, AovKind, FrameDiagnosticOutput,
    FrameDiagnosticRequest,
};
use crate::lighting::{
    assign_shadow_slots, compute_csm_cascades, local_light_shadow_vp, point_face_view_proj,
    resolve_light, IesLutBufferGpu, IesTablePacker, ResolvedLightKind, ShadowAssignment,
    ShadowBudget, MAX_CSM_CASCADES, MAX_LOCAL_SHADOWS, MAX_POINT_SHADOWS,
};
use crate::math::{evaluate_camera, evaluate_object_transform};
use crate::mesh::Vertex3d;
use crate::post::{PostProcessor, PostRenderInput, PostTargets};
use crate::scene::{
    compute_lightning_flash, select_active_lights, transform_aabb, GpuMesh, PreparedScene,
};
use crate::screen_fx::{ScreenFxPipeline, ScreenFxTargets, ScreenFxUniformsGpu};
use crate::vfx::SceneVfxPipeline;
use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use vstruc_core::Quality3dPreset;
use wgpu::util::DeviceExt;

const MAX_LIGHTS: usize = 32;
const MAX_SHADOW_PASSES: usize = MAX_CSM_CASCADES + MAX_LOCAL_SHADOWS + MAX_POINT_SHADOWS * 6;
const MAX_DRAWS_PER_FRAME: usize = 16384;
const MAX_JOINTS: usize = 1024;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FrameUniformsGpu {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    fog_color_density: [f32; 4],
    fog_params: [f32; 4],
    dir_light_vp: [[f32; 4]; 4],
    spot_light_vp: [[f32; 4]; 4],
    shadow_params: [f32; 4],
    extra_params: [f32; 4],
    extra_params2: [f32; 4],
    wind_params: [f32; 4],
    flow_params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct LightGpu {
    pos_type: [f32; 4],
    dir_range: [f32; 4],
    color_int: [f32; 4],
    spot_params: [f32; 4],
    area_u: [f32; 4],
    area_v: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct LightBufferGpu {
    lights: [LightGpu; MAX_LIGHTS],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ShadowDataUniformGpu {
    csm_vps: [[[f32; 4]; 4]; MAX_CSM_CASCADES],
    csm_splits: [f32; 4],
    csm_texel_world: [f32; 4],
    local_vps: [[[f32; 4]; 4]; MAX_LOCAL_SHADOWS],
    local_params: [[f32; 4]; MAX_LOCAL_SHADOWS],
    point_pos_near: [[f32; 4]; MAX_POINT_SHADOWS],
    point_far_rad: [[f32; 4]; MAX_POINT_SHADOWS],
    counts: [f32; 4],
    cam_fwd_pad: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ShadowLightUniformGpu {
    light_vp: [[f32; 4]; 4],
    wind_params: [f32; 4],
    time_pad: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GpuInstanceData {
    model: [[f32; 4]; 4],
    normal_mat: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ObjectUniformGpu {
    model: [[f32; 4]; 4],
    normal_mat: [[f32; 4]; 4],
    flags: [u32; 4],
    wind_sway: [f32; 4],
}

/// M14: Six-plane normalized camera view frustum extracted from wgpu RH perspective `view_proj` (z in [0..w]).
struct ViewFrustum {
    planes: [glam::Vec4; 6],
}

impl ViewFrustum {
    fn from_view_proj(vp: Mat4) -> Self {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);
        let raw = [
            r3 + r0, // left
            r3 - r0, // right
            r3 + r1, // bottom
            r3 - r1, // top
            r2,      // near (z >= 0)
            r3 - r2, // far  (z <= w)
        ];
        let mut planes = [glam::Vec4::ZERO; 6];
        for (i, p) in raw.into_iter().enumerate() {
            let len = p.truncate().length();
            planes[i] = if len > 1e-6 { p / len } else { p };
        }
        Self { planes }
    }

    #[inline]
    fn intersects_aabb(&self, mn: Vec3, mx: Vec3) -> bool {
        for p in &self.planes {
            let n = p.truncate();
            let pv = Vec3::new(
                if n.x >= 0.0 { mx.x } else { mn.x },
                if n.y >= 0.0 { mx.y } else { mn.y },
                if n.z >= 0.0 { mx.z } else { mn.z },
            );
            if n.dot(pv) + p.w < 0.0 {
                return false;
            }
        }
        true
    }
}

struct RenderTargetSet {
    width: u32,
    height: u32,
    msaa_samples: u32,
    budget: ShadowBudget,
    _hdr_msaa_tex: Option<wgpu::Texture>,
    hdr_msaa_view: Option<wgpu::TextureView>,
    _hdr_resolve_tex: wgpu::Texture,
    hdr_resolve_view: wgpu::TextureView,
    _nrm_msaa_tex: Option<wgpu::Texture>,
    nrm_msaa_view: Option<wgpu::TextureView>,
    nrm_resolve_tex: wgpu::Texture,
    nrm_resolve_view: wgpu::TextureView,
    _albedo_msaa_tex: Option<wgpu::Texture>,
    albedo_msaa_view: Option<wgpu::TextureView>,
    albedo_resolve_tex: wgpu::Texture,
    albedo_resolve_view: wgpu::TextureView,
    _depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    _dir_csm_tex: wgpu::Texture,
    dir_csm_array_view: wgpu::TextureView,
    dir_csm_layer_views: Vec<wgpu::TextureView>,
    _local_shadow_tex: wgpu::Texture,
    local_shadow_array_view: wgpu::TextureView,
    local_shadow_layer_views: Vec<wgpu::TextureView>,
    _point_shadow_tex: wgpu::Texture,
    point_shadow_array_view: wgpu::TextureView,
    point_shadow_layer_views: Vec<wgpu::TextureView>,
    glass_hdr_tex: wgpu::Texture,
    glass_hdr_view: wgpu::TextureView,
    _glass_depth_tex: wgpu::Texture,
    glass_depth_view: wgpu::TextureView,
    screen_fx_targets: ScreenFxTargets,
    post_targets: PostTargets,
}

impl RenderTargetSet {
    fn new(device: &wgpu::Device, width: u32, height: u32, quality: Quality3dPreset) -> Self {
        let msaa_samples = match quality {
            Quality3dPreset::Preview => 1,
            Quality3dPreset::Standard | Quality3dPreset::Cinema | Quality3dPreset::Reference => 4,
        };
        let budget = ShadowBudget::for_quality(quality);

        let hdr_resolve_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hdr-resolve"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let hdr_resolve_view = hdr_resolve_tex.create_view(&Default::default());

        let (hdr_msaa_tex, hdr_msaa_view) = if msaa_samples > 1 {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("hdr-msaa"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: msaa_samples,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (Some(t), Some(v))
        } else {
            (None, None)
        };

        let nrm_resolve_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gbuf-nrm-rough-resolve"),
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
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let nrm_resolve_view = nrm_resolve_tex.create_view(&Default::default());

        let (nrm_msaa_tex, nrm_msaa_view) = if msaa_samples > 1 {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("gbuf-nrm-rough-msaa"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: msaa_samples,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (Some(t), Some(v))
        } else {
            (None, None)
        };

        let albedo_resolve_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gbuf-albedo-resolve"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let albedo_resolve_view = albedo_resolve_tex.create_view(&Default::default());

        let (albedo_msaa_tex, albedo_msaa_view) = if msaa_samples > 1 {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("gbuf-albedo-msaa"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: msaa_samples,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (Some(t), Some(v))
        } else {
            (None, None)
        };

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("main-depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: msaa_samples,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());

        let make_shadow_array = |label: &str, size: u32, layers: u32| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: layers,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let array_view = t.create_view(&wgpu::TextureViewDescriptor {
                label: Some(label),
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_array_layer: 0,
                array_layer_count: Some(layers),
                ..Default::default()
            });
            let layer_views = (0..layers)
                .map(|layer| {
                    t.create_view(&wgpu::TextureViewDescriptor {
                        dimension: Some(wgpu::TextureViewDimension::D2),
                        base_array_layer: layer,
                        array_layer_count: Some(1),
                        ..Default::default()
                    })
                })
                .collect::<Vec<_>>();
            (t, array_view, layer_views)
        };
        let (dir_csm_tex, dir_csm_array_view, dir_csm_layer_views) = make_shadow_array(
            "m12-dir-csm-array",
            budget.csm_size,
            MAX_CSM_CASCADES as u32,
        );
        let (local_shadow_tex, local_shadow_array_view, local_shadow_layer_views) =
            make_shadow_array(
                "m12-local-shadow-array",
                budget.local_shadow_size,
                MAX_LOCAL_SHADOWS as u32,
            );
        let (point_shadow_tex, point_shadow_array_view, point_shadow_layer_views) =
            make_shadow_array(
                "m12-point-shadow-array",
                budget.point_shadow_size,
                (MAX_POINT_SHADOWS * 6) as u32,
            );
        let glass_hdr_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("m7-glass-hdr"),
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
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let glass_hdr_view = glass_hdr_tex.create_view(&Default::default());
        let glass_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("m7-glass-depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let glass_depth_view = glass_depth_tex.create_view(&Default::default());
        let screen_fx_targets = ScreenFxTargets::new(device, width, height);
        let post_targets = PostTargets::new(device, width, height);

        Self {
            width,
            height,
            msaa_samples,
            budget,
            _hdr_msaa_tex: hdr_msaa_tex,
            hdr_msaa_view,
            _hdr_resolve_tex: hdr_resolve_tex,
            hdr_resolve_view,
            _nrm_msaa_tex: nrm_msaa_tex,
            nrm_msaa_view,
            nrm_resolve_tex,
            nrm_resolve_view,
            _albedo_msaa_tex: albedo_msaa_tex,
            albedo_msaa_view,
            albedo_resolve_tex,
            albedo_resolve_view,
            _depth_tex: depth_tex,
            depth_view,
            _dir_csm_tex: dir_csm_tex,
            dir_csm_array_view,
            dir_csm_layer_views,
            _local_shadow_tex: local_shadow_tex,
            local_shadow_array_view,
            local_shadow_layer_views,
            _point_shadow_tex: point_shadow_tex,
            point_shadow_array_view,
            point_shadow_layer_views,
            glass_hdr_tex,
            glass_hdr_view,
            _glass_depth_tex: glass_depth_tex,
            glass_depth_view,
            screen_fx_targets,
            post_targets,
        }
    }
}

struct DrawCommand<'a> {
    mesh: &'a GpuMesh,
    material_index: usize,
    dynamic_offset: u32,
    instance_count: u32,
    cast_shadow: bool,
}

#[derive(Default)]
struct RasterPrevCamera {
    world_ptr: usize,
    width: u32,
    height: u32,
    time_sec: f32,
    view_proj: Mat4,
    valid: bool,
}

pub struct PbrRasterBackend {
    ctx: Arc<GpuContext>,
    pub mat_bgl: wgpu::BindGroupLayout,
    pub mat_sampler: wgpu::Sampler,
    frame_bgl: wgpu::BindGroupLayout,
    glass_frame_bgl: wgpu::BindGroupLayout,
    object_bgl: wgpu::BindGroupLayout,
    sky_bgl: wgpu::BindGroupLayout,
    shadow_light_bgl: wgpu::BindGroupLayout,
    pbr_pipe_1x: wgpu::RenderPipeline,
    pbr_pipe_4x: wgpu::RenderPipeline,
    glass_pipe: wgpu::RenderPipeline,
    sky_pipe_1x: wgpu::RenderPipeline,
    sky_pipe_4x: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    shadow_sampler: wgpu::Sampler,
    glass_lin_sampler: wgpu::Sampler,
    frame_ubuf: wgpu::Buffer,
    lights_ubuf: wgpu::Buffer,
    shadow_data_ubuf: wgpu::Buffer,
    ies_lut_ubuf: wgpu::Buffer,
    shadow_vp_slab_buf: wgpu::Buffer,
    shadow_vp_stride: u32,
    obj_slab_buf: wgpu::Buffer,
    obj_stride: u32,
    joint_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    instance_cap: usize,
    prev_cam: RasterPrevCamera,
    screen_fx: ScreenFxPipeline,
    vfx: SceneVfxPipeline,
    post: PostProcessor,
    targets: Option<RenderTargetSet>,
}

impl PbrRasterBackend {
    pub fn new(ctx: Arc<GpuContext>) -> Self {
        let device = &ctx.device;

        let pbr_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-pbr-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/pbr.wgsl").into()),
        });
        let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-sky-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/sky.wgsl").into()),
        });
        let shadow_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-shadow-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/shadow.wgsl").into()),
        });
        let glass_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-m7-glass-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/glass.wgsl").into()),
        });
        let glass_lin_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("m7-glass-lin-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let mat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("pbr-mat-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });

        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("pbr-shadow-cmp-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        // Group 0 (Frame + Lights + IBL + Shadows)
        let frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pbr-frame-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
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
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        // Group 1 (Object dynamic uniform + Skin joints + Morph deltas + Morph weights)
        let object_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pbr-object-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<ObjectUniformGpu>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        // Group 2 (PBR Material textures & factors)
        let mat_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pbr-mat-bgl"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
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

        let sky_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky-bgl"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let shadow_light_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow-light-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<ShadowLightUniformGpu>() as u64,
                    ),
                },
                count: None,
            }],
        });

        let pbr_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pbr-pipeline-layout"),
            bind_group_layouts: &[&frame_bgl, &object_bgl, &mat_bgl],
            push_constant_ranges: &[],
        });

        // M7: Forward Refractive Wet Glass Bind Group Layout & Pipeline
        let glass_frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("m7-glass-frame-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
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
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 13,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 14,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let glass_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("m7-glass-pipeline-layout"),
            bind_group_layouts: &[&glass_frame_bgl, &object_bgl, &mat_bgl],
            push_constant_ranges: &[],
        });
        let glass_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("m7-glass-pipeline"),
            layout: Some(&glass_layout),
            vertex: wgpu::VertexState {
                module: &glass_shader,
                entry_point: Some("vs_main"),
                buffers: &[Vertex3d::layout()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &glass_shader,
                entry_point: Some("fs_glass"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let make_pbr_pipe = |samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("pbr-pipeline"),
                layout: Some(&pbr_layout),
                vertex: wgpu::VertexState {
                    module: &pbr_shader,
                    entry_point: Some("vs_main"),
                    buffers: &[Vertex3d::layout()],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &pbr_shader,
                    entry_point: Some("fs_main"),
                    targets: &[
                        Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba16Float,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                        Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba16Float,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                        Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                    ],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview: None,
                cache: None,
            })
        };

        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky-pipeline-layout"),
            bind_group_layouts: &[&sky_bgl],
            push_constant_ranges: &[],
        });
        let make_sky_pipe = |samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sky-pipeline"),
                layout: Some(&sky_layout),
                vertex: wgpu::VertexState {
                    module: &sky_shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &sky_shader,
                    entry_point: Some("fs_main"),
                    targets: &[
                        Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba16Float,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                        Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba16Float,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                        Some(wgpu::ColorTargetState {
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        }),
                    ],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: false,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview: None,
                cache: None,
            })
        };

        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow-pipeline-layout"),
            bind_group_layouts: &[&shadow_light_bgl, &object_bgl],
            push_constant_ranges: &[],
        });
        let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow-pipeline"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_main"),
                buffers: &[Vertex3d::layout()],
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 3,
                    slope_scale: 3.0,
                    clamp: 0.015,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let frame_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame-ubuf"),
            size: std::mem::size_of::<FrameUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lights_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lights-ubuf"),
            size: std::mem::size_of::<LightBufferGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_data_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("m12-shadow-data-ubuf"),
            size: std::mem::size_of::<ShadowDataUniformGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ies_lut_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("m12-ies-lut-ubuf"),
            size: std::mem::size_of::<IesLutBufferGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let min_align = device.limits().min_uniform_buffer_offset_alignment.max(256);
        let shadow_vp_size = std::mem::size_of::<ShadowLightUniformGpu>() as u32;
        let shadow_vp_stride = shadow_vp_size.div_ceil(min_align) * min_align;
        let shadow_vp_slab_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("m12-shadow-vp-slab"),
            size: (shadow_vp_stride as u64) * (MAX_SHADOW_PASSES as u64),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let obj_size = std::mem::size_of::<ObjectUniformGpu>() as u32;
        let obj_stride = obj_size.div_ceil(min_align) * min_align;
        let obj_slab_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("object-dynamic-slab"),
            size: (obj_stride as u64) * (MAX_DRAWS_PER_FRAME as u64),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let init_joints = vec![Mat4::IDENTITY.to_cols_array_2d(); MAX_JOINTS];
        let joint_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("skin-joints-buf"),
            contents: bytemuck::cast_slice(&init_joints),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let init_inst_cap = 32768usize;
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("m14-instance-mats-buf"),
            size: (init_inst_cap * std::mem::size_of::<GpuInstanceData>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let pbr_pipe_1x = make_pbr_pipe(1);
        let pbr_pipe_4x = make_pbr_pipe(4);
        let sky_pipe_1x = make_sky_pipe(1);
        let sky_pipe_4x = make_sky_pipe(4);
        let screen_fx = ScreenFxPipeline::new(&ctx);
        let vfx = SceneVfxPipeline::new(&ctx);
        let post = PostProcessor::new(&ctx);

        Self {
            ctx,
            mat_bgl,
            mat_sampler,
            frame_bgl,
            glass_frame_bgl,
            object_bgl,
            sky_bgl,
            shadow_light_bgl,
            pbr_pipe_1x,
            pbr_pipe_4x,
            glass_pipe,
            sky_pipe_1x,
            sky_pipe_4x,
            shadow_pipe,
            shadow_sampler,
            glass_lin_sampler,
            frame_ubuf,
            lights_ubuf,
            shadow_data_ubuf,
            ies_lut_ubuf,
            shadow_vp_slab_buf,
            shadow_vp_stride,
            obj_slab_buf,
            obj_stride,
            joint_buf,
            instance_buf,
            instance_cap: init_inst_cap,
            prev_cam: RasterPrevCamera::default(),
            screen_fx,
            vfx,
            post,
            targets: None,
        }
    }

    pub fn reset_history(&mut self) {
        self.prev_cam.valid = false;
    }

    fn ensure_targets(&mut self, width: u32, height: u32, quality: Quality3dPreset) {
        let want_msaa = match quality {
            Quality3dPreset::Preview => 1,
            Quality3dPreset::Standard | Quality3dPreset::Cinema | Quality3dPreset::Reference => 4,
        };
        let want_budget = ShadowBudget::for_quality(quality);
        let needs_rebuild = match &self.targets {
            Some(t) => {
                t.width != width
                    || t.height != height
                    || t.msaa_samples != want_msaa
                    || t.budget != want_budget
            }
            None => true,
        };
        if needs_rebuild {
            self.targets = Some(RenderTargetSet::new(
                &self.ctx.device,
                width,
                height,
                quality,
            ));
        }
    }
}

impl PbrRasterBackend {
    fn render_internal(
        &mut self,
        scene: &PreparedScene,
        req: FrameRenderRequest,
        diag: Option<&FrameDiagnosticRequest>,
    ) -> Result<FrameDiagnosticOutput> {
        let t_total = Instant::now();
        let t_submit_begin = Instant::now();
        let quality = req.quality_override.unwrap_or(scene.spec.quality);
        self.ensure_targets(req.width, req.height, quality);
        let targets = self.targets.as_ref().expect("targets initialized");
        let device = &self.ctx.device;
        let queue = &self.ctx.queue;
        let mut timing = scene.prepare_timing();

        let aspect = req.width as f32 / req.height.max(1) as f32;
        let cam = evaluate_camera(
            &scene.spec.camera,
            req.progress,
            req.time_sec,
            aspect,
            scene.spec.seed,
        );

        // 1. M12 Physical Photometry, IES Packing & Budgeted Multi-Light Shadow Allocation
        let cam_fwd = (cam.target - cam.pos).normalize_or(Vec3::NEG_Z);
        let active_lights = select_active_lights(&scene.lights, cam.pos, cam_fwd, MAX_LIGHTS);
        let light_count = active_lights.len().min(MAX_LIGHTS);
        let lightning_flash = compute_lightning_flash(
            req.time_sec,
            scene.spec.environment.lightning_intensity,
            scene.spec.environment.lightning_seed,
        );

        let mut ies_packer = IesTablePacker::new();
        let mut resolved_lights: Vec<_> = active_lights
            .iter()
            .take(MAX_LIGHTS)
            .enumerate()
            .map(|(li, l)| {
                resolve_light(
                    l,
                    li,
                    req.progress,
                    req.time_sec,
                    lightning_flash,
                    &scene.base_dir,
                    &mut ies_packer,
                )
            })
            .collect();
        let alloc = assign_shadow_slots(&mut resolved_lights, cam.pos, cam_fwd, targets.budget);
        let ies_gpu = ies_packer.build_gpu_buffer();

        let mut shadow_data = ShadowDataUniformGpu {
            csm_vps: [Mat4::IDENTITY.to_cols_array_2d(); MAX_CSM_CASCADES],
            csm_splits: [10.0, 28.0, 64.0, targets.budget.csm_cascades as f32],
            csm_texel_world: [0.02, 0.04, 0.08, 0.0046],
            local_vps: [Mat4::IDENTITY.to_cols_array_2d(); MAX_LOCAL_SHADOWS],
            local_params: [[
                1.0 / targets.budget.local_shadow_size.max(64) as f32,
                2.0,
                0.0,
                24.0,
            ]; MAX_LOCAL_SHADOWS],
            point_pos_near: [[0.0, 0.0, 0.0, 0.08]; MAX_POINT_SHADOWS],
            point_far_rad: [[
                12.0,
                0.05,
                1.0 / targets.budget.point_shadow_size.max(64) as f32,
                0.0,
            ]; MAX_POINT_SHADOWS],
            counts: [
                0.0,
                alloc.local_light_indices.len() as f32,
                alloc.point_light_indices.len() as f32,
                1.0 / targets.budget.csm_size.max(64) as f32,
            ],
            cam_fwd_pad: [cam_fwd.x, cam_fwd.y, cam_fwd.z, 0.0],
        };

        let wind_dir_raw = glam::Vec2::new(
            scene.spec.environment.wind_direction[0],
            scene.spec.environment.wind_direction[2],
        );
        let wind_dir = if wind_dir_raw.length_squared() > 1e-6 {
            wind_dir_raw.normalize()
        } else {
            glam::Vec2::X
        };
        let wind_params = [
            wind_dir.x,
            wind_dir.y,
            scene.spec.environment.wind_speed.max(0.0),
            scene.spec.environment.wind_gust.clamp(0.0, 1.5),
        ];
        let flow_params = [
            scene.spec.environment.water_current[0],
            scene.spec.environment.water_current[1],
            scene.spec.environment.fog_flow_speed.max(0.0),
            0.0,
        ];

        let mut shadow_pass_jobs: Vec<(&wgpu::TextureView, u32)> = Vec::new();
        let mut shadow_vp_slab = Vec::new();
        let svp_stride = self.shadow_vp_stride as usize;
        let mut push_shadow_vp = |vp: Mat4| -> u32 {
            let idx = shadow_vp_slab.len() / svp_stride;
            let off = (idx * svp_stride) as u32;
            let start = shadow_vp_slab.len();
            shadow_vp_slab.resize(start + svp_stride, 0u8);
            let u = ShadowLightUniformGpu {
                light_vp: vp.to_cols_array_2d(),
                wind_params,
                time_pad: [req.time_sec, 0.0, 0.0, 0.0],
            };
            let raw = bytemuck::bytes_of(&u);
            shadow_vp_slab[start..start + raw.len()].copy_from_slice(raw);
            off
        };

        let mut dir_light_vp = Mat4::IDENTITY;
        let mut has_dir_shadow = false;
        if let Some(dir_idx) = alloc.dir_csm_light_idx {
            let rl = &resolved_lights[dir_idx];
            let r = scene
                .spec
                .dynamic_shadow_radius
                .unwrap_or(scene.scene_radius)
                .clamp(12.0, 64.0);
            let csm = compute_csm_cascades(
                &cam,
                aspect,
                rl.dir,
                r,
                targets.budget.csm_size,
                targets.budget.csm_cascades,
                rl.angular_radius_rad,
            );
            has_dir_shadow = true;
            shadow_data.counts[0] = 1.0;
            shadow_data.csm_splits = csm.split_depths;
            shadow_data.csm_texel_world = csm.texel_world_sizes;
            dir_light_vp = csm.light_vps[0];
            for c in 0..csm.count {
                shadow_data.csm_vps[c] = csm.light_vps[c].to_cols_array_2d();
                let off = push_shadow_vp(csm.light_vps[c]);
                shadow_pass_jobs.push((&targets.dir_csm_layer_views[c], off));
            }
        }

        let mut spot_light_vp = Mat4::IDENTITY;
        let mut has_spot_shadow = false;
        let mut spot_light_idx = -1.0f32;
        for (slot, &li) in alloc.local_light_indices.iter().enumerate() {
            let rl = &resolved_lights[li];
            let vp = local_light_shadow_vp(rl);
            if slot == 0 {
                spot_light_vp = vp;
                has_spot_shadow = true;
                spot_light_idx = li as f32;
            }
            let is_area = if rl.kind == ResolvedLightKind::AreaRect {
                1.0
            } else {
                0.0
            };
            let softness = if rl.kind == ResolvedLightKind::AreaRect {
                (rl.width * rl.height).sqrt().clamp(1.2, 4.0) * 1.65
            } else {
                (1.6 + rl.radius_m * 10.0).clamp(1.6, 4.2)
            };
            shadow_data.local_vps[slot] = vp.to_cols_array_2d();
            shadow_data.local_params[slot] = [
                1.0 / targets.budget.local_shadow_size.max(64) as f32,
                softness,
                is_area,
                rl.range,
            ];
            let off = push_shadow_vp(vp);
            shadow_pass_jobs.push((&targets.local_shadow_layer_views[slot], off));
        }

        for (slot, &li) in alloc.point_light_indices.iter().enumerate() {
            let rl = &resolved_lights[li];
            let near = rl.radius_m.clamp(0.025, 0.20);
            let far = rl.range.max(near + 1.0);
            shadow_data.point_pos_near[slot] = [rl.pos.x, rl.pos.y, rl.pos.z, near];
            shadow_data.point_far_rad[slot] = [
                far,
                rl.radius_m,
                1.0 / targets.budget.point_shadow_size.max(64) as f32,
                1.0,
            ];
            for face in 0..6 {
                let vp = point_face_view_proj(rl.pos, near, far, face);
                let off = push_shadow_vp(vp);
                shadow_pass_jobs.push((&targets.point_shadow_layer_views[slot * 6 + face], off));
            }
        }

        let mut gpu_lights = [LightGpu {
            pos_type: [0.0; 4],
            dir_range: [0.0; 4],
            color_int: [0.0; 4],
            spot_params: [0.0, 0.0, -1.0, -1.0],
            area_u: [0.0; 4],
            area_v: [0.0; 4],
        }; MAX_LIGHTS];
        for (li, rl) in resolved_lights.iter().take(MAX_LIGHTS).enumerate() {
            let shadow_slot = match alloc.assignments[li] {
                ShadowAssignment::None => -1.0,
                ShadowAssignment::DirCsm => 0.0,
                ShadowAssignment::LocalAtlas(s) => (s + 1) as f32,
                ShadowAssignment::PointCube(s) => (100 + s) as f32,
            };
            let kind_f = match rl.kind {
                ResolvedLightKind::Directional => 0.0,
                ResolvedLightKind::Point => 1.0,
                ResolvedLightKind::Spot => 2.0,
                ResolvedLightKind::AreaRect => 3.0,
            };
            let (area_u, area_v) = match rl.kind {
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
                ),
                ResolvedLightKind::Directional => {
                    ([rl.angular_radius_rad, 0.0, 0.0, 0.0], [0.0; 4])
                }
                ResolvedLightKind::Point | ResolvedLightKind::Spot => (
                    [
                        rl.radius_m,
                        if rl.use_physical_falloff { 1.0 } else { 0.0 },
                        0.0,
                        0.0,
                    ],
                    [0.0; 4],
                ),
            };
            gpu_lights[li] = LightGpu {
                pos_type: [rl.pos.x, rl.pos.y, rl.pos.z, kind_f],
                dir_range: [rl.dir.x, rl.dir.y, rl.dir.z, rl.range],
                color_int: [
                    rl.linear_color[0],
                    rl.linear_color[1],
                    rl.linear_color[2],
                    rl.scene_intensity,
                ],
                spot_params: [rl.cos_inner, rl.cos_outer, shadow_slot, rl.ies_slot as f32],
                area_u,
                area_v,
            };
        }

        let eff_ripples = if scene.spec.environment.rain_ripples > 0.001 {
            scene.spec.environment.rain_ripples
        } else {
            scene.spec.environment.rain_intensity * 0.85
        };
        let frame_u = FrameUniformsGpu {
            view_proj: cam.view_proj.to_cols_array_2d(),
            inv_view_proj: cam.inv_view_proj.to_cols_array_2d(),
            camera_pos: [cam.pos.x, cam.pos.y, cam.pos.z, req.time_sec],
            fog_color_density: [
                scene.spec.environment.fog_color[0],
                scene.spec.environment.fog_color[1],
                scene.spec.environment.fog_color[2],
                scene.spec.environment.fog_density,
            ],
            fog_params: [
                scene.spec.environment.fog_height_falloff,
                scene.spec.environment.ibl_intensity,
                light_count as f32,
                if has_dir_shadow { 1.0 } else { 0.0 },
            ],
            dir_light_vp: dir_light_vp.to_cols_array_2d(),
            spot_light_vp: spot_light_vp.to_cols_array_2d(),
            shadow_params: [
                1.0 / targets.budget.csm_size as f32,
                1.0 / targets.budget.local_shadow_size as f32,
                if has_spot_shadow { 1.0 } else { 0.0 },
                spot_light_idx,
            ],
            extra_params: [
                eff_ripples,
                scene.spec.environment.starfield_intensity,
                scene.spec.environment.aurora_intensity,
                lightning_flash,
            ],
            extra_params2: [
                scene.spec.environment.rain_intensity,
                req.width as f32,
                req.height as f32,
                1.0,
            ],
            wind_params,
            flow_params,
        };
        queue.write_buffer(&self.frame_ubuf, 0, bytemuck::bytes_of(&frame_u));
        queue.write_buffer(
            &self.lights_ubuf,
            0,
            bytemuck::bytes_of(&LightBufferGpu { lights: gpu_lights }),
        );
        queue.write_buffer(&self.shadow_data_ubuf, 0, bytemuck::bytes_of(&shadow_data));
        queue.write_buffer(&self.ies_lut_ubuf, 0, bytemuck::bytes_of(&ies_gpu));
        if !shadow_vp_slab.is_empty() {
            queue.write_buffer(&self.shadow_vp_slab_buf, 0, &shadow_vp_slab);
        }

        // 2. M14 Large-World Culling (Spatial Chunks + 6-Plane Frustum + Distance LOD + Screen-Size)
        //    + Hardware GPU Instancing + Skin Joint Palette + Morph Weights
        let frustum = ViewFrustum::from_view_proj(cam.view_proj);
        let focal_px = (req.height.max(1) as f32 * 0.5) / (cam.fov_y_rad * 0.5).tan().max(1e-4);

        let mut main_draws: Vec<DrawCommand<'_>> = Vec::new();
        let mut shadow_draws: Vec<DrawCommand<'_>> = Vec::new();
        let mut instance_data: Vec<GpuInstanceData> = Vec::with_capacity(256);
        let mut obj_slab_bytes = Vec::new();
        let mut joint_palette: Vec<[[f32; 4]; 4]> = vec![Mat4::IDENTITY.to_cols_array_2d()];
        let stride = self.obj_stride as usize;

        let mut instances_total = 0u32;
        let mut instances_visible = 0u32;
        let mut culled_frustum = 0u32;
        let mut culled_distance_lod = 0u32;
        let mut culled_screen_size = 0u32;

        let mut push_obj_uniform = |model: Mat4,
                                    flag0: u32,
                                    flag1: u32,
                                    morph_count: u32,
                                    vertex_count: u32,
                                    wind_sway: [f32; 4]|
         -> Option<u32> {
            let draw_idx = obj_slab_bytes.len() / stride;
            if draw_idx >= MAX_DRAWS_PER_FRAME {
                return None;
            }
            let offset = (draw_idx * stride) as u32;
            let normal_mat = model.inverse().transpose();
            let u = ObjectUniformGpu {
                model: model.to_cols_array_2d(),
                normal_mat: normal_mat.to_cols_array_2d(),
                flags: [flag0, flag1, morph_count, vertex_count],
                wind_sway,
            };
            let start = obj_slab_bytes.len();
            obj_slab_bytes.resize(start + stride, 0u8);
            let raw = bytemuck::bytes_of(&u);
            obj_slab_bytes[start..start + raw.len()].copy_from_slice(raw);
            Some(offset)
        };

        let sway_to_vec4 = |opts: &vstruc_core::ObjectWorld3dSpec| -> [f32; 4] {
            if let Some(w) = &opts.wind_sway {
                [
                    w.amplitude_m,
                    w.frequency_hz,
                    w.stiffness,
                    w.height_exponent,
                ]
            } else {
                [0.0; 4]
            }
        };

        let check_lod_dist = |dist: f32, opts: &vstruc_core::ObjectWorld3dSpec| -> bool {
            if let Some(mn) = opts.min_distance_m {
                if dist < mn {
                    return false;
                }
            }
            if let Some(mx) = opts.max_distance_m {
                if dist > mx {
                    return false;
                }
            }
            true
        };

        let check_screen_size =
            |dist: f32, radius: f32, opts: &vstruc_core::ObjectWorld3dSpec| -> bool {
                if let Some(min_px) = opts.min_screen_px {
                    if min_px > 0.0 {
                        let proj_px = (2.0 * radius * focal_px) / dist.max(0.25);
                        if proj_px < min_px {
                            return false;
                        }
                    }
                }
                true
            };

        // Static & hardware-instanced items (shared world + shot-local extras)
        for item in scene.all_static_items() {
            let sway_vec = sway_to_vec4(&item.world_opts);
            let aabb_pad = Vec3::splat(if sway_vec[0] > 0.001 {
                sway_vec[0] * 3.0 + 0.25
            } else {
                0.05
            });

            if item.instances.is_empty() {
                instances_total += 1;
                let mut model = if let Some(m) = item.base_matrix {
                    m
                } else {
                    evaluate_object_transform(
                        item.base_pos,
                        item.base_rot_deg,
                        item.base_scale,
                        &item.keyframes,
                        req.progress,
                    )
                };
                if item.rain_fall_speed > 0.01 {
                    let mut col = model.w_axis;
                    let y_wrap = (col.y - req.time_sec * item.rain_fall_speed).rem_euclid(9.0);
                    col.y = y_wrap;
                    model.w_axis = col;
                }
                let (wmin, wmax) = transform_aabb(item.mesh.aabb_min, item.mesh.aabb_max, model);
                let center = (wmin + wmax) * 0.5;
                let radius = ((wmax - wmin) * 0.5).length().max(0.05);
                let dist = (center - cam.pos).length();
                if !check_lod_dist(dist, &item.world_opts) {
                    culled_distance_lod += 1;
                    continue;
                }
                let in_frustum = frustum.intersects_aabb(wmin - aabb_pad, wmax + aabb_pad);
                let pass_screen = in_frustum && check_screen_size(dist, radius, &item.world_opts);
                if !in_frustum {
                    culled_frustum += 1;
                } else if !pass_screen {
                    culled_screen_size += 1;
                }
                if pass_screen || item.cast_shadow {
                    if let Some(off) =
                        push_obj_uniform(model, 0, 0, 0, item.mesh.vertex_count, sway_vec)
                    {
                        if pass_screen {
                            instances_visible += 1;
                            main_draws.push(DrawCommand {
                                mesh: &item.mesh,
                                material_index: item.material_index,
                                dynamic_offset: off,
                                instance_count: 1,
                                cast_shadow: item.cast_shadow,
                            });
                        }
                        if item.cast_shadow {
                            shadow_draws.push(DrawCommand {
                                mesh: &item.mesh,
                                material_index: item.material_index,
                                dynamic_offset: off,
                                instance_count: 1,
                                cast_shadow: true,
                            });
                        }
                    }
                }
            } else {
                // M14 True Hardware GPU Instancing with 16m Spatial Chunk + Frustum + LOD + Screen-Size Culling!
                let n_inst = item.instances.len();
                instances_total += n_inst as u32;
                let main_base = instance_data.len() as u32;
                let mut main_count = 0u32;

                if !item.spatial_chunks.is_empty() {
                    for chunk in &item.spatial_chunks {
                        if !frustum
                            .intersects_aabb(chunk.aabb_min - aabb_pad, chunk.aabb_max + aabb_pad)
                        {
                            culled_frustum += chunk.instance_indices.len() as u32;
                            continue;
                        }
                        for &ii in &chunk.instance_indices {
                            let m = item.instances[ii as usize];
                            let (wmin, wmax) =
                                transform_aabb(item.mesh.aabb_min, item.mesh.aabb_max, m);
                            let center = (wmin + wmax) * 0.5;
                            let radius = ((wmax - wmin) * 0.5).length().max(0.05);
                            let dist = (center - cam.pos).length();
                            if !check_lod_dist(dist, &item.world_opts) {
                                culled_distance_lod += 1;
                                continue;
                            }
                            if !frustum.intersects_aabb(wmin - aabb_pad, wmax + aabb_pad) {
                                culled_frustum += 1;
                                continue;
                            }
                            if !check_screen_size(dist, radius, &item.world_opts) {
                                culled_screen_size += 1;
                                continue;
                            }
                            if instance_data.len() < self.instance_cap {
                                instance_data.push(GpuInstanceData {
                                    model: m.to_cols_array_2d(),
                                    normal_mat: m.inverse().transpose().to_cols_array_2d(),
                                });
                                main_count += 1;
                            }
                        }
                    }
                } else {
                    for &m in &item.instances {
                        let (wmin, wmax) =
                            transform_aabb(item.mesh.aabb_min, item.mesh.aabb_max, m);
                        let center = (wmin + wmax) * 0.5;
                        let radius = ((wmax - wmin) * 0.5).length().max(0.05);
                        let dist = (center - cam.pos).length();
                        if !check_lod_dist(dist, &item.world_opts) {
                            culled_distance_lod += 1;
                            continue;
                        }
                        if !frustum.intersects_aabb(wmin - aabb_pad, wmax + aabb_pad) {
                            culled_frustum += 1;
                            continue;
                        }
                        if !check_screen_size(dist, radius, &item.world_opts) {
                            culled_screen_size += 1;
                            continue;
                        }
                        if instance_data.len() < self.instance_cap {
                            instance_data.push(GpuInstanceData {
                                model: m.to_cols_array_2d(),
                                normal_mat: m.inverse().transpose().to_cols_array_2d(),
                            });
                            main_count += 1;
                        }
                    }
                }

                if main_count > 0 {
                    instances_visible += main_count;
                    if let Some(off) = push_obj_uniform(
                        Mat4::IDENTITY,
                        main_base,
                        2u32, // bit 1: use_instancing
                        0,
                        item.mesh.vertex_count,
                        sway_vec,
                    ) {
                        main_draws.push(DrawCommand {
                            mesh: &item.mesh,
                            material_index: item.material_index,
                            dynamic_offset: off,
                            instance_count: main_count,
                            cast_shadow: item.cast_shadow,
                        });
                    }
                }

                // Shadow pass batch for instanced casters (distance-LOD filtered, NOT frustum culled so off-screen trees still cast shadows!)
                if item.cast_shadow {
                    let shad_base = instance_data.len() as u32;
                    let mut shad_count = 0u32;
                    for &m in &item.instances {
                        let center = m.w_axis.truncate();
                        let dist = (center - cam.pos).length();
                        if dist > 95.0 || !check_lod_dist(dist, &item.world_opts) {
                            continue;
                        }
                        if instance_data.len() < self.instance_cap {
                            instance_data.push(GpuInstanceData {
                                model: m.to_cols_array_2d(),
                                normal_mat: m.inverse().transpose().to_cols_array_2d(),
                            });
                            shad_count += 1;
                        }
                    }
                    if shad_count > 0 {
                        if let Some(off) = push_obj_uniform(
                            Mat4::IDENTITY,
                            shad_base,
                            2u32,
                            0,
                            item.mesh.vertex_count,
                            sway_vec,
                        ) {
                            shadow_draws.push(DrawCommand {
                                mesh: &item.mesh,
                                material_index: item.material_index,
                                dynamic_offset: off,
                                instance_count: shad_count,
                                cast_shadow: true,
                            });
                        }
                    }
                }
            }
        }

        // Imported glTF / .glb objects (shared world + shot-local extras, with skinning, morph targets, instancing & culling)
        for go in scene.all_gltf_objects() {
            let sway_vec = sway_to_vec4(&go.world_opts);
            let aabb_pad = Vec3::splat(if sway_vec[0] > 0.001 {
                sway_vec[0] * 3.0 + 0.25
            } else {
                0.05
            });
            let (clip_name, anim_time, loop_anim) = if let Some(a) = &go.animation {
                (
                    a.clip_name.as_deref(),
                    a.start_sec + req.time_sec * a.speed,
                    a.loop_anim,
                )
            } else {
                (None, req.time_sec, true)
            };
            let (node_worlds, skin_mats, anim_morphs) =
                go.asset.evaluate_pose(clip_name, anim_time, loop_anim);

            // Upload skin joint matrices into shared palette
            let mut skin_offsets = Vec::with_capacity(skin_mats.len());
            for mats in &skin_mats {
                let base_off = joint_palette.len();
                if base_off + mats.len() <= MAX_JOINTS {
                    for m in mats {
                        joint_palette.push(m.to_cols_array_2d());
                    }
                    skin_offsets.push(Some(base_off as u32));
                } else {
                    skin_offsets.push(None);
                }
            }

            if go.instances.is_empty() {
                let root_model = evaluate_object_transform(
                    go.base_pos,
                    go.base_rot_deg,
                    go.base_scale,
                    &go.keyframes,
                    req.progress,
                );
                for prim in &go.primitives {
                    instances_total += 1;
                    let node_world = node_worlds
                        .get(prim.node_index)
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    let (model, skin_off, use_skin) = if let Some(si) = prim.skin_index {
                        if let Some(Some(off)) = skin_offsets.get(si) {
                            (root_model, *off, 1u32)
                        } else {
                            (root_model * node_world, 0, 0)
                        }
                    } else {
                        (root_model * node_world, 0, 0)
                    };

                    let m_count = prim.mesh.morph_target_names.len();
                    if m_count > 0 {
                        let mut weights = vec![0.0f32; m_count];
                        for (i, w) in prim.default_morph_weights.iter().take(m_count).enumerate() {
                            weights[i] = *w;
                        }
                        if let Some(am) = anim_morphs.get(&prim.node_index) {
                            for (i, w) in am.iter().take(m_count).enumerate() {
                                weights[i] = *w;
                            }
                        }
                        for track in &go.blendshapes {
                            if let Some(idx) = prim
                                .mesh
                                .morph_target_names
                                .iter()
                                .position(|n| n == &track.name)
                            {
                                weights[idx] = track.start_weight
                                    + (track.end_weight - track.start_weight) * req.progress;
                            }
                        }
                        queue.write_buffer(
                            &prim.mesh.morph_weights_buf,
                            0,
                            bytemuck::cast_slice(&weights),
                        );
                    }

                    // For rigid (non-skinned) glTF primitives, apply LOD / frustum / screen-size culling cleanly
                    let (pass_lod, pass_main) = if use_skin == 0 {
                        let (wmin, wmax) =
                            transform_aabb(prim.mesh.aabb_min, prim.mesh.aabb_max, model);
                        let center = (wmin + wmax) * 0.5;
                        let radius = ((wmax - wmin) * 0.5).length().max(0.05);
                        let dist = (center - cam.pos).length();
                        if !check_lod_dist(dist, &go.world_opts) {
                            culled_distance_lod += 1;
                            (false, false)
                        } else if !frustum.intersects_aabb(wmin - aabb_pad, wmax + aabb_pad) {
                            culled_frustum += 1;
                            (true, false)
                        } else if !check_screen_size(dist, radius, &go.world_opts) {
                            culled_screen_size += 1;
                            (true, false)
                        } else {
                            (true, true)
                        }
                    } else {
                        (true, true)
                    };

                    if !pass_lod {
                        continue;
                    }
                    if pass_main || go.cast_shadow {
                        if let Some(off) = push_obj_uniform(
                            model,
                            skin_off,
                            use_skin,
                            m_count as u32,
                            prim.mesh.vertex_count,
                            sway_vec,
                        ) {
                            if pass_main {
                                instances_visible += 1;
                                main_draws.push(DrawCommand {
                                    mesh: &prim.mesh,
                                    material_index: prim.material_index,
                                    dynamic_offset: off,
                                    instance_count: 1,
                                    cast_shadow: go.cast_shadow,
                                });
                            }
                            if go.cast_shadow {
                                shadow_draws.push(DrawCommand {
                                    mesh: &prim.mesh,
                                    material_index: prim.material_index,
                                    dynamic_offset: off,
                                    instance_count: 1,
                                    cast_shadow: true,
                                });
                            }
                        }
                    }
                }
            } else {
                // Hardware-instanced glTF asset
                for prim in &go.primitives {
                    let node_world = node_worlds
                        .get(prim.node_index)
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    instances_total += go.instances.len() as u32;
                    let main_base = instance_data.len() as u32;
                    let mut main_count = 0u32;
                    for &root_m in &go.instances {
                        let m = root_m * node_world;
                        let (wmin, wmax) =
                            transform_aabb(prim.mesh.aabb_min, prim.mesh.aabb_max, m);
                        let center = (wmin + wmax) * 0.5;
                        let radius = ((wmax - wmin) * 0.5).length().max(0.05);
                        let dist = (center - cam.pos).length();
                        if !check_lod_dist(dist, &go.world_opts) {
                            culled_distance_lod += 1;
                            continue;
                        }
                        if !frustum.intersects_aabb(wmin - aabb_pad, wmax + aabb_pad) {
                            culled_frustum += 1;
                            continue;
                        }
                        if !check_screen_size(dist, radius, &go.world_opts) {
                            culled_screen_size += 1;
                            continue;
                        }
                        if instance_data.len() < self.instance_cap {
                            instance_data.push(GpuInstanceData {
                                model: m.to_cols_array_2d(),
                                normal_mat: m.inverse().transpose().to_cols_array_2d(),
                            });
                            main_count += 1;
                        }
                    }
                    if main_count > 0 {
                        instances_visible += main_count;
                        if let Some(off) = push_obj_uniform(
                            Mat4::IDENTITY,
                            main_base,
                            2u32,
                            0,
                            prim.mesh.vertex_count,
                            sway_vec,
                        ) {
                            main_draws.push(DrawCommand {
                                mesh: &prim.mesh,
                                material_index: prim.material_index,
                                dynamic_offset: off,
                                instance_count: main_count,
                                cast_shadow: go.cast_shadow,
                            });
                        }
                    }
                    if go.cast_shadow {
                        let shad_base = instance_data.len() as u32;
                        let mut shad_count = 0u32;
                        for &root_m in &go.instances {
                            let m = root_m * node_world;
                            let dist = (m.w_axis.truncate() - cam.pos).length();
                            if dist > 95.0 || !check_lod_dist(dist, &go.world_opts) {
                                continue;
                            }
                            if instance_data.len() < self.instance_cap {
                                instance_data.push(GpuInstanceData {
                                    model: m.to_cols_array_2d(),
                                    normal_mat: m.inverse().transpose().to_cols_array_2d(),
                                });
                                shad_count += 1;
                            }
                        }
                        if shad_count > 0 {
                            if let Some(off) = push_obj_uniform(
                                Mat4::IDENTITY,
                                shad_base,
                                2u32,
                                0,
                                prim.mesh.vertex_count,
                                sway_vec,
                            ) {
                                shadow_draws.push(DrawCommand {
                                    mesh: &prim.mesh,
                                    material_index: prim.material_index,
                                    dynamic_offset: off,
                                    instance_count: shad_count,
                                    cast_shadow: true,
                                });
                            }
                        }
                    }
                }
            }
        }

        if !obj_slab_bytes.is_empty() {
            queue.write_buffer(&self.obj_slab_buf, 0, &obj_slab_bytes);
        }
        queue.write_buffer(&self.joint_buf, 0, bytemuck::cast_slice(&joint_palette));
        if !instance_data.is_empty() {
            queue.write_buffer(&self.instance_buf, 0, bytemuck::cast_slice(&instance_data));
        }

        timing.draw_calls = main_draws.len() as u32;
        timing.instances_total = instances_total;
        timing.instances_visible = instances_visible;
        timing.culled_frustum = culled_frustum;
        timing.culled_distance_lod = culled_distance_lod;
        timing.culled_screen_size = culled_screen_size;

        // 3. Build per-frame bind groups
        let frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pbr-frame-bg"),
            layout: &self.frame_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.frame_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.lights_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&scene.ibl().irradiance_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&scene.ibl().prefilter_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&scene.ibl().brdf_lut_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&scene.ibl().sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&targets.dir_csm_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&targets.local_shadow_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::TextureView(&targets.point_shadow_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: self.shadow_data_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: self.ies_lut_ubuf.as_entire_binding(),
                },
            ],
        });

        let sky_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky-bg"),
            layout: &self.sky_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.frame_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&scene.ibl().env_cube_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&scene.ibl().sampler),
                },
            ],
        });

        let shadow_slab_bg =
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("m12-shadow-slab-bg"),
                layout: &self.shadow_light_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.shadow_vp_slab_buf,
                        offset: 0,
                        size: wgpu::BufferSize::new(
                            std::mem::size_of::<ShadowLightUniformGpu>() as u64
                        ),
                    }),
                }],
            });

        let make_obj_bg = |d: &DrawCommand<'_>| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("obj-bg"),
                layout: &self.object_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.obj_slab_buf,
                            offset: 0,
                            size: wgpu::BufferSize::new(
                                std::mem::size_of::<ObjectUniformGpu>() as u64
                            ),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.joint_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: d.mesh.morph_deltas_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: d.mesh.morph_weights_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: self.instance_buf.as_entire_binding(),
                    },
                ],
            })
        };
        let main_obj_bgs: Vec<wgpu::BindGroup> = main_draws.iter().map(&make_obj_bg).collect();
        let shadow_obj_bgs: Vec<wgpu::BindGroup> = shadow_draws.iter().map(&make_obj_bg).collect();

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("render3d-frame-encoder"),
        });

        // 4 & 5. M12 Budgeted Multi-Shadow Passes (3-Cascade CSM + Multi-Spot/Area Atlas + 6-Face Point Cubes)
        {
            let max_mat_idx = scene.material_count().saturating_sub(1);
            for (depth_view, dyn_off) in &shadow_pass_jobs {
                let mut spass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("m12-shadow-layer-pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                spass.set_pipeline(&self.shadow_pipe);
                spass.set_bind_group(0, &shadow_slab_bg, &[*dyn_off]);
                for (di, d) in shadow_draws.iter().enumerate() {
                    if !d.cast_shadow || d.instance_count == 0 {
                        continue;
                    }
                    if scene
                        .material(d.material_index.min(max_mat_idx))
                        .map(|m| m.is_transmissive)
                        .unwrap_or(false)
                    {
                        continue;
                    }
                    spass.set_bind_group(1, &shadow_obj_bgs[di], &[d.dynamic_offset]);
                    spass.set_vertex_buffer(0, d.mesh.vertex_buf.slice(..));
                    spass.set_index_buffer(d.mesh.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                    spass.draw_indexed(0..d.mesh.index_count, 0, 0..d.instance_count);
                }
            }
        }

        // 6. Main MRT HDR PBR + Skybox Render Pass (HDR Color + World Normal/Roughness + Albedo AOV)
        let is_msaa = targets.hdr_msaa_view.is_some();
        let (
            color_view,
            color_resolve,
            nrm_view,
            nrm_resolve,
            albedo_view,
            albedo_resolve,
            pbr_pipe,
            sky_pipe,
        ) = if let (Some(msaa_c), Some(msaa_n), Some(msaa_a)) = (
            &targets.hdr_msaa_view,
            &targets.nrm_msaa_view,
            &targets.albedo_msaa_view,
        ) {
            (
                msaa_c,
                Some(&targets.hdr_resolve_view),
                msaa_n,
                Some(&targets.nrm_resolve_view),
                msaa_a,
                Some(&targets.albedo_resolve_view),
                &self.pbr_pipe_4x,
                &self.sky_pipe_4x,
            )
        } else {
            (
                &targets.hdr_resolve_view,
                None,
                &targets.nrm_resolve_view,
                None,
                &targets.albedo_resolve_view,
                None,
                &self.pbr_pipe_1x,
                &self.sky_pipe_1x,
            )
        };

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main-hdr-pbr-mrt-pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        resolve_target: color_resolve,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.01,
                                g: 0.012,
                                b: 0.018,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: nrm_view,
                        resolve_target: nrm_resolve,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.0,
                                g: 0.0,
                                b: 0.0,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: albedo_view,
                        resolve_target: albedo_resolve,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.0,
                                g: 0.0,
                                b: 0.0,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            rpass.set_pipeline(pbr_pipe);
            rpass.set_bind_group(0, &frame_bg, &[]);
            let max_mat_idx = scene.material_count().saturating_sub(1);
            for (di, d) in main_draws.iter().enumerate() {
                let mat = scene
                    .material(d.material_index.min(max_mat_idx))
                    .expect("at least one material");
                if mat.is_transmissive {
                    continue;
                }
                rpass.set_bind_group(1, &main_obj_bgs[di], &[d.dynamic_offset]);
                rpass.set_bind_group(2, &mat.bind_group, &[]);
                rpass.set_vertex_buffer(0, d.mesh.vertex_buf.slice(..));
                rpass.set_index_buffer(d.mesh.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..d.mesh.index_count, 0, 0..d.instance_count);
            }

            // Skybox fills untouched depth == 1.0 pixels
            rpass.set_pipeline(sky_pipe);
            rpass.set_bind_group(0, &sky_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        if diag.is_some() {
            queue.submit(Some(encoder.finish()));
            timing.render_submit_ms = t_submit_begin.elapsed().as_secs_f64() * 1000.0;
            let t_wait = Instant::now();
            device.poll(wgpu::Maintain::Wait);
            timing.gpu_wait_ms = t_wait.elapsed().as_secs_f64() * 1000.0;
            encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("raster-screenfx-enc"),
            });
        }

        // 7. Milestone 2 Screen-Space Realism Passes: Depth Resolve -> GTAO -> SSR -> Volumetrics -> Bokeh DoF
        let t_sfx = Instant::now();
        let quality_level = match quality {
            Quality3dPreset::Preview => 0.0,
            Quality3dPreset::Standard => 1.0,
            Quality3dPreset::Cinema | Quality3dPreset::Reference => 2.0,
        };
        let screen_fx_u = ScreenFxUniformsGpu {
            view: cam.view.to_cols_array_2d(),
            proj: cam.proj.to_cols_array_2d(),
            inv_proj: cam.inv_proj.to_cols_array_2d(),
            view_proj: cam.view_proj.to_cols_array_2d(),
            inv_view_proj: cam.inv_view_proj.to_cols_array_2d(),
            dir_light_vp: dir_light_vp.to_cols_array_2d(),
            spot_light_vp: spot_light_vp.to_cols_array_2d(),
            cam_pos_time: [cam.pos.x, cam.pos.y, cam.pos.z, req.time_sec],
            res_params: [
                req.width as f32,
                req.height as f32,
                1.0 / req.width.max(1) as f32,
                1.0 / req.height.max(1) as f32,
            ],
            fog_color_density: [
                scene.spec.environment.fog_color[0],
                scene.spec.environment.fog_color[1],
                scene.spec.environment.fog_color[2],
                scene.spec.environment.fog_density,
            ],
            fog_vol_params: [
                scene.spec.environment.fog_height_falloff,
                scene.spec.environment.volumetric_intensity,
                scene.spec.environment.volumetric_anisotropy,
                light_count as f32,
            ],
            fx_params: [
                scene.spec.post.gtao_intensity,
                scene.spec.post.ssr_intensity,
                if has_dir_shadow { 1.0 } else { 0.0 },
                if has_spot_shadow { 1.0 } else { 0.0 },
            ],
            dof_params: [
                cam.focal_length_mm,
                cam.aperture_fstop,
                cam.focus_distance,
                scene.spec.post.max_dof_blur_px,
            ],
            clip_planes: [
                cam.near,
                cam.far,
                quality_level,
                1.0 / targets.budget.csm_size as f32,
            ],
            wind_flow: [
                wind_params[0],
                wind_params[1],
                wind_params[2] * flow_params[2],
                wind_params[3],
            ],
        };
        let (screen_fx_tex, screen_fx_view) = self.screen_fx.encode_all(
            device,
            queue,
            &mut encoder,
            &screen_fx_u,
            &self.lights_ubuf,
            &self.shadow_data_ubuf,
            &self.ies_lut_ubuf,
            is_msaa,
            &targets.depth_view,
            &targets.hdr_resolve_view,
            &targets.nrm_resolve_view,
            &targets.albedo_resolve_view,
            &targets.dir_csm_array_view,
            &targets.local_shadow_array_view,
            &targets.point_shadow_array_view,
            &self.shadow_sampler,
            &targets.screen_fx_targets,
        );

        // 7.2 Milestone 7: Forward Refractive Wet Glass Pass (Screen-Space Refraction + Raindrops + Fresnel!)
        let max_mat_idx = scene.material_count().saturating_sub(1);
        let has_glass = main_draws.iter().any(|d| {
            scene
                .material(d.material_index.min(max_mat_idx))
                .map(|m| m.is_transmissive)
                .unwrap_or(false)
        });
        let final_hdr_view = if has_glass {
            encoder.copy_texture_to_texture(
                screen_fx_tex.as_image_copy(),
                targets.glass_hdr_tex.as_image_copy(),
                wgpu::Extent3d {
                    width: req.width.max(1),
                    height: req.height.max(1),
                    depth_or_array_layers: 1,
                },
            );
            let glass_frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("m7-glass-frame-bg"),
                layout: &self.glass_frame_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.frame_ubuf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.lights_ubuf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&scene.ibl().irradiance_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&scene.ibl().prefilter_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&scene.ibl().brdf_lut_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(&scene.ibl().sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(screen_fx_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: wgpu::BindingResource::TextureView(
                            &targets.screen_fx_targets.depth_r32_view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: wgpu::BindingResource::Sampler(&self.glass_lin_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: wgpu::BindingResource::TextureView(&targets.dir_csm_array_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 10,
                        resource: wgpu::BindingResource::TextureView(
                            &targets.local_shadow_array_view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 11,
                        resource: wgpu::BindingResource::TextureView(
                            &targets.point_shadow_array_view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 12,
                        resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 13,
                        resource: self.shadow_data_ubuf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 14,
                        resource: self.ies_lut_ubuf.as_entire_binding(),
                    },
                ],
            });
            let mut gpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("m7-refractive-wet-glass-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.glass_hdr_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.glass_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            gpass.set_pipeline(&self.glass_pipe);
            gpass.set_bind_group(0, &glass_frame_bg, &[]);
            for (di, d) in main_draws.iter().enumerate() {
                let mat = scene
                    .material(d.material_index.min(max_mat_idx))
                    .expect("at least one material");
                if !mat.is_transmissive {
                    continue;
                }
                gpass.set_bind_group(1, &main_obj_bgs[di], &[d.dynamic_offset]);
                gpass.set_bind_group(2, &mat.bind_group, &[]);
                gpass.set_vertex_buffer(0, d.mesh.vertex_buf.slice(..));
                gpass.set_index_buffer(d.mesh.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                gpass.draw_indexed(0..d.mesh.index_count, 0, 0..d.instance_count);
            }
            &targets.glass_hdr_view
        } else {
            screen_fx_view
        };

        // 7.5 Milestone 5: Unified Depth-Tested GPU 3D Venue VFX (Snow, Rain, Smoke, Embers, Dust, Mist)
        if !scene.spec.vfx.is_empty() {
            self.vfx.encode(
                device,
                queue,
                &mut encoder,
                final_hdr_view,
                &targets.screen_fx_targets.depth_r32_view,
                false,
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
        }

        if diag.is_some() {
            queue.submit(Some(encoder.finish()));
            device.poll(wgpu::Maintain::Wait);
            timing.screen_fx_ms = t_sfx.elapsed().as_secs_f64() * 1000.0;
            encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("raster-post-enc"),
            });
        }

        // 8. M6/M14 Cinema HDR Optical Filters, Shutter Motion Blur, Atmospheric Grading, 3D LUT & RGBA8 Readback
        let world_ptr = Arc::as_ptr(&scene.world) as usize;
        let dt_cam = req.time_sec - self.prev_cam.time_sec;
        let prev_vp_for_mb = if self.prev_cam.valid
            && self.prev_cam.world_ptr == world_ptr
            && self.prev_cam.width == req.width
            && self.prev_cam.height == req.height
            && dt_cam > 1e-5
            && dt_cam <= 0.15
        {
            Some(self.prev_cam.view_proj)
        } else {
            None
        };

        let want_post = diag.map(|d| d.include_post_beauty).unwrap_or(true);
        let want_neutral = diag.map(|d| d.include_neutral_beauty).unwrap_or(false);
        let mut beauty_post = None;
        let mut beauty_neutral = None;
        let mut post_ms = 0.0f64;
        let mut readback_ms = 0.0f64;

        if want_post {
            let t_p = Instant::now();
            self.post.encode_post_and_copy(
                device,
                &mut encoder,
                &targets.post_targets,
                PostRenderInput {
                    hdr_view: final_hdr_view,
                    depth_r32_view: &targets.screen_fx_targets.depth_r32_view,
                    is_linear_depth: false,
                    cam: &cam,
                    prev_view_proj: prev_vp_for_mb,
                    post: &scene.spec.post,
                    post_end: scene.spec.post_end.as_ref(),
                    progress: req.progress,
                    time_sec: req.time_sec,
                    seed: scene.spec.seed,
                    lut: scene.lut_3d.as_ref(),
                },
            );
            queue.submit(Some(encoder.finish()));
            if diag.is_none() {
                timing.render_submit_ms = t_submit_begin.elapsed().as_secs_f64() * 1000.0;
            }
            post_ms += t_p.elapsed().as_secs_f64() * 1000.0;
            let t_rb = Instant::now();
            beauty_post = Some(self.post.readback_rgba(device, &targets.post_targets)?);
            readback_ms += t_rb.elapsed().as_secs_f64() * 1000.0;
        } else {
            queue.submit(Some(encoder.finish()));
        }

        if want_neutral {
            let t_p = Instant::now();
            let neutral_post = neutral_post_spec(&scene.spec.post);
            let mut n_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("raster-post-neutral-enc"),
            });
            self.post.encode_post_and_copy(
                device,
                &mut n_enc,
                &targets.post_targets,
                PostRenderInput {
                    hdr_view: final_hdr_view,
                    depth_r32_view: &targets.screen_fx_targets.depth_r32_view,
                    is_linear_depth: false,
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
            queue.submit(Some(n_enc.finish()));
            post_ms += t_p.elapsed().as_secs_f64() * 1000.0;
            let t_rb = Instant::now();
            beauty_neutral = Some(self.post.readback_rgba(device, &targets.post_targets)?);
            readback_ms += t_rb.elapsed().as_secs_f64() * 1000.0;
        }

        // 9. M8 Optional AOV Readback from resolved G-Buffer targets
        let mut aovs = BTreeMap::new();
        if let Some(dreq) = diag {
            let t_rb = Instant::now();
            let px_count = (req.width as usize) * (req.height as usize);

            if dreq.wants(AovKind::Albedo) {
                let raw = readback_texture_bytes(
                    device,
                    queue,
                    &targets.albedo_resolve_tex,
                    req.width,
                    req.height,
                    4,
                )?;
                let mut out = vec![0u8; px_count * 4];
                for i in 0..px_count {
                    let o = i * 4;
                    out[o] = linear_to_srgb_u8(raw[o] as f32 / 255.0);
                    out[o + 1] = linear_to_srgb_u8(raw[o + 1] as f32 / 255.0);
                    out[o + 2] = linear_to_srgb_u8(raw[o + 2] as f32 / 255.0);
                    out[o + 3] = 255;
                }
                aovs.insert(AovKind::Albedo, out);
            }

            if dreq.wants(AovKind::Normal) || dreq.wants(AovKind::Roughness) {
                let raw = readback_texture_bytes(
                    device,
                    queue,
                    &targets.nrm_resolve_tex,
                    req.width,
                    req.height,
                    8,
                )?;
                let mut nrm_out = if dreq.wants(AovKind::Normal) {
                    vec![0u8; px_count * 4]
                } else {
                    Vec::new()
                };
                let mut rough_out = if dreq.wants(AovKind::Roughness) {
                    vec![0u8; px_count * 4]
                } else {
                    Vec::new()
                };
                for i in 0..px_count {
                    let b = i * 8;
                    let nx = f16_bits_to_f32(u16::from_le_bytes([raw[b], raw[b + 1]]));
                    let ny = f16_bits_to_f32(u16::from_le_bytes([raw[b + 2], raw[b + 3]]));
                    let nz = f16_bits_to_f32(u16::from_le_bytes([raw[b + 4], raw[b + 5]]));
                    let rough = f16_bits_to_f32(u16::from_le_bytes([raw[b + 6], raw[b + 7]]));
                    if !nrm_out.is_empty() {
                        nrm_out[i * 4..i * 4 + 4].copy_from_slice(&encode_normal_px(nx, ny, nz));
                    }
                    if !rough_out.is_empty() {
                        rough_out[i * 4..i * 4 + 4].copy_from_slice(&encode_roughness_px(rough));
                    }
                }
                if !nrm_out.is_empty() {
                    aovs.insert(AovKind::Normal, nrm_out);
                }
                if !rough_out.is_empty() {
                    aovs.insert(AovKind::Roughness, rough_out);
                }
            }

            if dreq.wants(AovKind::Depth) {
                let raw = readback_texture_bytes(
                    device,
                    queue,
                    &targets.screen_fx_targets._depth_r32_tex,
                    req.width,
                    req.height,
                    4,
                )?;
                let mut out = vec![0u8; px_count * 4];
                let near = cam.near.max(0.001);
                let far = cam.far.max(near + 1.0);
                for i in 0..px_count {
                    let b = i * 4;
                    let z = f32::from_le_bytes([raw[b], raw[b + 1], raw[b + 2], raw[b + 3]]);
                    let d_m = if z >= 0.9999 {
                        1000.0
                    } else {
                        (near * far) / (far - z * (far - near)).max(1e-5)
                    };
                    out[i * 4..i * 4 + 4].copy_from_slice(&encode_linear_depth_px(d_m));
                }
                aovs.insert(AovKind::Depth, out);
            }
            readback_ms += t_rb.elapsed().as_secs_f64() * 1000.0;
        }

        self.prev_cam = RasterPrevCamera {
            world_ptr,
            width: req.width,
            height: req.height,
            time_sec: req.time_sec,
            view_proj: cam.view_proj,
            valid: true,
        };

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

impl RenderBackend for PbrRasterBackend {
    fn name(&self) -> &'static str {
        "raster_pbr"
    }

    fn render_frame(&mut self, scene: &PreparedScene, req: FrameRenderRequest) -> Result<Vec<u8>> {
        let out = self.render_internal(scene, req, None)?;
        out.beauty_post
            .ok_or_else(|| anyhow!("RasterPbr render_frame missing beauty output"))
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

fn readback_texture_bytes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    width: u32,
    height: u32,
    bytes_per_pixel: u32,
) -> Result<Vec<u8>> {
    let unpadded_row = width * bytes_per_pixel;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_row = unpadded_row.div_ceil(align) * align;
    let total_bytes = (padded_row as u64) * (height as u64);

    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("raster-aov-staging"),
        size: total_bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("raster-aov-copy"),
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
                bytes_per_row: Some(padded_row),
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
        .map_err(|e| anyhow!("GPU texture AOV readback failed: {e}"))?
        .map_err(|e| anyhow!("GPU texture AOV map_async failed: {e:?}"))?;

    let mapped = slice.get_mapped_range();
    let mut tight = Vec::with_capacity((unpadded_row as usize) * (height as usize));
    for row in 0..height as usize {
        let start = row * padded_row as usize;
        tight.extend_from_slice(&mapped[start..start + unpadded_row as usize]);
    }
    drop(mapped);
    staging.unmap();
    Ok(tight)
}
