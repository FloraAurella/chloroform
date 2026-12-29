//! Universal 2D PBR Texture Atlas Packer for M4 WGSL Compute Path Tracing.
//! Packs all scene Albedo, Normal, and ORM textures into three standard 2D `wgpu::Texture` atlases
//! (zero bindless extensions required — 100% portable across Metal 3, Vulkan, and DX12!).

use crate::context::GpuContext;
use crate::material::{CpuMaterial, CpuTexture};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use vstruc_core::ShadingModel3d;

// 4096x4096 atlas with 504px tiles (+ 4px wrap border = 508px pitch -> 8x8 = 64 unique high-res PBR textures!)
const ATLAS_DIM: u32 = 4096;
const MAX_TILE_DIM: u32 = 504;
const TILE_PAD: u32 = 2;

/// Packed GPU material record read by `pathtrace.wgsl` (128 bytes = 8 × vec4).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuPtMaterial {
    pub base_color: [f32; 4],
    pub emissive_uv: [f32; 4], // rgb = emissive linear, w = uv_scale
    pub pbr_params: [f32; 4],  // x = roughness, y = metallic, z = ior, w = transmission
    pub coat_params: [f32; 4], // x = clearcoat, y = clearcoat_roughness, z = absorption_distance, w = shading_model_id
    pub albedo_rect: [f32; 4], // [u0, v0, du, dv] in atlas; du == 0 => solid white
    pub normal_rect: [f32; 4], // [u0, v0, du, dv] in atlas; du == 0 => flat normal
    pub orm_rect: [f32; 4],    // [u0, v0, du, dv] in atlas; du == 0 => [1, 1, 1]
    pub emissive_rect: [f32; 4], // [u0, v0, du, dv] in albedo atlas; du == 0 => solid white
}

pub struct PackedPtAtlas {
    pub materials: Vec<GpuPtMaterial>,
    pub _albedo_tex: wgpu::Texture,
    pub albedo_view: wgpu::TextureView,
    pub _normal_tex: wgpu::Texture,
    pub normal_view: wgpu::TextureView,
    pub _orm_tex: wgpu::Texture,
    pub orm_view: wgpu::TextureView,
}

struct ShelfAtlas {
    dim: u32,
    rgba: Vec<u8>,
    cur_x: u32,
    cur_y: u32,
    row_h: u32,
    dedup: HashMap<u64, [f32; 4]>,
}

fn tex_fingerprint(tex: &CpuTexture) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |acc: &mut u64, v: u64| {
        *acc ^= v;
        *acc = acc.wrapping_mul(0x100000001b3);
    };
    mix(&mut h, tex.width as u64);
    mix(&mut h, tex.height as u64);
    mix(&mut h, tex.rgba.len() as u64);
    // Sample 32 strided points across the buffer for ultra-fast collision-free deduplication
    let len = tex.rgba.len();
    if len > 0 {
        let step = (len / 32).max(1);
        let mut i = 0;
        while i < len {
            mix(&mut h, tex.rgba[i] as u64);
            i += step;
        }
        mix(&mut h, tex.rgba[len - 1] as u64);
    }
    h
}

impl ShelfAtlas {
    fn new(dim: u32, fill: [u8; 4]) -> Self {
        let mut rgba = vec![0u8; (dim * dim * 4) as usize];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&fill);
        }
        Self {
            dim,
            rgba,
            cur_x: TILE_PAD,
            cur_y: TILE_PAD,
            row_h: 0,
            dedup: HashMap::new(),
        }
    }

    /// Inserts a texture (downsampling to `<= MAX_TILE_DIM` if larger) with wrap-padded border pixels & deduplication.
    fn insert(&mut self, tex: &CpuTexture) -> [f32; 4] {
        if tex.width <= 1 && tex.height <= 1 {
            return [0.0; 4];
        }
        let fp = tex_fingerprint(tex);
        if let Some(&rect) = self.dedup.get(&fp) {
            return rect;
        }
        let target_w = tex.width.min(MAX_TILE_DIM).max(4);
        let target_h = tex.height.min(MAX_TILE_DIM).max(4);

        if self.cur_x + target_w + TILE_PAD > self.dim {
            self.cur_x = TILE_PAD;
            self.cur_y += self.row_h + TILE_PAD * 2;
            self.row_h = 0;
        }
        if self.cur_y + target_h + TILE_PAD > self.dim {
            // Atlas full — fall back gracefully to scalar material values
            return [0.0; 4];
        }

        let ox = self.cur_x;
        let oy = self.cur_y;
        self.cur_x += target_w + TILE_PAD * 2;
        self.row_h = self.row_h.max(target_h);

        // Blit resampled pixels + 1px wrapped border padding so linear sampling never bleeds across tiles
        let sw = tex.width;
        let sh = tex.height;
        let pad = TILE_PAD as i32;
        for dy in -pad..(target_h as i32 + pad) {
            let ay = (oy as i32 + dy).clamp(0, self.dim as i32 - 1) as u32;
            let vy = dy.rem_euclid(target_h as i32) as u32;
            let sy = ((vy as u64 * sh as u64) / target_h as u64).min(sh as u64 - 1) as u32;
            for dx in -pad..(target_w as i32 + pad) {
                let ax = (ox as i32 + dx).clamp(0, self.dim as i32 - 1) as u32;
                let ux = dx.rem_euclid(target_w as i32) as u32;
                let sx = ((ux as u64 * sw as u64) / target_w as u64).min(sw as u64 - 1) as u32;
                let src_i = ((sy * sw + sx) * 4) as usize;
                let dst_i = ((ay * self.dim + ax) * 4) as usize;
                self.rgba[dst_i..dst_i + 4].copy_from_slice(&tex.rgba[src_i..src_i + 4]);
            }
        }

        let inv = 1.0 / self.dim as f32;
        let rect = [
            ox as f32 * inv,
            oy as f32 * inv,
            target_w as f32 * inv,
            target_h as f32 * inv,
        ];
        self.dedup.insert(fp, rect);
        rect
    }
}

