use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vstruc_core::{
    AudioBed, AudioEvent, BgmTrackConfig, ImageFit, NormRect, Rgba, TimecodeMode,
    TimelineAudioTrack,
};
use vstruc_sandbox::{SandboxBackend, Scene3dPreset};

/// Per-video optional overrides for persistent retro TV station overlays.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct TvOverlayOverride {
    /// Override persistent top-left TV station text (e.g. "回县电视台").
    #[serde(default)]
    pub station_name: Option<String>,
    /// Optional top-left TV station logo SVG or PNG.
    #[serde(default)]
    pub station_logo: Option<PathBuf>,
    /// Override top-right disclaimer / channel tag (e.g. "本片含惊悚恐怖虚构内容请谨慎观看！").
    #[serde(default)]
    pub disclaimer: Option<String>,
    /// Override persistent bottom scrolling cable TV hotline/news ticker.
    #[serde(default)]
    pub ticker: Option<String>,
    /// Set true to disable all channel-default persistent TV overlays.
    #[serde(default)]
    pub hide_overlays: bool,
}

/// High-level declarative script for multi-channel Analog Horror & Retro TV videos.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AnalogTapeScript {
    #[serde(default = "default_pack_name")]
    pub pack: String,
    /// Built-in channel (`vhs_archive`, `county_tv`, `local_news`, `cable_epg`, `noir_sketch`,
    /// `eas_alert`, `scp_dossier`, `retro_os`) OR any custom template ID created via `vstruc template create`.
    #[serde(default = "default_channel_id")]
    pub channel: String,
    pub meta: TapeMeta,
    #[serde(default)]
    pub video: TapeVideoConfig,
    /// Optional explicit override for post-process FX (defaults to channel template's retro_fx).
    #[serde(default)]
    pub style: Option<AnalogStylePreset>,
    /// Optional per-video TV station bug, disclaimer, and scrolling ticker overrides.
    #[serde(default)]
    pub tv_overlay: Option<TvOverlayOverride>,
    #[serde(default)]
    pub voice: VoiceConfig,
    /// Optional custom background audio beds; if omitted, uses channel template defaults.
    #[serde(default)]
    pub beds: Option<Vec<AudioBed>>,
    /// Optional top-level instrumental BGM shorthand (`bgm: { track: "county_tv_evening", gain: 0.22 }`).
    #[serde(default)]
    pub bgm: Option<BgmTrackConfig>,
    /// Optional timeline-spanning programmatic BGM / music / soundscape tracks
    /// (auto-ducked under narration and muted on `dead_air`).
    #[serde(default)]
    pub soundtracks: Vec<TimelineAudioTrack>,
    pub scenes: Vec<AnalogScene>,
}

fn default_pack_name() -> String {
    "analog-horror".to_string()
}
fn default_channel_id() -> String {
    "vhs_archive".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TapeMeta {
    pub title: String,
    pub organization: String,
    #[serde(default = "default_year")]
    pub year: String,
    #[serde(default = "default_tape_id")]
    pub tape_id: String,
    #[serde(default = "default_date_label")]
    pub date_label: String,
    #[serde(default = "default_seed")]
    pub seed: u64,
}

fn default_year() -> String {
    "1998".into()
}
fn default_tape_id() -> String {
    "TAPE #04-B".into()
}
fn default_date_label() -> String {
    "1998/07/14".into()
}
fn default_seed() -> u64 {
    19980714
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TapeVideoConfig {
    /// Optional explicit width; defaults to the resolved channel template's width.
    #[serde(default)]
    pub width: Option<u32>,
    /// Optional explicit height; defaults to the resolved channel template's height.
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub fonts_dir: Option<PathBuf>,
}

impl Default for TapeVideoConfig {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            fps: default_fps(),
            fonts_dir: None,
        }
    }
}

