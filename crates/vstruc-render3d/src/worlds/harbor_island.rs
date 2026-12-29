//! High-Precision Real-World Coastal Scene: `harbor_island`
//! A Mediterranean / Maritime coastal harbor island featuring:
//! - 160x160 sculpted heightfield island terrain (51,200 triangles) with world-baked 1024x1024
//!   height/slope/wet-tidal PBR splat textures (wet dark basalt, striated cliffs, golden cove sand,
//!   Mediterranean coastal grass & stone path)
//! - Animated multi-wave coastal ocean with exact shoreline shallow turquoise absorption & breaking surf foam
//! - Hero red-and-white masonry lighthouse on the rocky headland (corbeled gallery, openwork iron railing,
//!   glazed Fresnel lantern room, copper patina cupola dome)
//! - Terraced coastal stone & lime-plaster harbor village with pitched terracotta barrel-tile roofs,
//!   recessed shuttered windows, warm lit interiors, and stone quay promenade + breakwater pier
//! - Lofted curved wooden fishing boats with decks, wheelhouses, masts, rigging stays & mooring lines
//! - Sculpted coastal boulders, sea stacks, and backlit Mediterranean coastal pine trees

use crate::material::{
    generate_boat_hull_material, generate_coastal_plaster_material, generate_harbor_stone_material,
    generate_lighthouse_tower_material, generate_lit_window_material,
    generate_pine_foliage_material, generate_procedural_pbr, generate_terracotta_tiles_material,
    CpuMaterial, CpuTexture,
};
use crate::mesh::{
    compute_aabb, make_beveled_box, make_boat_hull, make_cable, make_cupola_dome, make_cylinder,
    make_displaced_rock, make_gable_end_walls, make_pitched_roof, make_plane, make_torus_ring,
    make_unit_uv_box, recompute_smooth_normals_and_tangents, CpuMesh, Vertex3d,
};
use crate::worlds::{ProceduralWorld, ProceduralWorldItem};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use vstruc_core::{Light3dSpec, ProceduralMaterialKind, ShadingModel3d};

const TERRAIN_EXTENT: f32 = 132.0; // -66..+66 in X and Z
const TERRAIN_GRID: usize = 160; // 51,200 triangles
const OCEAN_EXTENT: f32 = 1400.0;

#[inline]
fn hash2i(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374761393)
        .wrapping_add((y as u32).wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(1442695041));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0x00ff_ffff) as f32 / 16_777_215.0
}

fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let zi = z.floor() as i32;
    let xf = x - xi as f32;
    let zf = z - zi as f32;
    let sx = xf * xf * (3.0 - 2.0 * xf);
    let sz = zf * zf * (3.0 - 2.0 * zf);
    let n00 = hash2i(xi, zi, seed);
    let n10 = hash2i(xi + 1, zi, seed);
    let n01 = hash2i(xi, zi + 1, seed);
    let n11 = hash2i(xi + 1, zi + 1, seed);
    let nx0 = n00 + (n10 - n00) * sx;
    let nx1 = n01 + (n11 - n01) * sx;
    nx0 + (nx1 - nx0) * sz
}

