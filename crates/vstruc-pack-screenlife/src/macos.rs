//! Classic Mac OS X Aqua / Snow Leopard (2005–2010) desktop shell, menu bar, 3D glass Dock,
//! traffic-light window chrome, and native macOS Pinyin IME candidate bar.

use crate::icons::resolve_icon_svg_or_path;
use crate::state::DesktopState;
use crate::widgets::{focused, ornament, simple_text};
use vstruc_core::{AssetKind, ImageFit, Layer, NormRect, Rgba, TextAlign};
use vstruc_render::text::TextCompiler;

const REF_W: f32 = 1280.0;
const REF_H: f32 = 720.0;

fn px_rect(x: f32, y: f32, w: f32, h: f32) -> NormRect {
    NormRect::new(x / REF_W, y / REF_H, w / REF_W, h / REF_H)
}

/// Classic glossy Mac OS X Aqua Apple emblem for the top-left menu bar.
const SVG_APPLE_MENU_LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <path d="M15.4 3.2c.8-1 1.3-2.2 1.1-3.2-1.1.1-2.5.7-3.3 1.7-.7.8-1.3 2.1-1.1 3.1 1.2.1 2.5-.6 3.3-1.6zM18.6 12.6c0-2.5 2-3.7 2.1-3.8-1.2-1.7-3-1.9-3.6-2-1.5-.2-3 .9-3.8.9-.8 0-2-.9-3.3-.9-1.7 0-3.2 1-4.1 2.5-1.8 3.1-.5 7.6 1.2 10.1.9 1.2 1.9 2.6 3.2 2.5 1.3-.1 1.8-.8 3.4-.8 1.6 0 2 .8 3.4.8 1.4 0 2.3-1.2 3.1-2.5 1-1.4 1.4-2.8 1.4-2.9-.1-.1-3-1.1-3-3.9z" fill="#1D1E22"/>
</svg>"##;

const SVG_MAC_SPOTLIGHT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 26 24">
  <defs>
    <linearGradient id="spBg" x2="0" y2="1">
      <stop stop-color="#6EB5FF"/><stop offset="0.52" stop-color="#2A7CE8"/><stop offset="1" stop-color="#1E62C4"/>
    </linearGradient>
  </defs>
  <rect width="26" height="24" fill="url(#spBg)"/>
  <circle cx="11.5" cy="10.8" r="4.6" fill="none" stroke="#FFFFFF" stroke-width="1.9"/>
  <line x1="14.9" y1="14.2" x2="18.8" y2="18.1" stroke="#FFFFFF" stroke-width="2.1" stroke-linecap="round"/>
</svg>"##;

const SVG_MAC_WIFI: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#1F2228" stroke-width="2" stroke-linecap="round">
  <path d="M3.5 9.2C8.4 4.8 15.6 4.8 20.5 9.2"/>
  <path d="M6.8 12.8C9.8 10.1 14.2 10.1 17.2 12.8"/>
  <path d="M10.1 16.2C11.2 15.2 12.8 15.2 13.9 16.2"/>
  <circle cx="12" cy="19.2" r="1.4" fill="#1F2228" stroke="none"/>
</svg>"##;

const SVG_MAC_VOLUME: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <polygon points="4,9 8.5,9 13.5,4.8 13.5,19.2 8.5,15 4,15" fill="#1F2228"/>
  <path d="M16.2 8.8Q18.8 12 16.2 15.2" fill="none" stroke="#1F2228" stroke-width="1.8" stroke-linecap="round"/>
  <path d="M18.8 6.4Q22.5 12 18.8 17.6" fill="none" stroke="#1F2228" stroke-width="1.6" stroke-linecap="round"/>
</svg>"##;

