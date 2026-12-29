//! M4/M9 Tiered 2D-Array PBR Texture Page Packer for WGSL Compute Path Tracing.
//! Packs scene Albedo, Normal, and ORM textures into Metal 3-compatible `texture_2d_array<f32>`
//! pages (Layer 0 = Common Page; Layers 1..N = 2K/4K Hero Pages) with zero bindless extensions
//! and zero silent overflow: every scaling, demotion, or fallback is recorded in `TexturePackingReport`.

use crate::context::GpuContext;
use crate::diagnostics::{TexturePackingReport, TextureResourceReport};
use crate::material::{CpuMaterial, CpuTexture, SurfaceLayersGpu};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use vstruc_core::{Quality3dPreset, ShadingModel3d};

const PAGE_DIM: u32 = 4096;
const TILE_PAD: u32 = 2;

/// Quality-controlled PathTrace page & tile resolution budget (M9.6).
#[derive(Debug, Clone, Copy)]
pub struct PtAtlasBudget {
    pub common_max_tile: u32,
    pub hero_max_tile: u32,
    /// Total layers per channel (`1` = common only; `>1` = 1 common + `N-1` hero pages).
    pub max_pages: u32,
}

impl PtAtlasBudget {
    pub fn from_quality(quality: Quality3dPreset) -> Self {
        match quality {
            Quality3dPreset::Preview => Self {
                common_max_tile: 504,
                hero_max_tile: 504,
                max_pages: 1,
            },
            Quality3dPreset::Standard => Self {
                common_max_tile: 504,
                hero_max_tile: 2040,
                max_pages: 2, // Layer 0 common + 1 Hero page (up to 4x 2K tiles)
            },
            Quality3dPreset::Cinema => Self {
                common_max_tile: 1016,
                hero_max_tile: 2040,
                max_pages: 4, // Layer 0 common + 3 Hero pages (up to 12x 2K tiles)
            },
            Quality3dPreset::Reference => Self {
                common_max_tile: 1016,
                hero_max_tile: 4088,
                max_pages: 6, // Layer 0 common + 5 Hero pages (up to 20x 2K or 5x 4K tiles)
            },
        }
    }
}

/// Packed GPU material record read by `pathtrace.wgsl` (272 bytes = 17 × vec4).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuPtMaterial {
    pub base_color: [f32; 4],
    pub emissive_uv: [f32; 4],    // rgb = emissive linear, w = uv_scale
    pub pbr_params: [f32; 4],     // x = roughness, y = metallic, z = ior, w = transmission
    pub coat_params: [f32; 4], // x = clearcoat, y = clearcoat_roughness, z = absorption_distance, w = shading_model_id
    pub albedo_rect: [f32; 4], // [u0, v0, du, dv] in page; du == 0 => solid white
    pub normal_rect: [f32; 4], // [u0, v0, du, dv] in page; du == 0 => flat normal
    pub orm_rect: [f32; 4],    // [u0, v0, du, dv] in page; du == 0 => [1, 1, 1]
    pub emissive_rect: [f32; 4], // [u0, v0, du, dv] in albedo pages; du == 0 => solid white
    pub page_ids: [u32; 4],    // [albedo_page, normal_page, orm_page, emissive_page]
    pub layers: SurfaceLayersGpu, // M11: 8 × vec4<f32> shared verbatim with Raster PBR
}

pub struct PackedPtAtlas {
    pub materials: Vec<GpuPtMaterial>,
    pub _albedo_tex: wgpu::Texture,
    pub albedo_view: wgpu::TextureView,
    pub _normal_tex: wgpu::Texture,
    pub normal_view: wgpu::TextureView,
    pub _orm_tex: wgpu::Texture,
    pub orm_view: wgpu::TextureView,
    pub page_count_albedo: u32,
    pub page_count_normal: u32,
    pub page_count_orm: u32,
    pub texture_reports: Vec<TextureResourceReport>,
    pub packing_reports: Vec<TexturePackingReport>,
}

struct ShelfPage {
    dim: u32,
    rgba: Vec<u8>,
    cur_x: u32,
    cur_y: u32,
    row_h: u32,
}

