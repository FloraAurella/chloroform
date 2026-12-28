use crate::schema::{
    AiEvidenceCard, AiToolCall, AiUserAttachment, BrowserReply, CameraDirective, CameraFocusAnchor,
    ChatMessageItem, DesktopConfig, DesktopIconSpec, DesktopOs, ExplorerItem, MailInboxItem,
    ToastApp, TrafficCamPage,
};
use anyhow::{ensure, Result};
use std::path::PathBuf;
use unicode_segmentation::UnicodeSegmentation;
use vstruc_core::{AssetLibraryResolver, NormRect};

#[derive(Debug, Clone)]
pub enum AiEntry {
    UserMessage {
        text: String,
        timestamp: Option<String>,
        attachments: Vec<AiUserAttachment>,
    },
    AssistantThink {
        seconds: f32,
        thoughts: Vec<String>,
        summary: Option<String>,
        tools: Vec<AiToolCall>,
        active: bool,
    },
    AssistantReply {
        segments: Vec<String>,
        card: Option<AiEvidenceCard>,
        proactive_badge: Option<String>,
        animate_stream: bool,
    },
}

#[derive(Debug, Clone)]
pub enum QqEntry {
    Message {
        sender: String,
        is_self: bool,
        time: String,
        text: String,
        system_notice: Option<String>,
    },
    FileTransfer {
        sender: String,
        is_self: bool,
        time: String,
        filename: String,
        size_label: String,
        progress_start: f32,
        progress_end: f32,
        status_text: Option<String>,
        status_error: bool,
        animate: bool,
    },
}

#[derive(Debug, Clone)]
pub struct ImeOverlayState {
    pub target: String,
    pub typed_text: String,
    pub animate_typewriter: bool,
    pub pinyin: Option<String>,
    pub choices: Vec<String>,
    /// Optional start/end visibility window for IME popup.
    pub ime_vis_start: f32,
    pub ime_vis_end: f32,
}

/// One inclusive visibility range in compositor progress (`local_frame / frame_count`).
#[derive(Debug, Clone)]
pub(crate) struct InputFrame {
    pub start: f32,
    pub end: f32,
    pub ime: ImeOverlayState,
}

#[derive(Debug, Clone)]
pub(crate) struct InputTrack {
    pub frames: Vec<InputFrame>,
}

pub(crate) const AI_DRAFT_MAX_BYTES: usize = 8192;
pub(crate) const IME_MAX_BYTES: usize = 256;

#[derive(Debug, Clone, Default)]
pub(crate) struct AiDraft {
    text: String,
    pinyin: String,
    choices: Vec<String>,
    pending_attachments: Vec<AiUserAttachment>,
}

impl AiDraft {
    pub(crate) fn set_pending_attachments(&mut self, attachments: Vec<AiUserAttachment>) {
        self.pending_attachments = attachments;
    }
    pub(crate) fn overlay(&self) -> ImeOverlayState {
        self.overlay_for("ai")
    }

    pub(crate) fn overlay_for(&self, target: &str) -> ImeOverlayState {
        ImeOverlayState {
            target: target.into(),
            typed_text: self.text.clone(),
            animate_typewriter: false,
            pinyin: (!self.pinyin.is_empty()).then(|| self.pinyin.clone()),
            choices: self
                .choices
                .iter()
                .enumerate()
                .map(|(i, choice)| format!("{}.{}", i + 1, choice))
                .collect(),
            ime_vis_start: 0.0,
            ime_vis_end: 1.0,
        }
    }

    pub(crate) fn insert(&mut self, text: &str) -> Result<()> {
        // Also bound bytes: a single extended grapheme can contain many code points.
        const MAX_GRAPHEMES: usize = 512;
        ensure!(
            text.len() <= AI_DRAFT_MAX_BYTES - self.text.len(),
            "AI draft exceeds {AI_DRAFT_MAX_BYTES} bytes"
        );
        let old_len = self.text.len();
        self.text.push_str(text);
        if self.text.graphemes(true).nth(MAX_GRAPHEMES).is_some() {
            self.text.truncate(old_len);
            anyhow::bail!("AI draft exceeds {MAX_GRAPHEMES} graphemes");
        }
        Ok(())
    }

