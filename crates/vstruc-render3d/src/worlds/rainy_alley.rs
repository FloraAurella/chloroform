//! Flagship Real-World Scene (Milestone 2 High-Detail Edition): `rainy_alley_2008`
//! High-detail modular Chinese residential rainy alley with:
//! - 1024px mipmapped wet asphalt with rainwater puddles (SSR reflections + animated rain ripples)
//! - Chamfered beveled concrete curbs, eaves, bollards, and utility cabinets
//! - Recessed multi-part windows with sills, mullions, and warm curtain-lit interior textures
//! - Genuine openwork iron balcony railings (balusters + handrails) & detailed AC units with fan grilles & pipes
//! - Framed weathered retro Chinese neon shop lightboxes mounted on iron wall brackets
//! - Multi-part tapered gooseneck streetlamps casting shadow-mapped volumetric light shafts

use crate::material::{
    generate_lit_window_material, generate_procedural_pbr, generate_retro_sign_material,
    CpuMaterial,
};
use crate::mesh::{
    make_beveled_box, make_box, make_cable, make_cylinder, make_plane, make_unit_uv_box,
};
use crate::worlds::{ProceduralWorld, ProceduralWorldItem};
use glam::{Mat4, Quat, Vec3};
use vstruc_core::{Light3dSpec, ProceduralMaterialKind};

struct Rng(u64);
impl Rng {
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695041);
        (self.0 >> 32) as u32
    }
    fn next_f32(&mut self) -> f32 {
        (self.next_u32() & 0x00ff_ffff) as f32 / 16_777_215.0
    }
}

fn emissive_mat(name: &str, rgb: [f32; 3], strength: f32, base: [f32; 3]) -> CpuMaterial {
    CpuMaterial {
        name: name.into(),
        base_color: [base[0], base[1], base[2], 1.0],
        roughness: 0.2,
        metallic: 0.0,
        emissive: [rgb[0] * strength, rgb[1] * strength, rgb[2] * strength],
        ..Default::default()
    }
}

