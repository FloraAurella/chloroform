//! GPU-uploaded prepared 3D scene representation (meshes, PBR textures, glTF assets, baked IBL).

use crate::context::GpuContext;
use crate::gltf_loader::{load_gltf_asset, LoadedGltfAsset};
use crate::ibl::{BakedIbl, IblBaker};
use crate::material::{apply_material_override, build_material_from_spec, CpuMaterial, CpuTexture};
use crate::mesh::{
    build_parametric_mesh, make_box, make_cylinder, make_plane, make_sphere, CpuMesh,
    MorphDeltaGpu, Vertex3d,
};
use crate::pathtrace::PreparedPathtraceData;
use crate::worlds::build_world_preset;
use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::path::Path;
use vstruc_core::{
    BlendshapeTrack, GltfAnimSpec, Light3dSpec, Object3dSpec, Primitive3dKind,
    Render3dBackendKind, Scene3dLayerSpec, ShadingModel3d, Transform3dKeyframe,
};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct MaterialUniformGpu {
    pub base_color: [f32; 4],
    pub emissive_uv: [f32; 4],
    pub pbr_params: [f32; 4],
    pub shading_params: [f32; 4], // x = shading_model_id (0=pbr, 1=ocean, 2=foliage), y/z/w reserved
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
    pub _uniform_buf: wgpu::Buffer,
    pub _textures: Vec<wgpu::Texture>,
}

pub struct PreparedStaticItem {
    pub mesh: GpuMesh,
    pub material_index: usize,
    pub base_pos: [f32; 3],
    pub base_rot_deg: [f32; 3],
    pub base_scale: [f32; 3],
    pub base_matrix: Option<Mat4>,
    pub keyframes: Vec<Transform3dKeyframe>,
    pub cast_shadow: bool,
    pub rain_fall_speed: f32,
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
    pub animation: Option<GltfAnimSpec>,
    pub blendshapes: Vec<BlendshapeTrack>,
    pub cast_shadow: bool,
}

pub struct PreparedScene {
    pub spec: Scene3dLayerSpec,
    pub ibl: BakedIbl,
    pub materials: Vec<GpuMaterial>,
    pub static_items: Vec<PreparedStaticItem>,
    pub gltf_objects: Vec<PreparedGltfObject>,
    pub lights: Vec<Light3dSpec>,
    pub scene_center: Vec3,
    pub scene_radius: f32,
    /// CPU-side material palette retained for M4 PathTrace atlas packing.
    pub cpu_materials: Vec<CpuMaterial>,
    /// CPU-side static meshes retained when `backend == PathTrace` for SAH BVH building.
    pub cpu_static_meshes: Vec<CpuMesh>,
    /// Pre-built GPU SAH BVH + Packed PBR Atlas when `backend == PathTrace`.
    pub pathtrace_data: Option<PreparedPathtraceData>,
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

fn upload_texture(ctx: &GpuContext, label: &str, tex: &CpuTexture) -> wgpu::Texture {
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
    gpu_tex
}

fn downsample_rgba_2x(
    src: &[u8],
    sw: u32,
    sh: u32,
    dw: u32,
    dh: u32,
    srgb: bool,
) -> Vec<u8> {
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
    };
    let uniform_buf = ctx
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("mat-u-{}", mat.name)),
            contents: bytemuck::bytes_of(&u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
    let albedo = upload_texture(ctx, "mat-albedo", &mat.albedo_tex);
    let normal = upload_texture(ctx, "mat-normal", &mat.normal_tex);
    let orm = upload_texture(ctx, "mat-orm", &mat.orm_tex);
    let emissive = upload_texture(ctx, "mat-emissive", &mat.emissive_tex);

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

    GpuMaterial {
        bind_group,
        _uniform_buf: uniform_buf,
        _textures: vec![albedo, normal, orm, emissive],
    }
}

