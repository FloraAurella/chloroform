use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Normalized RGBA color [0..255].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    #[serde(default = "default_alpha")]
    pub a: u8,
}

fn default_alpha() -> u8 {
    255
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(240, 240, 240);
    pub const EAS_BLUE: Self = Self::rgb(12, 28, 92);
    pub const PAPER_BG: Self = Self::rgb(225, 217, 198);
    pub const BLOOD_RED: Self = Self::rgb(214, 28, 28);
    pub const CRT_DARK: Self = Self::rgb(10, 14, 12);
    pub const PHOSPHOR_GREEN: Self = Self::rgb(156, 232, 168);
}

/// Video output canvas specification.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct VideoSpec {
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_bg")]
    pub background: Rgba,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default)]
    pub fonts_dir: Option<PathBuf>,
}

fn default_width() -> u32 {
    960
}
fn default_height() -> u32 {
    720
}
fn default_fps() -> u32 {
    30
}
fn default_bg() -> Rgba {
    Rgba::BLACK
}
fn default_seed() -> u64 {
    19980714
}

impl Default for VideoSpec {
    fn default() -> Self {
        Self {
            width: default_width(),
            height: default_height(),
            fps: default_fps(),
            background: default_bg(),
            seed: default_seed(),
            fonts_dir: None,
        }
    }
}

/// Universal declarative video timeline IR.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Timeline {
    #[serde(default)]
    pub spec: VideoSpec,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub global_fx: Vec<EffectConfig>,
    #[serde(default)]
    pub audio_beds: Vec<AudioBed>,
    /// Optional timeline-spanning procedural BGM / music / soundscape tracks
    /// (auto-ducked under narration and muted during `dead_air`).
    #[serde(default)]
    pub audio_tracks: Vec<TimelineAudioTrack>,
    #[serde(default)]
    pub audio_master: AudioMasterConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CameraEase {
    Linear,
    #[default]
    EaseInOutCubic,
    EaseOutCubic,
}

/// Virtual 2D camera viewport transform (normalized focus center + zoom >= 1.0).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Camera2d {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyframes: Vec<CameraKey>,
    /// Start viewport center X in normalized desktop coordinates [0..1].
    #[serde(default = "default_half")]
    pub start_cx: f32,
    /// Start viewport center Y in normalized desktop coordinates [0..1].
    #[serde(default = "default_half")]
    pub start_cy: f32,
    /// Start zoom factor (>= 1.0, e.g. 1.0 = full desktop, 2.0 = 2x closeup).
    #[serde(default = "default_one")]
    pub start_zoom: f32,
    /// End viewport center X in normalized desktop coordinates [0..1].
    #[serde(default = "default_half")]
    pub end_cx: f32,
    /// End viewport center Y in normalized desktop coordinates [0..1].
    #[serde(default = "default_half")]
    pub end_cy: f32,
    /// End zoom factor (>= 1.0).
    #[serde(default = "default_one")]
    pub end_zoom: f32,
    #[serde(default)]
    pub ease: CameraEase,
}

impl Camera2d {
    pub const FULL: Self = Self {
        start_cx: 0.5,
        start_cy: 0.5,
        start_zoom: 1.0,
        end_cx: 0.5,
        end_cy: 0.5,
        end_zoom: 1.0,
        ease: CameraEase::EaseInOutCubic,
        keyframes: Vec::new(),
    };

    pub fn hold(cx: f32, cy: f32, zoom: f32) -> Self {
        Self {
            start_cx: cx,
            start_cy: cy,
            start_zoom: zoom.max(1.0),
            end_cx: cx,
            end_cy: cy,
            end_zoom: zoom.max(1.0),
            ease: CameraEase::EaseInOutCubic,
            keyframes: Vec::new(),
        }
    }

    pub fn is_static(&self) -> bool {
        self.keyframes.is_empty()
            && (self.start_cx - self.end_cx).abs() < 1e-4
            && (self.start_cy - self.end_cy).abs() < 1e-4
            && (self.start_zoom - self.end_zoom).abs() < 1e-4
    }

