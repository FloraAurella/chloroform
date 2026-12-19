use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SandboxBackend {
    /// Auto-select Blender EEVEE (Metal/GPU PBR) if installed, otherwise fall back to built-in Software3d.
    #[default]
    Auto,
    /// Require local Blender headless EEVEE rendering.
    Blender,
    /// Force built-in zero-dependency pure-Rust 3D perspective renderer.
    Software3d,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scene3dPreset {
    /// 6th-floor bedroom window curtains parting -> tilting down onto rainy red-lit Chinese residential courtyard.
    #[default]
    RainyCourtyard,
    /// Flickering fluorescent 3D apartment unit entrance corridor with approaching dark silhouette.
    DarkCorridor,
    /// Dim late-night bedroom window looking out into rain-slicked stormy city skyline.
    BedroomWindow,
    /// Late-night empty underground subway platform with flickering overhead lights & rails.
    SubwayPlatform,
}

impl Scene3dPreset {
    pub const ALL: &'static [Scene3dPreset] = &[
        Scene3dPreset::RainyCourtyard,
        Scene3dPreset::DarkCorridor,
        Scene3dPreset::BedroomWindow,
        Scene3dPreset::SubwayPlatform,
    ];
}

/// Declarative 3D modeling & rendering specification for `vstruc sandbox` and `AnalogScene::Scene3d`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Scene3dSpec {
    /// Built-in PBR 3D scene preset (`rainy_courtyard`, `dark_corridor`, `bedroom_window`, `subway_platform`).
    #[serde(default)]
    pub preset: Option<Scene3dPreset>,
    /// Optional path to an agent-authored sandboxed Python 3D modeling script (uses `vstruc_3d` API).
    #[serde(default)]
    pub script: Option<PathBuf>,
    #[serde(default)]
    pub backend: SandboxBackend,
    #[serde(default = "default_w")]
    pub width: u32,
    #[serde(default = "default_h")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_duration")]
    pub duration_sec: f32,
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// EEVEE TAA render samples per frame (default 16; 6 for fast draft).
    #[serde(default = "default_samples")]
    pub samples: u32,
    /// Volumetric fog density [0.0..0.2] (default 0.025).
    #[serde(default = "default_fog")]
    pub fog_density: f32,
    /// 3D rain streak intensity [0.0..1.0] (default 0.75).
    #[serde(default = "default_rain")]
    pub rain_intensity: f32,
    /// Starting RGB color [0..1] for primary streetlight/lamp (default warm sodium orange).
    #[serde(default = "default_lamp_start")]
    pub lamp_color_start: [f32; 3],
    /// Ending RGB color [0..1] for primary streetlight/lamp (default oppressive blood red).
    #[serde(default = "default_lamp_end")]
    pub lamp_color_end: [f32; 3],
    /// Whether foreground curtains animate open (for `rainy_courtyard` / `bedroom_window`).
    #[serde(default = "default_true")]
    pub curtain_open: bool,
    /// Whether the 3D figure walks closer or tilts its head upward mid-clip.
    #[serde(default = "default_true")]
    pub figure_animate: bool,
    /// Handheld camera micro-shake intensity [0.0..1.0].
    #[serde(default = "default_shake")]
    pub camera_shake: f32,
    /// Optional external `.glb` / `.gltf` 3D model path imported into the scene center.
    #[serde(default)]
    pub glb_model: Option<PathBuf>,
    /// Hard process timeout in seconds for sandbox safety (default 180s).
    #[serde(default = "default_timeout")]
    pub timeout_sec: u64,
}

fn default_w() -> u32 {
    1280
}
fn default_h() -> u32 {
    720
}
fn default_fps() -> u32 {
    30
}
fn default_duration() -> f32 {
    5.0
}
fn default_seed() -> u64 {
    20260217
}
fn default_samples() -> u32 {
    16
}
fn default_fog() -> f32 {
    0.025
}
fn default_rain() -> f32 {
    0.75
}
fn default_lamp_start() -> [f32; 3] {
    [1.0, 0.45, 0.14]
}
fn default_lamp_end() -> [f32; 3] {
    [1.0, 0.05, 0.04]
}
fn default_true() -> bool {
    true
}
fn default_shake() -> f32 {
    0.35
}
fn default_timeout() -> u64 {
    180
}

impl Default for Scene3dSpec {
    fn default() -> Self {
        Self {
            preset: Some(Scene3dPreset::RainyCourtyard),
            script: None,
            backend: SandboxBackend::Auto,
            width: default_w(),
            height: default_h(),
            fps: default_fps(),
            duration_sec: default_duration(),
            seed: default_seed(),
            samples: default_samples(),
            fog_density: default_fog(),
            rain_intensity: default_rain(),
            lamp_color_start: default_lamp_start(),
            lamp_color_end: default_lamp_end(),
            curtain_open: true,
            figure_animate: true,
            camera_shake: default_shake(),
            glb_model: None,
            timeout_sec: default_timeout(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlenderInfo {
    pub path: PathBuf,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxStatus {
    pub blender_available: bool,
    pub blender: Option<BlenderInfo>,
    pub active_default_backend: String,
    pub fallback_backend: String,
    pub presets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxRenderReport {
    pub output_path: PathBuf,
    pub backend_used: String,
    pub cached: bool,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames: u32,
    pub elapsed_ms: u128,
}