    pub(crate) fn backspace(&mut self) -> bool {
        if let Some((start, _)) = self.pinyin.grapheme_indices(true).next_back() {
            self.pinyin.truncate(start);
            // Auto-strip any trailing syllable separator "'" just like real Sogou Pinyin
            while self.pinyin.ends_with('\'') {
                self.pinyin.pop();
            }
            if self.pinyin.is_empty() {
                self.choices.clear();
            }
        } else if let Some((start, _)) = self.text.grapheme_indices(true).next_back() {
            self.text.truncate(start);
        } else {
            return false;
        }
        true
    }

    pub(crate) fn ime_key(&mut self, key: &str, choices: Option<&[String]>) -> Result<()> {
        const MAX_PINYIN_GRAPHEMES: usize = 32;
        ensure!(
            key.len() <= IME_MAX_BYTES - self.pinyin.len(),
            "IME preedit exceeds {IME_MAX_BYTES} bytes; commit or erase it first"
        );
        let old_len = self.pinyin.len();
        self.pinyin.push_str(key);
        if self
            .pinyin
            .graphemes(true)
            .nth(MAX_PINYIN_GRAPHEMES)
            .is_some()
        {
            self.pinyin.truncate(old_len);
            anyhow::bail!(
                "IME preedit exceeds {MAX_PINYIN_GRAPHEMES} graphemes; commit or erase it first"
            );
        }
        if let Some(choices) = choices {
            self.choices = choices.to_vec();
        }
        Ok(())
    }

    pub(crate) fn ime_commit(&mut self, choice: usize) -> Result<()> {
        ensure!(
            !self.pinyin.is_empty(),
            "ime_commit requires a nonempty preedit"
        );
        ensure!(
            (1..=self.choices.len()).contains(&choice),
            "ime_commit choice {choice} is out of range (1–{})",
            self.choices.len()
        );
        let text = self.choices[choice - 1].clone();
        self.insert(&text)?;
        self.pinyin.clear();
        self.choices.clear();
        Ok(())
    }

    pub(crate) fn can_send(&self) -> bool {
        !self.text.trim().is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct ToastState {
    pub app: ToastApp,
    pub title: String,
    pub sender: String,
    pub body: String,
    pub animate_in: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AiAnimPhase {
    /// Active thinking / tool-execution animation (`duration_sec` total).
    Thinking { duration_sec: f32 },
    /// Token-by-token streaming reply with soft-feathered leading edge (`duration_sec` total).
    StreamingReply { duration_sec: f32 },
}

#[derive(Debug, Clone)]
pub struct AiWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub greeting: String,
    pub processing_status: Option<String>,
    pub entries: Vec<AiEntry>,
    /// Transient per-clip animation phase for Web AI UI (thinking particle wave / token streaming).
    pub anim_phase: Option<AiAnimPhase>,
}

#[derive(Debug, Clone)]
pub struct QqWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub contact: String,
    pub signature: String,
    pub entries: Vec<QqEntry>,
    pub typing_indicator: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ExplorerWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub address: String,
    pub items: Vec<ExplorerItem>,
    pub preview_image: Option<PathBuf>,
    pub preview_video: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct BrowserWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub url: String,
    pub page_title: String,
    pub site_header: String,
    pub nav_tabs: Vec<String>,
    pub section_title: Option<String>,
    pub headlines: Vec<String>,
    pub highlight_headlines: Vec<usize>,
    pub alert_banner: Option<String>,
    pub post_title: Option<String>,
    pub post_meta: Option<String>,
    pub post_body: Option<String>,
    pub replies: Vec<BrowserReply>,
    pub reveal_replies: bool,
    pub post_image: Option<PathBuf>,
    pub traffic_cam: Option<TrafficCamPage>,
}

#[derive(Debug, Clone)]
pub struct TerminalWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub command: String,
    pub logs: Vec<String>,
    pub alert_title: Option<String>,
    pub alert_body: Option<String>,
    pub alert_detail: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NotepadWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub lines: Vec<String>,
    pub highlight_line: Option<usize>,
    pub highlight_lines: Vec<usize>,
    pub alert_lines: Vec<usize>,
    pub typewriter: bool,
    pub cursor_line: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct TableWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub sheet_name: String,
    pub columns: Vec<String>,
    pub col_widths: Vec<f32>,
    pub rows: Vec<Vec<String>>,
    pub highlight_rows: Vec<usize>,
    pub alert_rows: Vec<usize>,
    pub reveal_rows: bool,
    pub footer_note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ViewerWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub image: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PlayerWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub media: Option<PathBuf>,
    pub video: Option<PathBuf>,
    pub timecode: String,
    pub progress: f32,
    pub playing: bool,
}

