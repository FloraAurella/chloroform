use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vstruc_core::{AudioBed, BgmTrackConfig, NormRect, TimelineAudioTrack};
use vstruc_sandbox::{SandboxBackend, Scene3dPreset};

/// Declarative script for Retro-OS Screenlife ("Windows XP × 2026 AI Thriller") desktop films.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ScreenlifeScript {
    #[serde(default = "default_pack")]
    pub pack: String,
    pub meta: ScreenlifeMeta,
    #[serde(default)]
    pub video: ScreenlifeVideoConfig,
    #[serde(default)]
    pub desktop: DesktopConfig,
    #[serde(default)]
    pub voice: ScreenlifeVoiceConfig,
    /// Optional custom continuous background beds (defaults to quiet PcCaseHum + NightSuspensePad).
    #[serde(default)]
    pub beds: Option<Vec<AudioBed>>,
    /// Optional top-level instrumental BGM shorthand (`bgm: { track: "cold_case_piano", gain: 0.22 }`).
    #[serde(default)]
    pub bgm: Option<BgmTrackConfig>,
    /// Optional timeline-spanning procedural BGM tracks (auto-ducked under voiceover).
    #[serde(default)]
    pub soundtracks: Vec<TimelineAudioTrack>,
    /// Chronological desktop action stream mutating persistent windows, cursor, IME, and virtual camera.
    pub steps: Vec<ScreenlifeStep>,
}

fn default_pack() -> String {
    "screenlife".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ScreenlifeMeta {
    pub title: String,
    #[serde(default = "default_year")]
    pub year: String,
    /// Starting taskbar clock string (e.g. "19:28").
    #[serde(default = "default_clock")]
    pub clock_start: String,
    #[serde(default = "default_seed")]
    pub seed: u64,
}

fn default_year() -> String {
    "2008".into()
}
fn default_clock() -> String {
    "19:28".into()
}
fn default_seed() -> u64 {
    20080808
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ScreenlifeVideoConfig {
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default)]
    pub fonts_dir: Option<PathBuf>,
}

fn default_width() -> u32 {
    1920
}
fn default_height() -> u32 {
    1080
}
fn default_fps() -> u32 {
    30
}

