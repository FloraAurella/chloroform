use crate::icons::{
    avatar_svg, build_waveform_svg, desktop_icon_svg, file_icon_svg, gemini_top_scrim,
    SVG_ALERT_RED, SVG_CHATGPT_MARK, SVG_CHECK_GREEN, SVG_GEMINI_AGENT, SVG_GEMINI_CUSTOMIZE,
    SVG_GEMINI_DOWN, SVG_GEMINI_FILTER, SVG_GEMINI_GEAR, SVG_GEMINI_LIBRARY, SVG_GEMINI_MIC,
    SVG_GEMINI_MORE, SVG_GEMINI_NEW_CHAT, SVG_GEMINI_PLUS, SVG_GEMINI_REPLY_ACTIONS,
    SVG_GEMINI_SCHEDULE, SVG_GEMINI_SEARCH, SVG_GEMINI_SEND_BLUE, SVG_GEMINI_SIDEBAR_TOGGLE,
    SVG_GEMINI_SPARKLE, SVG_GEMINI_SPARKLE_MINI, SVG_GEMINI_WELCOME_GLOW, SVG_ICON_FETION,
    SVG_ICON_FOLDER, SVG_ICON_IE, SVG_ICON_QQ, SVG_ICON_TERMINAL, SVG_IE_BACK, SVG_IE_FORWARD,
    SVG_IE_HOME, SVG_IE_REFRESH, SVG_QQ_IMAGE, SVG_QQ_INVITE, SVG_QQ_NUDGE, SVG_QQ_SCISSORS,
    SVG_QQ_SENDFILE, SVG_QQ_SMILEY, SVG_QQ_SMS, SVG_QQ_VIDEO, SVG_QQ_VOICE, SVG_SEND_ARROW_DARK,
    SVG_TRAY_NET, SVG_TRAY_SPEAKER, SVG_WAVE_BADGE_DARK, SVG_WAVE_BADGE_LIGHT,
    SVG_XP_BLISS_WALLPAPER, SVG_XP_FLAG,
};
use crate::schema::{AiEvidenceCard, AiSkin, DesktopOs, ToastApp, ToolStatus};
use crate::state::{AiEntry, DesktopState, ImeOverlayState, InputTrack, QqEntry};
use vstruc_core::{CursorStyle, ImageFit, Layer, NormRect, Rgba, TextAlign, TypewriterSpec};
use vstruc_render::text::TextCompiler;

const REF_W: f32 = 1280.0;
const REF_H: f32 = 720.0;
const SCREENLIFE_SANS: &str = "cjk-sans";

pub struct FrameOverlay {
    pub ime: Option<ImeOverlayState>,
    pub cursor_move: Option<(f32, f32, f32, f32, Option<f32>)>, // (sx, sy, ex, ey, click_at)
    pub cursor_style: CursorStyle,
    pub subtitle: Option<String>,
    pub active_cam: (f32, f32, f32),
}

/// Emits the full desktop + z-ordered windows + toast + cursor + optional viewport-locked subtitle.
pub fn build_desktop_layers(
    state: &DesktopState,
    tc: &mut TextCompiler,
    overlay: &FrameOverlay,
) -> Vec<Layer> {
    desktop_layers(state, tc, overlay, None)
}

pub(crate) fn build_input_layers(
    state: &DesktopState,
    tc: &mut TextCompiler,
    overlay: &FrameOverlay,
    track: &InputTrack,
) -> Vec<Layer> {
    desktop_layers(state, tc, overlay, Some(track))
}