/// Renders the translucent silver-white Mac OS X Aqua top menu bar.
pub fn emit_macos_menubar(state: &DesktopState, layers: &mut Vec<Layer>) {
    let active_app = match state.z_order.last().map(String::as_str) {
        Some("ai") => state.config.ai_name.as_str(),
        Some("browser") => "Safari",
        Some("explorer") => "Finder",
        Some("terminal") => "终端",
        Some("notepad") | Some("notes") => "备忘录",
        Some("viewer") => "预览",
        Some("player") => "QuickTime Player",
        Some("mail") => "邮件",
        Some("music_player") => "iTunes",
        Some("qq") | Some("chat_app") => "信息",
        _ => "Finder",
    };

    layers.push(ornament(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 26" preserveAspectRatio="none">
  <defs>
    <linearGradient id="mb" x2="0" y2="1">
      <stop stop-color="#F7F8FA" stop-opacity="0.95"/>
      <stop offset="0.48" stop-color="#E6E9EE" stop-opacity="0.93"/>
      <stop offset="0.52" stop-color="#DCE0E7" stop-opacity="0.93"/>
      <stop offset="1" stop-color="#CFD4DC" stop-opacity="0.94"/>
    </linearGradient>
  </defs>
  <rect width="1280" height="25" fill="url(#mb)"/>
  <line x1="0" y1="25.5" x2="1280" y2="25.5" stroke="#8E94A0" stroke-width="1"/>
</svg>"##,
        px_rect(0.0, 0.0, 1280.0, 26.0),
    ));

    // Apple menu logo
    layers.push(ornament(
        SVG_APPLE_MENU_LOGO,
        px_rect(14.0, 4.0, 16.0, 16.0),
    ));
    // Active app bold name
    layers.push(simple_text(
        active_app,
        px_rect(42.0, 4.0, 120.0, 19.0),
        13.2,
        Rgba::rgb(22, 24, 28),
        TextAlign::Left,
        true,
        Some(Rgba::new(255, 255, 255, 160)),
        None,
    ));
    // Classic macOS menu items
    let menus = "文件    编辑    显示    前往    窗口    帮助";
    layers.push(simple_text(
        menus,
        px_rect(134.0, 4.5, 360.0, 19.0),
        12.6,
        Rgba::rgb(32, 35, 42),
        TextAlign::Left,
        false,
        Some(Rgba::new(255, 255, 255, 150)),
        None,
    ));

    // Right status tray: Pinyin badge, Wi-Fi, Volume, Clock, Spotlight
    layers.push(Layer::RoundedRect {
        rect: px_rect(1078.0, 4.0, 20.0, 17.0),
        radius_px: 3.0,
        color: Rgba::rgb(46, 52, 62),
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
        "拼",
        px_rect(1078.0, 4.0, 20.0, 17.0),
        10.5,
        Rgba::rgb(255, 255, 255),
        TextAlign::Center,
        true,
        None,
        None,
    ));
    layers.push(ornament(SVG_MAC_WIFI, px_rect(1108.0, 4.0, 18.0, 17.0)));
    layers.push(ornament(SVG_MAC_VOLUME, px_rect(1134.0, 4.0, 17.0, 17.0)));
    layers.push(simple_text(
        &format!("周日 {}", state.clock),
        px_rect(1158.0, 4.5, 86.0, 19.0),
        12.4,
        Rgba::rgb(24, 26, 30),
        TextAlign::Right,
        false,
        Some(Rgba::new(255, 255, 255, 150)),
        None,
    ));
    layers.push(ornament(
        SVG_MAC_SPOTLIGHT,
        px_rect(1252.0, 0.0, 28.0, 25.0),
    ));
}

/// Renders classic Mac OS X right-aligned desktop icons (supports unlimited selective icons + project assets_lib!).
pub fn emit_macos_desktop_icons(state: &DesktopState, layers: &mut Vec<Layer>) {
    let items = state.resolved_desktop_icons();
    let max_per_col = 6usize;
    let start_y = 44.0f32;
    let step_y = 92.0f32;
    let col_w = 96.0f32;

    for (idx, item) in items.iter().enumerate() {
        let col = idx / max_per_col;
        let row = idx % max_per_col;
        let cx = REF_W - 56.0 - col as f32 * col_w;
        let y = start_y + row as f32 * step_y;

        emit_resolved_icon(
            state,
            item.icon.as_deref().unwrap_or(&item.name),
            px_rect(cx - 24.0, y, 48.0, 48.0),
            layers,
        );
        layers.push(simple_text(
            &item.name,
            px_rect(cx - 46.0, y + 51.0, 92.0, 32.0),
            11.4,
            Rgba::rgb(255, 255, 255),
            TextAlign::Center,
            true,
            Some(Rgba::new(0, 0, 0, 225)),
            None,
        ));
    }
}

