//! Additional built-in desktop software windows for V2.5:
//! 1. Mail client (Outlook Express / Apple Mail)
//! 2. Music player (千千静听 / Classic iTunes)
//! 3. Notes / Sticky Note (XP 便签 / macOS Yellow Legal Pad Notes)
//! 4. Modern Desktop Chat (WeChat / macOS iMessage)

use crate::macos::emit_macos_window_frame;
use crate::schema::{DesktopOs, PhoneChatMessage, PhoneChatStyle, TextCardTheme, TimeJumpSpec};
use crate::state::DesktopState;
use crate::widgets::{focused, measure_norm_h, ornament, scrolled_text, simple_text};
use vstruc_core::{Layer, NormRect, ReadingRole, Rgba, TextAlign, TypewriterSpec};
use vstruc_render::text::TextCompiler;

const REF_W: f32 = 1280.0;
const REF_H: f32 = 720.0;

fn emit_app_frame(
    state: &DesktopState,
    win_id: &str,
    rect: NormRect,
    title: &str,
    body_bg: Rgba,
    layers: &mut Vec<Layer>,
) -> NormRect {
    if state.config.os == DesktopOs::MacOsAqua {
        return emit_macos_window_frame(state, win_id, rect, title, body_bg, layers);
    }
    // Windows XP Luna / Classic / DarkMonitor window chrome
    let active = focused(state, win_id);
    let title_h = 28.0 / REF_H;
    let title_bg = match (state.config.os, active) {
        (DesktopOs::DarkMonitor, true) => Rgba::rgb(34, 46, 62),
        (DesktopOs::DarkMonitor, false) => Rgba::rgb(26, 32, 42),
        (DesktopOs::XpClassic, true) => Rgba::rgb(10, 36, 106),
        (DesktopOs::XpClassic, false) => Rgba::rgb(128, 128, 128),
        (_, true) => Rgba::rgb(18, 92, 214),
        (_, false) => Rgba::rgb(120, 152, 210),
    };
    layers.push(Layer::RoundedRect {
        rect,
        radius_px: 7.0,
        color: body_bg,
        gradient_end_color: None,
        border_color: Some(title_bg),
        border_width: 2.0,
        shadow_color: Some(Rgba::new(0, 0, 0, 115)),
        shadow_blur_px: 18.0,
        shadow_offset_y: 8.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(rect.x, rect.y, rect.w, title_h),
        radius_px: 6.0,
        color: title_bg,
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
    layers.push(simple_text(
        title,
        NormRect::new(
            rect.x + 0.010,
            rect.y + 0.006,
            rect.w - 0.075,
            title_h - 0.006,
        ),
        12.4,
        Rgba::rgb(255, 255, 255),
        TextAlign::Left,
        true,
        Some(Rgba::new(0, 0, 0, 140)),
        None,
    ));
    // Crisp XP close button box
    layers.push(ornament(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 22 20"><rect x="1" y="1" width="20" height="18" rx="3" fill="#D94E3B" stroke="#FFFFFF" stroke-width="1"/><path d="M7 6L15 14M15 6L7 14" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round"/></svg>"##,
        NormRect::new(rect.x + rect.w - 0.022, rect.y + 0.005, 0.017, 0.026),
    ));
    NormRect::new(
        rect.x + 0.002,
        rect.y + title_h,
        (rect.w - 0.004).max(0.04),
        (rect.h - title_h - 0.003).max(0.04),
    )
}

/// 1. Mail Client (Outlook Express / Apple Mail)
pub(crate) fn emit_mail_window(state: &DesktopState, layers: &mut Vec<Layer>) {
    let m = &state.mail;
    let body = emit_app_frame(
        state,
        "mail",
        m.rect,
        &m.title,
        Rgba::rgb(255, 255, 255),
        layers,
    );
    let left_w = body.w * 0.36;
    let right_x = body.x + left_w;
    let right_w = body.w - left_w;

    // Left inbox sidebar
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x, body.y, left_w, body.h),
        color: Rgba::rgb(242, 245, 250),
        border_color: None,
        border_width: 0.0,
    });
    layers.push(Layer::SolidRect {
        rect: NormRect::new(right_x, body.y, 1.0 / REF_W, body.h),
        color: Rgba::rgb(206, 212, 224),
        border_color: None,
        border_width: 0.0,
    });
    layers.push(simple_text(
        "收件箱",
        NormRect::new(body.x + 0.010, body.y + 0.012, left_w - 0.020, 0.024),
        12.0,
        Rgba::rgb(68, 76, 92),
        TextAlign::Left,
        true,
        None,
        None,
    ));

    let mut iy = body.y + 0.044;
    for (idx, item) in m.inbox.iter().take(6).enumerate() {
        let sel = idx == m.selected_index;
        let row_h = 0.068;
        if iy + row_h > body.y + body.h - 0.006 {
            break;
        }
        if sel {
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(body.x + 0.006, iy, left_w - 0.012, row_h),
                radius_px: 6.0,
                color: Rgba::rgb(46, 118, 228),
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
        if item.unread && !sel {
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(body.x + 0.008, iy + 0.014, 0.006, 0.010),
                radius_px: 4.0,
                color: Rgba::rgb(46, 118, 228),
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
        let fg = if sel {
            Rgba::rgb(255, 255, 255)
        } else {
            Rgba::rgb(24, 28, 36)
        };
        let sub_fg = if sel {
            Rgba::rgb(225, 236, 255)
        } else {
            Rgba::rgb(104, 110, 124)
        };
        layers.push(simple_text(
            &item.sender,
            NormRect::new(body.x + 0.018, iy + 0.008, left_w - 0.068, 0.022),
            11.4,
            fg,
            TextAlign::Left,
            true,
            None,
            None,
        ));
        layers.push(simple_text(
            &item.time,
            NormRect::new(body.x + left_w - 0.056, iy + 0.008, 0.044, 0.020),
            9.8,
            sub_fg,
            TextAlign::Right,
            false,
            None,
            None,
        ));
        layers.push(simple_text(
            &item.subject,
            NormRect::new(body.x + 0.018, iy + 0.032, left_w - 0.028, 0.028),
            10.8,
            sub_fg,
            TextAlign::Left,
            false,
            None,
            None,
        ));
        iy += row_h + 0.006;
    }

    // Right mail reader pane
    let pad = 0.016;
    layers.push(simple_text(
        &m.subject,
        NormRect::new(right_x + pad, body.y + 0.016, right_w - pad * 2.0, 0.036),
        15.2,
        Rgba::rgb(20, 24, 32),
        TextAlign::Left,
        true,
        None,
        None,
    ));
    layers.push(simple_text(
        &format!("发件人：{}    时间：{}", m.from, m.date),
        NormRect::new(right_x + pad, body.y + 0.054, right_w - pad * 2.0, 0.024),
        11.0,
        Rgba::rgb(96, 102, 116),
        TextAlign::Left,
        false,
        None,
        None,
    ));
    layers.push(Layer::SolidRect {
        rect: NormRect::new(
            right_x + pad,
            body.y + 0.084,
            right_w - pad * 2.0,
            1.0 / REF_H,
        ),
        color: Rgba::rgb(224, 228, 236),
        border_color: None,
        border_width: 0.0,
    });
    let body_clip = Some(NormRect::new(
        right_x + pad,
        body.y + 0.094,
        right_w - pad * 2.0,
        (body.h - 0.145).max(0.06),
    ));
    layers.push(scrolled_text(
        &m.body,
        body_clip.unwrap(),
        12.8,
        Rgba::rgb(34, 38, 46),
        TextAlign::Left,
        false,
        body_clip,
        0.0,
        0.0,
    ));
    if let Some(att) = &m.attachment {
        let ay = body.y + body.h - 0.044;
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(right_x + pad, ay, (right_w - pad * 2.0).min(0.24), 0.032),
            radius_px: 8.0,
            color: Rgba::rgb(242, 246, 252),
            gradient_end_color: None,
            border_color: Some(Rgba::rgb(192, 206, 230)),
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
        layers.push(simple_text(
            &format!("附件：{att}"),
            NormRect::new(right_x + pad + 0.010, ay + 0.007, 0.22, 0.022),
            11.0,
            Rgba::rgb(36, 78, 152),
            TextAlign::Left,
            true,
            None,
            None,
        ));
    }
}

/// 2. Music Player (千千静听 / Classic iTunes)
pub(crate) fn emit_music_player_window(state: &DesktopState, layers: &mut Vec<Layer>) {
    let mp = &state.music_player;
    let is_mac = state.config.os == DesktopOs::MacOsAqua;
    let bg = if is_mac {
        Rgba::rgb(236, 238, 242)
    } else {
        Rgba::rgb(24, 28, 36)
    };
    let ink = if is_mac {
        Rgba::rgb(28, 32, 38)
    } else {
        Rgba::rgb(236, 242, 252)
    };
    let muted = if is_mac {
        Rgba::rgb(102, 108, 118)
    } else {
        Rgba::rgb(142, 156, 178)
    };
    let body = emit_app_frame(state, "music_player", mp.rect, &mp.title, bg, layers);

    // Album / vinyl disc SVG badge
    let disc_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <circle cx="32" cy="32" r="29" fill="#181C24" stroke="#4D607D" stroke-width="2"/>
  <circle cx="32" cy="32" r="22" fill="none" stroke="#2D3646" stroke-width="1.2"/>
  <circle cx="32" cy="32" r="15" fill="none" stroke="#2D3646" stroke-width="1.2"/>
  <circle cx="32" cy="32" r="10" fill="#D97757"/>
  <circle cx="32" cy="32" r="3.5" fill="#ECEEF2"/>
</svg>"##;
    layers.push(ornament(
        disc_svg,
        NormRect::new(body.x + 0.016, body.y + 0.018, 0.056, 0.098),
    ));

    layers.push(simple_text(
        &mp.track_title,
        NormRect::new(body.x + 0.082, body.y + 0.022, body.w - 0.10, 0.032),
        14.6,
        ink,
        TextAlign::Left,
        true,
        None,
        None,
    ));
    layers.push(simple_text(
        &mp.artist,
        NormRect::new(body.x + 0.082, body.y + 0.056, body.w - 0.10, 0.024),
        11.6,
        muted,
        TextAlign::Left,
        false,
        None,
        None,
    ));

    // Classic 14-bar equalizer spectrum
    let eq_color = if is_mac { "#3580F0" } else { "#52E09C" };
    let mut eq_bars = String::new();
    let heights = [18, 34, 26, 46, 38, 52, 30, 44, 24, 40, 32, 20, 36, 22];
    for (i, &bh) in heights.iter().enumerate() {
        let bx = 4 + i * 16;
        let by = 56 - bh;
        eq_bars.push_str(&format!(
            r##"<rect x="{bx}" y="{by}" width="10" height="{bh}" rx="2" fill="{eq_color}" opacity="0.88"/>"##
        ));
    }
    layers.push(ornament(
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 232 58">{eq_bars}</svg>"##
        ),
        NormRect::new(body.x + 0.082, body.y + 0.088, body.w - 0.10, 0.056),
    ));

    // Progress bar + timecode
    let bar_y = body.y + body.h - 0.072;
    let bar_w = body.w - 0.032;
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(body.x + 0.016, bar_y, bar_w, 0.008),
        radius_px: 4.0,
        color: if is_mac {
            Rgba::rgb(202, 206, 214)
        } else {
            Rgba::rgb(52, 60, 74)
        },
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
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(
            body.x + 0.016,
            bar_y,
            (bar_w * mp.progress.clamp(0.04, 1.0)).max(0.01),
            0.008,
        ),
        radius_px: 4.0,
        color: if is_mac {
            Rgba::rgb(46, 124, 246)
        } else {
            Rgba::rgb(82, 224, 156)
        },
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
    layers.push(simple_text(
        &mp.timecode,
        NormRect::new(body.x + 0.016, bar_y + 0.014, 0.14, 0.022),
        10.6,
        muted,
        TextAlign::Left,
        false,
        None,
        None,
    ));
    if let Some(lyric) = &mp.lyric_line {
        layers.push(simple_text(
            lyric,
            NormRect::new(
                body.x + 0.016,
                body.y + body.h - 0.036,
                body.w - 0.032,
                0.026,
            ),
            12.0,
            if is_mac {
                Rgba::rgb(46, 102, 200)
            } else {
                Rgba::rgb(138, 242, 192)
            },
            TextAlign::Center,
            false,
            None,
            None,
        ));
    }
}