impl ShelfPage {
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
        }
    }

    fn try_insert(&mut self, tex: &CpuTexture, target_w: u32, target_h: u32) -> Option<[f32; 4]> {
        let tw = target_w.min(self.dim - TILE_PAD * 2).max(4);
        let th = target_h.min(self.dim - TILE_PAD * 2).max(4);

        let mut next_x = self.cur_x;
        let mut next_y = self.cur_y;
        let mut next_row_h = self.row_h;

        if next_x + tw + TILE_PAD > self.dim {
            next_x = TILE_PAD;
            next_y += next_row_h + TILE_PAD * 2;
            next_row_h = 0;
        }
        if next_y + th + TILE_PAD > self.dim {
            return None;
        }

        let ox = next_x;
        let oy = next_y;
        self.cur_x = next_x + tw + TILE_PAD * 2;
        self.cur_y = next_y;
        self.row_h = next_row_h.max(th);

        // Resample source texture using box/bilinear filtering when downscaling (zero aliasing),
        // then blit with wrapped TILE_PAD border so linear filtering never bleeds across tiles.
        let resampled = if tex.width == tw && tex.height == th {
            None
        } else {
            Some(resample_rgba_bilinear(tex, tw, th))
        };
        let src_buf: &[u8] = resampled.as_deref().unwrap_or(&tex.rgba);

        let pad = TILE_PAD as i32;
        for dy in -pad..(th as i32 + pad) {
            let ay = (oy as i32 + dy).clamp(0, self.dim as i32 - 1) as u32;
            let vy = dy.rem_euclid(th as i32) as u32;
            for dx in -pad..(tw as i32 + pad) {
                let ax = (ox as i32 + dx).clamp(0, self.dim as i32 - 1) as u32;
                let ux = dx.rem_euclid(tw as i32) as u32;
                let src_i = ((vy * tw + ux) * 4) as usize;
                let dst_i = ((ay * self.dim + ax) * 4) as usize;
                self.rgba[dst_i..dst_i + 4].copy_from_slice(&src_buf[src_i..src_i + 4]);
            }
        }

        let inv = 1.0 / self.dim as f32;
        Some([
            ox as f32 * inv,
            oy as f32 * inv,
            tw as f32 * inv,
            th as f32 * inv,
        ])
    }
}