fn default_fps() -> u32 {
    30
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnalogStylePreset {
    #[default]
    Vhs1996,
    /// 1990s Chinese local cable TV: warm oversaturated tube colors + strong chroma bleed + CRT scanlines.
    WarmCableTv,
    /// Late-1990s VCD / cable teletext look: subtle warm contrast + light scanlines + low tracking jitter.
    AgedVcd,
    NoirFilm,
    EasBroadcast,
    CctvNight,
    DossierTerminal,
    RetroMonitor,
    /// Sony Handycam Hi8/MiniDV green-cyan NightShot + flashlight overexposure cone + handheld sway + VHS head-switch bar.
    CamcorderNightshot,
    /// Mandela Catalogue / uncanny archive extreme high-contrast monochrome + deep void + subtle VHS tracking.
    UncannyMonochrome,
    /// Local 58 / Gemini midnight off-air VHF broadcast: RF ghosting, H-Sync tear, VHF snow & CRT curvature.
    MidnightBroadcast,
    /// 1980s 16mm educational/clinical film reel: gate weave, drifting vertical emulsion scratches, dust & aged cellulose.
    Film16mmClinical,
    /// Chinese 2000s corridor door-peephole / cheap wide-angle security cam: fisheye lens, stark IR center & 8fps stutter.
    PeepholeIr,
    Clean,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct VoiceConfig {
    /// TTS provider: "auto" | "edge-tts" | "macos-say" | "silent"
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub voice: Option<String>,
    /// Optional speed adjustment like "-12%"
    #[serde(default)]
    pub rate: Option<String>,
    #[serde(default = "default_true")]
    pub broadcast_filter: bool,
}

fn default_provider() -> String {
    "auto".into()
}
fn default_true() -> bool {
    true
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            voice: None,
            rate: Some("-8%".into()),
            broadcast_filter: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SlideTheme {
    #[default]
    EasBlue,
    CrtDark,
    PaperManual,
    /// Deep charcoal matte black with clean editorial typography (for noir_sketch).
    NoirMinimal,
    /// High-contrast emergency black & crimson alert framing.
    EasRed,
    /// Classified dark-slate dossier with crimson classification bar.
    DossierDark,
    /// Retro Win95/98 beveled gray dialog window over dark teal desktop.
    RetroWin95,
    /// 1990s Chinese County TV festive vermilion-red & golden yellow commercial aesthetic.
    CountyRedGold,
    /// 1990s Local Evening News navy-blue + crimson badge + gold accent studio aesthetic.
    NewsStudio,
    /// 1990s Cable TV / EPG royal-blue & bright yellow teletext aesthetic.
    CableBlue,
    /// Sony Handycam dark phosphor night-green OSD theme.
    NightshotGreen,
    /// Pure pitch-black Mandela Catalogue void with stark white & crimson typography.
    UncannyVoid,
    /// Midnight off-air broadcast deep blue-black signal screen with pale CRT cyan-white ink.
    SignalBlueBlack,
    /// 1980s yellowed 16mm clinical/educational film stock with warm dark sepia-ink typography.
    ClinicalReel,
    /// Stark cold-gray corridor infrared peephole dark slate aesthetic.
    PeepholeDark,
    /// Uses the resolved custom template's exact `palette` colors!
    TemplateCustom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BarsTone {
    #[default]
    Calibration,
    Eas,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IllustrationPlacement {
    #[default]
    Right,
    Left,
    Background,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ForegroundPlacement {
    #[default]
    Left,
    Right,
    Center,
}

/// External image (PNG/JPG/WebP) or vector SVG illustration attached to a rule slide.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SlideIllustration {
    pub path: PathBuf,
    #[serde(default)]
    pub placement: IllustrationPlacement,
    #[serde(default = "default_contain")]
    pub fit: ImageFit,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub grayscale: bool,
    #[serde(default = "default_one")]
    pub contrast: f32,
    #[serde(default = "default_one")]
    pub zoom_start: f32,
    #[serde(default = "default_slide_zoom_end")]
    pub zoom_end: f32,
}

fn default_contain() -> ImageFit {
    ImageFit::Contain
}
fn default_one() -> f32 {
    1.0
}
fn default_slide_zoom_end() -> f32 {
    1.04
}

fn default_full_rect() -> NormRect {
    NormRect::FULL
}

/// External video placement (MP4/MOV/WebM/MKV/GIF) arranged anywhere on the canvas
/// (full-bleed background, Picture-in-Picture news window, CCTV multi-cam grid, split-screen, etc.).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct VideoPlacement {
    pub path: PathBuf,
    /// Normalized bounding box `[x, y, w, h]` in `0.0..=1.0` (defaults to full canvas).
    #[serde(default = "default_full_rect")]
    pub rect: NormRect,
    #[serde(default)]
    pub fit: ImageFit,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub opacity_end: Option<f32>,
    #[serde(default)]
    pub grayscale: bool,
    #[serde(default = "default_one")]
    pub contrast: f32,
    #[serde(default = "default_one")]
    pub zoom_start: f32,
    #[serde(default = "default_one")]
    pub zoom_end: f32,
    /// Start offset in seconds inside the source video (default 0.0).
    #[serde(default)]
    pub trim_start_sec: f32,
    /// Playback speed multiplier (e.g. 1.0 normal, 0.5 slow-mo, 1.5 fast).
    #[serde(default = "default_one")]
    pub speed: f32,
    /// Seamlessly loop source video if shorter than clip duration (default true).
    #[serde(default = "default_true")]
    pub loop_video: bool,
    /// Optional crisp border color around this video window.
    #[serde(default)]
    pub border_color: Option<Rgba>,
    #[serde(default)]
    pub border_width: f32,
    /// Optional corner badge text rendered inside the top-left of this video box (e.g. "现场连线", "CAM-02").
    #[serde(default)]
    pub label: Option<String>,
    /// Normalized clip visibility window [visible_start..visible_end].
    #[serde(default)]
    pub visible_start: f32,
    #[serde(default = "default_one")]
    pub visible_end: f32,
    /// Optional gain to mix the external video's embedded audio track (e.g. 0.65). Silently skipped if video has no audio.
    #[serde(default)]
    pub audio_gain: Option<f32>,
    /// Apply 1990s broadcast bandpass filter to extracted video audio (default true).
    #[serde(default = "default_true")]
    pub audio_broadcast_filter: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RuleCorrupt {
    /// Normalized clip progress [0.0..1.0] when the hijack strikes.
    #[serde(default = "default_corrupt_at")]
    pub at: f32,
    pub replacement_text: String,
    /// Optional distorted/uncanny image or SVG that replaces `illustration` when corruption strikes.
    #[serde(default)]
    pub replacement_image: Option<PathBuf>,
    #[serde(default = "default_true")]
    pub strike_original: bool,
    #[serde(default = "default_true")]
    pub glitch_fx: bool,
    #[serde(default = "default_stutter")]
    pub stutter_audio: u8,
}

fn default_corrupt_at() -> f32 {
    0.58
}
fn default_stutter() -> u8 {
    3
}

/// One program row inside a 1990s Cable TV / EPG schedule screen.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ScheduleRow {
    pub time: String,
    pub title: String,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub highlight: bool,
}

/// Semantic scene primitives spanning VHS Archive, County TV, Local News, Cable EPG, Noir Sketch, EAS, SCP, and Retro OS.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AnalogScene {
    ColorBars {
        id: String,
        #[serde(default)]
        station_id: Option<String>,
        #[serde(default = "default_bars_sec")]
        duration_sec: f32,
        #[serde(default)]
        tone: BarsTone,
        /// Optional custom procedural SFX/tone/music/file audio cues anchored to this scene.
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    TitleCard {
        id: String,
        heading: String,
        #[serde(default)]
        subheading: Option<String>,
        #[serde(default)]
        warning_footer: Option<String>,
        /// Optional institutional emblem/crest (PNG or SVG) displayed above the heading.
        #[serde(default)]
        logo: Option<PathBuf>,
        /// Optional background photo or SVG texture.
        #[serde(default)]
        background_image: Option<PathBuf>,
        /// Optional external video windows arranged anywhere in this scene.
        #[serde(default)]
        video_overlays: Vec<VideoPlacement>,
        #[serde(default)]
        theme: Option<SlideTheme>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    /// Classic 1990s Chinese Local TV Commercial / Kids Show / Evening News Broadcast frame.
    TvBroadcast {
        id: String,
        /// Full-bleed background photo or folk/studio SVG.
        #[serde(default)]
        background_image: Option<PathBuf>,
        /// Optional mutated background swapped in at `corrupt_at`.
        #[serde(default)]
        corrupt_background_image: Option<PathBuf>,
        /// Optional live full-bleed background video (.mp4/.mov/.webm) playing behind lower-thirds & mascot.
        #[serde(default)]
        background_video: Option<PathBuf>,
        /// Optional mutated background video swapped in at `corrupt_at`.
        #[serde(default)]
        corrupt_background_video: Option<PathBuf>,
        #[serde(default)]
        trim_start_sec: f32,
        #[serde(default = "default_one")]
        speed: f32,
        /// Optional gain to mix `background_video`'s original audio track.
        #[serde(default)]
        video_audio_gain: Option<f32>,
        /// Optional Picture-in-Picture / live-feed external videos arranged anywhere in the broadcast frame.
        #[serde(default)]
        video_overlays: Vec<VideoPlacement>,
        /// Optional foreground mascot, host, or product cutout (transparent PNG or SVG).
        #[serde(default)]
        foreground_image: Option<PathBuf>,
        /// Optional distorted uncanny mascot/host swapped in at `corrupt_at`.
        #[serde(default)]
        corrupt_foreground_image: Option<PathBuf>,
        #[serde(default)]
        foreground_placement: ForegroundPlacement,
        /// Lower-third red/gold badge (e.g. "回县好滋味" / "回县新闻" / "迎春布艺").
        #[serde(default)]
        badge: Option<String>,
        /// Main lower-third broadcast headline.
        #[serde(default)]
        headline: Option<String>,
        /// Secondary lower-third line (e.g. address, phone hotline, or subtitle).
        #[serde(default)]
        subline: Option<String>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        /// Optional eerie crimson text replacing `headline` at `corrupt_at`.
        #[serde(default)]
        corrupt_headline: Option<String>,
        #[serde(default)]
        theme: Option<SlideTheme>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        sub_bass_hit: bool,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    /// 1990s Cable TV / 点播台 Program Guide & Viewer Request List.
    CableSchedule {
        id: String,
        channel_header: String,
        #[serde(default)]
        clock_label: Option<String>,
        rows: Vec<ScheduleRow>,
        /// Optional 0-based row index that mutates into a chilling red anomaly mid-clip.
        #[serde(default)]
        corrupt_row_index: Option<usize>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        #[serde(default)]
        corrupt_row_text: Option<String>,
        #[serde(default)]
        hotline_footer: Option<String>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    RuleSlide {
        id: String,
        rule_number: String,
        #[serde(default)]
        heading: Option<String>,
        body: String,
        #[serde(default)]
        footer_note: Option<String>,
        #[serde(default)]
        illustration: Option<SlideIllustration>,
        /// Optional external video insets arranged anywhere on this rule slide.
        #[serde(default)]
        video_overlays: Vec<VideoPlacement>,
        #[serde(default)]
        theme: Option<SlideTheme>,
        #[serde(default = "default_true")]
        typewriter: bool,
        #[serde(default)]
        redact_words: Vec<String>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        corrupt: Option<RuleCorrupt>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default = "default_true")]
        sfx_click: bool,
        #[serde(default)]
        sub_bass_hit: bool,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    SketchCard {
        id: String,
        #[serde(default)]
        series_label: Option<String>,
        #[serde(default)]
        section_label: Option<String>,
        image: PathBuf,
        #[serde(default)]
        corrupt_image: Option<PathBuf>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        caption: String,
        #[serde(default)]
        strike_caption: bool,
        #[serde(default)]
        caption_color: Option<Rgba>,
        #[serde(default = "default_one")]
        zoom_start: f32,
        #[serde(default = "default_sketch_zoom_end")]
        zoom_end: f32,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        sub_bass_hit: bool,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    WaveformCard {
        id: String,
        #[serde(default)]
        series_label: Option<String>,
        #[serde(default)]
        section_label: Option<String>,
        caption: String,
        #[serde(default)]
        strike_caption: bool,
        #[serde(default = "default_sub_fg")]
        wave_color: Rgba,
        #[serde(default = "default_wave_strands")]
        strands: u32,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        sub_bass_hit: bool,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    ChapterCard {
        id: String,
        title: String,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        watermark_text: Option<String>,
        #[serde(default)]
        watermark_image: Option<PathBuf>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    MarqueeCrawl {
        id: String,
        text: String,
        #[serde(default = "default_marquee_speed")]
        speed_px_per_sec: f32,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default = "default_marquee_pitch")]
        pitch_scale: f32,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    EndingCredits {
        id: String,
        headline: String,
        #[serde(default)]
        credits: Option<String>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default = "default_ending_sec")]
        duration_sec: f32,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    OsDialog {
        id: String,
        window_title: String,
        body: String,
        #[serde(default = "default_ok_btn")]
        button_label: String,
        #[serde(default)]
        icon_image: Option<PathBuf>,
        #[serde(default)]
        corrupt_cascade: bool,
        #[serde(default)]
        corrupt_text: Option<String>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    ImageCard {
        id: String,
        image: PathBuf,
        #[serde(default)]
        corrupt_image: Option<PathBuf>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        #[serde(default = "default_contain")]
        fit: ImageFit,
        #[serde(default)]
        grayscale: bool,
        #[serde(default = "default_one")]
        contrast: f32,
        #[serde(default = "default_one")]
        zoom_start: f32,
        #[serde(default = "default_card_zoom_end")]
        zoom_end: f32,
        #[serde(default)]
        heading: Option<String>,
        #[serde(default)]
        caption: Option<String>,
        #[serde(default)]
        theme: Option<SlideTheme>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        sub_bass_hit: bool,
        #[serde(default)]
        video_overlays: Vec<VideoPlacement>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    /// Dedicated external video showcase & multi-video Picture-in-Picture / split-screen scene.
    VideoCard {
        id: String,
        /// Primary external video file (.mp4/.mov/.webm/.mkv/.avi/.gif).
        video: PathBuf,
        /// Optional mutated/corrupted video swapped in at `corrupt_at`.
        #[serde(default)]
        corrupt_video: Option<PathBuf>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        /// Optional custom placement rect for the primary video (if omitted, full-bleed or cleanly framed between heading & caption).
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        fit: ImageFit,
        #[serde(default)]
        grayscale: bool,
        #[serde(default = "default_one")]
        contrast: f32,
        #[serde(default = "default_one")]
        zoom_start: f32,
        #[serde(default = "default_one")]
        zoom_end: f32,
        #[serde(default)]
        trim_start_sec: f32,
        #[serde(default = "default_one")]
        speed: f32,
        #[serde(default = "default_true")]
        loop_video: bool,
        /// Optional gain to mix the primary video's embedded audio track (silently skipped if silent).
        #[serde(default)]
        video_audio_gain: Option<f32>,
        #[serde(default)]
        heading: Option<String>,
        #[serde(default)]
        caption: Option<String>,
        #[serde(default)]
        theme: Option<SlideTheme>,
        /// Optional additional external videos arranged on top (PIP, split-screen, 4-cam wall).
        #[serde(default)]
        video_overlays: Vec<VideoPlacement>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        sub_bass_hit: bool,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    /// Built-in 3D modeling & PBR scene sandbox (Blender EEVEE Metal GPU with automatic Software3d fallback).
    #[serde(alias = "scene_3d")]
    Scene3d {
        id: String,
        /// Built-in 3D PBR preset (`rainy_courtyard`, `dark_corridor`, `bedroom_window`, `subway_platform`).
        #[serde(default)]
        preset: Option<Scene3dPreset>,
        /// Optional custom sandboxed Python 3D modeling script using `vstruc_3d` PBR helpers.
        #[serde(default)]
        script: Option<PathBuf>,
        #[serde(default)]
        backend: SandboxBackend,
        #[serde(default = "default_3d_samples")]
        samples: u32,
        #[serde(default = "default_3d_fog")]
        fog_density: f32,
        #[serde(default = "default_3d_rain")]
        rain_intensity: f32,
        #[serde(default)]
        lamp_color_start: Option<[f32; 3]>,
        #[serde(default)]
        lamp_color_end: Option<[f32; 3]>,
        #[serde(default = "default_true")]
        curtain_open: bool,
        #[serde(default = "default_true")]
        figure_animate: bool,
        #[serde(default = "default_3d_shake")]
        camera_shake: f32,
        /// Optional external `.glb` / `.gltf` 3D model path imported into the 3D scene.
        #[serde(default)]
        glb_model: Option<PathBuf>,
        /// Optional CCTV camera label overlay (e.g. `"CAM-03 // BLDG-3 ENTRANCE"`).
        #[serde(default)]
        camera_label: Option<String>,
        #[serde(default)]
        start_time: Option<String>,
        #[serde(default)]
        timecode_mode: TimecodeMode,
        #[serde(default)]
        grayscale: bool,
        #[serde(default = "default_one")]
        contrast: f32,
        #[serde(default)]
        heading: Option<String>,
        #[serde(default)]
        caption: Option<String>,
        #[serde(default)]
        theme: Option<SlideTheme>,
        #[serde(default)]
        video_overlays: Vec<VideoPlacement>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        sub_bass_hit: bool,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    CctvFeed {
        id: String,
        camera_label: String,
        #[serde(default)]
        date_label: Option<String>,
        #[serde(default = "default_cctv_time")]
        start_time: String,
        #[serde(default)]
        timecode_mode: TimecodeMode,
        #[serde(default)]
        image: Option<PathBuf>,
        #[serde(default)]
        corrupt_image: Option<PathBuf>,
        /// Optional external surveillance video (.mp4/.mov/.webm) playing live under the CCTV HUD!
        #[serde(default)]
        video: Option<PathBuf>,
        /// Optional anomalous surveillance video swapped in at `corrupt_at`.
        #[serde(default)]
        corrupt_video: Option<PathBuf>,
        #[serde(default)]
        trim_start_sec: f32,
        #[serde(default = "default_one")]
        speed: f32,
        /// Optional gain to mix CCTV video's original audio track.
        #[serde(default)]
        video_audio_gain: Option<f32>,
        /// Optional additional CCTV camera feeds arranged in a multi-camera grid.
        #[serde(default)]
        video_overlays: Vec<VideoPlacement>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        #[serde(default)]
        overlay_image: Option<PathBuf>,
        #[serde(default)]
        entity_appear_at: Option<f32>,
        #[serde(default)]
        caption: Option<String>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    Subliminal {
        id: String,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        image: Option<PathBuf>,
        #[serde(default = "default_subliminal_frames")]
        frames: u32,
        #[serde(default = "default_sub_bg")]
        bg_color: Rgba,
        #[serde(default = "default_sub_fg")]
        text_color: Rgba,
        #[serde(default = "default_true")]
        sfx_burst: bool,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    Hijack {
        id: String,
        headline: String,
        #[serde(default)]
        repeated_lines: Option<String>,
        #[serde(default)]
        background_image: Option<PathBuf>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default = "default_hijack_pitch")]
        pitch_scale: f32,
        #[serde(default = "default_stutter")]
        stutter_end: u8,
        #[serde(default = "default_true")]
        invert_flash: bool,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    DeadAir {
        id: String,
        #[serde(default)]
        whisper_text: Option<String>,
        #[serde(default)]
        ghost_image: Option<PathBuf>,
        #[serde(default = "default_reveal_at")]
        reveal_at: f32,
        #[serde(default = "default_dead_air_sec")]
        duration_sec: f32,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    /// First-person 1990s/2000s Hi8/MiniDV camcorder NightShot POV with authentic Handycam OSD corners
    /// (`REC` / `PLAY`, battery bar, `SP` / `NIGHTSHOT`, ticking timestamp) over external video or image.
    CamcorderPov {
        id: String,
        #[serde(default = "default_dv_status")]
        status_label: String,
        #[serde(default = "default_dv_mode")]
        tape_mode: String,
        #[serde(default = "default_dv_battery")]
        battery_pct: u8,
        #[serde(default)]
        date_label: Option<String>,
        #[serde(default = "default_cctv_time")]
        start_time: String,
        #[serde(default)]
        timecode_mode: TimecodeMode,
        #[serde(default)]
        image: Option<PathBuf>,
        #[serde(default)]
        corrupt_image: Option<PathBuf>,
        #[serde(default)]
        video: Option<PathBuf>,
        #[serde(default)]
        corrupt_video: Option<PathBuf>,
        #[serde(default)]
        trim_start_sec: f32,
        #[serde(default = "default_one")]
        speed: f32,
        #[serde(default)]
        video_audio_gain: Option<f32>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        #[serde(default)]
        caption: Option<String>,
        #[serde(default)]
        corrupt_caption: Option<String>,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    /// Mandela Catalogue / uncanny archive high-contrast monochrome portrait on pitch-black void,
    /// with optional matte-black eye censor bar, suffocating slow push-in, and direct-to-viewer prompt.
    UncannyPortrait {
        id: String,
        #[serde(default)]
        case_tag: Option<String>,
        #[serde(default)]
        image: Option<PathBuf>,
        #[serde(default)]
        corrupt_image: Option<PathBuf>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        /// Draws a razor-sharp matte black redaction bar across the portrait's upper-middle eye line.
        #[serde(default)]
        censor_eyes: bool,
        /// Optional normalized eye-bar vertical center [0.2..0.8] relative to canvas (default 0.36).
        #[serde(default = "default_censor_y")]
        censor_y: f32,
        #[serde(default)]
        prompt_text: Option<String>,
        #[serde(default)]
        corrupt_text: Option<String>,
        #[serde(default = "default_one")]
        zoom_start: f32,
        #[serde(default = "default_uncanny_zoom")]
        zoom_end: f32,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
    /// 1980s 16mm psychological/medical screening slide or midnight instructional diagram plate
    /// with plate ID, central specimen/SVG, diagnostic choices, projector advance clack, and mid-clip hijack.
    ClinicalTest {
        id: String,
        plate_code: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        specimen_image: Option<PathBuf>,
        #[serde(default)]
        corrupt_specimen: Option<PathBuf>,
        question: String,
        #[serde(default)]
        corrupt_question: Option<String>,
        #[serde(default)]
        choices: Vec<String>,
        #[serde(default = "default_corrupt_at")]
        corrupt_at: f32,
        #[serde(default)]
        theme: Option<SlideTheme>,
        #[serde(default = "default_true")]
        projector_click: bool,
        #[serde(default)]
        narration: Option<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
        #[serde(default)]
        audio: Vec<AudioEvent>,
    },
}

impl AnalogScene {
    /// Returns any user/agent-authored procedural audio cues attached directly to this scene.
    pub fn extra_audio(&self) -> &[AudioEvent] {
        match self {
            AnalogScene::ColorBars { audio, .. }
            | AnalogScene::TitleCard { audio, .. }
            | AnalogScene::TvBroadcast { audio, .. }
            | AnalogScene::CableSchedule { audio, .. }
            | AnalogScene::RuleSlide { audio, .. }
            | AnalogScene::SketchCard { audio, .. }
            | AnalogScene::WaveformCard { audio, .. }
            | AnalogScene::ChapterCard { audio, .. }
            | AnalogScene::MarqueeCrawl { audio, .. }
            | AnalogScene::EndingCredits { audio, .. }
            | AnalogScene::OsDialog { audio, .. }
            | AnalogScene::ImageCard { audio, .. }
            | AnalogScene::VideoCard { audio, .. }
            | AnalogScene::Scene3d { audio, .. }
            | AnalogScene::CctvFeed { audio, .. }
            | AnalogScene::Subliminal { audio, .. }
            | AnalogScene::Hijack { audio, .. }
            | AnalogScene::DeadAir { audio, .. }
            | AnalogScene::CamcorderPov { audio, .. }
            | AnalogScene::UncannyPortrait { audio, .. }
            | AnalogScene::ClinicalTest { audio, .. } => audio,
        }
    }

    /// Returns any Picture-in-Picture / custom-arranged external video overlays attached to this scene.
    pub fn video_overlays(&self) -> &[VideoPlacement] {
        match self {
            AnalogScene::TitleCard { video_overlays, .. }
            | AnalogScene::TvBroadcast { video_overlays, .. }
            | AnalogScene::RuleSlide { video_overlays, .. }
            | AnalogScene::ImageCard { video_overlays, .. }
            | AnalogScene::VideoCard { video_overlays, .. }
            | AnalogScene::Scene3d { video_overlays, .. }
            | AnalogScene::CctvFeed { video_overlays, .. } => video_overlays,
            _ => &[],
        }
    }
}

fn default_bars_sec() -> f32 {
    2.2
}
fn default_cctv_time() -> String {
    "23:58:12".into()
}
fn default_subliminal_frames() -> u32 {
    4
}
fn default_sub_bg() -> Rgba {
    Rgba::BLACK
}
fn default_sub_fg() -> Rgba {
    Rgba::BLOOD_RED
}
fn default_hijack_pitch() -> f32 {
    0.72
}
fn default_reveal_at() -> f32 {
    0.45
}
fn default_dead_air_sec() -> f32 {
    4.5
}
fn default_card_zoom_end() -> f32 {
    1.07
}
fn default_sketch_zoom_end() -> f32 {
    1.03
}
fn default_wave_strands() -> u32 {
    3
}
fn default_marquee_speed() -> f32 {
    185.0
}
fn default_marquee_pitch() -> f32 {
    0.80
}
fn default_ending_sec() -> f32 {
    4.8
}
fn default_ok_btn() -> String {
    "确定 (OK)".into()
}
fn default_3d_samples() -> u32 {
    16
}
fn default_3d_fog() -> f32 {
    0.024
}
fn default_3d_rain() -> f32 {
    0.75
}
fn default_3d_shake() -> f32 {
    0.32
}
fn default_dv_status() -> String {
    "REC".into()
}
fn default_dv_mode() -> String {
    "SP  NIGHTSHOT".into()
}
fn default_dv_battery() -> u8 {
    18
}
fn default_censor_y() -> f32 {
    0.36
}
fn default_uncanny_zoom() -> f32 {
    1.10
}