#[derive(Debug, Clone)]
pub struct MailWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub inbox: Vec<MailInboxItem>,
    pub selected_index: usize,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub body: String,
    pub attachment: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MusicPlayerWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub track_title: String,
    pub artist: String,
    pub timecode: String,
    pub progress: f32,
    pub lyric_line: Option<String>,
    pub playing: bool,
}

#[derive(Debug, Clone)]
pub struct NotesWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub title: String,
    pub date_label: Option<String>,
    pub lines: Vec<String>,
    pub highlight_line: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ChatAppWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub style: String,
    pub contact: String,
    pub messages: Vec<ChatMessageItem>,
}

#[derive(Debug, Clone)]
pub struct ResolvedDesktopIcon {
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DesktopState {
    pub(crate) shell: crate::xp::Shell,
    pub config: DesktopConfig,
    /// Layered same-permission asset library resolver (Project `assets_lib/` > Workspace > Global).
    pub asset_resolver: AssetLibraryResolver,
    /// Resolved procedural or custom desktop wallpaper PNG path for high-zoom photographic crispness.
    pub resolved_wallpaper: Option<PathBuf>,
    pub clock: String,
    pub last_ai_stamp_clock: Option<String>,
    /// Ordered from back to front (last item is top-most focused window).
    pub z_order: Vec<String>,
    pub ai: AiWindowState,
    // None on the legacy-only path. An active edit can have an empty composer.
    pub(crate) ai_draft: Option<AiDraft>,
    pub(crate) qq_draft: Option<AiDraft>,
    pub qq: QqWindowState,
    pub explorer: ExplorerWindowState,
    pub browser: BrowserWindowState,
    pub terminal: TerminalWindowState,
    pub notepad: NotepadWindowState,
    pub table: TableWindowState,
    pub viewer: ViewerWindowState,
    pub player: PlayerWindowState,
    pub mail: MailWindowState,
    pub music_player: MusicPlayerWindowState,
    pub notes: NotesWindowState,
    pub chat_app: ChatAppWindowState,
    pub toast: Option<ToastState>,
    /// Optional window id flashing orange on the XP taskbar (e.g. background QQ alert).
    pub flashing_window: Option<String>,
    /// Optional temporary pixel offset `(dx, dy)` applied to QQ during a 2008 window nudge shake.
    pub qq_shake_px: (f32, f32),
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub cam_cx: f32,
    pub cam_cy: f32,
    pub cam_zoom: f32,
}

impl DesktopState {
    pub fn new(config: DesktopConfig, clock_start: String) -> Self {
        let greeting = format!("{}，晚上好！", config.user_name);
        Self {
            shell: Default::default(),
            config,
            asset_resolver: AssetLibraryResolver::default(),
            resolved_wallpaper: None,
            clock: clock_start,
            last_ai_stamp_clock: None,
            z_order: Vec::new(),
            ai: AiWindowState {
                open: false,
                rect: NormRect::new(0.086, 0.024, 0.392, 0.896),
                greeting,
                processing_status: None,
                entries: Vec::new(),
                anim_phase: None,
            },
            ai_draft: None,
            qq_draft: None,
            qq: QqWindowState {
                open: false,
                rect: NormRect::new(0.490, 0.048, 0.456, 0.848),
                contact: "联系人".into(),
                signature: "在线".into(),
                entries: Vec::new(),
                typing_indicator: None,
            },
            explorer: ExplorerWindowState {
                open: false,
                rect: NormRect::new(0.486, 0.058, 0.484, 0.820),
                title: "我的图片".into(),
                address: "C:\\Documents and Settings\\User\\My Documents".into(),
                items: Vec::new(),
                preview_image: None,
                preview_video: None,
            },
            browser: BrowserWindowState {
                open: false,
                rect: NormRect::new(0.484, 0.036, 0.492, 0.872),
                url: "http://news.jiangcheng.com.cn/society/200812/".into(),
                page_title: "江城新闻网 - Microsoft Internet Explorer".into(),
                site_header: "江城新闻网".into(),
                nav_tabs: vec![
                    "首页".into(),
                    "要闻".into(),
                    "社会".into(),
                    "本地".into(),
                    "论坛".into(),
                ],
                section_title: Some("社会新闻".into()),
                headlines: Vec::new(),
                highlight_headlines: Vec::new(),
                alert_banner: None,
                post_title: None,
                post_meta: None,
                post_body: None,
                replies: Vec::new(),
                reveal_replies: false,
                post_image: None,
                traffic_cam: None,
            },
            terminal: TerminalWindowState {
                open: false,
                rect: NormRect::new(0.454, 0.140, 0.514, 0.700),
                title: "Gemini Agent - 安全沙盒分析结果".into(),
                command: String::new(),
                logs: Vec::new(),
                alert_title: None,
                alert_body: None,
                alert_detail: None,
            },
            notepad: NotepadWindowState {
                open: false,
                rect: NormRect::new(0.42, 0.11, 0.44, 0.66),
                title: "冲印记录.txt - 记事本".into(),
                lines: Vec::new(),
                highlight_line: None,
                highlight_lines: Vec::new(),
                alert_lines: Vec::new(),
                typewriter: false,
                cursor_line: None,
            },
            table: TableWindowState {
                open: false,
                rect: NormRect::new(0.456, 0.056, 0.512, 0.824),
                title: "核查记录.xls - Microsoft Excel".into(),
                sheet_name: "Sheet1".into(),
                columns: Vec::new(),
                col_widths: Vec::new(),
                rows: Vec::new(),
                highlight_rows: Vec::new(),
                alert_rows: Vec::new(),
                reveal_rows: false,
                footer_note: None,
            },
            viewer: ViewerWindowState {
                open: false,
                rect: NormRect::new(0.24, 0.06, 0.56, 0.78),
                title: "最后一张底片.jpg".into(),
                image: None,
            },
            player: PlayerWindowState {
                open: false,
                rect: NormRect::new(0.36, 0.10, 0.52, 0.70),
                title: "站台录像.avi - 暴风影音".into(),
                media: None,
                video: None,
                timecode: "00:14 / 01:08".into(),
                progress: 0.26,
                playing: true,
            },
            mail: MailWindowState {
                open: false,
                rect: NormRect::new(0.42, 0.08, 0.52, 0.72),
                title: "收件箱 — 邮件".into(),
                inbox: Vec::new(),
                selected_index: 0,
                from: String::new(),
                subject: String::new(),
                date: String::new(),
                body: String::new(),
                attachment: None,
            },
            music_player: MusicPlayerWindowState {
                open: false,
                rect: NormRect::new(0.56, 0.14, 0.36, 0.34),
                title: "iTunes / 千千静听".into(),
                track_title: String::new(),
                artist: String::new(),
                timecode: "01:24 / 03:48".into(),
                progress: 0.35,
                lyric_line: None,
                playing: true,
            },
            notes: NotesWindowState {
                open: false,
                rect: NormRect::new(0.50, 0.12, 0.38, 0.62),
                title: "备忘录".into(),
                date_label: None,
                lines: Vec::new(),
                highlight_line: None,
            },
            chat_app: ChatAppWindowState {
                open: false,
                rect: NormRect::new(0.50, 0.08, 0.42, 0.74),
                style: String::new(),
                contact: "联系人".into(),
                messages: Vec::new(),
            },
            toast: None,
            flashing_window: None,
            qq_shake_px: (0.0, 0.0),
            cursor_x: 0.72,
            cursor_y: 0.54,
            cam_cx: 0.5,
            cam_cy: 0.5,
            cam_zoom: 1.0,
        }
    }

