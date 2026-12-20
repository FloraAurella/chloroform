use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use vstruc_core::{AudioBed, NormRect, TimelineAudioTrack};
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AiSkin {
    #[default]
    #[serde(alias = "claude")]
    Gemini,
    ChatGpt,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DesktopConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xp_assets: Option<XpAssets>,
    #[serde(default)]
    pub os: DesktopOs,
    /// Optional custom wallpaper image path (defaults to procedural photographic XP Bliss meadow).
    #[serde(default)]
    pub wallpaper: Option<PathBuf>,
    #[serde(default)]
    pub ai_skin: AiSkin,
    #[serde(default = "default_ai_name")]
    pub ai_name: String,
    #[serde(default = "default_ai_model")]
    pub ai_model: String,
    #[serde(default = "default_user_name")]
    pub user_name: String,
    /// Expand Gemini left sidebar with navigation labels & history list (best for wide window shots).
    #[serde(default)]
    pub ai_sidebar_expanded: bool,
    /// Optional subtle pill chip shown under the Gemini welcome greeting.
    #[serde(default)]
    pub ai_welcome_chip: Option<String>,
    /// Optional subtle top-right creator/archive watermark (omitted by default).
    #[serde(default)]
    pub watermark: Option<String>,
    /// Optional subtle 2008 17" LCD monitor sheen (gentle vignette & faint pixel grid).
    #[serde(default)]
    pub monitor_look: bool,
    #[serde(default = "default_icons")]
    pub icons: Vec<String>,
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
fn default_icons() -> Vec<String> {
    vec![
        "我的文档".into(),
        "我的电脑".into(),
        "回收站".into(),
        "Internet Explorer".into(),
        "腾讯QQ".into(),
        "暴风影音".into(),
        "Microsoft Word".into(),
    ]
}

impl Default for DesktopConfig {
    fn default() -> Self {
        Self {
            os: DesktopOs::XpBliss,
            xp_assets: None,
            wallpaper: None,
            ai_skin: AiSkin::Gemini,
            ai_name: default_ai_name(),
            ai_model: default_ai_model(),
            user_name: default_user_name(),
            ai_sidebar_expanded: false,
            ai_welcome_chip: None,
            watermark: None,
            monitor_look: false,
            icons: default_icons(),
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
        text: String,
        #[serde(default)]
        system_notice: Option<String>,
        #[serde(default)]
        subtitle: Option<String>,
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
    /// Protagonist typing into AI or QQ input box with optional Pinyin IME candidate bar & hesitate-delete beat!
    UserType {
        /// Target window: "ai" | "qq"
        #[serde(default = "default_ai_target")]
        target: String,
        text: String,
        /// Optional Pinyin pre-edit string shown inside floating IME candidate box (e.g. "sheng'che").
        #[serde(default)]
        ime_pinyin: Option<String>,
        /// Optional IME candidate choices (e.g. ["1.省城", "2.省", "3.生", "4.声"]).
        #[serde(default)]
        ime_choices: Vec<String>,
        /// Optional emotional/hesitant draft typed first, paused, then backspaced before typing `text`.
        #[serde(default)]
        hesitate_delete: Option<String>,
        /// Whether pressing Enter sends the message into the chat stream at the end (default true).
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
        #[serde(default)]
        tools: Vec<AiToolCall>,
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
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        voiceover: Option<String>,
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
        #[serde(default)]
        post_title: Option<String>,
        #[serde(default)]
        post_meta: Option<String>,
        #[serde(default)]
        post_body: Option<String>,
        #[serde(default)]
        post_image: Option<PathBuf>,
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
        clock: Option<String>,
        #[serde(default = "default_short_dur")]
        duration: f32,
    },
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