    pub fn eval(&self, progress: f32) -> (f32, f32, f32) {
        let p = progress.clamp(0.0, 1.0);
        if let Some(first) = self.keyframes.first() {
            let mut a = first;
            for b in self.keyframes.iter().skip(1) {
                if p <= b.at {
                    let segment = Self {
                        start_cx: a.cx,
                        start_cy: a.cy,
                        start_zoom: a.zoom,
                        end_cx: b.cx,
                        end_cy: b.cy,
                        end_zoom: b.zoom,
                        ease: b.ease.unwrap_or(self.ease),
                        keyframes: vec![],
                    };
                    return segment.eval((p - a.at) / (b.at - a.at).max(f32::EPSILON));
                }
                a = b;
            }
            return (a.cx, a.cy, a.zoom);
        }
        let t = match self.ease {
            CameraEase::Linear => p,
            CameraEase::EaseInOutCubic => {
                if p < 0.5 {
                    4.0 * p * p * p
                } else {
                    1.0 - (-2.0 * p + 2.0).powi(3) * 0.5
                }
            }
            CameraEase::EaseOutCubic => 1.0 - (1.0 - p).powi(3),
        };
        let cx = self.start_cx + (self.end_cx - self.start_cx) * t;
        let cy = self.start_cy + (self.end_cy - self.start_cy) * t;
        let zoom = (self.start_zoom + (self.end_zoom - self.start_zoom) * t).max(1.0);
        (cx, cy, zoom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CursorStyle {
    #[default]
    Arrow,
    Hand,
    IBeam,
    Wait,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Clip {
    pub id: String,
    #[serde(default)]
    pub duration: DurationSpec,
    #[serde(default)]
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub clip_fx: Vec<EffectConfig>,
    #[serde(default)]
    pub audio_events: Vec<AudioEvent>,
    /// If true, ducks all continuous audio beds to 0 during this clip (e.g. dead_air).
    #[serde(default)]
    pub mute_beds: bool,
    #[serde(default)]
    pub transition_in: Option<Transition>,
    /// Optional virtual 2D camera pan/zoom viewport for desktop Screenlife cinematography.
    #[serde(default)]
    pub camera: Option<Camera2d>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum DurationSpec {
    Fixed {
        seconds: f32,
    },
    Frames {
        frames: u32,
    },
    AutoAudio {
        #[serde(default = "default_pad_before")]
        pad_before: f32,
        #[serde(default = "default_pad_after")]
        pad_after: f32,
        #[serde(default = "default_min_sec")]
        min_sec: f32,
    },
}

fn default_pad_before() -> f32 {
    0.25
}
fn default_pad_after() -> f32 {
    0.55
}
fn default_min_sec() -> f32 {
    1.5
}

impl Default for DurationSpec {
    fn default() -> Self {
        Self::Fixed { seconds: 3.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Transition {
    Cut,
    StaticFlash,
    BlackDip,
}

/// Normalized rectangle (0.0..=1.0 relative to canvas width/height).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
pub struct NormRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl NormRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub const FULL: Self = Self::new(0.0, 0.0, 1.0, 1.0);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageFit {
    #[default]
    Cover,
    Contain,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TypewriterSpec {
    /// Normalized start time within clip (0.0..=1.0)
    #[serde(default)]
    pub start: f32,
    /// Normalized end time within clip (0.0..=1.0)
    #[serde(default = "default_tw_end")]
    pub end: f32,
    #[serde(default = "default_true")]
    pub show_cursor: bool,
}

fn default_tw_end() -> f32 {
    0.75
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TextCorruption {
    /// Normalized clip progress [0.0..1.0] when corruption kicks in.
    pub at: f32,
    /// Replacement or overlaid corrupted text.
    pub replacement_text: String,
    #[serde(default = "default_blood_red")]
    pub color: Rgba,
    #[serde(default)]
    pub strike_original: bool,
}

fn default_blood_red() -> Rgba {
    Rgba::BLOOD_RED
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimecodeMode {
    #[default]
    Normal,
    Freeze,
    Rewind,
    Corrupt,
}

/// Composable 2D visual layers.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Layer {
    SolidRect {
        rect: NormRect,
        color: Rgba,
        #[serde(default)]
        border_color: Option<Rgba>,
        #[serde(default)]
        border_width: f32,
    },
    /// Classic SMPTE-inspired broadcast color bars.
    ColorBars {
        #[serde(default = "default_full_rect")]
        rect: NormRect,
    },
    /// Procedural dark corridor / surveillance grid for zero-asset CCTV feeds.
    ProceduralCctvRoom {
        #[serde(default = "default_full_rect")]
        rect: NormRect,
        /// Optional silhouette figure that fades in over [0..1] progress.
        #[serde(default)]
        entity_appear_at: Option<f32>,
        #[serde(default = "default_zoom_end")]
        zoom_end: f32,
    },
    /// External raster image (PNG/JPEG/WebP) or vector SVG file.
    Image {
        path: PathBuf,
        #[serde(default = "default_full_rect")]
        rect: NormRect,
        #[serde(default)]
        fit: ImageFit,
        #[serde(default = "default_one")]
        opacity: f32,
        /// Optional target opacity at clip end for smooth fade-in/fade-out.
        #[serde(default)]
        opacity_end: Option<f32>,
        #[serde(default)]
        grayscale: bool,
        #[serde(default = "default_one")]
        contrast: f32,
        #[serde(default = "default_one")]
        zoom_start: f32,
        #[serde(default = "default_one")]
        zoom_end: f32,
        /// Normalized clip visibility window [start, end]. Defaults to [0.0, 1.0].
        #[serde(default)]
        visible_start: f32,
        #[serde(default = "default_one")]
        visible_end: f32,
        /// Optional normalized clipping viewport for scrolled UI containers.
        #[serde(default)]
        clip_rect: Option<NormRect>,
    },
    /// External video clip (MP4/MOV/WebM/MKV/AVI/GIF) placed & composited anywhere on canvas.
    Video {
        path: PathBuf,
        #[serde(default = "default_full_rect")]
        rect: NormRect,
        #[serde(default)]
        fit: ImageFit,
        #[serde(default = "default_one")]
        opacity: f32,
        /// Optional target opacity at clip end for smooth fade-in/fade-out.
        #[serde(default)]
        opacity_end: Option<f32>,
        #[serde(default)]
        grayscale: bool,
        #[serde(default = "default_one")]
        contrast: f32,
        #[serde(default = "default_one")]
        zoom_start: f32,
        #[serde(default = "default_one")]
        zoom_end: f32,
        /// Start offset into the source video in seconds (default 0.0).
        #[serde(default)]
        trim_start_sec: f32,
        /// Playback speed multiplier (e.g. 1.0 normal, 0.5 slow-mo, 1.5 fast).
        #[serde(default = "default_one")]
        speed: f32,
        /// Loop source video seamlessly if shorter than clip duration (default true).
        #[serde(default = "default_true")]
        loop_video: bool,
        /// Optional crisp border around the video box (useful for news PIP & CCTV windows).
        #[serde(default)]
        border_color: Option<Rgba>,
        #[serde(default)]
        border_width: f32,
        /// Normalized clip visibility window [start, end]. Defaults to [0.0, 1.0].
        #[serde(default)]
        visible_start: f32,
        #[serde(default = "default_one")]
        visible_end: f32,
    },
    TextBox {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reading_role: Option<ReadingRole>,
        text: String,
        rect: NormRect,
        #[serde(default = "default_font_size")]
        font_size: f32,
        #[serde(default = "default_line_height")]
        line_height: f32,
        #[serde(default = "default_white")]
        color: Rgba,
        #[serde(default)]
        font_family: Option<String>,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        typewriter: Option<TypewriterSpec>,
        /// Substrings to visually black-out with redaction bars.
        #[serde(default)]
        redact_words: Vec<String>,
        /// Optional mid-clip hostile text hijacking.
        #[serde(default)]
        corrupt: Option<TextCorruption>,
        /// Optional phosphor/neon glow behind glyphs (e.g. eerie crimson bloom).
        #[serde(default)]
        glow_color: Option<Rgba>,
        /// Glow blur radius in pixels at 720p reference height.
        #[serde(default)]
        glow_radius: u32,
        /// Optional crisp 2px outline/drop-shadow for legibility over colorful retro TV backgrounds.
        #[serde(default)]
        shadow_color: Option<Rgba>,
        /// Optional permanent strikethrough line color across all lines (e.g. blood red).
        #[serde(default)]
        strikethrough: Option<Rgba>,
        /// Normalized clip visibility window [start, end]. Defaults to [0.0, 1.0].
        #[serde(default)]
        visible_start: f32,
        #[serde(default = "default_one")]
        visible_end: f32,
        /// Optional clip viewport rectangle (e.g. scrollable chat window inner body).
        #[serde(default)]
        clip_rect: Option<NormRect>,
        /// Optional vertical scroll offset at clip start (normalized canvas height).
        #[serde(default)]
        scroll_y_start: f32,
        /// Optional vertical scroll offset at clip end (normalized canvas height).
        #[serde(default)]
        scroll_y_end: f32,
        /// Optional highlighter strip behind each rendered text line (e.g. yellow evidence marker).
        #[serde(default)]
        highlight_bg: Option<Rgba>,
    },
    /// Rounded rectangle with optional vertical linear gradient, drop shadow, border, and viewport clipping.
    RoundedRect {
        rect: NormRect,
        /// Corner radius in pixels at 1080p reference height.
        #[serde(default = "default_corner_radius")]
        radius_px: f32,
        color: Rgba,
        /// Optional bottom color for vertical linear gradient (e.g. XP glossy title bar & taskbar).
        #[serde(default)]
        gradient_end_color: Option<Rgba>,
        #[serde(default)]
        border_color: Option<Rgba>,
        #[serde(default)]
        border_width: f32,
        #[serde(default)]
        shadow_color: Option<Rgba>,
        #[serde(default)]
        shadow_blur_px: f32,
        #[serde(default)]
        shadow_offset_y: f32,
        #[serde(default)]
        clip_rect: Option<NormRect>,
        #[serde(default)]
        scroll_y_start: f32,
        #[serde(default)]
        scroll_y_end: f32,
        #[serde(default)]
        visible_start: f32,
        #[serde(default = "default_one")]
        visible_end: f32,
    },
    /// Inline SVG markup rendered via resvg (ideal for built-in OS icons, badges, and vector evidence cards).
    SvgInline {
        svg: String,
        rect: NormRect,
        #[serde(default = "default_one")]
        opacity: f32,
        #[serde(default)]
        clip_rect: Option<NormRect>,
        #[serde(default)]
        scroll_y_start: f32,
        #[serde(default)]
        scroll_y_end: f32,
        #[serde(default)]
        visible_start: f32,
        #[serde(default = "default_one")]
        visible_end: f32,
    },
    /// Animated horizontal progress bar (QQ file transfer, AI scan, disk read).
    ProgressBar {
        rect: NormRect,
        track_color: Rgba,
        fill_color: Rgba,
        #[serde(default)]
        border_color: Option<Rgba>,
        #[serde(default = "default_progress_radius")]
        radius_px: f32,
        #[serde(default)]
        progress_start: f32,
        #[serde(default = "default_one")]
        progress_end: f32,
        #[serde(default)]
        clip_rect: Option<NormRect>,
        #[serde(default)]
        scroll_y_start: f32,
        #[serde(default)]
        scroll_y_end: f32,
        #[serde(default)]
        visible_start: f32,
        #[serde(default = "default_one")]
        visible_end: f32,
    },
    /// Animated OS mouse cursor gliding smoothly across the virtual desktop with optional click feedback.
    Cursor {
        #[serde(default)]
        style: CursorStyle,
        start_x: f32,
        start_y: f32,
        end_x: f32,
        end_y: f32,
        /// Normalized clip progress [0..1] when cursor begins moving.
        #[serde(default)]
        move_start: f32,
        /// Normalized clip progress [0..1] when cursor reaches destination.
        #[serde(default = "default_cursor_move_end")]
        move_end: f32,
        /// Optional normalized clip progress [0..1] when cursor clicks.
        #[serde(default)]
        click_at: Option<f32>,
        /// Cursor height in pixels at 1080p reference height (default 28).
        #[serde(default = "default_cursor_size")]
        size_px: f32,
        #[serde(default)]
        visible_start: f32,
        #[serde(default = "default_one")]
        visible_end: f32,
    },
    /// Horizontally scrolling glowing marquee text strip (e.g. eerie crimson chant ticker).
    MarqueeText {
        text: String,
        /// Vertical center position [0.0..1.0].
        #[serde(default = "default_half")]
        y: f32,
        #[serde(default = "default_marquee_font_size")]
        font_size: f32,
        #[serde(default = "default_blood_red")]
        color: Rgba,
        #[serde(default)]
        font_family: Option<String>,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        glow_color: Option<Rgba>,
        #[serde(default = "default_marquee_glow")]
        glow_radius: u32,
        /// Scroll speed in reference 720p pixels per second (positive = right-to-left).
        #[serde(default = "default_marquee_speed")]
        speed_px_per_sec: f32,
    },
    /// Animated glowing multi-strand audio/signal waveform centerpiece.
    Waveform {
        rect: NormRect,
        #[serde(default = "default_blood_red")]
        color: Rgba,
        #[serde(default)]
        glow_color: Option<Rgba>,
        #[serde(default = "default_waveform_strands")]
        strands: u32,
        #[serde(default = "default_waveform_amp")]
        amplitude: f32,
        #[serde(default = "default_waveform_freq")]
        frequency: f32,
    },
    TimecodeHud {
        camera_label: String,
        date_label: String,
        /// Starting seconds from midnight (e.g., 23*3600 + 58*60 + 12)
        start_seconds: i64,
        #[serde(default)]
        mode: TimecodeMode,
        #[serde(default = "default_white")]
        color: Rgba,
    },
    ProceduralNoise {
        #[serde(default = "default_full_rect")]
        rect: NormRect,
        #[serde(default = "default_noise_opacity")]
        opacity: f32,
        #[serde(default)]
        monochrome: bool,
    },
    /// Native GPU-rendered 3D real-world scene composited directly onto the timeline canvas.
    Scene3d {
        #[serde(default = "default_full_rect")]
        rect: NormRect,
        #[serde(default = "default_one")]
        opacity: f32,
        scene: Box<crate::scene3d::Scene3dLayerSpec>,
        #[serde(default)]
        visible_start: f32,
        #[serde(default = "default_one")]
        visible_end: f32,
    },
}

fn default_full_rect() -> NormRect {
    NormRect::FULL
}
fn default_one() -> f32 {
    1.0
}
fn default_zoom_end() -> f32 {
    1.08
}
fn default_font_size() -> f32 {
    34.0
}
fn default_line_height() -> f32 {
    1.45
}
fn default_white() -> Rgba {
    Rgba::WHITE
}
fn default_noise_opacity() -> f32 {
    0.35
}
fn default_half() -> f32 {
    0.5
}
fn default_marquee_font_size() -> f32 {
    52.0
}
fn default_marquee_glow() -> u32 {
    10
}
fn default_marquee_speed() -> f32 {
    170.0
}
fn default_waveform_strands() -> u32 {
    3
}
fn default_waveform_amp() -> f32 {
    0.34
}
fn default_waveform_freq() -> f32 {
    2.6
}
fn default_corner_radius() -> f32 {
    8.0
}
fn default_progress_radius() -> f32 {
    3.0
}
fn default_cursor_move_end() -> f32 {
    0.75
}
fn default_cursor_size() -> f32 {
    28.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NightVisionTint {
    #[default]
    SonyGreen,
    InfraredWhite,
    AmberThermal,
}

/// Composable post-process frame effects.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EffectConfig {
    Vhs {
        /// Horizontal chroma bleed radius in pixels (0..12)
        #[serde(default = "default_chroma_bleed")]
        chroma_bleed: u32,
        /// RGB channel horizontal separation in pixels (0..10)
        #[serde(default = "default_rgb_shift")]
        rgb_shift: i32,
        /// Film/tape grain intensity (0.0..1.0)
        #[serde(default = "default_grain")]
        grain: f32,
        /// Horizontal jitter & tracking tear intensity (0.0..1.0)
        #[serde(default = "default_tracking")]
        tracking_noise: f32,
        /// Probability of random white tape dropouts per frame (0.0..1.0)
        #[serde(default = "default_dropouts")]
        dropouts: f32,
    },
    Crt {
        /// Scanline darkness (0.0..1.0)
        #[serde(default = "default_scanlines")]
        scanlines: f32,
        /// Radial vignette strength (0.0..1.0)
        #[serde(default = "default_vignette")]
        vignette: f32,
        /// Barrel curvature distortion strength (0.0..0.3)
        #[serde(default = "default_curvature")]
        curvature: f32,
        /// Subtle phosphor flicker amplitude (0.0..0.15)
        #[serde(default = "default_flicker")]
        flicker: f32,
    },
    /// Handheld camcorder NightShot / IR night vision + flashlight overexposure cone + organic breathing sway.
    NightVision {
        #[serde(default)]
        tint: NightVisionTint,
        /// Overexposed center flashlight beam cone strength (0.0..1.0).
        #[serde(default = "default_nv_cone")]
        flashlight_cone: f32,
        /// Clipped highlight bloom/boost (0.0..1.0).
        #[serde(default = "default_nv_bloom")]
        sensor_bloom: f32,
        /// Smooth organic handheld camera sway amplitude in pixels.
        #[serde(default = "default_nv_sway")]
        handheld_sway: f32,
    },
    /// Off-air VHF/UHF analog signal degradation: RF multipath ghosting, H-Sync tear, snow, VHS head-switch bar.
    SignalHijack {
        /// Horizontal multipath RF ghost echo offset in pixels (e.g. 12).
        #[serde(default = "default_rf_ghost_px")]
        rf_ghost_px: i32,
        /// Ghost echo blend strength (0.0..0.6).
        #[serde(default = "default_rf_ghost_strength")]
        rf_ghost_strength: f32,
        /// Horizontal sync wave/tear intensity (0.0..1.0).
        #[serde(default = "default_hsync_tear")]
        hsync_tear: f32,
        /// VHF salt-and-pepper static snow intensity (0.0..1.0).
        #[serde(default = "default_snow_amount")]
        snow_amount: f32,
        /// Prominent VHS bottom head-switching noise bar height ratio (0.0..0.08).
        #[serde(default = "default_head_switch")]
        head_switch_height: f32,
    },
    /// 1980s 16mm educational/clinical film reel: gate weave, vertical emulsion scratches, dust, yellowed blacks.
    Film16mm {
        /// Projector film-gate wobble amplitude in pixels.
        #[serde(default = "default_gate_weave")]
        gate_weave: f32,
        /// Vertical film scratch density/visibility (0.0..1.0).
        #[serde(default = "default_film_scratches")]
        scratches: f32,
        /// Momentary dust & hair flecks (0.0..1.0).
        #[serde(default = "default_film_dust")]
        dust: f32,
        /// Cellulose yellow-sepia aging & lifted blacks (0.0..1.0).
        #[serde(default = "default_sepia_age")]
        sepia_age: f32,
        /// Projector lens radial vignette (0.0..1.0).
        #[serde(default = "default_vignette")]
        vignette: f32,
    },
    /// Door-peephole / cheap wide-angle corridor security cam: strong fisheye, optional circular mask, low-FPS stutter.
    PeepholeLens {
        /// Wide-angle barrel fisheye distortion strength (0.0..1.0).
        #[serde(default = "default_fisheye")]
        fisheye: f32,
        /// If true, applies a dark circular door-peephole optical aperture mask.
        #[serde(default = "default_true")]
        circular_mask: bool,
        /// Quantize temporal playback to low security-cam FPS (e.g. 8; 0 = native fps).
        #[serde(default = "default_posterize_fps")]
        posterize_fps: u32,
    },
    GlitchBurst {
        /// Normalized clip start [0.0..1.0]
        #[serde(default)]
        start: f32,
        /// Normalized clip end [0.0..1.0]
        #[serde(default = "default_one")]
        end: f32,
        /// Intensity (0.0..1.0)
        #[serde(default = "default_glitch_intensity")]
        intensity: f32,
        #[serde(default)]
        invert_flash: bool,
    },
    ColorGrade {
        #[serde(default = "default_one")]
        contrast: f32,
        #[serde(default = "default_one")]
        saturation: f32,
        #[serde(default)]
        red_tint: f32,
        /// Optional analog TV warmth shift (-1.0 cool .. +1.0 warm yellow/red vintage tube).
        #[serde(default)]
        warmth: f32,
    },
    Shake {
        /// Max pixel amplitude
        #[serde(default = "default_shake")]
        amplitude: f32,
        #[serde(default)]
        start: f32,
        #[serde(default = "default_one")]
        end: f32,
    },
}

fn default_nv_cone() -> f32 {
    0.58
}
fn default_nv_bloom() -> f32 {
    0.35
}
fn default_nv_sway() -> f32 {
    3.5
}
fn default_rf_ghost_px() -> i32 {
    14
}
fn default_rf_ghost_strength() -> f32 {
    0.32
}
fn default_hsync_tear() -> f32 {
    0.38
}
fn default_snow_amount() -> f32 {
    0.16
}
fn default_head_switch() -> f32 {
    0.032
}
fn default_gate_weave() -> f32 {
    2.2
}
fn default_film_scratches() -> f32 {
    0.45
}
fn default_film_dust() -> f32 {
    0.38
}
fn default_sepia_age() -> f32 {
    0.48
}
fn default_fisheye() -> f32 {
    0.58
}
fn default_posterize_fps() -> u32 {
    8
}

fn default_chroma_bleed() -> u32 {
    4
}
fn default_rgb_shift() -> i32 {
    2
}
fn default_grain() -> f32 {
    0.16
}
fn default_tracking() -> f32 {
    0.35
}
fn default_dropouts() -> f32 {
    0.25
}
fn default_scanlines() -> f32 {
    0.24
}
fn default_vignette() -> f32 {
    0.42
}
fn default_curvature() -> f32 {
    0.08
}
fn default_flicker() -> f32 {
    0.025
}
fn default_glitch_intensity() -> f32 {
    0.7
}
fn default_shake() -> f32 {
    6.0
}

/// Audio event triggered inside a clip.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AudioEvent {
    #[serde(default)]
    pub offset_sec: f32,
    #[serde(default = "default_one")]
    pub gain: f32,
    pub source: AudioSource,
    #[serde(default)]
    pub fx: AudioClipFx,
    /// If false (default), cleanly clamps & fades out this event at its parent clip boundary
    /// so long SFX or reverb tails never bleed into the next scene.
    #[serde(default)]
    pub allow_tail_bleed: bool,
    /// Optional speech-ducking override: `Some(true)` ducks under TTS, `Some(false)` never ducks,
    /// `None` auto-ducks clip-level background music & continuous ambient SFX under narration.
    #[serde(default)]
    pub duck_under_speech: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AudioSource {
    Tts {
        text: String,
        #[serde(default)]
        voice: Option<String>,
        #[serde(default)]
        rate: Option<String>,
        #[serde(default)]
        provider: Option<String>,
    },
    File {
        path: PathBuf,
        /// Optional start trim offset in seconds (works for both audio files and video containers).
        #[serde(default)]
        trim_start_sec: f32,
        /// Optional maximum duration in seconds to extract.
        #[serde(default)]
        max_duration_sec: Option<f32>,
        /// If true, silently skip when a video container has no audio stream instead of failing.
        #[serde(default)]
        optional_stream: bool,
    },
    Synth {
        preset: SynthPreset,
        duration_sec: f32,
    },
    /// Parametric synthesizer patch (oscillator/FM/noise + pitch sweep + ADSR + LFO + filter).
    Tone(ToneSpec),
    /// Programmatic note/chord sequencer for melodies, TV jingles, and horror BGM.
    Music(MusicScoreSpec),
    /// Timeline-spanning BGM track resolved from project/workspace/global `bgm/` or built-in instrumental presets.
    Bgm {
        name: String,
        #[serde(default)]
        loop_to_sec: Option<f32>,
    },
}

/// Timeline-spanning audio track (e.g. procedural BGM or custom music score) with optional speech ducking.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TimelineAudioTrack {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub start_sec: f32,
    #[serde(default = "default_track_gain")]
    pub gain: f32,
    /// If true, smoothly ducks this track (~-8dB) while TTS narration is active.
    #[serde(default = "default_true")]
    pub duck_under_speech: bool,
    /// If true, ducks this track to 0.0 during `mute_beds` / `dead_air` clips.
    #[serde(default = "default_true")]
    pub mute_on_dead_air: bool,
    /// If true, seamlessly loops file/BGM tracks with crossfade until the end of the timeline.
    #[serde(default)]
    pub loop_to_timeline: bool,
    pub source: AudioSource,
    #[serde(default)]
    pub fx: AudioClipFx,
}

/// Concise top-level BGM configuration shorthand for scripts (`bgm: { track: "cold_case_piano", gain: 0.22 }`).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct BgmTrackConfig {
    /// Built-in instrumental BGM ID or custom track ID placed in `assets_lib/bgm/` or `.vstruc/assets/bgm/`.
    pub track: String,
    #[serde(default = "default_bgm_gain")]
    pub gain: f32,
    #[serde(default)]
    pub start_sec: f32,
    #[serde(default = "default_bgm_fade_in")]
    pub fade_in_sec: f32,
    #[serde(default = "default_bgm_fade_out")]
    pub fade_out_sec: f32,
    #[serde(default = "default_true")]
    pub duck_under_speech: bool,
    #[serde(default = "default_true")]
    pub mute_on_dead_air: bool,
}

fn default_bgm_gain() -> f32 {
    0.22
}
fn default_bgm_fade_in() -> f32 {
    1.2
}
fn default_bgm_fade_out() -> f32 {
    1.8
}

impl BgmTrackConfig {
    pub fn into_timeline_track(&self) -> TimelineAudioTrack {
        TimelineAudioTrack {
            id: Some(format!("bgm:{}", self.track)),
            start_sec: self.start_sec.max(0.0),
            gain: self.gain,
            duck_under_speech: self.duck_under_speech,
            mute_on_dead_air: self.mute_on_dead_air,
            loop_to_timeline: true,
            source: AudioSource::Bgm {
                name: self.track.clone(),
                loop_to_sec: None,
            },
            fx: AudioClipFx {
                fade_in_sec: self.fade_in_sec,
                fade_out_sec: self.fade_out_sec,
                ..Default::default()
            },
        }
    }
}

fn default_track_gain() -> f32 {
    0.26
}

/// Standalone multi-track procedural audio composition document (for `vstruc audio compose`).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AudioScoreDocument {
    #[serde(default = "default_sample_rate")]
    pub sample_rate: u32,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "default_master_gain")]
    pub master_gain: f32,
    /// Optional explicit total duration; if omitted, auto-computed from the longest event.
    #[serde(default)]
    pub duration_sec: Option<f32>,
    #[serde(default)]
    pub beds: Vec<AudioBed>,
    #[serde(default)]
    pub events: Vec<AudioEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OscWaveform {
    #[default]
    Sine,
    Triangle,
    Saw,
    Square,
    Pulse,
    Fm,
    WhiteNoise,
    PinkNoise,
    BrownNoise,
}

/// Parametric procedural synthesizer patch for generating arbitrary code-driven SFX & tones.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ToneSpec {
    #[serde(default)]
    pub waveform: OscWaveform,
    #[serde(default = "default_tone_freq")]
    pub freq_hz: f32,
    /// Optional target frequency at the end of the note/tone for risers, drops, and sirens.
    #[serde(default)]
    pub freq_end_hz: Option<f32>,
    #[serde(default = "default_tone_dur")]
    pub duration_sec: f32,
    #[serde(default = "default_attack")]
    pub attack_sec: f32,
    #[serde(default = "default_decay")]
    pub decay_sec: f32,
    #[serde(default = "default_sustain")]
    pub sustain: f32,
    #[serde(default = "default_release")]
    pub release_sec: f32,
    /// FM modulator-to-carrier frequency ratio (used when waveform == Fm).
    #[serde(default = "default_fm_ratio")]
    pub fm_ratio: f32,
    /// FM modulation index (higher = brighter / more metallic).
    #[serde(default = "default_fm_index")]
    pub fm_index: f32,
    /// Pulse width in [0.05..0.95] (used when waveform == Pulse).
    #[serde(default = "default_half")]
    pub pulse_width: f32,
    /// Optional LFO vibrato / siren rate in Hz.
    #[serde(default)]
    pub lfo_hz: f32,
    /// LFO pitch modulation depth in semitones.
    #[serde(default)]
    pub lfo_depth_semitones: f32,
    /// Optional low-pass filter cutoff in Hz (e.g. 1200.0 for muffled horror tone).
    #[serde(default)]
    pub filter_cutoff_hz: Option<f32>,
    /// Low-pass filter Q resonance (default 0.707).
    #[serde(default = "default_filter_q")]
    pub filter_q: f32,
}

fn default_tone_freq() -> f32 {
    220.0
}
fn default_tone_dur() -> f32 {
    1.0
}
fn default_attack() -> f32 {
    0.015
}
fn default_decay() -> f32 {
    0.12
}
fn default_sustain() -> f32 {
    0.72
}
fn default_release() -> f32 {
    0.18
}
fn default_fm_ratio() -> f32 {
    2.0
}
fn default_fm_index() -> f32 {
    2.5
}
fn default_filter_q() -> f32 {
    0.707
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MusicInstrument {
    #[default]
    MusicBox,
    DetunedPiano,
    FmEpiano,
    RetroBrass,
    DarkPad,
    ChiptuneSquare,
    SubBass,
    Bell,
    /// Karplus-Strong plucked Chinese string timbre (authentic 1990s local TV / folk horror).
    GuzhengPluck,
    /// Synthesized lo-fi drum kit (use notes: "C2"=kick, "D2"=snare, "F#2"=hihat, "A2"=tom).
    LofiDrum,
    /// Clean, expressive felt acoustic piano (warm harmonic decay, zero horror detune).
    WarmPiano,
    /// Lush multi-voice stereo bowed string ensemble pad.
    SoftStrings,
    /// Warm acoustic nylon-string guitar pluck (Karplus-Strong warm body resonance).
    NylonGuitar,
}

/// Single musical note, rest, or chord event inside `MusicScoreSpec`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum NoteEvent {
    /// Concise shorthand: `"C4:1.0"` (pitch:beats), `"C4+E4+G4:2.0"` (chord), `"R:0.5"` (rest),
    /// or `"A4:1.0@4.0"` (explicit start beat).
    Shorthand(String),
    /// Explicit note/chord specification.
    Detailed {
        /// Pitch name like `"C4"`, `"F#3"`, `"Bb4"`, chord `"C4+E4+G4"`, or `"R"` for rest.
        pitch: String,
        /// Optional explicit start time in beats; if omitted, advances sequentially from previous note.
        #[serde(default)]
        start_beat: Option<f32>,
        #[serde(default = "default_one")]
        duration_beats: f32,
        #[serde(default = "default_velocity")]
        velocity: f32,
    },
}

fn default_velocity() -> f32 {
    0.82
}

/// Programmatic musical sequence rendered by the built-in multi-instrument synth engine.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MusicScoreSpec {
    #[serde(default = "default_bpm")]
    pub bpm: f32,
    #[serde(default)]
    pub instrument: MusicInstrument,
    pub notes: Vec<NoteEvent>,
    /// Global detune in cents (e.g. -18.0 for uncanny VHS tape flatness).
    #[serde(default)]
    pub detune_cents: f32,
    /// Subtle analog tape pitch wobble [0.0..1.0].
    #[serde(default)]
    pub wow_flutter: f32,
    /// Built-in algorithmic hall reverb send [0.0..1.0].
    #[serde(default)]
    pub reverb: f32,
    /// Number of times to repeat the sequence (default 1).
    #[serde(default = "default_repeat_one")]
    pub repeat: u32,
    /// Optional target duration in seconds: loops the sequence seamlessly to fill this duration.
    #[serde(default)]
    pub loop_to_sec: Option<f32>,
    /// Optional trailing decay tail in seconds for bells/reverb (default 0.65).
    #[serde(default = "default_tail_sec")]
    pub tail_sec: f32,
}

fn default_bpm() -> f32 {
    96.0
}
fn default_repeat_one() -> u32 {
    1
}
fn default_tail_sec() -> f32 {
    0.65
}

impl MusicScoreSpec {
    /// Computes the exact pattern length in beats from `notes`.
    pub fn pattern_beats(&self) -> f32 {
        let mut cursor = 0.0f32;
        let mut max_end = 0.0f32;
        for ev in &self.notes {
            let (start, dur) = match ev {
                NoteEvent::Shorthand(s) => parse_note_shorthand_timing(s, cursor),
                NoteEvent::Detailed {
                    start_beat,
                    duration_beats,
                    ..
                } => {
                    let st = start_beat.unwrap_or(cursor);
                    (st, duration_beats.max(0.05))
                }
            };
            let end = start + dur;
            if end > max_end {
                max_end = end;
            }
            if matches!(
                ev,
                NoteEvent::Shorthand(s) if !s.contains('@')
            ) || matches!(
                ev,
                NoteEvent::Detailed {
                    start_beat: None,
                    ..
                }
            ) {
                cursor = end;
            }
        }
        max_end.max(0.25)
    }

    /// Computes total rendered duration in seconds (accounting for `loop_to_sec`, `repeat`, and `tail_sec`).
    pub fn total_duration_sec(&self) -> f32 {
        if let Some(target) = self.loop_to_sec {
            return target.max(0.1);
        }
        let bpm = self.bpm.clamp(20.0, 320.0);
        let beat_sec = 60.0 / bpm;
        let reps = self.repeat.max(1) as f32;
        (self.pattern_beats() * beat_sec * reps + self.tail_sec.max(0.0)).max(0.1)
    }
}

fn parse_note_shorthand_timing(spec: &str, cursor: f32) -> (f32, f32) {
    let trimmed = spec.trim();
    let (main_part, explicit_start) = if let Some((left, right)) = trimmed.split_once('@') {
        (left, right.trim().parse::<f32>().ok())
    } else {
        (trimmed, None)
    };
    let dur = if let Some((_, dur_str)) = main_part.split_once(':') {
        dur_str.trim().parse::<f32>().unwrap_or(1.0).max(0.05)
    } else {
        1.0
    };
    (explicit_start.unwrap_or(cursor), dur)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SynthPreset {
    // --- Broadcast / Retro TV / Telecom ---
    CalibrationTone,
    EasAttention,
    TvSignOff,
    ChannelSwitch,
    DialTone,
    PhoneRing,
    RadioTuning,
    NewsStinger,
    CommercialChime,
    // --- Analog Horror / Psychological / Foley ---
    SlideClick,
    StaticBurst,
    SubBassHit,
    TapeScreech,
    Heartbeat,
    ClockTick,
    DoorKnock,
    ChalkWrite,
    Footsteps,
    DistantSiren,
    GlitchModem,
    ErrorBeep,
    HorrorRiser,
    WaterDrip,
    BellToll,
    WhistleWind,
    // --- Pure Analog Horror / Physical Media ---
    TapeMelt,
    ProjectorClick,
    VcrTracking,
    SubsonicDread,
    BroadcastCut,
    // --- Screenlife / Retro Desktop Foley ---
    KeyboardTyping,
    KeyboardKeyTap,
    KeyboardSpace,
    KeyboardEnter,
    KeyboardBackspace,
    MouseClick,
    ImMessagePing,
    ImOnlineCough,
    XpNotify,
    XpError,
    XpNavigate,
    XpBalloon,
    UsbConnect,
    QqNudge,
    HddSeek,
    AiThinkPulse,
}

impl SynthPreset {
    pub const ALL: &'static [SynthPreset] = &[
        SynthPreset::CalibrationTone,
        SynthPreset::EasAttention,
        SynthPreset::TvSignOff,
        SynthPreset::ChannelSwitch,
        SynthPreset::DialTone,
        SynthPreset::PhoneRing,
        SynthPreset::RadioTuning,
        SynthPreset::NewsStinger,
        SynthPreset::CommercialChime,
        SynthPreset::SlideClick,
        SynthPreset::StaticBurst,
        SynthPreset::SubBassHit,
        SynthPreset::TapeScreech,
        SynthPreset::Heartbeat,
        SynthPreset::ClockTick,
        SynthPreset::DoorKnock,
        SynthPreset::ChalkWrite,
        SynthPreset::Footsteps,
        SynthPreset::DistantSiren,
        SynthPreset::GlitchModem,
        SynthPreset::ErrorBeep,
        SynthPreset::HorrorRiser,
        SynthPreset::WaterDrip,
        SynthPreset::BellToll,
        SynthPreset::WhistleWind,
        SynthPreset::TapeMelt,
        SynthPreset::ProjectorClick,
        SynthPreset::VcrTracking,
        SynthPreset::SubsonicDread,
        SynthPreset::BroadcastCut,
        SynthPreset::KeyboardTyping,
        SynthPreset::KeyboardKeyTap,
        SynthPreset::KeyboardSpace,
        SynthPreset::KeyboardEnter,
        SynthPreset::KeyboardBackspace,
        SynthPreset::MouseClick,
        SynthPreset::ImMessagePing,
        SynthPreset::ImOnlineCough,
        SynthPreset::XpNotify,
        SynthPreset::XpError,
        SynthPreset::XpNavigate,
        SynthPreset::XpBalloon,
        SynthPreset::UsbConnect,
        SynthPreset::QqNudge,
        SynthPreset::HddSeek,
        SynthPreset::AiThinkPulse,
    ];
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct AudioClipFx {
    /// Apply 300Hz-3400Hz vintage broadcast / radio bandpass filter + tape warmth.
    #[serde(default)]
    pub broadcast_filter: bool,
    /// Stutter the final ~120ms of audio N times (hijack effect).
    #[serde(default)]
    pub stutter_end: u8,
    /// Slow down / pitch drop multiplier (e.g. 0.72 makes voice eerie & low).
    #[serde(default)]
    pub pitch_scale: Option<f32>,
    /// Algorithmic Schroeder hall reverb wetness [0.0..1.0].
    #[serde(default)]
    pub reverb: f32,
    /// Analog VHS tape pitch wow & flutter instability [0.0..1.0].
    #[serde(default)]
    pub wow_flutter: f32,
    /// Optional bit-depth reduction (e.g. 6 or 8 bits for lo-fi digital corruption).
    #[serde(default)]
    pub bitcrush_bits: Option<u8>,
    /// Optional sample-rate reduction in Hz (e.g. 8000 for intercom/telephone aliasing).
    #[serde(default)]
    pub downsample_hz: Option<u32>,
    /// Optional haunted delay echo time in seconds (e.g. 0.28).
    #[serde(default)]
    pub echo_delay_sec: Option<f32>,
    /// Echo feedback amount [0.0..0.85] (default 0.42 when echo_delay_sec is set).
    #[serde(default = "default_echo_feedback")]
    pub echo_feedback: f32,
    /// Reverse audio playback (classic backmasking horror effect).
    #[serde(default)]
    pub reverse: bool,
    /// Stereo pan position [-1.0 left .. 0.0 center .. +1.0 right].
    #[serde(default)]
    pub pan: f32,
    /// Smooth fade-in duration in seconds.
    #[serde(default)]
    pub fade_in_sec: f32,
    /// Smooth fade-out duration in seconds.
    #[serde(default)]
    pub fade_out_sec: f32,
}

fn default_echo_feedback() -> f32 {
    0.42
}

/// Continuous background audio bed spanning the whole timeline (ducked on mute_beds clips).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AudioBed {
    pub kind: BedKind,
    #[serde(default = "default_bed_gain")]
    pub gain: f32,
}

fn default_bed_gain() -> f32 {
    0.16
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BedKind {
    AnalogDrone,
    TapeHiss,
    MainsHum60Hz,
    /// Atmospheric stereo rainfall & subtle window rumble (ideal for noir_sketch).
    NoirRain,
    /// Authentic 1990s CRT tube high-frequency whine + 50Hz transformer hum.
    CrtWhine,
    /// Rhythmic subterranean train rail clack & tunnel air resonance.
    SubwayRumble,
    /// Generative uncanny out-of-tune minor-key music box lullaby with tape drift.
    MusicBoxLullaby,
    /// 1990s Chinese local cable TV / EPG pentatonic electric-piano & lo-fi synth muzak.
    RetroTvMuzak,
    /// Slowly breathing dissonant dark ambient bowed-glass cluster pad.
    DarkAmbientPad,
    /// Midnight rural county crickets & faint eerie breeze.
    NightCrickets,
    /// Tense continuous slow low-frequency heartbeat pulse.
    HeartbeatPulse,
    /// Sony Hi8/MiniDV camcorder internal tape motor whirr & cassette flutter.
    CamcorderMotor,
    /// Rhythmic 16mm optical film projector mechanical clatter + warm crackle.
    FilmProjectorLoop,
    /// Off-air midnight VHF carrier snow, 50Hz/60Hz broadcast hum & RF drift.
    DeadChannelSnow,
    /// Quiet 2008 desktop PC cooling fan & faint CRT/LCD power hum for late-night Screenlife scenes.
    PcCaseHum,
    /// Sparse dark investigative tension drone for silent desktop reading moments.
    NightSuspensePad,
}

impl BedKind {
    pub const ALL: &'static [BedKind] = &[
        BedKind::AnalogDrone,
        BedKind::TapeHiss,
        BedKind::MainsHum60Hz,
        BedKind::NoirRain,
        BedKind::CrtWhine,
        BedKind::SubwayRumble,
        BedKind::MusicBoxLullaby,
        BedKind::RetroTvMuzak,
        BedKind::DarkAmbientPad,
        BedKind::NightCrickets,
        BedKind::HeartbeatPulse,
        BedKind::CamcorderMotor,
        BedKind::FilmProjectorLoop,
        BedKind::DeadChannelSnow,
        BedKind::PcCaseHum,
        BedKind::NightSuspensePad,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AudioMasterConfig {
    #[serde(default = "default_sample_rate")]
    pub sample_rate: u32,
    #[serde(default = "default_true")]
    pub broadcast_glue: bool,
    #[serde(default = "default_master_gain")]
    pub master_gain: f32,
}

fn default_sample_rate() -> u32 {
    48_000
}
fn default_master_gain() -> f32 {
    0.92
}

impl Default for AudioMasterConfig {
    fn default() -> Self {
        Self {
            sample_rate: default_sample_rate(),
            broadcast_glue: true,
            master_gain: default_master_gain(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadingRole {
    Subtitle,
    Bubble,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CameraKey {
    pub at: f32,
    pub cx: f32,
    pub cy: f32,
    pub zoom: f32,
    #[serde(default)]
    pub ease: Option<CameraEase>,
}
impl Camera2d {
    pub fn valid_keys(&self) -> bool {
        let k = &self.keyframes;
        k.is_empty()
            || (k.len() >= 2
                && k.windows(2).all(|w| w[0].at < w[1].at)
                && k.iter().all(|v| {
                    [v.at, v.cx, v.cy].iter().all(|x| (0.0..=1.0).contains(x))
                        && (1.0..=6.0).contains(&v.zoom)
                }))
    }
    pub fn frame_progress(&self, frame: u32, count: u32) -> f32 {
        frame as f32
            / if self.keyframes.is_empty() {
                count.max(1)
            } else {
                count.saturating_sub(1).max(1)
            } as f32
    }
}
#[test]
fn keyframe_interpolation() {
    let mut c = Camera2d::FULL;
    for at in [0., 0.5, 1.] {
        c.keyframes.push(CameraKey {
            at,
            cx: at,
            cy: 0.5,
            zoom: 1. + at,
            ease: Some(CameraEase::Linear),
        });
    }
    assert!(c.valid_keys());
    assert_eq!(c.eval(0.75), (0.75, 0.5, 1.75));
    assert_eq!(c.frame_progress(19, 20), 1.);
    c.keyframes[1].at = 0.;
    assert!(!c.valid_keys());
}