    pub(crate) fn ai_draft_overlay(&self) -> Option<ImeOverlayState> {
        self.ai_draft.as_ref().map(AiDraft::overlay)
    }

    pub(crate) fn qq_draft_overlay(&self) -> Option<ImeOverlayState> {
        self.qq_draft.as_ref().map(|draft| draft.overlay_for("qq"))
    }

    pub(crate) fn finish_ai_edit(&mut self) {
        if self
            .ai_draft
            .as_ref()
            .is_some_and(|draft| draft.text.is_empty() && draft.pinyin.is_empty())
        {
            self.ai_draft = None;
        }
    }

    pub(crate) fn finish_qq_edit(&mut self) {
        if self
            .qq_draft
            .as_ref()
            .is_some_and(|draft| draft.text.is_empty() && draft.pinyin.is_empty())
        {
            self.qq_draft = None;
        }
    }

    pub(crate) fn send_ai_draft(&mut self) {
        if let Some(draft) = self.ai_draft.as_mut().filter(|draft| draft.can_send()) {
            let draft = std::mem::take(draft);
            self.push_ai_user_message_with_attachments(draft.text, draft.pending_attachments);
        }
    }

    pub(crate) fn send_qq_draft(&mut self) {
        if let Some(draft) = self.qq_draft.as_mut().filter(|draft| draft.can_send()) {
            let draft = std::mem::take(draft);
            self.qq.entries.push(QqEntry::Message {
                sender: self.config.user_name.clone(),
                is_self: true,
                time: format!("{}:16", self.clock),
                text: draft.text,
                system_notice: None,
            });
        }
    }