fn desktop_layers(
    state: &DesktopState,
    tc: &mut TextCompiler,
    overlay: &FrameOverlay,
    track: Option<&InputTrack>,
) -> Vec<Layer> {
    let mut layers = Vec::with_capacity(140);

    // 1. Desktop Wallpaper (photographic procedural fBm or user-supplied image)
    emit_wallpaper(state, &mut layers);

    // 2. Desktop Icons (left column, glossy 2000s skeuomorphic SVGs with shortcut arrows)
    let qc = state.config.xp_assets.is_some();
    if qc {
        crate::xp::desktop(state, tc, &mut layers);
    } else {
        emit_desktop_icons(state, &mut layers);
    }

    // 3. Optional subtle top-right watermark
    if let Some(wm) = &state.config.watermark {
        layers.push(simple_text(
            wm,
            NormRect::new(0.80, 0.018, 0.185, 0.035),
            12.0,
            Rgba::new(255, 255, 255, 165),
            TextAlign::Right,
            false,
            Some(Rgba::new(0, 0, 0, 140)),
            None,
        ));
    }

    // 4. Open Windows in back-to-front Z order
    for win_id in &state.z_order {
        if qc && win_id != "ai" {
            crate::xp::window(state, tc, &mut layers, win_id, overlay.ime.as_ref(), track);
            continue;
        }
        match win_id.as_str() {
            "ai" if state.ai.open => {
                emit_ai_window(state, tc, overlay.ime.as_ref(), track, &mut layers);
            }
            "qq" if state.qq.open => emit_qq_window(state, tc, overlay.ime.as_ref(), &mut layers),
            "explorer" if state.explorer.open => emit_explorer_window(state, &mut layers),
            "browser" if state.browser.open => emit_browser_window(state, tc, &mut layers),
            "terminal" if state.terminal.open => emit_terminal_window(state, tc, &mut layers),
            "notepad" | "viewer" | "player" => {
                crate::xp::window(state, tc, &mut layers, win_id, overlay.ime.as_ref(), track);
            }
            _ => {}
        }
    }

    // 5. Bottom-right notification toast (above windows, below taskbar)
    if state.toast.is_some() {
        emit_toast(state, &mut layers);
    }

    // 6. OS-specific shell, independent of wallpaper selection
    if qc {
        crate::xp::bar(state, tc, &mut layers);
    } else {
        emit_xp_taskbar(state, &mut layers);
    }

    // 7. Animated or resting OS Mouse Cursor
    if let Some((sx, sy, ex, ey, click_at)) = overlay.cursor_move {
        layers.push(Layer::Cursor {
            style: overlay.cursor_style,
            start_x: sx,
            start_y: sy,
            end_x: ex,
            end_y: ey,
            move_start: 0.05,
            move_end: 0.62,
            click_at,
            size_px: 30.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
    } else {
        layers.push(Layer::Cursor {
            style: overlay.cursor_style,
            start_x: state.cursor_x,
            start_y: state.cursor_y,
            end_x: state.cursor_x,
            end_y: state.cursor_y,
            move_start: 0.0,
            move_end: 0.01,
            click_at: None,
            size_px: 30.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
    }

    // 8. Optional cinematic bottom subtitle pinned to active camera viewport
    if let Some(sub) = &overlay.subtitle {
        if !sub.trim().is_empty() {
            emit_viewport_subtitle(sub, overlay.active_cam, &mut layers);
        }
    }

    layers
}

fn emit_wallpaper(state: &DesktopState, layers: &mut Vec<Layer>) {
    let custom_or_proc = state
        .config
        .wallpaper
        .as_ref()
        .or(state.resolved_wallpaper.as_ref());
    if let Some(wp) = custom_or_proc {
        layers.push(Layer::Image {
            path: wp.clone(),
            rect: NormRect::FULL,
            fit: ImageFit::Cover,
            opacity: 1.0,
            opacity_end: None,
            grayscale: false,
            contrast: 1.02,
            zoom_start: 1.0,
            zoom_end: 1.0,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: None,
        });
        return;
    }
    match state.config.os {
        DesktopOs::XpBliss => {
            layers.push(Layer::SvgInline {
                svg: SVG_XP_BLISS_WALLPAPER.to_string(),
                rect: NormRect::FULL,
                opacity: 1.0,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
        }
        DesktopOs::XpClassic => {
            layers.push(Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(58, 110, 165),
                border_color: None,
                border_width: 0.0,
            });
        }
        DesktopOs::DarkMonitor => {
            layers.push(Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(16, 20, 28),
                border_color: None,
                border_width: 0.0,
            });
        }
    }
}

fn emit_desktop_icons(state: &DesktopState, layers: &mut Vec<Layer>) {
    let start_y = 0.022f32;
    let step_y = 0.128f32;
    for (idx, label) in state.config.icons.iter().take(7).enumerate() {
        let y = start_y + idx as f32 * step_y;
        layers.push(Layer::SvgInline {
            svg: desktop_icon_svg(label).to_string(),
            rect: NormRect::new(0.022, y, 0.036, 0.064),
            opacity: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        layers.push(simple_text(
            label,
            NormRect::new(0.001, y + 0.065, 0.078, 0.060),
            11.2,
            Rgba::rgb(255, 255, 255),
            TextAlign::Center,
            false,
            Some(Rgba::new(0, 0, 0, 235)),
            None,
        ));
    }
}

pub(crate) fn ornament(svg: impl Into<String>, rect: NormRect) -> Layer {
    Layer::SvgInline {
        svg: svg.into(),
        rect,
        opacity: 1.0,
        clip_rect: None,
        scroll_y_start: 0.,
        scroll_y_end: 0.,
        visible_start: 0.,
        visible_end: 1.,
    }
}

// All dimensions inside the chrome artwork are in reference pixels. Keep text in
// TextBox layers so the renderer can still measure it and report reading issues.
pub(crate) fn bevel(x: f32, y: f32, w: f32, h: f32, pressed: bool) -> String {
    let (light, shadow, edge, face) = if pressed {
        ("#46453f", "#fff", "#86847c", "#ecebe5")
    } else {
        ("#fff", "#838176", "#393830", "#d4d0c8")
    };
    format!(
        r##"<g transform="translate({x} {y})"><rect width="{w}" height="{h}" fill="{face}"/>
    <path d="M0 {h}V0H{w}" stroke="{light}" stroke-width="2" fill="none"/>
    <path d="M0 {h}H{w}V0" stroke="{edge}" stroke-width="2" fill="none"/>
    <path d="M1 {bottom}H{right}V1" stroke="{shadow}" fill="none"/></g>"##,
        bottom = h - 1.5,
        right = w - 1.5
    )
}

fn caption(text: &str, units: usize) -> String {
    let mut used = 0;
    for (i, c) in text.char_indices() {
        used += if c.is_ascii() { 1 } else { 2 };
        if used > units {
            return format!("{}…", &text[..i]);
        }
    }
    text.to_owned()
}

pub(crate) fn focused(state: &DesktopState, id: &str) -> bool {
    state.z_order.last().is_some_and(|win| win == id)
}

fn emit_xp_taskbar(state: &DesktopState, layers: &mut Vec<Layer>) {
    let os = state.config.os;
    let classic = os == DesktopOs::XpClassic;
    let ink = if classic {
        Rgba::rgb(16, 16, 16)
    } else {
        Rgba::rgb(255, 255, 255)
    };
    let shadow = (!classic).then_some(Rgba::new(8, 32, 72, 180));
    let surface=match os {
        DesktopOs::XpBliss=>r##"<defs>
        <linearGradient id="rail" x2="0" y2="1"><stop stop-color="#579af9"/><stop offset=".065" stop-color="#2f74ef"/><stop offset=".18" stop-color="#1555d4"/><stop offset=".78" stop-color="#2462de"/><stop offset="1" stop-color="#103c9f"/></linearGradient>
        <linearGradient id="start" x2="0" y2="1"><stop stop-color="#b4e77f"/><stop offset=".12" stop-color="#68bb4d"/><stop offset=".42" stop-color="#389436"/><stop offset=".81" stop-color="#46a23a"/><stop offset="1" stop-color="#126516"/></linearGradient>
        <linearGradient id="tray" x2="0" y2="1"><stop stop-color="#88dfff"/><stop offset=".17" stop-color="#0f97ef"/><stop offset=".77" stop-color="#149cef"/><stop offset="1" stop-color="#0867c9"/></linearGradient></defs>
        <path fill="url(#rail)" d="M0 0H1280V39H0Z"/><path fill="url(#tray)" stroke="#0657b6" d="M1086 0H1281V39H1086Q1080 19 1086 0"/>
        <path fill="#123f87" d="M0 0H107Q129 19 107 39H0Z"/><path fill="url(#start)" stroke="#26732a" d="M-2 0H104C118 0 118 39 104 39H-2Z"/>
        <path fill="none" stroke="#e0ffb3" opacity=".65" d="M0 2H101Q110 2 111 10"/><path d="M104 36Q115 22 109 8" stroke="#236122" fill="none" stroke-width="2"/>
        <path stroke="#8cddff" d="M1087 4V35M121 6V33"/>"##.into(),
        DesktopOs::XpClassic=>format!(r##"<rect width="1280" height="39" fill="#d4d0c8"/><path stroke="#fff" d="M0 1H1280M118 5V35"/><path stroke="#777" d="M117 5V35"/>{}{}"##,bevel(4.,4.,105.,31.,false),bevel(1084.,4.,192.,31.,true)),
        DesktopOs::DarkMonitor=>r##"<rect width="1280" height="39" fill="#171e29"/><path stroke="#536a78" d="M0 1H1280M114 6V33M1086 6V33"/>"##.into(),
    };
    let mut bar = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 39">{surface}<rect x="1045" y="8" width="32" height="23" rx="2" fill="#1c51ab" stroke="#82b3ec"/>"##
    );
    let tabs = state.open_taskbar_tabs();
    let step = (913. / tabs.len().max(1) as f32).min(192.);
    for (i, (id, _)) in tabs.iter().enumerate() {
        let x = 126. + i as f32 * step;
        let active = focused(state, id);
        if classic {
            bar.push_str(&bevel(x, 5., step - 5., 29., active));
        } else {
            let (face, top, bottom) = match (os, active) {
                (DesktopOs::DarkMonitor, true) => ("#344958", "#66cfd2", "#273844"),
                (DesktopOs::DarkMonitor, false) => ("#242f3b", "#40505d", "#17212a"),
                (_, true) => ("#184da9", "#0a347f", "#73a4ef"),
                (_, false) => ("#397ef2", "#87c2ff", "#0f46ac"),
            };
            bar.push_str(&format!(r##"<g transform="translate({x} 5)"><rect width="{}" height="29" rx="4" fill="{face}" stroke="{bottom}"/><path stroke="{top}" stroke-width="2" d="M2 25V4Q2 1 5 1H{}" fill="none"/></g>"##,step-5.,step-10.));
        }
    }
    bar.push_str("</svg>");
    layers.push(ornament(bar, NormRect::new(0., 0.946, 1., 0.054)));
    layers.push(ornament(
        SVG_XP_FLAG,
        NormRect::new(0.009, 0.952, 0.023, 0.041),
    ));
    layers.push(simple_text(
        "开始",
        NormRect::new(0.035, 0.954, 0.047, 0.040),
        19.,
        ink,
        TextAlign::Left,
        true,
        shadow,
        None,
    ));
    for (i, (id, label)) in tabs.iter().enumerate() {
        let active = focused(state, id);
        let tx = (126. + i as f32 * step + if active { 1. } else { 0. }) / REF_W;
        let icon = match id.as_str() {
            "ai" if state.config.ai_skin == AiSkin::Gemini => SVG_GEMINI_SPARKLE_MINI,
            "ai" => SVG_CHATGPT_MARK,
            "qq" => SVG_ICON_QQ,
            "browser" => SVG_ICON_IE,
            "terminal" => SVG_ICON_TERMINAL,
            _ => SVG_ICON_FOLDER,
        };
        layers.push(ornament(
            icon,
            NormRect::new(tx + 0.006, 0.960, 0.015, 0.026),
        ));
        layers.push(simple_text(
            &caption(
                &if id == "qq" {
                    format!(
                        "与 {} 聊天",
                        state
                            .qq
                            .contact
                            .split(['(', '（'])
                            .next()
                            .unwrap_or_default()
                    )
                } else {
                    label.clone()
                },
                13,
            ),
            NormRect::new(tx + 0.025, 0.960, (step - 40.) / REF_W, 0.029),
            12.,
            ink,
            TextAlign::Left,
            active,
            shadow,
            None,
        ));
    }
    layers.push(simple_text(
        "CH",
        NormRect::new(0.816, 0.960, 0.026, 0.026),
        11.5,
        Rgba::rgb(255, 255, 255),
        TextAlign::Center,
        true,
        None,
        None,
    ));
    for (x, icon) in [
        (0.858, SVG_ICON_QQ),
        (0.884, SVG_TRAY_NET),
        (0.908, SVG_TRAY_SPEAKER),
    ] {
        layers.push(ornament(icon, NormRect::new(x, 0.958, 0.018, 0.030)));
    }
    layers.push(simple_text(
        &state.clock,
        NormRect::new(0.935, 0.959, 0.058, 0.030),
        13.5,
        ink,
        TextAlign::Center,
        false,
        shadow,
        None,
    ));
}

fn emit_xp_balloon_tooltip(
    state: &DesktopState,
    toast: &crate::state::ToastState,
    layers: &mut Vec<Layer>,
) {
    // Classic Windows XP pale-yellow (#ffffe1) tray Balloon Tooltip with pointed tail aimed at system tray!
    let x = 974.0_f32;
    let y = 574.0_f32;
    let w = 286.0_f32;
    let h = 84.0_f32;
    let font = crate::xp::XP_FONT;
    let icon_key = if toast.app == ToastApp::Usb {
        "usb"
    } else {
        "network"
    };
    // Subtle XP drop shadow behind balloon body
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(x / REF_W, y / REF_H, w / REF_W, h / REF_H),
        radius_px: 7.0,
        color: Rgba::new(0, 0, 0, 0),
        gradient_end_color: None,
        border_color: None,
        border_width: 0.0,
        shadow_color: Some(Rgba::new(10, 20, 36, 92)),
        shadow_blur_px: 8.0,
        shadow_offset_y: 3.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    // Authentic XP yellow speech bubble + pointed bottom-right tail aiming at tray USB icon (~x=1185)
    layers.push(ornament(
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {bh}" preserveAspectRatio="none"><path d="M8 .8H{w8}Q{w1} .8 {w1} 8V{h8}Q{w1} {h1} {w8} {h1}H232L216 {bh1}V{h1}H8Q.8 {h1} .8 {h8}V8Q.8 .8 8 .8Z" fill="#ffffe1" stroke="#303028" stroke-width="1.2"/><rect x="{cx}" y="9" width="14" height="14" rx="2" fill="#ffffef" stroke="#b0ae98" stroke-width=".9"/><path d="M{x1} 12L{x2} 20M{x2} 12L{x1} 20" stroke="#5a584c" stroke-width="1.4" stroke-linecap="round"/></svg>"##,
            bh = h + 20.0,
            bh1 = h + 19.0,
            w1 = w - 0.8,
            w8 = w - 8.0,
            h1 = h - 0.8,
            h8 = h - 8.0,
            cx = w - 24.0,
            x1 = w - 21.0,
            x2 = w - 13.0,
        ),
        NormRect::new(x / REF_W, y / REF_H, w / REF_W, (h + 20.0) / REF_H),
    ));
    layers.push(ornament(
        crate::xp::icon(icon_key, 20.),
        NormRect::new(
            (x + 12.) / REF_W,
            (y + 10.) / REF_H,
            18. / REF_W,
            18. / REF_H,
        ),
    ));
    layers.push(simple_text(
        &toast.title,
        NormRect::new(
            (x + 36.) / REF_W,
            (y + 11.) / REF_H,
            (w - 66.) / REF_W,
            20. / REF_H,
        ),
        12.5,
        Rgba::rgb(16, 20, 28),
        TextAlign::Left,
        true,
        None,
        Some(font),
    ));
    layers.push(simple_text(
        &toast.body,
        NormRect::new(
            (x + 14.) / REF_W,
            (y + 36.) / REF_H,
            (w - 28.) / REF_W,
            40. / REF_H,
        ),
        12.0,
        Rgba::rgb(28, 32, 40),
        TextAlign::Left,
        false,
        None,
        Some(font),
    ));
    let _ = state;
}

fn emit_toast(state: &DesktopState, layers: &mut Vec<Layer>) {
    let Some(toast) = &state.toast else { return };
    if state.config.xp_assets.is_some() && matches!(toast.app, ToastApp::System | ToastApp::Usb) {
        emit_xp_balloon_tooltip(state, toast, layers);
        return;
    }
    let r = DesktopState::toast_rect();
    let (sy0, sy1) = if toast.animate_in {
        (0.065, 0.0)
    } else {
        (0.0, 0.0)
    };
    let is_xp = state.config.xp_assets.is_some();
    let classic = state.config.os == DesktopOs::XpClassic;
    let font = if is_xp {
        crate::xp::XP_FONT
    } else {
        SCREENLIFE_SANS
    };
    let (hdr_c1, hdr_c2, badge_svg, title_ink) = match toast.app {
        ToastApp::Qq => (
            if is_xp && classic {
                Rgba::rgb(10, 36, 106)
            } else if is_xp {
                Rgba::rgb(218, 239, 255)
            } else {
                Rgba::rgb(236, 245, 255)
            },
            if is_xp && classic {
                Rgba::rgb(166, 202, 240)
            } else if is_xp {
                Rgba::rgb(156, 202, 244)
            } else {
                Rgba::rgb(198, 222, 248)
            },
            SVG_ICON_QQ,
            if is_xp && classic {
                Rgba::rgb(255, 255, 255)
            } else {
                Rgba::rgb(20, 56, 114)
            },
        ),
        ToastApp::Fetion => (
            Rgba::rgb(238, 247, 255),
            Rgba::rgb(206, 228, 248),
            SVG_ICON_FETION,
            Rgba::rgb(26, 74, 128),
        ),
        ToastApp::System | ToastApp::Usb => (
            Rgba::rgb(232, 238, 248),
            Rgba::rgb(198, 212, 234),
            SVG_ICON_TERMINAL,
            Rgba::rgb(30, 48, 86),
        ),
    };
    let clip = Some(NormRect::new(
        r.x - 0.02,
        r.y - 0.02,
        r.w + 0.04,
        0.950 - (r.y - 0.02),
    ));

    // Card body: crisp 2008 XP popup window when xp_assets is enabled, legacy soft card otherwise
    layers.push(Layer::RoundedRect {
        rect: r,
        radius_px: if is_xp {
            if classic {
                0.0
            } else {
                2.5
            }
        } else {
            7.0
        },
        color: if is_xp && classic {
            Rgba::rgb(212, 208, 200)
        } else {
            Rgba::rgb(254, 255, 255)
        },
        gradient_end_color: if is_xp && classic {
            None
        } else {
            Some(Rgba::rgb(236, 245, 254))
        },
        border_color: Some(if is_xp && classic {
            Rgba::rgb(64, 64, 64)
        } else if is_xp {
            Rgba::rgb(74, 130, 189)
        } else {
            Rgba::rgb(112, 152, 204)
        }),
        border_width: if is_xp { 1.4 } else { 1.8 },
        shadow_color: Some(Rgba::new(10, 20, 42, if is_xp { 95 } else { 125 })),
        shadow_blur_px: if is_xp { 8.0 } else { 14.0 },
        shadow_offset_y: if is_xp { 3.0 } else { 5.0 },
        clip_rect: clip,
        scroll_y_start: sy0,
        scroll_y_end: sy1,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    if is_xp && classic {
        // White inner body pane on Classic toast
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(r.x + 0.004, r.y + 0.039, r.w - 0.008, r.h - 0.045),
            radius_px: 0.0,
            color: Rgba::rgb(255, 255, 255),
            gradient_end_color: None,
            border_color: Some(Rgba::rgb(128, 128, 128)),
            border_width: 1.0,
            shadow_color: None,
            shadow_blur_px: 0.0,
            shadow_offset_y: 0.0,
            clip_rect: clip,
            scroll_y_start: sy0,
            scroll_y_end: sy1,
            visible_start: 0.0,
            visible_end: 1.0,
        });
    }
    // Header bar
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(r.x + 0.0015, r.y + 0.0015, r.w - 0.003, 0.035),
        radius_px: if is_xp {
            if classic {
                0.0
            } else {
                1.5
            }
        } else {
            6.0
        },
        color: hdr_c1,
        gradient_end_color: Some(hdr_c2),
        border_color: None,
        border_width: 0.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: clip,
        scroll_y_start: sy0,
        scroll_y_end: sy1,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    // Crisp hairline divider below header
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(r.x + 0.002, r.y + 0.037, r.w - 0.004, 0.0015),
        radius_px: 0.0,
        color: if is_xp && classic {
            Rgba::rgb(128, 128, 128)
        } else {
            Rgba::rgb(142, 182, 222)
        },
        gradient_end_color: None,
        border_color: None,
        border_width: 0.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: clip,
        scroll_y_start: sy0,
        scroll_y_end: sy1,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(Layer::SvgInline {
        svg: if is_xp && toast.app == ToastApp::Qq {
            crate::xp::icon("qq", 20.)
        } else {
            badge_svg.to_string()
        },
        rect: NormRect::new(r.x + 0.008, r.y + 0.006, 0.015, 0.024),
        opacity: 1.0,
        clip_rect: clip,
        scroll_y_start: sy0,
        scroll_y_end: sy1,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(scrolled_text_family(
        &toast.title,
        NormRect::new(r.x + 0.027, r.y + 0.007, r.w - 0.054, 0.026),
        12.0,
        title_ink,
        TextAlign::Left,
        true,
        font,
        clip,
        sy0,
        sy1,
    ));
    if is_xp {
        // Authentic boxed 2008 close button on popup header
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(r.x + r.w - 0.020, r.y + 0.007, 0.014, 0.023),
            radius_px: if classic { 0.0 } else { 1.5 },
            color: if classic {
                Rgba::rgb(212, 208, 200)
            } else {
                Rgba::rgb(244, 249, 255)
            },
            gradient_end_color: None,
            border_color: Some(if classic {
                Rgba::rgb(64, 64, 64)
            } else {
                Rgba::rgb(112, 152, 198)
            }),
            border_width: 1.0,
            shadow_color: None,
            shadow_blur_px: 0.0,
            shadow_offset_y: 0.0,
            clip_rect: clip,
            scroll_y_start: sy0,
            scroll_y_end: sy1,
            visible_start: 0.0,
            visible_end: 1.0,
        });
    }
    layers.push(scrolled_text_family(
        "×",
        NormRect::new(r.x + r.w - 0.022, r.y + 0.005, 0.018, 0.026),
        13.5,
        if is_xp && classic {
            Rgba::rgb(20, 20, 20)
        } else {
            Rgba::rgb(52, 86, 128)
        },
        TextAlign::Center,
        true,
        font,
        clip,
        sy0,
        sy1,
    ));
    // Framed Avatar
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(r.x + 0.011, r.y + 0.049, 0.046, 0.082),
        radius_px: if is_xp { 1.0 } else { 4.0 },
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(156, 182, 210)),
        border_width: 1.2,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: clip,
        scroll_y_start: sy0,
        scroll_y_end: sy1,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(Layer::SvgInline {
        svg: avatar_svg(&toast.sender),
        rect: NormRect::new(r.x + 0.013, r.y + 0.052, 0.042, 0.076),
        opacity: 1.0,
        clip_rect: clip,
        scroll_y_start: sy0,
        scroll_y_end: sy1,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    // Sender + subtle right timestamp + message body
    layers.push(scrolled_text_family(
        &toast.sender,
        NormRect::new(r.x + 0.065, r.y + 0.050, r.w - 0.118, 0.030),
        13.5,
        Rgba::rgb(20, 68, 148),
        TextAlign::Left,
        true,
        font,
        clip,
        sy0,
        sy1,
    ));
    layers.push(scrolled_text_family(
        &state.clock,
        if is_xp {
            NormRect::new(r.x + r.w - 0.059, r.y + 0.050, 0.050, 0.032)
        } else {
            NormRect::new(r.x + r.w - 0.056, r.y + 0.052, 0.046, 0.024)
        },
        11.0,
        Rgba::rgb(122, 134, 152),
        if is_xp {
            TextAlign::Center
        } else {
            TextAlign::Right
        },
        false,
        font,
        clip,
        sy0,
        sy1,
    ));
    layers.push(scrolled_text_family(
        &toast.body,
        NormRect::new(r.x + 0.065, r.y + 0.083, r.w - 0.078, 0.058),
        12.8,
        Rgba::rgb(28, 32, 40),
        TextAlign::Left,
        false,
        font,
        clip,
        sy0,
        sy1,
    ));
    if is_xp {
        // Classic 2008 QQ underlined blue action link on popup footer
        layers.push(scrolled_text_family(
            "查看消息",
            NormRect::new(r.x + r.w - 0.064, r.y + r.h - 0.034, 0.056, 0.026),
            11.5,
            Rgba::rgb(21, 76, 178),
            TextAlign::Right,
            false,
            font,
            clip,
            sy0,
            sy1,
        ));
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(r.x + r.w - 0.050, r.y + r.h - 0.011, 0.040, 0.0015),
            radius_px: 0.0,
            color: Rgba::rgb(21, 76, 178),
            gradient_end_color: None,
            border_color: None,
            border_width: 0.0,
            shadow_color: None,
            shadow_blur_px: 0.0,
            shadow_offset_y: 0.0,
            clip_rect: clip,
            scroll_y_start: sy0,
            scroll_y_end: sy1,
            visible_start: 0.0,
            visible_end: 1.0,
        });
    }
}

// ============================================================================
// GEMINI AGENT FLOATING WINDOW (Screenshots 1 & 2) + Optional ChatGPT Skin
// ============================================================================

fn emit_ai_window(
    state: &DesktopState,
    tc: &mut TextCompiler,
    ime: Option<&ImeOverlayState>,
    track: Option<&InputTrack>,
    layers: &mut Vec<Layer>,
) {
    let draft = state.ai_draft_overlay();
    let legacy_ime = ime.filter(|i| i.target == "ai");
    let editor = GeminiInput {
        ime: legacy_ime.or(draft.as_ref()),
        track,
        continuous: track.is_some() || (legacy_ime.is_none() && draft.is_some()),
    };
    if state.config.ai_skin == AiSkin::Gemini {
        emit_gemini_agent_window(state, tc, editor, layers);
    } else {
        emit_chatgpt_light_window(state, tc, editor, layers);
    }
}

const GEMINI_BG: Rgba = Rgba::rgb(15, 15, 15);
const GEMINI_SURFACE: Rgba = Rgba::rgb(31, 31, 31);
const GEMINI_INK: Rgba = Rgba::rgb(241, 241, 241);
const GEMINI_MUTED: Rgba = Rgba::rgb(174, 174, 174);
const GEMINI_BODY_SIZE: f32 = 14.2;
const GEMINI_BODY_LINE: f32 = 1.44;
const SVG_GEMINI_MENU: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M3 8h18M3 16h18" fill="none" stroke="#e4e4e4" stroke-width="1.6" stroke-linecap="round"/></svg>"##;

#[derive(Clone, Copy, Default)]
struct GeminiInput<'a> {
    ime: Option<&'a ImeOverlayState>,
    track: Option<&'a InputTrack>,
    continuous: bool,
}

impl GeminiInput<'_> {
    fn active(self) -> bool {
        self.track.is_some() || self.ime.is_some()
    }

    fn snapshots(
        self,
        layers: &mut Vec<Layer>,
        mut draw: impl FnMut(Option<&ImeOverlayState>, &mut Vec<Layer>),
    ) {
        if let Some(track) = self.track {
            for frame in &track.frames {
                let start = layers.len();
                draw(Some(&frame.ime), layers);
                for layer in &mut layers[start..] {
                    match layer {
                        Layer::TextBox {
                            visible_start,
                            visible_end,
                            ..
                        }
                        | Layer::RoundedRect {
                            visible_start,
                            visible_end,
                            ..
                        }
                        | Layer::SvgInline {
                            visible_start,
                            visible_end,
                            ..
                        } => {
                            *visible_start = visible_start.max(frame.start);
                            *visible_end = visible_end.min(frame.end);
                        }
                        _ => unreachable!("editor snapshots contain only timed layers"),
                    }
                }
            }
        } else {
            draw(self.ime, layers);
        }
    }
}

fn draft_display(ime: &ImeOverlayState, caret: bool) -> String {
    let mut text = ime.typed_text.clone();
    if !ime.animate_typewriter {
        if let Some(preedit) = &ime.pinyin {
            text.push_str(preedit);
        }
        if caret {
            text.push('▏');
        }
    }
    text
}

fn ime_candidates(ime: &ImeOverlayState) -> bool {
    ime.pinyin.as_deref().is_some_and(|p| !p.is_empty()) && !ime.choices.is_empty()
}

// Local reference pixels keep icons square and the text baseline independent of window width.
struct GeminiPane {
    rect: NormRect,
    w: f32,
    h: f32,
}

impl GeminiPane {
    fn new(rect: NormRect) -> Self {
        Self {
            rect,
            w: rect.w * REF_W,
            h: rect.h * REF_H,
        }
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> NormRect {
        NormRect::new(
            self.rect.x + x / REF_W,
            self.rect.y + y / REF_H,
            w / REF_W,
            h / REF_H,
        )
    }

    fn icon(&self, svg: &str, cx: f32, cy: f32, size: f32) -> Layer {
        ornament(svg, self.at(cx - size / 2., cy - size / 2., size, size))
    }

    fn label(&self, text: &str, x: f32, cy: f32, w: f32, size: f32, color: Rgba) -> Layer {
        simple_text(
            text,
            self.at(x, cy - size * 0.675, w, size * 1.35 + 1.),
            size,
            color,
            TextAlign::Left,
            false,
            None,
            None,
        )
    }

    fn centered(&self, text: &str, cx: f32, cy: f32, w: f32, size: f32, color: Rgba) -> Layer {
        simple_text(
            text,
            self.at(cx - w / 2., cy - size * 0.675, w, size * 1.35 + 1.),
            size,
            color,
            TextAlign::Center,
            false,
            None,
            None,
        )
    }
}

fn gemini_surface(rect: NormRect, radius: f32, color: Rgba) -> Layer {
    Layer::RoundedRect {
        rect,
        radius_px: radius,
        color,
        gradient_end_color: None,
        border_color: None,
        border_width: 0.,
        shadow_color: None,
        shadow_blur_px: 0.,
        shadow_offset_y: 0.,
        clip_rect: None,
        scroll_y_start: 0.,
        scroll_y_end: 0.,
        visible_start: 0.,
        visible_end: 1.,
    }
}

fn gemini_sidebar(state: &DesktopState, rail: &GeminiPane, welcome: bool, layers: &mut Vec<Layer>) {
    let w = rail.w;
    let full = w >= 100.;
    let pad = if w >= 150. { 16. } else { 9. };
    let icon_x = if full { pad + 8. } else { w / 2. };
    let text_x = icon_x + 16.;
    let row = (rail.h / 15.).clamp(22., 32.);
    let top = row * 0.75;
    layers.push(gemini_surface(rail.rect, 14., GEMINI_SURFACE));
    layers.push(Layer::SolidRect {
        rect: rail.at(w - 11., 0., 11., rail.h),
        color: GEMINI_SURFACE,
        border_color: None,
        border_width: 0.,
    });
    if full {
        layers.push(rail.label(
            &caption(&state.config.ai_name, ((w - 57.) / 8.) as usize),
            pad,
            top,
            w - 54.,
            14.,
            GEMINI_INK,
        ));
        layers.push(rail.icon(SVG_GEMINI_SEARCH, w - pad - 28., top, 16.));
    }
    layers.push(rail.icon(SVG_GEMINI_SIDEBAR_TOGGLE, w - icon_x, top, 18.));
    for (idx, (svg, label)) in [
        (SVG_GEMINI_AGENT, "Agent"),
        (SVG_GEMINI_NEW_CHAT, "发起新对话"),
        (SVG_GEMINI_LIBRARY, "库"),
        (SVG_GEMINI_SCHEDULE, "已安排"),
        (SVG_GEMINI_CUSTOMIZE, "自定义"),
        (SVG_GEMINI_MORE, "更多"),
    ]
    .into_iter()
    .enumerate()
    {
        let cy = top + (idx as f32 + 1.35) * row;
        if idx == usize::from(welcome) {
            layers.push(gemini_surface(
                rail.at(4., cy - row / 2. + 1., w - 8., row - 2.),
                24.,
                GEMINI_BG,
            ));
        }
        layers.push(rail.icon(svg, icon_x, cy, 17.));
        if full {
            layers.push(rail.label(label, text_x, cy, w - text_x - 4., 12., GEMINI_INK));
        }
    }
    let bottom = rail.h - 26.;
    if full {
        let notebook = top + 7.9 * row;
        let all = notebook + 2.5 * row;
        if notebook + row < bottom - 32. {
            layers.push(rail.label("笔记本", pad + 2., notebook, w - pad, 11., GEMINI_MUTED));
            layers.push(rail.icon(SVG_GEMINI_PLUS, icon_x, notebook + row, 15.));
            layers.push(rail.label(
                "新建笔记本",
                text_x,
                notebook + row,
                w - text_x - 4.,
                12.,
                GEMINI_INK,
            ));
        }
        if all + row < bottom - 32. {
            layers.push(rail.label("全部", pad + 2., all, w - pad, 11., GEMINI_MUTED));
            layers.push(rail.icon(SVG_GEMINI_FILTER, w - icon_x, all, 16.));
            for (i, title) in [
                "整理会议笔记",
                "文档摘要与提纲",
                "每周工作计划",
                "旅行清单",
                "阅读笔记",
            ]
            .into_iter()
            .enumerate()
            {
                let cy = all + (i + 1) as f32 * row;
                if cy > bottom - 36. {
                    break;
                }
                layers.push(rail.label(title, pad + 2., cy, w - pad - 6., 11.5, GEMINI_INK));
            }
        }
        layers.push(rail.label(
            &caption(
                &state.config.user_name,
                ((w - text_x - pad - 20.) / 6.5) as usize,
            ),
            text_x + 2.,
            bottom - 7.,
            w - text_x - pad - 17.,
            11.5,
            GEMINI_INK,
        ));
        layers.push(rail.label("Pro", text_x + 2., bottom + 8., 32., 10., GEMINI_MUTED));
        layers.push(rail.icon(SVG_GEMINI_GEAR, w - icon_x, bottom, 18.));
    }
    let initial = state
        .config
        .user_name
        .chars()
        .next()
        .unwrap_or('U')
        .to_string();
    layers.push(gemini_surface(
        rail.at(icon_x - 11., bottom - 12., 24., 24.),
        18.,
        Rgba::rgb(58, 84, 161),
    ));
    layers.push(rail.centered(&initial, icon_x + 1., bottom, 24., 12., GEMINI_INK));
}

fn gemini_welcome_hero(
    state: &DesktopState,
    pane: &GeminiPane,
    tc: &mut TextCompiler,
    compact: bool,
    layers: &mut Vec<Layer>,
) -> (f32, f32) {
    let cx = pane.w / 2.;
    let cy = pane.h * 0.48;
    let step = (pane.h * 0.075).max(43.);
    layers.push(ornament(SVG_GEMINI_WELCOME_GLOW, pane.rect));
    let pill = Rgba::rgb(39, 39, 39);
    if !compact {
        layers.push(gemini_surface(
            pane.at(pane.w - 119., 12., 76., 26.),
            20.,
            pill,
        ));
        layers.push(pane.centered("下载应用", pane.w - 81., 25., 72., 11.5, GEMINI_INK));
        layers.push(pane.icon(SVG_GEMINI_NEW_CHAT, pane.w - 23., 25., 20.));
    }
    let greeting = &state.ai.greeting;
    let size = if pane.w > 600. { 26. } else { 22. };
    let (gw, _) = tc.measure_text_bounds(greeting, 4096., size, 1.35, Some(SCREENLIFE_SANS), false);
    let size = (size * ((pane.w - 32.) / gw.max(1.)).min(1.)).max(14.);
    let heading_y = cy - if compact { 0.8 } else { 2. } * step;
    layers.push(pane.centered(greeting, cx, heading_y, pane.w - 20., size, GEMINI_INK));
    let chip = state
        .config
        .ai_welcome_chip
        .as_deref()
        .unwrap_or("帮我整理今天的计划");
    let (cw, _) = tc.measure_text_bounds(chip, 4096., 11.5, 1.35, Some(SCREENLIFE_SANS), false);
    let chip_w = (cw + 26.).min(pane.w - 24.);
    layers.push(gemini_surface(
        pane.at(cx - chip_w / 2., heading_y + step - 13., chip_w, 26.),
        20.,
        pill,
    ));
    layers.push(pane.centered(chip, cx, heading_y + step, chip_w - 10., 11.5, GEMINI_INK));
    (cy, step)
}

fn gemini_welcome(
    state: &DesktopState,
    pane: &GeminiPane,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
) {
    let (cy, step) = gemini_welcome_hero(state, pane, tc, false, layers);
    let cx = pane.w / 2.;
    let width = (pane.w * 0.44).max(440.).min(pane.w - 32.);
    let height = if pane.w > 600. { 48. } else { 44. };
    let bar = pane.at(cx - width / 2., cy - height / 2., width, height);
    emit_gemini_capsule_composer(bar, state, tc, GeminiInput::default(), layers);
    layers.push(gemini_surface(
        pane.at(cx - 56., cy + step - 13., 54., 26.),
        20.,
        Rgba::new(255, 255, 255, 36),
    ));
    layers.push(pane.centered("对话", cx - 29., cy + step, 54., 12., GEMINI_INK));
    layers.push(pane.centered(
        "任务",
        cx + 29.,
        cy + step,
        54.,
        12.,
        Rgba::rgb(201, 205, 220),
    ));
}

fn emit_gemini_agent_window(
    state: &DesktopState,
    tc: &mut TextCompiler,
    editor: GeminiInput<'_>,
    layers: &mut Vec<Layer>,
) {
    let r = state.ai.rect;
    let window = GeminiPane::new(r);
    let welcome = state.ai.entries.is_empty() && !editor.active();
    let compact = window.w < 420.;
    let rail_w = if compact {
        0.
    } else if state.config.ai_sidebar_expanded {
        (window.w * 0.16).max(138.)
    } else {
        (window.w * 0.16).max(110.)
    };
    let pane = GeminiPane::new(window.at(rail_w, 0., window.w - rail_w, window.h));
    layers.push(Layer::RoundedRect {
        rect: r,
        radius_px: 14.,
        color: GEMINI_BG,
        gradient_end_color: None,
        border_color: None,
        border_width: 0.,
        shadow_color: Some(Rgba::new(0, 0, 0, 155)),
        shadow_blur_px: 24.,
        shadow_offset_y: 10.,
        clip_rect: None,
        scroll_y_start: 0.,
        scroll_y_end: 0.,
        visible_start: 0.,
        visible_end: 1.,
    });
    if !compact {
        let rail = GeminiPane::new(window.at(0., 0., rail_w, window.h));
        gemini_sidebar(state, &rail, welcome, layers);
    }
    if welcome && !compact {
        gemini_welcome(state, &pane, tc, layers);
        return;
    }
    if compact && state.ai.entries.is_empty() {
        // Keep the first prompt's background through focus and typing, until it is sent.
        gemini_welcome_hero(state, &pane, tc, true, layers);
    }

    let width = (pane.w * 0.52).max(490.).min(pane.w - 24.);
    let comp_h = if editor.continuous {
        // Stable between key presses, across a pan and while a candidate list is open.
        (pane.h * 0.38).clamp(74., 106.)
    } else if let Some(input) = editor.ime {
        let text_h = measure_norm_h(
            tc,
            &draft_display(input, false),
            (width - 36.) / REF_W,
            GEMINI_BODY_SIZE,
            GEMINI_BODY_LINE,
            false,
        ) * REF_H;
        (text_h + 48.).clamp(82., (pane.h * 0.5).max(82.))
    } else {
        44.
    };
    let comp_rect = pane.at((pane.w - width) / 2., pane.h - comp_h - 13., width, comp_h);
    // Hold space even between candidate updates so the conversation doesn't jump up and down.
    let reserve = if editor.continuous || editor.ime.is_some_and(ime_candidates) {
        0.084 * REF_H
    } else {
        0.
    };
    let body_rect = pane.at(
        5.,
        7.,
        pane.w - 10.,
        (pane.h - comp_h - 30. - reserve).max(1.),
    );
    let body_top = body_rect.y;
    let body_bottom = body_rect.y + body_rect.h;
    if !state.ai.entries.is_empty() {
        let heights: Vec<_> = state
            .ai
            .entries
            .iter()
            .map(|entry| measure_gemini_entry_height(entry, comp_rect.w, tc))
            .collect();
        let gap = 0.018;
        let top_star_pad = 0.084;
        let total_h = heights.iter().sum::<f32>() + gap * heights.len().saturating_sub(1) as f32;
        let avail_h = (body_rect.h - top_star_pad).max(0.);
        let mut cur_y = if total_h < avail_h {
            body_top + top_star_pad + (avail_h - total_h) * 0.80
        } else {
            body_bottom - total_h
        };
        let clip = Some(body_rect);
        for (entry, &eh) in state.ai.entries.iter().zip(&heights) {
            if cur_y + eh > body_top && cur_y < body_bottom {
                emit_gemini_entry(
                    entry,
                    comp_rect.x,
                    cur_y,
                    comp_rect.w,
                    compact,
                    tc,
                    clip,
                    layers,
                );
            }
            cur_y += eh + gap;
        }
        if total_h > avail_h && pane.h > 158. {
            let track = pane.h - 88.;
            let thumb = (track * (avail_h / total_h)).clamp(26., 82.);
            layers.push(gemini_surface(
                pane.at(pane.w - 5., pane.h - comp_h - 20. - thumb, 2., thumb),
                3.,
                Rgba::rgb(79, 79, 79),
            ));
        }
    }
    layers.push(ornament(
        gemini_top_scrim(pane.w - 10., 62.),
        pane.at(5., 6., pane.w - 10., 62.),
    ));
    layers.push(pane.icon(SVG_GEMINI_SPARKLE, pane.w / 2., 29., 36.));
    if compact {
        layers.push(pane.icon(SVG_GEMINI_MENU, 20., 26., 19.));
    }
    emit_gemini_capsule_composer(comp_rect, state, tc, editor, layers);
}

fn emit_gemini_capsule_composer(
    comp_rect: NormRect,
    state: &DesktopState,
    tc: &mut TextCompiler,
    editor: GeminiInput<'_>,
    layers: &mut Vec<Layer>,
) {
    let bar = GeminiPane::new(comp_rect);
    let typing = editor.active();
    let cy = if typing { bar.h - 22. } else { bar.h / 2. };
    layers.push(gemini_surface(
        comp_rect,
        if typing { 23. } else { bar.h },
        Rgba::rgb(42, 42, 42),
    ));
    layers.push(bar.icon(SVG_GEMINI_PLUS, 21., cy, 18.));
    // Only a selected value is drawn; the rendered film has no interactive menu.
    let model = fit_screenlife_label(tc, &state.config.ai_model, (bar.w * 0.37).max(1.), 12.);
    let (model_w, _) =
        tc.measure_text_bounds(&model, 4096., 12., 1.35, Some(SCREENLIFE_SANS), false);
    let model_width = model_w + 4.;
    let model_x = bar.w - 56. - model_width;
    if !model.is_empty() && model_x >= 28. {
        let mut label = bar.label(&model, model_x, cy, model_width, 12., GEMINI_INK);
        if let Layer::TextBox { align, .. } = &mut label {
            *align = TextAlign::Right;
        }
        layers.push(label);
        layers.push(bar.icon(SVG_GEMINI_DOWN, bar.w - 44., cy, 12.));
    }

    if !typing {
        let hint = format!("问问 {}", state.config.ai_name);
        let hint_w = (model_x - 48.).max(0.);
        let hint = fit_screenlife_label(tc, &hint, hint_w, 12.5);
        if !hint.is_empty() {
            layers.push(bar.label(&hint, 39., cy, hint_w + 2., 12.5, GEMINI_MUTED));
        }
    }
    editor.snapshots(layers, |ime, layers| {
        let can_send = ime.is_some_and(|i| !i.typed_text.is_empty() || ime_candidates(i));
        layers.push(if can_send {
            bar.icon(SVG_GEMINI_SEND_BLUE, bar.w - 20., cy, 27.)
        } else {
            bar.icon(SVG_GEMINI_MIC, bar.w - 20., cy, 20.)
        });
        if let Some(ime) = ime {
            let display = draft_display(ime, editor.continuous);
            let view = bar.at(17., 9., (bar.w - 34.).max(1.), (bar.h - 46.).max(1.));
            let (_, text_h) = measure_norm_bounds(
                tc,
                &display,
                view.w,
                GEMINI_BODY_SIZE,
                GEMINI_BODY_LINE,
                false,
            );
            let offset = if editor.continuous {
                (text_h + 0.002 - view.h).max(0.)
            } else {
                0.
            };
            let mut text = simple_text(
                &display,
                NormRect::new(
                    view.x,
                    view.y - offset,
                    view.w,
                    (text_h + 0.005).max(view.h),
                ),
                GEMINI_BODY_SIZE,
                GEMINI_INK,
                TextAlign::Left,
                false,
                None,
                None,
            );
            if let Layer::TextBox {
                line_height,
                clip_rect,
                typewriter,
                ..
            } = &mut text
            {
                *line_height = GEMINI_BODY_LINE;
                *clip_rect = Some(view);
                *typewriter = ime.animate_typewriter.then_some(TypewriterSpec {
                    start: 0.06,
                    end: 0.82,
                    show_cursor: true,
                });
            }
            layers.push(text);
            if ime_candidates(ime) {
                emit_ime_popup(
                    bar.at(
                        6.,
                        -0.084 * REF_H,
                        (bar.w - 12.).min(0.288 * REF_W),
                        0.076 * REF_H,
                    ),
                    ime.pinyin.as_deref().unwrap_or_default(),
                    &ime.choices,
                    ime.ime_vis_start,
                    ime.ime_vis_end,
                    tc,
                    layers,
                );
            }
        }
    });
}

// Measure the same family as the rendered layer. Even a long custom model name gets one line.
pub(crate) fn fit_screenlife_label(tc: &mut TextCompiler, text: &str, w: f32, fs: f32) -> String {
    let text = text.lines().next().unwrap_or_default();
    let mut measure = |text: &str| {
        tc.measure_text_bounds(text, 4096., fs, 1.35, Some(SCREENLIFE_SANS), false)
            .0
    };
    if measure(text) <= w {
        return text.to_owned();
    }
    for (end, _) in text.char_indices().rev() {
        let label = format!("{}…", text[..end].trim_end());
        if measure(&label) <= w {
            return label;
        }
    }
    String::new()
}

fn gemini_user_bubble(text: &str, w: f32, tc: &mut TextCompiler) -> (f32, f32) {
    let limit = (w * 0.86).max(0.055).min(w);
    let (tw, _) = measure_norm_bounds(
        tc,
        text,
        (limit - 0.028).max(0.01),
        GEMINI_BODY_SIZE,
        GEMINI_BODY_LINE,
        false,
    );
    let bw = (tw + 0.033).max(0.052).min(limit);
    let th = measure_norm_h(
        tc,
        text,
        (bw - 0.028).max(0.01),
        GEMINI_BODY_SIZE,
        GEMINI_BODY_LINE,
        false,
    );
    (bw, (th + 0.026).max(0.048))
}

fn measure_gemini_entry_height(entry: &AiEntry, content_w: f32, tc: &mut TextCompiler) -> f32 {
    match entry {
        AiEntry::UserMessage { text, timestamp } => {
            let (_, bh) = gemini_user_bubble(text, content_w, tc);
            let ts_h = if timestamp.is_some() { 0.031 } else { 0.0 };
            ts_h + bh
        }
        AiEntry::AssistantThink { tools, .. } => {
            let mut h = 0.034;
            for t in tools {
                h += if t.detail.is_some() { 0.066 } else { 0.050 };
            }
            h + 0.008
        }
        AiEntry::AssistantReply { segments, card, .. } => {
            let bubble_w = content_w * 0.88;
            let mut total = 0.0f32;
            if let Some(c) = card {
                total += measure_evidence_card_height(c, bubble_w, tc) + 0.012;
            }
            for (i, seg) in segments.iter().enumerate() {
                let (_, th) = measure_norm_bounds(
                    tc,
                    seg,
                    bubble_w - 0.028,
                    GEMINI_BODY_SIZE,
                    GEMINI_BODY_LINE,
                    false,
                );
                total += (th + 0.026).max(0.048);
                if i + 1 < segments.len() {
                    total += 0.016;
                }
            }
            total + 0.006
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_gemini_entry(
    entry: &AiEntry,
    x: f32,
    y: f32,
    w: f32,
    compact: bool,
    tc: &mut TextCompiler,
    clip: Option<NormRect>,
    layers: &mut Vec<Layer>,
) {
    let ink = GEMINI_INK;
    let muted = Rgba::rgb(138, 144, 158);

    match entry {
        AiEntry::UserMessage { text, timestamp } => {
            let mut cy = y;
            if let Some(ts) = timestamp {
                layers.push(scrolled_text(
                    ts,
                    NormRect::new(x, cy, w, 0.026),
                    11.0,
                    GEMINI_MUTED,
                    TextAlign::Center,
                    false,
                    clip,
                    0.0,
                    0.0,
                ));
                cy += 0.031;
            }
            let (bw, bh) = gemini_user_bubble(text, w, tc);
            let bx = x + w - bw;

            let mut bubble =
                gemini_surface(NormRect::new(bx, cy, bw, bh), 21., Rgba::rgb(36, 59, 146));
            if let Layer::RoundedRect { clip_rect, .. } = &mut bubble {
                *clip_rect = clip;
            }
            layers.push(bubble);
            layers.push(scrolled_text(
                text,
                NormRect::new(bx + 0.014, cy + 0.012, (bw - 0.028).max(0.01), bh - 0.016),
                GEMINI_BODY_SIZE,
                Rgba::rgb(245, 248, 255),
                TextAlign::Left,
                false,
                clip,
                0.0,
                0.0,
            ));
            if let Some(Layer::TextBox {
                reading_role,
                line_height,
                ..
            }) = layers.last_mut()
            {
                *reading_role = Some(vstruc_core::ReadingRole::Bubble);
                *line_height = GEMINI_BODY_LINE;
            }
        }
        AiEntry::AssistantThink {
            seconds,
            tools,
            active,
        } => {
            let hdr = if *active {
                format!("正在思考… {:.1} 秒", seconds)
            } else {
                format!("已思考 {:.1} 秒  ⌄", seconds)
            };
            layers.push(Layer::SvgInline {
                svg: SVG_GEMINI_SPARKLE_MINI.to_string(),
                rect: NormRect::new(x + 0.002, y + 0.003, 0.013, 0.022),
                opacity: 0.95,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            layers.push(scrolled_text(
                &hdr,
                NormRect::new(x + 0.020, y + 0.002, w - 0.024, 0.026),
                12.2,
                Rgba::rgb(154, 164, 184),
                TextAlign::Left,
                false,
                clip,
                0.0,
                0.0,
            ));

            // Tool status icons consume a fixed inset; keep enough width for the title in split view.
            let card_w = (w * 0.88).max(340. / REF_W).min(w);
            let mut ty = y + 0.032;
            for (ti, tool) in tools.iter().enumerate() {
                let th = if tool.detail.is_some() { 0.060 } else { 0.044 };
                let vis_s = if *active {
                    (ti as f32 * 0.22).min(0.6)
                } else {
                    0.0
                };
                let is_alert = tool.status == ToolStatus::Alert;
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(x, ty, card_w, th),
                    radius_px: 12.0,
                    color: if is_alert {
                        Rgba::rgb(48, 20, 24)
                    } else {
                        Rgba::rgb(27, 29, 35)
                    },
                    gradient_end_color: None,
                    border_color: Some(if is_alert {
                        Rgba::rgb(186, 62, 62)
                    } else {
                        Rgba::rgb(46, 50, 62)
                    }),
                    border_width: 1.1,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: vis_s,
                    visible_end: 1.0,
                });
                layers.push(Layer::SvgInline {
                    svg: SVG_WAVE_BADGE_DARK.to_string(),
                    rect: NormRect::new(x + 0.009, ty + 0.009, 0.018, 0.027),
                    opacity: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: vis_s,
                    visible_end: 1.0,
                });
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: tool.label.clone(),
                    rect: NormRect::new(x + 0.033, ty + 0.009, card_w - 0.064, 0.026),
                    font_size: 12.5,
                    line_height: 1.35,
                    color: if is_alert {
                        Rgba::rgb(255, 168, 168)
                    } else {
                        ink
                    },
                    font_family: Some(SCREENLIFE_SANS.into()),
                    bold: is_alert,
                    align: TextAlign::Left,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: vis_s,
                    visible_end: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                if let Some(det) = &tool.detail {
                    layers.push(Layer::TextBox {
                        reading_role: None,
                        text: det.clone(),
                        rect: NormRect::new(x + 0.033, ty + 0.033, card_w - 0.064, 0.022),
                        font_size: 11.0,
                        line_height: 1.3,
                        color: muted,
                        font_family: Some(SCREENLIFE_SANS.into()),
                        bold: false,
                        align: TextAlign::Left,
                        typewriter: None,
                        redact_words: vec![],
                        corrupt: None,
                        glow_color: None,
                        glow_radius: 0,
                        shadow_color: None,
                        strikethrough: None,
                        visible_start: vis_s,
                        visible_end: 1.0,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        highlight_bg: None,
                    });
                }
                let badge_svg = match tool.status {
                    ToolStatus::Alert => SVG_ALERT_RED,
                    ToolStatus::Done | ToolStatus::Running => SVG_CHECK_GREEN,
                };
                let badge_vis = if *active {
                    (vis_s + 0.35).min(0.88)
                } else {
                    0.0
                };
                layers.push(Layer::SvgInline {
                    svg: badge_svg.to_string(),
                    rect: NormRect::new(x + card_w - 0.024, ty + (th - 0.022) * 0.5, 0.014, 0.022),
                    opacity: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: badge_vis,
                    visible_end: 1.0,
                });
                ty += th + 0.007;
            }
        }
        AiEntry::AssistantReply {
            segments,
            card,
            animate_stream,
        } => {
            let bubble_w = w * 0.88;
            let mut cy = y;
            if let Some(ev_card) = card {
                let ch = emit_evidence_card(ev_card, x, cy, bubble_w, true, tc, clip, layers);
                cy += ch + 0.012;
            }

            let seg_count = segments.len().max(1);
            for (si, seg) in segments.iter().enumerate() {
                let (_, th) = measure_norm_bounds(
                    tc,
                    seg,
                    bubble_w - 0.028,
                    GEMINI_BODY_SIZE,
                    GEMINI_BODY_LINE,
                    false,
                );
                let bh = (th + 0.026).max(0.048);

                // Segmented dark-gray Agent message card (Signature look of Screenshot 2!)
                let vis_s = if *animate_stream && seg_count > 1 {
                    (si as f32 * 0.24).min(0.55)
                } else {
                    0.0
                };
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(x, cy, bubble_w, bh),
                    radius_px: 15.0,
                    color: GEMINI_SURFACE,
                    gradient_end_color: None,
                    border_color: None,
                    border_width: 0.0,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: vis_s,
                    visible_end: 1.0,
                });
                let is_last = si + 1 == seg_count;
                layers.push(Layer::TextBox {
                    reading_role: Some(vstruc_core::ReadingRole::Bubble),
                    text: seg.clone(),
                    rect: NormRect::new(x + 0.014, cy + 0.013, bubble_w - 0.028, bh - 0.016),
                    font_size: GEMINI_BODY_SIZE,
                    line_height: GEMINI_BODY_LINE,
                    color: ink,
                    font_family: Some(SCREENLIFE_SANS.into()),
                    bold: false,
                    align: TextAlign::Left,
                    typewriter: if *animate_stream && is_last {
                        Some(TypewriterSpec {
                            start: (vis_s + 0.05).min(0.65),
                            end: 0.84,
                            show_cursor: false,
                        })
                    } else {
                        None
                    },
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: vis_s,
                    visible_end: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });

                // Subtle `↩  ···` quick-action glyphs to the right of the primary card (Screenshot 2!)
                if !compact
                    && w - bubble_w >= 0.042
                    && (is_last || (seg_count >= 2 && si == seg_count / 2))
                {
                    layers.push(Layer::SvgInline {
                        svg: SVG_GEMINI_REPLY_ACTIONS.to_string(),
                        rect: NormRect::new(
                            x + bubble_w + 0.006,
                            cy + (bh - 0.020) * 0.5,
                            0.036,
                            0.020,
                        ),
                        opacity: 0.85,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: vis_s,
                        visible_end: 1.0,
                    });
                }
                cy += bh + 0.016;
            }
        }
    }
}

#[cfg(test)]
mod gemini_tests {
    use super::*;

    #[test]
    fn welcome_and_chat_follow_the_active_row_and_pane() {
        let mut tc = TextCompiler::new(None);
        for width in [0.392, 0.96] {
            let mut state = DesktopState::new(Default::default(), "19:28".into());
            state.ai.rect.w = width;
            for welcome in [true, false] {
                if !welcome {
                    state.ai.entries.push(AiEntry::UserMessage {
                        text: "测试消息".into(),
                        timestamp: None,
                    });
                }
                let mut layers = vec![];
                emit_gemini_agent_window(&state, &mut tc, GeminiInput::default(), &mut layers);
                let active = if welcome { "发起新对话" } else { "Agent" };
                let row = layers
                    .iter()
                    .find_map(|layer| match layer {
                        Layer::TextBox { text, rect, .. } if text == active => Some(*rect),
                        _ => None,
                    })
                    .unwrap();
                assert!(layers.iter().any(|l|matches!(l, Layer::RoundedRect {rect,color,..} if *color==GEMINI_BG && rect.w<width*0.3 && rect.y<=row.y && rect.y+rect.h>=row.y+row.h)));
                let rail = layers
                    .iter()
                    .find_map(|l| match l {
                        Layer::RoundedRect { rect, color, .. } if *color == GEMINI_SURFACE => {
                            Some(*rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                let bar = layers
                    .iter()
                    .find_map(|l| match l {
                        Layer::RoundedRect {
                            rect,
                            color,
                            border_color: None,
                            ..
                        } if *color == Rgba::rgb(42, 42, 42) => Some(*rect),
                        _ => None,
                    })
                    .unwrap();
                assert!((bar.x + bar.w * 0.5 - (rail.x + (width + rail.w) * 0.5)).abs() < 0.0001);
                assert!(bar.x > rail.x + rail.w && bar.y + bar.h < rail.y + rail.h);
                assert_eq!(
                    layers
                        .iter()
                        .any(|l| matches!(l,Layer::SvgInline{svg,..} if svg==SVG_GEMINI_SPARKLE)),
                    !welcome
                );
                assert!(!layers
                    .iter()
                    .any(|l| matches!(l,Layer::TextBox{text,..} if text.starts_with("今天"))));
            }
        }
    }

    #[test]
    fn compact_selector_stays_at_the_bottom_through_ime_updates() {
        use crate::state::InputFrame;

        let mut tc = TextCompiler::new(None);
        let mut config = crate::schema::DesktopConfig::default();
        config.ai_model = "氪 高".into();
        let mut state = DesktopState::new(config, "21:47".into());
        state.ai.rect.w = 0.325;
        let edit = |pinyin: &str, start, end| InputFrame {
            start,
            end,
            ime: ImeOverlayState {
                target: "ai".into(),
                typed_text: "黑场".into(),
                animate_typewriter: false,
                pinyin: Some(pinyin.into()),
                choices: vec!["1.保留".into(), "2.包留".into()],
                ime_vis_start: 0.,
                ime_vis_end: 1.,
            },
        };
        let track = InputTrack {
            frames: vec![edit("bao", 0., 0.4), edit("baoliu", 0.5, 0.9)],
        };
        let mut model_anchor: Option<(f32, f32)> = None;
        for editor in [
            GeminiInput::default(),
            GeminiInput {
                ime: None,
                track: Some(&track),
                continuous: true,
            },
            GeminiInput::default(),
        ] {
            let mut layers = vec![];
            emit_gemini_agent_window(&state, &mut tc, editor, &mut layers);
            assert!(!layers
                .iter()
                .any(|l| matches!(l, Layer::TextBox { text, .. } if text == "Agent")));
            assert!(layers
                .iter()
                .any(|l| matches!(l, Layer::SvgInline { svg, .. } if svg == SVG_GEMINI_MENU)));
            let star = layers
                .iter()
                .find_map(|l| match l {
                    Layer::SvgInline { svg, rect, .. } if svg == SVG_GEMINI_SPARKLE => Some(*rect),
                    _ => None,
                })
                .unwrap();
            let window = state.ai.rect;
            assert!((star.x + star.w / 2. - window.x - window.w / 2.).abs() < 1e-5);
            let selectors = layers
                .iter()
                .filter_map(|l| match l {
                    Layer::TextBox {
                        text,
                        rect,
                        font_family,
                        ..
                    } if text == "氪 高" => {
                        assert_eq!(font_family.as_deref(), Some(SCREENLIFE_SANS));
                        Some(*rect)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(selectors.len(), 1);
            let selector = selectors[0];
            let arrow = layers
                .iter()
                .find_map(|l| match l {
                    Layer::SvgInline { svg, rect, .. } if svg == SVG_GEMINI_DOWN => Some(*rect),
                    _ => None,
                })
                .unwrap();
            assert!(selector.x + selector.w < arrow.x);
            assert!(selector.y > window.y + window.h * 0.8);
            if let Some((x, y)) = model_anchor {
                assert!((selector.x - x).abs() < 1e-5 && (selector.y - y).abs() < 1e-5);
            } else {
                model_anchor = Some((selector.x, selector.y));
            }
            if editor.active() {
                let preedit = |expected: &str| {
                    layers
                        .iter()
                        .find_map(|l| match l {
                            Layer::TextBox {
                                text,
                                rect,
                                visible_start,
                                visible_end,
                                ..
                            } if text == expected => {
                                Some((rect.x, rect.y, *visible_start, *visible_end))
                            }
                            _ => None,
                        })
                        .unwrap()
                };
                let (x0, y0, s0, e0) = preedit("bao");
                let (x1, y1, s1, e1) = preedit("baoliu");
                assert_eq!((x0, y0), (x1, y1));
                assert_eq!((s0, e0, s1, e1), (0., 0.4, 0.5, 0.9));
                state.ai.entries.push(AiEntry::UserMessage {
                    text: "黑场保留".into(),
                    timestamp: None,
                });
            }
        }
    }
}

/// Optional light ChatGPT skin (when user explicitly sets `ai_skin: chat_gpt`).
fn emit_chatgpt_light_window(
    state: &DesktopState,
    tc: &mut TextCompiler,
    editor: GeminiInput<'_>,
    layers: &mut Vec<Layer>,
) {
    let r = state.ai.rect;
    let bg = Rgba::rgb(255, 255, 255);
    let border = Rgba::rgb(220, 224, 232);
    let ink = Rgba::rgb(28, 30, 35);
    let muted = Rgba::rgb(116, 120, 130);

    layers.push(Layer::RoundedRect {
        rect: r,
        radius_px: 14.0,
        color: bg,
        gradient_end_color: None,
        border_color: Some(border),
        border_width: 1.4,
        shadow_color: Some(Rgba::new(0, 0, 0, 120)),
        shadow_blur_px: 20.0,
        shadow_offset_y: 8.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    let content_x = r.x + 0.020;
    let content_w = r.w - 0.040;
    layers.push(simple_text(
        &format!("{} {}", state.config.ai_name, state.config.ai_model),
        NormRect::new(content_x, r.y + 0.014, 0.22, 0.028),
        13.5,
        muted,
        TextAlign::Left,
        true,
        None,
        None,
    ));
    layers.push(simple_text(
        "—   □   ×",
        NormRect::new(r.x + r.w - 0.075, r.y + 0.012, 0.062, 0.026),
        12.5,
        muted,
        TextAlign::Right,
        false,
        None,
        None,
    ));

    let comp_h = 0.120;
    let comp_y = r.y + r.h - comp_h - 0.028;
    let comp_rect = NormRect::new(content_x, comp_y, content_w, comp_h);
    let body_top = r.y + 0.048;
    let body_rect = NormRect::new(
        content_x - 0.006,
        body_top,
        content_w + 0.012,
        (comp_y - 0.014 - body_top).max(0.1),
    );

    if state.ai.entries.is_empty() {
        layers.push(Layer::SvgInline {
            svg: SVG_CHATGPT_MARK.to_string(),
            rect: NormRect::new(
                content_x + content_w * 0.44,
                body_top + body_rect.h * 0.28,
                0.036,
                0.060,
            ),
            opacity: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        layers.push(simple_text(
            &state.ai.greeting,
            NormRect::new(content_x, body_top + body_rect.h * 0.42, content_w, 0.056),
            24.0,
            ink,
            TextAlign::Center,
            true,
            None,
            None,
        ));
    } else {
        let heights: Vec<f32> = state
            .ai
            .entries
            .iter()
            .map(|entry| match entry {
                AiEntry::AssistantThink { .. } => 0.034,
                AiEntry::AssistantReply { segments, card, .. } => {
                    let card_h = card.as_ref().map_or(0., |c| {
                        measure_evidence_card_height(c, content_w, tc) + 0.012
                    });
                    card_h
                        + measure_norm_h(
                            tc,
                            &segments.join("\n\n"),
                            content_w - 0.012,
                            14.5,
                            1.46,
                            false,
                        )
                        + 0.012
                }
                AiEntry::UserMessage { text, .. } => {
                    measure_norm_h(tc, text, content_w * 0.78 - 0.028, 14.2, 1.42, false) + 0.030
                }
            })
            .collect();
        let gap = 0.014;
        let total_h: f32 =
            heights.iter().sum::<f32>() + gap * heights.len().saturating_sub(1) as f32 + 0.016;
        let mut cur_y = if total_h < body_rect.h {
            body_top + (body_rect.h - total_h) * 0.72
        } else {
            body_top + 0.008 - (total_h - body_rect.h)
        };
        let clip = Some(body_rect);
        for (entry, &eh) in state.ai.entries.iter().zip(heights.iter()) {
            match entry {
                AiEntry::UserMessage { text, .. } => {
                    let max_bw = content_w * 0.78;
                    let (tw, th) = measure_norm_bounds(tc, text, max_bw - 0.028, 14.2, 1.42, false);
                    let bw = (tw + 0.030).clamp(0.068, max_bw);
                    let bh = (th + 0.022).max(0.046);
                    let bx = content_x + content_w - bw;
                    layers.push(Layer::RoundedRect {
                        rect: NormRect::new(bx, cur_y, bw, bh),
                        radius_px: 16.0,
                        color: Rgba::rgb(242, 244, 248),
                        gradient_end_color: None,
                        border_color: None,
                        border_width: 0.0,
                        shadow_color: None,
                        shadow_blur_px: 0.0,
                        shadow_offset_y: 0.0,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                    layers.push(scrolled_text(
                        text,
                        NormRect::new(bx + 0.014, cur_y + 0.011, bw - 0.028, bh - 0.014),
                        14.2,
                        ink,
                        TextAlign::Left,
                        false,
                        clip,
                        0.0,
                        0.0,
                    ));
                }
                AiEntry::AssistantThink { seconds, .. } => {
                    layers.push(scrolled_text(
                        &format!("已思考 {:.1} 秒 ⌄", seconds),
                        NormRect::new(content_x, cur_y, content_w, 0.026),
                        12.5,
                        muted,
                        TextAlign::Left,
                        false,
                        clip,
                        0.0,
                        0.0,
                    ));
                }
                AiEntry::AssistantReply { segments, card, .. } => {
                    let mut ry = cur_y;
                    if let Some(ev) = card {
                        let ch = emit_evidence_card(
                            ev, content_x, ry, content_w, false, tc, clip, layers,
                        );
                        ry += ch + 0.012;
                    }
                    let joined = segments.join("\n\n");
                    let (_, th) =
                        measure_norm_bounds(tc, &joined, content_w - 0.012, 14.5, 1.46, false);
                    layers.push(scrolled_text(
                        &joined,
                        NormRect::new(content_x, ry, content_w - 0.012, th + 0.012),
                        14.5,
                        ink,
                        TextAlign::Left,
                        false,
                        clip,
                        0.0,
                        0.0,
                    ));
                }
            }
            cur_y += eh + gap;
        }
    }

    // Light composer
    layers.push(Layer::RoundedRect {
        rect: comp_rect,
        radius_px: 18.0,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(border),
        border_width: 1.4,
        shadow_color: Some(Rgba::new(0, 0, 0, 22)),
        shadow_blur_px: 8.0,
        shadow_offset_y: 2.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    editor.snapshots(layers, |ai_ime, layers| {
        if let Some(active_ime) = ai_ime {
            layers.push(Layer::TextBox {
                reading_role: None,
                text: if editor.continuous {
                    draft_display(active_ime, true)
                } else {
                    active_ime.typed_text.clone()
                },
                rect: NormRect::new(
                    comp_rect.x + 0.014,
                    comp_rect.y + 0.014,
                    comp_rect.w - 0.028,
                    0.068,
                ),
                font_size: 14.5,
                line_height: 1.4,
                color: ink,
                font_family: Some(SCREENLIFE_SANS.into()),
                bold: false,
                align: TextAlign::Left,
                typewriter: if active_ime.animate_typewriter {
                    Some(TypewriterSpec {
                        start: 0.06,
                        end: 0.82,
                        show_cursor: true,
                    })
                } else {
                    None
                },
                redact_words: vec![],
                corrupt: None,
                glow_color: None,
                glow_radius: 0,
                shadow_color: None,
                strikethrough: None,
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: Some(comp_rect),
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });
        } else {
            layers.push(simple_text(
                "询问任何问题",
                NormRect::new(
                    comp_rect.x + 0.014,
                    comp_rect.y + 0.016,
                    comp_rect.w - 0.028,
                    0.032,
                ),
                14.0,
                Rgba::rgb(156, 160, 168),
                TextAlign::Left,
                false,
                None,
                None,
            ));
        }
        layers.push(Layer::SvgInline {
            svg: SVG_SEND_ARROW_DARK.to_string(),
            rect: NormRect::new(
                comp_rect.x + comp_rect.w - 0.032,
                comp_rect.y + comp_rect.h - 0.042,
                0.023,
                0.035,
            ),
            opacity: if ai_ime.is_some() { 1.0 } else { 0.45 },
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
    });
}

fn measure_evidence_card_height(card: &AiEvidenceCard, w: f32, tc: &mut TextCompiler) -> f32 {
    match card {
        AiEvidenceCard::Waveform { .. } => 0.198,
        AiEvidenceCard::Timeline { title, entries } => {
            let mut ch = if title.is_some() { 0.044 } else { 0.018 };
            for e in entries {
                ch += 0.028;
                for line in &e.lines {
                    ch += measure_norm_h(tc, line, w - 0.060, 13.0, 1.42, false) + 0.008;
                }
                ch += 0.010;
            }
            ch + 0.016
        }
        AiEvidenceCard::PhotoGrid { images, .. } => {
            let rows = (images.len().div_ceil(3)).max(1) as f32;
            0.048 + rows * 0.114
        }
        AiEvidenceCard::AlertBanner { body, .. } => {
            let bh = measure_norm_h(tc, body, w - 0.036, 13.8, 1.42, false);
            0.070 + bh + 0.024
        }
        AiEvidenceCard::FileChip { .. } => 0.068,
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_evidence_card(
    card: &AiEvidenceCard,
    x: f32,
    y: f32,
    w: f32,
    dark_mode: bool,
    tc: &mut TextCompiler,
    clip: Option<NormRect>,
    layers: &mut Vec<Layer>,
) -> f32 {
    let card_bg = if dark_mode {
        Rgba::rgb(26, 28, 34) // #1A1C22
    } else {
        Rgba::rgb(255, 255, 255)
    };
    let border = if dark_mode {
        Rgba::rgb(48, 52, 66)
    } else {
        Rgba::rgb(197, 205, 215)
    };
    let ink = if dark_mode {
        Rgba::rgb(236, 239, 246)
    } else {
        Rgba::rgb(36, 34, 30)
    };
    let muted = if dark_mode {
        Rgba::rgb(178, 188, 205)
    } else {
        Rgba::rgb(81, 83, 89)
    };

    match card {
        AiEvidenceCard::Waveform {
            title,
            markers,
            span_label,
        } => {
            let h = 0.198;
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(x, y, w, h),
                radius_px: 13.0,
                color: card_bg,
                gradient_end_color: None,
                border_color: Some(border),
                border_width: 1.2,
                shadow_color: None,
                shadow_blur_px: 0.0,
                shadow_offset_y: 0.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            layers.push(Layer::SvgInline {
                svg: if dark_mode {
                    SVG_WAVE_BADGE_DARK
                } else {
                    SVG_WAVE_BADGE_LIGHT
                }
                .to_string(),
                rect: NormRect::new(x + 0.012, y + 0.011, 0.017, 0.026),
                opacity: 1.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            layers.push(scrolled_text(
                title,
                NormRect::new(x + 0.035, y + 0.012, w - 0.046, 0.026),
                12.0,
                muted,
                TextAlign::Left,
                false,
                clip,
                0.0,
                0.0,
            ));
            for m in markers {
                let lx = (x + 0.012 + m.at * (w - 0.024) - 0.055).clamp(x + 0.008, x + w - 0.118);
                layers.push(scrolled_text(
                    &m.label,
                    NormRect::new(lx, y + 0.042, 0.110, 0.026),
                    12.5,
                    if dark_mode {
                        Rgba::rgb(255, 118, 102)
                    } else {
                        Rgba::rgb(196, 58, 42)
                    },
                    TextAlign::Center,
                    true,
                    clip,
                    0.0,
                    0.0,
                ));
            }
            let svg = build_waveform_svg(markers, span_label.is_some(), dark_mode);
            layers.push(Layer::SvgInline {
                svg,
                rect: NormRect::new(x + 0.010, y + 0.068, w - 0.020, 0.095),
                opacity: 1.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            if let Some(span) = span_label {
                layers.push(scrolled_text(
                    span,
                    NormRect::new(x + 0.02, y + 0.163, w - 0.04, 0.026),
                    12.5,
                    if dark_mode {
                        Rgba::rgb(174, 186, 208)
                    } else {
                        muted
                    },
                    TextAlign::Center,
                    true,
                    clip,
                    0.0,
                    0.0,
                ));
            }
            h
        }
        AiEvidenceCard::Timeline { title, entries } => {
            let total_h = measure_evidence_card_height(card, w, tc);
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(x, y, w, total_h),
                radius_px: 13.0,
                color: card_bg,
                gradient_end_color: None,
                border_color: Some(border),
                border_width: 1.2,
                shadow_color: None,
                shadow_blur_px: 0.0,
                shadow_offset_y: 0.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            let mut cy = y + 0.014;
            if let Some(t) = title {
                layers.push(scrolled_text(
                    t,
                    NormRect::new(x + 0.016, cy, w - 0.032, 0.026),
                    12.5,
                    if dark_mode {
                        Rgba::rgb(154, 186, 248)
                    } else {
                        muted
                    },
                    TextAlign::Left,
                    true,
                    clip,
                    0.0,
                    0.0,
                ));
                cy += 0.030;
            }
            // Vertical spine
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(
                    x + 0.020,
                    cy + 0.006,
                    0.0022,
                    (y + total_h - cy - 0.022).max(0.02),
                ),
                radius_px: 1.0,
                color: if dark_mode {
                    Rgba::rgb(64, 72, 92)
                } else {
                    Rgba::rgb(206, 198, 186)
                },
                gradient_end_color: None,
                border_color: None,
                border_width: 0.0,
                shadow_color: None,
                shadow_blur_px: 0.0,
                shadow_offset_y: 0.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            for e in entries {
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(x + 0.016, cy + 0.006, 0.010, 0.017),
                    radius_px: 10.0,
                    color: if e.critical {
                        Rgba::rgb(242, 86, 78)
                    } else if dark_mode {
                        Rgba::rgb(108, 158, 255)
                    } else {
                        Rgba::rgb(52, 48, 44)
                    },
                    gradient_end_color: None,
                    border_color: None,
                    border_width: 0.0,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: 0.0,
                    visible_end: 1.0,
                });
                layers.push(scrolled_text(
                    &e.time_label,
                    NormRect::new(x + 0.036, cy, w - 0.050, 0.026),
                    13.8,
                    ink,
                    TextAlign::Left,
                    true,
                    clip,
                    0.0,
                    0.0,
                ));
                cy += 0.028;
                for line in &e.lines {
                    let lh = measure_norm_h(tc, line, w - 0.060, 13.0, 1.42, false);
                    let line_color = if e.critical {
                        if dark_mode {
                            Rgba::rgb(255, 132, 122)
                        } else {
                            Rgba::rgb(186, 42, 32)
                        }
                    } else if dark_mode && e.highlight {
                        Rgba::rgb(255, 232, 146)
                    } else {
                        ink
                    };
                    let hl_bg = if e.highlight {
                        if dark_mode {
                            if e.critical {
                                Some(Rgba::new(220, 56, 56, 62))
                            } else {
                                Some(Rgba::new(245, 196, 56, 52))
                            }
                        } else {
                            Some(Rgba::new(252, 232, 150, 235))
                        }
                    } else {
                        None
                    };
                    layers.push(Layer::TextBox {
                        reading_role: None,
                        text: line.clone(),
                        rect: NormRect::new(x + 0.040, cy, w - 0.060, lh + 0.008),
                        font_size: 13.0,
                        line_height: 1.42,
                        color: line_color,
                        font_family: Some(SCREENLIFE_SANS.into()),
                        bold: e.critical,
                        align: TextAlign::Left,
                        typewriter: None,
                        redact_words: vec![],
                        corrupt: None,
                        glow_color: None,
                        glow_radius: 0,
                        shadow_color: None,
                        strikethrough: None,
                        visible_start: 0.0,
                        visible_end: 1.0,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        highlight_bg: hl_bg,
                    });
                    cy += lh + 0.008;
                }
                cy += 0.010;
            }
            total_h
        }
        AiEvidenceCard::PhotoGrid { title, images } => {
            let h = measure_evidence_card_height(card, w, tc);
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(x, y, w, h),
                radius_px: 13.0,
                color: card_bg,
                gradient_end_color: None,
                border_color: Some(border),
                border_width: 1.2,
                shadow_color: None,
                shadow_blur_px: 0.0,
                shadow_offset_y: 0.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            layers.push(scrolled_text(
                title,
                NormRect::new(x + 0.014, y + 0.011, w - 0.028, 0.026),
                12.5,
                ink,
                TextAlign::Left,
                true,
                clip,
                0.0,
                0.0,
            ));
            let cell_w = (w - 0.044) / 3.0;
            for (idx, item) in images.iter().take(6).enumerate() {
                let col = (idx % 3) as f32;
                let row = (idx / 3) as f32;
                let ix = x + 0.014 + col * (cell_w + 0.008);
                let iy = y + 0.044 + row * 0.112;
                layers.push(Layer::Image {
                    path: item.path.clone(),
                    rect: NormRect::new(ix, iy, cell_w, 0.080),
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.0,
                    zoom_start: 1.0,
                    zoom_end: 1.0,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: clip,
                });
                layers.push(scrolled_text(
                    &item.label,
                    NormRect::new(ix, iy + 0.083, cell_w, 0.022),
                    10.8,
                    muted,
                    TextAlign::Center,
                    false,
                    clip,
                    0.0,
                    0.0,
                ));
            }
            h
        }
        AiEvidenceCard::AlertBanner {
            title,
            body,
            footer,
        } => {
            let bh = measure_norm_h(tc, body, w - 0.036, 13.8, 1.42, false);
            let h = 0.070 + bh + 0.024;
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(x, y, w, h),
                radius_px: 12.0,
                color: Rgba::rgb(138, 22, 28),
                gradient_end_color: Some(Rgba::rgb(96, 14, 19)),
                border_color: Some(Rgba::rgb(238, 84, 84)),
                border_width: 1.4,
                shadow_color: Some(Rgba::new(0, 0, 0, 75)),
                shadow_blur_px: 10.0,
                shadow_offset_y: 3.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            layers.push(scrolled_text(
                title,
                NormRect::new(x + 0.016, y + 0.014, w - 0.032, 0.030),
                15.5,
                Rgba::rgb(255, 255, 255),
                TextAlign::Left,
                true,
                clip,
                0.0,
                0.0,
            ));
            layers.push(scrolled_text(
                body,
                NormRect::new(x + 0.016, y + 0.048, w - 0.032, bh + 0.008),
                13.8,
                Rgba::rgb(255, 228, 228),
                TextAlign::Left,
                false,
                clip,
                0.0,
                0.0,
            ));
            if let Some(ft) = footer {
                layers.push(scrolled_text(
                    ft,
                    NormRect::new(x + 0.016, y + h - 0.026, w - 0.032, 0.022),
                    11.2,
                    Rgba::rgb(255, 194, 194),
                    TextAlign::Left,
                    false,
                    clip,
                    0.0,
                    0.0,
                ));
            }
            h
        }
        AiEvidenceCard::FileChip { filename, meta } => {
            let h = 0.068;
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(x, y, w * 0.84, h),
                radius_px: 12.0,
                color: card_bg,
                gradient_end_color: None,
                border_color: Some(border),
                border_width: 1.2,
                shadow_color: None,
                shadow_blur_px: 0.0,
                shadow_offset_y: 0.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            layers.push(Layer::SvgInline {
                svg: file_icon_svg(filename, false).to_string(),
                rect: NormRect::new(x + 0.012, y + 0.011, 0.024, 0.044),
                opacity: 1.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            layers.push(scrolled_text(
                filename,
                NormRect::new(x + 0.042, y + 0.012, w * 0.72, 0.025),
                13.0,
                ink,
                TextAlign::Left,
                true,
                clip,
                0.0,
                0.0,
            ));
            layers.push(scrolled_text(
                meta,
                NormRect::new(x + 0.042, y + 0.038, w * 0.72, 0.022),
                11.0,
                muted,
                TextAlign::Left,
                false,
                clip,
                0.0,
                0.0,
            ));
            h
        }
    }
}

/// Computes an anti-occlusion screen rect for the 2008 Sogou Pinyin candidate popup
/// anchored to the active typing caret inside `in_rect`, flipping above the input box
/// whenever placing it below would collide with the XP taskbar (`y >= 0.94`).
pub(crate) fn sogou_ime_rect(
    in_rect: NormRect,
    typed_text: &str,
    pinyin: &str,
    choices: &[String],
    font_family: &str,
    tc: &mut TextCompiler,
) -> NormRect {
    let all_choices = choices.join("  ");
    let choices_px = tc
        .measure_text_bounds(&all_choices, 4096.0, 12.6, 1.25, Some(font_family), false)
        .0;
    let pinyin_px = tc
        .measure_text_bounds(pinyin, 4096.0, 12.5, 1.25, Some(font_family), false)
        .0
        + 76.0;
    let w_px = (choices_px + 34.0).max(pinyin_px).clamp(210.0, 420.0);
    let h_px = 50.0;
    let w = w_px / REF_W;
    let h = h_px / REF_H;

    // Follow active line's trailing caret inside the composer
    let last_line = typed_text.lines().last().unwrap_or("");
    let line_count = typed_text.lines().count().max(1);
    let caret_dx_px = if last_line.is_empty() {
        0.0
    } else {
        tc.measure_text_bounds(
            last_line,
            (in_rect.w - 0.024) * REF_W,
            14.5,
            1.38,
            Some(font_family),
            false,
        )
        .0
        .min((in_rect.w - 0.04) * REF_W)
    };
    let anchor_x = (in_rect.x + 0.010 + caret_dx_px / REF_W).clamp(0.008, (0.992 - w).max(0.008));
    let below_y = in_rect.y + 0.010 + (line_count as f32).min(3.0) * 0.028 + 0.008;
    let y = if below_y + h > 0.935 {
        (in_rect.y - h - 0.008).clamp(0.012, (0.935 - h).max(0.012))
    } else {
        below_y
    };
    NormRect::new(anchor_x, y, w, h)
}

/// Classic 2008 Sogou Pinyin (搜狗拼音输入法 3.6/4.0 默认经典蓝白皮肤) candidate box:
/// Compact 50px height, crisp 1px blue-gray border + inner white highlight rim + restrained XP shadow,
/// orange-white "S" badge, pinyin string with apostrophe syllable splits & 1px caret,
/// boxed blue pagination arrows, vibrant orange-red #1 candidate, and Sogou-blue index + black word for #2..N.
fn emit_ime_popup(
    rect: NormRect,
    pinyin: &str,
    choices: &[String],
    vis_start: f32,
    vis_end: f32,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
) {
    let font = crate::xp::XP_FONT;
    let header_h = rect.h * 0.46;
    // Crisp 1px outer frame with restrained XP 1.5px shadow (no modern large soft blur)
    layers.push(Layer::RoundedRect {
        rect,
        radius_px: 1.5,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(104, 151, 207)),
        border_width: 1.1,
        shadow_color: Some(Rgba::new(16, 30, 56, 68)),
        shadow_blur_px: 3.5,
        shadow_offset_y: 1.8,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: vis_start,
        visible_end: vis_end,
    });
    // Classic 2008 Sogou pale sky-blue header strip with crisp inner white top highlight
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(rect.x + 0.001, rect.y + 0.001, rect.w - 0.002, header_h),
        radius_px: 1.0,
        color: Rgba::rgb(239, 248, 255),
        gradient_end_color: Some(Rgba::rgb(206, 229, 252)),
        border_color: Some(Rgba::rgb(255, 255, 255)),
        border_width: 0.8,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: vis_start,
        visible_end: vis_end,
    });
    // Crisp 1px separator line between pinyin bar and candidate row
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(
            rect.x + 0.001,
            rect.y + header_h + 0.001,
            rect.w - 0.002,
            0.0014,
        ),
        radius_px: 0.0,
        color: Rgba::rgb(164, 198, 234),
        gradient_end_color: None,
        border_color: None,
        border_width: 0.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: vis_start,
        visible_end: vis_end,
    });
    // Compact 2008 Sogou "S" emblem on top-left
    layers.push(Layer::SvgInline {
        svg: crate::xp::icon("sogou", 16.),
        rect: NormRect::new(rect.x + 0.005, rect.y + 0.005, 0.012, 0.022),
        opacity: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: vis_start,
        visible_end: vis_end,
    });
    // Pinyin pre-edit string + crisp 1px blue Sogou caret bar
    layers.push(Layer::TextBox {
        reading_role: None,
        text: pinyin.to_string(),
        rect: NormRect::new(rect.x + 0.021, rect.y + 0.005, rect.w - 0.052, header_h),
        font_size: 12.5,
        line_height: 1.22,
        color: Rgba::rgb(18, 68, 148),
        font_family: Some(font.into()),
        bold: false,
        align: TextAlign::Left,
        typewriter: None,
        redact_words: vec![],
        corrupt: None,
        glow_color: None,
        glow_radius: 0,
        shadow_color: None,
        strikethrough: None,
        visible_start: vis_start,
        visible_end: vis_end,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        highlight_bg: None,
    });
    let py_w =
        tc.measure_text_bounds(
            pinyin,
            (rect.w - 0.052) * REF_W,
            12.5,
            1.22,
            Some(font),
            false,
        )
        .0 / REF_W;
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(
            (rect.x + 0.021 + py_w + 0.0012).min(rect.x + rect.w - 0.030),
            rect.y + 0.006,
            0.0011,
            0.019,
        ),
        radius_px: 0.0,
        color: Rgba::rgb(20, 82, 174),
        gradient_end_color: None,
        border_color: None,
        border_width: 0.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: vis_start,
        visible_end: vis_end,
    });
    // Classic 2008 Sogou subtle pagination buttons "◀ ▶" on top-right
    layers.push(Layer::SvgInline {
        svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 14"><rect x="1" y="1" width="12" height="12" rx="1.5" fill="#f5faff" stroke="#a6c4e6" stroke-width=".9"/><path d="M8.5 3.5L4.5 7L8.5 10.5Z" fill="#9bb8da"/><rect x="16" y="1" width="12" height="12" rx="1.5" fill="#f5faff" stroke="#85b0e0" stroke-width=".9"/><path d="M20.5 3.5L24.5 7L20.5 10.5Z" fill="#235ea8"/></svg>"##.to_string(),
        rect: NormRect::new(rect.x + rect.w - 0.027, rect.y + 0.006, 0.023, 0.019),
        opacity: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: vis_start,
        visible_end: vis_end,
    });

    // Candidate row: #1 in iconic Sogou orange-red, #2..N in crisp Songti (with dark charcoal text)
    let cand_y = rect.y + header_h + 0.007;
    let cand_h = (rect.h - header_h - 0.006).max(0.024);
    if let Some((first, rest)) = choices.split_first() {
        let first_w = tc
            .measure_text_bounds(first, (rect.w * 0.55) * REF_W, 12.8, 1.22, Some(font), true)
            .0
            / REF_W;
        layers.push(Layer::TextBox {
            reading_role: None,
            text: first.clone(),
            rect: NormRect::new(rect.x + 0.007, cand_y, first_w + 0.012, cand_h),
            font_size: 12.8,
            line_height: 1.22,
            color: Rgba::rgb(217, 62, 18),
            font_family: Some(font.into()),
            bold: true,
            align: TextAlign::Left,
            typewriter: None,
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: None,
            strikethrough: None,
            visible_start: vis_start,
            visible_end: vis_end,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
        if !rest.is_empty() {
            let rest_str = rest.join("  ");
            let rx = rect.x + 0.007 + first_w + 0.012;
            let rw = (rect.x + rect.w - 0.006 - rx).max(0.05);
            layers.push(Layer::TextBox {
                reading_role: None,
                text: rest_str,
                rect: NormRect::new(rx, cand_y, rw, cand_h),
                font_size: 12.6,
                line_height: 1.22,
                color: Rgba::rgb(20, 24, 30),
                font_family: Some(font.into()),
                bold: false,
                align: TextAlign::Left,
                typewriter: None,
                redact_words: vec![],
                corrupt: None,
                glow_color: None,
                glow_radius: 0,
                shadow_color: None,
                strikethrough: None,
                visible_start: vis_start,
                visible_end: vis_end,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });
        }
    }
}

// ============================================================================
// HIGH-DETAIL RETRO 2008 WINDOWS XP APPLICATIONS (QQ 2008 / Explorer / IE6 / CMD)
// ============================================================================

fn emit_qq_window(
    state: &DesktopState,
    tc: &mut TextCompiler,
    ime: Option<&ImeOverlayState>,
    layers: &mut Vec<Layer>,
) {
    let r = state.qq.rect;
    let tb_h = 0.044;
    emit_xp_chrome(
        state,
        "qq",
        r,
        &format!("与 {} 聊天中", state.qq.contact),
        SVG_ICON_QQ,
        Rgba::rgb(179, 215, 248),
        layers,
    );

    let tool_y = r.y + tb_h + 0.004;
    let qq_tools = [
        (SVG_QQ_SMS, "短信"),
        (SVG_QQ_VIDEO, "视频"),
        (SVG_QQ_VOICE, "语音"),
        (SVG_QQ_SENDFILE, "传文件"),
        (SVG_QQ_INVITE, "邀请"),
    ];
    for (idx, (svg, lbl)) in qq_tools.iter().enumerate() {
        let tx = r.x + 0.014 + idx as f32 * 0.068;
        layers.push(Layer::SvgInline {
            svg: svg.to_string(),
            rect: NormRect::new(tx, tool_y + 0.005, 0.018, 0.030),
            opacity: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        layers.push(simple_text(
            lbl,
            NormRect::new(tx + 0.020, tool_y + 0.005, 0.044, 0.032),
            11.8,
            Rgba::rgb(18, 56, 114),
            TextAlign::Left,
            true,
            None,
            None,
        ));
    }

    // Contact bar with framed retro avatar
    let hdr_y = tool_y + 0.041;
    let hdr_h = 0.056;
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(r.x + 0.008, hdr_y, r.w - 0.016, hdr_h),
        radius_px: 4.0,
        color: Rgba::rgb(245, 250, 255),
        gradient_end_color: Some(Rgba::rgb(218, 236, 252)),
        border_color: Some(Rgba::rgb(146, 190, 232)),
        border_width: 1.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(r.x + 0.013, hdr_y + 0.005, 0.028, 0.046),
        radius_px: 3.0,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(142, 178, 214)),
        border_width: 1.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(Layer::SvgInline {
        svg: avatar_svg(&state.qq.contact),
        rect: NormRect::new(r.x + 0.015, hdr_y + 0.007, 0.024, 0.042),
        opacity: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(simple_text(
        &format!("{}  —  {}", state.qq.contact, state.qq.signature),
        NormRect::new(r.x + 0.048, hdr_y + 0.014, r.w - 0.064, 0.030),
        13.2,
        Rgba::rgb(20, 56, 114),
        TextAlign::Left,
        true,
        None,
        None,
    ));

    // White message history pane + classic XP scrollbar on right
    let log_y = hdr_y + hdr_h + 0.006;
    let input_h = 0.140;
    let bottom_bar_h = 0.044;
    let log_h = (r.y + r.h - bottom_bar_h - input_h - 0.038 - log_y).max(0.18);
    let log_rect = NormRect::new(r.x + 0.008, log_y, r.w - 0.016, log_h);
    layers.push(Layer::RoundedRect {
        rect: log_rect,
        radius_px: 2.0,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(134, 178, 222)),
        border_width: 1.2,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    emit_scrollbar(
        state.config.os,
        NormRect::new(
            log_rect.x + log_rect.w - 0.013,
            log_rect.y + 0.001,
            0.012,
            log_rect.h - 0.002,
        ),
        0.58,
        layers,
    );

    let text_w = log_rect.w - 0.044;
    let mut heights = Vec::with_capacity(state.qq.entries.len());
    for entry in &state.qq.entries {
        let h = match entry {
            QqEntry::Message {
                text,
                system_notice,
                ..
            } => {
                let bh = measure_norm_h(tc, text, text_w - 0.012, 15.2, 1.44, false);
                let nh = if system_notice.is_some() { 0.038 } else { 0.0 };
                0.029 + bh + nh + 0.014
            }
            QqEntry::FileTransfer { status_text, .. } => {
                if status_text.is_some() {
                    0.148
                } else {
                    0.122
                }
            }
        };
        heights.push(h);
    }
    let total_h: f32 = heights.iter().sum::<f32>() + 0.024;
    let scroll_up = (total_h - log_rect.h).max(0.0);
    let mut cy = log_rect.y + 0.012 - scroll_up;
    let clip = Some(NormRect::new(
        log_rect.x + 0.002,
        log_rect.y + 0.002,
        log_rect.w - 0.016,
        log_rect.h - 0.004,
    ));

    for (entry, &eh) in state.qq.entries.iter().zip(heights.iter()) {
        if cy + eh >= log_rect.y - 0.04 && cy <= log_rect.y + log_rect.h + 0.04 {
            match entry {
                QqEntry::Message {
                    sender,
                    is_self,
                    time,
                    text,
                    system_notice,
                } => {
                    let hdr_color = if *is_self {
                        Rgba::rgb(26, 126, 58)
                    } else {
                        Rgba::rgb(24, 84, 178)
                    };
                    layers.push(scrolled_text(
                        &format!("{}  {}", sender, time),
                        NormRect::new(log_rect.x + 0.014, cy, text_w, 0.026),
                        13.2,
                        hdr_color,
                        TextAlign::Left,
                        false,
                        clip,
                        0.0,
                        0.0,
                    ));
                    let bh = measure_norm_h(tc, text, text_w - 0.012, 15.2, 1.44, false);
                    layers.push(scrolled_text(
                        text,
                        NormRect::new(log_rect.x + 0.022, cy + 0.027, text_w - 0.012, bh + 0.008),
                        15.2,
                        Rgba::rgb(20, 22, 26),
                        TextAlign::Left,
                        false,
                        clip,
                        0.0,
                        0.0,
                    ));
                    if let Some(notice) = system_notice {
                        layers.push(scrolled_text(
                            notice,
                            NormRect::new(log_rect.x + 0.014, cy + 0.035 + bh, text_w, 0.028),
                            12.8,
                            Rgba::rgb(138, 144, 152),
                            TextAlign::Center,
                            false,
                            clip,
                            0.0,
                            0.0,
                        ));
                    }
                }
                QqEntry::FileTransfer {
                    sender,
                    is_self,
                    time,
                    filename,
                    size_label,
                    progress_start,
                    progress_end,
                    status_text,
                    status_error,
                    animate,
                } => {
                    let hdr_color = if *is_self {
                        Rgba::rgb(26, 126, 58)
                    } else {
                        Rgba::rgb(24, 84, 178)
                    };
                    layers.push(scrolled_text(
                        &format!("{}  {}", sender, time),
                        NormRect::new(log_rect.x + 0.014, cy, text_w, 0.026),
                        13.2,
                        hdr_color,
                        TextAlign::Left,
                        false,
                        clip,
                        0.0,
                        0.0,
                    ));
                    let card_y = cy + 0.029;
                    let card_h = eh - 0.042;
                    layers.push(Layer::RoundedRect {
                        rect: NormRect::new(log_rect.x + 0.020, card_y, text_w - 0.028, card_h),
                        radius_px: 5.0,
                        color: Rgba::rgb(246, 250, 255),
                        gradient_end_color: Some(Rgba::rgb(236, 244, 252)),
                        border_color: Some(Rgba::rgb(168, 196, 226)),
                        border_width: 1.2,
                        shadow_color: None,
                        shadow_blur_px: 0.0,
                        shadow_offset_y: 0.0,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                    layers.push(Layer::SvgInline {
                        svg: file_icon_svg(filename, false).to_string(),
                        rect: NormRect::new(log_rect.x + 0.032, card_y + 0.014, 0.030, 0.056),
                        opacity: 1.0,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                    layers.push(scrolled_text(
                        &format!("{} ({})", filename, size_label),
                        NormRect::new(log_rect.x + 0.070, card_y + 0.014, text_w - 0.098, 0.028),
                        13.8,
                        Rgba::rgb(24, 34, 50),
                        TextAlign::Left,
                        true,
                        clip,
                        0.0,
                        0.0,
                    ));
                    layers.push(Layer::ProgressBar {
                        rect: NormRect::new(
                            log_rect.x + 0.070,
                            card_y + 0.048,
                            text_w - 0.110,
                            0.016,
                        ),
                        track_color: Rgba::rgb(226, 232, 240),
                        fill_color: if *status_error {
                            Rgba::rgb(164, 172, 182)
                        } else {
                            Rgba::rgb(72, 184, 84)
                        },
                        border_color: Some(Rgba::rgb(144, 162, 184)),
                        radius_px: 3.0,
                        progress_start: if *animate {
                            *progress_start
                        } else {
                            *progress_end
                        },
                        progress_end: *progress_end,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                    if let Some(st) = status_text {
                        layers.push(Layer::TextBox {
                            reading_role: None,
                            text: st.clone(),
                            rect: NormRect::new(
                                log_rect.x + 0.070,
                                card_y + 0.072,
                                text_w - 0.098,
                                0.026,
                            ),
                            font_size: 12.8,
                            line_height: 1.3,
                            color: if *status_error {
                                Rgba::rgb(196, 40, 34)
                            } else {
                                Rgba::rgb(34, 128, 60)
                            },
                            font_family: Some(SCREENLIFE_SANS.into()),
                            bold: *status_error,
                            align: TextAlign::Left,
                            typewriter: None,
                            redact_words: vec![],
                            corrupt: None,
                            glow_color: None,
                            glow_radius: 0,
                            shadow_color: None,
                            strikethrough: None,
                            visible_start: if *animate { 0.65 } else { 0.0 },
                            visible_end: 1.0,
                            clip_rect: clip,
                            scroll_y_start: 0.0,
                            scroll_y_end: 0.0,
                            highlight_bg: None,
                        });
                    }
                }
            }
        }
        cy += eh;
    }

    // Crisp SVG formatting toolbar (replaces missing Unicode emojis!)
    let fmt_y = log_rect.y + log_rect.h + 0.005;
    layers.push(simple_text(
        "A",
        NormRect::new(r.x + 0.014, fmt_y + 0.002, 0.018, 0.024),
        14.0,
        Rgba::rgb(30, 68, 126),
        TextAlign::Center,
        true,
        None,
        Some("serif"),
    ));
    for (idx, svg) in [SVG_QQ_SMILEY, SVG_QQ_SCISSORS, SVG_QQ_IMAGE, SVG_QQ_NUDGE]
        .iter()
        .enumerate()
    {
        let ix = r.x + 0.038 + idx as f32 * 0.025;
        layers.push(Layer::SvgInline {
            svg: svg.to_string(),
            rect: NormRect::new(ix, fmt_y + 0.002, 0.015, 0.024),
            opacity: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
    }
    layers.push(simple_text(
        "消息记录 ▾",
        NormRect::new(r.x + r.w - 0.088, fmt_y + 0.003, 0.076, 0.022),
        11.8,
        Rgba::rgb(34, 72, 126),
        TextAlign::Right,
        false,
        None,
        None,
    ));

    // White QQ input area
    let in_y = fmt_y + 0.030;
    let in_rect = NormRect::new(r.x + 0.008, in_y, r.w - 0.016, input_h);
    layers.push(Layer::RoundedRect {
        rect: in_rect,
        radius_px: 2.0,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(134, 178, 222)),
        border_width: 1.2,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    qq_input(ime, None, in_rect, false, tc, layers);
    // Bottom classic XP buttons: left 聊天记录(H)/消息模式(T) + right 关闭(C)/发送(S)▾
    let btn_y = r.y + r.h - 0.038;
    for (bx, bw, label) in [
        (r.x + 0.010, 0.082, "聊天记录(H)"),
        (r.x + 0.098, 0.082, "消息模式(T)"),
        (r.x + r.w - 0.158, 0.066, "关闭(C)"),
        (r.x + r.w - 0.086, 0.076, "发送(S) ▾"),
    ] {
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(bx, btn_y, bw, 0.030),
            radius_px: 4.0,
            color: Rgba::rgb(248, 251, 255),
            gradient_end_color: Some(Rgba::rgb(212, 230, 248)),
            border_color: Some(Rgba::rgb(78, 128, 186)),
            border_width: 1.1,
            shadow_color: None,
            shadow_blur_px: 0.0,
            shadow_offset_y: 0.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        layers.push(simple_text(
            label,
            NormRect::new(bx, btn_y + 0.004, bw, 0.024),
            11.5,
            Rgba::rgb(22, 46, 82),
            TextAlign::Center,
            false,
            None,
            None,
        ));
    }
}

fn emit_explorer_window(state: &DesktopState, layers: &mut Vec<Layer>) {
    let r = state.explorer.rect;
    emit_xp_chrome(
        state,
        "explorer",
        r,
        &state.explorer.title,
        SVG_ICON_FOLDER,
        Rgba::rgb(238, 236, 228),
        layers,
    );

    // Classic menu bar
    layers.push(simple_text(
        "文件(F)   编辑(E)   查看(V)   收藏(A)   工具(T)   帮助(H)",
        NormRect::new(r.x + 0.012, r.y + 0.045, r.w - 0.024, 0.029),
        11.2,
        Rgba::rgb(32, 32, 32),
        TextAlign::Left,
        false,
        None,
        None,
    ));
    // Toolbar row (Back / Forward / Up)
    let tb_y = r.y + 0.072;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(r.x + 0.004, tb_y - 0.002, r.w - 0.008, 0.0015),
        color: Rgba::rgb(206, 202, 192),
        border_color: None,
        border_width: 0.0,
    });
    for (ix, svg, lbl) in [
        (r.x + 0.012, SVG_IE_BACK, "后退"),
        (r.x + 0.064, SVG_IE_FORWARD, ""),
        (r.x + 0.092, SVG_ICON_FOLDER, "文件夹"),
    ] {
        layers.push(Layer::SvgInline {
            svg: svg.to_string(),
            rect: NormRect::new(ix, tb_y + 0.004, 0.016, 0.026),
            opacity: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        if !lbl.is_empty() {
            layers.push(simple_text(
                lbl,
                NormRect::new(ix + 0.018, tb_y + 0.007, 0.042, 0.029),
                11.2,
                Rgba::rgb(34, 38, 44),
                TextAlign::Left,
                false,
                None,
                None,
            ));
        }
    }

    // Address bar
    let addr_y = tb_y + 0.036;
    layers.push(simple_text(
        "地址(D)",
        NormRect::new(r.x + 0.012, addr_y + 0.002, 0.046, 0.029),
        11.2,
        Rgba::rgb(68, 68, 68),
        TextAlign::Left,
        false,
        None,
        None,
    ));
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(r.x + 0.056, addr_y, r.w - 0.068, 0.028),
        radius_px: 2.0,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(134, 160, 194)),
        border_width: 1.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(Layer::SvgInline {
        svg: SVG_ICON_FOLDER.to_string(),
        rect: NormRect::new(r.x + 0.060, addr_y + 0.002, 0.012, 0.027),
        opacity: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(simple_text(
        &state.explorer.address,
        NormRect::new(r.x + 0.076, addr_y + 0.002, r.w - 0.094, 0.029),
        11.2,
        Rgba::rgb(24, 28, 36),
        TextAlign::Left,
        false,
        None,
        None,
    ));

    // White content viewport + bottom status bar
    let pane = NormRect::new(r.x + 0.008, addr_y + 0.034, r.w - 0.016, r.h - 0.176);
    layers.push(Layer::RoundedRect {
        rect: pane,
        radius_px: 2.0,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(144, 164, 190)),
        border_width: 1.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    emit_scrollbar(
        state.config.os,
        NormRect::new(
            pane.x + pane.w - 0.013,
            pane.y + 0.001,
            0.012,
            pane.h - 0.002,
        ),
        0.30,
        layers,
    );

    if let Some(vid) = &state.explorer.preview_video {
        layers.push(Layer::Video {
            path: vid.clone(),
            rect: NormRect::new(
                pane.x + 0.014,
                pane.y + 0.014,
                pane.w - 0.038,
                pane.h - 0.028,
            ),
            fit: ImageFit::Contain,
            opacity: 1.0,
            opacity_end: None,
            grayscale: false,
            contrast: 1.0,
            zoom_start: 1.0,
            zoom_end: 1.0,
            trim_start_sec: 0.0,
            speed: 1.0,
            loop_video: true,
            border_color: Some(Rgba::rgb(42, 46, 52)),
            border_width: 1.5,
            visible_start: 0.0,
            visible_end: 1.0,
        });
    } else if let Some(img) = &state.explorer.preview_image {
        layers.push(Layer::Image {
            path: img.clone(),
            rect: NormRect::new(
                pane.x + 0.014,
                pane.y + 0.014,
                pane.w - 0.038,
                pane.h - 0.028,
            ),
            fit: ImageFit::Contain,
            opacity: 1.0,
            opacity_end: None,
            grayscale: false,
            contrast: 1.0,
            zoom_start: 1.0,
            zoom_end: 1.0,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: Some(pane),
        });
    } else {
        let cols = 3;
        let cell_w = (pane.w - 0.068) / cols as f32;
        for (idx, item) in state.explorer.items.iter().take(9).enumerate() {
            let col = (idx % cols) as f32;
            let row = (idx / cols) as f32;
            let ix = pane.x + 0.016 + col * (cell_w + 0.012);
            let iy = pane.y + 0.018 + row * 0.205;
            if iy + 0.16 > pane.y + pane.h {
                break;
            }
            let selected = idx == 0;
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(ix, iy, cell_w, 0.145),
                radius_px: 3.0,
                color: if selected {
                    Rgba::rgb(232, 242, 254)
                } else {
                    Rgba::rgb(248, 250, 252)
                },
                gradient_end_color: None,
                border_color: Some(if selected {
                    Rgba::rgb(49, 106, 197)
                } else {
                    Rgba::rgb(208, 216, 228)
                }),
                border_width: if selected { 2.0 } else { 1.0 },
                shadow_color: None,
                shadow_blur_px: 0.0,
                shadow_offset_y: 0.0,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            if let Some(p) = &item.path {
                layers.push(Layer::Image {
                    path: p.clone(),
                    rect: NormRect::new(ix + 0.006, iy + 0.008, cell_w - 0.012, 0.128),
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.0,
                    zoom_start: 1.0,
                    zoom_end: 1.0,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: Some(pane),
                });
            } else {
                layers.push(Layer::SvgInline {
                    svg: file_icon_svg(&item.name, item.is_video).to_owned(),
                    rect: NormRect::new(ix + cell_w * 0.28, iy + 0.025, cell_w * 0.44, 0.095),
                    opacity: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: 0.0,
                    visible_end: 1.0,
                });
            }
            if selected {
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(ix + 0.006, iy + 0.150, cell_w - 0.012, 0.026),
                    radius_px: 2.0,
                    color: Rgba::rgb(49, 106, 197),
                    gradient_end_color: None,
                    border_color: None,
                    border_width: 0.0,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: 0.0,
                    visible_end: 1.0,
                });
            }
            layers.push(simple_text(
                &item.name,
                NormRect::new(ix, iy + 0.152, cell_w, 0.026),
                11.8,
                if selected {
                    Rgba::rgb(255, 255, 255)
                } else {
                    Rgba::rgb(30, 34, 42)
                },
                TextAlign::Center,
                false,
                None,
                None,
            ));
        }
    }

    // Bottom XP status bar
    let sb_y = r.y + r.h - 0.028;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(r.x + 0.004, sb_y, r.w - 0.008, 0.024),
        color: Rgba::rgb(236, 233, 216),
        border_color: Some(Rgba::rgb(198, 194, 180)),
        border_width: 0.8,
    });
    let count_str = if state.explorer.items.is_empty() {
        "正在查看媒体文件 · 我的电脑".to_string()
    } else {
        format!("{} 个对象   (已选定 1 个项目)", state.explorer.items.len())
    };
    layers.push(simple_text(
        &count_str,
        NormRect::new(r.x + 0.014, sb_y - 0.001, r.w - 0.028, 0.027),
        10.8,
        Rgba::rgb(52, 54, 60),
        TextAlign::Left,
        false,
        None,
        None,
    ));
}

fn emit_browser_window(state: &DesktopState, tc: &mut TextCompiler, layers: &mut Vec<Layer>) {
    let r = state.browser.rect;
    emit_xp_chrome(
        state,
        "browser",
        r,
        &state.browser.page_title,
        SVG_ICON_IE,
        Rgba::rgb(238, 236, 228),
        layers,
    );

    // IE6 menu bar
    layers.push(simple_text(
        "文件(F)   编辑(E)   查看(V)   收藏(A)   工具(T)   帮助(H)",
        NormRect::new(r.x + 0.012, r.y + 0.045, r.w - 0.024, 0.029),
        11.2,
        Rgba::rgb(32, 32, 32),
        TextAlign::Left,
        false,
        None,
        None,
    ));
    // IE6 SVG toolbar (Back, Forward, Refresh, Home)
    let tb_y = r.y + 0.072;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(r.x + 0.004, tb_y - 0.002, r.w - 0.008, 0.0015),
        color: Rgba::rgb(206, 202, 192),
        border_color: None,
        border_width: 0.0,
    });
    for (ix, svg, lbl) in [
        (r.x + 0.012, SVG_IE_BACK, "后退"),
        (r.x + 0.062, SVG_IE_FORWARD, ""),
        (r.x + 0.088, SVG_IE_REFRESH, "刷新"),
        (r.x + 0.138, SVG_IE_HOME, "主页"),
    ] {
        layers.push(Layer::SvgInline {
            svg: svg.to_string(),
            rect: NormRect::new(ix, tb_y + 0.004, 0.017, 0.027),
            opacity: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        if !lbl.is_empty() {
            layers.push(simple_text(
                lbl,
                NormRect::new(ix + 0.019, tb_y + 0.007, 0.036, 0.029),
                11.2,
                Rgba::rgb(34, 38, 44),
                TextAlign::Left,
                false,
                None,
                None,
            ));
        }
    }

    // Address bar with IE icon + green "转到" pill
    let addr_y = tb_y + 0.036;
    layers.push(simple_text(
        "地址(D)",
        NormRect::new(r.x + 0.012, addr_y + 0.002, 0.046, 0.029),
        11.2,
        Rgba::rgb(68, 68, 68),
        TextAlign::Left,
        false,
        None,
        None,
    ));
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(r.x + 0.056, addr_y, r.w - 0.106, 0.029),
        radius_px: 2.0,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(134, 160, 194)),
        border_width: 1.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(Layer::SvgInline {
        svg: SVG_ICON_IE.to_string(),
        rect: NormRect::new(r.x + 0.060, addr_y + 0.002, 0.012, 0.027),
        opacity: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(simple_text(
        &state.browser.url,
        NormRect::new(r.x + 0.076, addr_y + 0.002, r.w - 0.130, 0.029),
        11.5,
        Rgba::rgb(30, 34, 42),
        TextAlign::Left,
        false,
        None,
        None,
    ));
    // Green "转到" button
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(r.x + r.w - 0.044, addr_y + 0.001, 0.036, 0.027),
        radius_px: 3.0,
        color: Rgba::rgb(82, 184, 68),
        gradient_end_color: Some(Rgba::rgb(46, 138, 38)),
        border_color: Some(Rgba::rgb(36, 108, 30)),
        border_width: 0.9,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(simple_text(
        "转到",
        NormRect::new(r.x + r.w - 0.044, addr_y + 0.002, 0.036, 0.029),
        11.0,
        Rgba::rgb(255, 255, 255),
        TextAlign::Center,
        true,
        None,
        None,
    ));

    // White web page canvas + classic right scrollbar
    let page = NormRect::new(r.x + 0.008, addr_y + 0.035, r.w - 0.016, r.h - 0.178);
    layers.push(Layer::RoundedRect {
        rect: page,
        radius_px: 2.0,
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(148, 166, 190)),
        border_width: 1.0,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    emit_scrollbar(
        state.config.os,
        NormRect::new(
            page.x + page.w - 0.013,
            page.y + 0.001,
            0.012,
            page.h - 0.002,
        ),
        0.22,
        layers,
    );

    browser_page(state, tc, layers, page);
    // Classic IE6 XP bottom status bar ("完毕" | "Internet")
    let sb_y = r.y + r.h - 0.028;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(r.x + 0.004, sb_y, r.w - 0.008, 0.024),
        color: Rgba::rgb(236, 233, 216),
        border_color: Some(Rgba::rgb(198, 194, 180)),
        border_width: 0.8,
    });
    layers.push(simple_text(
        "完毕",
        NormRect::new(r.x + 0.014, sb_y - 0.001, 0.080, 0.027),
        10.8,
        Rgba::rgb(46, 48, 54),
        TextAlign::Left,
        false,
        None,
        None,
    ));
    layers.push(simple_text(
        "Internet",
        NormRect::new(r.x + r.w - 0.10, sb_y - 0.001, 0.086, 0.030),
        10.8,
        Rgba::rgb(46, 48, 54),
        TextAlign::Center,
        false,
        None,
        None,
    ));
}

fn emit_terminal_window(state: &DesktopState, tc: &mut TextCompiler, layers: &mut Vec<Layer>) {
    let r = state.terminal.rect;
    emit_xp_chrome(
        state,
        "terminal",
        r,
        &state.terminal.title,
        SVG_ICON_TERMINAL,
        Rgba::rgb(14, 16, 20),
        layers,
    );

    let body = NormRect::new(r.x + 0.006, r.y + 0.048, r.w - 0.012, r.h - 0.054);
    layers.push(Layer::SolidRect {
        rect: body,
        color: Rgba::rgb(12, 14, 18),
        border_color: None,
        border_width: 0.0,
    });

    let mut cy = body.y + 0.018;
    let clip = Some(body);
    if !state.terminal.command.is_empty() {
        layers.push(Layer::TextBox {
            reading_role: None,
            text: format!("C:\\> {}", state.terminal.command),
            rect: NormRect::new(body.x + 0.018, cy, body.w - 0.036, 0.032),
            font_size: 13.5,
            line_height: 1.35,
            color: Rgba::rgb(184, 236, 194),
            font_family: Some("monospace".into()),
            bold: true,
            align: TextAlign::Left,
            typewriter: None,
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: None,
            strikethrough: None,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: clip,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
        cy += 0.038;
    }

    if let Some(at) = &state.terminal.alert_title {
        let ab = state.terminal.alert_body.as_deref().unwrap_or("");
        let ab_h = if ab.is_empty() {
            0.0
        } else {
            measure_norm_h(tc, ab, body.w - 0.064, 14.8, 1.44, false)
        };
        let box_h = 0.086 + ab_h + 0.024;
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(body.x + 0.012, cy, body.w - 0.024, box_h),
            radius_px: 5.0,
            color: Rgba::rgb(168, 22, 28),
            gradient_end_color: Some(Rgba::rgb(122, 14, 20)),
            border_color: Some(Rgba::rgb(240, 88, 88)),
            border_width: 1.6,
            shadow_color: Some(Rgba::new(0, 0, 0, 90)),
            shadow_blur_px: 10.0,
            shadow_offset_y: 3.0,
            clip_rect: clip,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        layers.push(Layer::SvgInline {
            svg: SVG_ALERT_RED.to_string(),
            rect: NormRect::new(body.x + 0.024, cy + 0.022, 0.022, 0.036),
            opacity: 1.0,
            clip_rect: clip,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        layers.push(scrolled_text(
            at,
            NormRect::new(body.x + 0.052, cy + 0.020, body.w - 0.076, 0.044),
            21.5,
            Rgba::rgb(255, 255, 255),
            TextAlign::Left,
            true,
            clip,
            0.0,
            0.0,
        ));
        if !ab.is_empty() {
            layers.push(scrolled_text(
                ab,
                NormRect::new(body.x + 0.026, cy + 0.074, body.w - 0.052, ab_h + 0.010),
                14.8,
                Rgba::rgb(255, 228, 228),
                TextAlign::Left,
                false,
                clip,
                0.0,
                0.0,
            ));
        }
        cy += box_h + 0.022;
    }

    for line in &state.terminal.logs {
        layers.push(Layer::TextBox {
            reading_role: None,
            text: line.clone(),
            rect: NormRect::new(body.x + 0.018, cy, body.w - 0.036, 0.028),
            font_size: 12.2,
            line_height: 1.35,
            color: Rgba::rgb(154, 176, 198),
            font_family: Some("monospace".into()),
            bold: false,
            align: TextAlign::Left,
            typewriter: None,
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: None,
            strikethrough: None,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: clip,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
        cy += 0.029;
    }

    if let Some(det) = &state.terminal.alert_detail {
        layers.push(scrolled_text(
            det,
            NormRect::new(
                body.x + 0.018,
                body.y + body.h - 0.042,
                body.w - 0.036,
                0.028,
            ),
            12.5,
            Rgba::rgb(240, 190, 92),
            TextAlign::Left,
            false,
            clip,
            0.0,
            0.0,
        ));
    }
}

/// Complete Windows XP Luna window frame with icon, glass highlight band, and all 3 caption buttons (`_ □ ×`).
fn emit_xp_chrome(
    state: &DesktopState,
    id: &str,
    r: NormRect,
    title: &str,
    icon_svg: &str,
    body_bg: Rgba,
    layers: &mut Vec<Layer>,
) {
    let active = focused(state, id);
    let os = state.config.os;
    let classic = os == DesktopOs::XpClassic;
    let (w, h) = (r.w * REF_W, r.h * REF_H);
    let fill = if classic && id != "terminal" {
        Rgba::rgb(212, 208, 200)
    } else {
        body_bg
    };
    layers.push(Layer::RoundedRect {
        rect: r,
        radius_px: if classic { 0. } else { 7. },
        color: fill,
        gradient_end_color: None,
        border_color: None,
        border_width: 0.,
        shadow_color: (!classic).then_some(Rgba::new(0, 0, 0, 104)),
        shadow_blur_px: 12.,
        shadow_offset_y: 5.,
        clip_rect: None,
        scroll_y_start: 0.,
        scroll_y_end: 0.,
        visible_start: 0.,
        visible_end: 1.,
    });
    let (edge, base, glow) = match (os, active) {
        (DesktopOs::XpClassic, true) => ("#444138", "#0a246a", "#6594c5"),
        (DesktopOs::XpClassic, false) => ("#444138", "#777774", "#b1afa9"),
        (DesktopOs::DarkMonitor, true) => ("#52878c", "#233845", "#436574"),
        (DesktopOs::DarkMonitor, false) => ("#34404a", "#222933", "#313d4a"),
        (_, true) => ("#063bba", "#0754e7", "#65abff"),
        (_, false) => ("#506fae", "#7798d6", "#b1cdf7"),
    };
    let mut svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}">"##);
    if classic {
        svg.push_str(&format!(r##"<defs><linearGradient id="cap"><stop stop-color="{base}"/><stop offset="1" stop-color="{glow}"/></linearGradient></defs>
            <path stroke="white" stroke-width="3" d="M0 {h}V0H{w}" fill="none"/><path stroke="{edge}" stroke-width="3" d="M0 {h}H{w}V0" fill="none"/>
            <path stroke="#89877f" fill="none" d="M2 {}H{}V2"/><rect x="3" y="3" width="{}" height="27" fill="url(#cap)"/>"##,h-2.,w-2.,w-6.));
    } else {
        svg.push_str(&format!(r##"<defs><linearGradient id="cap" x2="0" y2="1"><stop stop-color="{edge}"/><stop offset=".1" stop-color="{glow}"/><stop offset=".26" stop-color="{base}"/><stop offset=".78" stop-color="{base}"/><stop offset="1" stop-color="{edge}"/></linearGradient>
        <linearGradient id="button" x2=".45" y2="1"><stop stop-color="white" stop-opacity=".72"/><stop offset=".52" stop-color="white" stop-opacity=".06"/><stop offset="1" stop-opacity=".25"/></linearGradient></defs>
        <rect x="1.5" y="1.5" width="{}" height="{}" rx="6" fill="none" stroke="{edge}" stroke-width="3"/>
        <path d="M0 31V9Q0 0 9 0H{}Q{w} 0 {w} 9V31Z" fill="url(#cap)"/>
        <path d="M2 26V9Q2 2 10 2H{}" fill="none" stroke="white" opacity=".42"/>"##,w-3.,h-3.,w-9.,w-9.));
    }
    for (i, path) in ["M5 15H14", "M5 6H16V15H5ZM5 8H16", "M5 5L16 16M5 16L16 5"]
        .iter()
        .enumerate()
    {
        let x = w - 76. + i as f32 * 24.;
        let glyph = if classic { "#111" } else { "#fff" };
        if classic {
            svg.push_str(&bevel(x, 6., 21., 20., false));
        } else {
            let face = if i == 2 && active {
                "#ec4523"
            } else if i == 2 {
                "#cf897e"
            } else {
                base
            };
            svg.push_str(&format!(r##"<rect x="{x}" y="5" width="21" height="21" rx="3" fill="{face}" stroke="white"/><rect x="{x}" y="5" width="21" height="21" rx="3" fill="url(#button)"/>"##));
        }
        svg.push_str(&format!(r##"<path transform="translate({x} 5)" stroke="{glyph}" stroke-width="2" fill="none" d="{path}"/>"##));
    }
    svg.push_str("</svg>");
    layers.push(ornament(svg, r));
    layers.push(ornament(
        icon_svg,
        NormRect::new(r.x + 0.008, r.y + 0.008, 0.016, 0.027),
    ));
    layers.push(simple_text(
        &caption(title, ((w - 128.) / 8.) as usize),
        NormRect::new(r.x + 0.029, r.y + 0.009, r.w - 0.100, 0.029),
        13.5,
        if active {
            Rgba::rgb(255, 255, 255)
        } else {
            Rgba::rgb(235, 239, 248)
        },
        TextAlign::Left,
        true,
        (!classic).then_some(Rgba::new(8, 34, 88, 180)),
        None,
    ));
}

fn emit_scrollbar(os: DesktopOs, rect: NormRect, thumb_pos: f32, layers: &mut Vec<Layer>) {
    let h = rect.h * REF_H;
    let t = (h * 0.28).clamp(24., 100.);
    let y = 16. + (h - 32. - t).max(0.) * thumb_pos.clamp(0., 1.);
    let (track, face, ink) = match os {
        DesktopOs::XpClassic => ("#eeeae4", "#d4d0c8", "#111"),
        DesktopOs::XpBliss => ("#f2f2eb", "#afc9f8", "#375795"),
        DesktopOs::DarkMonitor => ("#24303c", "#43596d", "#b4dae1"),
    };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 {h}"><rect width="16" height="{h}" fill="{track}"/>"##
    );
    for (top, height) in [(1., 14.), (y, t), (h - 15., 14.)] {
        if os == DesktopOs::XpClassic {
            svg.push_str(&bevel(1., top, 14., height, false));
        } else {
            svg.push_str(&format!(r##"<rect x="1" y="{top}" width="14" height="{height}" rx="2" fill="{face}" stroke="{ink}" stroke-width=".65"/><path d="M3 {}v{}" stroke="white" opacity=".7"/>"##,top+1.,height-2.));
        }
    }
    svg.push_str(&format!(r##"<path fill="{ink}" d="M4 10L8 5L12 10Z M4 {}l4 5 4-5Z"/><path stroke="{ink}" d="M5 {}h6m-6 3h6m-6 3h6"/></svg>"##,h-10.,y+t/2.-3.));
    layers.push(ornament(svg, rect));
}

fn emit_viewport_subtitle(text: &str, active_cam: (f32, f32, f32), layers: &mut Vec<Layer>) {
    let (cx, cy, zoom) = active_cam;
    let z = zoom.max(1.0);
    let vw = 1.0 / z;
    let vh = 1.0 / z;
    let ox = (cx - vw * 0.5).clamp(0.0, (1.0 - vw).max(0.0));
    let oy = (cy - vh * 0.5).clamp(0.0, (1.0 - vh).max(0.0));

    let bar_h = 0.060 * vh;
    let bar_y = oy + 0.866 * vh;
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(ox + 0.13 * vw, bar_y, 0.74 * vw, bar_h),
        radius_px: 8.0 / z,
        color: Rgba::new(10, 12, 16, 182),
        gradient_end_color: None,
        border_color: Some(Rgba::new(255, 255, 255, 24)),
        border_width: 0.8 / z,
        shadow_color: None,
        shadow_blur_px: 0.0,
        shadow_offset_y: 0.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(Layer::TextBox {
        reading_role: Some(vstruc_core::ReadingRole::Subtitle),
        text: text.to_string(),
        rect: NormRect::new(ox + 0.145 * vw, bar_y + 0.011 * vh, 0.71 * vw, bar_h),
        font_size: (21.0 / z).max(9.0),
        line_height: 1.35,
        color: Rgba::rgb(248, 248, 246),
        font_family: Some(SCREENLIFE_SANS.into()),
        bold: false,
        align: TextAlign::Center,
        typewriter: None,
        redact_words: vec![],
        corrupt: None,
        glow_color: None,
        glow_radius: 0,
        shadow_color: Some(Rgba::new(0, 0, 0, 220)),
        strikethrough: None,
        visible_start: 0.0,
        visible_end: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        highlight_bg: None,
    });
}

fn measure_norm_bounds(
    tc: &mut TextCompiler,
    text: &str,
    width_norm: f32,
    font_size_720: f32,
    line_height: f32,
    bold: bool,
) -> (f32, f32) {
    let (px_w, px_h) = tc.measure_text_bounds(
        text,
        (width_norm * REF_W).max(32.0),
        font_size_720,
        line_height,
        Some(SCREENLIFE_SANS),
        bold,
    );
    (
        (px_w / REF_W).min(width_norm),
        (px_h / REF_H).max(font_size_720 * line_height / REF_H),
    )
}

fn measure_norm_h(
    tc: &mut TextCompiler,
    text: &str,
    width_norm: f32,
    font_size_720: f32,
    line_height: f32,
    bold: bool,
) -> f32 {
    measure_norm_bounds(tc, text, width_norm, font_size_720, line_height, bold).1
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn simple_text(
    text: &str,
    rect: NormRect,
    font_size: f32,
    color: Rgba,
    align: TextAlign,
    bold: bool,
    shadow_color: Option<Rgba>,
    family: Option<&str>,
) -> Layer {
    Layer::TextBox {
        reading_role: None,
        text: text.to_string(),
        rect,
        font_size,
        line_height: 1.35,
        color,
        font_family: Some(family.unwrap_or(SCREENLIFE_SANS).to_string()),
        bold,
        align,
        typewriter: None,
        redact_words: vec![],
        corrupt: None,
        glow_color: None,
        glow_radius: 0,
        shadow_color,
        strikethrough: None,
        visible_start: 0.0,
        visible_end: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        highlight_bg: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn scrolled_text_family(
    text: &str,
    rect: NormRect,
    font_size: f32,
    color: Rgba,
    align: TextAlign,
    bold: bool,
    family: &str,
    clip_rect: Option<NormRect>,
    scroll_y_start: f32,
    scroll_y_end: f32,
) -> Layer {
    Layer::TextBox {
        reading_role: None,
        text: text.to_string(),
        rect,
        font_size,
        line_height: 1.44,
        color,
        font_family: Some(family.into()),
        bold,
        align,
        typewriter: None,
        redact_words: vec![],
        corrupt: None,
        glow_color: None,
        glow_radius: 0,
        shadow_color: None,
        strikethrough: None,
        visible_start: 0.0,
        visible_end: 1.0,
        clip_rect,
        scroll_y_start,
        scroll_y_end,
        highlight_bg: None,
    }
}

fn scrolled_text(
    text: &str,
    rect: NormRect,
    font_size: f32,
    color: Rgba,
    align: TextAlign,
    bold: bool,
    clip_rect: Option<NormRect>,
    scroll_y_start: f32,
    scroll_y_end: f32,
) -> Layer {
    scrolled_text_family(
        text,
        rect,
        font_size,
        color,
        align,
        bold,
        SCREENLIFE_SANS,
        clip_rect,
        scroll_y_start,
        scroll_y_end,
    )
}

#[cfg(test)]
mod shell_tests {
    use super::*;
    #[test]
    fn foreground_switches_without_reordering_task_buttons() {
        for os in [
            DesktopOs::XpBliss,
            DesktopOs::XpClassic,
            DesktopOs::DarkMonitor,
        ] {
            let mut state = DesktopState::new(
                crate::schema::DesktopConfig {
                    os,
                    wallpaper: Some("custom.png".into()),
                    ..Default::default()
                },
                "19:28".into(),
            );
            state.resolved_wallpaper = Some("generated.png".into());
            let mut layers = vec![];
            emit_wallpaper(&state, &mut layers);
            assert!(
                matches!(&layers[0],Layer::Image{path,..} if path==std::path::Path::new("custom.png"))
            );
            state.qq.open = true;
            state.explorer.open = true;
            state.focus("qq");
            state.focus("explorer");
            let before = state.open_taskbar_tabs();
            let shell = |state: &DesktopState| {
                let mut layers = vec![];
                emit_xp_taskbar(state, &mut layers);
                emit_xp_chrome(
                    state,
                    "qq",
                    state.qq.rect,
                    "QQ",
                    SVG_ICON_QQ,
                    Rgba::rgb(255, 255, 255),
                    &mut layers,
                );
                layers
                    .into_iter()
                    .filter_map(|l| {
                        if let Layer::SvgInline { svg, rect, .. } = l {
                            (rect.w > 0.4).then_some(svg)
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            };
            let old = shell(&state);
            state.focus("qq");
            let new = shell(&state);
            assert_eq!(before, state.open_taskbar_tabs());
            assert_eq!(new.len(), 2);
            assert_ne!(old[0], new[0]);
            assert_ne!(old[1], new[1]);
        }
    }
}

pub(crate) fn browser_page(
    state: &DesktopState,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
    page: NormRect,
) {
    let inner_w = page.w - 0.014;
    // Classic 2008 Chinese portal crimson header banner
    layers.push(Layer::SolidRect {
        rect: NormRect::new(page.x, page.y, inner_w, 0.064),
        color: Rgba::rgb(168, 28, 32),
        border_color: None,
        border_width: 0.0,
    });
    layers.push(simple_text(
        &state.browser.site_header,
        NormRect::new(page.x + 0.020, page.y + 0.012, inner_w - 0.040, 0.046),
        21.5,
        Rgba::rgb(255, 255, 255),
        TextAlign::Left,
        true,
        None,
        None,
    ));

    let nav_y = page.y + 0.064;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(page.x, nav_y, inner_w, 0.036),
        color: Rgba::rgb(244, 244, 244),
        border_color: Some(Rgba::rgb(218, 218, 218)),
        border_width: 1.0,
    });
    let nav_line = state.browser.nav_tabs.join("      ");
    layers.push(simple_text(
        &nav_line,
        NormRect::new(page.x + 0.020, nav_y + 0.004, inner_w - 0.040, 0.032),
        13.0,
        Rgba::rgb(46, 46, 46),
        TextAlign::Left,
        true,
        None,
        None,
    ));

    let mut cy = nav_y + 0.052;
    let clip = Some(NormRect::new(page.x, page.y, inner_w, page.h));

    if let Some(sec) = &state.browser.section_title {
        layers.push(scrolled_text(
            sec,
            NormRect::new(page.x + 0.022, cy, inner_w - 0.044, 0.030),
            16.0,
            Rgba::rgb(168, 28, 32),
            TextAlign::Left,
            true,
            clip,
            0.0,
            0.0,
        ));
        cy += 0.034;
        layers.push(Layer::SolidRect {
            rect: NormRect::new(page.x + 0.022, cy, inner_w - 0.044, 0.0025),
            color: Rgba::rgb(168, 28, 32),
            border_color: None,
            border_width: 0.0,
        });
        cy += 0.016;
    }

    for (idx, hl) in state.browser.headlines.iter().enumerate() {
        let color = if idx == 0 {
            Rgba::rgb(18, 46, 128)
        } else {
            Rgba::rgb(34, 34, 34)
        };
        layers.push(scrolled_text(
            &format!("•  {}", hl),
            NormRect::new(page.x + 0.024, cy, inner_w - 0.048, 0.034),
            15.0,
            color,
            TextAlign::Left,
            idx == 0,
            clip,
            0.0,
            0.0,
        ));
        cy += 0.045;
    }

    if let Some(pt) = &state.browser.post_title {
        layers.push(scrolled_text(
            pt,
            NormRect::new(page.x + 0.022, cy, inner_w - 0.044, 0.038),
            17.0,
            Rgba::rgb(18, 56, 134),
            TextAlign::Left,
            true,
            clip,
            0.0,
            0.0,
        ));
        cy += 0.040;
    }
    if let Some(pm) = &state.browser.post_meta {
        layers.push(scrolled_text(
            pm,
            NormRect::new(page.x + 0.022, cy, inner_w - 0.044, 0.024),
            11.8,
            Rgba::rgb(132, 136, 142),
            TextAlign::Left,
            false,
            clip,
            0.0,
            0.0,
        ));
        cy += 0.032;
    }
    if let Some(pb) = &state.browser.post_body {
        let bh = measure_norm_h(tc, pb, inner_w - 0.048, 14.5, 1.52, false);
        layers.push(scrolled_text(
            pb,
            NormRect::new(page.x + 0.022, cy, inner_w - 0.048, bh + 0.010),
            14.5,
            Rgba::rgb(28, 30, 34),
            TextAlign::Left,
            false,
            clip,
            0.0,
            0.0,
        ));
        cy += bh + 0.018;
    }
    if let Some(img) = &state.browser.post_image {
        let rem_h = (page.y + page.h - cy - 0.016).clamp(0.10, 0.26);
        layers.push(Layer::Image {
            path: img.clone(),
            rect: NormRect::new(page.x + 0.024, cy, 0.16, rem_h),
            fit: ImageFit::Cover,
            opacity: 1.0,
            opacity_end: None,
            grayscale: false,
            contrast: 1.0,
            zoom_start: 1.0,
            zoom_end: 1.0,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: clip,
        });
    }
}

pub(crate) fn qq_input(
    ime: Option<&ImeOverlayState>,
    track: Option<&InputTrack>,
    in_rect: NormRect,
    is_xp: bool,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
) {
    let font = if is_xp {
        crate::xp::XP_FONT
    } else {
        SCREENLIFE_SANS
    };
    let emit_frame = |active_ime: &ImeOverlayState,
                      vis_start: f32,
                      vis_end: f32,
                      show_static_caret: bool,
                      tc: &mut TextCompiler,
                      layers: &mut Vec<Layer>| {
        let display_text = if show_static_caret && !active_ime.animate_typewriter {
            format!("{}|", active_ime.typed_text)
        } else {
            active_ime.typed_text.clone()
        };
        if !display_text.is_empty() {
            layers.push(Layer::TextBox {
                reading_role: None,
                text: display_text,
                rect: NormRect::new(
                    in_rect.x + 0.010,
                    in_rect.y + 0.010,
                    in_rect.w - 0.020,
                    in_rect.h - 0.016,
                ),
                font_size: 14.5,
                line_height: 1.38,
                color: Rgba::rgb(20, 22, 26),
                font_family: Some(font.into()),
                bold: false,
                align: TextAlign::Left,
                typewriter: if active_ime.animate_typewriter {
                    Some(TypewriterSpec {
                        start: 0.06,
                        end: 0.82,
                        show_cursor: true,
                    })
                } else {
                    None
                },
                redact_words: vec![],
                corrupt: None,
                glow_color: None,
                glow_radius: 0,
                shadow_color: None,
                strikethrough: None,
                visible_start: vis_start,
                visible_end: vis_end,
                clip_rect: Some(in_rect),
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });
        }
        if let Some(py) = &active_ime.pinyin {
            if !py.is_empty() && !active_ime.choices.is_empty() {
                let popup_rect = sogou_ime_rect(
                    in_rect,
                    &active_ime.typed_text,
                    py,
                    &active_ime.choices,
                    font,
                    tc,
                );
                let ime_s = vis_start.max(active_ime.ime_vis_start);
                let ime_e = vis_end.min(active_ime.ime_vis_end);
                if ime_e >= ime_s {
                    emit_ime_popup(
                        popup_rect,
                        py,
                        &active_ime.choices,
                        ime_s,
                        ime_e,
                        tc,
                        layers,
                    );
                }
            }
        }
    };

    if let Some(t) = track {
        for frame in &t.frames {
            if frame.ime.target == "qq" {
                emit_frame(&frame.ime, frame.start, frame.end, true, tc, layers);
            }
        }
        return;
    }
    if let Some(active_ime) = ime.filter(|i| i.target == "qq") {
        emit_frame(active_ime, 0.0, 1.0, false, tc, layers);
    }
}
