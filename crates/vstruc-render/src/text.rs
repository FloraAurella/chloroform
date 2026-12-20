use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight, Wrap,
};
use std::collections::HashMap;
use std::path::Path;
use vstruc_core::{Rgba, TextAlign};

/// Pre-rasterized glyph ready for lock-free parallel blitting across Rayon workers.
#[derive(Debug, Clone)]
pub struct RasterGlyph {
    pub char_index: usize,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_rgba: bool,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
pub struct CursorPos {
    pub x: i32,
    pub y: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone)]
pub struct BakedGlow {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub color: Rgba,
    pub alpha: Vec<u8>,
}

/// Immutable, thread-safe (`Send + Sync`) compiled text layout + glyph bitmaps.
#[derive(Debug, Clone)]
pub struct CompiledText {
    pub glyphs: Vec<RasterGlyph>,
    pub total_chars: usize,
    /// Cursor position after revealing `k` characters (indexed 0..=total_chars).
    pub cursor_after_char: Vec<CursorPos>,
    pub redaction_rects: Vec<PixelRect>,
    pub line_rects: Vec<PixelRect>,
    pub color: Rgba,
    pub glow: Option<BakedGlow>,
    pub shadow_color: Option<Rgba>,
    pub strikethrough: Option<Rgba>,
    pub highlight_bg: Option<Rgba>,
}

pub struct TextCompiler {
    font_system: FontSystem,
    swash_cache: SwashCache,
    default_cjk_family: Option<String>,
    default_cjk_sans: Option<String>,
    default_xp_serif: Option<String>,
}