    pub(crate) fn push_ai_user_message_with_attachments(
        &mut self,
        text: String,
        attachments: Vec<AiUserAttachment>,
    ) {
        let timestamp = if self.last_ai_stamp_clock.as_deref() == Some(self.clock.as_str()) {
            None
        } else {
            self.last_ai_stamp_clock = Some(self.clock.clone());
            Some(format!("今天 {}", self.clock))
        };
        self.ai.entries.push(AiEntry::UserMessage {
            text,
            timestamp,
            attachments,
        });
    }

    pub fn focus(&mut self, win: &str) {
        self.shell = Default::default();
        if self.flashing_window.as_deref() == Some(win) {
            self.flashing_window = None;
        }
        self.z_order.retain(|w| w != win);
        self.z_order.push(win.to_string());
    }

    pub fn close(&mut self, win: &str) {
        self.shell = Default::default();
        match win {
            "ai" => self.ai.open = false,
            "qq" => self.qq.open = false,
            "explorer" => self.explorer.open = false,
            "browser" => self.browser.open = false,
            "terminal" => self.terminal.open = false,
            "notepad" => self.notepad.open = false,
            "table" => self.table.open = false,
            "viewer" => self.viewer.open = false,
            "player" => self.player.open = false,
            "mail" => self.mail.open = false,
            "music_player" => self.music_player.open = false,
            "notes" => self.notes.open = false,
            "chat_app" => self.chat_app.open = false,
            "toast" => self.toast = None,
            _ => {}
        }
        if self.flashing_window.as_deref() == Some(win) {
            self.flashing_window = None;
        }
        self.z_order.retain(|w| w != win);
    }

    pub fn toast_rect() -> NormRect {
        NormRect::new(0.748, 0.752, 0.238, 0.176)
    }

    pub fn window_rect(&self, target: &str) -> NormRect {
        match target {
            "ai" => self.ai.rect,
            "qq" => self.qq.rect,
            "explorer" => self.explorer.rect,
            "browser" => self.browser.rect,
            "terminal" => self.terminal.rect,
            "notepad" => self.notepad.rect,
            "table" => self.table.rect,
            "viewer" => self.viewer.rect,
            "player" => self.player.rect,
            "mail" => self.mail.rect,
            "music_player" => self.music_player.rect,
            "notes" => self.notes.rect,
            "chat_app" => self.chat_app.rect,
            "toast" => Self::toast_rect(),
            _ => NormRect::FULL,
        }
    }

    /// Resolves a high-level `CameraDirective` into exact clamped `(cx, cy, zoom)` coordinates.
    pub fn resolve_camera(&self, dir: &CameraDirective) -> (f32, f32, f32) {
        let t = dir.target.to_ascii_lowercase();
        if t == "desktop" || t == "full" {
            return (0.5, 0.5, dir.zoom.unwrap_or(1.0).clamp(1.0, 4.0));
        }
        if t == "custom" {
            return (
                dir.cx.unwrap_or(0.5).clamp(0.0, 1.0),
                dir.cy.unwrap_or(0.5).clamp(0.0, 1.0),
                dir.zoom.unwrap_or(1.5).clamp(1.0, 4.0),
            );
        }
        let r = self.window_rect(&t);
        let default_zoom = match t.as_str() {
            "toast" => 2.05,
            "ai" => match dir.focus {
                CameraFocusAnchor::Input => 2.05,
                CameraFocusAnchor::Bottom => 1.88,
                _ => 1.72,
            },
            "qq" => match dir.focus {
                CameraFocusAnchor::Input => 1.82,
                _ => 1.72,
            },
            "terminal" | "notepad" | "table" | "viewer" | "player" | "mail" | "music_player"
            | "notes" | "chat_app" => 1.62,
            "explorer" | "browser" => 1.60,
            _ => 1.0,
        };
        let zoom = dir.zoom.unwrap_or(default_zoom).clamp(1.0, 4.0);
        let cx = dir.cx.unwrap_or(r.x + r.w * 0.5);
        let cy = dir.cy.unwrap_or(match dir.focus {
            CameraFocusAnchor::Top => r.y + r.h * 0.26,
            CameraFocusAnchor::Center => r.y + r.h * 0.50,
            CameraFocusAnchor::Bottom => r.y + r.h * 0.66,
            CameraFocusAnchor::Input => r.y + r.h * 0.80,
        });
        // Clamp center so viewport stays strictly inside [0..1]
        let vw = 1.0 / zoom;
        let vh = 1.0 / zoom;
        let clamped_cx = cx.clamp(vw * 0.5, (1.0 - vw * 0.5).max(vw * 0.5));
        let clamped_cy = cy.clamp(vh * 0.5, (1.0 - vh * 0.5).max(vh * 0.5));
        (clamped_cx, clamped_cy, zoom)
    }

