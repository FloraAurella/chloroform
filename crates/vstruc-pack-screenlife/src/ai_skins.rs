//! 1:1 High-Fidelity 2026 Desktop/Web UI Renderers for Gemini, Claude, and ChatGPT.
//! Pixel-modeled directly from real 2026 reference screenshots:
//! - Gemini 2026: `#0F0F0F` matte black canvas, `#1B1B1B` borderless sidebar (Agent/新对话/库/已安排/自定义/笔记本/全部),
//!   bottom-left user+Pro+gear, top-right `⋮` only, logo-less borderless Markdown replies with hollow `◦` bullets,
//!   sleek borderless `#242424` pill composer (`+ 问问 Gemini` ... `Model ∨` + mic), compact topbar `= Model ∨`.
//! - Claude 2026 Desktop: `#191918` warm obsidian canvas + `#1D1D1C` sidebar with integrated native traffic lights
//!   & `[Chat | </>]` switcher, `+ New` / `Search` / `Artifacts` / `Plugins` / grouped sessions, centered Serif
//!   `"What's up next?"` greeting, iconic terracotta pixel mascot perched atop the composer, external bottom bar
//!   (`Folder ⌄`, `Local ⌄`, `Opus 5.6 High ⌄`). Also supports `claude_light` warm parchment `#FAF9F5`.
//! - ChatGPT 2026: Ultra-clean `#0D0D0D`/`#212121` (dark) or `#FFFFFF` (light) canvas, OpenAI rosette sidebar,
//!   minimal `ChatGPT ▾` header, logo-less welcome & logo-less borderless replies, full `28px` pill composer
//!   with `+`, mic, and circular blue/white send arrow + bottom disclaimer.

use crate::icons::{
    SVG_ALERT_RED, SVG_CHATGPT_MARK, SVG_CHECK_GREEN, SVG_GEMINI_AGENT, SVG_GEMINI_CUSTOMIZE,
    SVG_GEMINI_FILTER, SVG_GEMINI_GEAR, SVG_GEMINI_LIBRARY, SVG_GEMINI_MIC, SVG_GEMINI_MORE,
    SVG_GEMINI_NEW_CHAT, SVG_GEMINI_PLUS, SVG_GEMINI_SCHEDULE, SVG_GEMINI_SEARCH,
    SVG_GEMINI_SIDEBAR_TOGGLE, SVG_GEMINI_SPARKLE, SVG_TOOL_RUNNING,
};
use crate::macos::emit_macos_ime_popup;
use crate::markdown::{emit_markdown_blocks, measure_markdown_height, MarkdownStyle};
use crate::schema::{AiChromeMode, AiSkin, DesktopOs, ToolStatus};
use crate::state::{AiEntry, DesktopState, ImeOverlayState};
use crate::widgets::{
    draft_display, emit_evidence_card, emit_ime_popup, fit_screenlife_label, ime_candidates,
    measure_evidence_card_height, measure_norm_bounds, measure_norm_h, ornament, scrolled_text,
    simple_text, GeminiInput,
};
use vstruc_core::{ImageFit, Layer, NormRect, Rgba, TextAlign};
use vstruc_render::text::TextCompiler;

const REF_W: f32 = 1280.0;
const REF_H: f32 = 720.0;
const SANS: &str = "cjk-sans";
const SERIF: &str = "xp-serif";

/// Iconic terracotta pixel-art Claude Code / Desktop mascot perched on the composer top-right edge!
const SVG_CLAUDE_PIXEL_MASCOT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 24">
  <rect x="6" y="2" width="24" height="14" fill="#D97757"/>
  <rect x="2" y="7" width="4" height="5" fill="#D97757"/>
  <rect x="30" y="7" width="4" height="5" fill="#D97757"/>
  <rect x="10" y="7" width="3" height="4" fill="#191918"/>
  <rect x="23" y="7" width="3" height="4" fill="#191918"/>
  <rect x="7" y="16" width="3" height="6" fill="#D97757"/>
  <rect x="12" y="16" width="3" height="6" fill="#D97757"/>
  <rect x="21" y="16" width="3" height="6" fill="#D97757"/>
  <rect x="26" y="16" width="3" height="6" fill="#D97757"/>
</svg>"##;

pub const SVG_CLAUDE_SPARK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 36">
  <g stroke="#D97757" stroke-width="2.6" stroke-linecap="round">
    <line x1="18" y1="5" x2="18" y2="31"/><line x1="5" y1="18" x2="31" y2="18"/>
    <line x1="8.8" y1="8.8" x2="27.2" y2="27.2"/><line x1="27.2" y1="8.8" x2="8.8" y2="27.2"/>
  </g>
</svg>"##;

const SVG_CHATGPT_MARK_WHITE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <g fill="none" stroke="#EAEAEA" stroke-width="4.2" stroke-linecap="round">
    <circle cx="32" cy="21" r="11"/><circle cx="42" cy="27" r="11"/>
    <circle cx="42" cy="38" r="11"/><circle cx="32" cy="43" r="11"/>
    <circle cx="22" cy="38" r="11"/><circle cx="22" cy="27" r="11"/>
  </g>
</svg>"##;

const SVG_VERTICAL_DOTS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 20">
  <circle cx="8" cy="4.5" r="1.4" fill="#9E9E9E"/>
  <circle cx="8" cy="10" r="1.4" fill="#9E9E9E"/>
  <circle cx="8" cy="15.5" r="1.4" fill="#9E9E9E"/>
</svg>"##;

const SVG_TWO_LINE_MENU: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <line x1="4" y1="9" x2="20" y2="9" stroke="#E2E2E2" stroke-width="1.8" stroke-linecap="round"/>
  <line x1="4" y1="15" x2="17" y2="15" stroke="#E2E2E2" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##;

/// Exact Gemini 2026 action bar: `👍 👎 ↻ 📋 ···`
fn gemini_action_bar_svg(stroke: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 144 20">
  <!-- Thumbs Up -->
  <g transform="translate(0 1)" fill="none" stroke="{stroke}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
    <path d="M3.5 9H6V15.5H3.5Z M6 9L8.8 4.2C9.4 3.2 10.6 3.6 10.4 5L9.9 7.5H13.4C14.3 7.5 14.9 8.3 14.7 9.2L13.8 14C13.6 14.8 12.9 15.5 12 15.5H6"/>
  </g>
  <!-- Thumbs Down -->
  <g transform="translate(26 1)" fill="none" stroke="{stroke}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
    <path d="M3.5 3H6V9.5H3.5Z M6 9.5L8.8 14.3C9.4 15.3 10.6 14.9 10.4 13.5L9.9 11H13.4C14.3 11 14.9 10.2 14.7 9.3L13.8 4.5C13.6 3.7 12.9 3 12 3H6"/>
  </g>
  <!-- Refresh -->
  <g transform="translate(52 1)" fill="none" stroke="{stroke}" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
    <path d="M13.8 9.2A5 5 0 1 1 12.2 5.4"/>
    <polyline points="12.4 2.6 12.6 5.8 9.4 5.6"/>
  </g>
  <!-- Copy -->
  <g transform="translate(78 1)" fill="none" stroke="{stroke}" stroke-width="1.4" stroke-linejoin="round">
    <rect x="4" y="5.5" width="7.5" height="9" rx="1.6"/>
    <path d="M7 5.5V4A1.5 1.5 0 0 1 8.5 2.5H13A1.5 1.5 0 0 1 14.5 4V11A1.5 1.5 0 0 1 13 12.5H11.5"/>
  </g>
  <!-- More -->
  <g transform="translate(104 1)" fill="{stroke}">
    <circle cx="4" cy="9.5" r="1.25"/><circle cx="9.5" cy="9.5" r="1.25"/><circle cx="15" cy="9.5" r="1.25"/>
  </g>
</svg>"##
    )
}

/// Exact ChatGPT / Claude action bar: `📋 👍 👎 ↻`
fn standard_action_bar_svg(stroke: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 116 20">
  <g transform="translate(0 1)" fill="none" stroke="{stroke}" stroke-width="1.4" stroke-linejoin="round">
    <rect x="4" y="5.5" width="7.5" height="9" rx="1.6"/>
    <path d="M7 5.5V4A1.5 1.5 0 0 1 8.5 2.5H13A1.5 1.5 0 0 1 14.5 4V11A1.5 1.5 0 0 1 13 12.5H11.5"/>
  </g>
  <g transform="translate(24 1)" fill="none" stroke="{stroke}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
    <path d="M3.5 9H6V15.5H3.5Z M6 9L8.8 4.2C9.4 3.2 10.6 3.6 10.4 5L9.9 7.5H13.4C14.3 7.5 14.9 8.3 14.7 9.2L13.8 14C13.6 14.8 12.9 15.5 12 15.5H6"/>
  </g>
  <g transform="translate(48 1)" fill="none" stroke="{stroke}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
    <path d="M3.5 3H6V9.5H3.5Z M6 9.5L8.8 14.3C9.4 15.3 10.6 14.9 10.4 13.5L9.9 11H13.4C14.3 11 14.9 10.2 14.7 9.3L13.8 4.5C13.6 3.7 12.9 3 12 3H6"/>
  </g>
  <g transform="translate(72 1)" fill="none" stroke="{stroke}" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
    <path d="M13.8 9.2A5 5 0 1 1 12.2 5.4"/>
    <polyline points="12.4 2.6 12.6 5.8 9.4 5.6"/>
  </g>
</svg>"##
    )
}

