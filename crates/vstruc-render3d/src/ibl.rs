//! GPU Compute Image-Based Lighting (IBL) baker:
//! Supports both Radiance `.hdr` equirectangular environment maps and procedural physical skies.

use crate::context::GpuContext;
use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::path::Path;
use vstruc_core::{Environment3dSpec, SkyPreset3d};

const ENV_SIZE: u32 = 256;
const IRR_SIZE: u32 = 32;
const PREFILTER_SIZE: u32 = 128;
const PREFILTER_MIPS: u32 = 5;
const BRDF_SIZE: u32 = 128;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct IblParamsGpu {
    sun_dir: [f32; 4],
    extra: [f32; 4],
}

pub struct BakedIbl {
    pub env_cube_view: wgpu::TextureView,
    pub irradiance_view: wgpu::TextureView,
    pub prefilter_view: wgpu::TextureView,
    pub brdf_lut_view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    _env_tex: wgpu::Texture,
    _irr_tex: wgpu::Texture,
    _prefilter_tex: wgpu::Texture,
    _brdf_tex: wgpu::Texture,
}

pub struct IblBaker {
    bgl: wgpu::BindGroupLayout,
    env_pipeline: wgpu::ComputePipeline,
    irr_pipeline: wgpu::ComputePipeline,
    prefilter_pipeline: wgpu::ComputePipeline,
    brdf_pipeline: wgpu::ComputePipeline,
    linear_sampler: wgpu::Sampler,
    dummy_equirect_view: wgpu::TextureView,
    dummy_cube_view: wgpu::TextureView,
    dummy_cube_storage: wgpu::TextureView,
    dummy_lut_storage: wgpu::TextureView,
    _dummies: Vec<wgpu::Texture>,
}