impl TextCompiler {
    pub fn new(extra_fonts_dir: Option<&Path>) -> Self {
        let mut font_system = FontSystem::new();
        if let Some(dir) = extra_fonts_dir {
            if dir.exists() {
                font_system.db_mut().load_fonts_dir(dir);
            }
        }
        let default_cjk_family = detect_best_cjk_family(&font_system);
        let default_cjk_sans = detect_best_cjk_sans(&font_system);
        let default_xp_serif = detect_best_xp_serif(&font_system);
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            default_cjk_family,
            default_cjk_sans,
            default_xp_serif,
        }
    }

    /// Measures wrapped layout height (in pixels) for exact UI bubble/card sizing.
    pub fn measure_text_height(
        &mut self,
        text: &str,
        box_w: f32,
        font_size: f32,
        line_height_mult: f32,
        font_family: Option<&str>,
        bold: bool,
    ) -> f32 {
        self.measure_text_bounds(text, box_w, font_size, line_height_mult, font_family, bold)
            .1
    }

    /// Measures exact wrapped layout `(max_line_width_px, total_height_px)` for auto-fit pills & IME rows.
    pub fn measure_text_bounds(
        &mut self,
        text: &str,
        box_w: f32,
        font_size: f32,
        line_height_mult: f32,
        font_family: Option<&str>,
        bold: bool,
    ) -> (f32, f32) {
        let line_h = (font_size * line_height_mult).max(font_size + 2.0);
        let metrics = Metrics::new(font_size, line_h);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_wrap(&mut self.font_system, Wrap::WordOrGlyph);
        buffer.set_size(&mut self.font_system, Some(box_w.max(16.0)), None);

        let resolved_family = resolve_family(
            font_family,
            self.default_cjk_family.as_deref(),
            self.default_cjk_sans.as_deref(),
            self.default_xp_serif.as_deref(),
        );
        let family = match resolved_family.as_deref() {
            Some("serif") => Family::Serif,
            Some("sans-serif") | Some("sans") => Family::SansSerif,
            Some("monospace") | Some("mono") => Family::Monospace,
            Some(name) => Family::Name(name),
            None => Family::SansSerif,
        };
        let mut attrs = Attrs::new().family(family);
        if bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut max_w = 0.0f32;
        let mut max_bottom = line_h;
        for run in buffer.layout_runs() {
            max_w = max_w.max(run.line_w);
            max_bottom = max_bottom.max(run.line_top + run.line_height);
        }
        (max_w.min(box_w.max(16.0)), max_bottom)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compile_text_box(
        &mut self,
        text: &str,
        box_x: f32,
        box_y: f32,
        box_w: f32,
        box_h: f32,
        font_size: f32,
        line_height_mult: f32,
        color: Rgba,
        font_family: Option<&str>,
        bold: bool,
        align: TextAlign,
        redact_words: &[String],
    ) -> CompiledText {
        let line_h = (font_size * line_height_mult).max(font_size + 2.0);
        let metrics = Metrics::new(font_size, line_h);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_wrap(&mut self.font_system, Wrap::WordOrGlyph);
        buffer.set_size(
            &mut self.font_system,
            Some(box_w.max(16.0)),
            Some(box_h.max(16.0)),
        );

        let resolved_family = resolve_family(
            font_family,
            self.default_cjk_family.as_deref(),
            self.default_cjk_sans.as_deref(),
            self.default_xp_serif.as_deref(),
        );
        let family = match resolved_family.as_deref() {
            Some("serif") => Family::Serif,
            Some("sans-serif") | Some("sans") => Family::SansSerif,
            Some("monospace") | Some("mono") => Family::Monospace,
            Some(name) => Family::Name(name),
            None => Family::SansSerif,
        };

        let mut attrs = Attrs::new().family(family);
        if bold {
            attrs = attrs.weight(Weight::BOLD);
        }

        buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        // Precompute byte_offset -> global char_index map per line
        let line_starts = compute_line_char_starts(text);
        let total_chars = text.chars().count();

        // Precompute redaction byte ranges per line
        let redact_ranges_per_line = find_redaction_ranges(text, redact_words);

        let mut glyphs = Vec::new();
        let mut line_rects = Vec::new();
        let mut redaction_rects = Vec::new();
        let mut cursor_after_char = vec![
            CursorPos {
                x: box_x.round() as i32,
                y: box_y.round() as i32,
                height: font_size.round() as i32,
            };
            total_chars + 1
        ];

        for run in buffer.layout_runs() {
            let line_idx = run.line_i;
            let line_w = run.line_w;
            let x_offset = match align {
                TextAlign::Left => 0.0,
                TextAlign::Center => ((box_w - line_w) * 0.5).max(0.0),
                TextAlign::Right => (box_w - line_w).max(0.0),
            };

            let run_origin_x = box_x + x_offset;
            let run_top_y = box_y + run.line_top;

            if line_w > 0.5 {
                line_rects.push(PixelRect {
                    x: run_origin_x.round() as i32,
                    y: run_top_y.round() as i32,
                    w: line_w.ceil() as i32,
                    h: run.line_height.ceil() as i32,
                });
            }

            let line_char_base = line_starts.get(line_idx).copied().unwrap_or(0);
            let line_str = text.split('\n').nth(line_idx).unwrap_or("");
            let line_redacts = redact_ranges_per_line
                .get(line_idx)
                .map(|v| v.as_slice())
                .unwrap_or(&[]);

            // Track redaction bounding boxes per range on this layout run
            let mut active_redact_bounds: Vec<Option<(f32, f32)>> = vec![None; line_redacts.len()];

            for glyph in run.glyphs.iter() {
                let char_in_line = byte_to_char_idx(line_str, glyph.start);
                let global_char_idx =
                    (line_char_base + char_in_line).min(total_chars.saturating_sub(1));

                let gx_abs = run_origin_x + glyph.x;
                let cursor_x = (gx_abs + glyph.w).round() as i32;
                let cursor_y = (run_top_y + (run.line_height - font_size) * 0.35).round() as i32;
                let next_idx = (global_char_idx + 1).min(total_chars);
                cursor_after_char[next_idx] = CursorPos {
                    x: cursor_x,
                    y: cursor_y,
                    height: font_size.round() as i32,
                };

                for (ri, &(r_start, r_end)) in line_redacts.iter().enumerate() {
                    if glyph.start < r_end && glyph.end > r_start {
                        let left = gx_abs;
                        let right = gx_abs + glyph.w;
                        active_redact_bounds[ri] = match active_redact_bounds[ri] {
                            Some((min_x, max_x)) => Some((min_x.min(left), max_x.max(right))),
                            None => Some((left, right)),
                        };
                    }
                }

                let physical = glyph.physical((run_origin_x, box_y + run.line_y), 1.0);
                if let Some(img) = self
                    .swash_cache
                    .get_image(&mut self.font_system, physical.cache_key)
                {
                    if img.placement.width == 0 || img.placement.height == 0 {
                        continue;
                    }
                    let px = physical.x + img.placement.left;
                    let py = physical.y - img.placement.top;
                    let (is_rgba, data) = match img.content {
                        SwashContent::Mask => (false, img.data.clone()),
                        SwashContent::Color => (true, img.data.clone()),
                        SwashContent::SubpixelMask => {
                            // Convert RGB subpixel mask to luminance alpha
                            let alpha: Vec<u8> = img
                                .data
                                .chunks_exact(3)
                                .map(|c| ((c[0] as u16 + c[1] as u16 + c[2] as u16) / 3) as u8)
                                .collect();
                            (false, alpha)
                        }
                    };
                    glyphs.push(RasterGlyph {
                        char_index: global_char_idx,
                        x: px,
                        y: py,
                        width: img.placement.width,
                        height: img.placement.height,
                        is_rgba,
                        data,
                    });
                }
            }

            for bounds in active_redact_bounds.into_iter().flatten() {
                redaction_rects.push(PixelRect {
                    x: (bounds.0 - 4.0).round() as i32,
                    y: (run_top_y + 2.0).round() as i32,
                    w: (bounds.1 - bounds.0 + 8.0).ceil() as i32,
                    h: (run.line_height - 4.0).max(font_size).ceil() as i32,
                });
            }
        }

        // Fill any gaps in cursor_after_char (e.g. spaces/newlines) by propagating last valid cursor
        for i in 1..cursor_after_char.len() {
            if cursor_after_char[i].x == box_x.round() as i32
                && cursor_after_char[i].y == box_y.round() as i32
            {
                cursor_after_char[i] = cursor_after_char[i - 1];
            }
        }

        CompiledText {
            glyphs,
            total_chars,
            cursor_after_char,
            redaction_rects,
            line_rects,
            color,
            glow: None,
            shadow_color: None,
            strikethrough: None,
            highlight_bg: None,
        }
    }

    /// Attaches a pre-blurred additive glow bitmap, outline/shadow, and/or permanent strikethrough
    /// once at compile time so per-frame blitting stays O(pixels) with zero runtime blur cost.
    pub fn decorate_compiled_text(
        mut compiled: CompiledText,
        glow_color: Option<Rgba>,
        glow_radius: u32,
        shadow_color: Option<Rgba>,
        strikethrough: Option<Rgba>,
    ) -> CompiledText {
        compiled.shadow_color = shadow_color;
        compiled.strikethrough = strikethrough;
        if let Some(gc) = glow_color {
            if glow_radius > 0 && !compiled.glyphs.is_empty() {
                compiled.glow = bake_text_glow(&compiled.glyphs, gc, glow_radius.min(24));
            }
        }
        compiled
    }

    /// Pre-rasterizes small monospace/HUD glyphs for ultra-fast dynamic timecode stamping.
    pub fn compile_hud_atlas(&mut self, font_size: f32) -> HudGlyphAtlas {
        let chars = "0123456789:-/ ABCDEFGHIJKLMNOPQRSTUVWXYZ?!●";
        let mut map = HashMap::new();
        let mut advance = (font_size * 0.62).round() as i32;

        for ch in chars.chars() {
            let s = ch.to_string();
            let compiled = self.compile_text_box(
                &s,
                0.0,
                0.0,
                font_size * 2.0,
                font_size * 2.0,
                font_size,
                1.2,
                Rgba::WHITE,
                Some("monospace"),
                true,
                TextAlign::Left,
                &[],
            );
            if ch == '0' {
                if let Some(c) = compiled.cursor_after_char.get(1) {
                    if c.x > 4 {
                        advance = c.x;
                    }
                }
            }
            map.insert(ch, compiled.glyphs);
        }

        HudGlyphAtlas {
            glyphs: map,
            advance: advance.max(8),
            font_size,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HudGlyphAtlas {
    pub glyphs: HashMap<char, Vec<RasterGlyph>>,
    pub advance: i32,
    pub font_size: f32,
}

impl HudGlyphAtlas {
    pub fn draw_string(
        &self,
        rgba: &mut [u8],
        canvas_w: u32,
        canvas_h: u32,
        x: i32,
        y: i32,
        text: &str,
        color: Rgba,
    ) {
        let mut pen_x = x;
        for ch in text.chars() {
            let key = ch.to_ascii_uppercase();
            if let Some(glyphs) = self.glyphs.get(&key) {
                for g in glyphs {
                    blit_glyph(rgba, canvas_w, canvas_h, g, pen_x, y, color);
                }
            }
            pen_x += self.advance;
        }
    }
}

/// Blits a compiled text layout directly onto an RGBA buffer with zero heap allocations.
pub fn blit_compiled_text(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    compiled: &CompiledText,
    max_chars: Option<usize>,
    override_color: Option<Rgba>,
    offset_x: i32,
    offset_y: i32,
) {
    blit_compiled_text_clipped(
        rgba,
        canvas_w,
        canvas_h,
        compiled,
        max_chars,
        override_color,
        offset_x,
        offset_y,
        None,
    );
}

/// Blits a compiled text layout clipped to an optional pixel viewport rectangle (e.g. chat scroll area).
#[allow(clippy::too_many_arguments)]
pub fn blit_compiled_text_clipped(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    compiled: &CompiledText,
    max_chars: Option<usize>,
    override_color: Option<Rgba>,
    offset_x: i32,
    offset_y: i32,
    clip: Option<PixelRect>,
) {
    let color = override_color.unwrap_or(compiled.color);
    let limit = max_chars.unwrap_or(usize::MAX);

    // 0. Optional per-line fluorescent highlighter strip behind text
    if let Some(hc) = compiled.highlight_bg {
        for lr in &compiled.line_rects {
            fill_rect_rgba_clipped(
                rgba,
                canvas_w,
                canvas_h,
                lr.x + offset_x - 5,
                lr.y + offset_y + 1,
                lr.w + 10,
                (lr.h - 2).max(4),
                hc,
                clip,
            );
        }
    }

    // 1. Optional pre-baked additive glow halo behind glyphs
    if let Some(glow) = &compiled.glow {
        if max_chars.is_none() || limit >= compiled.total_chars {
            blit_additive_glow(rgba, canvas_w, canvas_h, glow, offset_x, offset_y);
        }
    }

    // 2. Crisp retro TV outline + drop-shadow (makes text pop cleanly over vivid colorful backdrops)
    if let Some(sc) = compiled.shadow_color {
        let offsets = [(-2, 0), (2, 0), (0, -2), (0, 2), (2, 2), (3, 3)];
        for g in &compiled.glyphs {
            if g.char_index >= limit {
                continue;
            }
            for &(dx, dy) in &offsets {
                blit_glyph_clipped(
                    rgba,
                    canvas_w,
                    canvas_h,
                    g,
                    offset_x + dx,
                    offset_y + dy,
                    sc,
                    clip,
                );
            }
        }
    }

    // 3. Crisp foreground glyphs
    for g in &compiled.glyphs {
        if g.char_index >= limit {
            continue;
        }
        blit_glyph_clipped(rgba, canvas_w, canvas_h, g, offset_x, offset_y, color, clip);
    }

    // 4. Redaction black bars & optional strikethrough
    if max_chars.is_none() || limit >= compiled.total_chars {
        for r in &compiled.redaction_rects {
            fill_rect_rgba_clipped(
                rgba,
                canvas_w,
                canvas_h,
                r.x + offset_x,
                r.y + offset_y,
                r.w,
                r.h,
                Rgba::BLACK,
                clip,
            );
        }
        if let Some(st_color) = compiled.strikethrough {
            for lr in &compiled.line_rects {
                let thickness = (lr.h / 14).clamp(2, 4);
                let pad_x = 8;
                fill_rect_rgba_clipped(
                    rgba,
                    canvas_w,
                    canvas_h,
                    lr.x + offset_x - pad_x,
                    lr.y + offset_y + lr.h / 2 - thickness / 2,
                    lr.w + pad_x * 2,
                    thickness,
                    st_color,
                    clip,
                );
            }
        }
    }
}

fn bake_text_glow(glyphs: &[RasterGlyph], color: Rgba, radius: u32) -> Option<BakedGlow> {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for g in glyphs {
        min_x = min_x.min(g.x);
        min_y = min_y.min(g.y);
        max_x = max_x.max(g.x + g.width as i32);
        max_y = max_y.max(g.y + g.height as i32);
    }
    if min_x >= max_x || min_y >= max_y {
        return None;
    }

    let pad = (radius * 2 + 2) as i32;
    let bx = min_x - pad;
    let by = min_y - pad;
    let bw = (max_x - min_x + pad * 2) as usize;
    let bh = (max_y - min_y + pad * 2) as usize;
    if bw == 0 || bh == 0 || bw * bh > 8_000_000 {
        return None;
    }

    let mut buf = vec![0u8; bw * bh];
    for g in glyphs {
        let gx0 = (g.x - bx) as usize;
        let gy0 = (g.y - by) as usize;
        for py in 0..g.height as usize {
            let dst_row = (gy0 + py) * bw;
            let src_row = py * g.width as usize;
            for px in 0..g.width as usize {
                let a = if g.is_rgba {
                    g.data[(src_row + px) * 4 + 3]
                } else {
                    g.data[src_row + px]
                };
                let dst = &mut buf[dst_row + gx0 + px];
                if a > *dst {
                    *dst = a;
                }
            }
        }
    }

    // Two iterations of separable box blur -> smooth Gaussian-like phosphor bloom
    let mut tmp = vec![0u8; bw * bh];
    let r = radius as usize;
    for _ in 0..2 {
        box_blur_h(&buf, &mut tmp, bw, bh, r);
        box_blur_v(&tmp, &mut buf, bw, bh, r);
    }

    // Slight intensity boost so bloom reads vividly on dark backgrounds
    for v in &mut buf {
        *v = ((*v as u32 * 165) / 100).min(255) as u8;
    }

    Some(BakedGlow {
        x: bx,
        y: by,
        width: bw as u32,
        height: bh as u32,
        color,
        alpha: buf,
    })
}

fn box_blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    for y in 0..h {
        let row = y * w;
        let mut sum: u32 = 0;
        for dx in -(r as isize)..=(r as isize) {
            let sx = dx.clamp(0, (w - 1) as isize) as usize;
            sum += src[row + sx] as u32;
        }
        for x in 0..w {
            dst[row + x] = (sum / win) as u8;
            let old_x = x.saturating_sub(r);
            let new_x = (x + r + 1).min(w - 1);
            sum += src[row + new_x] as u32;
            sum -= src[row + old_x] as u32;
        }
    }
}

fn box_blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let win = (r * 2 + 1) as u32;
    for x in 0..w {
        let mut sum: u32 = 0;
        for dy in -(r as isize)..=(r as isize) {
            let sy = dy.clamp(0, (h - 1) as isize) as usize;
            sum += src[sy * w + x] as u32;
        }
        for y in 0..h {
            dst[y * w + x] = (sum / win) as u8;
            let old_y = y.saturating_sub(r);
            let new_y = (y + r + 1).min(h - 1);
            sum += src[new_y * w + x] as u32;
            sum -= src[old_y * w + x] as u32;
        }
    }
}

fn blit_additive_glow(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    glow: &BakedGlow,
    offset_x: i32,
    offset_y: i32,
) {
    let cw = canvas_w as i32;
    let ch = canvas_h as i32;
    let base_x = glow.x + offset_x;
    let base_y = glow.y + offset_y;
    let gw = glow.width as i32;
    let gh = glow.height as i32;

    if base_x >= cw || base_y >= ch || base_x + gw <= 0 || base_y + gh <= 0 {
        return;
    }

    let x0 = 0.max(-base_x);
    let y0 = 0.max(-base_y);
    let x1 = gw.min(cw - base_x);
    let y1 = gh.min(ch - base_y);

    let cr = glow.color.r as u32;
    let cg = glow.color.g as u32;
    let cb = glow.color.b as u32;
    let ca = glow.color.a as u32;

    for gy in y0..y1 {
        let dy = (base_y + gy) as usize;
        let dst_row = dy * canvas_w as usize;
        let src_row = (gy as usize) * (glow.width as usize);
        for gx in x0..x1 {
            let m = glow.alpha[src_row + gx as usize] as u32;
            if m == 0 {
                continue;
            }
            let a = (m * ca) >> 8;
            let di = (dst_row + (base_x + gx) as usize) * 4;
            rgba[di] = (rgba[di] as u32 + ((cr * a) >> 8)).min(255) as u8;
            rgba[di + 1] = (rgba[di + 1] as u32 + ((cg * a) >> 8)).min(255) as u8;
            rgba[di + 2] = (rgba[di + 2] as u32 + ((cb * a) >> 8)).min(255) as u8;
            rgba[di + 3] = 255;
        }
    }
}

#[inline]
pub fn blit_glyph(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    g: &RasterGlyph,
    offset_x: i32,
    offset_y: i32,
    color: Rgba,
) {
    blit_glyph_clipped(rgba, canvas_w, canvas_h, g, offset_x, offset_y, color, None);
}

#[inline]
#[allow(clippy::too_many_arguments)]
pub fn blit_glyph_clipped(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    g: &RasterGlyph,
    offset_x: i32,
    offset_y: i32,
    color: Rgba,
    clip: Option<PixelRect>,
) {
    let cw = canvas_w as i32;
    let ch = canvas_h as i32;
    let (min_x, min_y, max_x, max_y) = match clip {
        Some(c) => (
            c.x.max(0),
            c.y.max(0),
            (c.x + c.w).min(cw),
            (c.y + c.h).min(ch),
        ),
        None => (0, 0, cw, ch),
    };
    let base_x = g.x + offset_x;
    let base_y = g.y + offset_y;
    let gw = g.width as i32;
    let gh = g.height as i32;

    if base_x >= max_x || base_y >= max_y || base_x + gw <= min_x || base_y + gh <= min_y {
        return;
    }

    let x0 = 0.max(min_x - base_x);
    let y0 = 0.max(min_y - base_y);
    let x1 = gw.min(max_x - base_x);
    let y1 = gh.min(max_y - base_y);

    let cr = color.r as u32;
    let cg = color.g as u32;
    let cb = color.b as u32;
    let ca = color.a as u32;

    for gy in y0..y1 {
        let dy = (base_y + gy) as usize;
        let row_dst = dy * canvas_w as usize;
        let row_src = (gy as usize) * (g.width as usize);
        for gx in x0..x1 {
            let dx = (base_x + gx) as usize;
            let dst_i = (row_dst + dx) * 4;
            if g.is_rgba {
                let si = (row_src + gx as usize) * 4;
                let a = (g.data[si + 3] as u32 * ca) / 255;
                if a == 0 {
                    continue;
                }
                let inv = 255 - a;
                rgba[dst_i] = ((g.data[si] as u32 * a + rgba[dst_i] as u32 * inv) / 255) as u8;
                rgba[dst_i + 1] =
                    ((g.data[si + 1] as u32 * a + rgba[dst_i + 1] as u32 * inv) / 255) as u8;
                rgba[dst_i + 2] =
                    ((g.data[si + 2] as u32 * a + rgba[dst_i + 2] as u32 * inv) / 255) as u8;
                rgba[dst_i + 3] = 255;
            } else {
                let mask = g.data[row_src + gx as usize] as u32;
                if mask == 0 {
                    continue;
                }
                let a = (mask * ca) / 255;
                if a == 255 {
                    rgba[dst_i] = cr as u8;
                    rgba[dst_i + 1] = cg as u8;
                    rgba[dst_i + 2] = cb as u8;
                    rgba[dst_i + 3] = 255;
                } else {
                    let inv = 255 - a;
                    rgba[dst_i] = ((cr * a + rgba[dst_i] as u32 * inv) / 255) as u8;
                    rgba[dst_i + 1] = ((cg * a + rgba[dst_i + 1] as u32 * inv) / 255) as u8;
                    rgba[dst_i + 2] = ((cb * a + rgba[dst_i + 2] as u32 * inv) / 255) as u8;
                    rgba[dst_i + 3] = 255;
                }
            }
        }
    }
}

pub fn fill_rect_rgba(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: Rgba,
) {
    fill_rect_rgba_clipped(rgba, canvas_w, canvas_h, x, y, w, h, color, None);
}

#[allow(clippy::too_many_arguments)]
pub fn fill_rect_rgba_clipped(
    rgba: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: Rgba,
    clip: Option<PixelRect>,
) {
    let cw = canvas_w as i32;
    let ch = canvas_h as i32;
    let (min_x, min_y, max_x, max_y) = match clip {
        Some(c) => (
            c.x.max(0),
            c.y.max(0),
            (c.x + c.w).min(cw),
            (c.y + c.h).min(ch),
        ),
        None => (0, 0, cw, ch),
    };
    let x0 = x.clamp(min_x, max_x);
    let y0 = y.clamp(min_y, max_y);
    let x1 = (x + w).clamp(min_x, max_x);
    let y1 = (y + h).clamp(min_y, max_y);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let a = color.a as u32;
    let inv = 255 - a;
    for py in y0..y1 {
        let row = py as usize * canvas_w as usize;
        for px in x0..x1 {
            let idx = (row + px as usize) * 4;
            if a == 255 {
                rgba[idx] = color.r;
                rgba[idx + 1] = color.g;
                rgba[idx + 2] = color.b;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = ((color.r as u32 * a + rgba[idx] as u32 * inv) / 255) as u8;
                rgba[idx + 1] = ((color.g as u32 * a + rgba[idx + 1] as u32 * inv) / 255) as u8;
                rgba[idx + 2] = ((color.b as u32 * a + rgba[idx + 2] as u32 * inv) / 255) as u8;
                rgba[idx + 3] = 255;
            }
        }
    }
}

fn detect_best_cjk_family(font_system: &FontSystem) -> Option<String> {
    let preferred = [
        "Songti SC",
        "Heiti SC",
        "Hiragino Sans GB",
        "PingFang SC",
        "Noto Serif CJK SC",
        "Noto Sans CJK SC",
        "Kaiti SC",
        "STSong",
        "SimSun",
        "Microsoft YaHei",
    ];
    let db = font_system.db();
    for candidate in preferred {
        for face in db.faces() {
            if face.families.iter().any(|(name, _)| name == candidate) {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn detect_best_cjk_sans(font_system: &FontSystem) -> Option<String> {
    let preferred = [
        "PingFang SC",
        "Hiragino Sans GB",
        "Heiti SC",
        "Noto Sans CJK SC",
        "Microsoft YaHei",
        "STHeiti",
    ];
    let db = font_system.db();
    for candidate in preferred {
        for face in db.faces() {
            if face.families.iter().any(|(name, _)| name == candidate) {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn detect_best_xp_serif(font_system: &FontSystem) -> Option<String> {
    let preferred = [
        "SimSun",
        "NSimSun",
        "Songti SC",
        "STSong",
        "Noto Serif CJK SC",
        "Noto Serif SC",
    ];
    let db = font_system.db();
    for candidate in preferred {
        for face in db.faces() {
            if face.families.iter().any(|(name, _)| name == candidate) {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn resolve_family(
    requested: Option<&str>,
    default_cjk_serif: Option<&str>,
    default_cjk_sans: Option<&str>,
    default_xp_serif: Option<&str>,
) -> Option<String> {
    match requested {
        Some("xp-serif") | Some("simsun") => Some(
            default_xp_serif
                .or(default_cjk_serif)
                .unwrap_or("serif")
                .to_string(),
        ),
        Some("serif") | Some("cjk-serif") => Some(default_cjk_serif.unwrap_or("serif").to_string()),
        Some("sans") | Some("sans-serif") | Some("cjk-sans") => Some(
            default_cjk_sans
                .or(default_cjk_serif)
                .unwrap_or("sans-serif")
                .to_string(),
        ),
        Some(other) => Some(other.to_string()),
        None => default_cjk_serif.map(|s| s.to_string()),
    }
}

fn compute_line_char_starts(text: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut acc = 0usize;
    for line in text.split('\n') {
        starts.push(acc);
        acc += line.chars().count() + 1;
    }
    starts
}

fn byte_to_char_idx(s: &str, byte_idx: usize) -> usize {
    let clamped = byte_idx.min(s.len());
    s[..clamped].chars().count()
}

fn find_redaction_ranges(text: &str, redact_words: &[String]) -> Vec<Vec<(usize, usize)>> {
    text.split('\n')
        .map(|line| {
            let mut ranges = Vec::new();
            for word in redact_words {
                if word.is_empty() {
                    continue;
                }
                let mut search_from = 0;
                while let Some(pos) = line[search_from..].find(word.as_str()) {
                    let abs = search_from + pos;
                    ranges.push((abs, abs + word.len()));
                    search_from = abs + word.len();
                }
            }
            ranges
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_cjk_text_and_tracks_redactions() {
        let mut compiler = TextCompiler::new(None);
        let compiled = compiler.compile_text_box(
            "规则三：如果听到门外有人喊你的名字，请立刻关闭走廊灯光。",
            40.0,
            60.0,
            800.0,
            400.0,
            32.0,
            1.5,
            Rgba::WHITE,
            None,
            false,
            TextAlign::Left,
            &["你的名字".to_string()],
        );
        assert!(compiled.total_chars > 20);
        assert!(!compiled.glyphs.is_empty(), "CJK glyphs must rasterize");
        assert!(
            !compiled.redaction_rects.is_empty(),
            "Redaction box must be located"
        );
    }
}
