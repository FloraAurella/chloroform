//! Milestone 6 Cinema HDR Post-Processing & Optical Filter Pipeline:
//! Dual-Kawase Bloom + Black Pro-Mist Diffusion + 35mm Halation + Anamorphic Horizontal Streaks
//! + Depth-Based Aerial Perspective + Cinema Look Presets + 3-Way Grading + Split Toning
//! + Hardware Trilinear `.cube` 3D LUT + Colored Vignette + Luminance-Weighted 35mm Film Grain + RGBA8 Readback.

use crate::context::GpuContext;
use crate::look::{create_identity_lut_3d, resolve_effective_post, GpuLut3d};
use crate::math::EvaluatedCamera;
use anyhow::{anyhow, Result};
use bytemuck::{Pod, Zeroable};
use vstruc_core::{Post3dSpec, ToneMapMode};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct BloomParamsGpu {
    texel_size: [f32; 2],
    threshold: f32,
    knee: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PostUniformsGpu {
    inv_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    cam_pos_motion: [f32; 4], // xyz = cam_pos, w = shutter_scale (0 = off)
    motion_cfg: [f32; 4],     // x = sample_count, y = max_blur_px, z = 0, w = 0
    params0: [f32; 4],
    params1: [f32; 4],
    wb_grade: [f32; 4],
    optical0: [f32; 4],
    optical1: [f32; 4],
    shadow_tint_s: [f32; 4],
    highlight_tint_s: [f32; 4],
    lift_v: [f32; 4],
    gamma_v: [f32; 4],
    gain_v: [f32; 4],
    anamorphic_col: [f32; 4],
    vignette_col: [f32; 4],
    aerial_col_d: [f32; 4],
    depth_cfg: [f32; 4],
    res_info: [f32; 4],
}

pub struct PostRenderInput<'a> {
    pub hdr_view: &'a wgpu::TextureView,
    pub depth_r32_view: &'a wgpu::TextureView,
    pub is_linear_depth: bool,
    pub cam: &'a EvaluatedCamera,
    /// M14: Optional previous-frame `view_proj` for physical shutter-angle motion blur (`None` on cut/seek).
    pub prev_view_proj: Option<glam::Mat4>,
    pub post: &'a Post3dSpec,
    pub post_end: Option<&'a Post3dSpec>,
    pub progress: f32,
    pub time_sec: f32,
    pub seed: u64,
    pub lut: Option<&'a GpuLut3d>,
}

pub struct PostProcessor {
    bloom_bgl: wgpu::BindGroupLayout,
    bloom_prefilter_pipe: wgpu::RenderPipeline,
    promist_prefilter_pipe: wgpu::RenderPipeline,
    anamorphic_streak_pipe: wgpu::RenderPipeline,
    bloom_down_pipe: wgpu::RenderPipeline,
    bloom_up_pipe: wgpu::RenderPipeline,
    post_bgl: wgpu::BindGroupLayout,
    post_pipe: wgpu::RenderPipeline,
    linear_sampler: wgpu::Sampler,
    identity_lut: GpuLut3d,
}

pub struct PostTargets {
    pub width: u32,
    pub height: u32,
    bloom_mips: Vec<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
    promist_half: (wgpu::Texture, wgpu::TextureView, u32, u32),
    promist_quarter: (wgpu::Texture, wgpu::TextureView, u32, u32),
    anamorphic_ping: (wgpu::Texture, wgpu::TextureView, u32, u32),
    anamorphic_pong: (wgpu::Texture, wgpu::TextureView, u32, u32),
    pub ldr_tex: wgpu::Texture,
    pub ldr_view: wgpu::TextureView,
    pub readback_buf: wgpu::Buffer,
    pub padded_bytes_per_row: u32,
}

