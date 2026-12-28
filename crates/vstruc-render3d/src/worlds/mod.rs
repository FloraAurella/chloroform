//! Built-in procedural real-world 3D environment kits (`rainy_alley_2008`, `studio_showcase`).

pub mod harbor_island;
pub mod rainy_alley;
pub mod studio;

use crate::material::CpuMaterial;
use crate::mesh::CpuMesh;
use glam::Mat4;
use vstruc_core::Light3dSpec;

#[derive(Debug, Clone)]
pub struct ProceduralWorldItem {
    pub mesh: CpuMesh,
    pub material_index: usize,
    pub transform: Mat4,
    pub cast_shadow: bool,
    /// Optional vertical scrolling rain-streak animation speed (m/s).
    pub rain_fall_speed: f32,
}

#[derive(Debug, Clone)]
pub struct ProceduralWorld {
    pub materials: Vec<CpuMaterial>,
    pub items: Vec<ProceduralWorldItem>,
    pub default_lights: Vec<Light3dSpec>,
}

pub fn build_world_preset(
    preset_name: &str,
    rain_intensity: f32,
    has_user_objects: bool,
    seed: u64,
) -> Option<ProceduralWorld> {
    match preset_name {
        "harbor_island" | "harbor" => Some(harbor_island::build_harbor_island(seed)),
        "rainy_alley_2008" | "rainy_alley" => {
            Some(rainy_alley::build_rainy_alley(rain_intensity, seed))
        }
        "studio_showcase" | "studio" => Some(studio::build_studio_showcase(has_user_objects, seed)),
        _ => None,
    }
}