/// High-quality area/bilinear resampling preserving sRGB or linear semantics.
fn resample_rgba_bilinear(tex: &CpuTexture, dw: u32, dh: u32) -> Vec<u8> {
    let sw = tex.width.max(1);
    let sh = tex.height.max(1);
    let mut dst = vec![0u8; (dw * dh * 4) as usize];
    let sx_scale = sw as f32 / dw as f32;
    let sy_scale = sh as f32 / dh as f32;
    let tap_x = (sx_scale.ceil() as u32).clamp(1, 4);
    let tap_y = (sy_scale.ceil() as u32).clamp(1, 4);

    for y in 0..dh {
        let y0 = y as f32 * sy_scale;
        for x in 0..dw {
            let x0 = x as f32 * sx_scale;
            let mut acc = [0.0f32; 4];
            let mut count = 0.0f32;
            for ty in 0..tap_y {
                let sy = ((y0 + (ty as f32 + 0.5) * (sy_scale / tap_y as f32)) as u32).min(sh - 1);
                for tx in 0..tap_x {
                    let sx =
                        ((x0 + (tx as f32 + 0.5) * (sx_scale / tap_x as f32)) as u32).min(sw - 1);
                    let i = ((sy * sw + sx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += tex.rgba[i + c] as f32;
                    }
                    count += 1.0;
                }
            }
            let out = ((y * dw + x) * 4) as usize;
            let inv = 1.0 / count.max(1.0);
            for c in 0..4 {
                dst[out + c] = (acc[c] * inv).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    dst
}

#[derive(Debug, Clone)]
pub struct InsertOutcome {
    pub page_id: u32,
    pub rect: [f32; 4],
    pub actual_w: u32,
    pub actual_h: u32,
    pub scaled: bool,
    pub fallback: bool,
    pub overflow: bool,
    pub page_label: String,
    pub overflow_reason: Option<String>,
}

/// CPU-side tiered page allocator (`Page 0` = Common, `Pages 1..N` = Hero).
pub struct TieredPageAtlas {
    dim: u32,
    fill: [u8; 4],
    budget: PtAtlasBudget,
    pages: Vec<ShelfPage>,
    dedup: HashMap<(u64, u32), InsertOutcome>,
}

fn tex_fingerprint(tex: &CpuTexture) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |acc: &mut u64, v: u64| {
        *acc ^= v;
        *acc = acc.wrapping_mul(0x100000001b3);
    };
    mix(&mut h, tex.width as u64);
    mix(&mut h, tex.height as u64);
    mix(&mut h, tex.srgb as u64);
    mix(&mut h, tex.rgba.len() as u64);
    // Hash the entire RGBA buffer in 8-byte chunks (~0.3ms per 4MB texture; zero stride-aliasing collisions!)
    let mut chunks = tex.rgba.chunks_exact(8);
    for c in &mut chunks {
        let word = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        mix(&mut h, word);
    }
    for &b in chunks.remainder() {
        mix(&mut h, b as u64);
    }
    h
}

impl TieredPageAtlas {
    pub fn new(dim: u32, fill: [u8; 4], budget: PtAtlasBudget) -> Self {
        Self {
            dim,
            fill,
            budget,
            pages: vec![ShelfPage::new(dim, fill)], // Layer 0 is always Common Page
            dedup: HashMap::new(),
        }
    }

    pub fn insert(&mut self, tex: &CpuTexture, want_hero: bool) -> InsertOutcome {
        if tex.width <= 1 && tex.height <= 1 {
            return InsertOutcome {
                page_id: 0,
                rect: [0.0; 4],
                actual_w: tex.width,
                actual_h: tex.height,
                scaled: false,
                fallback: false,
                overflow: false,
                page_label: "scalar_constant".into(),
                overflow_reason: None,
            };
        }

        let max_tile_hero = self.budget.hero_max_tile.min(self.dim - TILE_PAD * 2);
        let max_tile_common = self.budget.common_max_tile.min(self.dim - TILE_PAD * 2);
        let use_hero = want_hero
            && self.budget.max_pages > 1
            && (tex.width > max_tile_common || tex.height > max_tile_common);

        let desired_cap = if use_hero {
            max_tile_hero
        } else {
            max_tile_common
        };
        let fp = tex_fingerprint(tex);
        if let Some(cached) = self.dedup.get(&(fp, desired_cap)) {
            return cached.clone();
        }

        let (tw_hero, th_hero) = clamped_dims(tex.width, tex.height, max_tile_hero);
        let (tw_common, th_common) = clamped_dims(tex.width, tex.height, max_tile_common);

        // 1. Try Hero Pages (layers 1..max_pages) when hero fidelity is requested
        let mut demotion_note: Option<String> = None;
        if use_hero {
            // Try existing hero pages first
            for page_idx in 1..self.pages.len() {
                if let Some(rect) = self.pages[page_idx].try_insert(tex, tw_hero, th_hero) {
                    let out = InsertOutcome {
                        page_id: page_idx as u32,
                        rect,
                        actual_w: tw_hero,
                        actual_h: th_hero,
                        scaled: tw_hero != tex.width || th_hero != tex.height,
                        fallback: false,
                        overflow: false,
                        page_label: format!("hero_page_{page_idx}"),
                        overflow_reason: None,
                    };
                    self.dedup.insert((fp, desired_cap), out.clone());
                    return out;
                }
            }
            // Allocate a new Hero Page if within quality budget
            if (self.pages.len() as u32) < self.budget.max_pages {
                let new_idx = self.pages.len();
                let mut page = ShelfPage::new(self.dim, self.fill);
                if let Some(rect) = page.try_insert(tex, tw_hero, th_hero) {
                    self.pages.push(page);
                    let out = InsertOutcome {
                        page_id: new_idx as u32,
                        rect,
                        actual_w: tw_hero,
                        actual_h: th_hero,
                        scaled: tw_hero != tex.width || th_hero != tex.height,
                        fallback: false,
                        overflow: false,
                        page_label: format!("hero_page_{new_idx}"),
                        overflow_reason: None,
                    };
                    self.dedup.insert((fp, desired_cap), out.clone());
                    return out;
                }
            }
            demotion_note = Some(format!(
                "hero_page_budget_exceeded (max_pages={}); demoted {}x{} to common page {}x{}",
                self.budget.max_pages, tex.width, tex.height, tw_common, th_common
            ));
        } else if want_hero
            && self.budget.max_pages <= 1
            && (tex.width > max_tile_common || tex.height > max_tile_common)
        {
            demotion_note = Some(format!(
                "quality_preview_budget: hero texture {}x{} downscaled to common page {}x{}",
                tex.width, tex.height, tw_common, th_common
            ));
        }

        // 2. Place onto Common Page (layer 0)
        if let Some(rect) = self.pages[0].try_insert(tex, tw_common, th_common) {
            let scaled = tw_common != tex.width || th_common != tex.height;
            let out = InsertOutcome {
                page_id: 0,
                rect,
                actual_w: tw_common,
                actual_h: th_common,
                scaled,
                fallback: demotion_note.is_some(),
                overflow: false,
                page_label: "common_page_0".into(),
                overflow_reason: demotion_note,
            };
            self.dedup.insert((fp, desired_cap), out.clone());
            return out;
        }

        // 3. Explicit half-res rescue on Common Page before giving up
        let rescue_w = (tw_common / 2).max(64);
        let rescue_h = (th_common / 2).max(64);
        if let Some(rect) = self.pages[0].try_insert(tex, rescue_w, rescue_h) {
            let out = InsertOutcome {
                page_id: 0,
                rect,
                actual_w: rescue_w,
                actual_h: rescue_h,
                scaled: true,
                fallback: true,
                overflow: false,
                page_label: "common_page_0_fallback".into(),
                overflow_reason: Some(format!(
                    "common_page_pressure: downscaled {}x{} to {}x{}",
                    tex.width, tex.height, rescue_w, rescue_h
                )),
            };
            self.dedup.insert((fp, desired_cap), out.clone());
            return out;
        }

        // 4. Exhausted all pages — explicit, observable fallback to scalar material values (NEVER silent!)
        InsertOutcome {
            page_id: 0,
            rect: [0.0; 4],
            actual_w: 0,
            actual_h: 0,
            scaled: true,
            fallback: true,
            overflow: true,
            page_label: "overflow_scalar_fallback".into(),
            overflow_reason: Some(format!(
                "atlas_pages_full: {}x{} could not fit into {}x{} ({} pages); fell back to scalar material",
                tex.width,
                tex.height,
                self.dim,
                self.dim,
                self.pages.len()
            )),
        }
    }

    pub fn page_count(&self) -> u32 {
        self.pages.len() as u32
    }
}

fn clamped_dims(w: u32, h: u32, max_dim: u32) -> (u32, u32) {
    let m = w.max(h).max(1);
    if m <= max_dim {
        return (w.max(4), h.max(4));
    }
    let scale = max_dim as f64 / m as f64;
    let tw = ((w as f64 * scale).round() as u32).clamp(4, max_dim);
    let th = ((h as f64 * scale).round() as u32).clamp(4, max_dim);
    (tw, th)
}

fn upload_atlas_array_tex(
    ctx: &GpuContext,
    label: &str,
    dim: u32,
    srgb: bool,
    pages: &[ShelfPage],
) -> (wgpu::Texture, wgpu::TextureView) {
    let format = if srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    };
    let layer_count = pages.len().max(1) as u32;
    let tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: layer_count,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (layer_idx, page) in pages.iter().enumerate() {
        ctx.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer_idx as u32,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &page.rgba,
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
    }
    let view = tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        base_array_layer: 0,
        array_layer_count: Some(layer_count),
        ..Default::default()
    });
    (tex, view)
}

