use super::*;
use crate::XpProp;
use anyhow::{ensure, Context, Result};
use vstruc_core::CursorStyle;

#[derive(Debug, Clone, Default)]
pub(crate) struct Shell {
    pub(crate) overlay: Option<XpProp>,
    pub(super) selected: Option<usize>,
}

/// (base_name_for_matching, display_label_with_shortcut, optional_icon)
const MENU: [(&str, &str, Option<&str>); 8] = [
    ("打开", "打开(O)", Some("folder")),
    ("预览", "预览(V)", Some("photo")),
    ("发送到", "发送到(N)", Some("send")),
    ("剪切", "剪切(T)", None),
    ("复制", "复制(C)", None),
    ("删除", "删除(D)", None),
    ("重命名", "重命名(M)", None),
    ("属性", "属性(R)", None),
];

const START: [(&str, &str); 12] = [
    ("Internet Explorer", "browser"),
    ("电子邮件", "mail"),
    ("腾讯QQ", "qq"),
    ("暴风影音", "player"),
    ("Microsoft Word", "word"),
    ("命令提示符", "terminal"),
    ("我的文档", "documents"),
    ("我的图片", "photo"),
    ("我的电脑", "computer"),
    ("网上邻居", "network"),
    ("搜索", "search"),
    ("运行...", "terminal"),
];

const START_W: f32 = 376.;
const START_H: f32 = 388.;
const MENU_W: f32 = 178.;
const MENU_H: f32 = 212.;

fn menu_row_matches(base: &str, display: &str, highlight: Option<&str>) -> bool {
    let Some(h) = highlight else { return false };
    h == base || h == display
}

fn start_button_center() -> (f32, f32) {
    (52., H + 18.)
}

fn start_item_rect(i: usize) -> (f32, f32, f32, f32) {
    let y = H - START_H;
    let x = 8. + (i / 6) as f32 * 185.;
    let ty = y + 61. + (i % 6) as f32 * 40.;
    (x, ty, 177., 39.)
}

fn start_item_center(i: usize) -> (f32, f32) {
    let (x, y, w, h) = start_item_rect(i);
    (x + w * 0.62, y + h * 0.52)
}

fn popup(cx: f32, cy: f32, w: f32, h: f32) -> (f32, f32) {
    (
        (if cx + w + 12. > 1280. {
            cx - w - 8.
        } else {
            cx + 8.
        })
        .clamp(2., 1278. - w),
        cy.clamp(2., H - h - 2.),
    )
}

fn context_pos(s: &DesktopState) -> (f32, f32) {
    let (cx, cy, _) = apps::cell(s, s.shell.selected.unwrap_or_default());
    popup(cx + 14., cy + 12., MENU_W, MENU_H)
}

fn context_item_center(s: &DesktopState, row: usize) -> (f32, f32) {
    let (x, y) = context_pos(s);
    (x + 106., y + 16. + row as f32 * 25.5)
}

fn dialog_pos(s: &DesktopState) -> (f32, f32) {
    let (x, y, w, h) = px(s.explorer.rect);
    (
        (x + w / 2. - 186.).clamp(3., 905.),
        (y + h / 2. - 182.).clamp(3., H - 372.),
    )
}

fn properties_ok_center(s: &DesktopState) -> (f32, f32) {
    let (x, y) = dialog_pos(s);
    (x + 151.5, y + 340.)
}

fn resolve_file_index(s: &DesktopState, file: Option<&String>) -> Result<usize> {
    if let Some(file) = file {
        s.explorer
            .items
            .iter()
            .position(|item| &item.name == file)
            .with_context(|| format!("file not in current folder: {file}"))
    } else {
        s.shell
            .selected
            .context("xp_shell requires file or selection")
    }
}

