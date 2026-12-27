//! Additional built-in desktop software windows for V2.5:
//! 1. Mail client (Outlook Express / Apple Mail)
//! 2. Music player (千千静听 / Classic iTunes)
//! 3. Notes / Sticky Note (XP 便签 / macOS Yellow Legal Pad Notes)
//! 4. Modern Desktop Chat (WeChat / macOS iMessage)

use crate::macos::emit_macos_window_frame;
use crate::schema::DesktopOs;
use crate::state::DesktopState;
use crate::widgets::{focused, ornament, scrolled_text, simple_text};
use vstruc_core::{Layer, NormRect, Rgba, TextAlign};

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
        NormRect::new(rect.x + 0.010, rect.y + 0.006, rect.w - 0.075, title_h - 0.006),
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
        rect: NormRect::new(right_x + pad, body.y + 0.084, right_w - pad * 2.0, 1.0 / REF_H),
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
        format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 232 58">{eq_bars}</svg>"##),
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
            NormRect::new(body.x + 0.016, body.y + body.h - 0.036, body.w - 0.032, 0.026),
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
        if is_imessage { "iMessage" } else { "输入消息…" },
        NormRect::new(body.x + 0.028, iy + 0.009, body.w - 0.056, 0.024),
        12.0,
        Rgba::rgb(156, 158, 166),
        TextAlign::Left,
        false,
        None,
        None,
    ));
}