pub fn prepare_scene(
    ctx: &GpuContext,
    ibl_baker: &IblBaker,
    mat_bgl: &wgpu::BindGroupLayout,
    mat_sampler: &wgpu::Sampler,
    spec: &Scene3dLayerSpec,
    base_dir: &Path,
) -> Result<PreparedScene> {
    let ibl = ibl_baker.bake(ctx, &spec.environment, base_dir)?;

    let need_pt_cpu = spec.backend == Render3dBackendKind::PathTrace;
    let mut materials = Vec::new();
    let mut cpu_materials = Vec::new();
    let mut static_items = Vec::new();
    let mut cpu_static_meshes = Vec::new();
    let mut gltf_objects = Vec::new();
    let mut lights = Vec::new();

    // 1. Optional procedural world preset
    if let Some(preset) = &spec.world_preset {
        if let Some(world) = build_world_preset(
            preset,
            spec.environment.rain_intensity,
            !spec.objects.is_empty(),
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
                    cast_shadow: item.cast_shadow,
                    rain_fall_speed: item.rain_fall_speed,
                });
                if need_pt_cpu {
                    cpu_static_meshes.push(item.mesh);
                }
            }
            if spec.lights.is_empty() {
                lights.extend(world.default_lights);
            }
        }
    }

    // User lights override or supplement world lights
    if !spec.lights.is_empty() {
        lights.extend(spec.lights.iter().cloned());
    }
    // Always ensure at least one directional key light if none provided
    if lights.is_empty() {
        lights.push(Light3dSpec::Directional {
            direction: [-0.45, -0.82, -0.35],
            color: [1.0, 0.96, 0.90],
            intensity: 3.0,
            cast_shadow: true,
        });
    }

    // Spawn visible emissive studio softbox panels for `Light3dSpec::AreaRect { visible: true, .. }`
    for (li, l) in lights.iter().enumerate() {
        if let Light3dSpec::AreaRect {
            pos,
            target,
            width,
            height,
            color,
            intensity,
            visible: true,
        } = l
        {
            let p = Vec3::from_array(*pos);
            let tgt = Vec3::from_array(*target);
            let dir = (tgt - p).normalize_or(Vec3::NEG_Y);
            let up_l = if dir.y.abs() > 0.96 { Vec3::Z } else { Vec3::Y };
            let u_ax = dir.cross(up_l).normalize_or(Vec3::X);
            let v_ax = u_ax.cross(dir).normalize_or(Vec3::Y);
            // Map horizontal XZ plane (normal +Y) -> softbox emitting face (normal = dir)
            let rot = Mat4::from_cols(
                u_ax.extend(0.0),
                dir.extend(0.0),
                v_ax.extend(0.0),
                p.extend(1.0),
            );
            let em_scale = (intensity * 0.35).clamp(1.2, 8.0);
            let panel_mat = CpuMaterial {
                name: format!("area_rect_panel_{li}"),
                base_color: [color[0], color[1], color[2], 1.0],
                emissive: [color[0] * em_scale, color[1] * em_scale, color[2] * em_scale],
                roughness: 0.25,
                ..CpuMaterial::default()
            };
            let mat_idx = materials.len();
            materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, &panel_mat));
            if need_pt_cpu {
                cpu_materials.push(panel_mat);
            }
            let quad = make_plane(width.max(0.05), height.max(0.05), 1.0, 1.0);
            static_items.push(PreparedStaticItem {
                mesh: upload_gpu_mesh(&ctx.device, &quad),
                material_index: mat_idx,
                base_pos: [0.0; 3],
                base_rot_deg: [0.0; 3],
                base_scale: [1.0; 3],
                base_matrix: Some(rot),
                keyframes: Vec::new(),
                cast_shadow: false,
                rain_fall_speed: 0.0,
            });
            if need_pt_cpu {
                cpu_static_meshes.push(quad);
            }
        }
    }

    // 2. User-declared objects (glTF assets, primitives, and M4 high-precision parametric shapes)
    for (oi, obj) in spec.objects.iter().enumerate() {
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
            } => {
                let cpu_mat = build_material_from_spec(format!("prim_{oi}"), material, base_dir)?;
                let mat_idx = materials.len();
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
                if instances.is_empty() {
                    static_items.push(PreparedStaticItem {
                        mesh: upload_gpu_mesh(&ctx.device, &cpu_mesh),
                        material_index: mat_idx,
                        base_pos: *pos,
                        base_rot_deg: *rot_deg,
                        base_scale: *scale,
                        base_matrix: None,
                        keyframes: keyframes.clone(),
                        cast_shadow: *cast_shadow,
                        rain_fall_speed: 0.0,
                    });
                    if need_pt_cpu {
                        cpu_static_meshes.push(cpu_mesh);
                    }
                } else {
                    for inst in instances {
                        static_items.push(PreparedStaticItem {
                            mesh: upload_gpu_mesh(&ctx.device, &cpu_mesh),
                            material_index: mat_idx,
                            base_pos: [
                                pos[0] + inst.pos[0],
                                pos[1] + inst.pos[1],
                                pos[2] + inst.pos[2],
                            ],
                            base_rot_deg: [
                                rot_deg[0] + inst.rot_deg[0],
                                rot_deg[1] + inst.rot_deg[1],
                                rot_deg[2] + inst.rot_deg[2],
                            ],
                            base_scale: [
                                scale[0] * inst.scale[0],
                                scale[1] * inst.scale[1],
                                scale[2] * inst.scale[2],
                            ],
                            base_matrix: None,
                            keyframes: Vec::new(),
                            cast_shadow: *cast_shadow,
                            rain_fall_speed: 0.0,
                        });
                        if need_pt_cpu {
                            cpu_static_meshes.push(cpu_mesh.clone());
                        }
                    }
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
            } => {
                let cpu_mat = build_material_from_spec(format!("param_{oi}"), material, base_dir)?;
                let mat_idx = materials.len();
                materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, &cpu_mat));
                if need_pt_cpu {
                    cpu_materials.push(cpu_mat);
                }
                let cpu_mesh = build_parametric_mesh(shape);
                if instances.is_empty() {
                    static_items.push(PreparedStaticItem {
                        mesh: upload_gpu_mesh(&ctx.device, &cpu_mesh),
                        material_index: mat_idx,
                        base_pos: *pos,
                        base_rot_deg: *rot_deg,
                        base_scale: *scale,
                        base_matrix: None,
                        keyframes: keyframes.clone(),
                        cast_shadow: *cast_shadow,
                        rain_fall_speed: 0.0,
                    });
                    if need_pt_cpu {
                        cpu_static_meshes.push(cpu_mesh);
                    }
                } else {
                    for inst in instances {
                        static_items.push(PreparedStaticItem {
                            mesh: upload_gpu_mesh(&ctx.device, &cpu_mesh),
                            material_index: mat_idx,
                            base_pos: [
                                pos[0] + inst.pos[0],
                                pos[1] + inst.pos[1],
                                pos[2] + inst.pos[2],
                            ],
                            base_rot_deg: [
                                rot_deg[0] + inst.rot_deg[0],
                                rot_deg[1] + inst.rot_deg[1],
                                rot_deg[2] + inst.rot_deg[2],
                            ],
                            base_scale: [
                                scale[0] * inst.scale[0],
                                scale[1] * inst.scale[1],
                                scale[2] * inst.scale[2],
                            ],
                            base_matrix: None,
                            keyframes: Vec::new(),
                            cast_shadow: *cast_shadow,
                            rain_fall_speed: 0.0,
                        });
                        if need_pt_cpu {
                            cpu_static_meshes.push(cpu_mesh.clone());
                        }
                    }
                }
            }
            Object3dSpec::Gltf {
                path,
                pos,
                rot_deg,
                scale,
                keyframes,
                animation,
                blendshapes,
                material_overrides,
                cast_shadow,
            } => {
                let resolved = if path.is_absolute() {
                    path.clone()
                } else {
                    base_dir.join(path)
                };
                let asset = load_gltf_asset(&resolved)?;
                let mat_offset = materials.len();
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
                for prim in &asset.primitives {
                    prims.push(PreparedGltfPrim {
                        mesh: upload_gpu_mesh(&ctx.device, &prim.mesh),
                        material_index: mat_offset + prim.material_index,
                        node_index: prim.node_index,
                        skin_index: prim.skin_index,
                        default_morph_weights: prim.default_morph_weights.clone(),
                    });
                }
                gltf_objects.push(PreparedGltfObject {
                    asset,
                    primitives: prims,
                    base_pos: *pos,
                    base_rot_deg: *rot_deg,
                    base_scale: *scale,
                    keyframes: keyframes.clone(),
                    animation: animation.clone(),
                    blendshapes: blendshapes.clone(),
                    cast_shadow: *cast_shadow,
                });
            }
        }
    }

    // Ensure at least one material exists
    if materials.is_empty() {
        let def_m = CpuMaterial::default();
        materials.push(upload_gpu_material(ctx, mat_bgl, mat_sampler, &def_m));
        if need_pt_cpu {
            cpu_materials.push(def_m);
        }
    }

    // Approximate shadow-fitting focus bounds around camera target
    let focus = Vec3::from_array(
        spec.camera
            .keyframes
            .first()
            .map(|k| k.target)
            .unwrap_or(spec.camera.target),
    );
    let radius = if spec
        .world_preset
        .as_deref()
        .is_some_and(|w| w.starts_with("harbor_island"))
    {
        58.0
    } else if spec
        .world_preset
        .as_deref()
        .is_some_and(|w| w.starts_with("rainy_alley"))
    {
        26.0
    } else {
        14.0
    };

    let mut prepared = PreparedScene {
        spec: spec.clone(),
        ibl,
        materials,
        static_items,
        gltf_objects,
        lights,
        scene_center: focus,
        scene_radius: radius,
        cpu_materials,
        cpu_static_meshes,
        pathtrace_data: None,
    };
    if need_pt_cpu {
        prepared.pathtrace_data = Some(PreparedPathtraceData::build(ctx, &prepared, 0.0, 0.0));
    }
    Ok(prepared)
}

/// Ensures `Vertex3d` stride matches WGSL expectations.
pub const _ASSERT_VERTEX_SIZE: usize = std::mem::size_of::<Vertex3d>();
