//! Milestone 5: Unified Depth-Tested GPU 3D Venue VFX Pipeline (`SceneVfxPipeline`).
//! Renders Snowfall, Rain, Smoke/Steam, HDR Embers/Fireflies, Dust Motes, and Ground Mist
//! into the HDR render target before Bloom & AgX — identically across `raster_pbr` and `pathtrace`.

use crate::context::GpuContext;
use crate::lighting::{resolve_light, IesTablePacker, ResolvedLightKind};
use crate::math::EvaluatedCamera;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::path::Path;
use vstruc_core::{Light3dSpec, SceneVfx3dSpec};

const MAX_LIGHTS: usize = 32;
const MAX_EMITTERS: usize = 64;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct VfxFrameUniformsGpu {
    view_proj: [[f32; 4]; 4],
    inv_proj: [[f32; 4]; 4],
    cam_pos_time: [f32; 4],
    cam_right_near: [f32; 4],
    cam_up_far: [f32; 4],
    cam_fwd_mode: [f32; 4],
    res_lights: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct VfxLightGpu {
    pos_type: [f32; 4],
    dir_range: [f32; 4],
    color_int: [f32; 4],
    spot_params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct VfxLightBufferGpu {
    lights: [VfxLightGpu; MAX_LIGHTS],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct VfxEmitterUniformGpu {
    pos_kind: [f32; 4],
    wind_param0: [f32; 4],
    color_opacity: [f32; 4],
    shape_params: [f32; 4],
    meta_params: [f32; 4],
}

pub struct SceneVfxPipeline {
    frame_ubuf: wgpu::Buffer,
    lights_ubuf: wgpu::Buffer,
    emitter_slab_buf: wgpu::Buffer,
    emitter_stride: u32,
    frame_bgl: wgpu::BindGroupLayout,
    _emitter_bgl: wgpu::BindGroupLayout,
    emitter_bg: wgpu::BindGroup,
    alpha_pipe: wgpu::RenderPipeline,
    additive_pipe: wgpu::RenderPipeline,
}

impl SceneVfxPipeline {
    pub fn new(ctx: &GpuContext) -> Self {
        let device = &ctx.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("m5-vfx-particles-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/particles.wgsl").into()),
        });

        let align = device.limits().min_uniform_buffer_offset_alignment.max(256);
        let raw_sz = std::mem::size_of::<VfxEmitterUniformGpu>() as u32;
        let emitter_stride = raw_sz.div_ceil(align) * align;

        let frame_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx-frame-u"),
            size: std::mem::size_of::<VfxFrameUniformsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lights_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx-lights-u"),
            size: std::mem::size_of::<VfxLightBufferGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let emitter_slab_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx-emitter-slab"),
            size: (emitter_stride as u64) * (MAX_EMITTERS as u64),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let frame_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx-frame-bgl"),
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
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let emitter_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx-emitter-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<VfxEmitterUniformGpu>() as u64,
                    ),
                },
                count: None,
            }],
        });

        let emitter_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vfx-emitter-bg"),
            layout: &emitter_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &emitter_slab_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<VfxEmitterUniformGpu>() as u64),
                }),
            }],
        });

        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfx-pipe-layout"),
            bind_group_layouts: &[&frame_bgl, &emitter_bgl],
            push_constant_ranges: &[],
        });

        let make_pipe = |label: &str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipe_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let alpha_pipe = make_pipe("vfx-alpha-pipe", wgpu::BlendState::ALPHA_BLENDING);
        let additive_pipe = make_pipe(
            "vfx-additive-pipe",
            wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            },
        );

        Self {
            frame_ubuf,
            lights_ubuf,
            emitter_slab_buf,
            emitter_stride,
            frame_bgl,
            _emitter_bgl: emitter_bgl,
            emitter_bg,
            alpha_pipe,
            additive_pipe,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        hdr_target_view: &wgpu::TextureView,
        depth_r32_view: &wgpu::TextureView,
        is_linear_depth: bool,
        cam: &EvaluatedCamera,
        active_lights: &[Light3dSpec],
        vfx_list: &[SceneVfx3dSpec],
        time_sec: f32,
        progress: f32,
        width: u32,
        height: u32,
        seed: u64,
        ibl_intensity: f32,
    ) {
        if vfx_list.is_empty() {
            return;
        }

        let fwd = (cam.target - cam.pos).normalize_or(Vec3::NEG_Z);
        let right = fwd.cross(cam.up).normalize_or(Vec3::X);
        let up = right.cross(fwd).normalize();

        // Upload active lights for dynamic particle scattering (using M12 physical photometry)
        let mut gpu_lights = [VfxLightGpu::zeroed(); MAX_LIGHTS];
        let light_count = active_lights.len().min(MAX_LIGHTS);
        let mut ies_packer = IesTablePacker::new();
        for (li, l) in active_lights.iter().take(MAX_LIGHTS).enumerate() {
            let rl = resolve_light(
                l,
                li,
                progress,
                time_sec,
                0.0,
                Path::new("."),
                &mut ies_packer,
            );
            match rl.kind {
                ResolvedLightKind::Directional => {
                    gpu_lights[li] = VfxLightGpu {
                        pos_type: [0.0, 0.0, 0.0, 0.0],
                        dir_range: [rl.dir.x, rl.dir.y, rl.dir.z, 0.0],
                        color_int: [
                            rl.linear_color[0],
                            rl.linear_color[1],
                            rl.linear_color[2],
                            rl.scene_intensity,
                        ],
                        spot_params: [0.0; 4],
                    };
                }
                ResolvedLightKind::Point => {
                    gpu_lights[li] = VfxLightGpu {
                        pos_type: [rl.pos.x, rl.pos.y, rl.pos.z, 1.0],
                        dir_range: [0.0, -1.0, 0.0, rl.range],
                        color_int: [
                            rl.linear_color[0],
                            rl.linear_color[1],
                            rl.linear_color[2],
                            rl.scene_intensity,
                        ],
                        spot_params: [0.0; 4],
                    };
                }
                ResolvedLightKind::Spot => {
                    gpu_lights[li] = VfxLightGpu {
                        pos_type: [rl.pos.x, rl.pos.y, rl.pos.z, 2.0],
                        dir_range: [rl.dir.x, rl.dir.y, rl.dir.z, rl.range],
                        color_int: [
                            rl.linear_color[0],
                            rl.linear_color[1],
                            rl.linear_color[2],
                            rl.scene_intensity,
                        ],
                        spot_params: [rl.cos_inner, rl.cos_outer, 0.0, 0.0],
                    };
                }
                ResolvedLightKind::AreaRect => {
                    let area = (rl.width * rl.height).sqrt().max(0.1);
                    gpu_lights[li] = VfxLightGpu {
                        pos_type: [rl.pos.x, rl.pos.y, rl.pos.z, 1.0],
                        dir_range: [0.0, -1.0, 0.0, rl.range],
                        color_int: [
                            rl.linear_color[0],
                            rl.linear_color[1],
                            rl.linear_color[2],
                            rl.scene_intensity * area,
                        ],
                        spot_params: [0.0; 4],
                    };
                }
            }
        }

        let frame_u = VfxFrameUniformsGpu {
            view_proj: cam.view_proj.to_cols_array_2d(),
            inv_proj: cam.inv_proj.to_cols_array_2d(),
            cam_pos_time: [cam.pos.x, cam.pos.y, cam.pos.z, time_sec],
            cam_right_near: [right.x, right.y, right.z, cam.near],
            cam_up_far: [up.x, up.y, up.z, cam.far],
            cam_fwd_mode: [fwd.x, fwd.y, fwd.z, if is_linear_depth { 1.0 } else { 0.0 }],
            res_lights: [
                width as f32,
                height as f32,
                light_count as f32,
                (seed % 10000) as f32,
            ],
        };
        queue.write_buffer(&self.frame_ubuf, 0, bytemuck::bytes_of(&frame_u));
        queue.write_buffer(
            &self.lights_ubuf,
            0,
            bytemuck::bytes_of(&VfxLightBufferGpu { lights: gpu_lights }),
        );

        let stride = self.emitter_stride as usize;
        let mut slab = Vec::new();
        // (dynamic_offset, instance_count, is_additive)
        let mut draws: Vec<(u32, u32, bool)> = Vec::new();

        for (ei, spec) in vfx_list.iter().take(MAX_EMITTERS).enumerate() {
            let em_seed = ((seed.wrapping_add((ei as u64 + 1) * 9973)) % 9973) as f32 * 0.13 + 1.0;
            let (u, count, is_additive) = match spec {
                SceneVfx3dSpec::Snowfall {
                    density,
                    size,
                    wind,
                    turbulence,
                    color,
                    volume_radius,
                } => {
                    let c = (density.clamp(0.0, 2.5) * 2600.0).round() as u32;
                    (
                        VfxEmitterUniformGpu {
                            pos_kind: [0.0, 0.0, 0.0, 0.0],
                            wind_param0: [
                                wind[0],
                                wind[1],
                                wind[2],
                                volume_radius.clamp(6.0, 48.0),
                            ],
                            color_opacity: [color[0], color[1], color[2], 0.90],
                            shape_params: [size.clamp(0.012, 0.22), turbulence.max(0.0), 1.0, 0.0],
                            meta_params: [c as f32, em_seed, 0.25, ibl_intensity],
                        },
                        c.clamp(0, 6500),
                        false,
                    )
                }
                SceneVfx3dSpec::Rain {
                    density,
                    streak_length,
                    wind,
                    color,
                    volume_radius,
                } => {
                    let c = (density.clamp(0.0, 2.5) * 2000.0).round() as u32;
                    (
                        VfxEmitterUniformGpu {
                            pos_kind: [0.0, 0.0, 0.0, 1.0],
                            wind_param0: [
                                wind[0],
                                wind[1],
                                wind[2],
                                volume_radius.clamp(6.0, 42.0),
                            ],
                            color_opacity: [color[0], color[1], color[2], 0.72],
                            shape_params: [0.011, 0.0, 1.0, streak_length.clamp(0.15, 1.8)],
                            meta_params: [c as f32, em_seed, 0.20, ibl_intensity],
                        },
                        c.clamp(0, 5000),
                        true,
                    )
                }
                SceneVfx3dSpec::Smoke {
                    pos,
                    emit_radius,
                    rise_height,
                    rise_speed,
                    spread,
                    wind,
                    color,
                    opacity,
                    particle_size,
                    count,
                } => {
                    let c = (*count).clamp(4, 320);
                    let ps = particle_size.clamp(0.15, 6.0);
                    (
                        VfxEmitterUniformGpu {
                            pos_kind: [pos[0], pos[1], pos[2], 2.0],
                            wind_param0: [wind[0], wind[1], wind[2], rise_height.max(0.5)],
                            color_opacity: [color[0], color[1], color[2], opacity.clamp(0.01, 1.0)],
                            shape_params: [
                                ps,
                                spread.max(0.05),
                                rise_speed.max(0.05),
                                emit_radius.max(0.02),
                            ],
                            meta_params: [c as f32, em_seed, ps * 1.15, ibl_intensity],
                        },
                        c,
                        false,
                    )
                }
                SceneVfx3dSpec::Embers {
                    pos,
                    spread_radius,
                    height,
                    rise_speed,
                    color,
                    intensity,
                    size,
                    count,
                    pulse_speed,
                } => {
                    let c = (*count).clamp(4, 1500);
                    (
                        VfxEmitterUniformGpu {
                            pos_kind: [pos[0], pos[1], pos[2], 3.0],
                            wind_param0: [0.0, 0.0, 0.0, height.max(0.4)],
                            color_opacity: [color[0], color[1], color[2], intensity.max(0.1)],
                            shape_params: [
                                size.clamp(0.01, 0.35),
                                spread_radius.max(0.2),
                                *rise_speed,
                                pulse_speed.max(0.2),
                            ],
                            meta_params: [c as f32, em_seed, 0.18, ibl_intensity],
                        },
                        c,
                        true,
                    )
                }
                SceneVfx3dSpec::DustMotes {
                    density,
                    color,
                    intensity,
                    size,
                    volume_radius,
                } => {
                    let c = (density.clamp(0.0, 2.5) * 900.0).round() as u32;
                    (
                        VfxEmitterUniformGpu {
                            pos_kind: [0.0, 0.0, 0.0, 4.0],
                            wind_param0: [0.0, 0.0, 0.0, volume_radius.clamp(4.0, 32.0)],
                            color_opacity: [color[0], color[1], color[2], intensity.max(0.1)],
                            shape_params: [size.clamp(0.008, 0.18), 1.0, 1.0, 0.0],
                            meta_params: [c as f32, em_seed, 0.18, ibl_intensity],
                        },
                        c.clamp(0, 2500),
                        true,
                    )
                }
                SceneVfx3dSpec::GroundMist {
                    height,
                    thickness,
                    radius,
                    center,
                    color,
                    opacity,
                    drift_speed,
                } => {
                    let c = 135u32;
                    let sz = (radius * 0.24).clamp(1.1, 4.8);
                    (
                        VfxEmitterUniformGpu {
                            pos_kind: [center[0], *height, center[2], 5.0],
                            wind_param0: [0.0, 0.0, 0.0, radius.clamp(1.5, 60.0)],
                            color_opacity: [
                                color[0],
                                color[1],
                                color[2],
                                opacity.clamp(0.01, 0.85),
                            ],
                            shape_params: [
                                sz,
                                1.0,
                                drift_speed.max(0.02),
                                thickness.clamp(0.15, 4.0),
                            ],
                            meta_params: [c as f32, em_seed, 1.45, ibl_intensity],
                        },
                        c,
                        false,
                    )
                }
            };
            if count == 0 {
                continue;
            }
            let off = slab.len() as u32;
            slab.resize(slab.len() + stride, 0u8);
            let raw = bytemuck::bytes_of(&u);
            slab[off as usize..off as usize + raw.len()].copy_from_slice(raw);
            draws.push((off, count, is_additive));
        }

        if draws.is_empty() {
            return;
        }
        queue.write_buffer(&self.emitter_slab_buf, 0, &slab);

        let frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vfx-frame-bg"),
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
                    resource: wgpu::BindingResource::TextureView(depth_r32_view),
                },
            ],
        });

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("m5-scene-vfx-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        rpass.set_bind_group(0, &frame_bg, &[]);
        // Render alpha-blended atmospheric layers (ground mist, smoke, snowfall) first, then additive HDR glows
        for &(off, count, is_add) in &draws {
            if !is_add {
                rpass.set_pipeline(&self.alpha_pipe);
                rpass.set_bind_group(1, &self.emitter_bg, &[off]);
                rpass.draw(0..6, 0..count);
            }
        }
        for &(off, count, is_add) in &draws {
            if is_add {
                rpass.set_pipeline(&self.additive_pipe);
                rpass.set_bind_group(1, &self.emitter_bg, &[off]);
                rpass.draw(0..6, 0..count);
            }
        }
    }
}
