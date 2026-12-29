//! Milestone 2 Screen-Space Realism Pipeline:
//! 1. Exact 32-bit Depth Resolve (1x or 4x MSAA -> R32Float)
//! 2. Horizon-Based GTAO + 5x5 Depth-Aware Bilateral Blur
//! 3. Screen-Space Reflections (SSR) with Jittered Raymarch & Binary Refinement
//! 4. Half-Res Shadow-Sampled Volumetric Fog & God Rays
//! 5. Lighting & Atmosphere Composite (HDR * AO + SSR + Volumetrics)
//! 6. Physical Optical Bokeh Depth of Field (CoC + Vogel Disk Spiral)

use crate::context::GpuContext;
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ScreenFxUniformsGpu {
    pub view: [[f32; 4]; 4],
    pub proj: [[f32; 4]; 4],
    pub inv_proj: [[f32; 4]; 4],
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub dir_light_vp: [[f32; 4]; 4],
    pub spot_light_vp: [[f32; 4]; 4],
    pub cam_pos_time: [f32; 4],
    pub res_params: [f32; 4],
    pub fog_color_density: [f32; 4],
    pub fog_vol_params: [f32; 4],
    pub fx_params: [f32; 4],
    pub dof_params: [f32; 4],
    pub clip_planes: [f32; 4],
    pub wind_flow: [f32; 4],
}

pub struct ScreenFxTargets {
    pub width: u32,
    pub height: u32,
    pub _depth_r32_tex: wgpu::Texture,
    pub depth_r32_view: wgpu::TextureView,
    pub _gtao_raw_tex: wgpu::Texture,
    pub gtao_raw_view: wgpu::TextureView,
    pub _gtao_blur_tex: wgpu::Texture,
    pub gtao_blur_view: wgpu::TextureView,
    pub _ssr_tex: wgpu::Texture,
    pub ssr_view: wgpu::TextureView,
    pub _ssr_blur_tex: wgpu::Texture,
    pub ssr_blur_view: wgpu::TextureView,
    pub _vol_half_tex: wgpu::Texture,
    pub vol_half_view: wgpu::TextureView,
    pub _ssgi_half_tex: wgpu::Texture,
    pub ssgi_half_view: wgpu::TextureView,
    pub _ssgi_blur_tex: wgpu::Texture,
    pub ssgi_blur_view: wgpu::TextureView,
    pub composite_hdr_tex: wgpu::Texture,
    pub composite_hdr_view: wgpu::TextureView,
    pub dof_hdr_tex: wgpu::Texture,
    pub dof_hdr_view: wgpu::TextureView,
}

impl ScreenFxTargets {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let make_rt = |label: &str, w: u32, h: u32, format: wgpu::TextureFormat| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w.max(1),
                    height: h.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (t, v)
        };

        let (depth_r32_tex, depth_r32_view) = make_rt(
            "m2-depth-r32f",
            width,
            height,
            wgpu::TextureFormat::R32Float,
        );
        let (gtao_raw_tex, gtao_raw_view) = make_rt(
            "m2-gtao-raw",
            width,
            height,
            wgpu::TextureFormat::Rgba16Float,
        );
        let (gtao_blur_tex, gtao_blur_view) = make_rt(
            "m2-gtao-blur",
            width,
            height,
            wgpu::TextureFormat::Rgba16Float,
        );
        let (ssr_tex, ssr_view) =
            make_rt("m2-ssr", width, height, wgpu::TextureFormat::Rgba16Float);
        let (ssr_blur_tex, ssr_blur_view) = make_rt(
            "m2-ssr-blur",
            width,
            height,
            wgpu::TextureFormat::Rgba16Float,
        );
        let (vol_half_tex, vol_half_view) = make_rt(
            "m2-volumetric-half",
            (width / 2).max(2),
            (height / 2).max(2),
            wgpu::TextureFormat::Rgba16Float,
        );
        let (ssgi_half_tex, ssgi_half_view) = make_rt(
            "m7-ssgi-half",
            (width / 2).max(2),
            (height / 2).max(2),
            wgpu::TextureFormat::Rgba16Float,
        );
        let (ssgi_blur_tex, ssgi_blur_view) = make_rt(
            "m7-ssgi-blur",
            (width / 2).max(2),
            (height / 2).max(2),
            wgpu::TextureFormat::Rgba16Float,
        );
        let (composite_hdr_tex, composite_hdr_view) = make_rt(
            "m2-composite-hdr",
            width,
            height,
            wgpu::TextureFormat::Rgba16Float,
        );
        let (dof_hdr_tex, dof_hdr_view) = make_rt(
            "m2-dof-hdr",
            width,
            height,
            wgpu::TextureFormat::Rgba16Float,
        );

        Self {
            width,
            height,
            _depth_r32_tex: depth_r32_tex,
            depth_r32_view,
            _gtao_raw_tex: gtao_raw_tex,
            gtao_raw_view,
            _gtao_blur_tex: gtao_blur_tex,
            gtao_blur_view,
            _ssr_tex: ssr_tex,
            ssr_view,
            _ssr_blur_tex: ssr_blur_tex,
            ssr_blur_view,
            _vol_half_tex: vol_half_tex,
            vol_half_view,
            _ssgi_half_tex: ssgi_half_tex,
            ssgi_half_view,
            _ssgi_blur_tex: ssgi_blur_tex,
            ssgi_blur_view,
            composite_hdr_tex,
            composite_hdr_view,
            dof_hdr_tex,
            dof_hdr_view,
        }
    }
}