impl PostTargets {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let make_hdr_rt = |label: &str, w: u32, h: u32| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w.max(2),
                    height: h.max(2),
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
            let view = tex.create_view(&Default::default());
            (tex, view, w.max(2), h.max(2))
        };

        let mut bloom_mips = Vec::new();
        let mut mw = (width / 2).max(2);
        let mut mh = (height / 2).max(2);
        for level in 0..4 {
            bloom_mips.push(make_hdr_rt(&format!("bloom-mip-{level}"), mw, mh));
            mw = (mw / 2).max(2);
            mh = (mh / 2).max(2);
        }

        let hw = (width / 2).max(2);
        let hh = (height / 2).max(2);
        let qw = (width / 4).max(2);
        let qh = (height / 4).max(2);
        let promist_half = make_hdr_rt("post-promist-half", hw, hh);
        let promist_quarter = make_hdr_rt("post-promist-quarter", qw, qh);
        let anamorphic_ping = make_hdr_rt("post-anamorphic-ping", qw, qh);
        let anamorphic_pong = make_hdr_rt("post-anamorphic-pong", qw, qh);

        let ldr_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("post-ldr-rgba8"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let ldr_view = ldr_tex.create_view(&Default::default());

        let unpadded = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded.div_ceil(align) * align;
        let readback_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post-readback-staging"),
            size: (padded_bytes_per_row as u64) * (height as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Self {
            width,
            height,
            bloom_mips,
            promist_half,
            promist_quarter,
            anamorphic_ping,
            anamorphic_pong,
            ldr_tex,
            ldr_view,
            readback_buf,
            padded_bytes_per_row,
        }
    }
}

