//! High-Detail Physically-Lit Studio Cyclorama Showcase (`studio_showcase`, Milestone 2 Edition)
//! Semi-reflective micro-cement studio floor (showcases SSR + GTAO), beveled concrete plinth with
//! inlaid brushed brass ring, and high-tessellation lookdev reference sculptures.

use crate::material::{generate_procedural_pbr, CpuMaterial};
use crate::mesh::{make_beveled_box, make_cylinder, make_plane, make_sphere, make_torus_ring};
use crate::worlds::{ProceduralWorld, ProceduralWorldItem};
use glam::{Mat4, Quat, Vec3};
use vstruc_core::{Light3dSpec, ProceduralMaterialKind};

pub fn build_studio_showcase(has_user_objects: bool, _seed: u64) -> ProceduralWorld {
    // Semi-glossy polished micro-cement floor (low roughness reveals subtle SSR reflections!)
    let mut floor_mat = generate_procedural_pbr(ProceduralMaterialKind::StudioPlaster, 1024);
    floor_mat.base_color = [0.36, 0.37, 0.40, 1.0];
    floor_mat.roughness = 0.24;

    let plinth_mat = generate_procedural_pbr(ProceduralMaterialKind::WeatheredConcrete, 1024);
    let metal_mat = generate_procedural_pbr(ProceduralMaterialKind::BrushedMetal, 512);
    let copper_mat = CpuMaterial {
        name: "studio_copper".into(),
        base_color: [0.94, 0.54, 0.34, 1.0],
        roughness: 0.16,
        metallic: 0.96,
        ..Default::default()
    };
    let ceramic_mat = CpuMaterial {
        name: "studio_ceramic".into(),
        base_color: [0.89, 0.86, 0.81, 1.0],
        roughness: 0.14,
        metallic: 0.0,
        ior: 1.56,
        ..Default::default()
    };
    let dark_slate = CpuMaterial {
        name: "studio_slate".into(),
        base_color: [0.08, 0.09, 0.11, 1.0],
        roughness: 0.42,
        metallic: 0.1,
        ..Default::default()
    };
    let brass_inlay = CpuMaterial {
        name: "studio_brass".into(),
        base_color: [0.95, 0.78, 0.40, 1.0],
        roughness: 0.18,
        metallic: 0.98,
        ..Default::default()
    };

    let materials = vec![
        floor_mat,   // 0
        plinth_mat,  // 1
        metal_mat,   // 2
        copper_mat,  // 3
        ceramic_mat, // 4
        dark_slate,  // 5
        brass_inlay, // 6
    ];

    let mut items = Vec::new();

    // Seamless semi-glossy studio floor
    items.push(ProceduralWorldItem {
        mesh: make_plane(40.0, 40.0, 8.0, 8.0),
        material_index: 0,
        transform: Mat4::IDENTITY,
        cast_shadow: false,
        rain_fall_speed: 0.0,
    });

    // Matte architectural backdrop wall
    items.push(ProceduralWorldItem {
        mesh: make_beveled_box(26.0, 12.0, 0.4, 0.04, 0.25),
        material_index: 5,
        transform: Mat4::from_translation(Vec3::new(0.0, 6.0, -7.5)),
        cast_shadow: false,
        rain_fall_speed: 0.0,
    });

    // Stepped architectural concrete plinth + inlaid machined brass collar ring
    items.push(ProceduralWorldItem {
        mesh: make_cylinder(2.22, 2.38, 0.26, 64),
        material_index: 1,
        transform: Mat4::from_translation(Vec3::new(0.0, 0.13, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });
    items.push(ProceduralWorldItem {
        mesh: make_torus_ring(2.21, 0.022, 64, 14),
        material_index: 6,
        transform: Mat4::from_translation(Vec3::new(0.0, 0.26, 0.0)),
        cast_shadow: true,
        rain_fall_speed: 0.0,
    });

    if !has_user_objects {
        // High-tessellation brushed aluminum hero sphere
        items.push(ProceduralWorldItem {
            mesh: make_sphere(0.68, 48, 64),
            material_index: 2,
            transform: Mat4::from_translation(Vec3::new(0.0, 0.94, 0.0)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Polished copper companion sphere (high reflectivity catches SSR & IBL)
        items.push(ProceduralWorldItem {
            mesh: make_sphere(0.42, 40, 56),
            material_index: 3,
            transform: Mat4::from_translation(Vec3::new(-1.14, 0.68, 0.52)),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Beveled glazed ceramic architectural monolith (chamfers catch crisp specular highlights!)
        items.push(ProceduralWorldItem {
            mesh: make_beveled_box(0.66, 1.38, 0.66, 0.045, 0.8),
            material_index: 4,
            transform: Mat4::from_rotation_translation(
                Quat::from_rotation_y(0.48),
                Vec3::new(1.10, 0.95, -0.36),
            ),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
        // Foreground brushed brass torus accent resting on plinth (great DoF foreground reference!)
        items.push(ProceduralWorldItem {
            mesh: make_torus_ring(0.24, 0.055, 48, 20),
            material_index: 6,
            transform: Mat4::from_rotation_translation(
                Quat::from_rotation_x(0.22),
                Vec3::new(0.45, 0.34, 1.32),
            ),
            cast_shadow: true,
            rain_fall_speed: 0.0,
        });
    }

    let default_lights = vec![
        Light3dSpec::Directional {
            direction: [-0.55, -0.78, -0.42],
            color: [1.0, 0.94, 0.86],
            intensity: 3.4,
            lux: None,
            temperature_k: None,
            angular_diameter_deg: None,
            cast_shadow: true,
            shadow_priority: None,
        },
        Light3dSpec::Spot {
            pos: [4.2, 4.8, 3.8],
            target: [0.0, 0.9, 0.0],
            color: [1.0, 0.90, 0.76],
            color_end: None,
            intensity: 75.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 20.0,
            inner_cone_deg: 24.0,
            outer_cone_deg: 46.0,
            cast_shadow: true,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.0,
        },
        Light3dSpec::Point {
            pos: [-4.0, 2.8, 2.5],
            color: [0.58, 0.76, 1.0],
            color_end: None,
            intensity: 28.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 16.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.0,
        },
        Light3dSpec::Point {
            pos: [0.0, 3.6, -4.2],
            color: [0.85, 0.92, 1.0],
            color_end: None,
            intensity: 36.0,
            lumens: None,
            candela: None,
            temperature_k: None,
            radius: None,
            range: 16.0,
            cast_shadow: false,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.0,
        },
    ];

    ProceduralWorld {
        materials,
        items,
        default_lights,
    }
}
