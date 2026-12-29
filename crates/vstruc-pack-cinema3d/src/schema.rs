//! Declarative 3D Cinema YAML schema (`kind: cinema3d`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use vstruc_core::{
    AudioBed, AudioEvent, AudioMasterConfig, Camera3dSpec, EffectConfig, Environment3dSpec,
    Light3dSpec, Object3dSpec, Pathtrace3dSpec, Post3dSpec, Quality3dPreset, Render3dBackendKind,
    SceneVfx3dSpec, TimecodeMode, TimelineAudioTrack, Transition,
};

/// M5: Reusable named 3D world definition shared across multiple shots (zero duplicate GPU uploads).
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct Cinema3dWorld {
    /// Optional Three.js scene builder script (`.scene.mjs` / `.scene.ts`) auto-compiled to cached `.glb` + manifest.
    #[serde(default)]
    pub builder: Option<PathBuf>,
    /// Optional built-in Rust procedural world preset (`harbor_island`, `rainy_alley_2008`, `studio_showcase`).
    #[serde(default)]
    pub world_preset: Option<String>,
    #[serde(default)]
    pub environment: Option<Environment3dSpec>,
    #[serde(default)]
    pub lights: Vec<Light3dSpec>,
    #[serde(default)]
    pub objects: Vec<Object3dSpec>,
    #[serde(default)]
    pub post: Option<Post3dSpec>,
    #[serde(default)]
    pub vfx: Vec<SceneVfx3dSpec>,
    /// Optional override for camera-following directional shadow frustum radius (meters).
    #[serde(default)]
    pub dynamic_shadow_radius: Option<f32>,
}