/// Renders the iconic Snow Leopard 3D frosted-glass bottom Dock with selective app icons
/// and glowing blue-white active indicators under open windows.
pub fn emit_macos_dock(state: &DesktopState, layers: &mut Vec<Layer>) {
    let apps = state.resolved_dock_apps();
    let icon_sz = 44.0f32;
    let gap = 11.0f32;
    let total_icons = apps.len() + 1; // + Trash on right
    let inner_w =
        total_icons as f32 * icon_sz + (total_icons.saturating_sub(1)) as f32 * gap + 18.0;
    let dock_w = (inner_w + 36.0).clamp(240.0, 980.0);
    let dock_x = (REF_W - dock_w) * 0.5;
    let dock_y = REF_H - 64.0;

    // 3D perspective frosted-glass Snow Leopard shelf
    layers.push(ornament(
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {dock_w} 64" preserveAspectRatio="none">
  <defs>
    <linearGradient id="glassTop" x2="0" y2="1">
      <stop stop-color="#FFFFFF" stop-opacity="0.52"/>
      <stop offset="0.55" stop-color="#D8E2F2" stop-opacity="0.34"/>
      <stop offset="1" stop-color="#AAB8D0" stop-opacity="0.46"/>
    </linearGradient>
    <linearGradient id="glassEdge" x2="0" y2="1">
      <stop stop-color="#EBF2FF" stop-opacity="0.72"/>
      <stop offset="1" stop-color="#76849E" stop-opacity="0.75"/>
    </linearGradient>
  </defs>
  <polygon points="18,22 {tr},22 {dock_w},56 0,56" fill="url(#glassTop)" stroke="#FFFFFF" stroke-opacity="0.62" stroke-width="1.1"/>
  <rect x="0" y="56" width="{dock_w}" height="8" fill="url(#glassEdge)"/>
</svg>"##,
            tr = dock_w - 18.0
        ),
        px_rect(dock_x, dock_y, dock_w, 64.0),
    ));

    let mut cur_x = dock_x + (dock_w - inner_w) * 0.5;
    let icon_y = REF_H - 58.0;
    for app_id in &apps {
        let icon_key = match app_id.as_str() {
            "ai" => match state.config.ai_skin {
                crate::schema::AiSkin::Claude | crate::schema::AiSkin::ClaudeDark => "claude",
                crate::schema::AiSkin::ChatGpt | crate::schema::AiSkin::ChatGptDark => "chatgpt",
                _ => "gemini",
            },
            "explorer" => "finder",
            "browser" => "safari",
            other => other,
        };
        emit_resolved_icon(
            state,
            icon_key,
            px_rect(cur_x, icon_y, icon_sz, icon_sz),
            layers,
        );

        // Glowing blue-white active indicator dot under open apps
        if is_app_open(state, app_id) {
            layers.push(ornament(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 10">
  <defs><radialGradient id="dot"><stop offset="0%" stop-color="#FFFFFF"/><stop offset="45%" stop-color="#9BE2FF" stop-opacity="0.9"/><stop offset="100%" stop-color="#4A9EFF" stop-opacity="0"/></radialGradient></defs>
  <ellipse cx="9" cy="5" rx="8" ry="4.2" fill="url(#dot)"/>
</svg>"##,
                px_rect(cur_x + icon_sz * 0.5 - 9.0, REF_H - 12.0, 18.0, 10.0),
            ));
        }
        cur_x += icon_sz + gap;
    }

    // Classic Dock zebra-line divider before Trash
    layers.push(Layer::SolidRect {
        rect: px_rect(cur_x - 3.0, REF_H - 42.0, 1.5, 30.0),
        color: Rgba::new(255, 255, 255, 165),
        border_color: None,
        border_width: 0.0,
    });
    cur_x += 12.0;
    emit_resolved_icon(
        state,
        "trash_full",
        px_rect(cur_x, icon_y, icon_sz, icon_sz),
        layers,
    );
}

fn is_app_open(state: &DesktopState, app_id: &str) -> bool {
    match app_id {
        "finder" | "explorer" => true, // Finder is always running on macOS
        "ai" | "gemini" | "chatgpt" | "claude" => state.ai.open,
        "safari" | "browser" => state.browser.open,
        "qq" => state.qq.open,
        "terminal" => state.terminal.open,
        "notepad" | "notes" => state.notepad.open || state.notes.open,
        "viewer" | "photos" => state.viewer.open,
        "player" => state.player.open,
        "mail" => state.mail.open,
        "music_player" => state.music_player.open,
        "chat_app" | "wechat" | "imessage" => state.chat_app.open,
        _ => false,
    }
}

