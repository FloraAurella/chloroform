//! Lightweight Markdown block parser & layout emitter for high-fidelity AI chat replies
//! (Gemini / ChatGPT / Claude). Renders headings, bold lead-ins, hanging bullets, blockquotes,
//! and syntax-header code blocks cleanly without raw `**` tokens leaking onto screen.

use crate::widgets::{measure_norm_h, scrolled_text};
use vstruc_core::{Layer, NormRect, Rgba, TextAlign, TypewriterSpec};
use vstruc_render::text::TextCompiler;

#[derive(Debug, Clone)]
pub struct MarkdownStyle {
    pub ink: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub bullet_color: Rgba,
    pub hollow_bullets: bool,
    pub code_bg: Rgba,
    pub code_header_bg: Rgba,
    pub code_border: Rgba,
    pub code_ink: Rgba,
    pub font_family: String,
    pub heading_font_family: String,
    pub body_size: f32,
    pub line_height: f32,
}

#[derive(Debug, Clone)]
pub enum MdBlock {
    Heading {
        level: u8,
        text: String,
    },
    Bullet {
        marker: String,
        text: String,
        bold_lead: Option<String>,
    },
    Blockquote(String),
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    CodeBlock {
        lang: String,
        code: String,
    },
    Paragraph {
        text: String,
        bold: bool,
    },
}

fn parse_md_table_row(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if !t.contains('|') {
        return None;
    }
    let stripped = t.trim_matches('|');
    let cells: Vec<String> = stripped
        .split('|')
        .map(|c| clean_inline_md(c.trim()))
        .collect();
    if cells.len() >= 2 {
        Some(cells)
    } else {
        None
    }
}

fn is_md_table_sep(line: &str) -> bool {
    let t = line.trim().trim_matches('|');
    let parts: Vec<&str> = t.split('|').map(str::trim).collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c == '-' || c == ':'))
}

pub fn parse_markdown_blocks(input: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block ```lang
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim().to_string();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() {
                if lines[i].trim().starts_with("```") {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(MdBlock::CodeBlock {
                lang: if lang.is_empty() { "code".into() } else { lang },
                code: code_lines.join("\n"),
            });
            continue;
        }

        // Headings #, ##, ###
        if let Some(h3) = trimmed.strip_prefix("### ") {
            blocks.push(MdBlock::Heading {
                level: 3,
                text: clean_inline_md(h3),
            });
            i += 1;
            continue;
        }
        if let Some(h2) = trimmed.strip_prefix("## ") {
            blocks.push(MdBlock::Heading {
                level: 2,
                text: clean_inline_md(h2),
            });
            i += 1;
            continue;
        }
        if let Some(h1) = trimmed.strip_prefix("# ") {
            blocks.push(MdBlock::Heading {
                level: 1,
                text: clean_inline_md(h1),
            });
            i += 1;
            continue;
        }

        // Markdown pipe table (header row + |---|---| separator + body rows)
        if i + 1 < lines.len() && is_md_table_sep(lines[i + 1]) {
            if let Some(headers) = parse_md_table_row(trimmed) {
                i += 2;
                let mut rows = Vec::new();
                while i < lines.len() {
                    let rt = lines[i].trim();
                    if rt.is_empty() {
                        break;
                    }
                    if let Some(cells) = parse_md_table_row(rt) {
                        rows.push(cells);
                        i += 1;
                    } else {
                        break;
                    }
                }
                blocks.push(MdBlock::Table { headers, rows });
                continue;
            }
        }

        // Blockquote > ...
        if let Some(q) = trimmed.strip_prefix("> ") {
            blocks.push(MdBlock::Blockquote(clean_inline_md(q)));
            i += 1;
            continue;
        }

        // Unordered bullets (-, *, •, ◦) or ordered list (1. / 2. / 3.)
        if let Some((marker, body)) = parse_list_line(trimmed) {
            let (lead, rest) = split_bold_lead(body);
            blocks.push(MdBlock::Bullet {
                marker,
                text: clean_inline_md(rest),
                bold_lead: lead.map(clean_inline_md),
            });
            i += 1;
            continue;
        }

        // Standalone bold paragraph line (`**标题**`)
        if trimmed.starts_with("**") && trimmed.ends_with("**") && trimmed.len() > 4 {
            let inner = &trimmed[2..trimmed.len() - 2];
            if !inner.contains("**") {
                blocks.push(MdBlock::Paragraph {
                    text: clean_inline_md(inner),
                    bold: true,
                });
                i += 1;
                continue;
            }
        }

        // Merge consecutive normal paragraph lines
        let mut para = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let nxt = lines[i].trim();
            if nxt.is_empty()
                || nxt.starts_with("```")
                || nxt.starts_with("# ")
                || nxt.starts_with("## ")
                || nxt.starts_with("### ")
                || nxt.starts_with("> ")
                || parse_list_line(nxt).is_some()
                || (i + 1 < lines.len() && is_md_table_sep(lines[i + 1]) && nxt.contains('|'))
            {
                break;
            }
            para.push(nxt);
            i += 1;
        }
        blocks.push(MdBlock::Paragraph {
            text: clean_inline_md(&para.join("\n")),
            bold: false,
        });
    }

    blocks
}