impl Default for ScreenlifeVideoConfig {
    fn default() -> Self {
        Self {
            width: default_width(),
            height: default_height(),
            fps: default_fps(),
            fonts_dir: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DesktopOs {
    #[default]
    XpBliss,
    XpClassic,
    DarkMonitor,
    /// Classic Mac OS X Aqua / Snow Leopard (2005–2010): top menu bar, traffic-light chrome & 3D glass Dock.
    #[serde(
        rename = "macos_aqua",
        alias = "macos",
        alias = "osx",
        alias = "mac_os_aqua"
    )]
    MacOsAqua,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AiSkin {
    /// Official Gemini Web Dark UI (`#131314` canvas, bubble-less Markdown replies, asymmetric user bubble).
    #[default]
    Gemini,
    /// Official Gemini Web Light UI.
    GeminiLight,
    /// Legacy dark agent bubble skin preserved for older scripts.
    GeminiLegacy,
    /// Official ChatGPT Web Light UI.
    #[serde(alias = "gpt")]
    ChatGpt,
    /// Official ChatGPT Web Dark UI.
    #[serde(alias = "gpt_dark")]
    ChatGptDark,
    /// Official Anthropic Claude Web Light UI (warm parchment `#FAF9F5`, terracotta `#D97757`, serif headings).
    Claude,
    /// Official Anthropic Claude Web Dark UI (warm charcoal `#262624`).
    ClaudeDark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AiRenderer {
    /// Use high-fidelity Headless Chrome HTML/CSS templates when available, falling back to Rust.
    #[default]
    Auto,
    /// Require Headless Chrome HTML/CSS templates (fail if browser is unavailable).
    Web,
    /// Force pure-Rust tiny-skia rendering.
    Rust,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AiChromeMode {
    /// Automatically choose realistic OS chrome (Safari tab bar on macOS Aqua, modern desktop frame on XP).
    #[default]
    Auto,
    /// Embedded inside a clean browser tab + HTTPS URL bar (`gemini.google.com` / `chatgpt.com` / `claude.ai`).
    BrowserTab,
    /// Native OS titlebar frame.
    Standalone,
    /// Clean rounded frameless floating window.
    Frameless,
}

/// Selective desktop icon item: either a plain label string (`"我的电脑"`) or an explicit
/// `{ name, icon }` pair that resolves from project `assets_lib/icons/` or built-in icons.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum DesktopIconSpec {
    Label(String),
    Detailed {
        name: String,
        #[serde(default)]
        icon: Option<String>,
    },
}

impl DesktopIconSpec {
    pub fn label(&self) -> &str {
        match self {
            Self::Label(s) => s.as_str(),
            Self::Detailed { name, .. } => name.as_str(),
        }
    }

    pub fn icon_key(&self) -> Option<&str> {
        match self {
            Self::Label(_) => None,
            Self::Detailed { icon, .. } => icon.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DesktopConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp_assets: Option<XpAssets>,
    #[serde(default)]
    pub os: DesktopOs,
    /// Optional custom wallpaper path OR built-in/project asset library short name (e.g. `aurora`, `aqua_wave`).
    #[serde(default)]
    pub wallpaper: Option<PathBuf>,
    #[serde(default)]
    pub ai_skin: AiSkin,
    /// AI UI rendering backend: `auto` (Headless Chrome HTML/CSS with Rust fallback) | `web` | `rust`.
    #[serde(default)]
    pub ai_renderer: AiRenderer,
    /// Optional outer window chrome for AI client: `auto` | `browser_tab` | `standalone` | `frameless`.
    #[serde(default)]
    pub ai_chrome: AiChromeMode,
    #[serde(default = "default_ai_name")]
    pub ai_name: String,
    #[serde(default = "default_ai_model")]
    pub ai_model: String,
    #[serde(default = "default_user_name")]
    pub user_name: String,
    /// Expand AI left sidebar with navigation labels & history list.
    #[serde(default)]
    pub ai_sidebar_expanded: bool,
    /// Render the model+intensity selector (`氪 高 ∨`) in the top-left Gemini header.
    #[serde(default)]
    pub ai_header_model: bool,
    /// Optional subtle pill chip shown under the Gemini welcome greeting.
    #[serde(default)]
    pub ai_welcome_chip: Option<String>,
    /// Optional subtle top-right creator/archive watermark (omitted by default).
    #[serde(default)]
    pub watermark: Option<String>,
    /// Optional subtle 2008 17" LCD monitor sheen (gentle vignette & faint pixel grid).
    #[serde(default)]
    pub monitor_look: bool,
    /// Selective desktop icons (supports unlimited items with auto multi-column wrap and custom `assets_lib/icons/`).
    #[serde(default = "default_icons")]
    pub icons: Vec<DesktopIconSpec>,
    /// Selective macOS Dock apps (e.g. `["finder", "safari", "claude", "notes", "music_player"]`).
    #[serde(default)]
    pub dock_apps: Option<Vec<String>>,
    /// Optional explicit path to a project-local asset library (auto-discovers `./assets_lib/` by default).
    #[serde(default)]
    pub asset_library: Option<PathBuf>,
}

fn default_ai_name() -> String {
    "Gemini".into()
}
fn default_ai_model() -> String {
    "Gemini 3.5 Pro".into()
}
fn default_user_name() -> String {
    "陈默".into()
}
fn default_icons() -> Vec<DesktopIconSpec> {
    [
        "我的文档",
        "我的电脑",
        "回收站",
        "Internet Explorer",
        "腾讯QQ",
        "暴风影音",
        "Microsoft Word",
    ]
    .into_iter()
    .map(|s| DesktopIconSpec::Label(s.into()))
    .collect()
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            os: DesktopOs::XpBliss,
            xp_assets: None,
            wallpaper: None,
            ai_skin: AiSkin::Gemini,
            ai_renderer: AiRenderer::Auto,
            ai_chrome: AiChromeMode::Auto,
            ai_name: default_ai_name(),
            ai_model: default_ai_model(),
            user_name: default_user_name(),
            ai_sidebar_expanded: false,
            ai_header_model: false,
            ai_welcome_chip: None,
            watermark: None,
            monitor_look: false,
            icons: default_icons(),
            dock_apps: None,
            asset_library: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ScreenlifeVoiceConfig {
    /// TTS provider: "auto" | "edge-tts" | "macos-say" | "silent"
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub voice: Option<String>,
    #[serde(default = "default_rate")]
    pub rate: Option<String>,
}

fn default_provider() -> String {
    "auto".into()
}
fn default_rate() -> Option<String> {
    Some("-4%".into())
}

impl Default for ScreenlifeVoiceConfig {
    fn default() -> Self {
        Self {
            provider: default_provider(),
            voice: None,
            rate: default_rate(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CameraFocusAnchor {
    #[default]
    Center,
    Top,
    Bottom,
    Input,
}

/// High-level virtual camera directive; auto-calculates exact pixel coordinates from target window!
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CameraDirective {
    /// Target: "desktop" | "ai" | "qq" | "toast" | "explorer" | "browser" | "terminal" | "custom"
    #[serde(default = "default_cam_target")]
    pub target: String,
    #[serde(default)]
    pub focus: CameraFocusAnchor,
    /// Optional explicit zoom >= 1.0 (auto-chosen when omitted).
    #[serde(default)]
    pub zoom: Option<f32>,
    #[serde(default)]
    pub cx: Option<f32>,
    #[serde(default)]
    pub cy: Option<f32>,
    /// Optional smooth camera pan transition duration in seconds (default 0.65s).
    #[serde(default)]
    pub pan_sec: Option<f32>,
}

fn default_cam_target() -> String {
    "desktop".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Running,
    #[default]
    Done,
    Alert,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AiToolCall {
    pub label: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub status: ToolStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WaveformMarker {
    pub label: String,
    /// Normalized horizontal center [0.0..1.0] within waveform strip.
    pub at: f32,
    /// Normalized width [0.05..0.4] of highlighted anomaly burst.
    #[serde(default = "default_marker_span")]
    pub span: f32,
}

fn default_marker_span() -> f32 {
    0.18
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TimelineEntry {
    pub time_label: String,
    pub lines: Vec<String>,
    #[serde(default = "default_true")]
    pub highlight: bool,
    #[serde(default)]
    pub critical: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AiUserAttachment {
    pub label: String,
    #[serde(default)]
    pub sublabel: Option<String>,
    #[serde(default)]
    pub image: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RouteNodeKind {
    Origin,
    #[default]
    Cam,
    Blind,
    Excluded,
    Target,
    Intercept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RouteEdgeStatus {
    #[default]
    Confirmed,
    Excluded,
    Predicted,
    Blocked,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RouteMapNode {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub time: Option<String>,
    /// Normalized map coordinate x in [0.0..1.0].
    pub x: f32,
    /// Normalized map coordinate y in [0.0..1.0].
    pub y: f32,
    #[serde(default)]
    pub kind: RouteNodeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RouteMapEdge {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub status: RouteEdgeStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ChecklistRow {
    #[serde(default)]
    pub time: Option<String>,
    pub label: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub status: ToolStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TrafficCamThumb {
    pub label: String,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub alert: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TrafficCamPage {
    pub cam_name: String,
    pub cam_id: String,
    pub timestamp: String,
    #[serde(default = "default_cam_refresh")]
    pub refresh_note: String,
    pub image: PathBuf,
    #[serde(default)]
    pub highlight_box: Option<NormRect>,
    #[serde(default)]
    pub highlight_label: Option<String>,
    #[serde(default)]
    pub status_banner: Option<String>,
    #[serde(default)]
    pub thumbs: Vec<TrafficCamThumb>,
}

fn default_cam_refresh() -> String {
    "320×240 · 每15秒自动刷新 · 市交管局公开路况".into()
}

fn default_superres_engine() -> String {
    "Nano Banana · 超分辨率重建".into()
}

/// Rich inline evidence card embedded inside an AI assistant message.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AiEvidenceCard {
    Waveform {
        title: String,
        #[serde(default)]
        markers: Vec<WaveformMarker>,
        #[serde(default)]
        span_label: Option<String>,
    },
    Timeline {
        #[serde(default)]
        title: Option<String>,
        entries: Vec<TimelineEntry>,
    },
    PhotoGrid {
        title: String,
        images: Vec<PhotoThumb>,
    },
    AlertBanner {
        title: String,
        body: String,
        #[serde(default)]
        footer: Option<String>,
    },
    FileChip {
        filename: String,
        meta: String,
    },
    /// Nano Banana super-resolution before/after comparison card.
    SuperResCompare {
        title: String,
        #[serde(default = "default_superres_engine")]
        engine_label: String,
        before_image: PathBuf,
        before_label: String,
        after_image: PathBuf,
        after_label: String,
        #[serde(default)]
        findings: Vec<String>,
    },
    /// Real-time road-network path inference vector map card.
    RouteMap {
        title: String,
        #[serde(default)]
        subtitle: Option<String>,
        nodes: Vec<RouteMapNode>,
        edges: Vec<RouteMapEdge>,
        #[serde(default)]
        footer: Option<String>,
    },
    /// Ledger decryption & automated police reporting checklist card.
    ChecklistStatus {
        title: String,
        #[serde(default)]
        badge: Option<String>,
        items: Vec<ChecklistRow>,
    },
    /// Deterministic AI image-generation output card (prompt + rendered image + model badge).
    GeneratedImage {
        prompt: String,
        image: PathBuf,
        #[serde(default)]
        model_label: String,
        #[serde(default)]
        aspect_label: String,
    },
    /// Deterministic AI speech/audio-generation output card (waveform player + voice badge + transcript preview).
    GeneratedAudio {
        title: String,
        voice_label: String,
        duration_label: String,
        #[serde(default)]
        script_preview: String,
    },
    /// Deterministic AI web-search source pills & query summary card.
    WebSearchResults {
        query: String,
        #[serde(default)]
        sources: Vec<String>,
    },
    /// Deterministic AI code/sandbox execution card (language header, snippet & stdout lines).
    CodeExecution {
        language: String,
        code: String,
        #[serde(default)]
        output_lines: Vec<String>,
        #[serde(default)]
        alert: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PhotoThumb {
    pub path: PathBuf,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExplorerItem {
    pub name: String,
    #[serde(default)]
    pub path: Option<PathBuf>,
    #[serde(default)]
    pub is_video: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Screenlife3dScene {
    pub preset: Scene3dPreset,
    #[serde(default)]
    pub backend: SandboxBackend,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default = "default_scene_dur")]
    pub duration_sec: f32,
}

fn default_scene_dur() -> f32 {
    4.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToastApp {
    #[default]
    Qq,
    Fetion,
    System,
    Usb,
}

/// One phrase in declarative `sogou_type` sugar — automatically expands into progressive
/// Sogou Pinyin syllable typing, dynamic candidates, optional typo+backspace, and Space commit.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SogouPhrase {
    /// Pinyin with optional syllable apostrophes (e.g. `"zui'hou'yi'zhang"` or `"bei'zhan"`).
    pub py: String,
    /// Committed Chinese word/phrase selected as candidate #1.
    pub text: String,
    /// Optional alternative candidates (#2..#5).
    #[serde(default)]
    pub alts: Vec<String>,
    /// Optional deliberate typo letter inserted before the final letter, then fixed via Backspace.
    #[serde(default)]
    pub typo: Option<String>,
}

/// One timed operation in a continuous AI composer edit. Multi-key operations
/// start their first key at `at`, then repeat at `interval`-second spacing.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InputEditOp {
    /// Seconds from the beginning of `input_edit`, excluding any camera pan.
    pub at: f32,
    #[serde(flatten)]
    pub kind: InputEditOpKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum InputEditOpKind {
    Insert {
        text: String,
        #[serde(default = "default_input_interval")]
        interval: f32,
    },
    Backspace {
        count: usize,
        #[serde(default = "default_input_interval")]
        interval: f32,
    },
    /// Append phonetic keys to preedit and replace its scripted candidate list.
    ImeType {
        pinyin: String,
        /// Unnumbered candidates, in display and selection order (up to nine).
        choices: Vec<String>,
        #[serde(default = "default_input_interval")]
        interval: f32,
    },
    ImeCommit {
        /// 1-based index of the candidate to commit to the draft (does not send).
        choice: usize,
    },
    /// Send the committed draft, never the raw preedit. A blank draft is a no-op.
    Send,
}

fn default_input_interval() -> f32 {
    0.10
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub enum XpAssets {
    #[serde(rename = "qingchuan_2008")]
    Qingchuan2008,
}

/// Script-only shell props; file names refer to the currently displayed folder.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "show", rename_all = "snake_case")]
pub enum XpProp {
    StartMenu {
        highlight: Option<String>,
    },
    Select {
        file: String,
    },
    ContextMenu {
        file: Option<String>,
        highlight: Option<String>,
    },
    Properties {
        file: Option<String>,
        file_type: Option<String>,
        location: Option<String>,
        size: Option<String>,
        created: Option<String>,
        modified: Option<String>,
    },
    Dismiss,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MailInboxItem {
    pub sender: String,
    pub subject: String,
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub unread: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ChatMessageItem {
    pub text: String,
    #[serde(default)]
    pub is_self: bool,
}

/// Chronological desktop events compiled into a continuous Screenlife movie.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ScreenlifeStep {
    XpShell {
        #[serde(flatten)]
        prop: XpProp,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Open or reposition a persistent desktop window ("ai" | "qq" | "explorer" | "browser" | "terminal").
    OpenWindow {
        window: String,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        greeting: Option<String>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        voiceover: Option<String>,
        #[serde(default)]
        audio_file: Option<PathBuf>,
        #[serde(default)]
        audio_broadcast: bool,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    CloseWindow {
        window: String,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_short_dur")]
        duration: f32,
    },
    FocusWindow {
        window: String,
        /// Move cursor to the window's taskbar tab and click before focusing.
        #[serde(default)]
        click_taskbar: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_short_dur")]
        duration: f32,
    },
    /// Bottom-right retro notification toast ("QQ 提示" / "飞信新消息") with optional cursor click.
    ToastPopup {
        #[serde(default)]
        app: ToastApp,
        #[serde(default = "default_toast_title")]
        title: String,
        #[serde(default)]
        sender: String,
        body: String,
        #[serde(default)]
        cursor_click: bool,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Append a message to the retro QQ 2008 chat window (auto-opens QQ if closed).
    QqMessage {
        #[serde(default)]
        contact: Option<String>,
        #[serde(default)]
        signature: Option<String>,
        sender: String,
        #[serde(default)]
        is_self: bool,
        /// Deliver silently to an already-open background QQ window, flashing its taskbar tab orange
        /// without stealing focus or popping a redundant bottom-right Toast.
        #[serde(default)]
        background: bool,
        time: String,
        #[serde(default)]
        text: String,
        /// Optional "对方正在输入..." anticipation beat before the message lands (or before disconnect if `text` is empty).
        #[serde(default)]
        typing_before_sec: Option<f32>,
        #[serde(default)]
        system_notice: Option<String>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Retro QQ inline file-transfer progress card (e.g. stalled/canceled .bmp or .rar evidence).
    QqFileTransfer {
        #[serde(default)]
        contact: Option<String>,
        sender: String,
        #[serde(default)]
        is_self: bool,
        time: String,
        filename: String,
        size_label: String,
        #[serde(default)]
        progress_start: f32,
        #[serde(default = "default_transfer_end")]
        progress_end: f32,
        #[serde(default)]
        status_text: Option<String>,
        #[serde(default)]
        status_error: bool,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_transfer_dur")]
        duration: f32,
    },
    /// Protagonist typing into AI or QQ input box with automatic dictionary-driven Pinyin IME candidate bar!
    UserType {
        /// Target window: "ai" | "qq"
        #[serde(default = "default_ai_target")]
        target: String,
        text: String,
        /// Automatic dictionary IME mode: `auto` (default, triggers IME whenever text has Chinese) | `always` | `off`.
        #[serde(default)]
        ime: crate::events::ImeMode,
        /// Optional Pinyin pre-edit string override shown inside floating IME candidate box.
        #[serde(default)]
        ime_pinyin: Option<String>,
        /// Optional IME candidate choices override (e.g. ["1.省城", "2.省", "3.生", "4.声"]).
        #[serde(default)]
        ime_choices: Vec<String>,
        /// Optional emotional/hesitant draft typed first, paused, then backspaced before typing `text`.
        #[serde(default)]
        hesitate_delete: Option<String>,
        /// Whether pressing Enter sends the message into the chat stream at the end (default true).
        #[serde(default = "default_true")]
        send: bool,
        /// Optional attachment chips displayed above the sent AI user bubble (pasted text / photos).
        #[serde(default)]
        attachments: Vec<AiUserAttachment>,
        /// Mutate chat history silently without emitting clips (used for seamless cross-chapter seeding).
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default)]
        duration: Option<f32>,
    },
    /// Deterministic typing event: automatically looks up Chinese pinyin in the built-in dictionary
    /// and pops up the OS-appropriate IME candidate bar without requiring manual pinyin annotations.
    Typing {
        /// Target window: "ai" | "qq"
        #[serde(default = "default_ai_target")]
        target: String,
        text: String,
        #[serde(default)]
        ime: crate::events::ImeMode,
        #[serde(default)]
        hesitate_delete: Option<String>,
        /// Optional word substring to inject a natural 1-key typo + backspace fix.
        #[serde(default)]
        typo_word: Option<String>,
        #[serde(default = "default_true")]
        send: bool,
        #[serde(default)]
        attachments: Vec<AiUserAttachment>,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default)]
        duration: Option<f32>,
    },
    /// Deterministic AI response / tool-call event (`text_reply` | `tool_call` | `deep_think`).
    AiEvent {
        #[serde(flatten)]
        payload: crate::events::AiEventPayload,
        #[serde(default)]
        processing_status: Option<String>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        voiceover: Option<String>,
        #[serde(default)]
        audio_file: Option<PathBuf>,
        #[serde(default)]
        audio_broadcast: bool,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default)]
        duration: Option<f32>,
    },
    /// Edit the persistent AI draft. A camera pan runs before (and outside)
    /// `duration`; use `ops: []` to hold the current draft without typing.
    InputEdit {
        #[serde(default = "default_ai_target")]
        target: String,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        duration: f32,
        ops: Vec<InputEditOp>,
    },
    /// AI thinking timer + live tool execution cards turning into green checkmarks or red alerts.
    AiThink {
        #[serde(default = "default_think_sec")]
        seconds: f32,
        /// Optional vertical-hairline reasoning lines (normal-mode deep thinking stream).
        #[serde(default)]
        thoughts: Vec<String>,
        /// Optional collapsed header summary once thinking completes (e.g. "核验了营业执照与合影细节").
        #[serde(default)]
        summary: Option<String>,
        /// Optional Agent top-bar status pill under the rainbow star (e.g. "正在处理").
        #[serde(default)]
        processing_status: Option<String>,
        #[serde(default)]
        tools: Vec<AiToolCall>,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
    },
    /// AI streaming reply message with optional segmented Agent bubbles & rich evidence card.
    AiReply {
        text: String,
        /// Optional explicit multi-bubble segments (defaults to splitting `text` on blank lines `\n\n`).
        #[serde(default)]
        segments: Vec<String>,
        #[serde(default)]
        card: Option<AiEvidenceCard>,
        /// Optional proactive Agent alert header (e.g. "刚刚 · 后台监测触发").
        #[serde(default)]
        proactive_badge: Option<String>,
        /// Optional update to top-bar processing status pill (`Some("")` clears it).
        #[serde(default)]
        processing_status: Option<String>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        voiceover: Option<String>,
        #[serde(default)]
        audio_file: Option<PathBuf>,
        #[serde(default)]
        audio_broadcast: bool,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default)]
        duration: Option<f32>,
    },
    /// XP File Explorer folder grid or embedded photo/video/3D viewer.
    ExplorerOpen {
        #[serde(default = "default_explorer_title")]
        title: String,
        #[serde(default = "default_explorer_addr")]
        address: String,
        #[serde(default)]
        items: Vec<ExplorerItem>,
        #[serde(default)]
        preview_image: Option<PathBuf>,
        #[serde(default)]
        preview_video: Option<PathBuf>,
        #[serde(default)]
        scene_3d: Option<Screenlife3dScene>,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Retro IE 6.0 web page (2008 Chinese portal news list or Tieba missing-person forum post).
    BrowserOpen {
        url: String,
        #[serde(default = "default_browser_title")]
        page_title: String,
        #[serde(default = "default_site_header")]
        site_header: String,
        #[serde(default)]
        nav_tabs: Vec<String>,
        #[serde(default)]
        section_title: Option<String>,
        #[serde(default)]
        headlines: Vec<String>,
        /// Optional 0-based headline indices to highlight in amber/crimson emphasis.
        #[serde(default)]
        highlight_headlines: Vec<usize>,
        /// Optional top-of-article alert/archive notice box (e.g. deleted post / proxy IP stamp).
        #[serde(default)]
        alert_banner: Option<String>,
        #[serde(default)]
        post_title: Option<String>,
        #[serde(default)]
        post_meta: Option<String>,
        #[serde(default)]
        post_body: Option<String>,
        /// Optional structured Tieba/BBS floor replies rendered natively below the post body.
        #[serde(default)]
        replies: Vec<BrowserReply>,
        /// Progressively reveal `replies` floor-by-floor across the clip duration.
        #[serde(default)]
        reveal_replies: bool,
        #[serde(default)]
        post_image: Option<PathBuf>,
        /// Optional 2008 municipal traffic-camera live snapshot page inside IE 6.0.
        #[serde(default)]
        traffic_cam: Option<TrafficCamPage>,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        voiceover: Option<String>,
        #[serde(default)]
        audio_file: Option<PathBuf>,
        #[serde(default)]
        audio_broadcast: bool,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Black CMD / reverse-engineering terminal with optional high-contrast red trojan/sandbox alert card.
    TerminalAlert {
        #[serde(default = "default_term_title")]
        title: String,
        command: String,
        #[serde(default)]
        logs: Vec<String>,
        #[serde(default)]
        alert_title: Option<String>,
        #[serde(default)]
        alert_body: Option<String>,
        #[serde(default)]
        alert_detail: Option<String>,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Full-screen real-world flashback / surveillance video / DV footage cutaway, then returns to desktop.
    Cutaway {
        #[serde(default)]
        media: Option<PathBuf>,
        #[serde(default)]
        video: Option<PathBuf>,
        #[serde(default)]
        scene_3d: Option<Screenlife3dScene>,
        #[serde(default)]
        caption: Option<String>,
        #[serde(default)]
        voiceover: Option<String>,
        #[serde(default)]
        audio_file: Option<PathBuf>,
        #[serde(default)]
        audio_broadcast: bool,
        #[serde(default)]
        vhs_look: bool,
        #[serde(default = "default_cutaway_dur")]
        duration: f32,
    },
    /// Declarative 2008 Sogou Pinyin typing sugar: expands phrases into progressive syllables,
    /// dynamic candidates, optional typo+backspace correction, Space commits, punctuation, and Enter send.
    SogouType {
        #[serde(default = "default_qq_target")]
        target: String,
        phrases: Vec<SogouPhrase>,
        #[serde(default)]
        punct: Option<String>,
        #[serde(default = "default_true")]
        send: bool,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default)]
        duration: Option<f32>,
    },
    /// Classic 2008 QQ Window Nudge ("窗口抖动"): focuses QQ, shakes the window, inserts notice, plays buzz.
    QqNudge {
        #[serde(default)]
        contact: Option<String>,
        sender: String,
        time: String,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_short_dur")]
        duration: f32,
    },
    /// Authentic Windows XP Notepad (`记事本`) window with classic menus and plain-text document lines.
    NotepadOpen {
        #[serde(default = "default_notepad_title")]
        title: String,
        /// Optional file name in the currently focused Explorer folder to double-click before opening.
        #[serde(default)]
        from_file: Option<String>,
        #[serde(default)]
        lines: Vec<String>,
        #[serde(default)]
        highlight_line: Option<usize>,
        /// Additional 0-based line indices highlighted in warm yellow marker.
        #[serde(default)]
        highlight_lines: Vec<usize>,
        /// 0-based line indices highlighted in urgent red alert tint + crimson bold text.
        #[serde(default)]
        alert_lines: Vec<usize>,
        /// Progressively reveal/type lines inside Notepad across the clip duration.
        #[serde(default)]
        typewriter: bool,
        /// Optional 0-based line index displaying a text editing caret at line end.
        #[serde(default)]
        cursor_line: Option<usize>,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Independent Windows XP Picture and Fax Viewer (`Windows 图片和传真查看器`) window
    /// that preserves any underlying Explorer folder window on the taskbar.
    ViewerOpen {
        #[serde(default = "default_viewer_title")]
        title: String,
        /// Optional file name in the currently focused Explorer folder to double-click before opening.
        #[serde(default)]
        from_file: Option<String>,
        image: PathBuf,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Authentic 2008 Storm Player (`暴风影音`) metallic dark-blue/silver video & media player window.
    PlayerOpen {
        #[serde(default = "default_player_title")]
        title: String,
        /// Optional file name in the currently focused Explorer folder to double-click before opening.
        #[serde(default)]
        from_file: Option<String>,
        #[serde(default)]
        media: Option<PathBuf>,
        #[serde(default)]
        video: Option<PathBuf>,
        #[serde(default = "default_player_timecode")]
        timecode: String,
        #[serde(default = "default_player_progress")]
        progress: f32,
        #[serde(default = "default_true")]
        playing: bool,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Standalone smooth camera pan/zoom or pull-back to full desktop overview.
    CameraMove {
        camera: CameraDirective,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        voiceover: Option<String>,
        #[serde(default)]
        audio_file: Option<PathBuf>,
        #[serde(default)]
        audio_broadcast: bool,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default = "default_short_dur")]
        duration: f32,
    },
    /// Built-in Mail client (Outlook Express on XP / Apple Mail on macOS Aqua).
    MailOpen {
        #[serde(default = "default_mail_title")]
        title: String,
        #[serde(default)]
        inbox: Vec<MailInboxItem>,
        #[serde(default)]
        selected_index: usize,
        from: String,
        subject: String,
        #[serde(default)]
        date: String,
        body: String,
        #[serde(default)]
        attachment: Option<String>,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Built-in Music Player (千千静听 on XP / Classic iTunes on macOS Aqua).
    MusicPlayerOpen {
        #[serde(default = "default_music_title")]
        title: String,
        track_title: String,
        #[serde(default)]
        artist: String,
        #[serde(default = "default_music_timecode")]
        timecode: String,
        #[serde(default = "default_player_progress")]
        progress: f32,
        #[serde(default)]
        lyric_line: Option<String>,
        #[serde(default = "default_true")]
        playing: bool,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Built-in Notes / Sticky Note window (Yellow Legal Pad on macOS Aqua / Sticky Note on XP).
    NotesOpen {
        #[serde(default = "default_notes_title")]
        title: String,
        #[serde(default)]
        date_label: Option<String>,
        lines: Vec<String>,
        #[serde(default)]
        highlight_line: Option<usize>,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Built-in Modern Desktop Chat window (WeChat / macOS iMessage).
    ChatAppOpen {
        /// `"wechat"` | `"imessage"` (defaults to iMessage on macOS Aqua, WeChat on XP).
        #[serde(default)]
        style: String,
        contact: String,
        messages: Vec<ChatMessageItem>,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_step_dur")]
        duration: f32,
    },
    /// Dynamically switch the active AI window's model & thinking effort mid-chapter
    /// (e.g. silent security routing from `"氖 高"` to `"氦 中"`).
    SetAiModel {
        model: String,
        #[serde(default)]
        processing_status: Option<String>,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_short_dur")]
        duration: f32,
    },
    /// Full-screen pure-typography intertitle / time-jump / silence beat (zero external images).
    /// Preferred over image `cutaway` for AI time-travel transitions, chapter cards, and dramatic text beats.
    TextCard {
        #[serde(default)]
        kicker: Option<String>,
        headline: String,
        #[serde(default)]
        subline: Option<String>,
        /// Optional time-jump banner (`from ──▶ to`) rendered in high-contrast monospace.
        #[serde(default)]
        time_jump: Option<TimeJumpSpec>,
        #[serde(default)]
        theme: TextCardTheme,
        #[serde(default = "default_true")]
        typewriter: bool,
        /// Mute background beds and omit impact stinger for dead-air textual tension.
        #[serde(default)]
        silence: bool,
        #[serde(default)]
        accent_red: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default = "default_text_card_dur")]
        duration: f32,
    },
    /// Native 2008 Spreadsheet / Structured Ledger & Evidence Table Window (`table`).
    /// Replaces PNG-drawn tables, financial ledgers, call logs, and timeline cross-checks.
    TableOpen {
        #[serde(default = "default_table_title")]
        title: String,
        /// Optional file name in the currently focused Explorer folder to double-click before opening.
        #[serde(default)]
        from_file: Option<String>,
        #[serde(default = "default_sheet_name")]
        sheet_name: String,
        columns: Vec<String>,
        /// Optional relative column width weights (auto-balanced when omitted).
        #[serde(default)]
        col_widths: Vec<f32>,
        #[serde(default)]
        rows: Vec<Vec<String>>,
        /// 0-based row indices highlighted in warm yellow.
        #[serde(default)]
        highlight_rows: Vec<usize>,
        /// 0-based row indices highlighted in urgent red alert tint + crimson bold ink.
        #[serde(default)]
        alert_rows: Vec<usize>,
        /// Progressively reveal table rows top-to-bottom across the clip.
        #[serde(default)]
        reveal_rows: bool,
        #[serde(default)]
        footer_note: Option<String>,
        #[serde(default)]
        rect: Option<NormRect>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        instant: bool,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default)]
        camera: Option<CameraDirective>,
        #[serde(default = "default_table_dur")]
        duration: f32,
    },
    /// Pure-text 2008 Mobile Phone SMS / Mobile QQ screen (zero PNG background needed).
    /// Replaces static PIL-drawn phone screenshots with crisp progressive message arrival.
    PhoneChat {
        #[serde(default)]
        style: PhoneChatStyle,
        #[serde(default = "default_phone_carrier")]
        carrier: String,
        #[serde(default = "default_phone_time")]
        time: String,
        contact: String,
        #[serde(default)]
        status_line: Option<String>,
        messages: Vec<PhoneChatMessage>,
        #[serde(default = "default_true")]
        reveal_messages: bool,
        #[serde(default)]
        caption: Option<String>,
        #[serde(default)]
        clock: Option<String>,
        #[serde(default = "default_phone_dur")]
        duration: f32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextCardTheme {
    #[default]
    Dark,
    Paper,
    Terminal,
    Crimson,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TimeJumpSpec {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhoneChatStyle {
    #[default]
    #[serde(rename = "mobile_qq_2008", alias = "mobile_qq2008")]
    MobileQq2008,
    NokiaSms,
    SmsDark,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PhoneChatMessage {
    #[serde(default)]
    pub sender: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
    pub text: String,
    #[serde(default)]
    pub is_self: bool,
    #[serde(default)]
    pub alert: bool,
    #[serde(default)]
    pub system_notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct BrowserReply {
    #[serde(default)]
    pub floor: Option<String>,
    pub author: String,
    #[serde(default)]
    pub meta: Option<String>,
    pub body: String,
    #[serde(default)]
    pub alert: bool,
}

fn default_text_card_dur() -> f32 {
    4.2
}
fn default_table_title() -> String {
    "核查记录.xls - Microsoft Excel".into()
}
fn default_sheet_name() -> String {
    "Sheet1".into()
}
fn default_table_dur() -> f32 {
    5.5
}
fn default_phone_carrier() -> String {
    "中国移动 · EDGE".into()
}
fn default_phone_time() -> String {
    "02:18".into()
}
fn default_phone_dur() -> f32 {
    6.5
}

fn default_mail_title() -> String {
    "收件箱 — 邮件".into()
}
fn default_music_title() -> String {
    "iTunes / 千千静听".into()
}
fn default_music_timecode() -> String {
    "01:24 / 03:48".into()
}
fn default_notes_title() -> String {
    "备忘录".into()
}

fn default_step_dur() -> f32 {
    2.6
}
fn default_short_dur() -> f32 {
    1.2
}
fn default_transfer_dur() -> f32 {
    3.0
}
fn default_transfer_end() -> f32 {
    0.84
}
fn default_toast_title() -> String {
    "QQ 提示".into()
}
fn default_ai_target() -> String {
    "ai".into()
}
fn default_qq_target() -> String {
    "qq".into()
}
fn default_notepad_title() -> String {
    "冲印记录.txt - 记事本".into()
}
fn default_viewer_title() -> String {
    "最后一张底片.jpg".into()
}
fn default_player_title() -> String {
    "站台录像.avi - 暴风影音".into()
}
fn default_player_timecode() -> String {
    "00:14 / 01:08".into()
}
fn default_player_progress() -> f32 {
    0.26
}
fn default_think_sec() -> f32 {
    2.2
}
fn default_explorer_title() -> String {
    "我的图片".into()
}
fn default_explorer_addr() -> String {
    "C:\\Documents and Settings\\User\\My Documents\\证据资料".into()
}
fn default_browser_title() -> String {
    "江城晚报 - 社会新闻 - Microsoft Internet Explorer".into()
}
fn default_site_header() -> String {
    "江城新闻网".into()
}
fn default_term_title() -> String {
    "Gemini Agent - 安全沙盒分析结果".into()
}
fn default_cutaway_dur() -> f32 {
    3.2
}