    pub fn open_taskbar_tabs(&self) -> Vec<(String, String)> {
        let mut tabs = Vec::new();
        if self.ai.open {
            tabs.push(("ai".into(), self.config.ai_name.clone()));
        }
        if self.qq.open {
            tabs.push(("qq".into(), format!("与 {} 聊天中", self.qq.contact)));
        }
        if self.explorer.open {
            tabs.push(("explorer".into(), self.explorer.title.clone()));
        }
        if self.browser.open {
            tabs.push(("browser".into(), self.browser.site_header.clone()));
        }
        if self.terminal.open {
            tabs.push(("terminal".into(), self.terminal.title.clone()));
        }
        if self.notepad.open {
            tabs.push(("notepad".into(), self.notepad.title.clone()));
        }
        if self.table.open {
            tabs.push(("table".into(), self.table.title.clone()));
        }
        if self.viewer.open {
            tabs.push(("viewer".into(), self.viewer.title.clone()));
        }
        if self.player.open {
            tabs.push(("player".into(), self.player.title.clone()));
        }
        if self.mail.open {
            tabs.push(("mail".into(), self.mail.title.clone()));
        }
        if self.music_player.open {
            tabs.push(("music_player".into(), self.music_player.title.clone()));
        }
        if self.notes.open {
            tabs.push(("notes".into(), self.notes.title.clone()));
        }
        if self.chat_app.open {
            tabs.push(("chat_app".into(), self.chat_app.contact.clone()));
        }
        tabs
    }

    pub fn resolved_desktop_icons(&self) -> Vec<ResolvedDesktopIcon> {
        self.config
            .icons
            .iter()
            .map(|spec| match spec {
                DesktopIconSpec::Label(s) => ResolvedDesktopIcon {
                    name: s.clone(),
                    icon: None,
                },
                DesktopIconSpec::Detailed { name, icon } => ResolvedDesktopIcon {
                    name: name.clone(),
                    icon: icon.clone(),
                },
            })
            .collect()
    }

    pub fn resolved_dock_apps(&self) -> Vec<String> {
        if let Some(custom) = &self.config.dock_apps {
            return custom.clone();
        }
        let mut apps = vec!["finder".into(), "safari".into()];
        let ai_key = match self.config.ai_skin {
            crate::schema::AiSkin::Claude | crate::schema::AiSkin::ClaudeDark => "claude",
            crate::schema::AiSkin::ChatGpt | crate::schema::AiSkin::ChatGptDark => "chatgpt",
            _ => "gemini",
        };
        apps.push(ai_key.into());
        apps.extend([
            "mail".into(),
            "notes".into(),
            "music_player".into(),
            "photos".into(),
            "terminal".into(),
        ]);
        if self.config.os == DesktopOs::MacOsAqua && self.chat_app.open {
            apps.push("imessage".into());
        }
        apps
    }

    pub fn clear_animations(&mut self) {
        self.ai.anim_phase = None;
        for e in &mut self.ai.entries {
            match e {
                AiEntry::AssistantThink { active, .. } => *active = false,
                AiEntry::AssistantReply { animate_stream, .. } => *animate_stream = false,
                _ => {}
            }
        }
        for e in &mut self.qq.entries {
            if let QqEntry::FileTransfer { animate, .. } = e {
                *animate = false;
            }
        }
        self.qq.typing_indicator = None;
        self.notepad.typewriter = false;
        self.table.reveal_rows = false;
        self.browser.reveal_replies = false;
        if let Some(t) = &mut self.toast {
            t.animate_in = false;
        }
    }
}