fn parse_list_line(trimmed: &str) -> Option<(String, &str)> {
    for prefix in ["- ", "* ", "• ", "◦ "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some(("•".into(), rest.trim()));
        }
    }
    // Numbered list: `1. `, `2. `, ...
    let bytes = trimmed.as_bytes();
    let mut k = 0usize;
    while k < bytes.len() && bytes[k].is_ascii_digit() && k < 3 {
        k += 1;
    }
    if k > 0 && k + 1 < bytes.len() && bytes[k] == b'.' && bytes[k + 1] == b' ' {
        return Some((format!("{}.", &trimmed[..k]), trimmed[k + 2..].trim()));
    }
    None
}

fn split_bold_lead(s: &str) -> (Option<&str>, &str) {
    if let Some(after) = s.strip_prefix("**") {
        if let Some(end) = after.find("**") {
            let lead = &after[..end];
            let rest = after[end + 2..].trim_start();
            if !lead.is_empty() && !rest.is_empty() {
                return (Some(lead), rest);
            }
        }
    }
    (None, s)
}

pub fn clean_inline_md(s: &str) -> String {
    s.replace("**", "").replace('`', "")
}

pub fn measure_markdown_height(
    text: &str,
    w: f32,
    style: &MarkdownStyle,
    tc: &mut TextCompiler,
) -> f32 {
    let blocks = parse_markdown_blocks(text);
    if blocks.is_empty() {
        return 0.0;
    }
    let mut total = 0.0f32;
    for (idx, b) in blocks.iter().enumerate() {
        let bh = match b {
            MdBlock::Heading { level, text } => {
                let sz = if *level <= 2 {
                    style.body_size + 2.6
                } else {
                    style.body_size + 1.2
                };
                measure_norm_h(tc, text, w, sz, 1.32, true) + 0.008
            }
            MdBlock::Bullet {
                text, bold_lead, ..
            } => {
                let full = match bold_lead {
                    Some(lead) => format!("{lead} {text}"),
                    None => text.clone(),
                };
                measure_norm_h(
                    tc,
                    &full,
                    (w - 0.020).max(0.04),
                    style.body_size,
                    style.line_height,
                    false,
                ) + 0.004
            }
            MdBlock::Blockquote(q) => {
                measure_norm_h(
                    tc,
                    q,
                    (w - 0.024).max(0.04),
                    style.body_size - 0.4,
                    style.line_height,
                    false,
                ) + 0.014
            }
            MdBlock::Table { rows, .. } => {
                let row_count = rows.len().clamp(1, 8) as f32;
                0.030 + row_count * 0.028 + 0.012
            }
            MdBlock::CodeBlock { code, .. } => {
                let n = code.lines().count().clamp(1, 8) as f32;
                0.036 + n * 0.024 + 0.016
            }
            MdBlock::Paragraph { text, bold } => {
                measure_norm_h(tc, text, w, style.body_size, style.line_height, *bold) + 0.004
            }
        };
        total += bh;
        if idx + 1 < blocks.len() {
            total += 0.009;
        }
    }
    total
}