pub struct ScreenFxPipeline {
    uniform_buf: wgpu::Buffer,
    lin_sampler: wgpu::Sampler,
    depth_bgl: wgpu::BindGroupLayout,
    depth_pipe_1x: wgpu::RenderPipeline,
    depth_pipe_msaa: wgpu::RenderPipeline,
    gtao_bgl: wgpu::BindGroupLayout,
    gtao_pipe: wgpu::RenderPipeline,
    gtao_blur_pipe: wgpu::RenderPipeline,
    ssr_bgl: wgpu::BindGroupLayout,
    ssr_pipe: wgpu::RenderPipeline,
    ssr_blur_pipe: wgpu::RenderPipeline,
    ssgi_pipe: wgpu::RenderPipeline,
    ssgi_blur_pipe: wgpu::RenderPipeline,
    vol_bgl: wgpu::BindGroupLayout,
    vol_pipe: wgpu::RenderPipeline,
    comp_pipe: wgpu::RenderPipeline,
    dof_bgl: wgpu::BindGroupLayout,
    dof_pipe: wgpu::RenderPipeline,
    dummy_depth_1x_view: wgpu::TextureView,
    dummy_depth_msaa_view: wgpu::TextureView,
    dummy_rgba16_view: wgpu::TextureView,
    _dummies: Vec<wgpu::Texture>,
}