/// 3. Notes / Sticky Note (Classic Yellow Legal Pad on macOS / Sticky Note on XP)
pub(crate) fn emit_notes_window(state: &DesktopState, layers: &mut Vec<Layer>) {
    let n = &state.notes;
    let body = emit_app_frame(
        state,
        "notes",
        n.rect,
        &n.title,
        Rgba::rgb(254, 249, 212),
        layers,
    );
    // Ruled legal-pad lines + subtle crimson left margin line
    let pad_w = body.w * REF_W;
    let pad_h = body.h * REF_H;
    let mut lines_svg = String::new();
    let mut ly = 36.0f32;
    while ly < pad_h - 10.0 {
        lines_svg.push_str(&format!(
            r##"<line x1="0" y1="{ly:.1}" x2="{pad_w:.1}" y2="{ly:.1}" stroke="#E6DCAA" stroke-width="1"/>"##
        ));
        ly += 26.0;
    }
    lines_svg.push_str(&format!(
        r##"<line x1="28" y1="0" x2="28" y2="{pad_h:.1}" stroke="#E5A29A" stroke-width="1" opacity="0.65"/>"##
    ));
    layers.push(ornament(
        format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {pad_w} {pad_h}" preserveAspectRatio="none">{lines_svg}</svg>"##),
        body,
    ));

    if let Some(date) = &n.date_label {
        layers.push(simple_text(
            date,
            NormRect::new(body.x + 0.030, body.y + 0.010, body.w - 0.045, 0.022),
            10.6,
            Rgba::rgb(148, 128, 86),
            TextAlign::Center,
            false,
            None,
            None,
        ));
    }

    let mut cy = body.y + 0.046;
    for (idx, line) in n.lines.iter().enumerate() {
        if cy + 0.034 > body.y + body.h {
            break;
        }
        let hl = n.highlight_line == Some(idx);
        if hl {
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(body.x + 0.026, cy - 0.002, body.w - 0.040, 0.032),
                radius_px: 4.0,
                color: Rgba::new(255, 224, 92, 165),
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
            line,
            NormRect::new(body.x + 0.032, cy, body.w - 0.048, 0.030),
            13.0,
            Rgba::rgb(52, 42, 26),
            TextAlign::Left,
            hl,
            None,
            None,
        ));
        cy += 0.036;
    }
}