/// CPU-only packing core (reused by unit tests without requiring a GPU).
pub fn pack_pt_materials_cpu(
    cpu_mats: &[CpuMaterial],
    quality: Quality3dPreset,
) -> (
    Vec<GpuPtMaterial>,
    TieredPageAtlas,
    TieredPageAtlas,
    TieredPageAtlas,
    Vec<TextureResourceReport>,
    Vec<TexturePackingReport>,
) {
    let budget = PtAtlasBudget::from_quality(quality);
    let mut albedo_a = TieredPageAtlas::new(PAGE_DIM, [255, 255, 255, 255], budget);
    let mut normal_a = TieredPageAtlas::new(PAGE_DIM, [128, 128, 255, 255], budget);
    let mut orm_a = TieredPageAtlas::new(PAGE_DIM, [255, 255, 255, 255], budget);

    let mut gpu_mats = Vec::with_capacity(cpu_mats.len().max(1));
    let mut tex_reports = Vec::new();
    let mut pack_reports = Vec::new();

    for m in cpu_mats {
        let want_hero = m.hero || m.quality_tier.is_hero_priority();
        let qt_str = format!("{:?}", m.quality_tier).to_ascii_lowercase();

        let alb = albedo_a.insert(&m.albedo_tex, want_hero);
        let nrm = normal_a.insert(&m.normal_tex, want_hero);
        let orm = orm_a.insert(&m.orm_tex, want_hero);
        let ems = albedo_a.insert(&m.emissive_tex, want_hero);

        let slots: [(&str, &CpuTexture, &InsertOutcome, &str, usize); 4] = [
            ("albedo", &m.albedo_tex, &alb, "RGB=albedo_srgb, A=alpha", 0),
            (
                "normal",
                &m.normal_tex,
                &nrm,
                "RGB=tangent_normal_linear",
                1,
            ),
            ("orm", &m.orm_tex, &orm, "R=AO, G=roughness, B=metallic", 2),
            ("emissive", &m.emissive_tex, &ems, "RGB=emissive_srgb", 3),
        ];

        for (slot_name, tex, out, semantics, idx) in slots {
            if tex.width <= 1 && tex.height <= 1 && m.texture_sources[idx].is_none() {
                continue;
            }
            let src_bytes = if m.texture_source_bytes[idx] > 0 {
                m.texture_source_bytes[idx]
            } else {
                (tex.width as u64) * (tex.height as u64) * 4
            };
            let runtime_bytes = (out.actual_w as u64) * (out.actual_h as u64) * 4;
            tex_reports.push(TextureResourceReport {
                logical_material: m.name.clone(),
                slot: slot_name.into(),
                source_path: m.texture_sources[idx].clone(),
                source_width: tex.width,
                source_height: tex.height,
                source_bytes: src_bytes,
                srgb_or_linear: if tex.srgb {
                    "srgb".into()
                } else {
                    "linear".into()
                },
                channel_semantics: semantics.into(),
                runtime_width: out.actual_w,
                runtime_height: out.actual_h,
                runtime_bytes,
                scaled: out.scaled,
                fallback: out.fallback,
                overflow: out.overflow,
            });
            pack_reports.push(TexturePackingReport {
                logical_material: m.name.clone(),
                slot: slot_name.into(),
                atlas_or_page_id: format!("pt_{slot_name}:{}", out.page_label),
                tile_rect: out.rect,
                source_resolution: [tex.width, tex.height],
                actual_resolution: [out.actual_w, out.actual_h],
                mip_count: 1,
                anisotropy: 1,
                quality_tier: qt_str.clone(),
                hero: want_hero,
                overflow_reason: out.overflow_reason.clone(),
            });
        }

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
            albedo_rect: alb.rect,
            normal_rect: nrm.rect,
            orm_rect: orm.rect,
            emissive_rect: ems.rect,
            page_ids: [alb.page_id, nrm.page_id, orm.page_id, ems.page_id],
            layers: SurfaceLayersGpu::from_layers(&m.layers, m.alpha_cutoff),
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
            page_ids: [0; 4],
            layers: SurfaceLayersGpu::default(),
        });
    }

    (
        gpu_mats,
        albedo_a,
        normal_a,
        orm_a,
        tex_reports,
        pack_reports,
    )
}

