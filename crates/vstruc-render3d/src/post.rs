//! HDR Dual-Kawase Bloom + Physical Exposure + AgX / ACES / Reinhard Tone Mapping + RGBA8 Readback.

use crate::context::GpuContext;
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
    params0: [f32; 4],
    params1: [f32; 4],
}

pub struct PostProcessor {
    bloom_bgl: wgpu::BindGroupLayout,
    bloom_prefilter_pipe: wgpu::RenderPipeline,
    bloom_down_pipe: wgpu::RenderPipeline,
    bloom_up_pipe: wgpu::RenderPipeline,
    post_bgl: wgpu::BindGroupLayout,
    post_pipe: wgpu::RenderPipeline,
    linear_sampler: wgpu::Sampler,
}

pub struct PostTargets {
    pub width: u32,
    pub height: u32,
    bloom_mips: Vec<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
    pub ldr_tex: wgpu::Texture,
    pub ldr_view: wgpu::TextureView,
    pub readback_buf: wgpu::Buffer,
    pub padded_bytes_per_row: u32,
}

impl PostTargets {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let mut bloom_mips = Vec::new();
        let mut mw = (width / 2).max(2);
        let mut mh = (height / 2).max(2);
        for level in 0..4 {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&format!("bloom-mip-{level}")),
                size: wgpu::Extent3d {
                    width: mw,
                    height: mh,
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
            bloom_mips.push((tex, view, mw, mh));
            mw = (mw / 2).max(2);
            mh = (mh / 2).max(2);
        }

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
            label: Some("vstruc-bloom-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/bloom.wgsl").into()),
        });
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-post-agx-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/post_agx.wgsl").into()),
        });

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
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

        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post-agx-bgl"),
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("post-agx-layout"),
            bind_group_layouts: &[&post_bgl],
            push_constant_ranges: &[],
        });
        let post_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("post-agx-pipeline"),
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

        Self {
            bloom_bgl,
            bloom_prefilter_pipe: make_bloom_pipe("fs_prefilter", false),
            bloom_down_pipe: make_bloom_pipe("fs_downsample", false),
            bloom_up_pipe: make_bloom_pipe("fs_upsample", true),
            post_bgl,
            post_pipe,
            linear_sampler,
        }
    }

    pub fn encode_post_and_copy(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        hdr_view: &wgpu::TextureView,
        targets: &PostTargets,
        exposure_ev: f32,
        post: &Post3dSpec,
    ) {
        use wgpu::util::DeviceExt;

        // 1. Bright prefilter -> bloom mip 0
        self.run_bloom_pass(
            device,
            encoder,
            &self.bloom_prefilter_pipe,
            hdr_view,
            &targets.bloom_mips[0].1,
            BloomParamsGpu {
                texel_size: [1.0 / targets.width as f32, 1.0 / targets.height as f32],
                threshold: post.bloom_threshold.max(0.1),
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

        // 3. Additive upsample chain 3 -> 2 -> 1 -> 0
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

        // 4. Final tone map & color grade pass
        let tm_mode = match post.tone_map {
            ToneMapMode::Agx => 0.0,
            ToneMapMode::Aces => 1.0,
            ToneMapMode::Reinhard => 2.0,
        };
        let u = PostUniformsGpu {
            params0: [
                2.0f32.powf(exposure_ev),
                post.bloom_intensity.max(0.0),
                post.vignette.clamp(0.0, 1.0),
                post.chromatic_aberration.clamp(0.0, 0.02),
            ],
            params1: [
                tm_mode,
                post.saturation.clamp(0.0, 2.0),
                post.contrast.clamp(0.5, 1.8),
                0.0,
            ],
        };
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("post-uniform-buf"),
            contents: bytemuck::bytes_of(&u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post-agx-bg"),
            layout: &self.post_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&targets.bloom_mips[0].1),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
            ],
        });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post-agx-pass"),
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

        // 5. Copy LDR RGBA8 texture to CPU-readable staging buffer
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
            .map_err(|e| anyhow!("GPU readback channel closed: {e}"))?
            .map_err(|e| anyhow!("GPU readback map failed: {e:?}"))?;

        let data = slice.get_mapped_range();
        let row_bytes = (targets.width * 4) as usize;
        let stride = targets.padded_bytes_per_row as usize;
        let mut out = vec![0u8; row_bytes * targets.height as usize];
        for y in 0..targets.height as usize {
            let src_start = y * stride;
            let dst_start = y * row_bytes;
            out[dst_start..dst_start + row_bytes]
                .copy_from_slice(&data[src_start..src_start + row_bytes]);
        }
        drop(data);
        targets.readback_buf.unmap();
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_bloom_pass(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        params: BloomParamsGpu,
        load_op: wgpu::LoadOp<wgpu::Color>,
    ) {
        use wgpu::util::DeviceExt;
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("bloom-params-buf"),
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
        rpass.set_pipeline(pipeline);
        rpass.set_bind_group(0, &bg, &[]);
        rpass.draw(0..3, 0..1);
    }
}