/// Computes the pre-click cursor target `(norm_x, norm_y)` and style BEFORE applying `prop`,
/// so the cursor visibly moves to the triggering widget and clicks before the popup/dialog appears.
pub(crate) fn preview_cursor(s: &DesktopState, prop: &XpProp) -> Result<((f32, f32), CursorStyle)> {
    let (px_pos, style) = match prop {
        XpProp::Dismiss => match &s.shell.overlay {
            Some(XpProp::Properties { .. }) => (properties_ok_center(s), CursorStyle::Arrow),
            _ => ((s.cursor_x * 1280., s.cursor_y * 720.), CursorStyle::Arrow),
        },
        XpProp::StartMenu { .. } => (start_button_center(), CursorStyle::Arrow),
        XpProp::Select { file } => {
            ensure!(
                s.explorer.open
                    && focused(s, "explorer")
                    && s.explorer.preview_image.is_none()
                    && s.explorer.preview_video.is_none(),
                "xp_shell file action requires a focused Explorer folder"
            );
            let i = resolve_file_index(s, Some(file))?;
            let (cx, cy, _) = apps::cell(s, i);
            ((cx + 8., cy + 6.), CursorStyle::Arrow)
        }
        XpProp::ContextMenu { file, .. } => {
            ensure!(
                s.explorer.open
                    && focused(s, "explorer")
                    && s.explorer.preview_image.is_none()
                    && s.explorer.preview_video.is_none(),
                "xp_shell file action requires a focused Explorer folder"
            );
            let i = resolve_file_index(s, file.as_ref())?;
            let (cx, cy, _) = apps::cell(s, i);
            ((cx + 14., cy + 12.), CursorStyle::Arrow)
        }
        XpProp::Properties { file, .. } => {
            ensure!(
                s.explorer.open
                    && focused(s, "explorer")
                    && s.explorer.preview_image.is_none()
                    && s.explorer.preview_video.is_none(),
                "xp_shell file action requires a focused Explorer folder"
            );
            if matches!(s.shell.overlay, Some(XpProp::ContextMenu { .. })) {
                (context_item_center(s, 7), CursorStyle::Arrow)
            } else {
                let i = resolve_file_index(s, file.as_ref())?;
                let (cx, cy, _) = apps::cell(s, i);
                ((cx + 14., cy + 12.), CursorStyle::Arrow)
            }
        }
    };
    Ok((
        (
            px_pos.0.clamp(0., 1279.) / 1280.,
            px_pos.1.clamp(0., 719.) / 720.,
        ),
        style,
    ))
}

pub(crate) fn apply(s: &mut DesktopState, prop: &XpProp) -> Result<(f32, f32)> {
    let mut shell = Shell::default();
    let mut pos = (s.cursor_x * 1280., s.cursor_y * 720.);
    match prop {
        XpProp::Dismiss => {}
        XpProp::StartMenu { highlight } => {
            shell.overlay = Some(prop.clone());
            pos = start_button_center();
            if let Some(i) = START
                .iter()
                .position(|(n, _)| Some(*n) == highlight.as_deref())
            {
                pos = start_item_center(i);
            }
        }
        _ => {
            ensure!(
                s.explorer.open
                    && focused(s, "explorer")
                    && s.explorer.preview_image.is_none()
                    && s.explorer.preview_video.is_none(),
                "xp_shell file action requires a focused Explorer folder"
            );
            let file = match prop {
                XpProp::Select { file } => Some(file),
                XpProp::ContextMenu { file, .. } | XpProp::Properties { file, .. } => file.as_ref(),
                _ => None,
            };
            let i = resolve_file_index(s, file)?;
            shell.selected = Some(i);
            s.shell.selected = Some(i);
            let (cx, cy, _) = apps::cell(s, i);
            pos = (cx + 14., cy + 12.);
            if !matches!(prop, XpProp::Select { .. }) {
                shell.overlay = Some(prop.clone())
            }
            if let XpProp::ContextMenu { highlight, .. } = prop {
                if let Some(row) = MENU
                    .iter()
                    .position(|(base, disp, _)| menu_row_matches(base, disp, highlight.as_deref()))
                {
                    pos = context_item_center(s, row);
                }
            }
            if matches!(prop, XpProp::Properties { .. }) {
                pos = properties_ok_center(s);
            }
        }
    }
    s.shell = shell;
    Ok((pos.0.clamp(0., 1279.) / 1280., pos.1.clamp(0., 719.) / 720.))
}

fn taskbar_tab_layout(tab_count: usize) -> (f32, f32) {
    let n = tab_count.max(1) as f32;
    let step = (808. / n).min(164.).max(92.);
    (step - 2., step)
}

