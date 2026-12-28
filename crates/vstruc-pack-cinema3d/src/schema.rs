//! Declarative 3D Cinema YAML schema (`kind: cinema3d`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vstruc_core::{
    AudioBed, AudioEvent, AudioMasterConfig, Camera3dSpec, EffectConfig, Environment3dSpec,
    Light3dSpec, Object3dSpec, Pathtrace3dSpec, Post3dSpec, Quality3dPreset, Render3dBackendKind,
    TimecodeMode, TimelineAudioTrack, Transition,
};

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
    /// Shot duration in seconds (default 4.0; automatically expands if narration is longer when `auto_audio` is true).
    #[serde(default = "default_duration")]
    pub duration: f32,
    /// Optional built-in world preset (`rainy_alley_2008`, `studio_showcase`).
    #[serde(default)]
    pub world_preset: Option<String>,
    /// Optional shot-level backend override (`raster_pbr` | `pathtrace`).
    #[serde(default)]
    pub backend: Option<Render3dBackendKind>,
    /// Optional shot-level quality override (`preview` | `standard` | `cinema`).
    #[serde(default)]
    pub quality: Option<Quality3dPreset>,
    #[serde(default)]
    pub environment: Environment3dSpec,
    #[serde(default)]
    pub camera: Camera3dSpec,
    #[serde(default)]
    pub lights: Vec<Light3dSpec>,
    #[serde(default)]
    pub objects: Vec<Object3dSpec>,
    #[serde(default)]
    pub post: Post3dSpec,
    /// Optional per-shot M4 path tracing configuration override.
    #[serde(default)]
    pub pathtrace: Option<Pathtrace3dSpec>,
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
