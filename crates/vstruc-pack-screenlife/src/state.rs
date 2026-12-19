use crate::schema::{
    AiEvidenceCard, AiToolCall, CameraDirective, CameraFocusAnchor, DesktopConfig, ExplorerItem,
    ToastApp,
};
use std::path::PathBuf;
use vstruc_core::NormRect;

#[derive(Debug, Clone)]
pub enum AiEntry {
    UserMessage {
        text: String,
        timestamp: Option<String>,
    },
    AssistantThink {
        seconds: f32,
        tools: Vec<AiToolCall>,
        active: bool,
    },
    AssistantReply {
        segments: Vec<String>,
        card: Option<AiEvidenceCard>,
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

#[derive(Debug, Clone)]
pub struct ToastState {
    pub app: ToastApp,
    pub title: String,
    pub sender: String,
    pub body: String,
    pub animate_in: bool,
}

#[derive(Debug, Clone)]
pub struct AiWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub greeting: String,
    pub entries: Vec<AiEntry>,
}

#[derive(Debug, Clone)]
pub struct QqWindowState {
    pub open: bool,
    pub rect: NormRect,
    pub contact: String,
    pub signature: String,
    pub entries: Vec<QqEntry>,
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
    pub post_title: Option<String>,
    pub post_meta: Option<String>,
    pub post_body: Option<String>,
    pub post_image: Option<PathBuf>,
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
pub struct DesktopState {
    pub config: DesktopConfig,
    /// Resolved procedural or custom desktop wallpaper PNG path for high-zoom photographic crispness.
    pub resolved_wallpaper: Option<PathBuf>,
    pub clock: String,
    pub last_ai_stamp_clock: Option<String>,
    /// Ordered from back to front (last item is top-most focused window).
    pub z_order: Vec<String>,
    pub ai: AiWindowState,
    pub qq: QqWindowState,
    pub explorer: ExplorerWindowState,
    pub browser: BrowserWindowState,
    pub terminal: TerminalWindowState,
    pub toast: Option<ToastState>,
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
            config,
            resolved_wallpaper: None,
            clock: clock_start,
            last_ai_stamp_clock: None,
            z_order: Vec::new(),
            ai: AiWindowState {
                open: false,
                rect: NormRect::new(0.086, 0.024, 0.392, 0.896),
                greeting,
                entries: Vec::new(),
            },
            qq: QqWindowState {
                open: false,
                rect: NormRect::new(0.490, 0.048, 0.456, 0.848),
                contact: "联系人".into(),
                signature: "在线".into(),
                entries: Vec::new(),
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
                post_title: None,
                post_meta: None,
                post_body: None,
                post_image: None,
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
            toast: None,
            cursor_x: 0.72,
            cursor_y: 0.54,
            cam_cx: 0.5,
            cam_cy: 0.5,
            cam_zoom: 1.0,
        }
    }

    pub fn focus(&mut self, win: &str) {
        self.z_order.retain(|w| w != win);
        self.z_order.push(win.to_string());
    }

    pub fn close(&mut self, win: &str) {
        match win {
            "ai" => self.ai.open = false,
            "qq" => self.qq.open = false,
            "explorer" => self.explorer.open = false,
            "browser" => self.browser.open = false,
            "terminal" => self.terminal.open = false,
            "toast" => self.toast = None,
            _ => {}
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
            "qq" => 1.72,
            "terminal" => 1.65,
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
        tabs
    }

    pub fn clear_animations(&mut self) {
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
        if let Some(t) = &mut self.toast {
            t.animate_in = false;
        }
    }
}