/// Returns exact normalized center `(x, y)` of the given window's taskbar button.
pub(crate) fn taskbar_tab_center(s: &DesktopState, win_id: &str) -> Option<(f32, f32)> {
    let tabs = s.open_taskbar_tabs();
    let idx = tabs.iter().position(|(id, _)| id == win_id)?;
    let (tab_w, step) = taskbar_tab_layout(tabs.len());
    let x = 206. + idx as f32 * step + tab_w * 0.5;
    let y = H + 18.;
    Some((x / 1280., y / 720.))
}

pub(crate) fn bar(s: &DesktopState, tc: &mut TextCompiler, l: &mut Vec<Layer>) {
    let mut u = Ui { s, tc, l };
    let classic = u.classic();
    let open = matches!(s.shell.overlay, Some(XpProp::StartMenu { .. }));
    if classic {
        u.fill(0., H, 1280., 36., 0xd4d0c8);
        u.fill(0., H + 1., 1280., 1., WHITE);
        u.bevel(3., H + 4., 95., 29., open);
        u.bevel(1082., H + 4., 195., 29., true)
    } else {
        u.svg(
            0.,
            H,
            1280.,
            36.,
            r##"<defs><linearGradient id="bar" x2="0" y2="1"><stop stop-color="#15479a"/><stop offset=".09" stop-color="#6097fa"/><stop offset=".19" stop-color="#326fe3"/><stop offset=".68" stop-color="#235bd8"/><stop offset=".9" stop-color="#1c54c7"/><stop offset="1" stop-color="#113785"/></linearGradient><linearGradient id="tray" x2="0" y2="1"><stop stop-color="#78ddff"/><stop offset=".16" stop-color="#149ae6"/><stop offset=".82" stop-color="#0e8de3"/><stop offset="1" stop-color="#0969ba"/></linearGradient><linearGradient id="start" x2="0" y2="1"><stop stop-color="#235e20"/><stop offset=".12" stop-color="#88d883"/><stop offset=".36" stop-color="#48ad48"/><stop offset=".75" stop-color="#379638"/><stop offset="1" stop-color="#157023"/></linearGradient></defs><rect width="1280" height="36" fill="url(#bar)"/><path d="M1082 1H1280V36H1082Z" fill="url(#tray)"/><path d="M1081 2V35" stroke="#053fb1" stroke-width="2"/><path d="M1083 4V33" stroke="#34cefb"/><path d="M0 0H92Q104 2 104 18Q104 36 92 36H0Z" fill="url(#start)" stroke="#1b6b23"/><path d="M4 4H90Q99 4 100 16" fill="none" stroke="#cff5bf" opacity=".6"/>"##,
        );
        if open {
            // Exact contoured pressed overlay matching the Start button curve (zero overflow onto taskbar)
            u.svg(
                0.,
                H,
                104.,
                36.,
                r##"<path d="M0 0H92Q104 2 104 18Q104 36 92 36H0Z" fill="#003210" opacity=".32"/>"##,
            )
        }
    }
    let ink = if classic { INK } else { WHITE };
    u.art("start", 8., H + 4., 28.);
    u.l.push(simple_text(
        "开始",
        rect(40., H + 5., 52., 29.),
        18.,
        rgb(ink),
        TextAlign::Left,
        true,
        (!classic).then_some(rgb(0x1f4f1c)),
        Some(XP_FONT),
    ));
    // Authentic XP Quick Launch trio: Show Desktop, Internet Explorer, Media Player
    for (i, key) in ["show_desktop", "browser", "player"].iter().enumerate() {
        u.art(key, 114. + i as f32 * 26., H + 8., 20.)
    }
    for dy in (7..30).step_by(4) {
        u.fill(
            197.,
            H + dy as f32,
            2.,
            2.,
            if classic { 0x83807a } else { 0x86b7f8 },
        )
    }
    let tabs = s.open_taskbar_tabs();
    let (tab_w, tab_step) = taskbar_tab_layout(tabs.len());
    for (i, (id, t)) in tabs.iter().enumerate() {
        let x = 206. + i as f32 * tab_step;
        let on = focused(s, id);
        let flashing = s.flashing_window.as_deref() == Some(id.as_str()) && !on;
        if classic {
            if flashing {
                u.fill(x, H + 5., tab_w, 27., 0xd96b14);
                u.bevel(x, H + 5., tab_w, 27., false);
                u.fill(x + 2., H + 7., tab_w - 4., 23., 0xe4791d);
            } else {
                u.bevel(x, H + 5., tab_w, 27., on)
            }
        } else {
            let (a, b, c_end, edge) = if flashing {
                // Authentic Windows XP Luna bright-orange flashing alert tab!
                ("#ffcf6b", "#ef8218", "#cc5808", "#9e3e05")
            } else if on {
                ("#0d368e", "#1e50b8", "#225ac5", "#0f378c")
            } else {
                ("#72a6fb", "#3475ea", "#225ac5", "#1a49b7")
            };
            u.svg(
                x,
                H + 4.,
                tab_w,
                29.,
                &format!(
                    r##"<defs><linearGradient id="tab" x2="0" y2="1"><stop stop-color="{a}"/><stop offset=".18" stop-color="{b}"/><stop offset=".89" stop-color="{b}"/><stop offset="1" stop-color="{c_end}"/></linearGradient></defs><rect x=".5" y=".5" width="{}" height="28" rx="4" fill="url(#tab)" stroke="{edge}"/>"##,
                    tab_w - 1.
                ),
            )
        }
        if id == "ai" {
            u.l.push(ornament(
                SVG_GEMINI_SPARKLE_MINI,
                rect(x + 6., H + 9., 18., 18.),
            ))
        } else {
            let icon_k = match id.as_str() {
                "explorer" => "folder",
                "notepad" | "notes" => "text",
                "table" => "word",
                "viewer" => "photo",
                "player" | "music_player" => "player",
                "chat_app" => "qq",
                other => other,
            };
            u.art(icon_k, x + 6., H + 9., 18.)
        }
        let tab_ink = if flashing { WHITE } else { ink };
        u.label(
            t,
            x + 28.,
            H + 11.,
            (tab_w - 34.).max(32.),
            12.,
            tab_ink,
            on || flashing,
            false,
        )
    }
    // Language bar: CH + Sogou Pinyin indicator icon
    u.label("CH", 1024., H + 10., 26., 12., ink, true, true);
    u.art("sogou", 1054., H + 10., 16.);

    // Classic XP tray collapse chevron "<" button
    if !classic {
        u.svg(
            1085.,
            H + 9.,
            18.,
            18.,
            r##"<defs><linearGradient id="chv" x2="0" y2="1"><stop stop-color="#a5e6ff"/><stop offset="1" stop-color="#1982d1"/></linearGradient></defs><circle cx="9" cy="9" r="8" fill="url(#chv)" stroke="#0d5ca6"/><path d="M11 5L6.5 9L11 13" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"##,
        );
    }
    for (i, k) in ["network", "sound", "qq", "usb"].iter().enumerate() {
        let tx = 1106. + i as f32 * 23.;
        if *k == "qq" && s.flashing_window.as_deref() == Some("qq") {
            // Subtle warm amber alert halo behind tray QQ penguin when flashing
            u.svg(
                tx - 2.,
                H + 6.,
                23.,
                23.,
                r##"<rect x="1" y="1" width="21" height="21" rx="4" fill="#ffb845" opacity=".78" stroke="#ffe599"/>"##,
            );
        }
        u.art(k, tx, H + 8., 19.)
    }
    u.label(&s.clock, 1204., H + 10., 68., 13., ink, false, true);

    // Iconic 2008 Sogou Pinyin floating status bar above the bottom-right taskbar (shifts left when Toast is open)
    if !matches!(s.shell.overlay, Some(XpProp::StartMenu { .. })) {
        u.sogou_status_bar();
    }

    match &s.shell.overlay {
        Some(XpProp::StartMenu { highlight }) => u.start(highlight.as_deref()),
        Some(XpProp::ContextMenu { highlight, .. }) => u.context(highlight.as_deref()),
        Some(prop @ XpProp::Properties { .. }) => u.properties(prop),
        _ => {}
    }
}