impl ScreenFxPipeline {
    pub fn new(ctx: &GpuContext) -> Self {
        let device = &ctx.device;

        let depth_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("m2-depth-resolve-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/depth_resolve.wgsl").into()),
        });
        let gtao_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("m2-gtao-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/gtao.wgsl").into()),
        });
        let ssr_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("m2-ssr-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/ssr.wgsl").into()),
        });
        let ssgi_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("m7-ssgi-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/ssgi.wgsl").into()),
        });
        let vol_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("m2-volumetric-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/volumetric.wgsl").into()),
        });
        let dof_sh = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("m2-dof-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/dof.wgsl").into()),
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("m2-screen-fx-ubuf"),
            size: std::mem::size_of::<ScreenFxUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let lin_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("m2-lin-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // 1. Depth Resolve Layout & Pipelines
        let depth_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("m2-depth-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: true,
                    },
                    count: None,
                },
            ],
        });
        let depth_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("m2-depth-layout"),
            bind_group_layouts: &[&depth_bgl],
            push_constant_ranges: &[],
        });
        let make_fs = |label: &str,
                       layout: &wgpu::PipelineLayout,
                       module: &wgpu::ShaderModule,
                       entry: &str,
                       format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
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

        let depth_pipe_1x = make_fs(
            "m2-depth-1x",
            &depth_layout,
            &depth_sh,
            "fs_resolve_1x",
            wgpu::TextureFormat::R32Float,
        );
        let depth_pipe_msaa = make_fs(
            "m2-depth-msaa",
            &depth_layout,
            &depth_sh,
            "fs_resolve_msaa",
            wgpu::TextureFormat::R32Float,
        );

        // 2. GTAO Layout & Pipelines
        let gtao_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("m2-gtao-bgl"),
            entries: &[
                u_entry(0),
                tex_unfilterable_entry(1),
                tex_f_entry(2),
                tex_f_entry(3),
                sampler_entry(4),
            ],
        });
        let gtao_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("m2-gtao-layout"),
            bind_group_layouts: &[&gtao_bgl],
            push_constant_ranges: &[],
        });
        let gtao_pipe = make_fs(
            "m2-gtao",
            &gtao_layout,
            &gtao_sh,
            "fs_gtao",
            wgpu::TextureFormat::Rgba16Float,
        );
        let gtao_blur_pipe = make_fs(
            "m2-gtao-blur",
            &gtao_layout,
            &gtao_sh,
            "fs_gtao_blur",
            wgpu::TextureFormat::Rgba16Float,
        );

        // 3. SSR Layout & Pipeline
        let ssr_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("m2-ssr-bgl"),
            entries: &[
                u_entry(0),
                tex_f_entry(1),
                tex_unfilterable_entry(2),
                tex_f_entry(3),
                sampler_entry(4),
            ],
        });
        let ssr_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("m2-ssr-layout"),
            bind_group_layouts: &[&ssr_bgl],
            push_constant_ranges: &[],
        });
        let ssr_pipe = make_fs(
            "m2-ssr",
            &ssr_layout,
            &ssr_sh,
            "fs_ssr",
            wgpu::TextureFormat::Rgba16Float,
        );
        let ssr_blur_pipe = make_fs(
            "m2-ssr-blur",
            &ssr_layout,
            &ssr_sh,
            "fs_ssr_blur",
            wgpu::TextureFormat::Rgba16Float,
        );
        let ssgi_pipe = make_fs(
            "m7-ssgi",
            &ssr_layout,
            &ssgi_sh,
            "fs_ssgi",
            wgpu::TextureFormat::Rgba16Float,
        );
        let ssgi_blur_pipe = make_fs(
            "m7-ssgi-blur",
            &ssr_layout,
            &ssgi_sh,
            "fs_ssgi_blur",
            wgpu::TextureFormat::Rgba16Float,
        );

        // 4. Volumetric + Composite Layout & Pipelines (M12 multi-shadow arrays + IES + Albedo/Metallic)
        let vol_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("m2-vol-bgl"),
            entries: &[
                u_entry(0),
                u_entry(1),
                tex_unfilterable_entry(2),
                tex_depth_array_entry(3),
                tex_depth_array_entry(4),
                cmp_sampler_entry(5),
                tex_f_entry(6),
                tex_f_entry(7),
                tex_f_entry(8),
                tex_f_entry(9),
                sampler_entry(10),
                tex_f_entry(11),
                tex_depth_array_entry(12),
                u_entry(13),
                u_entry(14),
                tex_f_entry(15),
                tex_f_entry(16),
            ],
        });
        let vol_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("m2-vol-layout"),
            bind_group_layouts: &[&vol_bgl],
            push_constant_ranges: &[],
        });
        let vol_pipe = make_fs(
            "m2-volumetric",
            &vol_layout,
            &vol_sh,
            "fs_volumetric",
            wgpu::TextureFormat::Rgba16Float,
        );
        let comp_pipe = make_fs(
            "m2-composite",
            &vol_layout,
            &vol_sh,
            "fs_composite",
            wgpu::TextureFormat::Rgba16Float,
        );

        // 5. Physical Bokeh DoF Layout & Pipeline
        let dof_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("m2-dof-bgl"),
            entries: &[
                u_entry(0),
                tex_f_entry(1),
                tex_unfilterable_entry(2),
                sampler_entry(3),
            ],
        });
        let dof_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("m2-dof-layout"),
            bind_group_layouts: &[&dof_bgl],
            push_constant_ranges: &[],
        });
        let dof_pipe = make_fs(
            "m2-dof",
            &dof_layout,
            &dof_sh,
            "fs_dof",
            wgpu::TextureFormat::Rgba16Float,
        );

        // Dummy 1x1 textures for safe non-aliased bindings
        let d_1x = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("m2-dummy-depth-1x"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let d_msaa = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("m2-dummy-depth-msaa"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 4,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let d_rgba16 = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("m2-dummy-rgba16"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });

        let dummy_depth_1x_view = d_1x.create_view(&Default::default());
        let dummy_depth_msaa_view = d_msaa.create_view(&Default::default());
        let dummy_rgba16_view = d_rgba16.create_view(&Default::default());

        Self {
            uniform_buf,
            lin_sampler,
            depth_bgl,
            depth_pipe_1x,
            depth_pipe_msaa,
            gtao_bgl,
            gtao_pipe,
            gtao_blur_pipe,
            ssr_bgl,
            ssr_pipe,
            ssr_blur_pipe,
            ssgi_pipe,
            ssgi_blur_pipe,
            vol_bgl,
            vol_pipe,
            comp_pipe,
            dof_bgl,
            dof_pipe,
            dummy_depth_1x_view,
            dummy_depth_msaa_view,
            dummy_rgba16_view,
            _dummies: vec![d_1x, d_msaa, d_rgba16],
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn encode_all<'a>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        uniforms: &ScreenFxUniformsGpu,
        lights_ubuf: &wgpu::Buffer,
        shadow_data_ubuf: &wgpu::Buffer,
        ies_lut_ubuf: &wgpu::Buffer,
        is_msaa: bool,
        src_depth_view: &wgpu::TextureView,
        hdr_resolve_view: &wgpu::TextureView,
        normal_rough_view: &wgpu::TextureView,
        albedo_metallic_view: &wgpu::TextureView,
        dir_csm_array_view: &wgpu::TextureView,
        local_shadow_array_view: &wgpu::TextureView,
        point_shadow_array_view: &wgpu::TextureView,
        shadow_sampler: &wgpu::Sampler,
        targets: &'a ScreenFxTargets,
    ) -> (&'a wgpu::Texture, &'a wgpu::TextureView) {
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(uniforms));

        // 1. Resolve Depth32Float -> R32Float
        let (d1x, dmsaa, dpipe) = if is_msaa {
            (
                &self.dummy_depth_1x_view,
                src_depth_view,
                &self.depth_pipe_msaa,
            )
        } else {
            (
                src_depth_view,
                &self.dummy_depth_msaa_view,
                &self.depth_pipe_1x,
            )
        };
        let depth_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("m2-depth-bg"),
            layout: &self.depth_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(d1x),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(dmsaa),
                },
            ],
        });
        run_fs_pass(
            encoder,
            "m2-depth-resolve",
            dpipe,
            &depth_bg,
            &targets.depth_r32_view,
        );

        // 2. GTAO + Bilateral Blur
        let gtao_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("m2-gtao-bg"),
            layout: &self.gtao_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&targets.depth_r32_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(normal_rough_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.dummy_rgba16_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.lin_sampler),
                },
            ],
        });
        run_fs_pass(
            encoder,
            "m2-gtao",
            &self.gtao_pipe,
            &gtao_bg,
            &targets.gtao_raw_view,
        );

        let gtao_blur_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("m2-gtao-blur-bg"),
            layout: &self.gtao_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&targets.depth_r32_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(normal_rough_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&targets.gtao_raw_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.lin_sampler),
                },
            ],
        });
        run_fs_pass(
            encoder,
            "m2-gtao-blur",
            &self.gtao_blur_pipe,
            &gtao_blur_bg,
            &targets.gtao_blur_view,
        );

        // 3. Screen-Space Reflections (SSR)
        let ssr_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("m2-ssr-bg"),
            layout: &self.ssr_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(hdr_resolve_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&targets.depth_r32_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(normal_rough_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.lin_sampler),
                },
            ],
        });
        run_fs_pass(
            encoder,
            "m2-ssr",
            &self.ssr_pipe,
            &ssr_bg,
            &targets.ssr_view,
        );

        // 3b. Bilateral Spatial Denoise on SSR reflections (eliminates hit/miss water confetti)
        let ssr_blur_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("m2-ssr-blur-bg"),
            layout: &self.ssr_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&targets.ssr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&targets.depth_r32_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(normal_rough_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.lin_sampler),
                },
            ],
        });
        run_fs_pass(
            encoder,
            "m2-ssr-blur",
            &self.ssr_blur_pipe,
            &ssr_blur_bg,
            &targets.ssr_blur_view,
        );

        // 3c. Milestone 7 Half-Res Screen-Space Global Illumination (SSGI) + Bilateral Denoise
        run_fs_pass(
            encoder,
            "m7-ssgi",
            &self.ssgi_pipe,
            &ssr_bg,
            &targets.ssgi_half_view,
        );
        let ssgi_blur_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("m7-ssgi-blur-bg"),
            layout: &self.ssr_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&targets.ssgi_half_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&targets.depth_r32_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(normal_rough_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.lin_sampler),
                },
            ],
        });
        run_fs_pass(
            encoder,
            "m7-ssgi-blur",
            &self.ssgi_blur_pipe,
            &ssgi_blur_bg,
            &targets.ssgi_blur_view,
        );

        // 4. Half-Res Shadow-Sampled Volumetric Fog & God Rays
        let vol_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("m2-vol-bg"),
            layout: &self.vol_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: lights_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&targets.depth_r32_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(dir_csm_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(local_shadow_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(hdr_resolve_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&targets.gtao_blur_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&targets.ssr_blur_view),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::TextureView(&self.dummy_rgba16_view),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: wgpu::BindingResource::Sampler(&self.lin_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&self.dummy_rgba16_view),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: wgpu::BindingResource::TextureView(point_shadow_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: shadow_data_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: ies_lut_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: wgpu::BindingResource::TextureView(albedo_metallic_view),
                },
                wgpu::BindGroupEntry {
                    binding: 16,
                    resource: wgpu::BindingResource::TextureView(normal_rough_view),
                },
            ],
        });
        run_fs_pass(
            encoder,
            "m2-volumetric",
            &self.vol_pipe,
            &vol_bg,
            &targets.vol_half_view,
        );

        // 5. Full-Res Composite (HDR * Multi-Bounce GTAO * SkyVis * Contact Shadows + SSGI + F0-Tinted SSR + Volumetric)
        let comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("m2-comp-bg"),
            layout: &self.vol_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: lights_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&targets.depth_r32_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(dir_csm_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(local_shadow_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(hdr_resolve_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&targets.gtao_blur_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&targets.ssr_blur_view),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::TextureView(&targets.vol_half_view),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: wgpu::BindingResource::Sampler(&self.lin_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&targets.ssgi_blur_view),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: wgpu::BindingResource::TextureView(point_shadow_array_view),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: shadow_data_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: ies_lut_ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: wgpu::BindingResource::TextureView(albedo_metallic_view),
                },
                wgpu::BindGroupEntry {
                    binding: 16,
                    resource: wgpu::BindingResource::TextureView(normal_rough_view),
                },
            ],
        });
        run_fs_pass(
            encoder,
            "m2-composite",
            &self.comp_pipe,
            &comp_bg,
            &targets.composite_hdr_view,
        );

        // 6. Physical Optical Bokeh Depth of Field (skips directly when aperture_fstop == 0)
        if uniforms.dof_params[1] > 0.05 && uniforms.clip_planes[2] >= 0.5 {
            let dof_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("m2-dof-bg"),
                layout: &self.dof_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&targets.composite_hdr_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&targets.depth_r32_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.lin_sampler),
                    },
                ],
            });
            run_fs_pass(
                encoder,
                "m2-dof",
                &self.dof_pipe,
                &dof_bg,
                &targets.dof_hdr_view,
            );
            (&targets.dof_hdr_tex, &targets.dof_hdr_view)
        } else {
            (&targets.composite_hdr_tex, &targets.composite_hdr_view)
        }
    }
}

fn run_fs_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipe: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
    dst: &wgpu::TextureView,
) {
    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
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
    rpass.set_pipeline(pipe);
    rpass.set_bind_group(0, bg, &[]);
    rpass.draw(0..3, 0..1);
}

fn u_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn tex_f_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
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

fn tex_unfilterable_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn tex_depth_array_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn cmp_sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
        count: None,
    }
}