impl PostProcessor {
    pub fn new(ctx: &GpuContext) -> Self {
        let device = &ctx.device;
        let bloom_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-bloom-optical-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/bloom.wgsl").into()),
        });
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-post-m6-cinema-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/post_agx.wgsl").into()),
        });

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let bloom_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom-bgl"),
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bloom_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom-layout"),
            bind_group_layouts: &[&bloom_bgl],
            push_constant_ranges: &[],
        });

        let make_bloom_pipe = |entry: &str, additive: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&bloom_layout),
                vertex: wgpu::VertexState {
                    module: &bloom_shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &bloom_shader,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: if additive {
                            Some(wgpu::BlendState {
                                color: wgpu::BlendComponent {
                                    src_factor: wgpu::BlendFactor::One,
                                    dst_factor: wgpu::BlendFactor::One,
                                    operation: wgpu::BlendOperation::Add,
                                },
                                alpha: wgpu::BlendComponent::REPLACE,
                            })
                        } else {
                            None
                        },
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

        let tex2d_f = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };

        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post-m6-bgl"),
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
                tex2d_f(1), // hdr_tex
                tex2d_f(2), // bloom_tex
                tex2d_f(3), // promist_tex
                tex2d_f(4), // anamorphic_tex
                wgpu::BindGroupLayoutEntry {
                    binding: 5, // depth_tex (R32Float unfilterable)
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6, // lut_tex (3D LUT)
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post-m6-layout"),
            bind_group_layouts: &[&post_bgl],
            push_constant_ranges: &[],
        });
        let post_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post-m6-pipeline"),
            layout: Some(&post_layout),
            vertex: wgpu::VertexState {
                module: &post_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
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
        });

        let identity_lut = create_identity_lut_3d(ctx);

        Self {
            bloom_bgl,
            bloom_prefilter_pipe: make_bloom_pipe("fs_prefilter", false),
            promist_prefilter_pipe: make_bloom_pipe("fs_promist_prefilter", false),
            anamorphic_streak_pipe: make_bloom_pipe("fs_anamorphic_streak", false),
            bloom_down_pipe: make_bloom_pipe("fs_downsample", false),
            bloom_up_pipe: make_bloom_pipe("fs_upsample", true),
            post_bgl,
            post_pipe,
            linear_sampler,
            identity_lut,
        }
    }

    pub fn encode_post_and_copy(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        targets: &PostTargets,
        input: PostRenderInput<'_>,
    ) {
        use wgpu::util::DeviceExt;

        let has_lut = input.lut.is_some();
        let eff = resolve_effective_post(input.post, input.post_end, input.progress, has_lut);

        // 1. Bright prefilter -> bloom mip 0
        self.run_bloom_pass(
            device,
            encoder,
            &self.bloom_prefilter_pipe,
            input.hdr_view,
            &targets.bloom_mips[0].1,
            BloomParamsGpu {
                texel_size: [1.0 / targets.width as f32, 1.0 / targets.height as f32],
                threshold: eff.bloom_threshold.max(0.1),
                knee: 0.45,
            },
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
        );

        // 2. Downsample chain 0 -> 1 -> 2 -> 3
        for i in 0..3 {
            let (_, ref src, sw, sh) = targets.bloom_mips[i];
            let (_, ref dst, _, _) = targets.bloom_mips[i + 1];
            self.run_bloom_pass(
                device,
                encoder,
                &self.bloom_down_pipe,
                src,
                dst,
                BloomParamsGpu {
                    texel_size: [1.0 / sw as f32, 1.0 / sh as f32],
                    threshold: 0.0,
                    knee: 0.0,
                },
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            );
        }

        // 3. M6 Optional Optical Passes: Black Pro-Mist / Halation / Clarity Diffusion
        let need_promist = eff.promist_intensity > 0.001
            || eff.halation_intensity > 0.001
            || eff.clarity.abs() > 0.001;
        if need_promist {
            self.run_bloom_pass(
                device,
                encoder,
                &self.promist_prefilter_pipe,
                input.hdr_view,
                &targets.promist_half.1,
                BloomParamsGpu {
                    texel_size: [1.0 / targets.width as f32, 1.0 / targets.height as f32],
                    threshold: 0.24,
                    knee: 0.55,
                },
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            );
            self.run_bloom_pass(
                device,
                encoder,
                &self.bloom_down_pipe,
                &targets.promist_half.1,
                &targets.promist_quarter.1,
                BloomParamsGpu {
                    texel_size: [
                        1.0 / targets.promist_half.2 as f32,
                        1.0 / targets.promist_half.3 as f32,
                    ],
                    threshold: 0.0,
                    knee: 0.0,
                },
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            );
            self.run_bloom_pass(
                device,
                encoder,
                &self.bloom_up_pipe,
                &targets.promist_quarter.1,
                &targets.promist_half.1,
                BloomParamsGpu {
                    texel_size: [
                        1.0 / targets.promist_quarter.2 as f32,
                        1.0 / targets.promist_quarter.3 as f32,
                    ],
                    threshold: 0.0,
                    knee: 0.0,
                },
                wgpu::LoadOp::Load,
            );
        }

        // 4. M6 Optional Anamorphic Horizontal Lens Flare Streak (2 wide 1D passes on quarter-res bright bloom)
        if eff.anamorphic_flare > 0.001 {
            let (_, ref bright_q, bw, bh) = targets.bloom_mips[1];
            self.run_bloom_pass(
                device,
                encoder,
                &self.anamorphic_streak_pipe,
                bright_q,
                &targets.anamorphic_ping.1,
                BloomParamsGpu {
                    texel_size: [1.0 / bw as f32, 1.0 / bh as f32],
                    threshold: 1.35,
                    knee: 0.0,
                },
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            );
            self.run_bloom_pass(
                device,
                encoder,
                &self.anamorphic_streak_pipe,
                &targets.anamorphic_ping.1,
                &targets.anamorphic_pong.1,
                BloomParamsGpu {
                    texel_size: [
                        1.0 / targets.anamorphic_ping.2 as f32,
                        1.0 / targets.anamorphic_ping.3 as f32,
                    ],
                    threshold: 3.1,
                    knee: 0.0,
                },
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            );
        }

        // 5. Additive upsample chain 3 -> 2 -> 1 -> 0 for standard bloom
        for i in (0..3).rev() {
            let (_, ref src, sw, sh) = targets.bloom_mips[i + 1];
            let (_, ref dst, _, _) = targets.bloom_mips[i];
            self.run_bloom_pass(
                device,
                encoder,
                &self.bloom_up_pipe,
                src,
                dst,
                BloomParamsGpu {
                    texel_size: [1.0 / sw as f32, 1.0 / sh as f32],
                    threshold: 0.0,
                    knee: 0.0,
                },
                wgpu::LoadOp::Load,
            );
        }

        // 6. Final M6 cinema tone map, optical filter & atmospheric grading pass
        let tm_mode = match eff.tone_map {
            ToneMapMode::Agx => 0.0,
            ToneMapMode::Aces => 1.0,
            ToneMapMode::Reinhard => 2.0,
        };
        let active_lut = input.lut.unwrap_or(&self.identity_lut);
        let time_seed = (input.time_sec * 30.0).fract() * 17.0
            + (input.time_sec * 30.0).floor() * 0.713
            + (input.seed % 997) as f32;

        let (prev_vp_mat, shutter_scale) = match input.prev_view_proj {
            Some(pvp) if input.cam.shutter_angle_deg > 0.1 => {
                (pvp, (input.cam.shutter_angle_deg / 360.0).clamp(0.0, 1.0))
            }
            _ => (input.cam.view_proj, 0.0),
        };
        let u = PostUniformsGpu {
            inv_proj: input.cam.inv_proj.to_cols_array_2d(),
            inv_view_proj: input.cam.inv_view_proj.to_cols_array_2d(),
            prev_view_proj: prev_vp_mat.to_cols_array_2d(),
            cam_pos_motion: [
                input.cam.pos.x,
                input.cam.pos.y,
                input.cam.pos.z,
                shutter_scale,
            ],
            motion_cfg: [
                input.cam.motion_blur_samples.clamp(4, 16) as f32,
                22.0,
                0.0,
                0.0,
            ],
            params0: [
                2.0f32.powf(input.cam.exposure_ev),
                eff.bloom_intensity,
                eff.vignette,
                eff.chromatic_aberration,
            ],
            params1: [tm_mode, eff.saturation, eff.contrast, eff.vibrance],
            wb_grade: [eff.temperature, eff.tint, eff.black_lift, eff.clarity],
            optical0: [
                eff.halation_intensity,
                eff.promist_intensity,
                eff.anamorphic_flare,
                eff.lens_distortion,
            ],
            optical1: [
                eff.film_grain,
                eff.lut_intensity,
                active_lut.size as f32,
                time_seed,
            ],
            shadow_tint_s: [
                eff.shadow_tint[0],
                eff.shadow_tint[1],
                eff.shadow_tint[2],
                eff.shadow_tint_strength,
            ],
            highlight_tint_s: [
                eff.highlight_tint[0],
                eff.highlight_tint[1],
                eff.highlight_tint[2],
                eff.highlight_tint_strength,
            ],
            lift_v: [eff.lift[0], eff.lift[1], eff.lift[2], 0.0],
            gamma_v: [eff.gamma[0], eff.gamma[1], eff.gamma[2], 0.0],
            gain_v: [eff.gain[0], eff.gain[1], eff.gain[2], 0.0],
            anamorphic_col: [
                eff.anamorphic_tint[0],
                eff.anamorphic_tint[1],
                eff.anamorphic_tint[2],
                0.0,
            ],
            vignette_col: [
                eff.vignette_color[0],
                eff.vignette_color[1],
                eff.vignette_color[2],
                0.0,
            ],
            aerial_col_d: [
                eff.aerial_tint[0],
                eff.aerial_tint[1],
                eff.aerial_tint[2],
                eff.aerial_density,
            ],
            depth_cfg: [
                eff.aerial_start_m,
                if input.is_linear_depth { 1.0 } else { 0.0 },
                input.cam.near,
                input.cam.far,
            ],
            res_info: [
                targets.width as f32,
                targets.height as f32,
                1.0 / targets.width.max(1) as f32,
                1.0 / targets.height.max(1) as f32,
            ],
        };
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("post-m6-uniform-buf"),
            contents: bytemuck::bytes_of(&u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post-m6-bg"),
            layout: &self.post_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(input.hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&targets.bloom_mips[0].1),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&targets.promist_half.1),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&targets.anamorphic_pong.1),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(input.depth_r32_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&active_lut.view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
            ],
        });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post-m6-cinema-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.ldr_view,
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
            rpass.set_pipeline(&self.post_pipe);
            rpass.set_bind_group(0, &bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // 7. Copy LDR RGBA8 texture to CPU-readable staging buffer
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &targets.ldr_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &targets.readback_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(targets.padded_bytes_per_row),
                    rows_per_image: Some(targets.height),
                },
            },
            wgpu::Extent3d {
                width: targets.width,
                height: targets.height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn readback_rgba(&self, device: &wgpu::Device, targets: &PostTargets) -> Result<Vec<u8>> {
        let slice = targets.readback_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|_| anyhow!("GPU post readback channel closed"))?
            .map_err(|e| anyhow!("GPU post buffer map failed: {e:?}"))?;

        let mapped = slice.get_mapped_range();
        let row_bytes = (targets.width * 4) as usize;
        let stride = targets.padded_bytes_per_row as usize;
        let mut out = vec![0u8; row_bytes * targets.height as usize];
        for y in 0..targets.height as usize {
            let src_off = y * stride;
            let dst_off = y * row_bytes;
            out[dst_off..dst_off + row_bytes]
                .copy_from_slice(&mapped[src_off..src_off + row_bytes]);
        }
        drop(mapped);
        targets.readback_buf.unmap();
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_bloom_pass(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipe: &wgpu::RenderPipeline,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        params: BloomParamsGpu,
        load_op: wgpu::LoadOp<wgpu::Color>,
    ) {
        use wgpu::util::DeviceExt;
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("bloom-params-u"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom-bg"),
            layout: &self.bloom_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
            ],
        });
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("bloom-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load_op,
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
}