fn fbm2(x: f32, z: f32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut fx = x;
    let mut fz = z;
    for o in 0..octaves {
        sum += amp * value_noise(fx, fz, seed.wrapping_add(o * 71));
        norm += amp;
        amp *= 0.5;
        fx = fx * 2.04 + 11.3;
        fz = fz * 2.04 - 7.9;
    }
    sum / norm.max(1e-5)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Analytic heightfield defining the coastal harbor island, western lighthouse bluff,
/// terraced harbor village hillside, sheltered horseshoe bay, and offshore rocky sea stacks.
fn island_height(x: f32, z: f32) -> f32 {
    let n_macro = fbm2(x * 0.045, z * 0.045, 4, 401);
    let n_ridge = 1.0 - (fbm2(x * 0.095 + 3.1, z * 0.095 - 1.7, 4, 433) * 2.0 - 1.0).abs();
    let n_detail = fbm2(x * 0.24, z * 0.24, 3, 467);

    // 1. Main island body centered behind the harbor (x ~ 2, z ~ -22)
    let dx_main = (x - 2.0) / 34.0;
    let dz_main = (z + 22.5) / 21.0;
    let r_main = (dx_main * dx_main + dz_main * dz_main).sqrt();
    let base_island = (1.0 - smoothstep(0.28, 1.05, r_main)) * 16.5;

    // 2. Dramatic western lighthouse rocky headland bluff at (-17.5, -5.5)
    let dx_lh = (x + 17.5) / 10.5;
    let dz_lh = (z + 5.5) / 10.0;
    let r_lh = (dx_lh * dx_lh + dz_lh * dz_lh).sqrt();
    let headland = (1.0 - smoothstep(0.25, 1.02, r_lh)) * 10.8;

    // 3. Eastern sheltering rocky cape at (+25.0, +2.0)
    let dx_ec = (x - 25.0) / 11.5;
    let dz_ec = (z - 2.0) / 13.0;
    let r_ec = (dx_ec * dx_ec + dz_ec * dz_ec).sqrt();
    let east_cape = (1.0 - smoothstep(0.25, 1.02, r_ec)) * 8.2;

    // 4. Offshore rocky sea stack islets for foreground/horizon depth
    let r_stack1 = ((x + 31.0).hypot(z - 14.0)) / 6.0;
    let stack1 = (1.0 - smoothstep(0.18, 1.0, r_stack1)) * 6.8;
    let r_stack2 = ((x - 32.0).hypot(z - 19.5)) / 5.2;
    let stack2 = (1.0 - smoothstep(0.18, 1.0, r_stack2)) * 5.2;

    let mut h = base_island
        .max(headland)
        .max(east_cape)
        .max(stack1)
        .max(stack2)
        - 2.6;
    h += (n_macro - 0.5) * 3.4 + n_ridge * 2.0 * smoothstep(-1.0, 4.0, h) + (n_detail - 0.5) * 0.65;

    // 5. Cleanly carve the open harbor basin from Z = -1.2 all the way out to sea (no ridge blocking the quay!)
    let bay_x = 1.0 - smoothstep(8.5, 15.5, (x - 4.0).abs());
    let bay_z = smoothstep(-2.4, 0.8, z) * (1.0 - smoothstep(16.0, 26.0, z));
    let bay_mask = (bay_x * bay_z).clamp(0.0, 1.0);
    h = h * (1.0 - bay_mask) + (-3.2) * bay_mask;

    // Flatten the lighthouse crown plateau cleanly around (-17.0, -5.5) at y ~ 8.8m
    let d_lh_top = (x + 17.0).hypot(z + 5.5);
    let lh_flat = 1.0 - smoothstep(2.6, 5.4, d_lh_top);
    h = h * (1.0 - lh_flat) + 8.85 * lh_flat;

    // Flatten the lower harbor village terrace directly behind the stone quay (x in -8..17, z in -10..-1.5)
    let tx = 1.0 - smoothstep(9.5, 14.0, (x - 4.5).abs());
    let tz = 1.0 - smoothstep(3.2, 5.8, (z + 5.6).abs());
    let t_blend = (tx * tz).clamp(0.0, 1.0);
    h = h * (1.0 - t_blend) + 1.45 * t_blend;

    h.max(-4.5)
}

fn island_normal(x: f32, z: f32) -> Vec3 {
    let eps = 0.28;
    let hl = island_height(x - eps, z);
    let hr = island_height(x + eps, z);
    let hd = island_height(x, z - eps);
    let hu = island_height(x, z + eps);
    Vec3::new(hl - hr, 2.0 * eps, hd - hu).normalize()
}

fn to_srgb_u8(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Builds the 160x160 displaced coastal island terrain mesh (51,200 triangles).
fn build_island_terrain_mesh() -> CpuMesh {
    let n = TERRAIN_GRID;
    let half = TERRAIN_EXTENT * 0.5;
    let mut vertices = Vec::with_capacity((n + 1) * (n + 1));
    let mut indices = Vec::with_capacity(n * n * 6);

    for gz in 0..=n {
        let vz = gz as f32 / n as f32;
        let z = -half + vz * TERRAIN_EXTENT;
        for gx in 0..=n {
            let ux = gx as f32 / n as f32;
            let x = -half + ux * TERRAIN_EXTENT;
            let y = island_height(x, z);
            let nrm = island_normal(x, z);
            let tan = nrm.cross(Vec3::Z).normalize_or(Vec3::X);
            vertices.push(Vertex3d::simple(
                Vec3::new(x, y, z),
                nrm,
                Vec4::new(tan.x, tan.y, tan.z, 1.0),
                Vec2::new(ux, vz),
            ));
        }
    }

    let stride = (n + 1) as u32;
    for gz in 0..n as u32 {
        for gx in 0..n as u32 {
            let a = gz * stride + gx;
            let b = (gz + 1) * stride + gx;
            let c = (gz + 1) * stride + (gx + 1);
            let d = gz * stride + (gx + 1);
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    recompute_smooth_normals_and_tangents(&mut vertices, &indices);
    let (aabb_min, aabb_max) = compute_aabb(&vertices);
    CpuMesh {
        name: "harbor_island_terrain".into(),
        vertices,
        indices,
        morph_targets: Vec::new(),
        aabb_min,
        aabb_max,
    }
}

/// Bakes a pixel-accurate 1024x1024 world-aligned coastal terrain PBR material
/// (wet tidal basalt -> warm sandy cove -> striated limestone cliffs -> Mediterranean olive grass).
fn bake_island_terrain_material(size: u32) -> CpuMaterial {
    let s = size as usize;
    let half = TERRAIN_EXTENT * 0.5;
    let mut albedo = vec![0u8; s * s * 4];
    let mut orm = vec![0u8; s * s * 4];
    let mut micro_h = vec![0.0f32; s * s];

    for py in 0..s {
        let v = (py as f32 + 0.5) / s as f32;
        let z = -half + v * TERRAIN_EXTENT;
        for px in 0..s {
            let u = (px as f32 + 0.5) / s as f32;
            let x = -half + u * TERRAIN_EXTENT;
            let idx = (py * s + px) * 4;

            let h = island_height(x, z);
            let n = island_normal(x, z);
            let slope = 1.0 - n.y.clamp(0.0, 1.0); // 0 = flat, 1 = vertical cliff

            let grain = fbm2(x * 0.85, z * 0.85, 4, 521);
            let fine = value_noise(x * 3.8, z * 3.8, 541);
            let strata = (h * 2.4 + grain * 1.8).sin() * 0.5 + 0.5;
            let scrub = fbm2(x * 0.35 + 4.0, z * 0.35 - 2.0, 3, 563);

            // Biome colors in linear RGB
            // 1. Wet dark volcanic/basalt tidal rock near sea level
            let wet_rock = Vec3::new(0.055, 0.058, 0.064) * (0.72 + grain * 0.55);
            // 2. Warm coastal cliff limestone/granite with horizontal strata
            let cliff_rock = Vec3::new(0.24, 0.215, 0.185) * (0.68 + strata * 0.30 + grain * 0.25);
            // 3. Golden-beige cove sand & pebbles
            let sand = Vec3::new(0.48, 0.39, 0.26) * (0.86 + fine * 0.20);
            // 4. Sun-baked Mediterranean coastal grass & dry olive scrub
            let grass = Vec3::new(0.11, 0.18, 0.068).lerp(Vec3::new(0.24, 0.22, 0.10), scrub)
                * (0.78 + grain * 0.36);

            // Height/slope blending weights
            let wet_w = 1.0 - smoothstep(0.15, 1.45, h);
            let cliff_w = smoothstep(0.16, 0.36, slope);
            let grass_w = smoothstep(1.3, 3.0, h) * (1.0 - cliff_w);
            let in_cove =
                smoothstep(-2.0, 2.0, z) * (1.0 - smoothstep(0.2, 2.1, h)) * (1.0 - cliff_w);

            let mut col = cliff_rock;
            col = col.lerp(grass, grass_w);
            col = col.lerp(sand, in_cove * 0.85);
            col = col.lerp(wet_rock, wet_w);

            // Winding stone dirt path from harbor quay (-6, -2.5) up to lighthouse (-15.5, -5.5)
            let path_t = ((x + 6.0) / -9.5).clamp(0.0, 1.0);
            let path_z = -2.5 - path_t * 3.0 + (path_t * std::f32::consts::PI).sin() * 1.4;
            let d_path = (z - path_z).abs();
            if x < -5.0 && x > -16.5 && d_path < 1.25 {
                let pw = (1.0 - smoothstep(0.45, 1.2, d_path)) * smoothstep(0.5, 1.5, h);
                let path_col = Vec3::new(0.34, 0.30, 0.24) * (0.85 + fine * 0.25);
                col = col.lerp(path_col, pw * 0.82);
            }

            let rough = (0.86 - cliff_w * 0.08 + fine * 0.08) * (1.0 - wet_w) + 0.14 * wet_w;
            let ao = (0.68 + grain * 0.22 + (1.0 - cliff_w) * 0.10).clamp(0.4, 1.0);
            micro_h[py * s + px] =
                (grain * 0.55 + fine * 0.25 + strata * 0.20) * (0.5 + cliff_w * 0.8);

            albedo[idx] = to_srgb_u8(col.x);
            albedo[idx + 1] = to_srgb_u8(col.y);
            albedo[idx + 2] = to_srgb_u8(col.z);
            albedo[idx + 3] = 255;
            orm[idx] = (ao * 255.0) as u8;
            orm[idx + 1] = (rough.clamp(0.08, 0.96) * 255.0) as u8;
            orm[idx + 2] = 0;
            orm[idx + 3] = 255;
        }
    }

    // Build world-space detail tangent normal map from micro_h
    let mut nrm_rgba = vec![0u8; s * s * 4];
    for y in 0..s {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(s - 1);
        for x in 0..s {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(s - 1);
            let dx = micro_h[y * s + xp] - micro_h[y * s + xm];
            let dy = micro_h[yp * s + x] - micro_h[ym * s + x];
            let v = Vec3::new(-dx * 2.2, -dy * 2.2, 1.0).normalize();
            let idx = (y * s + x) * 4;
            nrm_rgba[idx] = ((v.x * 0.5 + 0.5) * 255.0) as u8;
            nrm_rgba[idx + 1] = ((v.y * 0.5 + 0.5) * 255.0) as u8;
            nrm_rgba[idx + 2] = ((v.z * 0.5 + 0.5) * 255.0) as u8;
            nrm_rgba[idx + 3] = 255;
        }
    }

    CpuMaterial {
        name: "harbor_island_terrain_pbr".into(),
        shading_model: ShadingModel3d::TerrainTriplanar,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 1.0,
        metallic: 0.0,
        emissive: [0.0; 3],
        uv_scale: 1.0,
        ior: 1.5,
        alpha_cutoff: 0.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: true,
            rgba: albedo,
        },
        normal_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: nrm_rgba,
        },
        orm_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false,
            rgba: orm,
        },
        ..CpuMaterial::default()
    }
}

/// Bakes a 512x512 linear coastal ocean depth & shoreline foam mask matching the island & breakwater!
fn bake_ocean_water_material(size: u32) -> CpuMaterial {
    let s = size as usize;
    let half = OCEAN_EXTENT * 0.5;
    let mut data = vec![0u8; s * s * 4];

    for py in 0..s {
        let v = (py as f32 + 0.5) / s as f32;
        let z = -half + v * OCEAN_EXTENT;
        for px in 0..s {
            let u = (px as f32 + 0.5) / s as f32;
            let x = -half + u * OCEAN_EXTENT;
            let idx = (py * s + px) * 4;

            let terrain_h = if x.abs() < TERRAIN_EXTENT * 0.5 && z.abs() < TERRAIN_EXTENT * 0.5 {
                island_height(x, z)
            } else {
                -4.5
            };
            // Also distance to stone quay & breakwater pier for authentic foam hugging pier walls!
            let d_quay = if x > -9.5 && x < 18.5 {
                (z + 1.2).abs()
            } else {
                99.0
            };
            let d_pier_a = if z > -2.0 && z < 15.0 {
                (x - 16.5).abs()
            } else {
                99.0
            };
            let d_pier_b = if x > 7.5 && x < 17.5 {
                (z - 14.2).abs()
            } else {
                99.0
            };
            let d_struct = d_quay.min(d_pier_a).min(d_pier_b);

            let water_depth = (-terrain_h).max(0.0);
            let shallow = (1.0 - smoothstep(0.0, 3.6, water_depth)).clamp(0.0, 1.0);
            let shore_foam = (1.0 - smoothstep(0.0, 0.85, water_depth)).clamp(0.0, 1.0);
            let struct_foam = (1.0 - smoothstep(0.8, 2.2, d_struct)).clamp(0.0, 1.0);
            let noise = fbm2(x * 0.45, z * 0.45, 3, 607);
            let foam = (shore_foam.max(struct_foam * 0.72) * (0.55 + 0.65 * noise)).clamp(0.0, 1.0);

            data[idx] = (shallow * 255.0) as u8; // R = shallow turquoise factor
            data[idx + 1] = (foam * 255.0) as u8; // G = breaking shoreline foam mask
            data[idx + 2] = 0;
            data[idx + 3] = 255;
        }
    }

    CpuMaterial {
        name: "coastal_ocean_water".into(),
        shading_model: ShadingModel3d::OceanWater,
        base_color: [1.0, 1.0, 1.0, 1.0],
        roughness: 0.04,
        metallic: 0.0,
        emissive: [0.0; 3],
        uv_scale: 1.0,
        ior: 1.333,
        alpha_cutoff: 0.0,
        albedo_tex: CpuTexture {
            width: size,
            height: size,
            srgb: false, // exact linear shallow/foam channels!
            rgba: data,
        },
        normal_tex: CpuTexture::flat_normal(),
        orm_tex: CpuTexture::default_orm(),
        ..CpuMaterial::default()
    }
}

pub fn build_harbor_island(_seed: u64) -> ProceduralWorld {
    // Material palette
    let mat_terrain = 0;
    let mat_ocean = 1;
    let mat_stone = 2;
    let mat_terracotta = 3;
    let mat_plaster_cream = 4;
    let mat_plaster_ochre = 5;
    let mat_plaster_salmon = 6;
    let mat_lighthouse = 7;
    let mat_copper_patina = 8;
    let mat_wood = 9;
    let mat_iron = 10;
    let mat_shutter_blue = 11;
    let mat_warm_win = 12;
    let mat_dark_glass = 13;
    let mat_beacon_glow = 14;
    let mat_boat_white = 15;
    let mat_boat_navy = 16;
    let mat_boat_teal = 17;
    let mat_pine_foliage = 18;
    let mat_rock_boulder = 19;
    let mat_sail_canvas = 20;

    let copper_patina = CpuMaterial {
        name: "copper_patina".into(),
        base_color: [0.22, 0.44, 0.36, 1.0],
        roughness: 0.36,
        metallic: 0.72,
        ..Default::default()
    };
    let shutter_blue = CpuMaterial {
        name: "med_shutter_blue".into(),
        base_color: [0.16, 0.31, 0.45, 1.0],
        roughness: 0.62,
        metallic: 0.0,
        ..Default::default()
    };
    let dark_glass = CpuMaterial {
        name: "harbor_glass".into(),
        base_color: [0.02, 0.035, 0.055, 1.0],
        roughness: 0.05,
        metallic: 0.12,
        ior: 1.52,
        ..Default::default()
    };
    let beacon_glow = CpuMaterial {
        name: "lighthouse_fresnel".into(),
        base_color: [1.0, 0.92, 0.72, 1.0],
        roughness: 0.1,
        metallic: 0.0,
        emissive: [14.0, 10.5, 4.8],
        ..Default::default()
    };
    let mut rock_boulder = generate_procedural_pbr(ProceduralMaterialKind::WeatheredConcrete, 512);
    rock_boulder.shading_model = ShadingModel3d::TerrainTriplanar;
    rock_boulder.base_color = [0.36, 0.34, 0.31, 1.0];
    let sail_canvas = CpuMaterial {
        name: "sail_canvas".into(),
        base_color: [0.90, 0.86, 0.78, 1.0],
        roughness: 0.78,
        metallic: 0.0,
        ..Default::default()
    };

    let materials = vec![
        bake_island_terrain_material(1024),      // 0
        bake_ocean_water_material(512),          // 1
        generate_harbor_stone_material(512),     // 2
        generate_terracotta_tiles_material(512), // 3
        generate_coastal_plaster_material("plaster_cream", [0.84, 0.78, 0.67], 512, 1), // 4
        generate_coastal_plaster_material("plaster_ochre", [0.76, 0.56, 0.34], 512, 2), // 5
        generate_coastal_plaster_material("plaster_salmon", [0.72, 0.44, 0.36], 512, 3), // 6
        generate_lighthouse_tower_material(512), // 7
        copper_patina,                           // 8
        generate_procedural_pbr(ProceduralMaterialKind::WetWood, 512), // 9
        generate_procedural_pbr(ProceduralMaterialKind::RustedIron, 512), // 10
        shutter_blue,                            // 11
        generate_lit_window_material("harbor_warm_win", [1.0, 0.72, 0.35], 3.2, 11), // 12
        dark_glass,                              // 13
        beacon_glow,                             // 14
        generate_boat_hull_material("boat_white", [0.86, 0.84, 0.79], 512), // 15
        generate_boat_hull_material("boat_navy", [0.14, 0.22, 0.36], 512), // 16
        generate_boat_hull_material("boat_teal", [0.16, 0.40, 0.42], 512), // 17
        generate_pine_foliage_material(512),     // 18
        rock_boulder,                            // 19
        sail_canvas,                             // 20
    ];

    let mut items: Vec<ProceduralWorldItem> = Vec::with_capacity(550);

    // 1. Sculpted 160x160 Island Terrain + Animated Ocean Plane (Y = 0.0)
    items.push(ProceduralWorldItem {
        mesh: build_island_terrain_mesh(),
        material_index: mat_terrain,
        transform: Mat4::IDENTITY,
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    items.push(ProceduralWorldItem {
        mesh: make_plane(OCEAN_EXTENT, OCEAN_EXTENT, 1.0, 1.0),
        material_index: mat_ocean,
        transform: Mat4::IDENTITY,
        cast_shadow: false,
        rain_fall_speed: 0.0,
    });

    // 2. Dressed Stone Harbor Quay Promenade & L-Shaped Breakwater Pier
    // Main waterfront stone seawall along Z = -2.2
    items.push(ProceduralWorldItem {
        mesh: make_beveled_box(27.0, 2.8, 5.2, 0.06, 0.35),
        material_index: mat_stone,
        transform: Mat4::from_translation(Vec3::new(4.2, 0.25, -3.2)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    // Chamfered granite coping cap along quay front edge
    for i in 0..10 {
        let cx = -8.0 + i as f32 * 2.7;
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(2.64, 0.22, 0.65, 0.035, 0.6),
            material_index: mat_stone,
            transform: Mat4::from_translation(Vec3::new(cx, 1.66, -0.82)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
    }
    // East breakwater pier arm extending out to Z = +14.2
    items.push(ProceduralWorldItem {
        mesh: make_beveled_box(3.6, 2.7, 17.0, 0.07, 0.35),
        material_index: mat_stone,
        transform: Mat4::from_translation(Vec3::new(16.4, 0.20, 6.2)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    // Breakwater outer L-hook protecting the harbor entrance
    items.push(ProceduralWorldItem {
        mesh: make_beveled_box(10.4, 2.7, 3.4, 0.07, 0.35),
        material_index: mat_stone,
        transform: Mat4::from_translation(Vec3::new(12.2, 0.20, 13.8)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    // Small red-iron harbor entrance beacon at pier tip (7.6, 1.55, 13.8)
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(0.28, 0.42, 3.2, 18),
        material_index: mat_lighthouse,
        transform: Mat4::from_translation(Vec3::new(7.6, 3.1, 13.8)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(0.22, 0.22, 0.48, 16),
        material_index: mat_beacon_glow,
        transform: Mat4::from_translation(Vec3::new(7.6, 4.88, 13.8)),
        cast_shadow: false,
        rain_fall_speed: 0.0,
    });
    items.push(ProceduralWorldItem {
        mesh: make_cupola_dome(0.32, 0.36, 10, 18),
        material_index: mat_copper_patina,
        transform: Mat4::from_translation(Vec3::new(7.6, 5.12, 13.8)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });

    // Timber pier fender pilings + iron mooring bollards + vintage harbor lamps along the quay
    for i in 0..9 {
        let px = -7.2 + i as f32 * 2.85;
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.14, 0.16, 2.5, 12),
            material_index: mat_wood,
            transform: Mat4::from_translation(Vec3::new(px, 0.65, -0.45)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        if i % 2 == 0 {
            // Cast-iron mooring bollard
            items.push(ProceduralWorldItem {
                mesh: make_cylinder(0.13, 0.16, 0.42, 14),
                material_index: mat_iron,
                transform: Mat4::from_translation(Vec3::new(px + 0.4, 1.88, -0.88)),
                cast_shadow: true,
                rain_fall_speed: 0.0,
            });
            items.push(ProceduralWorldItem {
                mesh: make_cylinder(0.18, 0.18, 0.07, 14),
                material_index: mat_iron,
                transform: Mat4::from_translation(Vec3::new(px + 0.4, 2.09, -0.88)),
                cast_shadow: true,
                rain_fall_speed: 0.0,
            });
        }
    }
    // Harbor promenade vintage warm lantern posts
    for &(lx, lz) in &[(-5.5, -1.2), (1.8, -1.2), (9.6, -1.2), (15.4, 5.5)] {
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.06, 0.11, 3.6, 12),
            material_index: mat_iron,
            transform: Mat4::from_translation(Vec3::new(lx, 3.4, lz)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.17, 0.13, 0.36, 10),
            material_index: mat_beacon_glow,
            transform: Mat4::from_translation(Vec3::new(lx, 5.35, lz)),
            cast_shadow: false,
            rain_fall_speed: 0.0,
        });
        items.push(ProceduralWorldItem {
            mesh: make_cupola_dome(0.24, 0.22, 8, 12),
            material_index: mat_iron,
            transform: Mat4::from_translation(Vec3::new(lx, 5.52, lz)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
    }
    // Wooden cargo crates & barrels stacked by the quay
    for &(cx, cz, rot) in &[(-3.6, -2.0, 0.2), (-2.8, -2.2, -0.15), (12.2, -1.9, 0.35)] {
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(0.72, 0.62, 0.68, 0.025, 1.2),
            material_index: mat_wood,
            transform: Mat4::from_rotation_translation(
                Quat::from_rotation_y(rot),
                Vec3::new(cx, 1.96, cz),
            ),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
    }

    // 3. Hero Coastal Lighthouse on the Western Rocky Headland (-17.0, 8.85, -5.5)
    let lh = Vec3::new(-17.0, 8.85, -5.5);
    // Octagonal dressed stone plinth foundation
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(2.65, 3.05, 2.2, 16),
        material_index: mat_stone,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 0.6, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    // Tapered cylindrical red-and-white masonry lighthouse tower (11.5m tall!)
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(1.52, 2.25, 11.4, 40),
        material_index: mat_lighthouse,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 7.2, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    // Entrance vestibule porch facing the harbor (+X/+Z)
    items.push(ProceduralWorldItem {
        mesh: make_beveled_box(1.65, 2.45, 1.85, 0.05, 0.45),
        material_index: mat_plaster_cream,
        transform: Mat4::from_rotation_translation(
            Quat::from_rotation_y(0.65),
            lh + Vec3::new(1.55, 2.25, 1.15),
        ),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    items.push(ProceduralWorldItem {
        mesh: make_pitched_roof(1.95, 2.15, 0.72, 0.7),
        material_index: mat_terracotta,
        transform: Mat4::from_rotation_translation(
            Quat::from_rotation_y(0.65),
            lh + Vec3::new(1.55, 3.45, 1.15),
        ),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    // Corbeled stone gallery balcony slab at top of tower
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(2.15, 1.62, 0.55, 36),
        material_index: mat_stone,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 13.05, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    // Openwork iron gallery railing: top & mid torus rings + 20 vertical balusters
    items.push(ProceduralWorldItem {
        mesh: make_torus_ring(2.05, 0.045, 40, 10),
        material_index: mat_iron,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 14.28, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    items.push(ProceduralWorldItem {
        mesh: make_torus_ring(2.05, 0.032, 40, 8),
        material_index: mat_iron,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 13.80, 0.0)),
        cast_shadow: false,
        rain_fall_speed: 0.0,
    });
    for i in 0..20 {
        let a = (i as f32 / 20.0) * std::f32::consts::TAU;
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.025, 0.025, 0.96, 6),
            material_index: mat_iron,
            transform: Mat4::from_translation(
                lh + Vec3::new(a.cos() * 2.05, 13.80, a.sin() * 2.05),
            ),
            cast_shadow: false,
            rain_fall_speed: 0.0,
        });
    }
    // Lantern room parapet drum + glowing golden Fresnel lens core + vertical iron window mullions
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(1.36, 1.38, 0.85, 28),
        material_index: mat_iron,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 13.75, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(1.18, 1.18, 1.75, 24),
        material_index: mat_beacon_glow,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 15.05, 0.0)),
        cast_shadow: false,
        rain_fall_speed: 0.0,
    });
    for i in 0..10 {
        let a = (i as f32 / 10.0) * std::f32::consts::TAU;
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.04, 0.04, 1.85, 8),
            material_index: mat_iron,
            transform: Mat4::from_translation(
                lh + Vec3::new(a.cos() * 1.32, 15.05, a.sin() * 1.32),
            ),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
    }
    // Weathered patina copper cupola dome + lightning rod spire
    items.push(ProceduralWorldItem {
        mesh: make_cupola_dome(1.54, 1.75, 16, 32),
        material_index: mat_copper_patina,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 15.92, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(0.02, 0.06, 1.35, 10),
        material_index: mat_iron,
        transform: Mat4::from_translation(lh + Vec3::new(0.0, 18.25, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });

    // 4. Terraced Coastal Harbor Village (7 Multi-Part Mediterranean Stone & Lime-Plaster Cottages)
    #[allow(clippy::too_many_arguments)]
    fn add_harbor_house(
        items: &mut Vec<ProceduralWorldItem>,
        pos: Vec3,
        size: Vec3,
        rot_y: f32,
        wall_mat: usize,
        roof_mat: usize,
        stone_mat: usize,
        shutter_mat: usize,
        warm_win_mat: usize,
        dark_win_mat: usize,
        wood_mat: usize,
        floors: u32,
        lit_mask: u32,
    ) {
        let rot = Quat::from_rotation_y(rot_y);
        let xf = |local: Vec3| Mat4::from_rotation_translation(rot, pos + rot * local);

        // Dressed stone foundation plinth sinking cleanly into hillside
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(size.x + 0.25, 2.2, size.z + 0.25, 0.05, 0.4),
            material_index: stone_mat,
            transform: xf(Vec3::new(0.0, -0.5, 0.0)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Main lime-plaster chamfered facade body
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(size.x, size.y, size.z, 0.06, 0.35),
            material_index: wall_mat,
            transform: xf(Vec3::new(0.0, size.y * 0.5 + 0.45, 0.0)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Pitched terracotta barrel-tile gable roof + plaster gable pediment walls
        let ridge_h = (size.x * 0.30).clamp(1.1, 2.2);
        items.push(ProceduralWorldItem {
            mesh: make_gable_end_walls(size.x - 0.04, size.z - 0.04, ridge_h, 0.35),
            material_index: wall_mat,
            transform: xf(Vec3::new(0.0, size.y + 0.45, 0.0)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        items.push(ProceduralWorldItem {
            mesh: make_pitched_roof(size.x + 0.95, size.z + 0.85, ridge_h, 0.45),
            material_index: roof_mat,
            transform: xf(Vec3::new(0.0, size.y + 0.45, 0.0)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Stone chimney rising through roof slope
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(0.58, 1.5, 0.58, 0.03, 0.6),
            material_index: stone_mat,
            transform: xf(Vec3::new(
                size.x * 0.22,
                size.y + ridge_h * 0.72 + 0.55,
                -size.z * 0.18,
            )),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });

        // Harbor-facing (+Z) recessed windows with painted wooden shutters & stone sills
        let cols = if size.x >= 5.6 { 3 } else { 2 };
        let front_z = size.z * 0.5;
        for fl in 0..floors {
            let wy = 1.85 + fl as f32 * 2.55;
            if wy + 0.7 > size.y + 0.35 {
                break;
            }
            for c in 0..cols {
                let wx = -size.x * 0.30 + (c as f32 / (cols - 1).max(1) as f32) * (size.x * 0.60);
                // Ground floor center doorway
                if fl == 0 && c == cols / 2 {
                    items.push(ProceduralWorldItem {
                        mesh: make_beveled_box(1.18, 2.15, 0.16, 0.025, 0.7),
                        material_index: wood_mat,
                        transform: xf(Vec3::new(wx, 1.55, front_z + 0.03)),
                        cast_shadow: false,
                        rain_fall_speed: 0.0,
                    });
                    continue;
                }
                let is_lit = ((lit_mask >> (fl * 3 + c as u32)) & 1) == 1;
                // Stone sill & wooden lintel
                items.push(ProceduralWorldItem {
                    mesh: make_beveled_box(1.12, 0.11, 0.24, 0.02, 0.6),
                    material_index: stone_mat,
                    transform: xf(Vec3::new(wx, wy - 0.68, front_z + 0.08)),
                    cast_shadow: true,
                    rain_fall_speed: 0.0,
                });
                items.push(ProceduralWorldItem {
                    mesh: make_beveled_box(1.18, 0.12, 0.20, 0.02, 0.8),
                    material_index: wood_mat,
                    transform: xf(Vec3::new(wx, wy + 0.68, front_z + 0.06)),
                    cast_shadow: true,
                    rain_fall_speed: 0.0,
                });
                // Window glass pane (1:1 UV)
                items.push(ProceduralWorldItem {
                    mesh: make_unit_uv_box(0.86, 1.24, 0.08),
                    material_index: if is_lit { warm_win_mat } else { dark_win_mat },
                    transform: xf(Vec3::new(wx, wy, front_z + 0.03)),
                    cast_shadow: false,
                    rain_fall_speed: 0.0,
                });
                // Open Mediterranean painted wooden shutters flanking left & right
                for &sd in &[-1.0f32, 1.0] {
                    items.push(ProceduralWorldItem {
                        mesh: make_beveled_box(0.36, 1.22, 0.06, 0.012, 1.0),
                        material_index: shutter_mat,
                        transform: xf(Vec3::new(wx + sd * 0.62, wy, front_z + 0.07)),
                        cast_shadow: true,
                        rain_fall_speed: 0.0,
                    });
                }
            }
        }
    }

    // Waterfront first-row harbor houses along quay promenade + upper hillside terraced villas
    let upper_y0 = island_height(-2.0, -14.8) - 0.8;
    let upper_y1 = island_height(5.6, -15.4) - 0.8;
    let upper_y2 = island_height(12.8, -14.0) - 0.8;
    let houses: [(Vec3, Vec3, f32, usize, u32, u32); 7] = [
        (
            Vec3::new(-4.8, 1.2, -7.2),
            Vec3::new(5.8, 5.6, 5.2),
            0.08,
            mat_plaster_cream,
            2,
            0b101_010,
        ),
        (
            Vec3::new(1.6, 1.2, -7.6),
            Vec3::new(6.2, 6.8, 5.6),
            -0.04,
            mat_plaster_ochre,
            2,
            0b011_101,
        ),
        (
            Vec3::new(8.2, 1.2, -7.4),
            Vec3::new(5.6, 5.2, 5.0),
            0.06,
            mat_plaster_salmon,
            2,
            0b100_011,
        ),
        (
            Vec3::new(14.0, 1.2, -6.5),
            Vec3::new(5.2, 4.6, 4.8),
            -0.22,
            mat_stone,
            2,
            0b010_100,
        ),
        // Upper hillside terraced villas anchored cleanly on terrain height
        (
            Vec3::new(-2.0, upper_y0, -14.8),
            Vec3::new(6.6, 5.8, 5.4),
            0.12,
            mat_plaster_salmon,
            2,
            0b110_010,
        ),
        (
            Vec3::new(5.6, upper_y1, -15.4),
            Vec3::new(6.2, 6.2, 5.2),
            -0.08,
            mat_plaster_cream,
            2,
            0b010_110,
        ),
        (
            Vec3::new(12.8, upper_y2, -14.0),
            Vec3::new(5.4, 5.0, 4.8),
            -0.18,
            mat_plaster_ochre,
            2,
            0b101_001,
        ),
    ];
    for (pos, size, rot_y, wmat, floors, lit_mask) in houses {
        add_harbor_house(
            &mut items,
            pos,
            size,
            rot_y,
            wmat,
            mat_terracotta,
            mat_stone,
            mat_shutter_blue,
            mat_warm_win,
            mat_dark_glass,
            mat_wood,
            floors,
            lit_mask,
        );
    }

    // 5. Detailed Curved Wooden Fishing Boats & Sailboat Moored in the Harbor Basin
    let boats: [(Vec3, f32, f32, usize, bool); 4] = [
        (
            Vec3::new(-1.8, 0.08, 4.8),
            0.42,
            1.05,
            mat_boat_white,
            false,
        ),
        (Vec3::new(5.8, 0.08, 6.8), -0.35, 1.18, mat_boat_navy, true),
        (
            Vec3::new(10.6, 0.08, 3.2),
            -0.78,
            0.92,
            mat_boat_teal,
            false,
        ),
        (
            Vec3::new(-5.2, 0.08, 9.6),
            0.85,
            0.96,
            mat_boat_white,
            false,
        ),
    ];
    for (bpos, brot, bscale, bmat, with_sail) in boats {
        let rot = Quat::from_rotation_y(brot);
        let xf = |local: Vec3| Mat4::from_rotation_translation(rot, bpos + rot * (local * bscale));
        let len = 5.4 * bscale;
        let beam = 2.05 * bscale;
        let depth = 1.05 * bscale;

        // Lofted curved wooden hull + deck
        items.push(ProceduralWorldItem {
            mesh: make_boat_hull(len, beam, depth),
            material_index: bmat,
            transform: Mat4::from_rotation_translation(rot, bpos),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Pilot wheelhouse cabin with overhanging roof & glowing cabin windows
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(1.15 * bscale, 1.18 * bscale, 1.55 * bscale, 0.04, 0.8),
            material_index: mat_plaster_cream,
            transform: xf(Vec3::new(0.0, 0.92, -0.45)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(1.32 * bscale, 0.12 * bscale, 1.78 * bscale, 0.025, 0.9),
            material_index: mat_wood,
            transform: xf(Vec3::new(0.0, 1.54, -0.42)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        items.push(ProceduralWorldItem {
            mesh: make_unit_uv_box(0.88 * bscale, 0.44 * bscale, 1.60 * bscale),
            material_index: mat_warm_win,
            transform: xf(Vec3::new(0.0, 1.12, -0.45)),
            cast_shadow: false,
            rain_fall_speed: 0.0,
        });
        // Tapered wooden mast + cross-boom + forestay rigging cable
        let mast_h = if with_sail { 5.8 } else { 4.2 } * bscale;
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.04 * bscale, 0.075 * bscale, mast_h, 10),
            material_index: mat_wood,
            transform: xf(Vec3::new(0.0, 0.55 + mast_h * 0.5 / bscale, 0.62)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        let mast_top = bpos + rot * (Vec3::new(0.0, 0.55 + mast_h / bscale - 0.2, 0.62) * bscale);
        let bow_tip = bpos + rot * (Vec3::new(0.0, 0.62, 2.55) * bscale);
        let stern_stay = bpos + rot * (Vec3::new(0.0, 0.55, -2.45) * bscale);
        items.push(ProceduralWorldItem {
            mesh: make_cable(mast_top, bow_tip, 0.04, 0.012, 8),
            material_index: mat_iron,
            transform: Mat4::IDENTITY,
            cast_shadow: false,
            rain_fall_speed: 0.0,
        });
        items.push(ProceduralWorldItem {
            mesh: make_cable(mast_top, stern_stay, 0.05, 0.012, 8),
            material_index: mat_iron,
            transform: Mat4::IDENTITY,
            cast_shadow: false,
            rain_fall_speed: 0.0,
        });
        // Furled / semi-hoisted canvas sail on the hero sailboat
        if with_sail {
            items.push(ProceduralWorldItem {
                mesh: make_beveled_box(0.14 * bscale, 0.24 * bscale, 2.85 * bscale, 0.04, 0.6),
                material_index: mat_sail_canvas,
                transform: xf(Vec3::new(0.0, 1.95, -0.75)),
                cast_shadow: true,
                rain_fall_speed: 0.0,
            });
        }
    }

    // 6. Sculpted Fractured Coastal Boulders & Breakwater Armor Rocks
    let boulders: [(f32, f32, f32, f32, f32, u32); 18] = [
        (-10.5, 1.5, 1.8, 1.3, 1.6, 11),
        (-13.2, 4.4, 2.2, 1.4, 1.8, 17),
        (-19.5, 2.8, 2.6, 1.8, 2.1, 23),
        (-22.0, -2.5, 2.4, 1.6, 2.2, 29),
        (-12.2, -10.8, 1.7, 1.2, 1.5, 31),
        (18.6, 4.5, 1.9, 1.3, 1.7, 37),
        (18.8, 8.8, 2.1, 1.4, 1.8, 41),
        (18.4, 13.5, 2.3, 1.5, 2.0, 43),
        (14.5, 16.0, 1.8, 1.2, 1.6, 47),
        (9.5, 16.2, 1.5, 1.1, 1.4, 53),
        (21.5, 1.2, 2.5, 1.7, 2.0, 59),
        (-28.5, 13.0, 2.8, 2.1, 2.4, 61),
        (-32.2, 15.6, 2.2, 1.8, 1.9, 67),
        (30.5, 18.8, 2.5, 1.9, 2.1, 71),
        (-8.2, -3.5, 1.3, 0.9, 1.2, 73),
        (-14.2, -0.8, 1.6, 1.1, 1.4, 79),
        (19.5, -2.8, 1.8, 1.2, 1.5, 83),
        (24.2, 8.5, 2.2, 1.5, 2.0, 89),
    ];
    for (bx, bz, sx, sy, sz, bseed) in boulders {
        let th = island_height(bx, bz);
        let by = th.max(-0.45) - sy * 0.12;
        items.push(ProceduralWorldItem {
            mesh: make_displaced_rock(1.0, sx, sy, sz, 0.36, bseed),
            material_index: mat_rock_boulder,
            transform: Mat4::from_rotation_translation(
                Quat::from_rotation_y(bseed as f32 * 0.7),
                Vec3::new(bx, by, bz),
            ),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
    }

    // 7. Organic Mediterranean Coastal Umbrella Pine Trees (deep dark-emerald layered flat canopies)
    let trees: [(f32, f32, f32, u32); 15] = [
        (-11.8, -8.5, 1.10, 101),
        (-14.6, -11.8, 1.22, 107),
        (-21.2, -8.8, 1.05, 113),
        (-7.8, -14.2, 1.20, 127),
        (-1.2, -20.5, 1.32, 131),
        (4.5, -21.0, 1.38, 137),
        (10.5, -19.8, 1.24, 139),
        (17.2, -13.2, 1.15, 149),
        (19.8, -7.8, 1.08, 151),
        (22.5, -1.8, 1.05, 157),
        (24.8, 3.0, 0.94, 163),
        (-12.2, -4.5, 0.82, 167),
        (2.4, -12.6, 0.90, 173),
        (9.8, -12.2, 0.92, 179),
        (-19.5, -13.0, 1.14, 181),
    ];
    for (tx, tz, scale, tseed) in trees {
        let ty = island_height(tx, tz);
        if ty < 1.2 {
            continue;
        }
        let trunk_h = 3.2 * scale;
        let lean = ((tseed % 7) as f32 - 3.0) * 0.04;
        // Tapered bark trunk embedded firmly into hillside
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.09 * scale, 0.19 * scale, trunk_h + 0.6, 10),
            material_index: mat_wood,
            transform: Mat4::from_rotation_translation(
                Quat::from_rotation_z(lean),
                Vec3::new(tx, ty + trunk_h * 0.42, tz),
            ),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Iconic wide flat Mediterranean umbrella-pine canopy (6 layered organic clusters)
        let crown_base = Vec3::new(tx - lean * trunk_h * 0.5, ty + trunk_h * 0.88, tz);
        let lobes: [(Vec3, Vec3, u32); 6] = [
            (
                Vec3::new(0.0, 0.35, 0.0),
                Vec3::new(2.15, 0.58, 2.05),
                tseed,
            ),
            (
                Vec3::new(1.15, 0.12, 0.65),
                Vec3::new(1.45, 0.48, 1.35),
                tseed + 1,
            ),
            (
                Vec3::new(-1.10, 0.18, -0.50),
                Vec3::new(1.50, 0.50, 1.40),
                tseed + 2,
            ),
            (
                Vec3::new(0.35, 0.68, -0.45),
                Vec3::new(1.30, 0.44, 1.25),
                tseed + 3,
            ),
            (
                Vec3::new(-0.75, 0.45, 0.85),
                Vec3::new(1.25, 0.42, 1.20),
                tseed + 4,
            ),
            (
                Vec3::new(0.85, 0.42, -0.85),
                Vec3::new(1.18, 0.40, 1.15),
                tseed + 5,
            ),
        ];
        for (off, rad, lseed) in lobes {
            items.push(ProceduralWorldItem {
                mesh: make_displaced_rock(
                    1.0,
                    rad.x * scale,
                    rad.y * scale,
                    rad.z * scale,
                    0.32,
                    lseed,
                ),
                material_index: mat_pine_foliage,
                transform: Mat4::from_translation(crown_base + off * scale),
                cast_shadow: true,
                rain_fall_speed: 0.0,
            });
        }
    }

    // Golden-Hour Coastal Lighting: Raking southwest sun illuminating harbor facades, cliffs & boats
    // with rich deep cool cobalt shadows and warm amber highlights!
    let default_lights = vec![
        Light3dSpec::Directional {
            direction: [0.68, -0.30, -0.66],
            color: [1.0, 0.72, 0.42],
            intensity: 6.2,
            lux: None,
            temperature_k: None,
            angular_diameter_deg: None,
            cast_shadow: true,
            shadow_priority: None,
        },
        // Lighthouse warm Fresnel beacon sweeping across the harbor bay
        Light3dSpec::Spot {
            pos: [-15.8, 23.8, -4.4],
            target: [4.0, 1.5, 6.0],
            color: [1.0, 0.84, 0.50],
            color_end: None,
            intensity: 280.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 65.0,
            inner_cone_deg: 16.0,
            outer_cone_deg: 36.0,
            cast_shadow: true,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.0,
        },
        // Warm harbor quay lanterns casting inviting amber pools onto the stone & water
        Light3dSpec::Point {
            pos: [-5.5, 5.2, -1.2],
            color: [1.0, 0.68, 0.32],
            color_end: None,
            intensity: 38.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 18.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.02,
        },
        Light3dSpec::Point {
            pos: [1.8, 5.2, -1.2],
            color: [1.0, 0.68, 0.32],
            color_end: None,
            intensity: 42.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 18.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.02,
        },
        Light3dSpec::Point {
            pos: [9.6, 5.2, -1.2],
            color: [1.0, 0.68, 0.32],
            color_end: None,
            intensity: 38.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 18.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.02,
        },
        // Breakwater pier tip beacon glow
        Light3dSpec::Point {
            pos: [7.6, 4.9, 13.8],
            color: [1.0, 0.78, 0.42],
            color_end: None,
            intensity: 32.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 16.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.03,
        },
    ];

    ProceduralWorld {
        materials,
        items,
        default_lights,
    }
}