/// 4. Modern Desktop Chat (WeChat / macOS iMessage)
pub(crate) fn emit_chat_app_window(state: &DesktopState, layers: &mut Vec<Layer>) {
    let ch = &state.chat_app;
    let is_imessage = ch.style.eq_ignore_ascii_case("imessage")
        || state.config.os == DesktopOs::MacOsAqua && ch.style.is_empty();
    let title = if is_imessage {
        format!("{} — 信息", ch.contact)
    } else {
        format!("{} — 微信", ch.contact)
    };
    let bg = if is_imessage {
        Rgba::rgb(255, 255, 255)
    } else {
        Rgba::rgb(245, 245, 245)
    };
    let body = emit_app_frame(state, "chat_app", ch.rect, &title, bg, layers);

    // Top chat contact bar
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x, body.y, body.w, 0.048),
        color: Rgba::rgb(248, 248, 248),
        border_color: None,
        border_width: 0.0,
    });
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x, body.y + 0.048, body.w, 1.0 / REF_H),
        color: Rgba::rgb(224, 224, 224),
        border_color: None,
        border_width: 0.0,
    });
    layers.push(simple_text(
        &ch.contact,
        NormRect::new(body.x + 0.016, body.y + 0.012, body.w - 0.032, 0.028),
        13.8,
        Rgba::rgb(24, 24, 24),
        if is_imessage {
            TextAlign::Center
        } else {
            TextAlign::Left
        },
        true,
        None,
        None,
    ));

    let mut cy = body.y + 0.068;
    for msg in &ch.messages {
        if cy + 0.064 > body.y + body.h - 0.068 {
            break;
        }
        let bw = (msg.text.chars().count() as f32 * 0.012 + 0.048).clamp(0.08, body.w * 0.68);
        let bh = 0.050;
        let bx = if msg.is_self {
            body.x + body.w - bw - 0.018
        } else {
            body.x + 0.018
        };
        let fill = if msg.is_self {
            if is_imessage {
                Rgba::rgb(46, 134, 255)
            } else {
                Rgba::rgb(149, 236, 105) // Classic WeChat green bubble
            }
        } else {
            Rgba::rgb(255, 255, 255)
        };
        let fg = if msg.is_self && is_imessage {
            Rgba::rgb(255, 255, 255)
        } else {
            Rgba::rgb(24, 24, 24)
        };
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(bx, cy, bw, bh),
            radius_px: if is_imessage { 16.0 } else { 7.0 },
            color: fill,
            gradient_end_color: None,
            border_color: if msg.is_self {
                None
            } else {
                Some(Rgba::rgb(228, 228, 228))
            },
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
            &msg.text,
            NormRect::new(bx + 0.012, cy + 0.012, bw - 0.024, bh - 0.014),
            12.8,
            fg,
            TextAlign::Left,
            false,
            None,
            None,
        ));
        cy += bh + 0.016;
    }

    // Bottom input bar
    let iy = body.y + body.h - 0.056;
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(body.x + 0.014, iy, body.w - 0.028, 0.040),
        radius_px: if is_imessage { 18.0 } else { 6.0 },
        color: Rgba::rgb(255, 255, 255),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(214, 214, 218)),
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
    layers.push(simple_text(
        if is_imessage {
            "iMessage"
        } else {
            "输入消息…"
        },
        NormRect::new(body.x + 0.028, iy + 0.009, body.w - 0.056, 0.024),
        12.0,
        Rgba::rgb(156, 158, 166),
        TextAlign::Left,
        false,
        None,
        None,
    ));
}