/// M5: Timed narrative/subtitle/audio beat inside a continuous long-take 3D shot.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Cinema3dBeat {
    /// Start offset in seconds from the beginning of the shot.
    pub at_sec: f32,
    /// Display duration in seconds for subtitle/title overlay (default 3.8s).
    #[serde(default = "default_beat_duration")]
    pub duration: f32,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub title_overlay: Option<String>,
    #[serde(default)]
    pub narration: Option<String>,
    #[serde(default)]
    pub narration_voice: Option<String>,
    #[serde(default)]
    pub narration_rate: Option<String>,
    #[serde(default)]
    pub audio_events: Vec<AudioEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Cinema3dScript {
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default)]
    pub backend: Render3dBackendKind,
    #[serde(default)]
    pub quality: Quality3dPreset,
    /// Optional script-wide M4 path tracing configuration.
    #[serde(default)]
    pub pathtrace: Pathtrace3dSpec,
    /// M5: When true, passes continuous cumulative world time across cuts (snow/water/smoke never reset).
    #[serde(default)]
    pub continuous_time: bool,
    /// M5: Named reusable 3D worlds referenced by `shot.world`.
    #[serde(default)]
    pub worlds: BTreeMap<String, Cinema3dWorld>,
    /// M9: Optional path to offline 3D asset catalog (`assets/catalog.yaml`).
    #[serde(default)]
    pub asset_catalog: Option<PathBuf>,
    /// M5: Optional script-wide 3D venue VFX applied to all shots unless replaced.
    #[serde(default)]
    pub vfx: Vec<SceneVfx3dSpec>,
    /// Optional cinematic letterbox bars (e.g. `true` adds 2.39:1 top/bottom black mattes).
    #[serde(default)]
    pub letterbox: bool,
    /// Optional global post-process film/CRT/VHS/peephole effects applied over 3D + 2D layers.
    #[serde(default)]
    pub global_fx: Vec<EffectConfig>,
    /// Optional continuous ambient audio beds (e.g. `rain_night`, `distant_traffic`, `room_hum`).
    #[serde(default)]
    pub audio_beds: Vec<AudioBed>,
    /// Optional timeline-spanning procedural BGM / music / soundscape tracks.
    #[serde(default)]
    pub audio_tracks: Vec<TimelineAudioTrack>,
    #[serde(default)]
    pub audio_master: AudioMasterConfig,
    /// Ordered 3D cinema shots.
    pub shots: Vec<Cinema3dShot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Cinema3dShot {
    pub id: String,
    /// Shot duration in seconds (default 4.0; automatically expands if narration/beats are longer when `auto_audio` is true).
    #[serde(default = "default_duration")]
    pub duration: f32,
    /// M5: Optional reference to a named world in top-level `worlds:`.
    #[serde(default)]
    pub world: Option<String>,
    /// Optional built-in world preset (`rainy_alley_2008`, `studio_showcase`, `harbor_island`).
    #[serde(default)]
    pub world_preset: Option<String>,
    /// Optional shot-level backend override (`raster_pbr` | `pathtrace`).
    #[serde(default)]
    pub backend: Option<Render3dBackendKind>,
    /// Optional shot-level quality override (`preview` | `standard` | `cinema`).
    #[serde(default)]
    pub quality: Option<Quality3dPreset>,
    /// Shot environment (inherits from `world.environment` when omitted).
    #[serde(default)]
    pub environment: Option<Environment3dSpec>,
    #[serde(default)]
    pub camera: Camera3dSpec,
    /// Explicit shot lights (overrides `world.lights` when non-empty).
    #[serde(default)]
    pub lights: Vec<Light3dSpec>,
    /// M5: Additional shot lights appended onto `world.lights`.
    #[serde(default)]
    pub add_lights: Vec<Light3dSpec>,
    /// Shot-local objects (or standalone objects when `world` is omitted).
    #[serde(default)]
    pub objects: Vec<Object3dSpec>,
    /// M5: Additional shot-local objects appended onto shared world geometry.
    #[serde(default)]
    pub add_objects: Vec<Object3dSpec>,
    /// Shot post-processing (inherits from `world.post` when omitted).
    #[serde(default)]
    pub post: Option<Post3dSpec>,
    /// M6: Optional end-of-shot post-processing / mood filter spec for smooth dynamic look transitions.
    #[serde(default)]
    pub post_end: Option<Post3dSpec>,
    /// Optional per-shot M4 path tracing configuration override.
    #[serde(default)]
    pub pathtrace: Option<Pathtrace3dSpec>,
    /// M5: Per-shot 3D venue VFX emitters (appended onto script/world VFX unless `replace_vfx: true`).
    #[serde(default)]
    pub vfx: Vec<SceneVfx3dSpec>,
    /// M5: If true, shot `vfx` replaces script/world `vfx` instead of appending.
    #[serde(default)]
    pub replace_vfx: bool,
    /// M5: Optional override for camera-following directional shadow frustum radius (meters).
    #[serde(default)]
    pub dynamic_shadow_radius: Option<f32>,
    /// M5: Timed narrative/subtitle/TTS beats inside a long-take shot.
    #[serde(default)]
    pub beats: Vec<Cinema3dBeat>,
    /// Optional lower-third cinema subtitle text overlaid cleanly over the 3D shot.
    #[serde(default)]
    pub subtitle: Option<String>,
    /// Optional title card overlay (centered editorial title on shot).
    #[serde(default)]
    pub title_overlay: Option<String>,
    /// Optional surveillance / camcorder timecode HUD stamp (e.g. `CAM-01`).
    #[serde(default)]
    pub hud_camera_label: Option<String>,
    #[serde(default)]
    pub hud_date_label: Option<String>,
    #[serde(default)]
    pub hud_start_seconds: Option<i64>,
    #[serde(default)]
    pub hud_mode: TimecodeMode,
    /// Optional TTS narration spoken over this shot.
    #[serde(default)]
    pub narration: Option<String>,
    #[serde(default)]
    pub narration_voice: Option<String>,
    #[serde(default)]
    pub narration_rate: Option<String>,
    #[serde(default)]
    pub auto_audio: bool,
    /// Optional clip-level post-process FX (VHS, NightVision, Film16mm, PeepholeLens).
    #[serde(default)]
    pub clip_fx: Vec<EffectConfig>,
    #[serde(default)]
    pub audio_events: Vec<AudioEvent>,
    #[serde(default)]
    pub transition_in: Option<Transition>,
    #[serde(default)]
    pub mute_beds: bool,
}

fn default_kind() -> String {
    "cinema3d".into()
}
fn default_title() -> String {
    "Untitled 3D Cinema".into()
}
fn default_width() -> u32 {
    1280
}
fn default_height() -> u32 {
    720
}
fn default_fps() -> u32 {
    30
}
fn default_seed() -> u64 {
    20080512
}
fn default_duration() -> f32 {
    4.0
}
fn default_beat_duration() -> f32 {
    3.8
}