/// Renders an authentic Mac OS X Aqua window frame with brushed metal titlebar & red/yellow/green traffic lights.
pub fn emit_macos_window_frame(
    state: &DesktopState,
    win_id: &str,
    rect: NormRect,
    title: &str,
    body_color: Rgba,
    layers: &mut Vec<Layer>,
) -> NormRect {
    let x = rect.x * REF_W;
    let y = rect.y * REF_H;
    let w = rect.w * REF_W;
    let h = rect.h * REF_H;
    let active = focused(state, win_id);
    let title_h = 26.0f32;

    // Soft multi-layer macOS window drop shadow
    layers.push(Layer::RoundedRect {
        rect,
        radius_px: 8.0,
        color: body_color,
        gradient_end_color: None,
        border_color: Some(if active {
            Rgba::new(72, 76, 86, 215)
        } else {
            Rgba::new(118, 122, 132, 185)
        }),
        border_width: 1.0,
        shadow_color: Some(Rgba::new(0, 0, 0, if active { 145 } else { 85 })),
        shadow_blur_px: if active { 26.0 } else { 14.0 },
        shadow_offset_y: if active { 11.0 } else { 5.0 },
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });

    // Brushed Aqua metallic titlebar + glossy 3D red/yellow/green traffic lights
    let (top_c, bot_c, border_c) = if active {
        ("#E9EBEF", "#C5C8CE", "#8F939C")
    } else {
        ("#F3F4F6", "#DFDFE3", "#B5B7BD")
    };
    let traffic = if active {
        r##"<circle cx="16" cy="13" r="5.6" fill="#FF5F56" stroke="#D94138" stroke-width="0.9"/>
  <ellipse cx="16" cy="10.8" rx="3.4" ry="1.8" fill="#FFFFFF" opacity="0.48"/>
  <circle cx="35" cy="13" r="5.6" fill="#FFBD2E" stroke="#D89A17" stroke-width="0.9"/>
  <ellipse cx="35" cy="10.8" rx="3.4" ry="1.8" fill="#FFFFFF" opacity="0.48"/>
  <circle cx="54" cy="13" r="5.6" fill="#27C93F" stroke="#18A32D" stroke-width="0.9"/>
  <ellipse cx="54" cy="10.8" rx="3.4" ry="1.8" fill="#FFFFFF" opacity="0.48"/>"##
    } else {
        r##"<circle cx="16" cy="13" r="5.4" fill="#D2D4D8" stroke="#AEB1B8" stroke-width="0.9"/>
  <circle cx="35" cy="13" r="5.4" fill="#D2D4D8" stroke="#AEB1B8" stroke-width="0.9"/>
  <circle cx="54" cy="13" r="5.4" fill="#D2D4D8" stroke="#AEB1B8" stroke-width="0.9"/>"##
    };
    layers.push(ornament(
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {title_h}" preserveAspectRatio="none">
  <defs>
    <linearGradient id="aqHdr" x2="0" y2="1">
      <stop stop-color="{top_c}"/><stop offset="1" stop-color="{bot_c}"/>
    </linearGradient>
  </defs>
  <path d="M0 8 Q0 0 8 0 H{w8} Q{w} 0 {w} 8 V{title_h} H0 Z" fill="url(#aqHdr)"/>
  <line x1="0" y1="{th1}" x2="{w}" y2="{th1}" stroke="{border_c}" stroke-width="1"/>
  {traffic}
</svg>"##,
            w8 = (w - 8.0).max(8.0),
            th1 = title_h - 0.5
        ),
        px_rect(x, y, w, title_h),
    ));

    layers.push(simple_text(
        title,
        px_rect(x + 68.0, y + 4.5, (w - 136.0).max(40.0), 19.0),
        12.4,
        if active {
            Rgba::rgb(34, 36, 42)
        } else {
            Rgba::rgb(112, 116, 124)
        },
        TextAlign::Center,
        false,
        Some(Rgba::new(255, 255, 255, 165)),
        None,
    ));

    px_rect(
        x + 1.0,
        y + title_h,
        (w - 2.0).max(20.0),
        (h - title_h - 1.0).max(20.0),
    )
}