/// 5. Native 2008 Spreadsheet / Structured Evidence Table Window (`table_open`).
/// Replaces static PIL-drawn ledger/timeline/log PNGs with crisp, progressive vector grid cells.
pub(crate) fn emit_table_window(
    state: &DesktopState,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
) {
    let tb = &state.table;
    let body = emit_app_frame(
        state,
        "table",
        tb.rect,
        &tb.title,
        Rgba::rgb(245, 246, 248),
        layers,
    );
    let is_dark = state.config.os == DesktopOs::DarkMonitor;
    let menu_bg = if is_dark {
        Rgba::rgb(32, 37, 46)
    } else {
        Rgba::rgb(236, 233, 216)
    };
    let menu_fg = if is_dark {
        Rgba::rgb(220, 226, 236)
    } else {
        Rgba::rgb(32, 34, 40)
    };
    let grid_bg = if is_dark {
        Rgba::rgb(20, 24, 31)
    } else {
        Rgba::rgb(255, 255, 255)
    };
    let grid_line = if is_dark {
        Rgba::rgb(52, 60, 74)
    } else {
        Rgba::rgb(206, 212, 222)
    };
    let header_bg = if is_dark {
        Rgba::rgb(36, 44, 58)
    } else {
        Rgba::rgb(225, 233, 244)
    };
    let header_fg = if is_dark {
        Rgba::rgb(232, 238, 248)
    } else {
        Rgba::rgb(24, 42, 74)
    };
    let ink = if is_dark {
        Rgba::rgb(228, 233, 240)
    } else {
        Rgba::rgb(26, 28, 34)
    };

    // Classic Excel menu bar
    let menu_h = 0.030;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x, body.y, body.w, menu_h),
        color: menu_bg,
        border_color: Some(grid_line),
        border_width: 0.8,
    });
    layers.push(simple_text(
        "文件(F)   编辑(E)   视图(V)   插入(I)   格式(O)   数据(D)   窗口(W)",
        NormRect::new(body.x + 0.010, body.y + 0.004, body.w - 0.020, 0.024),
        10.8,
        menu_fg,
        TextAlign::Left,
        false,
        None,
        None,
    ));

    // Formula bar (`fx`) showing first alert/highlighted row summary or sheet title
    let fx_y = body.y + menu_h;
    let fx_h = 0.032;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x, fx_y, body.w, fx_h),
        color: if is_dark {
            Rgba::rgb(26, 31, 40)
        } else {
            Rgba::rgb(246, 247, 249)
        },
        border_color: Some(grid_line),
        border_width: 0.8,
    });
    layers.push(simple_text(
        "fx",
        NormRect::new(body.x + 0.010, fx_y + 0.004, 0.026, 0.024),
        12.0,
        Rgba::rgb(64, 118, 196),
        TextAlign::Center,
        true,
        None,
        None,
    ));
    let focus_row_idx = tb
        .alert_rows
        .first()
        .or_else(|| tb.highlight_rows.first())
        .copied();
    let fx_preview = focus_row_idx
        .and_then(|ri| tb.rows.get(ri).map(|row| (ri, row)))
        .map(|(ri, row)| format!("=ROW({})  {}", ri + 1, row.join("  |  ")))
        .unwrap_or_else(|| format!("{}  ({} 行)", tb.sheet_name, tb.rows.len()));
    layers.push(scrolled_text(
        &fx_preview,
        NormRect::new(body.x + 0.038, fx_y + 0.005, body.w - 0.048, 0.024),
        11.2,
        if tb.alert_rows.is_empty() {
            menu_fg
        } else if is_dark {
            Rgba::rgb(252, 165, 165)
        } else {
            Rgba::rgb(172, 24, 28)
        },
        TextAlign::Left,
        false,
        Some(NormRect::new(body.x + 0.036, fx_y, body.w - 0.042, fx_h)),
        0.0,
        0.0,
    ));

    // Reserve footer bar + classic Excel sheet tab status bar
    let status_h = 0.030;
    let footer_h = if tb.footer_note.is_some() { 0.052 } else { 0.0 };
    let grid_y = fx_y + fx_h;
    let grid_h = (body.h - menu_h - fx_h - footer_h - status_h).max(0.14);
    let grid_rect = NormRect::new(body.x, grid_y, body.w, grid_h);
    layers.push(Layer::SolidRect {
        rect: grid_rect,
        color: grid_bg,
        border_color: Some(grid_line),
        border_width: 0.8,
    });

    let ncols = tb.columns.len().max(1);
    let gutter_w = 0.028;
    let data_w = (body.w - gutter_w).max(0.10);
    // Compute normalized column widths
    let weights: Vec<f32> =
        if tb.col_widths.len() == ncols && tb.col_widths.iter().all(|w| *w > 0.0) {
            tb.col_widths.clone()
        } else {
            // Smart auto-proportion based on max text length in each column
            (0..ncols)
                .map(|c| {
                    let head_len = tb.columns.get(c).map(|s| s.chars().count()).unwrap_or(4);
                    let max_cell = tb
                        .rows
                        .iter()
                        .filter_map(|r| r.get(c))
                        .map(|s| s.chars().count())
                        .max()
                        .unwrap_or(4);
                    (head_len.max(max_cell).clamp(4, 24)) as f32
                })
                .collect()
        };
    let w_sum: f32 = weights.iter().sum::<f32>().max(1.0);
    let col_ws: Vec<f32> = weights.iter().map(|w| data_w * (*w / w_sum)).collect();
    let mut col_xs = Vec::with_capacity(ncols);
    let mut cx_acc = body.x + gutter_w;
    for w in &col_ws {
        col_xs.push(cx_acc);
        cx_acc += *w;
    }

    // Excel A/B/C letter strip
    let letter_h = 0.024;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x, grid_y, body.w, letter_h),
        color: menu_bg,
        border_color: Some(grid_line),
        border_width: 0.8,
    });
    for c in 0..ncols {
        let letter = ((b'A' + (c % 26) as u8) as char).to_string();
        layers.push(simple_text(
            &letter,
            NormRect::new(col_xs[c], grid_y + 0.002, col_ws[c], letter_h),
            10.2,
            menu_fg,
            TextAlign::Center,
            true,
            None,
            None,
        ));
    }

    // Column Header Row
    let hdr_y = grid_y + letter_h;
    let hdr_h = 0.038;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x, hdr_y, body.w, hdr_h),
        color: header_bg,
        border_color: Some(grid_line),
        border_width: 0.9,
    });
    layers.push(simple_text(
        "#",
        NormRect::new(body.x, hdr_y + 0.008, gutter_w, hdr_h - 0.008),
        10.8,
        header_fg,
        TextAlign::Center,
        true,
        None,
        None,
    ));
    for (c, col_title) in tb.columns.iter().enumerate() {
        let cell_clip = Some(NormRect::new(col_xs[c], hdr_y, col_ws[c], hdr_h));
        layers.push(scrolled_text(
            col_title,
            NormRect::new(
                col_xs[c] + 0.006,
                hdr_y + 0.008,
                (col_ws[c] - 0.012).max(0.02),
                hdr_h - 0.008,
            ),
            12.2,
            header_fg,
            TextAlign::Left,
            true,
            cell_clip,
            0.0,
            0.0,
        ));
    }

    // Data Rows (auto-measured height, progressive reveal supported!)
    let mut ry = hdr_y + hdr_h;
    let grid_bottom = grid_y + grid_h;
    let total_rows = tb.rows.len().max(1);
    let data_clip = Some(NormRect::new(
        body.x,
        hdr_y + hdr_h,
        body.w,
        (grid_h - letter_h - hdr_h).max(0.04),
    ));
    for (ri, row) in tb.rows.iter().enumerate() {
        let is_alert = tb.alert_rows.contains(&ri);
        let is_hi = tb.highlight_rows.contains(&ri);
        // Compute required row height from wrapped cells
        let mut max_h = 0.036f32;
        for (c, cell) in row.iter().take(ncols).enumerate() {
            let cw = (col_ws[c] - 0.012).max(0.024);
            let h = measure_norm_h(tc, cell, cw, 12.2, 1.32, is_alert) + 0.014;
            if h > max_h {
                max_h = h;
            }
        }
        let rh = max_h.min(0.095);
        if ry + 0.018 > grid_bottom {
            break;
        }
        let vis_start = if tb.reveal_rows {
            (0.08 + (ri as f32 / total_rows as f32) * 0.68).clamp(0.0, 0.88)
        } else {
            0.0
        };
        let row_bg = if is_alert {
            if is_dark {
                Rgba::rgb(78, 22, 26)
            } else {
                Rgba::rgb(254, 226, 226)
            }
        } else if is_hi {
            if is_dark {
                Rgba::rgb(72, 58, 24)
            } else {
                Rgba::rgb(255, 246, 196)
            }
        } else if ri % 2 == 1 {
            if is_dark {
                Rgba::rgb(26, 31, 40)
            } else {
                Rgba::rgb(248, 250, 253)
            }
        } else {
            grid_bg
        };
        let row_fg = if is_alert {
            if is_dark {
                Rgba::rgb(255, 198, 198)
            } else {
                Rgba::rgb(172, 22, 28)
            }
        } else {
            ink
        };

        layers.push(Layer::RoundedRect {
            rect: NormRect::new(body.x, ry, body.w, rh),
            radius_px: 0.0,
            color: row_bg,
            gradient_end_color: None,
            border_color: Some(if is_alert {
                Rgba::rgb(220, 68, 68)
            } else {
                grid_line
            }),
            border_width: if is_alert { 1.2 } else { 0.7 },
            shadow_color: None,
            shadow_blur_px: 0.0,
            shadow_offset_y: 0.0,
            clip_rect: data_clip,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: vis_start,
            visible_end: 1.0,
        });
        // Row number gutter
        layers.push(Layer::TextBox {
            reading_role: None,
            text: format!("{}", ri + 1),
            rect: NormRect::new(body.x, ry + 0.008, gutter_w, rh - 0.008),
            font_size: 10.6,
            line_height: 1.3,
            color: if is_alert {
                row_fg
            } else {
                Rgba::rgb(112, 120, 134)
            },
            font_family: None,
            bold: is_alert,
            align: TextAlign::Center,
            typewriter: None,
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: None,
            strikethrough: None,
            visible_start: vis_start,
            visible_end: 1.0,
            clip_rect: data_clip,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
        for (c, cell) in row.iter().take(ncols).enumerate() {
            layers.push(Layer::TextBox {
                reading_role: Some(ReadingRole::Bubble),
                text: cell.clone(),
                rect: NormRect::new(
                    col_xs[c] + 0.006,
                    ry + 0.007,
                    (col_ws[c] - 0.012).max(0.02),
                    rh - 0.008,
                ),
                font_size: 12.2,
                line_height: 1.32,
                color: row_fg,
                font_family: None,
                bold: is_alert || (is_hi && c == 0),
                align: TextAlign::Left,
                typewriter: None,
                redact_words: vec![],
                corrupt: None,
                glow_color: None,
                glow_radius: 0,
                shadow_color: None,
                strikethrough: None,
                visible_start: vis_start,
                visible_end: 1.0,
                clip_rect: Some(NormRect::new(col_xs[c], ry, col_ws[c], rh)),
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });
        }
        ry += rh;
    }

    // Vertical gridlines over data area
    for cx in &col_xs {
        layers.push(Layer::SolidRect {
            rect: NormRect::new(*cx, grid_y, 1.0 / REF_W, grid_h),
            color: grid_line,
            border_color: None,
            border_width: 0.0,
        });
    }

    // Optional audit conclusion footer banner
    if let Some(note) = &tb.footer_note {
        let fy = grid_y + grid_h;
        let vis_note = if tb.reveal_rows { 0.78 } else { 0.0 };
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(body.x + 0.006, fy + 0.005, body.w - 0.012, footer_h - 0.010),
            radius_px: 3.0,
            color: if is_dark {
                Rgba::rgb(64, 22, 26)
            } else {
                Rgba::rgb(254, 236, 236)
            },
            gradient_end_color: None,
            border_color: Some(Rgba::rgb(208, 48, 52)),
            border_width: 1.2,
            shadow_color: None,
            shadow_blur_px: 0.0,
            shadow_offset_y: 0.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: vis_note,
            visible_end: 1.0,
        });
        layers.push(Layer::TextBox {
            reading_role: Some(ReadingRole::Bubble),
            text: note.clone(),
            rect: NormRect::new(body.x + 0.016, fy + 0.011, body.w - 0.032, footer_h - 0.016),
            font_size: 12.2,
            line_height: 1.35,
            color: if is_dark {
                Rgba::rgb(255, 206, 206)
            } else {
                Rgba::rgb(168, 22, 26)
            },
            font_family: None,
            bold: true,
            align: TextAlign::Left,
            typewriter: None,
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: None,
            strikethrough: None,
            visible_start: vis_note,
            visible_end: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
    }

    // Classic bottom sheet tab + status bar
    let sb_y = body.y + body.h - status_h;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x, sb_y, body.w, status_h),
        color: menu_bg,
        border_color: Some(grid_line),
        border_width: 0.8,
    });
    layers.push(Layer::SolidRect {
        rect: NormRect::new(body.x + 0.010, sb_y + 0.002, 0.095, status_h - 0.004),
        color: grid_bg,
        border_color: Some(grid_line),
        border_width: 0.8,
    });
    layers.push(simple_text(
        &tb.sheet_name,
        NormRect::new(body.x + 0.014, sb_y + 0.005, 0.088, 0.022),
        10.8,
        ink,
        TextAlign::Center,
        true,
        None,
        None,
    ));
    layers.push(simple_text(
        &format!("就绪   |   共 {} 条记录", tb.rows.len()),
        NormRect::new(body.x + body.w - 0.175, sb_y + 0.005, 0.165, 0.022),
        10.5,
        menu_fg,
        TextAlign::Right,
        false,
        None,
        None,
    ));
}