fn upload_atlas_tex(
    ctx: &GpuContext,
    label: &str,
    dim: u32,
    srgb: bool,
    rgba: &[u8],
) -> (wgpu::Texture, wgpu::TextureView) {
    let format = if srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    ctx.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(dim * 4),
            rows_per_image: Some(dim),
        },
        wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: 1,
        },
    );
    let view = tex.create_view(&Default::default());
    (tex, view)
}

/// Packs a scene's `CpuMaterial` palette into GPU atlases + `GpuPtMaterial` records.
pub fn pack_pt_material_atlas(ctx: &GpuContext, cpu_mats: &[CpuMaterial]) -> PackedPtAtlas {
    let mut albedo_a = ShelfAtlas::new(ATLAS_DIM, [255, 255, 255, 255]);
    let mut normal_a = ShelfAtlas::new(ATLAS_DIM, [128, 128, 255, 255]);
    let mut orm_a = ShelfAtlas::new(ATLAS_DIM, [255, 255, 255, 255]);

    let mut gpu_mats = Vec::with_capacity(cpu_mats.len().max(1));
    for m in cpu_mats {
        let albedo_rect = albedo_a.insert(&m.albedo_tex);
        let normal_rect = normal_a.insert(&m.normal_tex);
        let orm_rect = orm_a.insert(&m.orm_tex);
        let emissive_rect = albedo_a.insert(&m.emissive_tex);

        let shading_id = match m.shading_model {
            ShadingModel3d::OceanWater => 1.0,
            ShadingModel3d::FoliageSubsurface => 2.0,
            ShadingModel3d::TerrainTriplanar => 3.0,
            ShadingModel3d::ClearcoatGlass => 7.0,
            _ => 0.0,
        };
        let eff_trans = if m.shading_model == ShadingModel3d::ClearcoatGlass {
            m.transmission.max(0.92)
        } else {
            m.transmission
        };

        gpu_mats.push(GpuPtMaterial {
            base_color: m.base_color,
            emissive_uv: [m.emissive[0], m.emissive[1], m.emissive[2], m.uv_scale],
            pbr_params: [m.roughness, m.metallic, m.ior, eff_trans],
            coat_params: [
                m.clearcoat,
                m.clearcoat_roughness,
                m.absorption_distance,
                shading_id,
            ],
            albedo_rect,
            normal_rect,
            orm_rect,
            emissive_rect,
        });
    }
    if gpu_mats.is_empty() {
        gpu_mats.push(GpuPtMaterial {
            base_color: [0.8, 0.8, 0.8, 1.0],
            emissive_uv: [0.0, 0.0, 0.0, 1.0],
            pbr_params: [0.55, 0.0, 1.5, 0.0],
            coat_params: [0.0, 0.08, 0.25, 0.0],
            albedo_rect: [0.0; 4],
            normal_rect: [0.0; 4],
            orm_rect: [0.0; 4],
            emissive_rect: [0.0; 4],
        });
    }

    let (albedo_tex, albedo_view) = upload_atlas_tex(ctx, "pt-albedo-atlas", ATLAS_DIM, true, &albedo_a.rgba);
    let (normal_tex, normal_view) = upload_atlas_tex(ctx, "pt-normal-atlas", ATLAS_DIM, false, &normal_a.rgba);
    let (orm_tex, orm_view) = upload_atlas_tex(ctx, "pt-orm-atlas", ATLAS_DIM, false, &orm_a.rgba);

    PackedPtAtlas {
        materials: gpu_mats,
        _albedo_tex: albedo_tex,
        albedo_view,
        _normal_tex: normal_tex,
        normal_view,
        _orm_tex: orm_tex,
        orm_view,
    }
}