/// Renders classic translucent Mac OS X native Pinyin IME candidate floating bar with edge clamping.
pub fn emit_macos_ime_popup(
    anchor: NormRect,
    pinyin: &str,
    choices: &[String],
    vis_start: f32,
    vis_end: f32,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
) {
    let cands_joined = choices
        .iter()
        .take(5)
        .cloned()
        .collect::<Vec<_>>()
        .join("   ");
    let (cw, _) = tc.measure_text_bounds(&cands_joined, 4096., 13.0, 1.35, Some("cjk-sans"), false);
    let (pw, _) = tc.measure_text_bounds(pinyin, 4096., 12.2, 1.35, Some("cjk-sans"), false);
    let box_w = (cw.max(pw) + 46.0).clamp(180.0, 390.0) / REF_W;
    let box_h = 52.0 / REF_H;
    // Clamp strictly inside desktop viewport below menu bar and above Dock!
    let x = anchor.x.clamp(0.012, (0.988 - box_w).max(0.012));
    let y = anchor.y.clamp(0.042, (0.895 - box_h).max(0.042));
    let rect = NormRect::new(x, y, box_w, box_h);

    layers.push(Layer::RoundedRect {
        rect,
        radius_px: 8.0,
        color: Rgba::new(252, 253, 255, 244),
        gradient_end_color: None,
        border_color: Some(Rgba::rgb(196, 202, 214)),
        border_width: 1.0,
        shadow_color: Some(Rgba::new(0, 0, 0, 90)),
        shadow_blur_px: 14.0,
        shadow_offset_y: 5.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: vis_start,
        visible_end: vis_end,
    });
    // Divider line between pinyin and candidate row
    layers.push(Layer::RoundedRect {
        rect: NormRect::new(x + 0.008, y + 23.0 / REF_H, box_w - 0.016, 1.0 / REF_H),
        radius_px: 0.0,
        color: Rgba::rgb(228, 231, 238),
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
    // Pinyin preedit text
    layers.push(Layer::TextBox {
        reading_role: None,
        text: pinyin.to_string(),
        rect: NormRect::new(x + 0.010, y + 4.0 / REF_H, box_w - 0.020, 18.0 / REF_H),
        font_size: 12.0,
        line_height: 1.25,
        color: Rgba::rgb(46, 52, 64),
        font_family: Some("cjk-sans".into()),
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
    // Candidate pills (#1 highlighted with Aqua blue pill)
    let mut cx = x + 0.008;
    let cy = y + 27.0 / REF_H;
    for (idx, choice) in choices.iter().take(5).enumerate() {
        let (tw, _) = tc.measure_text_bounds(choice, 4096., 12.6, 1.3, Some("cjk-sans"), idx == 0);
        let pill_w = (tw + 12.0) / REF_W;
        if cx + pill_w > x + box_w - 0.004 {
            break;
        }
        if idx == 0 {
            layers.push(Layer::RoundedRect {
                rect: NormRect::new(cx, cy, pill_w, 20.0 / REF_H),
                radius_px: 5.0,
                color: Rgba::rgb(46, 124, 246),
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
        }
        layers.push(Layer::TextBox {
            reading_role: None,
            text: choice.clone(),
            rect: NormRect::new(
                cx + 4.0 / REF_W,
                cy + 2.0 / REF_H,
                pill_w - 4.0 / REF_W,
                18.0 / REF_H,
            ),
            font_size: 12.6,
            line_height: 1.25,
            color: if idx == 0 {
                Rgba::rgb(255, 255, 255)
            } else {
                Rgba::rgb(38, 42, 50)
            },
            font_family: Some("cjk-sans".into()),
            bold: idx == 0,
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
        cx += pill_w + 5.0 / REF_W;
    }
}

/// Resolves an icon key with full same-permission priority:
/// Project `assets_lib/icons/<key>.(svg|png)` -> Workspace/Global -> Built-in vector icons!
pub fn emit_resolved_icon(
    state: &DesktopState,
    key: &str,
    rect: NormRect,
    layers: &mut Vec<Layer>,
) {
    if let Some(asset) = state.asset_resolver.resolve(AssetKind::Icon, key) {
        if let Some(path) = asset.path {
            layers.push(Layer::Image {
                path,
                rect,
                fit: ImageFit::Contain,
                opacity: 1.0,
                opacity_end: None,
                grayscale: false,
                contrast: 1.0,
                zoom_start: 1.0,
                zoom_end: 1.0,
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
            });
            return;
        }
    }
    let svg = resolve_icon_svg_or_path(key);
    layers.push(ornament(svg, rect));
}