#[allow(clippy::too_many_arguments)]
pub fn emit_markdown_blocks(
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    style: &MarkdownStyle,
    animate_stream: bool,
    stream_start: f32,
    stream_end: f32,
    clip: Option<NormRect>,
    tc: &mut TextCompiler,
    layers: &mut Vec<Layer>,
) -> f32 {
    let blocks = parse_markdown_blocks(text);
    if blocks.is_empty() {
        return 0.0;
    }
    let n_blocks = blocks.len().max(1) as f32;
    let span = (stream_end - stream_start).max(0.08);
    let mut cy = y;

    for (idx, block) in blocks.iter().enumerate() {
        let b_start = if animate_stream {
            stream_start + (idx as f32 / n_blocks) * span
        } else {
            0.0
        };
        let b_end = if animate_stream {
            (stream_start + ((idx as f32 + 0.92) / n_blocks) * span).min(0.95)
        } else {
            1.0
        };
        let tw = animate_stream.then_some(TypewriterSpec {
            start: b_start,
            end: b_end,
            show_cursor: idx + 1 == blocks.len(),
        });

        match block {
            MdBlock::Heading { level, text } => {
                let sz = if *level <= 2 {
                    style.body_size + 2.6
                } else {
                    style.body_size + 1.2
                };
                let bh = measure_norm_h(tc, text, w, sz, 1.32, true) + 0.008;
                layers.push(Layer::TextBox {
                    reading_role: Some(vstruc_core::ReadingRole::Bubble),
                    text: text.clone(),
                    rect: NormRect::new(x, cy, w, bh),
                    font_size: sz,
                    line_height: 1.32,
                    color: style.ink,
                    font_family: Some(style.heading_font_family.clone()),
                    bold: true,
                    align: TextAlign::Left,
                    typewriter: tw,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: if animate_stream { b_start } else { 0.0 },
                    visible_end: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                cy += bh;
            }
            MdBlock::Bullet {
                marker,
                text,
                bold_lead,
            } => {
                let full = match bold_lead {
                    Some(lead) => format!("{lead}：{text}"),
                    None => text.clone(),
                };
                let bw = (w - 0.022).max(0.04);
                let bh = measure_norm_h(tc, &full, bw, style.body_size, style.line_height, false)
                    + 0.004;
                let display_marker = if marker == "•" && style.hollow_bullets {
                    "◦".to_string()
                } else {
                    marker.clone()
                };
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: display_marker,
                    rect: NormRect::new(x + 0.004, cy, 0.018, 0.026),
                    font_size: style.body_size,
                    line_height: style.line_height,
                    color: style.bullet_color,
                    font_family: Some(style.font_family.clone()),
                    bold: false,
                    align: TextAlign::Left,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: if animate_stream { b_start } else { 0.0 },
                    visible_end: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                layers.push(Layer::TextBox {
                    reading_role: Some(vstruc_core::ReadingRole::Bubble),
                    text: full,
                    rect: NormRect::new(x + 0.022, cy, bw, bh),
                    font_size: style.body_size,
                    line_height: style.line_height,
                    color: style.ink,
                    font_family: Some(style.font_family.clone()),
                    bold: false,
                    align: TextAlign::Left,
                    typewriter: tw,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: if animate_stream { b_start } else { 0.0 },
                    visible_end: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                cy += bh;
            }
            MdBlock::Blockquote(q) => {
                let qw = (w - 0.024).max(0.04);
                let qh = measure_norm_h(tc, q, qw, style.body_size - 0.4, style.line_height, false)
                    + 0.014;
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(x + 0.004, cy + 0.002, 0.003, (qh - 0.008).max(0.016)),
                    radius_px: 2.0,
                    color: style.accent,
                    gradient_end_color: None,
                    border_color: None,
                    border_width: 0.0,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: if animate_stream { b_start } else { 0.0 },
                    visible_end: 1.0,
                });
                layers.push(Layer::TextBox {
                    reading_role: Some(vstruc_core::ReadingRole::Bubble),
                    text: q.clone(),
                    rect: NormRect::new(x + 0.018, cy + 0.004, qw, qh - 0.006),
                    font_size: style.body_size - 0.4,
                    line_height: style.line_height,
                    color: style.muted,
                    font_family: Some(style.font_family.clone()),
                    bold: false,
                    align: TextAlign::Left,
                    typewriter: tw,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: if animate_stream { b_start } else { 0.0 },
                    visible_end: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                cy += qh;
            }
            MdBlock::Table { headers, rows } => {
                let ncols = headers.len().max(1);
                let col_w = w / ncols as f32;
                let vis_s = if animate_stream { b_start } else { 0.0 };
                let row_h = 0.028;
                let hdr_h = 0.030;
                let shown_rows = rows.len().min(8);
                let total_th = hdr_h + shown_rows as f32 * row_h + 0.008;
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(x, cy, w, total_th),
                    radius_px: 8.0,
                    color: style.code_bg,
                    gradient_end_color: None,
                    border_color: Some(style.code_border),
                    border_width: 1.0,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: vis_s,
                    visible_end: 1.0,
                });
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(x, cy, w, hdr_h),
                    radius_px: 6.0,
                    color: style.code_header_bg,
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
                for (c, h_txt) in headers.iter().enumerate() {
                    layers.push(Layer::TextBox {
                        reading_role: Some(vstruc_core::ReadingRole::Bubble),
                        text: h_txt.clone(),
                        rect: NormRect::new(
                            x + c as f32 * col_w + 0.006,
                            cy + 0.005,
                            (col_w - 0.010).max(0.02),
                            hdr_h - 0.006,
                        ),
                        font_size: style.body_size - 1.2,
                        line_height: 1.25,
                        color: style.ink,
                        font_family: Some(style.font_family.clone()),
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
                }
                let mut ry = cy + hdr_h + 0.002;
                for row in rows.iter().take(8) {
                    for (c, cell) in row.iter().take(ncols).enumerate() {
                        layers.push(Layer::TextBox {
                            reading_role: Some(vstruc_core::ReadingRole::Bubble),
                            text: cell.clone(),
                            rect: NormRect::new(
                                x + c as f32 * col_w + 0.006,
                                ry + 0.004,
                                (col_w - 0.010).max(0.02),
                                row_h - 0.004,
                            ),
                            font_size: style.body_size - 1.5,
                            line_height: 1.25,
                            color: style.ink,
                            font_family: Some(style.font_family.clone()),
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
                    ry += row_h;
                }
                cy += total_th + 0.004;
            }
            MdBlock::CodeBlock { lang, code } => {
                let n = code.lines().count().clamp(1, 8) as f32;
                let ch = 0.036 + n * 0.024 + 0.016;
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(x, cy, w, ch),
                    radius_px: 10.0,
                    color: style.code_bg,
                    gradient_end_color: None,
                    border_color: Some(style.code_border),
                    border_width: 1.0,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: if animate_stream { b_start } else { 0.0 },
                    visible_end: 1.0,
                });
                layers.push(Layer::RoundedRect {
                    rect: NormRect::new(x, cy, w, 0.030),
                    radius_px: 8.0,
                    color: style.code_header_bg,
                    gradient_end_color: None,
                    border_color: None,
                    border_width: 0.0,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: if animate_stream { b_start } else { 0.0 },
                    visible_end: 1.0,
                });
                layers.push(scrolled_text(
                    lang,
                    NormRect::new(x + 0.012, cy + 0.006, w * 0.5, 0.020),
                    10.4,
                    style.muted,
                    TextAlign::Left,
                    true,
                    clip,
                    0.0,
                    0.0,
                ));
                layers.push(scrolled_text(
                    "复制代码",
                    NormRect::new(x + w - 0.072, cy + 0.006, 0.062, 0.020),
                    10.0,
                    style.muted,
                    TextAlign::Right,
                    false,
                    clip,
                    0.0,
                    0.0,
                ));
                let snippet: String = code.lines().take(8).collect::<Vec<_>>().join("\n");
                layers.push(scrolled_text(
                    &snippet,
                    NormRect::new(x + 0.012, cy + 0.038, w - 0.024, n * 0.024 + 0.006),
                    11.2,
                    style.code_ink,
                    TextAlign::Left,
                    false,
                    clip,
                    0.0,
                    0.0,
                ));
                cy += ch;
            }
            MdBlock::Paragraph { text, bold } => {
                let bh =
                    measure_norm_h(tc, text, w, style.body_size, style.line_height, *bold) + 0.004;
                layers.push(Layer::TextBox {
                    reading_role: Some(vstruc_core::ReadingRole::Bubble),
                    text: text.clone(),
                    rect: NormRect::new(x, cy, w, bh),
                    font_size: style.body_size,
                    line_height: style.line_height,
                    color: style.ink,
                    font_family: Some(style.font_family.clone()),
                    bold: *bold,
                    align: TextAlign::Left,
                    typewriter: tw,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: if animate_stream { b_start } else { 0.0 },
                    visible_end: 1.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                cy += bh;
            }
        }
        if idx + 1 < blocks.len() {
            cy += 0.009;
        }
    }

    cy - y
}