impl IblBaker {
    pub fn new(ctx: &GpuContext) -> Self {
        let device = &ctx.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vstruc-ibl-bake-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/ibl_bake.wgsl").into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ibl-bake-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ibl-bake-layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let make_pipe = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ibl-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // Dummy textures so we never alias read & write bindings on the same resource
        let dummy_eq = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ibl-dummy-eq"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let dummy_cube = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ibl-dummy-cube"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_cube_w = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ibl-dummy-cube-w"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let dummy_lut_w = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ibl-dummy-lut-w"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });

        let dummy_equirect_view = dummy_eq.create_view(&Default::default());
        let dummy_cube_view = dummy_cube.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let dummy_cube_storage = dummy_cube_w.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let dummy_lut_storage = dummy_lut_w.create_view(&Default::default());

        Self {
            bgl,
            env_pipeline: make_pipe("bake_env_cubemap"),
            irr_pipeline: make_pipe("bake_irradiance"),
            prefilter_pipeline: make_pipe("bake_prefilter"),
            brdf_pipeline: make_pipe("bake_brdf_lut"),
            linear_sampler,
            dummy_equirect_view,
            dummy_cube_view,
            dummy_cube_storage,
            dummy_lut_storage,
            _dummies: vec![dummy_eq, dummy_cube, dummy_cube_w, dummy_lut_w],
        }
    }

    pub fn bake(
        &self,
        ctx: &GpuContext,
        env: &Environment3dSpec,
        base_dir: &Path,
    ) -> Result<BakedIbl> {
        let device = &ctx.device;
        let queue = &ctx.queue;

        let (hdri_tex_opt, use_hdri) = if let Some(path) = &env.hdri_path {
            let resolved = if path.is_absolute() {
                path.clone()
            } else {
                base_dir.join(path)
            };
            let tex = load_hdr_equirect_texture(device, queue, &resolved)?;
            (Some(tex), 1.0f32)
        } else {
            (None, 0.0f32)
        };
        let eq_view = hdri_tex_opt
            .as_ref()
            .map(|t| t.create_view(&Default::default()));
        let eq_ref = eq_view.as_ref().unwrap_or(&self.dummy_equirect_view);

        let elev = env.sun_elevation_deg.to_radians();
        let azim = env.sun_azimuth_deg.to_radians();
        let sun_dir = Vec3::new(
            elev.cos() * azim.sin(),
            elev.sin(),
            elev.cos() * azim.cos(),
        )
        .normalize();
        let preset_id = match env.sky {
            SkyPreset3d::NightOvercast => 0.0,
            SkyPreset3d::ClearDay => 1.0,
            SkyPreset3d::GoldenHour => 2.0,
            SkyPreset3d::RainyOvercast => 3.0,
            SkyPreset3d::StudioNeutral => 4.0,
        };

        let make_cube = |label: &str, size: u32, mips: u32| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 6,
                },
                mip_level_count: mips,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
        };

        let env_tex = make_cube("ibl-env-cube", ENV_SIZE, 1);
        let irr_tex = make_cube("ibl-irr-cube", IRR_SIZE, 1);
        let prefilter_tex = make_cube("ibl-prefilter-cube", PREFILTER_SIZE, PREFILTER_MIPS);
        let brdf_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ibl-brdf-lut"),
            size: wgpu::Extent3d {
                width: BRDF_SIZE,
                height: BRDF_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });

        let env_storage = env_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let env_cube_view = env_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let irr_storage = irr_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let brdf_storage = brdf_tex.create_view(&Default::default());

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("ibl-bake-encoder"),
        });

        // Pass 1: Bake environment cubemap (sky or HDRI)
        self.dispatch_pass(
            device,
            &mut encoder,
            &self.env_pipeline,
            IblParamsGpu {
                sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, preset_id],
                extra: [use_hdri, 0.0, 1.0, ENV_SIZE as f32],
            },
            eq_ref,
            &self.dummy_cube_view,
            &env_storage,
            &self.dummy_lut_storage,
            ENV_SIZE,
            6,
        );

        // Pass 2: Bake diffuse irradiance cubemap
        self.dispatch_pass(
            device,
            &mut encoder,
            &self.irr_pipeline,
            IblParamsGpu {
                sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, preset_id],
                extra: [0.0, 0.0, 1.0, IRR_SIZE as f32],
            },
            &self.dummy_equirect_view,
            &env_cube_view,
            &irr_storage,
            &self.dummy_lut_storage,
            IRR_SIZE,
            6,
        );

        // Pass 3: Bake GGX prefiltered specular cubemap mips
        for mip in 0..PREFILTER_MIPS {
            let mip_size = (PREFILTER_SIZE >> mip).max(1);
            let roughness = mip as f32 / (PREFILTER_MIPS - 1) as f32;
            let mip_storage = prefilter_tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                base_mip_level: mip,
                mip_level_count: Some(1),
                ..Default::default()
            });
            self.dispatch_pass(
                device,
                &mut encoder,
                &self.prefilter_pipeline,
                IblParamsGpu {
                    sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, preset_id],
                    extra: [0.0, roughness, 1.0, mip_size as f32],
                },
                &self.dummy_equirect_view,
                &env_cube_view,
                &mip_storage,
                &self.dummy_lut_storage,
                mip_size,
                6,
            );
        }

        // Pass 4: Bake split-sum BRDF LUT
        self.dispatch_pass(
            device,
            &mut encoder,
            &self.brdf_pipeline,
            IblParamsGpu {
                sun_dir: [0.0; 4],
                extra: [0.0, 0.0, 1.0, BRDF_SIZE as f32],
            },
            &self.dummy_equirect_view,
            &self.dummy_cube_view,
            &self.dummy_cube_storage,
            &brdf_storage,
            BRDF_SIZE,
            1,
        );

        queue.submit(Some(encoder.finish()));

        let irradiance_view = irr_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let prefilter_view = prefilter_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });
        let brdf_lut_view = brdf_tex.create_view(&Default::default());

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ibl-sample-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Ok(BakedIbl {
            env_cube_view,
            irradiance_view,
            prefilter_view,
            brdf_lut_view,
            sampler,
            _env_tex: env_tex,
            _irr_tex: irr_tex,
            _prefilter_tex: prefilter_tex,
            _brdf_tex: brdf_tex,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn dispatch_pass(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        params: IblParamsGpu,
        eq_view: &wgpu::TextureView,
        cube_view: &wgpu::TextureView,
        out_cube: &wgpu::TextureView,
        out_lut: &wgpu::TextureView,
        size: u32,
        z_layers: u32,
    ) {
        use wgpu::util::DeviceExt;
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ibl-params-buf"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ibl-pass-bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubuf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(eq_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(cube_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(out_cube),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(out_lut),
                },
            ],
        });
        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("ibl-compute-pass"),
            timestamp_writes: None,
        });
        cpass.set_pipeline(pipeline);
        cpass.set_bind_group(0, &bg, &[]);
        let wg = size.div_ceil(8);
        cpass.dispatch_workgroups(wg, wg, z_layers);
    }
}

fn load_hdr_equirect_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    path: &Path,
) -> Result<wgpu::Texture> {
    let img = image::open(path)
        .with_context(|| format!("Failed to decode HDRI environment map {}", path.display()))?
        .into_rgb32f();
    let (w, h) = img.dimensions();
    let mut f16_bytes = Vec::with_capacity((w * h * 8) as usize);
    for px in img.pixels() {
        for c in [px[0], px[1], px[2], 1.0f32] {
            f16_bytes.extend_from_slice(&f32_to_f16_bits(c).to_le_bytes());
        }
    }
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hdri-equirect"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &f16_bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * 8),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    Ok(tex)
}

/// IEEE 754 float32 -> float16 bit conversion (pure Rust, zero extra crates).
fn f32_to_f16_bits(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mant = bits & 0x007f_ffff;
    if exp <= 0 {
        sign
    } else if exp >= 31 {
        sign | 0x7bff // clamp to max finite f16 instead of Inf
    } else {
        sign | ((exp as u16) << 10) | ((mant >> 13) as u16)
    }
}