impl Ui<'_> {
    fn sogou_status_bar(&mut self) {
        let w = 162.;
        let h = 25.;
        // Auto-avoid bottom-right Toast notification so they never overlap
        let x = if self.s.toast.is_some() { 784. } else { 1108. };
        let y = H - h - 6.;
        let c = self.classic();
        self.shadow(x, y, w, h, if c { 0. } else { 4.5 }, 68, 5., 2.);
        if c {
            self.bevel(x, y, w, h, false);
        } else {
            // Classic 2008 Sogou Pinyin 3.6/4.0 sculpted sky-blue glossy floating status bar
            self.svg(
                x,
                y,
                w,
                h,
                r##"<defs>
  <linearGradient id="sgb" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#f5faff"/>
    <stop offset="0.46" stop-color="#d8ecff"/>
    <stop offset="0.50" stop-color="#bddbfa"/>
    <stop offset="0.88" stop-color="#d7ebff"/>
    <stop offset="1" stop-color="#ebf5ff"/>
  </linearGradient>
  <linearGradient id="sg_logo_bay" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#ffffff" stop-opacity="0.78"/>
    <stop offset="1" stop-color="#cde4ff" stop-opacity="0.38"/>
  </linearGradient>
</defs>
<rect x="0.5" y="0.5" width="161" height="24" rx="4.5" fill="url(#sgb)" stroke="#447cbe" stroke-width="1"/>
<rect x="1.5" y="1.5" width="159" height="22" rx="3.5" fill="none" stroke="#ffffff" stroke-opacity="0.92" stroke-width="0.9"/>
<rect x="13" y="2.5" width="21" height="20" rx="2.5" fill="url(#sg_logo_bay)"/>
<g fill="#ffffff" opacity="0.95">
  <circle cx="6.2" cy="7.7" r="0.85"/><circle cx="9.2" cy="7.7" r="0.85"/>
  <circle cx="6.2" cy="11.2" r="0.85"/><circle cx="9.2" cy="11.2" r="0.85"/>
  <circle cx="6.2" cy="14.7" r="0.85"/><circle cx="9.2" cy="14.7" r="0.85"/>
  <circle cx="6.2" cy="18.2" r="0.85"/><circle cx="9.2" cy="18.2" r="0.85"/>
</g>
<g fill="#6493c6">
  <circle cx="5.5" cy="7.0" r="0.8"/><circle cx="8.5" cy="7.0" r="0.8"/>
  <circle cx="5.5" cy="10.5" r="0.8"/><circle cx="8.5" cy="10.5" r="0.8"/>
  <circle cx="5.5" cy="14.0" r="0.8"/><circle cx="8.5" cy="14.0" r="0.8"/>
  <circle cx="5.5" cy="17.5" r="0.8"/><circle cx="8.5" cy="17.5" r="0.8"/>
</g>
<g stroke-width="0.9">
  <path d="M35.5 4.5V20.5M58.5 4.5V20.5M81.5 4.5V20.5M106.5 4.5V20.5M133.5 4.5V20.5" stroke="#8cb5e2"/>
  <path d="M36.5 4.5V20.5M59.5 4.5V20.5M82.5 4.5V20.5M107.5 4.5V20.5M134.5 4.5V20.5" stroke="#ffffff" stroke-opacity="0.88"/>
</g>"##,
            );
        }
        // Sogou glossy 2008 "S" emblem
        self.art("sogou", x + 15.5, y + 4.5, 16.);
        // Chinese mode indicator "中" (classic Sogou navy with crisp 1px white emboss)
        self.l.push(simple_text(
            "中",
            rect(x + 37., y + 4.3, 21., 16.),
            12.5,
            rgb(0x134887),
            TextAlign::Center,
            true,
            (!c).then_some(Rgba::new(255, 255, 255, 195)),
            Some(XP_FONT),
        ));
        // Crisp 1:1 pixel-aligned 2008 Sogou status bar icons:
        // Half-width crescent moon | Chinese punct "。," | Soft keyboard | Settings wrench + menu chevron
        self.svg(
            x + 59.,
            y,
            103.,
            25.,
            r##"<defs>
  <linearGradient id="sg_moon" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0" stop-color="#5ca4ee"/>
    <stop offset="1" stop-color="#19559f"/>
  </linearGradient>
  <linearGradient id="sg_kb" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#ffffff"/>
    <stop offset="1" stop-color="#d5e7fb"/>
  </linearGradient>
  <linearGradient id="sg_wr" x1="0" y1="0" x2="1" y2="1">
    <stop offset="0" stop-color="#699fd9"/>
    <stop offset="1" stop-color="#1f589c"/>
  </linearGradient>
</defs>
<!-- Half-width crescent moon (centered around x=11.5, y=12.5) -->
<path d="M13.6 7.4A5.4 5.4 0 1 0 13.6 17.6A4.3 4.3 0 1 1 13.6 7.4Z" fill="url(#sg_moon)" stroke="#144480" stroke-width="0.65" stroke-linejoin="round"/>
<!-- Chinese punctuation 。, (centered around x=35, y=12.5) -->
<circle cx="30.6" cy="13.6" r="2.2" fill="none" stroke="#164c8e" stroke-width="1.35"/>
<circle cx="38.2" cy="12.5" r="1.45" fill="#164c8e"/>
<path d="M39.3 13.1C39.2 15.1 38.2 16.6 36.4 17.4" fill="none" stroke="#164c8e" stroke-width="1.35" stroke-linecap="round"/>
<!-- Mini soft keyboard (centered around x=61, y=12.5) -->
<rect x="53.5" y="7.5" width="15" height="10" rx="1.4" fill="url(#sg_kb)" stroke="#2c609c" stroke-width="1"/>
<g fill="#2b5f9c">
  <rect x="55.6" y="9.5" width="1.9" height="1.5" rx="0.3"/>
  <rect x="58.4" y="9.5" width="1.9" height="1.5" rx="0.3"/>
  <rect x="61.2" y="9.5" width="1.9" height="1.5" rx="0.3"/>
  <rect x="64.0" y="9.5" width="2.4" height="1.5" rx="0.3"/>
  <rect x="55.6" y="11.8" width="2.3" height="1.5" rx="0.3"/>
  <rect x="58.8" y="11.8" width="1.9" height="1.5" rx="0.3"/>
  <rect x="61.6" y="11.8" width="1.9" height="1.5" rx="0.3"/>
  <rect x="64.4" y="11.8" width="2.0" height="1.5" rx="0.3"/>
  <rect x="57.4" y="14.2" width="7.2" height="1.4" rx="0.35"/>
</g>
<!-- Classic angled Sogou settings wrench (centered around x=85, y=12.5) + menu dropdown chevron -->
<path d="M89.3 7.6C88.1 7.1 86.7 7.4 85.8 8.3C85.0 9.1 84.8 10.2 85.1 11.2L80.7 15.6C80.1 16.2 80.1 17.1 80.7 17.7C81.3 18.3 82.2 18.3 82.8 17.7L87.2 13.3C88.2 13.6 89.3 13.4 90.1 12.6C91.0 11.7 91.3 10.3 90.8 9.1L89.0 10.9L87.5 9.4Z" fill="url(#sg_wr)" stroke="#174884" stroke-width="0.7" stroke-linejoin="round"/>
<circle cx="81.9" cy="16.5" r="0.65" fill="#e6f2ff"/>
<path d="M94.2 11.2L97.8 11.2L96.0 14.0Z" fill="#235ea6"/>"##,
        );
    }

    fn start(&mut self, highlight: Option<&str>) {
        let y = H - START_H;
        let c = self.classic();
        self.shadow(
            1.,
            y,
            START_W,
            START_H,
            if c { 0. } else { 7. },
            110,
            12.,
            3.,
        );
        if c {
            self.bevel(1., y, START_W, START_H, false);
            self.fill(5., y + 4., START_W - 8., 54., 0x0a246a);
            self.fill(190., y + 60., 1., 284., 0x808080);
            self.fill(191., y + 60., 1., 284., WHITE);
            self.fill(5., y + 345., START_W - 10., 1., 0x808080);
            self.fill(5., y + 346., START_W - 10., 1., WHITE);
        } else {
            self.svg(
                1.,
                y,
                START_W,
                START_H,
                r##"<defs><linearGradient id="s" x2="0" y2="1"><stop stop-color="#6aa6fe"/><stop offset=".025" stop-color="#2167cb"/><stop offset=".15" stop-color="#4598ee"/><stop offset=".72" stop-color="#4892ea"/><stop offset="1" stop-color="#1557c4"/></linearGradient><linearGradient id="div" x2="1" y2="0"><stop stop-color="#ffffff" stop-opacity="0"/><stop offset=".5" stop-color="#b8c9e2"/><stop offset="1" stop-color="#ffffff" stop-opacity="0"/></linearGradient></defs><rect x=".5" y=".5" width="375" height="387" rx="7" fill="url(#s)" stroke="#0c408a"/><rect x="4" y="58" width="186" height="292" fill="#ffffff"/><rect x="190" y="58" width="182" height="292" fill="#d3e5fa"/><rect x="5" y="57" width="367" height="2" fill="#ff9f19"/><rect x="190" y="59" width="1" height="291" fill="#93b6e6"/><rect x="14" y="314" width="166" height="1.5" fill="url(#div)"/>"##,
            );
        }
        // User avatar frame with classic XP light-blue rim
        self.svg(
            10.,
            y + 7.,
            44.,
            44.,
            r##"<rect x=".5" y=".5" width="43" height="43" rx="4" fill="#ffffff" stroke="#b9d4f9" stroke-width="1.5"/>"##,
        );
        self.l.push(ornament(
            avatar_svg(&self.s.config.user_name),
            rect(13., y + 10., 38., 38.),
        ));
        self.l.push(simple_text(
            &self.s.config.user_name,
            rect(66., y + 17., 290., 28.),
            17.,
            rgb(WHITE),
            TextAlign::Left,
            true,
            (!c).then_some(rgb(0x123774)),
            Some(XP_FONT),
        ));
        for (i, (name, k)) in START.iter().enumerate() {
            let (x, ty, iw, ih) = start_item_rect(i);
            let on = Some(*name) == highlight;
            if on {
                self.fill(x, ty, iw, ih, if c { 0x0a246a } else { BLUE })
            }
            self.art(k, x + 4., ty + 4., 31.);
            self.label(
                name,
                x + 41.,
                ty + 11.,
                132.,
                12.,
                if on {
                    WHITE
                } else if i >= 6 && !c {
                    0x0f3673
                } else {
                    INK
                },
                i >= 6,
                false,
            );
        }
        // Classic "所有程序(P) ▶" row at bottom of left Start column
        self.label("所有程序(P)", 44., H - 64., 98., 12., INK, true, false);
        self.svg(
            150.,
            H - 61.,
            12.,
            12.,
            r##"<path d="M2 1L10 6L2 11Z" fill="#329e32"/>"##,
        );
        // Bottom action strip: Log Off (注销) + Turn Off Computer (关闭计算机)
        let foot_ink = if c { INK } else { WHITE };
        self.art("logout", 152., H - 31., 24.);
        self.label("注销(L)", 181., H - 26., 58., 12., foot_ink, false, false);
        self.art("power", 246., H - 31., 24.);
        self.label(
            "关闭计算机(U)",
            275.,
            H - 26.,
            96.,
            12.,
            foot_ink,
            false,
            false,
        );
    }

    fn context(&mut self, highlight: Option<&str>) {
        let (x, y) = context_pos(self.s);
        let c = self.classic();
        self.shadow(x, y, MENU_W, MENU_H, 0., 95, 8., 3.);
        if c {
            self.bevel(x, y, MENU_W, MENU_H, false)
        } else {
            self.fill(x, y, MENU_W, MENU_H, 0x8a867a);
            self.fill(x + 1., y + 1., MENU_W - 2., MENU_H - 2., WHITE);
            self.fill(x + 2., y + 2., MENU_W - 4., MENU_H - 4., 0xfafaf8)
        }
        for (i, (base, disp, icon_key)) in MENU.iter().enumerate() {
            let yy = y + 4. + i as f32 * 25.5;
            let on = menu_row_matches(base, disp, highlight);
            if matches!(i, 2 | 3 | 7) {
                self.fill(x + 6., yy - 1., MENU_W - 12., 1., 0xc8c5bc)
            }
            if on {
                self.fill(
                    x + 3.,
                    yy,
                    MENU_W - 6.,
                    24.,
                    if c { 0x0a246a } else { BLUE },
                )
            }
            if let Some(k) = icon_key {
                self.art(k, x + 8., yy + 4., 16.);
            }
            self.label(
                disp,
                x + 30.,
                yy + 5.,
                122.,
                12.,
                if on { WHITE } else { INK },
                i == 0,
                false,
            );
            if i == 2 {
                // Crisp XP submenu solid triangle arrow
                let tri_col = if on { "#ffffff" } else { "#101522" };
                self.svg(
                    x + MENU_W - 18.,
                    yy + 7.,
                    8.,
                    10.,
                    &format!(r##"<path d="M1 1L6 5L1 9Z" fill="{tri_col}"/>"##),
                );
            }
        }
    }

    fn properties(&mut self, prop: &XpProp) {
        let XpProp::Properties {
            file_type,
            location,
            size,
            created,
            modified,
            ..
        } = prop
        else {
            return;
        };
        let ex = &self.s.explorer;
        let item = &ex.items[self.s.shell.selected.unwrap()];
        let key = file(&item.name, item.is_video);
        let (x, y) = dialog_pos(self.s);
        let cap = filename(self.tc, &item.name, 208., 13.);
        self.chrome(
            "dialog",
            &format!("{cap} 属性"),
            key,
            rect(x, y, 372., 368.),
            true,
        );
        // Tab sheet frame
        self.fill(x + 14., y + 61., 344., 258., 0x919b9c);
        self.fill(
            x + 15.,
            y + 62.,
            342.,
            256.,
            if self.classic() { self.face() } else { WHITE },
        );
        // Authentic XP tabs: inactive "摘要" tab first, then active orange-rimmed "常规" seamlessly merged into white sheet
        self.tab("摘要", x + 76., y + 38., 58., false);
        self.tab("常规", x + 14., y + 38., 62., true);

        self.art(key, x + 28., y + 74., 38.);
        self.field(x + 84., y + 81., 254., 23.);
        let name = filename(self.tc, &item.name, 240., 12.);
        self.text(&name, x + 90., y + 86., 242.);
        for (i, (title, val)) in [
            ("文件类型", file_type.as_deref()),
            ("位置", Some(location.as_deref().unwrap_or(&ex.address))),
            ("大小", size.as_deref()),
            ("创建时间", created.as_deref()),
            ("修改时间", modified.as_deref()),
        ]
        .iter()
        .enumerate()
        {
            let yy = y + 124. + i as f32 * 29.;
            if i == 0 || i == 3 {
                self.fill(x + 26., yy - 8., 318., 1., 0xc8c6be)
            }
            self.text(&format!("{title}："), x + 28., yy, 83.);
            self.text(val.unwrap_or("—"), x + 116., yy, 224.);
        }
        // Classic XP file attributes row ("属性：☐ 只读(R)  ☐ 隐藏(H)")
        let attr_y = y + 282.;
        self.fill(x + 26., attr_y - 10., 318., 1., 0xc8c6be);
        self.text("属性：", x + 28., attr_y, 70.);
        for (bx, label) in [(x + 116., "只读(R)"), (x + 196., "隐藏(H)")] {
            self.field(bx, attr_y + 1., 13., 13.);
            self.text(label, bx + 18., attr_y, 58.);
        }
        for (i, t) in ["确定", "取消", "应用(A)"].iter().enumerate() {
            self.button(t, x + 114. + i as f32 * 82., y + 329., 75., i == 0, i == 2)
        }
    }
}

#[test]
fn menu_avoids_edges() {
    for (cx, cy) in [(0., 0.), (1270., 670.), (1279., 0.), (0., 720.)] {
        let (x, y) = popup(cx, cy, MENU_W, MENU_H);
        assert!(x >= 0. && x + MENU_W <= 1280. && y >= 0. && y + MENU_H <= H);
        if cx > 1100. {
            assert!(x + MENU_W < cx)
        }
    }
}

#[test]
fn start_and_properties_cursor_targets_stay_inside_controls() {
    let (sbx, sby) = start_button_center();
    assert!((0.0..=104.0).contains(&sbx) && (H..=720.0).contains(&sby));
    for i in 0..START.len() {
        let (rx, ry, rw, rh) = start_item_rect(i);
        let (cx, cy) = start_item_center(i);
        assert!(cx >= rx && cx <= rx + rw && cy >= ry && cy <= ry + rh);
    }
    let s = DesktopState::new(crate::DesktopConfig::default(), "19:28".into());
    let (dx, dy) = dialog_pos(&s);
    let (okx, oky) = properties_ok_center(&s);
    assert!(okx >= dx + 114. && okx <= dx + 189. && oky >= dy + 329. && oky <= dy + 352.);
}