pub fn build_rainy_alley(rain_intensity: f32, seed: u64) -> ProceduralWorld {
    let mut rng = Rng(seed ^ 0x2008_0512);

    // High-resolution cached procedural PBR material palette
    let mat_asphalt = 0;
    let mat_concrete = 1;
    let mat_brick = 2;
    let mat_metal = 3;
    let mat_rust = 4;
    let mat_dark_glass = 5;
    let mat_warm_win_a = 6;
    let mat_warm_win_b = 7;
    let mat_sodium_bulb = 8;
    let mat_cyan_sign = 9;
    let mat_crimson_sign = 10;
    let mat_rain = 11;
    let mat_trim = 12;
    let mat_wood = 13;
    let mat_fan_dark = 14;

    let dark_glass = CpuMaterial {
        name: "dark_window_glass".into(),
        base_color: [0.02, 0.03, 0.045, 1.0],
        roughness: 0.05,
        metallic: 0.12,
        ior: 1.52,
        ..Default::default()
    };
    let trim_mat = CpuMaterial {
        name: "dark_trim".into(),
        base_color: [0.065, 0.070, 0.080, 1.0],
        roughness: 0.65,
        metallic: 0.15,
        ..Default::default()
    };
    let fan_dark = CpuMaterial {
        name: "ac_fan_recess".into(),
        base_color: [0.018, 0.020, 0.024, 1.0],
        roughness: 0.85,
        metallic: 0.2,
        ..Default::default()
    };

    let materials = vec![
        generate_procedural_pbr(ProceduralMaterialKind::WetAsphalt, 1024),
        generate_procedural_pbr(ProceduralMaterialKind::WeatheredConcrete, 1024),
        generate_procedural_pbr(ProceduralMaterialKind::RedBrick, 1024),
        generate_procedural_pbr(ProceduralMaterialKind::BrushedMetal, 512),
        generate_procedural_pbr(ProceduralMaterialKind::RustedIron, 512),
        dark_glass,
        generate_lit_window_material("warm_window_a", [1.0, 0.74, 0.38], 3.8, 17),
        generate_lit_window_material("warm_window_b", [0.95, 0.84, 0.62], 3.2, 43),
        emissive_mat("sodium_lamp", [1.0, 0.58, 0.22], 12.0, [1.0, 0.86, 0.64]),
        generate_retro_sign_material(
            "cyan_shop_sign",
            [0.16, 0.86, 0.98],
            [0.82, 0.96, 1.0],
            4.8,
            0,
        ),
        generate_retro_sign_material(
            "crimson_shop_sign",
            [0.98, 0.16, 0.12],
            [1.0, 0.72, 0.30],
            5.2,
            1,
        ),
        emissive_mat("rain_streak", [0.46, 0.56, 0.70], 0.58, [0.45, 0.55, 0.68]),
        trim_mat,
        generate_procedural_pbr(ProceduralMaterialKind::WetWood, 512),
        fan_dark,
    ];

    let mut items = Vec::with_capacity(950);

    fn add_box(
        items: &mut Vec<ProceduralWorldItem>,
        pos: Vec3,
        size: Vec3,
        rot_y: f32,
        mat: usize,
        uv_per_m: f32,
        cast_shadow: bool,
    ) {
        items.push(ProceduralWorldItem {
            mesh: make_box(size.x, size.y, size.z, uv_per_m),
            material_index: mat,
            transform: Mat4::from_rotation_translation(Quat::from_rotation_y(rot_y), pos),
            cast_shadow,
            rain_fall_speed: 0.0,
        });
    }

    fn add_bevel(
        items: &mut Vec<ProceduralWorldItem>,
        pos: Vec3,
        size: Vec3,
        bevel: f32,
        rot_y: f32,
        mat: usize,
        uv_per_m: f32,
        cast_shadow: bool,
    ) {
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(size.x, size.y, size.z, bevel, uv_per_m),
            material_index: mat,
            transform: Mat4::from_rotation_translation(Quat::from_rotation_y(rot_y), pos),
            cast_shadow,
            rain_fall_speed: 0.0,
        });
    }

    // 1. Wet asphalt alley roadway + beveled segmented concrete curbs & storm drains
    items.push(ProceduralWorldItem {
        mesh: make_plane(14.0, 88.0, 3.0, 18.0),
        material_index: mat_asphalt,
        transform: Mat4::from_translation(Vec3::new(0.0, 0.0, -14.0)),
        cast_shadow: false,
        rain_fall_speed: 0.0,
    });
    for side in [-1.0f32, 1.0f32] {
        // Sidewalk deck
        add_bevel(
            &mut items,
            Vec3::new(side * 4.45, 0.10, -14.0),
            Vec3::new(2.1, 0.20, 88.0),
            0.03,
            0.0,
            mat_concrete,
            0.35,
            true,
        );
        // Segmented chamfered granite curb blocks along the gutter
        for ci in -10..=6 {
            let cz = ci as f32 * 4.4;
            add_bevel(
                &mut items,
                Vec3::new(side * 3.36, 0.115, cz),
                Vec3::new(0.22, 0.23, 4.32),
                0.032,
                0.0,
                mat_concrete,
                0.45,
                true,
            );
        }
        // Storm drain grates recessed along gutter edge
        for zi in -5..=3 {
            let z = zi as f32 * 7.8;
            add_bevel(
                &mut items,
                Vec3::new(side * 3.08, 0.014, z),
                Vec3::new(0.42, 0.028, 0.68),
                0.008,
                0.0,
                mat_rust,
                1.0,
                false,
            );
        }
    }

    // 2. Flanking 4-5 story apartment facades with recessed windows, openwork railings & detailed AC units
    for side in [-1.0f32, 1.0f32] {
        let face_x = side * 5.2;
        let inward = -side;
        for bi in 0..5 {
            let z_center = 16.0 - bi as f32 * 13.5;
            let b_depth = 12.6;
            let b_width = 7.2;
            let floors = if (bi + (side > 0.0) as usize) % 2 == 0 {
                5
            } else {
                4
            };
            let b_height = floors as f32 * 3.15 + 1.2;
            let wall_mat = if bi % 2 == 1 { mat_brick } else { mat_concrete };

            // Main building mass
            add_box(
                &mut items,
                Vec3::new(face_x + side * (b_width * 0.5), b_height * 0.5, z_center),
                Vec3::new(b_width, b_height, b_depth),
                0.0,
                wall_mat,
                0.30,
                true,
            );
            // Beveled roof parapet ledge
            add_bevel(
                &mut items,
                Vec3::new(
                    face_x + side * (b_width * 0.5 - 0.15),
                    b_height + 0.30,
                    z_center,
                ),
                Vec3::new(b_width + 0.35, 0.60, b_depth + 0.2),
                0.04,
                0.0,
                mat_trim,
                0.3,
                true,
            );
            // Vertical concrete rainwater downpipe between adjacent apartment blocks
            items.push(ProceduralWorldItem {
                mesh: make_cylinder(0.055, 0.055, b_height - 0.6, 8),
                material_index: mat_rust,
                transform: Mat4::from_translation(Vec3::new(
                    face_x + inward * 0.12,
                    b_height * 0.5,
                    z_center + b_depth * 0.47,
                )),
                cast_shadow: true,
                rain_fall_speed: 0.0,
            });

            // Ground-floor beveled concrete canopy overhang + recessed metal roller shutters + structural pilasters
            add_bevel(
                &mut items,
                Vec3::new(face_x + inward * 0.54, 3.06, z_center),
                Vec3::new(1.12, 0.24, b_depth - 0.2),
                0.03,
                0.0,
                mat_concrete,
                0.4,
                true,
            );
            // Roller shutter hood box under canopy
            add_bevel(
                &mut items,
                Vec3::new(face_x + inward * 0.16, 2.74, z_center),
                Vec3::new(0.28, 0.32, b_depth - 1.4),
                0.02,
                0.0,
                mat_trim,
                0.6,
                true,
            );
            // Corrugated metal shop shutter
            add_box(
                &mut items,
                Vec3::new(face_x + inward * 0.05, 1.38, z_center),
                Vec3::new(0.10, 2.52, b_depth - 1.8),
                0.0,
                mat_metal,
                0.55,
                false,
            );
            // Pilaster columns flanking each shop bay
            for &pz in &[z_center - b_depth * 0.44, z_center + b_depth * 0.44] {
                add_bevel(
                    &mut items,
                    Vec3::new(face_x + inward * 0.16, 1.52, pz),
                    Vec3::new(0.36, 3.04, 0.58),
                    0.025,
                    0.0,
                    mat_concrete,
                    0.4,
                    true,
                );
            }

            // Weathered glowing retro shop lightboxes mounted on dual iron brackets
            if bi == 1 && side < 0.0 {
                let sx = face_x + inward * 0.88;
                let sy = 4.05;
                let sz = z_center + 4.9;
                // Iron mounting brackets connecting sign to facade
                for &by in &[sy - 0.72, sy + 0.72] {
                    add_box(
                        &mut items,
                        Vec3::new(face_x + inward * 0.36, by, sz),
                        Vec3::new(0.76, 0.055, 0.06),
                        0.0,
                        mat_rust,
                        1.0,
                        true,
                    );
                }
                // Signboard outer metal housing + textured illuminated acrylic face
                add_bevel(
                    &mut items,
                    Vec3::new(sx, sy, sz),
                    Vec3::new(0.96, 1.92, 0.20),
                    0.025,
                    0.0,
                    mat_trim,
                    1.0,
                    true,
                );
                items.push(ProceduralWorldItem {
                    mesh: make_unit_uv_box(0.86, 1.80, 0.24),
                    material_index: mat_cyan_sign,
                    transform: Mat4::from_translation(Vec3::new(sx, sy, sz)),
                    cast_shadow: false,
                    rain_fall_speed: 0.0,
                });
            }
            if bi == 2 && side > 0.0 {
                let sx = face_x + inward * 0.88;
                let sy = 4.15;
                let sz = z_center + 4.8;
                for &by in &[sy - 0.76, sy + 0.76] {
                    add_box(
                        &mut items,
                        Vec3::new(face_x + inward * 0.36, by, sz),
                        Vec3::new(0.76, 0.055, 0.06),
                        0.0,
                        mat_rust,
                        1.0,
                        true,
                    );
                }
                add_bevel(
                    &mut items,
                    Vec3::new(sx, sy, sz),
                    Vec3::new(0.94, 2.02, 0.20),
                    0.025,
                    0.0,
                    mat_trim,
                    1.0,
                    true,
                );
                items.push(ProceduralWorldItem {
                    mesh: make_unit_uv_box(0.84, 1.88, 0.24),
                    material_index: mat_crimson_sign,
                    transform: Mat4::from_translation(Vec3::new(sx, sy, sz)),
                    cast_shadow: false,
                    rain_fall_speed: 0.0,
                });
            }

            // Upper floors: beveled floor bands, recessed multi-part windows, openwork iron railings & AC units
            for fl in 1..floors {
                let y_fl = 1.45 + fl as f32 * 3.15;
                add_bevel(
                    &mut items,
                    Vec3::new(face_x + inward * 0.10, y_fl - 1.15, z_center),
                    Vec3::new(0.24, 0.24, b_depth + 0.06),
                    0.025,
                    0.0,
                    mat_trim,
                    0.4,
                    false,
                );

                for col in 0..3 {
                    let wz = z_center - 3.9 + col as f32 * 3.9;
                    let r = rng.next_f32();
                    let wmat = if r < 0.14 {
                        mat_warm_win_a
                    } else if r < 0.26 {
                        mat_warm_win_b
                    } else {
                        mat_dark_glass
                    };

                    // Recessed multi-part window surround (top lintel, bottom beveled sill, left/right jambs)
                    add_bevel(
                        &mut items,
                        Vec3::new(face_x + inward * 0.16, y_fl + 0.98, wz),
                        Vec3::new(0.28, 0.14, 1.66),
                        0.02,
                        0.0,
                        mat_concrete,
                        0.5,
                        true,
                    );
                    add_bevel(
                        &mut items,
                        Vec3::new(face_x + inward * 0.18, y_fl - 0.72, wz),
                        Vec3::new(0.32, 0.12, 1.72),
                        0.02,
                        0.0,
                        mat_concrete,
                        0.5,
                        true,
                    );
                    for &jz in &[wz - 0.74, wz + 0.74] {
                        add_box(
                            &mut items,
                            Vec3::new(face_x + inward * 0.11, y_fl + 0.14, jz),
                            Vec3::new(0.18, 1.62, 0.11),
                            0.0,
                            mat_trim,
                            0.8,
                            false,
                        );
                    }
                    // Window pane (recessed slightly inside frame, 1:1 UV for curtains & mullions)
                    items.push(ProceduralWorldItem {
                        mesh: make_unit_uv_box(0.06, 1.54, 1.38),
                        material_index: wmat,
                        transform: Mat4::from_translation(Vec3::new(
                            face_x + inward * 0.06,
                            y_fl + 0.14,
                            wz,
                        )),
                        cast_shadow: false,
                        rain_fall_speed: 0.0,
                    });
                    add_box(
                        &mut items,
                        Vec3::new(face_x + inward * 0.11, y_fl + 0.14, wz),
                        Vec3::new(0.05, 1.54, 0.05),
                        0.0,
                        mat_trim,
                        1.0,
                        false,
                    );

                    // Openwork iron balcony on middle column, detailed AC condenser on side columns
                    if col == 1 {
                        // Beveled concrete balcony slab
                        add_bevel(
                            &mut items,
                            Vec3::new(face_x + inward * 0.56, y_fl - 0.68, wz),
                            Vec3::new(1.16, 0.16, 2.58),
                            0.025,
                            0.0,
                            mat_concrete,
                            0.4,
                            true,
                        );
                        // Openwork iron railing: top handrail + bottom rail + vertical balusters!
                        let rail_x = face_x + inward * 1.07;
                        add_box(
                            &mut items,
                            Vec3::new(rail_x, y_fl + 0.24, wz),
                            Vec3::new(0.055, 0.055, 2.54),
                            0.0,
                            mat_rust,
                            1.0,
                            true,
                        );
                        add_box(
                            &mut items,
                            Vec3::new(rail_x, y_fl - 0.50, wz),
                            Vec3::new(0.045, 0.045, 2.54),
                            0.0,
                            mat_rust,
                            1.0,
                            false,
                        );
                        for bi_bar in 0..7 {
                            let bz = wz - 1.18 + bi_bar as f32 * (2.36 / 6.0);
                            add_box(
                                &mut items,
                                Vec3::new(rail_x, y_fl - 0.13, bz),
                                Vec3::new(0.032, 0.76, 0.032),
                                0.0,
                                mat_rust,
                                1.0,
                                false,
                            );
                        }
                        // Side return rails connecting balcony front back to wall
                        for &rz in &[wz - 1.24, wz + 1.24] {
                            add_box(
                                &mut items,
                                Vec3::new(face_x + inward * 0.55, y_fl + 0.24, rz),
                                Vec3::new(1.06, 0.05, 0.05),
                                0.0,
                                mat_rust,
                                1.0,
                                false,
                            );
                        }
                    } else if rng.next_f32() < 0.62 {
                        // Detailed AC outdoor unit: beveled casing + dark fan grille + mounting brackets
                        let ac_x = face_x + inward * 0.30;
                        let ac_y = y_fl - 0.32;
                        let ac_z = wz + 1.12;
                        add_bevel(
                            &mut items,
                            Vec3::new(ac_x, ac_y, ac_z),
                            Vec3::new(0.42, 0.56, 0.78),
                            0.025,
                            0.0,
                            mat_metal,
                            0.9,
                            true,
                        );
                        // Circular dark fan grille on inward face
                        items.push(ProceduralWorldItem {
                            mesh: make_cylinder(0.20, 0.20, 0.04, 14),
                            material_index: mat_fan_dark,
                            transform: Mat4::from_rotation_translation(
                                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                                Vec3::new(ac_x + inward * 0.21, ac_y, ac_z - 0.12),
                            ),
                            cast_shadow: false,
                            rain_fall_speed: 0.0,
                        });
                        // L-bracket support shelf under AC
                        add_box(
                            &mut items,
                            Vec3::new(face_x + inward * 0.28, ac_y - 0.31, ac_z),
                            Vec3::new(0.52, 0.04, 0.72),
                            0.0,
                            mat_rust,
                            1.0,
                            false,
                        );
                    }
                }
            }
        }
    }

    // 3. Distant closing apartment facade + glowing exit alley arch at z = -52
    add_box(
        &mut items,
        Vec3::new(0.0, 9.0, -52.0),
        Vec3::new(22.0, 18.0, 4.0),
        0.0,
        mat_concrete,
        0.25,
        true,
    );
    add_bevel(
        &mut items,
        Vec3::new(0.0, 4.95, -49.7),
        Vec3::new(5.2, 0.55, 0.8),
        0.05,
        0.0,
        mat_concrete,
        0.4,
        true,
    );
    add_box(
        &mut items,
        Vec3::new(0.0, 2.4, -49.85),
        Vec3::new(4.2, 4.8, 0.3),
        0.0,
        mat_dark_glass,
        1.0,
        false,
    );

    // 4. Multi-part cast-iron gooseneck streetlamp poles with plinth bases & cobra-head diffusers
    let lamp_positions = [
        (-3.52f32, 7.2f32),
        (3.52f32, -4.5f32),
        (-3.52f32, -18.0f32),
        (3.52f32, -31.0f32),
    ];
    for &(lx, lz) in &lamp_positions {
        let inward = -lx.signum();
        // Cast-iron decorative base plinth
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.14, 0.19, 0.95, 12),
            material_index: mat_rust,
            transform: Mat4::from_translation(Vec3::new(lx, 0.56, lz)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Tapered pole shaft
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.058, 0.11, 5.1, 14),
            material_index: mat_rust,
            transform: Mat4::from_translation(Vec3::new(lx, 3.35, lz)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Diagonal gooseneck brace + horizontal arm reaching over wet alley
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.036, 0.044, 1.35, 10),
            material_index: mat_rust,
            transform: Mat4::from_rotation_translation(
                Quat::from_rotation_z(-inward * 1.18),
                Vec3::new(lx + inward * 0.55, 5.95, lz),
            ),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        add_bevel(
            &mut items,
            Vec3::new(lx + inward * 1.25, 6.18, lz),
            Vec3::new(0.85, 0.075, 0.075),
            0.015,
            0.0,
            mat_rust,
            1.0,
            true,
        );
        // Cobra-head lamp hood + bright sodium glass diffuser
        add_bevel(
            &mut items,
            Vec3::new(lx + inward * 1.72, 6.14, lz),
            Vec3::new(0.62, 0.16, 0.34),
            0.03,
            0.0,
            mat_trim,
            1.0,
            true,
        );
        add_bevel(
            &mut items,
            Vec3::new(lx + inward * 1.72, 6.03, lz),
            Vec3::new(0.46, 0.08, 0.24),
            0.02,
            0.0,
            mat_sodium_bulb,
            1.0,
            false,
        );
    }

    // 5. Realistic chamfered street props: power cabinets, wooden crates, concrete bollards
    for &(bx, bz) in &[(-3.95, 10.2), (3.90, 2.2), (-3.90, -10.5)] {
        add_bevel(
            &mut items,
            Vec3::new(bx, 0.72, bz),
            Vec3::new(0.74, 1.06, 0.62),
            0.035,
            0.0,
            mat_metal,
            0.8,
            true,
        );
    }
    // Weathered wooden shipping crates stacked near left shopfront
    add_bevel(
        &mut items,
        Vec3::new(-4.1, 0.45, 5.2),
        Vec3::new(0.62, 0.50, 0.58),
        0.02,
        0.18,
        mat_wood,
        1.2,
        true,
    );
    add_bevel(
        &mut items,
        Vec3::new(-4.05, 0.90, 5.15),
        Vec3::new(0.48, 0.40, 0.46),
        0.02,
        -0.25,
        mat_wood,
        1.2,
        true,
    );
    for i in 0..8 {
        let bz = 12.0 - i as f32 * 5.2;
        items.push(ProceduralWorldItem {
            mesh: make_cylinder(0.075, 0.09, 0.72, 12),
            material_index: mat_concrete,
            transform: Mat4::from_translation(Vec3::new(-3.24, 0.46, bz)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
    }

    // 6. Overhead utility cables catenary-sagging across the alley
    let cables = [
        (Vec3::new(-5.1, 7.8, 10.0), Vec3::new(5.1, 7.3, 4.0), 0.78),
        (Vec3::new(-5.1, 7.3, 6.5), Vec3::new(5.1, 7.9, -1.0), 0.68),
        (Vec3::new(-5.1, 8.2, -6.0), Vec3::new(5.1, 7.5, -14.0), 0.85),
        (
            Vec3::new(-5.1, 7.6, -16.0),
            Vec3::new(5.1, 8.1, -25.0),
            0.72,
        ),
    ];
    for (a, b, sag) in cables {
        items.push(ProceduralWorldItem {
            mesh: make_cable(a, b, sag, 0.017, 14),
            material_index: mat_trim,
            transform: Mat4::IDENTITY,
            cast_shadow: false,
            rain_fall_speed: 0.0,
        });
    }

    // 7. Delicate animated 3D falling rain streaks
    let rain = rain_intensity.clamp(0.0, 1.0);
    let streak_count = (rain * 90.0) as usize;
    if streak_count > 0 {
        let streak_mesh = make_box(0.0038, 0.42, 0.0038, 1.0);
        for _ in 0..streak_count {
            let rx = (rng.next_f32() - 0.5) * 8.0;
            let ry = rng.next_f32() * 9.0;
            let rz = 9.0 - rng.next_f32() * 32.0;
            let tilt = Quat::from_rotation_z(-0.08);
            items.push(ProceduralWorldItem {
                mesh: streak_mesh.clone(),
                material_index: mat_rain,
                transform: Mat4::from_rotation_translation(tilt, Vec3::new(rx, ry, rz)),
                cast_shadow: false,
                rain_fall_speed: 14.5 + rng.next_f32() * 5.0,
            });
        }
    }

    // Dramatic night lighting designed to showcase shadow-mapped volumetric god rays + SSR puddle reflections
    let default_lights = vec![
        Light3dSpec::Directional {
            direction: [0.35, -0.82, -0.45],
            color: [0.46, 0.58, 0.86],
            intensity: 0.62,
            lux: None,
            temperature_k: None,
            angular_diameter_deg: None,
            cast_shadow: true,
            shadow_priority: None,
        },
        Light3dSpec::Spot {
            pos: [-1.8, 5.92, 7.2],
            target: [-0.3, 0.0, 5.6],
            color: [1.0, 0.58, 0.22],
            color_end: None,
            intensity: 115.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 26.0,
            inner_cone_deg: 24.0,
            outer_cone_deg: 54.0,
            cast_shadow: true,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.04,
        },
        Light3dSpec::Point {
            pos: [1.8, 5.85, -4.5],
            color: [1.0, 0.54, 0.20],
            color_end: None,
            intensity: 68.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 22.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.05,
        },
        Light3dSpec::Point {
            pos: [-1.8, 5.85, -18.0],
            color: [1.0, 0.52, 0.18],
            color_end: None,
            intensity: 62.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 22.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.03,
        },
        // Cyan shop sign spill
        Light3dSpec::Point {
            pos: [-3.9, 4.05, 7.4],
            color: [0.20, 0.88, 1.0],
            color_end: None,
            intensity: 30.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 14.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.06,
        },
        // Crimson sign spill
        Light3dSpec::Point {
            pos: [3.9, 4.15, -6.2],
            color: [1.0, 0.18, 0.14],
            color_end: None,
            intensity: 34.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 15.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.02,
        },
    ];

    ProceduralWorld {
        materials,
        items,
        default_lights,
    }
}