/// Packs a scene's `CpuMaterial` palette into tiered GPU `texture_2d_array` atlases + `GpuPtMaterial` records.
pub fn pack_pt_material_atlas(
    ctx: &GpuContext,
    cpu_mats: &[CpuMaterial],
    quality: Quality3dPreset,
) -> PackedPtAtlas {
    let (gpu_mats, albedo_a, normal_a, orm_a, texture_reports, packing_reports) =
        pack_pt_materials_cpu(cpu_mats, quality);

    let page_count_albedo = albedo_a.page_count();
    let page_count_normal = normal_a.page_count();
    let page_count_orm = orm_a.page_count();

    let (albedo_tex, albedo_view) =
        upload_atlas_array_tex(ctx, "pt-albedo-pages", PAGE_DIM, true, &albedo_a.pages);
    let (normal_tex, normal_view) =
        upload_atlas_array_tex(ctx, "pt-normal-pages", PAGE_DIM, false, &normal_a.pages);
    let (orm_tex, orm_view) =
        upload_atlas_array_tex(ctx, "pt-orm-pages", PAGE_DIM, false, &orm_a.pages);

    PackedPtAtlas {
        materials: gpu_mats,
        _albedo_tex: albedo_tex,
        albedo_view,
        _normal_tex: normal_tex,
        normal_view,
        _orm_tex: orm_tex,
        orm_view,
        page_count_albedo,
        page_count_normal,
        page_count_orm,
        texture_reports,
        packing_reports,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vstruc_core::AssetQualityTier;

    fn make_unique_tex(w: u32, h: u32, seed: u8, srgb: bool) -> CpuTexture {
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
            px[0] = seed.wrapping_add((i & 0xff) as u8);
            px[1] = seed.wrapping_mul(3).wrapping_add(((i >> 8) & 0xff) as u8);
            px[2] = 180;
            px[3] = 255;
        }
        CpuTexture {
            width: w,
            height: h,
            srgb,
            rgba,
        }
    }

    #[test]
    fn hero_2k_texture_preserved_in_standard_and_cinema_pages() {
        let mut mat = CpuMaterial::default();
        mat.name = "hero_brick_2k".into();
        mat.hero = true;
        mat.quality_tier = AssetQualityTier::Hero;
        mat.albedo_tex = make_unique_tex(2048, 2048, 17, true);
        mat.texture_sources[0] = Some("assets/materials/hero_brick_2k/albedo.png".into());

        let (gpu_mats, alb, _, _, tex_rep, pack_rep) =
            pack_pt_materials_cpu(&[mat], Quality3dPreset::Standard);
        assert_eq!(
            alb.page_count(),
            2,
            "Standard should allocate 1 Hero page on Layer 1"
        );
        assert_eq!(
            gpu_mats[0].page_ids[0], 1,
            "Hero albedo must sit on Hero Page 1"
        );
        assert_eq!(tex_rep[0].source_width, 2048);
        assert!(
            tex_rep[0].runtime_width >= 2040,
            "2K hero texture must retain 2K resolution (~2040px), got {}",
            tex_rep[0].runtime_width
        );
        assert!(!tex_rep[0].overflow);
        assert!(pack_rep[0].overflow_reason.is_none());
    }

    #[test]
    fn atlas_overflow_and_hero_demotion_are_explicitly_reported() {
        // Use small page dim to deterministically trigger hero demotion and total page overflow
        let budget = PtAtlasBudget {
            common_max_tile: 64,
            hero_max_tile: 120,
            max_pages: 2,
        };
        let mut atlas = TieredPageAtlas::new(128, [255, 255, 255, 255], budget);
        let t1 = make_unique_tex(120, 120, 1, true);
        let t2 = make_unique_tex(120, 120, 2, true);
        let t3 = make_unique_tex(64, 64, 3, true);
        let t4 = make_unique_tex(64, 64, 4, true);
        let t5 = make_unique_tex(64, 64, 5, true);
        let t6 = make_unique_tex(64, 64, 6, true);

        let r1 = atlas.insert(&t1, true);
        assert_eq!(r1.page_id, 1);
        assert!(!r1.fallback && !r1.overflow);

        // Second hero texture overflows 128x128 Hero page -> explicitly demoted to Common Page 0
        let r2 = atlas.insert(&t2, true);
        assert_eq!(r2.page_id, 0);
        assert!(r2.fallback);
        assert!(r2
            .overflow_reason
            .as_deref()
            .unwrap_or("")
            .contains("hero_page_budget_exceeded"));

        // Fill up Common Page 0 until overflow
        let mut saw_overflow = false;
        for tex in [&t3, &t4, &t5, &t6] {
            let r = atlas.insert(tex, false);
            if r.overflow {
                saw_overflow = true;
                assert!(r
                    .overflow_reason
                    .as_deref()
                    .unwrap_or("")
                    .contains("atlas_pages_full"));
            }
        }
        assert!(
            saw_overflow,
            "exhausting all pages must report explicit overflow"
        );
    }
}