/// 6. Full-screen Pure-Typography Intertitle / Time-Jump Beat (`text_card`).
/// Zero external images — built strictly for text-first AI time-travel Screenlife storytelling.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_text_card_layers(
    kicker: Option<&str>,
    headline: &str,
    subline: Option<&str>,
    time_jump: Option<&TimeJumpSpec>,
    theme: TextCardTheme,
    typewriter: bool,
    accent_red: bool,
    tc: &mut TextCompiler,
) -> Vec<Layer> {
    let (bg, ink, muted, accent, rule_col, font_fam) = match theme {
        TextCardTheme::Dark => (
            Rgba::rgb(10, 12, 16),
            Rgba::rgb(242, 244, 248),
            Rgba::rgb(152, 160, 174),
            if accent_red {
                Rgba::rgb(236, 72, 78)
            } else {
                Rgba::rgb(122, 176, 255)
            },
            Rgba::rgb(52, 58, 70),
            "sans",
        ),
        TextCardTheme::Paper => (
            Rgba::rgb(242, 238, 228),
            Rgba::rgb(26, 28, 34),
            Rgba::rgb(104, 98, 88),
            if accent_red {
                Rgba::rgb(186, 30, 36)
            } else {
                Rgba::rgb(42, 78, 134)
            },
            Rgba::rgb(196, 188, 172),
            "serif",
        ),
        TextCardTheme::Terminal => (
            Rgba::rgb(7, 12, 9),
            Rgba::rgb(142, 246, 178),
            Rgba::rgb(82, 158, 112),
            if accent_red {
                Rgba::rgb(248, 92, 92)
            } else {
                Rgba::rgb(104, 232, 160)
            },
            Rgba::rgb(34, 72, 48),
            "monospace",
        ),
        TextCardTheme::Crimson => (
            Rgba::rgb(12, 7, 9),
            Rgba::rgb(248, 238, 238),
            Rgba::rgb(178, 136, 140),
            Rgba::rgb(232, 56, 64),
            Rgba::rgb(112, 28, 34),
            "sans",
        ),
    };

    let mut layers = vec![Layer::SolidRect {
        rect: NormRect::FULL,
        color: bg,
        border_color: None,
        border_width: 0.0,
    }];

    // Subtle editorial corner frame hairlines
    layers.push(Layer::SolidRect {
        rect: NormRect::new(0.055, 0.075, 0.890, 1.0 / REF_H),
        color: Rgba::new(rule_col.r, rule_col.g, rule_col.b, 110),
        border_color: None,
        border_width: 0.0,
    });
    layers.push(Layer::SolidRect {
        rect: NormRect::new(0.055, 0.925, 0.890, 1.0 / REF_H),
        color: Rgba::new(rule_col.r, rule_col.g, rule_col.b, 110),
        border_color: None,
        border_width: 0.0,
    });

    // Measure vertical layout cleanly so everything sits centered with generous breathing room
    let body_w = 0.78;
    let headline_size = if headline.chars().count() > 28 {
        32.0
    } else {
        40.0
    };
    let headline_h = measure_norm_h(tc, headline, body_w, headline_size, 1.42, true).max(0.08);
    let kicker_h = if kicker.is_some() { 0.048 } else { 0.0 };
    let jump_h = if time_jump.is_some() { 0.092 } else { 0.0 };
    let sub_h = subline
        .map(|s| measure_norm_h(tc, s, 0.72, 21.0, 1.48, false) + 0.042)
        .unwrap_or(0.0);
    let total_h = kicker_h + jump_h + headline_h + sub_h;
    let mut cy = (0.50 - total_h * 0.5).clamp(0.14, 0.40);

    if let Some(k) = kicker {
        layers.push(Layer::TextBox {
            reading_role: Some(ReadingRole::Subtitle),
            text: k.to_string(),
            rect: NormRect::new(0.12, cy, 0.76, 0.040),
            font_size: 16.5,
            line_height: 1.35,
            color: if accent_red { accent } else { muted },
            font_family: Some("monospace".into()),
            bold: true,
            align: TextAlign::Center,
            typewriter: None,
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: None,
            strikethrough: None,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
        cy += kicker_h;
    }

    if let Some(tj) = time_jump {
        let pill_w = 0.64;
        let pill_x = 0.5 - pill_w * 0.5;
        layers.push(Layer::RoundedRect {
            rect: NormRect::new(pill_x, cy, pill_w, 0.068),
            radius_px: 8.0,
            color: if theme == TextCardTheme::Paper {
                Rgba::rgb(232, 226, 212)
            } else {
                Rgba::new(255, 255, 255, 14)
            },
            gradient_end_color: None,
            border_color: Some(accent),
            border_width: 1.4,
            shadow_color: None,
            shadow_blur_px: 0.0,
            shadow_offset_y: 0.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: 0.0,
            visible_end: 1.0,
        });
        let jump_line = format!("{}    ──▶    {}", tj.from, tj.to);
        layers.push(Layer::TextBox {
            reading_role: Some(ReadingRole::Subtitle),
            text: jump_line,
            rect: NormRect::new(pill_x + 0.02, cy + 0.015, pill_w - 0.04, 0.042),
            font_size: 22.0,
            line_height: 1.3,
            color: accent,
            font_family: Some("monospace".into()),
            bold: true,
            align: TextAlign::Center,
            typewriter: typewriter.then_some(TypewriterSpec {
                start: 0.04,
                end: 0.36,
                show_cursor: false,
            }),
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: None,
            strikethrough: None,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
        cy += jump_h;
    }

    // Main Headline
    let hl_tw = typewriter.then_some(TypewriterSpec {
        start: if time_jump.is_some() { 0.30 } else { 0.06 },
        end: if subline.is_some() { 0.64 } else { 0.78 },
        show_cursor: true,
    });
    layers.push(Layer::TextBox {
        reading_role: Some(ReadingRole::Subtitle),
        text: headline.to_string(),
        rect: NormRect::new(0.11, cy, body_w, headline_h + 0.016),
        font_size: headline_size,
        line_height: 1.42,
        color: ink,
        font_family: Some(font_fam.into()),
        bold: true,
        align: TextAlign::Center,
        typewriter: hl_tw,
        redact_words: vec![],
        corrupt: None,
        glow_color: None,
        glow_radius: 0,
        shadow_color: None,
        strikethrough: None,
        visible_start: if time_jump.is_some() && typewriter {
            0.28
        } else {
            0.0
        },
        visible_end: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        highlight_bg: None,
    });
    cy += headline_h + 0.016;

    if let Some(sub) = subline {
        let sub_vis = if typewriter { 0.62 } else { 0.0 };
        layers.push(Layer::SolidRect {
            rect: NormRect::new(0.45, cy, 0.10, 2.0 / REF_H),
            color: accent,
            border_color: None,
            border_width: 0.0,
        });
        cy += 0.022;
        layers.push(Layer::TextBox {
            reading_role: Some(ReadingRole::Bubble),
            text: sub.to_string(),
            rect: NormRect::new(0.14, cy, 0.72, sub_h),
            font_size: 21.0,
            line_height: 1.48,
            color: if accent_red { accent } else { muted },
            font_family: Some(font_fam.into()),
            bold: accent_red,
            align: TextAlign::Center,
            typewriter: typewriter.then_some(TypewriterSpec {
                start: 0.64,
                end: 0.88,
                show_cursor: false,
            }),
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: None,
            strikethrough: None,
            visible_start: sub_vis,
            visible_end: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
    }

    layers
}

/// 7. Pure-Text 2008 Mobile Phone SMS / Mobile QQ Screen (`phone_chat`).
/// Replaces static PIL-drawn phone screenshots with pure vector chassis + progressive messages.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_phone_chat_layers(
    style: PhoneChatStyle,
    carrier: &str,
    time: &str,
    contact: &str,
    status_line: Option<&str>,
    messages: &[PhoneChatMessage],
    reveal_messages: bool,
    caption: Option<&str>,
    tc: &mut TextCompiler,
) -> Vec<Layer> {
    let mut layers = vec![Layer::SolidRect {
        rect: NormRect::FULL,
        color: Rgba::rgb(11, 14, 20),
        border_color: None,
        border_width: 0.0,
    }];

    // Subtle dark-ambient framing lines
    layers.push(Layer::SolidRect {
        rect: NormRect::new(0.04, 0.04, 0.92, 1.0 / REF_H),
        color: Rgba::new(255, 255, 255, 16),
        border_color: None,
        border_width: 0.0,
    });

    // Centered crisp 2008 mobile phone body
    let pw = 0.345;
    let ph = if caption.is_some() { 0.80 } else { 0.84 };
    let px = 0.5 - pw * 0.5;
    let py = if caption.is_some() { 0.055 } else { 0.080 };

    // Phone outer chassis
    let (chassis_col, chassis_border, screen_bg, status_bg, status_fg, hdr_bg, hdr_fg) = match style
    {
        PhoneChatStyle::MobileQq2008 => (
            Rgba::rgb(26, 29, 36),
            Rgba::rgb(78, 86, 100),
            Rgba::rgb(234, 241, 248),
            Rgba::rgb(212, 218, 226),
            Rgba::rgb(30, 34, 42),
            Rgba::rgb(36, 120, 204),
            Rgba::rgb(255, 255, 255),
        ),
        PhoneChatStyle::NokiaSms => (
            Rgba::rgb(34, 38, 46),
            Rgba::rgb(96, 106, 122),
            Rgba::rgb(218, 232, 238),
            Rgba::rgb(192, 212, 222),
            Rgba::rgb(24, 38, 48),
            Rgba::rgb(46, 86, 124),
            Rgba::rgb(246, 252, 255),
        ),
        PhoneChatStyle::SmsDark => (
            Rgba::rgb(22, 24, 30),
            Rgba::rgb(68, 74, 86),
            Rgba::rgb(18, 21, 28),
            Rgba::rgb(26, 30, 38),
            Rgba::rgb(214, 220, 230),
            Rgba::rgb(30, 36, 48),
            Rgba::rgb(240, 244, 250),
        ),
    };

    layers.push(Layer::RoundedRect {
        rect: NormRect::new(px - 0.015, py - 0.028, pw + 0.030, ph + 0.068),
        radius_px: 26.0,
        color: chassis_col,
        gradient_end_color: None,
        border_color: Some(chassis_border),
        border_width: 2.2,
        shadow_color: Some(Rgba::new(0, 0, 0, 160)),
        shadow_blur_px: 28.0,
        shadow_offset_y: 12.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });
    // Earpiece speaker slit
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(0.5 - 0.032, py - 0.016, 0.064, 0.007),
        radius_px: 4.0,
        color: Rgba::rgb(58, 64, 74),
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
    // Bottom trackball / nav key detail
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(0.5 - 0.012, py + ph + 0.008, 0.024, 0.024),
        radius_px: 12.0,
        color: Rgba::rgb(62, 68, 78),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(112, 120, 134)),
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

    // Screen canvas
    let screen = NormRect::new(px, py, pw, ph);
    layers.push(Layer::SolidRect {
        rect: screen,
        color: screen_bg,
        border_color: Some(Rgba::rgb(46, 52, 62)),
        border_width: 1.0,
    });

    // Mobile status bar (carrier + time)
    let sb_h = 0.038;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(px, py, pw, sb_h),
        color: status_bg,
        border_color: None,
        border_width: 0.0,
    });
    layers.push(simple_text(
        &format!("▂▄▆█  {carrier}"),
        NormRect::new(px + 0.010, py + 0.008, pw * 0.68, 0.024),
        11.2,
        status_fg,
        TextAlign::Left,
        true,
        None,
        Some("monospace"),
    ));
    layers.push(simple_text(
        time,
        NormRect::new(px + pw - 0.072, py + 0.008, 0.062, 0.024),
        12.0,
        status_fg,
        TextAlign::Right,
        true,
        None,
        Some("monospace"),
    ));

    // App Title Bar
    let hdr_y = py + sb_h;
    let hdr_h = 0.052;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(px, hdr_y, pw, hdr_h),
        color: hdr_bg,
        border_color: None,
        border_width: 0.0,
    });
    let app_prefix = match style {
        PhoneChatStyle::MobileQq2008 => "手机QQ 2008 · ",
        PhoneChatStyle::NokiaSms => "短信息 · ",
        PhoneChatStyle::SmsDark => "",
    };
    layers.push(simple_text(
        &format!("{app_prefix}{contact}"),
        NormRect::new(px + 0.014, hdr_y + 0.013, pw - 0.028, 0.030),
        15.0,
        hdr_fg,
        TextAlign::Left,
        true,
        None,
        None,
    ));

    // Message stream area
    let foot_h = 0.046;
    let msg_area_y = hdr_y + hdr_h + 0.012;
    let msg_area_h = (ph - sb_h - hdr_h - foot_h - 0.020).max(0.20);
    let msg_clip = Some(NormRect::new(
        px + 0.004,
        hdr_y + hdr_h,
        pw - 0.008,
        msg_area_h + 0.014,
    ));
    let mut cy = msg_area_y;
    let total_msgs = messages.len().max(1);

    for (mi, msg) in messages.iter().enumerate() {
        let vis_s = if reveal_messages {
            (0.06 + (mi as f32 / total_msgs as f32) * 0.70).clamp(0.0, 0.85)
        } else {
            0.0
        };
        let bw = pw - 0.044;
        let bx = if msg.is_self {
            px + pw - bw - 0.012
        } else {
            px + 0.012
        };
        let has_hdr = msg.sender.is_some() || msg.time.is_some();
        let text_h = measure_norm_h(tc, &msg.text, bw - 0.024, 13.8, 1.40, false);
        let bh = text_h + if has_hdr { 0.042 } else { 0.024 };
        if cy + bh > py + ph - foot_h - 0.006 {
            break;
        }

        let (bubble_bg, bubble_bd, text_fg, meta_fg) = match (style, msg.is_self, msg.alert) {
            (_, _, true) => (
                if style == PhoneChatStyle::SmsDark {
                    Rgba::rgb(68, 22, 26)
                } else {
                    Rgba::rgb(255, 242, 242)
                },
                Rgba::rgb(214, 46, 52),
                if style == PhoneChatStyle::SmsDark {
                    Rgba::rgb(255, 224, 224)
                } else {
                    Rgba::rgb(42, 16, 18)
                },
                if style == PhoneChatStyle::SmsDark {
                    Rgba::rgb(255, 138, 142)
                } else {
                    Rgba::rgb(192, 30, 36)
                },
            ),
            (PhoneChatStyle::SmsDark, true, false) => (
                Rgba::rgb(38, 96, 178),
                Rgba::rgb(64, 126, 214),
                Rgba::rgb(245, 248, 255),
                Rgba::rgb(198, 222, 255),
            ),
            (PhoneChatStyle::SmsDark, false, false) => (
                Rgba::rgb(34, 40, 52),
                Rgba::rgb(58, 66, 82),
                Rgba::rgb(232, 238, 248),
                Rgba::rgb(148, 162, 184),
            ),
            (_, true, false) => (
                Rgba::rgb(198, 232, 255),
                Rgba::rgb(78, 148, 212),
                Rgba::rgb(20, 26, 36),
                Rgba::rgb(36, 98, 168),
            ),
            (_, false, false) => (
                Rgba::rgb(255, 255, 255),
                Rgba::rgb(176, 194, 212),
                Rgba::rgb(22, 26, 34),
                Rgba::rgb(42, 108, 176),
            ),
        };

        layers.push(Layer::RoundedRect {
            rect: NormRect::new(bx, cy, bw, bh),
            radius_px: if style == PhoneChatStyle::NokiaSms {
                4.0
            } else {
                9.0
            },
            color: bubble_bg,
            gradient_end_color: None,
            border_color: Some(bubble_bd),
            border_width: if msg.alert { 1.8 } else { 1.1 },
            shadow_color: None,
            shadow_blur_px: 0.0,
            shadow_offset_y: 0.0,
            clip_rect: msg_clip,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            visible_start: vis_s,
            visible_end: 1.0,
        });

        let mut inner_y = cy + 0.008;
        if has_hdr {
            let meta = match (&msg.sender, &msg.time) {
                (Some(s), Some(t)) => format!("{s}  {t}"),
                (Some(s), None) => s.clone(),
                (None, Some(t)) => t.clone(),
                (None, None) => String::new(),
            };
            layers.push(Layer::TextBox {
                reading_role: None,
                text: meta,
                rect: NormRect::new(bx + 0.012, inner_y, bw - 0.024, 0.022),
                font_size: 11.4,
                line_height: 1.25,
                color: meta_fg,
                font_family: None,
                bold: true,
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
                clip_rect: msg_clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });
            inner_y += 0.022;
        }
        layers.push(Layer::TextBox {
            reading_role: Some(ReadingRole::Bubble),
            text: msg.text.clone(),
            rect: NormRect::new(bx + 0.012, inner_y, bw - 0.024, text_h + 0.008),
            font_size: 13.8,
            line_height: 1.40,
            color: text_fg,
            font_family: None,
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
            clip_rect: msg_clip,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
        cy += bh + 0.014;

        if let Some(notice) = &msg.system_notice {
            if cy + 0.028 <= py + ph - foot_h {
                layers.push(Layer::TextBox {
                    reading_role: Some(ReadingRole::Bubble),
                    text: format!("— {notice} —"),
                    rect: NormRect::new(px + 0.014, cy, pw - 0.028, 0.024),
                    font_size: 11.4,
                    line_height: 1.25,
                    color: Rgba::rgb(206, 54, 58),
                    font_family: None,
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: (vis_s + 0.06).min(0.92),
                    visible_end: 1.0,
                    clip_rect: msg_clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                cy += 0.028;
            }
        }
    }

    // Phone bottom status / softkey bar
    let fy = py + ph - foot_h;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(px, fy, pw, foot_h),
        color: status_bg,
        border_color: Some(Rgba::rgb(164, 174, 188)),
        border_width: 0.8,
    });
    let foot_txt = status_line.unwrap_or("选项          回复          返回");
    layers.push(simple_text(
        foot_txt,
        NormRect::new(px + 0.012, fy + 0.012, pw - 0.024, 0.026),
        12.0,
        status_fg,
        TextAlign::Center,
        status_line.is_some(),
        None,
        None,
    ));

    // Optional quiet bottom caption
    if let Some(cap) = caption {
        layers.push(Layer::TextBox {
            reading_role: Some(ReadingRole::Subtitle),
            text: cap.to_string(),
            rect: NormRect::new(0.14, 0.912, 0.72, 0.050),
            font_size: 19.5,
            line_height: 1.35,
            color: Rgba::rgb(214, 220, 232),
            font_family: Some("sans".into()),
            bold: false,
            align: TextAlign::Center,
            typewriter: None,
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: Some(Rgba::new(0, 0, 0, 190)),
            strikethrough: None,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
    }

    layers
}