fn bubble_svg(w: f32, h: f32, fill: &str, stroke: Option<&str>, asymmetric: bool) -> String {
    let r = 18.0f32.min(h * 0.48).min(w * 0.45);
    let tr = if asymmetric { 5.0f32.min(r) } else { r };
    let st = stroke
        .map(|s| format!(r#"stroke="{s}" stroke-width="1""#))
        .unwrap_or_default();
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" preserveAspectRatio="none">
  <path d="M{r},0.5 H{wtr} Q{w1},0.5 {w1},{tr} V{hr} Q{w1},{h1} {wr},{h1} H{r} Q0.5,{h1} 0.5,{hr} V{r} Q0.5,0.5 {r},0.5 Z" fill="{fill}" {st}/>
</svg>"##,
        w1 = (w - 0.5).max(1.0),
        h1 = (h - 0.5).max(1.0),
        wtr = (w - tr).max(r),
        wr = (w - r).max(r),
        hr = (h - r).max(r),
    )
}

fn hex(c: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SkinBrand {
    Gemini,
    ChatGpt,
    Claude,
}

#[derive(Debug, Clone)]
struct AiTokens {
    brand: SkinBrand,
    dark: bool,
    bg: Rgba,
    sidebar_bg: Rgba,
    sidebar_divider: Option<Rgba>,
    active_pill: Rgba,
    surface: Rgba,
    composer_bg: Rgba,
    composer_border: Option<Rgba>,
    composer_radius: f32,
    user_bubble_bg: Rgba,
    asymmetric_user_bubble: bool,
    ink: Rgba,
    muted: Rgba,
    subtle: Rgba,
    accent: Rgba,
    avatar_bg: Rgba,
    send_bg: Rgba,
    send_fg: Rgba,
    action_stroke: &'static str,
    url: &'static str,
    disclaimer: &'static str,
    md_style: MarkdownStyle,
}

impl AiTokens {
    fn for_skin(skin: AiSkin) -> Self {
        match skin {
            // 1:1 from user's real 2026 Gemini screenshots (media_1798199137676 + media_1798199150591)
            AiSkin::Gemini | AiSkin::GeminiLegacy => Self {
                brand: SkinBrand::Gemini,
                dark: true,
                bg: Rgba::rgb(15, 15, 15),         // #0F0F0F matte obsidian
                sidebar_bg: Rgba::rgb(27, 27, 27), // #1B1B1B soft charcoal sidebar
                sidebar_divider: None,             // Seamless borderless edge!
                active_pill: Rgba::rgb(15, 15, 15), // Active chat pill matches main canvas
                surface: Rgba::rgb(26, 26, 26),    // #1A1A1A suggestion / tool cards
                composer_bg: Rgba::rgb(36, 36, 36), // #242424 borderless floating pill!
                composer_border: None,
                composer_radius: 26.0,
                user_bubble_bg: Rgba::rgb(38, 38, 40),
                asymmetric_user_bubble: true,
                ink: Rgba::rgb(236, 236, 236),
                muted: Rgba::rgb(164, 164, 164),
                subtle: Rgba::rgb(116, 116, 116),
                accent: Rgba::rgb(138, 180, 248),
                avatar_bg: Rgba::rgb(66, 108, 198),
                send_bg: Rgba::rgb(58, 114, 234),
                send_fg: Rgba::rgb(255, 255, 255),
                action_stroke: "#9A9A9A",
                url: "gemini.google.com/app",
                disclaimer: "Gemini 是一款 AI 工具，其回答未必正确无误。",
                md_style: MarkdownStyle {
                    ink: Rgba::rgb(236, 236, 236),
                    muted: Rgba::rgb(164, 164, 164),
                    accent: Rgba::rgb(220, 220, 220),
                    bullet_color: Rgba::rgb(196, 196, 196),
                    hollow_bullets: true, // Exact `◦` hollow circles from user's Gemini screenshot!
                    code_bg: Rgba::rgb(22, 22, 24),
                    code_header_bg: Rgba::rgb(34, 34, 38),
                    code_border: Rgba::rgb(46, 46, 50),
                    code_ink: Rgba::rgb(206, 226, 255),
                    font_family: SANS.into(),
                    heading_font_family: SANS.into(),
                    body_size: 13.6,
                    line_height: 1.52,
                },
            },
            AiSkin::GeminiLight => Self {
                brand: SkinBrand::Gemini,
                dark: false,
                bg: Rgba::rgb(255, 255, 255),
                sidebar_bg: Rgba::rgb(240, 244, 249),
                sidebar_divider: None,
                active_pill: Rgba::rgb(211, 227, 253),
                surface: Rgba::rgb(240, 244, 249),
                composer_bg: Rgba::rgb(240, 244, 249),
                composer_border: None,
                composer_radius: 26.0,
                user_bubble_bg: Rgba::rgb(233, 238, 246),
                asymmetric_user_bubble: true,
                ink: Rgba::rgb(31, 31, 31),
                muted: Rgba::rgb(95, 99, 104),
                subtle: Rgba::rgb(132, 136, 142),
                accent: Rgba::rgb(26, 115, 232),
                avatar_bg: Rgba::rgb(26, 115, 232),
                send_bg: Rgba::rgb(26, 115, 232),
                send_fg: Rgba::rgb(255, 255, 255),
                action_stroke: "#5F6368",
                url: "gemini.google.com/app",
                disclaimer: "Gemini 是一款 AI 工具，其回答未必正确无误。",
                md_style: MarkdownStyle {
                    ink: Rgba::rgb(31, 31, 31),
                    muted: Rgba::rgb(95, 99, 104),
                    accent: Rgba::rgb(26, 115, 232),
                    bullet_color: Rgba::rgb(78, 82, 88),
                    hollow_bullets: true,
                    code_bg: Rgba::rgb(248, 249, 250),
                    code_header_bg: Rgba::rgb(236, 240, 246),
                    code_border: Rgba::rgb(218, 224, 232),
                    code_ink: Rgba::rgb(28, 44, 72),
                    font_family: SANS.into(),
                    heading_font_family: SANS.into(),
                    body_size: 13.6,
                    line_height: 1.52,
                },
            },
            // 1:1 from user's real 2026 Claude Desktop Dark screenshots (media_1798199321777 + media_1798199334950)
            AiSkin::Claude | AiSkin::ClaudeDark => Self {
                brand: SkinBrand::Claude,
                dark: true,
                bg: Rgba::rgb(25, 25, 24),         // #191918 warm obsidian
                sidebar_bg: Rgba::rgb(29, 29, 28), // #1D1D1C warm charcoal sidebar
                sidebar_divider: Some(Rgba::rgb(44, 44, 42)), // Crisp subtle 1px hairline
                active_pill: Rgba::rgb(54, 54, 52), // #363634 `+ New` highlight bar
                surface: Rgba::rgb(38, 38, 36),    // #262624 cards
                composer_bg: Rgba::rgb(43, 43, 41), // #2B2B29 rounded composer box
                composer_border: Some(Rgba::rgb(68, 68, 65)), // #444441 subtle warm border
                composer_radius: 15.0,
                user_bubble_bg: Rgba::rgb(46, 46, 43), // #2E2E2B warm subtle user block
                asymmetric_user_bubble: false,
                ink: Rgba::rgb(238, 236, 230),
                muted: Rgba::rgb(154, 152, 146),
                subtle: Rgba::rgb(112, 110, 104),
                accent: Rgba::rgb(217, 119, 87), // #D97757 iconic terracotta
                avatar_bg: Rgba::rgb(78, 128, 206), // Clean blue avatar circle like user's `Q`
                send_bg: Rgba::rgb(217, 119, 87),
                send_fg: Rgba::rgb(255, 255, 255),
                action_stroke: "#9A9892",
                url: "claude.ai/new",
                disclaimer: "",
                md_style: MarkdownStyle {
                    ink: Rgba::rgb(238, 236, 230),
                    muted: Rgba::rgb(154, 152, 146),
                    accent: Rgba::rgb(217, 119, 87),
                    bullet_color: Rgba::rgb(180, 178, 170),
                    hollow_bullets: false,
                    code_bg: Rgba::rgb(32, 32, 30),
                    code_header_bg: Rgba::rgb(44, 44, 41),
                    code_border: Rgba::rgb(62, 62, 58),
                    code_ink: Rgba::rgb(232, 222, 204),
                    font_family: SANS.into(),
                    heading_font_family: SERIF.into(),
                    body_size: 13.6,
                    line_height: 1.50,
                },
            },
            // 1:1 from live 2026 ChatGPT (chatgpt.com dark & light)
            AiSkin::ChatGptDark => Self {
                brand: SkinBrand::ChatGpt,
                dark: true,
                bg: Rgba::rgb(13, 13, 13), // #0D0D0D live chatgpt.com 2026 dark
                sidebar_bg: Rgba::rgb(23, 23, 23), // #171717
                sidebar_divider: Some(Rgba::rgb(38, 38, 38)),
                active_pill: Rgba::rgb(34, 34, 34),
                surface: Rgba::rgb(32, 32, 32),
                composer_bg: Rgba::rgb(42, 42, 42), // #2A2A2A full pill composer
                composer_border: Some(Rgba::rgb(58, 58, 58)),
                composer_radius: 26.0,
                user_bubble_bg: Rgba::rgb(26, 44, 116), // Signature 2026 dark-navy pill or #2F2F2F
                asymmetric_user_bubble: false,
                ink: Rgba::rgb(238, 238, 238),
                muted: Rgba::rgb(158, 158, 158),
                subtle: Rgba::rgb(112, 112, 112),
                accent: Rgba::rgb(52, 108, 230),
                avatar_bg: Rgba::rgb(16, 163, 127),
                send_bg: Rgba::rgb(52, 108, 230),
                send_fg: Rgba::rgb(255, 255, 255),
                action_stroke: "#9E9E9E",
                url: "chatgpt.com",
                disclaimer: "ChatGPT 是 AI，可能会犯错。请核查重要信息。",
                md_style: MarkdownStyle {
                    ink: Rgba::rgb(238, 238, 238),
                    muted: Rgba::rgb(158, 158, 158),
                    accent: Rgba::rgb(238, 238, 238),
                    bullet_color: Rgba::rgb(200, 200, 200),
                    hollow_bullets: false,
                    code_bg: Rgba::rgb(20, 20, 20),
                    code_header_bg: Rgba::rgb(36, 36, 36),
                    code_border: Rgba::rgb(54, 54, 54),
                    code_ink: Rgba::rgb(206, 228, 255),
                    font_family: SANS.into(),
                    heading_font_family: SANS.into(),
                    body_size: 13.6,
                    line_height: 1.52,
                },
            },
            AiSkin::ChatGpt => Self {
                brand: SkinBrand::ChatGpt,
                dark: false,
                bg: Rgba::rgb(255, 255, 255),
                sidebar_bg: Rgba::rgb(249, 249, 249),
                sidebar_divider: Some(Rgba::rgb(236, 236, 236)),
                active_pill: Rgba::rgb(236, 236, 236),
                surface: Rgba::rgb(244, 244, 244),
                composer_bg: Rgba::rgb(255, 255, 255),
                composer_border: Some(Rgba::rgb(224, 224, 224)),
                composer_radius: 26.0,
                user_bubble_bg: Rgba::rgb(244, 244, 244),
                asymmetric_user_bubble: false,
                ink: Rgba::rgb(13, 13, 13),
                muted: Rgba::rgb(107, 107, 107),
                subtle: Rgba::rgb(142, 142, 142),
                accent: Rgba::rgb(13, 13, 13),
                avatar_bg: Rgba::rgb(16, 163, 127),
                send_bg: Rgba::rgb(13, 13, 13),
                send_fg: Rgba::rgb(255, 255, 255),
                action_stroke: "#6B6B6B",
                url: "chatgpt.com",
                disclaimer: "ChatGPT 是 AI，可能会犯错。请核查重要信息。",
                md_style: MarkdownStyle {
                    ink: Rgba::rgb(13, 13, 13),
                    muted: Rgba::rgb(107, 107, 107),
                    accent: Rgba::rgb(13, 13, 13),
                    bullet_color: Rgba::rgb(72, 72, 72),
                    hollow_bullets: false,
                    code_bg: Rgba::rgb(248, 248, 248),
                    code_header_bg: Rgba::rgb(238, 238, 238),
                    code_border: Rgba::rgb(226, 226, 226),
                    code_ink: Rgba::rgb(24, 28, 36),
                    font_family: SANS.into(),
                    heading_font_family: SANS.into(),
                    body_size: 13.6,
                    line_height: 1.52,
                },
            },
        }
    }
}

struct Pane {
    rect: NormRect,
    w: f32,
    h: f32,
}

impl Pane {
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
        ornament(svg, self.at(cx - size * 0.5, cy - size * 0.5, size, size))
    }
}

/// 1:1 High-fidelity entry point for Gemini, Claude, and ChatGPT desktop/web windows.
pub(crate) fn emit_official_ai_window(
    state: &DesktopState,
    tc: &mut TextCompiler,
    editor: GeminiInput<'_>,
    layers: &mut Vec<Layer>,
) {
    let tok = AiTokens::for_skin(state.config.ai_skin);
    let r = state.ai.rect;

    // 1. Clean native app shell (only draw browser URL bar when explicitly `BrowserTab`)
    let inner_rect = emit_outer_shell(state, &tok, r, layers);

    // 1b. High-fidelity HTML/CSS Headless Chrome rendering path (with automatic Rust fallback)
    if try_emit_web_ai_surface(state, inner_rect, tc, editor, layers) {
        return;
    }

    let win = Pane::new(inner_rect);
    let welcome = state.ai.entries.is_empty() && !editor.active();

    let show_sidebar = (win.w >= 540.0 && state.config.ai_sidebar_expanded)
        || (win.w >= 720.0 && !state.config.ai_header_model);
    let rail_w = if !show_sidebar {
        0.0
    } else {
        (win.w * 0.21).clamp(158.0, 214.0)
    };

    if show_sidebar {
        let rail = Pane::new(win.at(0.0, 0.0, rail_w, win.h));
        emit_brand_sidebar(state, &tok, &rail, layers);
    }

    let main = Pane::new(win.at(rail_w, 0.0, (win.w - rail_w).max(80.0), win.h));
    let topbar_h = emit_brand_topbar(state, &tok, &main, show_sidebar, tc, layers);

    if welcome {
        emit_brand_welcome(state, &tok, &main, topbar_h, tc, layers);
        return;
    }

    // 2. Bottom Composer Geometry
    let col_w = (main.w * 0.80).clamp(320.0, 640.0).min(main.w - 32.0);
    let bottom_extra = match tok.brand {
        SkinBrand::Claude => 30.0, // External bottom row: `Folder ⌄  Local ⌄ ... Opus High ⌄`
        _ => 22.0,                 // Centered disclaimer line
    };
    let base_comp_h: f32 = match tok.brand {
        SkinBrand::Claude => 84.0,
        _ => 48.0, // Real 2026 Gemini & ChatGPT idle composer is a sleek single-row 48px pill!
    };
    let comp_h = if editor.continuous {
        (main.h * 0.18).clamp(base_comp_h.max(66.0), 96.0)
    } else if let Some(input) = editor.ime {
        let text_h = measure_norm_h(
            tc,
            &draft_display(input, false),
            (col_w - 40.0) / REF_W,
            13.6,
            1.42,
            false,
        ) * REF_H;
        (text_h + 44.0).clamp(base_comp_h.max(68.0), (main.h * 0.36).max(74.0))
    } else {
        base_comp_h
    };
    let comp_rect = main.at(
        (main.w - col_w) * 0.5,
        main.h - comp_h - bottom_extra - 8.0,
        col_w,
        comp_h,
    );

    let ime_reserve = if editor.continuous || editor.ime.is_some_and(ime_candidates) {
        56.0
    } else {
        0.0
    };

    // 3. Conversation Stream (100% Logo-less & Bubble-less AI prose, exact match to real screenshots!)
    let body_rect = main.at(
        8.0,
        topbar_h + 2.0,
        main.w - 16.0,
        (main.h - topbar_h - comp_h - bottom_extra - 22.0 - ime_reserve).max(40.0),
    );
    let content_x = comp_rect.x;
    let content_w = comp_rect.w;

    if !state.ai.entries.is_empty() {
        let heights: Vec<f32> = state
            .ai
            .entries
            .iter()
            .map(|e| measure_entry(e, content_w, &tok, tc))
            .collect();
        let gap = 0.022;
        let total_h = heights.iter().sum::<f32>() + gap * heights.len().saturating_sub(1) as f32;
        let top_pad = 0.012;
        let avail_h = (body_rect.h - top_pad).max(0.05);
        let mut cur_y = if total_h <= avail_h {
            body_rect.y + top_pad
        } else {
            body_rect.y + body_rect.h - total_h - 0.008
        };
        let clip = Some(body_rect);
        for (entry, &eh) in state.ai.entries.iter().zip(&heights) {
            if cur_y + eh > body_rect.y && cur_y < body_rect.y + body_rect.h {
                emit_entry(entry, content_x, cur_y, content_w, &tok, tc, clip, layers);
            }
            cur_y += eh + gap;
        }
    }

    // 4. Bottom Composer + External Footer (Claude `Opus High ⌄` / Gemini & ChatGPT disclaimer)
    emit_brand_composer(
        state,
        &tok,
        &main,
        comp_rect,
        show_sidebar,
        tc,
        editor,
        layers,
    );
}

fn web_ime_anchor(inner_rect: NormRect, metrics: Option<&crate::web_ui::WebUiMetrics>) -> NormRect {
    if let Some(m) = metrics {
        let sx = inner_rect.w / m.width.max(1.0);
        let sy = inner_rect.h / m.height.max(1.0);
        let comp = m.composer.or(m.draft);
        let comp_y = comp.map(|c| c.y).unwrap_or((m.height - 76.0).max(16.0));
        let comp_h = comp.map(|c| c.h).unwrap_or(48.0);
        let comp_x = comp.map(|c| c.x).unwrap_or(16.0);
        let comp_w = comp.map(|c| c.w).unwrap_or((m.width - 32.0).max(180.0));
        let cx_css = m
            .caret
            .map(|c| {
                c.x.clamp(comp_x + 8.0, (comp_x + comp_w - 140.0).max(comp_x + 8.0))
            })
            .unwrap_or(comp_x + 12.0);
        let popup_h_px = 54.0;
        let below_y = comp_y + comp_h + 6.0;
        let cy_css = if below_y + popup_h_px <= m.height - 16.0 {
            below_y
        } else {
            (comp_y - popup_h_px - 6.0).max(8.0)
        };
        return NormRect::new(
            inner_rect.x + cx_css * sx,
            inner_rect.y + cy_css * sy,
            (comp_w.min(390.0)) * sx,
            popup_h_px * sy,
        );
    }
    NormRect::new(
        inner_rect.x + 18.0 / REF_W,
        (inner_rect.y + inner_rect.h - 134.0 / REF_H).max(inner_rect.y + 8.0 / REF_H),
        ((inner_rect.w * REF_W - 36.0).min(380.0)) / REF_W,
        54.0 / REF_H,
    )
}

fn try_emit_web_ai_surface(
    state: &DesktopState,
    inner_rect: NormRect,
    tc: &mut TextCompiler,
    editor: GeminiInput<'_>,
    layers: &mut Vec<Layer>,
) -> bool {
    let img_rect = NormRect::new(
        inner_rect.x + 1.0 / REF_W,
        inner_rect.y + 1.0 / REF_H,
        (inner_rect.w - 2.0 / REF_W).max(0.05),
        (inner_rect.h - 2.0 / REF_H).max(0.05),
    );
    let inner_w_px = img_rect.w * REF_W;
    let inner_h_px = img_rect.h * REF_H;
    let hide_traffic_lights = state.config.ai_chrome == AiChromeMode::BrowserTab
        || state.config.os != DesktopOs::MacOsAqua;

    // Animated thinking / token-streaming sequence path (when not inside a frame-by-frame typing track)
    if editor.track.is_none() && editor.ime.is_none() {
        if let Some(phase) = state.ai.anim_phase {
            let mut frames_spec: Vec<(f32, f32, crate::web_ui::WebAnimFrame)> = Vec::new();
            match phase {
                crate::state::AiAnimPhase::Thinking { duration_sec } => {
                    let steps = (duration_sec * 18.0).round().clamp(16.0, 76.0) as usize;
                    for i in 0..steps {
                        let s = i as f32 / steps as f32;
                        let e = (i + 1) as f32 / steps as f32;
                        frames_spec.push((
                            s,
                            e,
                            crate::web_ui::WebAnimFrame {
                                anim_t: s * duration_sec,
                                anim_dur: duration_sec,
                                stream_progress: None,
                            },
                        ));
                    }
                }
                crate::state::AiAnimPhase::StreamingReply { duration_sec } => {
                    // Decouple brisk ~22 Hz token streaming (1.6-3.4s) from total reading hold
                    // so long reading clips never stretch streaming into choppy ~4 FPS steps.
                    let stream_sec = (duration_sec * 0.42)
                        .clamp(1.6, 3.4)
                        .min(duration_sec * 0.72);
                    let stream_end = (stream_sec / duration_sec.max(0.1)).clamp(0.25, 0.78);
                    let stream_steps = (stream_sec * 22.0).round().clamp(24.0, 76.0) as usize;
                    for i in 0..stream_steps {
                        let s = (i as f32 / stream_steps as f32) * stream_end;
                        let e = ((i + 1) as f32 / stream_steps as f32) * stream_end;
                        let p = (i + 1) as f32 / stream_steps as f32;
                        frames_spec.push((
                            s,
                            e,
                            crate::web_ui::WebAnimFrame {
                                anim_t: s * duration_sec,
                                anim_dur: duration_sec,
                                stream_progress: Some(p.min(0.99)),
                            },
                        ));
                    }
                    // Final completed hold slice with action bar & citations fully visible
                    frames_spec.push((
                        stream_end,
                        1.0,
                        crate::web_ui::WebAnimFrame {
                            anim_t: duration_sec,
                            anim_dur: duration_sec,
                            stream_progress: Some(1.0),
                        },
                    ));
                }
            }

            // Probe first animated slice before emitting any layers
            let Some((_, _, first_anim)) = frames_spec.first().copied() else {
                return false;
            };
            let Some(first_render) = crate::web_ui::try_render_ai_surface(
                state,
                None,
                inner_w_px,
                inner_h_px,
                hide_traffic_lights,
                Some(first_anim),
            ) else {
                return false;
            };

            let mut first_opt = Some(first_render);
            for (vs, ve, af) in frames_spec {
                let rendered = if let Some(r) = first_opt.take() {
                    r
                } else {
                    match crate::web_ui::try_render_ai_surface(
                        state,
                        None,
                        inner_w_px,
                        inner_h_px,
                        hide_traffic_lights,
                        Some(af),
                    ) {
                        Some(r) => r,
                        None => continue,
                    }
                };
                layers.push(Layer::Image {
                    path: rendered.png_path,
                    rect: img_rect,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.0,
                    zoom_start: 1.0,
                    zoom_end: 1.0,
                    visible_start: vs,
                    visible_end: ve,
                    clip_rect: Some(img_rect),
                });
            }
            return true;
        }
    }

    // Probe initial state first so if Web UI is disabled or falls back, we emit zero partial layers.
    let first_ime = editor
        .track
        .and_then(|t| {
            t.frames
                .iter()
                .find(|f| f.ime.target == "ai")
                .map(|f| &f.ime)
        })
        .or(editor.ime);
    let Some(first_render) = crate::web_ui::try_render_ai_surface(
        state,
        first_ime,
        inner_w_px,
        inner_h_px,
        hide_traffic_lights,
        None,
    ) else {
        return false;
    };

    let mut first_opt = Some(first_render);
    editor.snapshots(layers, |ime, layers| {
        let rendered = if let Some(r) = first_opt.take() {
            r
        } else {
            match crate::web_ui::try_render_ai_surface(
                state,
                ime,
                inner_w_px,
                inner_h_px,
                hide_traffic_lights,
                None,
            ) {
                Some(r) => r,
                None => return,
            }
        };
        layers.push(Layer::Image {
            path: rendered.png_path,
            rect: img_rect,
            fit: ImageFit::Cover,
            opacity: 1.0,
            opacity_end: None,
            grayscale: false,
            contrast: 1.0,
            zoom_start: 1.0,
            zoom_end: 1.0,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: Some(img_rect),
        });
        if let Some(ime) = ime {
            if ime_candidates(ime) {
                let anchor = web_ime_anchor(img_rect, rendered.metrics.as_ref());
                let py = ime.pinyin.as_deref().unwrap_or_default();
                if state.config.os == DesktopOs::MacOsAqua {
                    emit_macos_ime_popup(
                        anchor,
                        py,
                        &ime.choices,
                        ime.ime_vis_start,
                        ime.ime_vis_end,
                        tc,
                        layers,
                    );
                } else {
                    emit_ime_popup(
                        anchor,
                        py,
                        &ime.choices,
                        ime.ime_vis_start,
                        ime.ime_vis_end,
                        tc,
                        layers,
                    );
                }
            }
        }
    });
    true
}

fn ai_shell_inner_rect(state: &DesktopState) -> NormRect {
    let r = state.ai.rect;
    if state.config.ai_chrome != AiChromeMode::BrowserTab {
        return r;
    }
    let p = Pane::new(r);
    let bar_h = 30.0;
    p.at(0.5, bar_h, p.w - 1.0, (p.h - bar_h - 0.5).max(40.0))
}

/// Computes the exact normalized desktop click point `(x, y)` inside the AI composer text field.
///
/// When the Headless Chrome Web UI renderer is active, queries the live DOM bounding box
/// (`metrics.draft` / `metrics.composer`, cached by SHA-256 so there is zero redundant rendering)
/// and maps CSS pixels directly to normalized desktop coordinates. Otherwise falls back to
/// exact Rust skin composer geometry.
pub(crate) fn ai_composer_click_point(state: &DesktopState) -> (f32, f32) {
    let inner_rect = ai_shell_inner_rect(state);
    let img_rect = NormRect::new(
        inner_rect.x + 1.0 / REF_W,
        inner_rect.y + 1.0 / REF_H,
        (inner_rect.w - 2.0 / REF_W).max(0.05),
        (inner_rect.h - 2.0 / REF_H).max(0.05),
    );
    let inner_w_px = img_rect.w * REF_W;
    let inner_h_px = img_rect.h * REF_H;
    let hide_traffic_lights = state.config.ai_chrome == AiChromeMode::BrowserTab
        || state.config.os != DesktopOs::MacOsAqua;

    let uses_official = !(state.config.ai_skin == AiSkin::GeminiLegacy
        || (state.config.ai_skin == AiSkin::Gemini
            && state.config.ai_header_model
            && state.config.ai_renderer != crate::schema::AiRenderer::Web));

    if uses_official {
        if let Some(rendered) = crate::web_ui::try_render_ai_surface(
            state,
            None,
            inner_w_px,
            inner_h_px,
            hide_traffic_lights,
            None,
        ) {
            if let Some(m) = rendered.metrics.as_ref() {
                if let Some(box_css) = m.draft.or(m.composer) {
                    let sx = img_rect.w / m.width.max(1.0);
                    let sy = img_rect.h / m.height.max(1.0);
                    // Click cleanly inside the open left-center of the input field (on/beside placeholder text)
                    let click_x_css =
                        box_css.x + (box_css.w * 0.34).clamp(24.0, 128.0).min(box_css.w * 0.65);
                    let click_y_css = box_css.y + box_css.h * 0.50;
                    return (
                        (img_rect.x + click_x_css * sx).clamp(0.02, 0.98),
                        (img_rect.y + click_y_css * sy).clamp(0.02, 0.98),
                    );
                }
            }
        }
    }

    // Exact Rust fallback geometry matching `emit_official_ai_window` & `emit_gemini_agent_window`
    let tok = AiTokens::for_skin(state.config.ai_skin);
    let win = Pane::new(inner_rect);
    let show_sidebar = uses_official
        && ((win.w >= 540.0 && state.config.ai_sidebar_expanded)
            || (win.w >= 720.0 && !state.config.ai_header_model));
    let rail_w = if !show_sidebar {
        0.0
    } else {
        (win.w * 0.21).clamp(158.0, 214.0)
    };
    let main = Pane::new(win.at(rail_w, 0.0, (win.w - rail_w).max(80.0), win.h));
    let welcome = uses_official && state.ai.entries.is_empty() && state.ai_draft.is_none();

    if welcome {
        let topbar_h = 44.0;
        let cy = topbar_h + (main.h - topbar_h) * 0.46;
        let col_w = (main.w * 0.76).clamp(320.0, 600.0).min(main.w - 36.0);
        let comp_x = main.w * 0.5 - col_w * 0.5;
        let (comp_y, comp_h) = match tok.brand {
            SkinBrand::Claude => (cy - 8.0, 86.0),
            SkinBrand::Gemini => (cy - 4.0, 52.0),
            SkinBrand::ChatGpt => (cy - 2.0, 54.0),
        };
        let pt = main.at(
            comp_x + (col_w * 0.34).clamp(28.0, 128.0),
            comp_y + comp_h * 0.48,
            1.0,
            1.0,
        );
        return (pt.x.clamp(0.02, 0.98), pt.y.clamp(0.02, 0.98));
    }

    let col_w = (main.w * 0.80).clamp(320.0, 640.0).min(main.w - 32.0);
    let bottom_extra = match tok.brand {
        SkinBrand::Claude => 30.0,
        _ => 22.0,
    };
    let comp_h = match tok.brand {
        SkinBrand::Claude => 84.0,
        _ => 48.0,
    };
    let comp_x = (main.w - col_w) * 0.5;
    let comp_y = main.h - comp_h - bottom_extra - 8.0;
    let pt = main.at(
        comp_x + (col_w * 0.34).clamp(28.0, 128.0),
        comp_y + comp_h * 0.50,
        1.0,
        1.0,
    );
    (pt.x.clamp(0.02, 0.98), pt.y.clamp(0.02, 0.98))
}

fn emit_outer_shell(
    state: &DesktopState,
    tok: &AiTokens,
    r: NormRect,
    layers: &mut Vec<Layer>,
) -> NormRect {
    let explicit_browser = state.config.ai_chrome == AiChromeMode::BrowserTab;
    // Main rounded window body with soft native shadow & clean 1px rim
    layers.push(Layer::RoundedRect {
        rect: r,
        radius_px: 12.0,
        color: tok.bg,
        gradient_end_color: None,
        border_color: Some(if tok.dark {
            Rgba::rgb(46, 46, 46)
        } else {
            Rgba::rgb(212, 214, 218)
        }),
        border_width: 1.0,
        shadow_color: Some(Rgba::new(0, 0, 0, 165)),
        shadow_blur_px: 28.0,
        shadow_offset_y: 12.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });

    if !explicit_browser {
        return r;
    }

    // Optional minimalist browser address bar ONLY when `ai_chrome: browser_tab` is explicitly requested
    let p = Pane::new(r);
    let bar_h = 30.0;
    let bar_bg = if tok.dark {
        Rgba::rgb(26, 26, 28)
    } else {
        Rgba::rgb(240, 241, 244)
    };
    layers.push(Layer::RoundedRect {
        rect: p.at(0.5, 0.5, p.w - 1.0, bar_h),
        radius_px: 11.0,
        color: bar_bg,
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
    if state.config.os == DesktopOs::MacOsAqua {
        emit_traffic_lights(&p, 14.0, 15.0, layers);
    } else {
        let fg = if tok.dark { "#A8A8A8" } else { "#555555" };
        layers.push(ornament(
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 72 20">
  <line x1="6" y1="10" x2="15" y2="10" stroke="{fg}" stroke-width="1.3"/>
  <rect x="30" y="6" width="8" height="8" rx="1" fill="none" stroke="{fg}" stroke-width="1.2"/>
  <path d="M54 6L62 14M62 6L54 14" stroke="{fg}" stroke-width="1.35" stroke-linecap="round"/>
</svg>"##
            ),
            p.at(p.w - 80.0, 5.0, 72.0, 20.0),
        ));
    }
    let url_w = (p.w * 0.44).clamp(160.0, 320.0);
    layers.push(Layer::RoundedRect {
        rect: p.at((p.w - url_w) * 0.5, 5.0, url_w, 20.0),
        radius_px: 10.0,
        color: if tok.dark {
            Rgba::rgb(18, 18, 20)
        } else {
            Rgba::rgb(255, 255, 255)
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
        tok.url,
        p.at((p.w - url_w) * 0.5 + 8.0, 7.0, url_w - 16.0, 16.0),
        10.6,
        tok.muted,
        TextAlign::Center,
        false,
        None,
        None,
    ));
    p.at(0.5, bar_h, p.w - 1.0, (p.h - bar_h - 0.5).max(40.0))
}

fn emit_traffic_lights(pane: &Pane, start_x: f32, cy: f32, layers: &mut Vec<Layer>) {
    layers.push(ornament(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 54 14">
  <circle cx="7" cy="7" r="5.5" fill="#FF5F56"/>
  <circle cx="25" cy="7" r="5.5" fill="#FFBD2E"/>
  <circle cx="43" cy="7" r="5.5" fill="#27C93F"/>
</svg>"##,
        pane.at(start_x, cy - 7.0, 54.0, 14.0),
    ));
}

fn emit_brand_sidebar(state: &DesktopState, tok: &AiTokens, rail: &Pane, layers: &mut Vec<Layer>) {
    // Rounded-left sidebar fill matching outer window corners
    layers.push(Layer::RoundedRect {
        rect: rail.rect,
        radius_px: 11.0,
        color: tok.sidebar_bg,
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
    // Square off the inner right edge of the sidebar
    layers.push(Layer::SolidRect {
        rect: rail.at(rail.w - 12.0, 0.0, 12.0, rail.h),
        color: tok.sidebar_bg,
        border_color: None,
        border_width: 0.0,
    });
    if let Some(div) = tok.sidebar_divider {
        layers.push(Layer::SolidRect {
            rect: rail.at(rail.w - 1.0, 0.0, 1.0, rail.h),
            color: div,
            border_color: None,
            border_width: 0.0,
        });
    }

    let stroke = if tok.dark { "#C8C8C8" } else { "#525252" };
    let search_svg = SVG_GEMINI_SEARCH.replace("#ededed", stroke);
    let toggle_svg = SVG_GEMINI_SIDEBAR_TOGGLE.replace("#ededed", stroke);
    let new_svg = SVG_GEMINI_NEW_CHAT.replace("#ededed", stroke);
    let lib_svg = SVG_GEMINI_LIBRARY.replace("#ededed", stroke);
    let sched_svg = SVG_GEMINI_SCHEDULE.replace("#ededed", stroke);
    let cust_svg = SVG_GEMINI_CUSTOMIZE.replace("#ededed", stroke);
    let more_svg = SVG_GEMINI_MORE.replace("#f2f2f2", stroke);
    let gear_svg = SVG_GEMINI_GEAR.replace("#dedede", stroke);
    let agent_svg = SVG_GEMINI_AGENT.replace("#f2f2f2", stroke);
    let plus_svg = SVG_GEMINI_PLUS.replace("#f1f1f1", stroke);
    let filter_svg = SVG_GEMINI_FILTER.replace("#ddd", stroke);

    match tok.brand {
        SkinBrand::Gemini => {
            // Exact 2026 Gemini sidebar from user's screenshot!
            layers.push(simple_text(
                "Gemini",
                rail.at(16.0, 14.0, 88.0, 22.0),
                14.5,
                tok.ink,
                TextAlign::Left,
                false,
                None,
                None,
            ));
            layers.push(rail.icon(&search_svg, rail.w - 44.0, 24.0, 15.0));
            layers.push(rail.icon(&toggle_svg, rail.w - 20.0, 24.0, 16.0));

            let items: [(&str, &str); 6] = [
                (&agent_svg, "Agent"),
                (&new_svg, "发起新对话"),
                (&lib_svg, "库"),
                (&sched_svg, "已安排"),
                (&cust_svg, "自定义"),
                (&more_svg, "更多"),
            ];
            let mut cy = 54.0;
            for (svg, label) in items {
                layers.push(rail.icon(svg, 22.0, cy, 15.0));
                layers.push(simple_text(
                    label,
                    rail.at(38.0, cy - 8.0, rail.w - 48.0, 18.0),
                    11.8,
                    tok.ink,
                    TextAlign::Left,
                    false,
                    None,
                    None,
                ));
                cy += 27.0;
            }

            // 笔记本 section
            cy += 8.0;
            layers.push(simple_text(
                "笔记本",
                rail.at(15.0, cy, 80.0, 16.0),
                10.4,
                tok.subtle,
                TextAlign::Left,
                false,
                None,
                None,
            ));
            cy += 24.0;
            layers.push(rail.icon(&plus_svg, 22.0, cy, 13.0));
            layers.push(simple_text(
                "新建笔记本",
                rail.at(38.0, cy - 8.0, rail.w - 48.0, 18.0),
                11.6,
                tok.ink,
                TextAlign::Left,
                false,
                None,
                None,
            ));

            // 全部 section + funnel icon + chat history
            cy += 28.0;
            layers.push(simple_text(
                "全部",
                rail.at(15.0, cy, 60.0, 16.0),
                10.4,
                tok.subtle,
                TextAlign::Left,
                false,
                None,
                None,
            ));
            layers.push(rail.icon(&filter_svg, rail.w - 20.0, cy + 7.0, 13.0));
            cy += 22.0;

            let chats = [
                "当前案卷时间线排查",
                "北站监控画面复核",
                "录音频谱与鸣笛核验",
                "走廊异象排查",
                "文档摘要与提纲",
            ];
            for (i, title) in chats.iter().enumerate() {
                if cy + 24.0 > rail.h - 52.0 {
                    break;
                }
                if i == 0 {
                    layers.push(Layer::RoundedRect {
                        rect: rail.at(8.0, cy - 3.0, rail.w - 16.0, 24.0),
                        radius_px: 12.0,
                        color: tok.active_pill,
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
                    title,
                    rail.at(15.0, cy + 1.0, rail.w - 26.0, 17.0),
                    11.2,
                    if i == 0 { tok.ink } else { tok.muted },
                    TextAlign::Left,
                    false,
                    None,
                    None,
                ));
                cy += 25.0;
            }

            // Bottom-left user avatar + name + Pro + right gear icon
            let by = rail.h - 40.0;
            let initial = state
                .config
                .user_name
                .chars()
                .next()
                .unwrap_or('U')
                .to_string();
            layers.push(Layer::RoundedRect {
                rect: rail.at(14.0, by + 4.0, 24.0, 24.0),
                radius_px: 12.0,
                color: tok.avatar_bg,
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
                &initial,
                rail.at(14.0, by + 8.0, 24.0, 17.0),
                11.0,
                Rgba::rgb(255, 255, 255),
                TextAlign::Center,
                true,
                None,
                None,
            ));
            layers.push(simple_text(
                &state.config.user_name,
                rail.at(44.0, by + 2.0, rail.w - 78.0, 16.0),
                11.5,
                tok.ink,
                TextAlign::Left,
                false,
                None,
                None,
            ));
            layers.push(simple_text(
                "Pro",
                rail.at(44.0, by + 17.0, 40.0, 14.0),
                9.8,
                tok.subtle,
                TextAlign::Left,
                false,
                None,
                None,
            ));
            layers.push(rail.icon(&gear_svg, rail.w - 20.0, by + 16.0, 16.0));
        }

        SkinBrand::Claude => {
            // Exact 2026 Claude Desktop Dark sidebar from user's screenshot!
            if state.config.ai_chrome != AiChromeMode::BrowserTab {
                emit_traffic_lights(rail, 12.0, 20.0, layers);
                layers.push(rail.icon(&toggle_svg, 78.0, 20.0, 15.0));
                // Right mode switcher pill `[Chat | </>]`
                layers.push(Layer::RoundedRect {
                    rect: rail.at(rail.w - 58.0, 9.0, 48.0, 22.0),
                    radius_px: 6.0,
                    color: Rgba::rgb(42, 42, 40),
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
                    rect: rail.at(rail.w - 34.0, 10.5, 22.5, 19.0),
                    radius_px: 5.0,
                    color: Rgba::rgb(68, 68, 65),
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
                    "</>",
                    rail.at(rail.w - 34.0, 13.0, 22.5, 15.0),
                    9.6,
                    tok.ink,
                    TextAlign::Center,
                    true,
                    None,
                    None,
                ));
            }

            // `+ New` highlighted bar
            layers.push(Layer::RoundedRect {
                rect: rail.at(8.0, 42.0, rail.w - 16.0, 28.0),
                radius_px: 7.0,
                color: tok.active_pill,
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
            layers.push(rail.icon(&plus_svg, 22.0, 56.0, 14.0));
            layers.push(simple_text(
                "New",
                rail.at(36.0, 49.0, rail.w - 46.0, 17.0),
                12.0,
                tok.ink,
                TextAlign::Left,
                false,
                None,
                None,
            ));

            let navs: [(&str, &str); 4] = [
                (&search_svg, "Search"),
                (&lib_svg, "Artifacts"),
                (&cust_svg, "Plugins"),
                (&more_svg, "More"),
            ];
            let mut cy = 84.0;
            for (svg, label) in navs {
                layers.push(rail.icon(svg, 22.0, cy, 14.0));
                layers.push(simple_text(
                    label,
                    rail.at(36.0, cy - 7.5, rail.w - 46.0, 17.0),
                    11.8,
                    tok.ink,
                    TextAlign::Left,
                    false,
                    None,
                    None,
                ));
                cy += 27.0;
            }

            // Grouped project sessions like user's Claude screenshot (`video-struc ⌄`, ...)
            cy += 14.0;
            let groups: [(&str, &[&str]); 2] = [
                ("case-2009 ⌄", &["北站雨夜复原", "末班车广播核验"]),
                ("archive ⌄", &["前端界面规划", "日志交叉比对"]),
            ];
            for (grp, items) in groups {
                if cy + 20.0 > rail.h - 48.0 {
                    break;
                }
                layers.push(simple_text(
                    grp,
                    rail.at(14.0, cy, rail.w - 24.0, 16.0),
                    10.6,
                    tok.subtle,
                    TextAlign::Left,
                    false,
                    None,
                    None,
                ));
                cy += 21.0;
                for it in items {
                    if cy + 22.0 > rail.h - 48.0 {
                        break;
                    }
                    layers.push(simple_text(
                        it,
                        rail.at(14.0, cy, rail.w - 24.0, 17.0),
                        11.6,
                        tok.ink,
                        TextAlign::Left,
                        false,
                        None,
                        None,
                    ));
                    cy += 24.0;
                }
                cy += 10.0;
            }

            // Bottom hairline + user avatar + username + chevron
            layers.push(Layer::SolidRect {
                rect: rail.at(0.0, rail.h - 42.0, rail.w, 1.0),
                color: Rgba::rgb(44, 44, 42),
                border_color: None,
                border_width: 0.0,
            });
            let by = rail.h - 32.0;
            let initial = state
                .config
                .user_name
                .chars()
                .next()
                .unwrap_or('Q')
                .to_string();
            layers.push(Layer::RoundedRect {
                rect: rail.at(14.0, by, 22.0, 22.0),
                radius_px: 11.0,
                color: tok.avatar_bg,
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
                &initial,
                rail.at(14.0, by + 3.5, 22.0, 16.0),
                10.6,
                Rgba::rgb(255, 255, 255),
                TextAlign::Center,
                true,
                None,
                None,
            ));
            layers.push(simple_text(
                &state.config.user_name,
                rail.at(42.0, by + 3.0, rail.w - 66.0, 17.0),
                11.8,
                tok.ink,
                TextAlign::Left,
                false,
                None,
                None,
            ));
            layers.push(simple_text(
                "⌄",
                rail.at(rail.w - 24.0, by + 1.0, 14.0, 16.0),
                11.0,
                tok.subtle,
                TextAlign::Center,
                false,
                None,
                None,
            ));
        }

        SkinBrand::ChatGpt => {
            // Exact 2026 ChatGPT sidebar: OpenAI rosette top-left + toggle top-right + flat nav rows
            let mark = if tok.dark {
                SVG_CHATGPT_MARK_WHITE
            } else {
                SVG_CHATGPT_MARK
            };
            layers.push(rail.icon(mark, 24.0, 22.0, 20.0));
            layers.push(rail.icon(&toggle_svg, rail.w - 20.0, 22.0, 16.0));

            let navs: [(&str, &str); 4] = [
                (&new_svg, "新聊天"),
                (&search_svg, "搜索聊天"),
                (&lib_svg, "库"),
                (&cust_svg, "GPT"),
            ];
            let mut cy = 54.0;
            for (svg, label) in navs {
                layers.push(rail.icon(svg, 22.0, cy, 15.0));
                layers.push(simple_text(
                    label,
                    rail.at(38.0, cy - 8.0, rail.w - 48.0, 18.0),
                    11.8,
                    tok.ink,
                    TextAlign::Left,
                    false,
                    None,
                    None,
                ));
                cy += 28.0;
            }

            cy += 14.0;
            layers.push(simple_text(
                "今天",
                rail.at(14.0, cy, 60.0, 15.0),
                10.4,
                tok.subtle,
                TextAlign::Left,
                false,
                None,
                None,
            ));
            cy += 22.0;
            for (i, title) in ["校验日志脚本", "北站时间线核对", "音频波形分析"]
                .iter()
                .enumerate()
            {
                if cy + 24.0 > rail.h - 48.0 {
                    break;
                }
                if i == 0 {
                    layers.push(Layer::RoundedRect {
                        rect: rail.at(8.0, cy - 3.0, rail.w - 16.0, 24.0),
                        radius_px: 8.0,
                        color: tok.active_pill,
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
                    title,
                    rail.at(14.0, cy + 1.0, rail.w - 24.0, 17.0),
                    11.4,
                    if i == 0 { tok.ink } else { tok.muted },
                    TextAlign::Left,
                    false,
                    None,
                    None,
                ));
                cy += 26.0;
            }

            // Bottom upgrade / account strip
            layers.push(simple_text(
                &format!("✦  {}", state.config.user_name),
                rail.at(14.0, rail.h - 30.0, rail.w - 24.0, 18.0),
                11.4,
                tok.muted,
                TextAlign::Left,
                false,
                None,
                None,
            ));
        }
    }
}

fn emit_brand_topbar(
    state: &DesktopState,
    tok: &AiTokens,
    main: &Pane,
    has_sidebar: bool,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
) -> f32 {
    let h = 42.0f32;
    let stroke = if tok.dark { "#C8C8C8" } else { "#525252" };
    let toggle_svg = SVG_GEMINI_SIDEBAR_TOGGLE.replace("#ededed", stroke);
    let new_svg = SVG_GEMINI_NEW_CHAT.replace("#ededed", stroke);

    match tok.brand {
        SkinBrand::Gemini => {
            if !has_sidebar {
                // Exact narrow-mode Gemini topbar from user's 2nd screenshot: `= Neon 中 ∨` ... `✎ ⋮`
                layers.push(main.icon(SVG_TWO_LINE_MENU, 22.0, 21.0, 17.0));
                let m = fit_screenlife_label(tc, &state.config.ai_model, 160.0, 13.8);
                layers.push(simple_text(
                    &format!("{m} ⌄"),
                    main.at(42.0, 12.0, 180.0, 20.0),
                    13.8,
                    tok.ink,
                    TextAlign::Left,
                    false,
                    None,
                    None,
                ));
                layers.push(main.icon(&new_svg, main.w - 44.0, 21.0, 17.0));
            }
            // Wide mode top-right ONLY has subtle `⋮` (exact match to user's 1st screenshot!)
            layers.push(main.icon(SVG_VERTICAL_DOTS, main.w - 18.0, 21.0, 16.0));
        }
        SkinBrand::Claude => {
            // Exact Claude Desktop topbar: `New session` left (plus traffic lights if sidebar collapsed) + right panel toggle `◨`
            let mut tx = 18.0;
            if !has_sidebar && state.config.ai_chrome != AiChromeMode::BrowserTab {
                emit_traffic_lights(main, 14.0, 20.0, layers);
                layers.push(main.icon(&toggle_svg, 80.0, 20.0, 15.0));
                tx = 104.0;
            }
            let session_title = if state.ai.entries.is_empty() {
                "New session"
            } else {
                state.meta_session_title()
            };
            layers.push(simple_text(
                session_title,
                main.at(tx, 12.5, (main.w - tx - 50.0).max(80.0), 18.0),
                12.2,
                tok.muted,
                TextAlign::Left,
                false,
                None,
                None,
            ));
            layers.push(main.icon(&toggle_svg, main.w - 22.0, 20.0, 15.0));
        }
        SkinBrand::ChatGpt => {
            // Exact ChatGPT topbar: subtle `ChatGPT ▾` left, `↑ 共享` + avatar right
            let label = fit_screenlife_label(
                tc,
                &format!("ChatGPT {}", state.config.ai_model),
                200.0,
                14.0,
            );
            layers.push(simple_text(
                &format!("{label} ⌄"),
                main.at(18.0, 12.0, 220.0, 20.0),
                14.0,
                tok.ink,
                TextAlign::Left,
                true,
                None,
                None,
            ));
            // Share pill
            layers.push(Layer::RoundedRect {
                rect: main.at(main.w - 102.0, 9.0, 56.0, 24.0),
                radius_px: 12.0,
                color: tok.bg,
                gradient_end_color: None,
                border_color: Some(if tok.dark {
                    Rgba::rgb(62, 62, 62)
                } else {
                    Rgba::rgb(218, 218, 218)
                }),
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
                "共享",
                main.at(main.w - 100.0, 13.5, 52.0, 16.0),
                11.0,
                tok.ink,
                TextAlign::Center,
                false,
                None,
                None,
            ));
            let initial = state
                .config
                .user_name
                .chars()
                .next()
                .unwrap_or('U')
                .to_string();
            layers.push(Layer::RoundedRect {
                rect: main.at(main.w - 36.0, 9.0, 24.0, 24.0),
                radius_px: 12.0,
                color: tok.avatar_bg,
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
                &initial,
                main.at(main.w - 36.0, 13.0, 24.0, 17.0),
                11.0,
                Rgba::rgb(255, 255, 255),
                TextAlign::Center,
                true,
                None,
                None,
            ));
        }
    }
    h
}

fn emit_brand_welcome(
    state: &DesktopState,
    tok: &AiTokens,
    main: &Pane,
    topbar_h: f32,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
) {
    let cx = main.w * 0.5;
    let cy = topbar_h + (main.h - topbar_h) * 0.46;
    let col_w = (main.w * 0.76).clamp(320.0, 600.0).min(main.w - 36.0);
    let comp_x = cx - col_w * 0.5;

    match tok.brand {
        SkinBrand::Claude => {
            // Exact 2026 Claude Desktop welcome: centered Serif greeting + terracotta pixel mascot on composer edge!
            let greeting = if state.ai.greeting.trim().is_empty() {
                "What's up next?"
            } else {
                state.ai.greeting.as_str()
            };
            layers.push(simple_text(
                greeting,
                main.at(24.0, cy - 68.0, main.w - 48.0, 42.0),
                27.0,
                tok.ink,
                TextAlign::Center,
                false,
                None,
                Some(SERIF),
            ));
            let comp_rect = main.at(comp_x, cy - 8.0, col_w, 86.0);
            // Iconic terracotta pixel mascot perched right on the top-right edge of the composer!
            layers.push(ornament(
                SVG_CLAUDE_PIXEL_MASCOT,
                main.at(comp_x + col_w - 56.0, cy - 29.0, 34.0, 22.0),
            ));
            emit_brand_composer(
                state,
                tok,
                main,
                comp_rect,
                true,
                tc,
                GeminiInput::default(),
                layers,
            );
        }
        SkinBrand::Gemini => {
            // Exact 2026 Gemini welcome: left-aligned `✦ 你好，陈默` right above the sleek `#242424` pill composer!
            layers.push(main.icon(SVG_GEMINI_SPARKLE, comp_x + 14.0, cy - 36.0, 24.0));
            layers.push(simple_text(
                &state.ai.greeting,
                main.at(comp_x + 34.0, cy - 51.0, col_w - 34.0, 34.0),
                23.5,
                tok.ink,
                TextAlign::Left,
                false,
                None,
                Some(SANS),
            ));
            let comp_rect = main.at(comp_x, cy - 4.0, col_w, 52.0);
            emit_brand_composer(
                state,
                tok,
                main,
                comp_rect,
                true,
                tc,
                GeminiInput::default(),
                layers,
            );
        }
        SkinBrand::ChatGpt => {
            // Exact 2026 ChatGPT welcome: NO giant logo! Clean centered `你想做点什么？` + full-pill composer + 1 pill
            layers.push(simple_text(
                "你想做点什么？",
                main.at(24.0, cy - 58.0, main.w - 48.0, 36.0),
                24.0,
                tok.ink,
                TextAlign::Center,
                false,
                None,
                Some(SANS),
            ));
            let comp_rect = main.at(comp_x, cy - 4.0, col_w, 50.0);
            emit_brand_composer(
                state,
                tok,
                main,
                comp_rect,
                true,
                tc,
                GeminiInput::default(),
                layers,
            );
            // Single clean suggestion pill under composer (like live chatgpt.com)
            let pill_w = 132.0;
            layers.push(Layer::RoundedRect {
                rect: main.at(cx - pill_w * 0.5, cy + 60.0, pill_w, 30.0),
                radius_px: 15.0,
                color: tok.surface,
                gradient_end_color: None,
                border_color: tok.composer_border,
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
                "你都有哪些功能？",
                main.at(cx - pill_w * 0.5 + 8.0, cy + 66.5, pill_w - 16.0, 18.0),
                11.4,
                tok.ink,
                TextAlign::Center,
                false,
                None,
                None,
            ));
        }
    }
}

fn measure_entry(entry: &AiEntry, content_w: f32, tok: &AiTokens, tc: &mut TextCompiler) -> f32 {
    match entry {
        AiEntry::UserMessage {
            text,
            timestamp,
            attachments,
        } => {
            let max_bw = (content_w * 0.78).max(0.08);
            let (_, th) =
                measure_norm_bounds(tc, text, (max_bw - 0.028).max(0.04), 13.6, 1.44, false);
            let ts_h = if timestamp.is_some() { 0.024 } else { 0.0 };
            let att_h = if attachments.is_empty() { 0.0 } else { 0.050 };
            ts_h + att_h + (th + 0.022).max(0.042)
        }
        AiEntry::AssistantThink {
            thoughts,
            tools,
            active,
            ..
        } => {
            let mut h = 0.028;
            if *active {
                if !thoughts.is_empty() {
                    for line in thoughts {
                        h += measure_norm_h(
                            tc,
                            line,
                            (content_w - 0.024).max(0.06),
                            11.6,
                            1.38,
                            false,
                        ) + 0.006;
                    }
                    h += 0.006;
                }
                for t in tools {
                    h += if t.detail.is_some() { 0.054 } else { 0.040 };
                }
            }
            h + 0.004
        }
        AiEntry::AssistantReply {
            segments,
            card,
            proactive_badge,
            ..
        } => {
            let mut total = if proactive_badge.is_some() {
                0.024
            } else {
                0.0
            };
            if let Some(c) = card {
                total += measure_evidence_card_height(c, content_w, tc) + 0.014;
            }
            for (i, seg) in segments.iter().enumerate() {
                total += measure_markdown_height(seg, content_w, &tok.md_style, tc);
                if i + 1 < segments.len() {
                    total += 0.012;
                }
            }
            total + 0.028
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_entry(
    entry: &AiEntry,
    x: f32,
    y: f32,
    w: f32,
    tok: &AiTokens,
    tc: &mut TextCompiler,
    clip: Option<NormRect>,
    layers: &mut Vec<Layer>,
) {
    match entry {
        AiEntry::UserMessage {
            text,
            timestamp,
            attachments,
        } => {
            let mut cy = y;
            if let Some(ts) = timestamp {
                layers.push(scrolled_text(
                    ts,
                    NormRect::new(x, cy, w, 0.020),
                    10.2,
                    tok.subtle,
                    TextAlign::Center,
                    false,
                    clip,
                    0.0,
                    0.0,
                ));
                cy += 0.024;
            }
            if !attachments.is_empty() {
                let chip_h = 0.042;
                let mut right = x + w;
                for att in attachments.iter().rev().take(3) {
                    let chip_w = 0.14f32.min(w * 0.45);
                    let cx = (right - chip_w).max(x);
                    layers.push(Layer::RoundedRect {
                        rect: NormRect::new(cx, cy, chip_w, chip_h),
                        radius_px: 10.0,
                        color: tok.surface,
                        gradient_end_color: None,
                        border_color: tok.composer_border,
                        border_width: 0.8,
                        shadow_color: None,
                        shadow_blur_px: 0.0,
                        shadow_offset_y: 0.0,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                    if let Some(img) = &att.image {
                        layers.push(Layer::Image {
                            path: img.clone(),
                            rect: NormRect::new(cx + 0.004, cy + 0.004, 0.026, chip_h - 0.008),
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
                    let tx = if att.image.is_some() {
                        cx + 0.034
                    } else {
                        cx + 0.010
                    };
                    layers.push(scrolled_text(
                        &att.label,
                        NormRect::new(tx, cy + 0.010, (cx + chip_w - tx - 0.006).max(0.02), 0.022),
                        10.6,
                        tok.ink,
                        TextAlign::Left,
                        false,
                        clip,
                        0.0,
                        0.0,
                    ));
                    right = cx - 0.008;
                }
                cy += 0.050;
            }

            let max_bw = (w * 0.78).max(0.08);
            let (tw, _) =
                measure_norm_bounds(tc, text, (max_bw - 0.028).max(0.04), 13.6, 1.44, false);
            let bw = (tw + 0.032).clamp(0.056, max_bw);
            let th = measure_norm_h(tc, text, (bw - 0.028).max(0.04), 13.6, 1.44, false);
            let bh = (th + 0.022).max(0.042);

            let bx = if tok.brand == SkinBrand::Claude {
                x
            } else {
                x + w - bw
            };
            let b_svg = bubble_svg(
                bw * REF_W,
                bh * REF_H,
                &hex(tok.user_bubble_bg),
                None,
                tok.asymmetric_user_bubble,
            );
            layers.push(Layer::SvgInline {
                svg: b_svg,
                rect: NormRect::new(bx, cy, bw, bh),
                opacity: 1.0,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: 0.0,
                visible_end: 1.0,
            });
            layers.push(scrolled_text(
                text,
                NormRect::new(bx + 0.014, cy + 0.010, (bw - 0.028).max(0.02), bh - 0.014),
                13.6,
                if tok.brand == SkinBrand::ChatGpt && tok.dark {
                    Rgba::rgb(245, 248, 255)
                } else {
                    tok.ink
                },
                TextAlign::Left,
                false,
                clip,
                0.0,
                0.0,
            ));
        }

        AiEntry::AssistantThink {
            seconds,
            thoughts,
            summary,
            tools,
            active,
        } => {
            let hdr = if *active {
                match tok.brand {
                    SkinBrand::Gemini => format!("显示思路 · {seconds:.1}s ⌄"),
                    SkinBrand::Claude => format!("Thinking · {seconds:.1}s ⌄"),
                    SkinBrand::ChatGpt => format!("正在思考 · {seconds:.1} 秒 ⌄"),
                }
            } else if let Some(s) = summary {
                format!("{s} ▸")
            } else {
                format!("已思考 {seconds:.1} 秒 ▸")
            };
            layers.push(scrolled_text(
                &hdr,
                NormRect::new(x, y + 0.002, w, 0.022),
                11.8,
                if *active { tok.ink } else { tok.subtle },
                TextAlign::Left,
                false,
                clip,
                0.0,
                0.0,
            ));

            if *active {
                let mut ty = y + 0.028;
                if !thoughts.is_empty() {
                    let start_y = ty;
                    let tw = (w - 0.022).max(0.06);
                    for line in thoughts {
                        let lh = measure_norm_h(tc, line, tw, 11.6, 1.38, false);
                        layers.push(scrolled_text(
                            line,
                            NormRect::new(x + 0.014, ty, tw, lh + 0.005),
                            11.6,
                            tok.muted,
                            TextAlign::Left,
                            false,
                            clip,
                            0.0,
                            0.0,
                        ));
                        ty += lh + 0.006;
                    }
                    layers.push(Layer::RoundedRect {
                        rect: NormRect::new(
                            x + 0.003,
                            start_y + 0.002,
                            0.0018,
                            (ty - start_y).max(0.012),
                        ),
                        radius_px: 1.0,
                        color: tok.subtle,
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
                    ty += 0.006;
                }

                let n_tools = tools.len().max(1) as f32;
                for (ti, tool) in tools.iter().enumerate() {
                    let th = if tool.detail.is_some() { 0.048 } else { 0.036 };
                    let slot = 0.72 / n_tools;
                    let vis_s = (0.06 + ti as f32 * slot).min(0.66);
                    let done_at = (vis_s + slot * 0.70).min(0.92);
                    let is_alert = tool.status == ToolStatus::Alert;
                    layers.push(Layer::RoundedRect {
                        rect: NormRect::new(x, ty, w, th),
                        radius_px: 10.0,
                        color: if is_alert {
                            Rgba::rgb(58, 22, 24)
                        } else {
                            tok.surface
                        },
                        gradient_end_color: None,
                        border_color: if is_alert {
                            Some(Rgba::rgb(192, 68, 68))
                        } else {
                            tok.composer_border
                        },
                        border_width: 0.8,
                        shadow_color: None,
                        shadow_blur_px: 0.0,
                        shadow_offset_y: 0.0,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: vis_s,
                        visible_end: 1.0,
                    });
                    layers.push(Layer::TextBox {
                        reading_role: None,
                        text: tool.label.clone(),
                        rect: NormRect::new(x + 0.012, ty + 0.007, w - 0.044, 0.022),
                        font_size: 11.8,
                        line_height: 1.3,
                        color: if is_alert {
                            Rgba::rgb(255, 178, 178)
                        } else {
                            tok.ink
                        },
                        font_family: Some(SANS.into()),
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
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        highlight_bg: None,
                    });
                    if let Some(det) = &tool.detail {
                        layers.push(Layer::TextBox {
                            reading_role: None,
                            text: det.clone(),
                            rect: NormRect::new(x + 0.012, ty + 0.026, w - 0.044, 0.018),
                            font_size: 10.6,
                            line_height: 1.28,
                            color: tok.muted,
                            font_family: Some(SANS.into()),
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
                    let icon_rect =
                        NormRect::new(x + w - 0.024, ty + (th - 0.020) * 0.5, 0.013, 0.020);
                    if done_at > vis_s {
                        layers.push(Layer::SvgInline {
                            svg: SVG_TOOL_RUNNING.to_string(),
                            rect: icon_rect,
                            opacity: 1.0,
                            clip_rect: clip,
                            scroll_y_start: 0.0,
                            scroll_y_end: 0.0,
                            visible_start: vis_s,
                            visible_end: done_at,
                        });
                    }
                    layers.push(Layer::SvgInline {
                        svg: if is_alert {
                            SVG_ALERT_RED.to_string()
                        } else {
                            SVG_CHECK_GREEN.to_string()
                        },
                        rect: icon_rect,
                        opacity: 1.0,
                        clip_rect: clip,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: done_at,
                        visible_end: 1.0,
                    });
                    ty += th + 0.006;
                }
            }
        }

        AiEntry::AssistantReply {
            segments,
            card,
            proactive_badge,
            animate_stream,
        } => {
            // Pure logo-less, bubble-less 2026 prose column (exact match to Gemini / ChatGPT / Claude!)
            let mut cy = y;
            if let Some(badge) = proactive_badge {
                layers.push(scrolled_text(
                    badge,
                    NormRect::new(x, cy, w, 0.020),
                    10.6,
                    tok.accent,
                    TextAlign::Left,
                    true,
                    clip,
                    0.0,
                    0.0,
                ));
                cy += 0.024;
            }
            if let Some(ev_card) = card {
                let ch = emit_evidence_card(ev_card, x, cy, w, tok.dark, tc, clip, layers);
                cy += ch + 0.014;
            }
            let seg_count = segments.len().max(1) as f32;
            for (si, seg) in segments.iter().enumerate() {
                let s0 = 0.04 + (si as f32 / seg_count) * 0.78;
                let s1 = (s0 + 0.76 / seg_count).min(0.92);
                let used = emit_markdown_blocks(
                    seg,
                    x,
                    cy,
                    w,
                    &tok.md_style,
                    *animate_stream,
                    s0,
                    s1,
                    clip,
                    tc,
                    layers,
                );
                cy += used;
                if si + 1 < segments.len() {
                    cy += 0.012;
                }
            }
            let bar_svg = if tok.brand == SkinBrand::Gemini {
                gemini_action_bar_svg(tok.action_stroke)
            } else {
                standard_action_bar_svg(tok.action_stroke)
            };
            let bar_w = if tok.brand == SkinBrand::Gemini {
                0.112
            } else {
                0.092
            };
            layers.push(Layer::SvgInline {
                svg: bar_svg,
                rect: NormRect::new(x, cy + 0.006, bar_w, 0.022),
                opacity: 0.85,
                clip_rect: clip,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                visible_start: if *animate_stream { 0.80 } else { 0.0 },
                visible_end: 1.0,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_brand_composer(
    state: &DesktopState,
    tok: &AiTokens,
    main: &Pane,
    comp_rect: NormRect,
    show_sidebar: bool,
    tc: &mut TextCompiler,
    editor: GeminiInput<'_>,
    layers: &mut Vec<Layer>,
) {
    let bar = Pane::new(comp_rect);
    let typing = editor.active();

    layers.push(Layer::RoundedRect {
        rect: comp_rect,
        radius_px: tok.composer_radius,
        color: tok.composer_bg,
        gradient_end_color: None,
        border_color: tok.composer_border,
        border_width: if tok.composer_border.is_some() {
            1.0
        } else {
            0.0
        },
        shadow_color: if tok.dark {
            None
        } else {
            Some(Rgba::new(0, 0, 0, 22))
        },
        shadow_blur_px: if tok.dark { 0.0 } else { 14.0 },
        shadow_offset_y: if tok.dark { 0.0 } else { 4.0 },
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        visible_start: 0.0,
        visible_end: 1.0,
    });

    let stroke = if tok.dark { "#D4D4D4" } else { "#444444" };
    let plus_svg = SVG_GEMINI_PLUS.replace("#f1f1f1", stroke);
    let mic_svg = SVG_GEMINI_MIC.replace("#ededed", stroke);

    let single_row = bar.h <= 56.0 && !typing && tok.brand != SkinBrand::Claude;
    let controls_cy = if single_row {
        bar.h * 0.5
    } else {
        bar.h - 21.0
    };

    // Left `+` attach icon
    layers.push(bar.icon(&plus_svg, 22.0, controls_cy, 15.0));

    // Gemini wide-mode bottom-right model selector (`Neon 中 ∨`) INSIDE the pill!
    if tok.brand == SkinBrand::Gemini && show_sidebar {
        let model_label = fit_screenlife_label(tc, &state.config.ai_model, 130.0, 11.8);
        layers.push(simple_text(
            &format!("{model_label} ⌄"),
            bar.at(bar.w - 178.0, controls_cy - 8.5, 132.0, 18.0),
            11.8,
            tok.ink,
            TextAlign::Right,
            false,
            None,
            None,
        ));
    }

    // Idle placeholder text
    if !typing {
        let placeholder = match tok.brand {
            SkinBrand::Gemini => "问问 Gemini",
            SkinBrand::ChatGpt => "询问 ChatGPT",
            SkinBrand::Claude => "Describe a task or ask a question",
        };
        let (px, py) = if single_row {
            (42.0, controls_cy - 9.0)
        } else {
            (18.0, 13.0)
        };
        layers.push(simple_text(
            placeholder,
            bar.at(px, py, (bar.w - 140.0).max(80.0), 22.0),
            13.2,
            tok.muted,
            TextAlign::Left,
            false,
            None,
            None,
        ));
    }

    // Right action icon (Mic / Subtle Up Arrow when idle -> Solid Send Circle when typing)
    let send_bg_hex = hex(tok.send_bg);
    let send_fg_hex = hex(tok.send_fg);
    let send_circle_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 30 30">
  <circle cx="15" cy="15" r="14" fill="{send_bg_hex}"/>
  <path d="M15,20.5 V9.5 M10.5,14 L15,9.2 L19.5,14" fill="none" stroke="{send_fg_hex}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##
    );
    let claude_idle_arrow = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <path d="M12,18 V6 M7.5,10.5 L12,6 L16.5,10.5" fill="none" stroke="#7A7974" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

    editor.snapshots(layers, |ime: Option<&ImeOverlayState>, layers| {
        let can_send = ime.is_some_and(|i| !i.typed_text.is_empty() || ime_candidates(i));
        match tok.brand {
            SkinBrand::Claude => {
                if can_send {
                    layers.push(Layer::SvgInline {
                        svg: send_circle_svg.clone(),
                        rect: bar.at(bar.w - 34.0, controls_cy - 13.0, 26.0, 26.0),
                        opacity: 1.0,
                        clip_rect: None,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                } else {
                    layers.push(bar.icon(claude_idle_arrow, bar.w - 21.0, controls_cy, 18.0));
                }
            }
            SkinBrand::Gemini => {
                if can_send {
                    layers.push(Layer::SvgInline {
                        svg: send_circle_svg.clone(),
                        rect: bar.at(bar.w - 36.0, controls_cy - 13.5, 27.0, 27.0),
                        opacity: 1.0,
                        clip_rect: None,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                } else {
                    layers.push(bar.icon(&mic_svg, bar.w - 22.0, controls_cy, 17.0));
                }
            }
            SkinBrand::ChatGpt => {
                // Live chatgpt.com shows mic + blue circular send arrow side-by-side!
                layers.push(bar.icon(&mic_svg, bar.w - 54.0, controls_cy, 16.0));
                layers.push(Layer::SvgInline {
                    svg: send_circle_svg.clone(),
                    rect: bar.at(bar.w - 36.0, controls_cy - 13.5, 27.0, 27.0),
                    opacity: if can_send { 1.0 } else { 0.65 },
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: 0.0,
                    visible_end: 1.0,
                });
            }
        }

        if let Some(ime) = ime {
            let display = draft_display(ime, editor.continuous);
            let view = bar.at(
                18.0,
                11.0,
                (bar.w - 36.0).max(20.0),
                (bar.h - 42.0).max(22.0),
            );
            let (_, text_h) = measure_norm_bounds(tc, &display, view.w, 13.6, 1.42, false);
            let offset = if editor.continuous {
                (text_h + 0.002 - view.h).max(0.0)
            } else {
                0.0
            };
            let mut txt = simple_text(
                &display,
                NormRect::new(
                    view.x,
                    view.y - offset,
                    view.w,
                    (text_h + 0.005).max(view.h),
                ),
                13.6,
                tok.ink,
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
            } = &mut txt
            {
                *line_height = 1.42;
                *clip_rect = Some(view);
                *typewriter = ime
                    .animate_typewriter
                    .then_some(vstruc_core::TypewriterSpec {
                        start: 0.06,
                        end: 0.82,
                        show_cursor: true,
                    });
            }
            layers.push(txt);

            if ime_candidates(ime) {
                let anchor = bar.at(8.0, -58.0, (bar.w - 16.0).min(380.0), 52.0);
                let py = ime.pinyin.as_deref().unwrap_or_default();
                if state.config.os == DesktopOs::MacOsAqua {
                    emit_macos_ime_popup(
                        anchor,
                        py,
                        &ime.choices,
                        ime.ime_vis_start,
                        ime.ime_vis_end,
                        tc,
                        layers,
                    );
                } else {
                    emit_ime_popup(
                        anchor,
                        py,
                        &ime.choices,
                        ime.ime_vis_start,
                        ime.ime_vis_end,
                        tc,
                        layers,
                    );
                }
            }
        }
    });

    // External Footer below composer!
    let foot_y = (comp_rect.y + comp_rect.h - main.rect.y) * REF_H + 8.0;
    let comp_left = (comp_rect.x - main.rect.x) * REF_W;
    if tok.brand == SkinBrand::Claude {
        // Exact Claude Desktop external row: `📁 Local ⌄` left, `Opus 5.6  High ⌄` right!
        layers.push(simple_text(
            "Local ⌄",
            main.at(comp_left + 8.0, foot_y, 120.0, 18.0),
            11.4,
            tok.muted,
            TextAlign::Left,
            false,
            None,
            None,
        ));
        let model_txt = format!("{}  High ⌄", state.config.ai_model);
        layers.push(simple_text(
            &model_txt,
            main.at(comp_left + bar.w - 190.0, foot_y, 184.0, 18.0),
            11.4,
            tok.ink,
            TextAlign::Right,
            false,
            None,
            None,
        ));
    } else if !tok.disclaimer.is_empty() {
        layers.push(simple_text(
            tok.disclaimer,
            main.at(comp_left, foot_y + 1.0, bar.w, 16.0),
            9.8,
            tok.subtle,
            TextAlign::Center,
            false,
            None,
            None,
        ));
    }
}

trait SessionTitleExt {
    fn meta_session_title(&self) -> &str;
}
impl SessionTitleExt for DesktopState {
    fn meta_session_title(&self) -> &str {
        "Active session"
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        compile_screenlife_script_with_context, ScreenlifeCompileContext, ScreenlifeScript,
    };
    use vstruc_core::Layer;

    #[test]
    fn macos_aqua_claude_chatgpt_gemini_and_extra_apps_compile_cleanly() {
        for skin in ["gemini", "chat_gpt", "chat_gpt_dark", "claude"] {
            let yaml = format!(
                r#"
pack: screenlife
meta: {{ title: "V2.5 UI Test", year: "2009", clock_start: "21:15" }}
video: {{ width: 1280, height: 720, fps: 15 }}
desktop:
  os: macos_aqua
  ai_skin: {skin}
  ai_name: "{skin}"
  ai_model: "Opus 5.6"
  user_name: "陈默"
  ai_sidebar_expanded: true
  icons:
    - {{ name: "Macintosh HD", icon: "mac_hd" }}
    - {{ name: "线索图库", icon: "photos" }}
  dock_apps: ["finder", "safari", "{skin}", "mail", "notes", "music_player"]
steps:
  - action: open_window
    window: ai
    rect: {{ x: 0.06, y: 0.05, w: 0.78, h: 0.82 }}
    duration: 1.5
  - action: typing
    target: ai
    text: "帮我整理今晚线索"
  - action: ai_event
    event: text_reply
    text: |
      ### 线索汇总
      - **时间点**：21:15 出现异常信号
      ```python
      print("verified")
      ```
  - action: mail_open
    from: "林工 <lin@station.cn>"
    subject: "昨晚值班记录附件"
    date: "2009-08-14 21:08"
    body: "照片已经打包发送，请查收。"
    attachment: "archive_0814.zip"
    inbox:
      - {{ sender: "林工", subject: "昨晚值班记录附件", time: "21:08", unread: true }}
    duration: 1.4
  - action: notes_open
    title: "备忘录"
    date_label: "2009年8月14日"
    lines: ["1. 核对北站照片", "2. 检查录音时间戳"]
    highlight_line: 1
    duration: 1.4
  - action: music_player_open
    track_title: "Midnight Investigation"
    artist: "vstruc Studio"
    lyric_line: "纯音乐演奏中…"
    duration: 1.4
  - action: chat_app_open
    style: imessage
    contact: "老陈"
    messages:
      - {{ text: "文件发你邮箱了", is_self: false }}
      - {{ text: "收到，正在看", is_self: true }}
    duration: 1.4
"#
            );
            let script: ScreenlifeScript = serde_yaml::from_str(&yaml).unwrap();
            let tl = compile_screenlife_script_with_context(
                &script,
                &ScreenlifeCompileContext::default(),
            )
            .unwrap();
            assert!(tl.clips.len() >= 6);
            assert!(tl.clips.iter().any(|c| {
                c.layers.iter().any(|l| match l {
                    Layer::TextBox { text, .. } => text.contains("线索汇总"),
                    _ => false,
                })
            }));
        }
    }
}
