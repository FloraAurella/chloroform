use crate::fx::xorshift64;
use crate::text::{
    blit_compiled_text, fill_rect_rgba, CompiledText, HudGlyphAtlas, TextCompiler,
};
use crate::video::{load_video_frames, LoadedVideo};
use anyhow::{Context, Result};
use image::imageops::FilterType;
use std::path::Path;
use std::sync::Arc;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};
use vstruc_core::{
    ImageFit, Layer, NormRect, ResolvedClip, ResolvedTimeline, Rgba, TimecodeMode, Transition,
};

/// Pre-loaded decoded RGBA image asset.
#[derive(Debug, Clone)]
pub struct LoadedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

/// Pre-compiled layer state for lock-free, allocation-free parallel frame rendering.
#[derive(Debug, Clone)]
pub enum CompiledLayer {
    DynamicSolidRect {
        rect: NormRect,
        color: Rgba,
        border_color: Option<Rgba>,
        border_width: f32,
    },
    DynamicCctvRoom {
        rect: NormRect,
        entity_appear_at: Option<f32>,
        zoom_end: f32,
    },
    DynamicImage {
        img: LoadedImage,
        rect: NormRect,
        fit: ImageFit,
        opacity_start: f32,
        opacity_end: f32,
        grayscale: bool,
        contrast: f32,
        zoom_start: f32,
        zoom_end: f32,
        visible_start: f32,
        visible_end: f32,
    },
    DynamicVideo {
        video: LoadedVideo,
        rect: NormRect,
        fit: ImageFit,
        opacity_start: f32,
        opacity_end: f32,
        grayscale: bool,
        contrast: f32,
        zoom_start: f32,
        zoom_end: f32,
        border_color: Option<Rgba>,
        border_width: f32,
        visible_start: f32,
        visible_end: f32,
    },
    DynamicText {
        compiled: CompiledText,
        typewriter_start: Option<f32>,
        typewriter_end: f32,
        show_cursor: bool,
        corrupt_at: Option<f32>,
        corrupt_text: Option<CompiledText>,
        strike_original: bool,
        visible_start: f32,
        visible_end: f32,
    },
    MarqueeText {
        compiled: CompiledText,
        cycle_width: i32,
        speed_px_per_sec: f32,
    },
    DynamicWaveform {
        rect: NormRect,
        color: Rgba,
        glow_color: Rgba,
        strands: u32,
        amplitude: f32,
        frequency: f32,
    },
    TimecodeHud {
        camera_label: String,
        date_label: String,
        start_seconds: i64,
        mode: TimecodeMode,
        color: Rgba,
    },
    ProceduralNoise {
        rect: NormRect,
        opacity: f32,
        monochrome: bool,
    },
}

/// Pre-compiled clip: combines a cached static RGBA base buffer with dynamic per-frame overlays.
#[derive(Debug, Clone)]
pub struct CompiledClip {
    pub resolved: ResolvedClip,
    /// Pre-rasterized static base buffer (background + static rects + color bars + static text/images).
    pub static_base: Arc<Vec<u8>>,
    pub dynamic_layers: Vec<CompiledLayer>,
}

pub struct CompiledSceneBank {
    pub width: u32,
    pub height: u32,
    pub clips: Vec<CompiledClip>,
    pub hud_atlas: HudGlyphAtlas,
}

impl CompiledSceneBank {
    pub fn compile(resolved: &ResolvedTimeline, base_dir: &Path) -> Result<Self> {
        let width = resolved.timeline.spec.width;
        let height = resolved.timeline.spec.height;
        let mut text_compiler = TextCompiler::new(resolved.timeline.spec.fonts_dir.as_deref());
        let hud_size = (height as f32 * 0.036).clamp(14.0, 32.0);
        let hud_atlas = text_compiler.compile_hud_atlas(hud_size);

        let mut compiled_clips = Vec::with_capacity(resolved.clips.len());

        for rc in &resolved.clips {
            let mut pixmap = Pixmap::new(width, height).context("Failed allocating clip pixmap")?;
            let bg = resolved.timeline.spec.background;
            pixmap.fill(Color::from_rgba8(bg.r, bg.g, bg.b, 255));

            let mut base_rgba = pixmap.take();
            let mut dynamic_layers = Vec::new();
            let mut has_dynamic_below = false;

            for layer in &rc.clip.layers {
                match layer {
                    Layer::SolidRect {
                        rect,
                        color,
                        border_color,
                        border_width,
                    } => {
                        if !has_dynamic_below {
                            draw_solid_rect_into_rgba(
                                &mut base_rgba,
                                width,
                                height,
                                *rect,
                                *color,
                                *border_color,
                                *border_width,
                            );
                        } else {
                            dynamic_layers.push(CompiledLayer::DynamicSolidRect {
                                rect: *rect,
                                color: *color,
                                border_color: *border_color,
                                border_width: *border_width,
                            });
                        }
                    }
                    Layer::ColorBars { rect } => {
                        draw_color_bars(&mut base_rgba, width, height, *rect);
                    }
                    Layer::ProceduralCctvRoom {
                        rect,
                        entity_appear_at,
                        zoom_end,
                    } => {
                        has_dynamic_below = true;
                        dynamic_layers.push(CompiledLayer::DynamicCctvRoom {
                            rect: *rect,
                            entity_appear_at: *entity_appear_at,
                            zoom_end: *zoom_end,
                        });
                    }
                    Layer::Image {
                        path,
                        rect,
                        fit,
                        opacity,
                        opacity_end,
                        grayscale,
                        contrast,
                        zoom_start,
                        zoom_end,
                        visible_start,
                        visible_end,
                    } => {
                        let abs = if path.is_absolute() {
                            path.clone()
                        } else {
                            base_dir.join(path)
                        };
                        let target_w = ((rect.w * width as f32).ceil() as u32).max(32);
                        let target_h = ((rect.h * height as f32).ceil() as u32).max(32);
                        let img = load_image_or_svg_rgba(&abs, target_w, target_h, width, height)?;
                        let op_end = opacity_end.unwrap_or(*opacity);
                        let is_animated = (*zoom_start - *zoom_end).abs() > 0.002
                            || (*opacity - op_end).abs() > 0.002
                            || *visible_start > 0.001
                            || *visible_end < 0.999;
                        if !is_animated && !has_dynamic_below {
                            blit_image_rgba(
                                &mut base_rgba,
                                width,
                                height,
                                &img,
                                *rect,
                                *fit,
                                *opacity,
                                *grayscale,
                                *contrast,
                                *zoom_start,
                            );
                        } else {
                            has_dynamic_below = true;
                            dynamic_layers.push(CompiledLayer::DynamicImage {
                                img,
                                rect: *rect,
                                fit: *fit,
                                opacity_start: *opacity,
                                opacity_end: op_end,
                                grayscale: *grayscale,
                                contrast: *contrast,
                                zoom_start: *zoom_start,
                                zoom_end: *zoom_end,
                                visible_start: *visible_start,
                                visible_end: *visible_end,
                            });
                        }
                    }
                    Layer::Video {
                        path,
                        rect,
                        fit,
                        opacity,
                        opacity_end,
                        grayscale,
                        contrast,
                        zoom_start,
                        zoom_end,
                        trim_start_sec,
                        speed,
                        loop_video,
                        border_color,
                        border_width,
                        visible_start,
                        visible_end,
                    } => {
                        let abs = if path.is_absolute() {
                            path.clone()
                        } else {
                            base_dir.join(path)
                        };
                        let target_w = ((rect.w * width as f32).ceil() as u32).max(32);
                        let target_h = ((rect.h * height as f32).ceil() as u32).max(32);
                        let video = load_video_frames(
                            &abs,
                            target_w,
                            target_h,
                            width,
                            height,
                            *fit,
                            resolved.timeline.spec.fps.max(1),
                            rc.duration_sec,
                            *trim_start_sec,
                            *speed,
                            *loop_video,
                        )?;
                        has_dynamic_below = true;
                        dynamic_layers.push(CompiledLayer::DynamicVideo {
                            video,
                            rect: *rect,
                            fit: *fit,
                            opacity_start: *opacity,
                            opacity_end: opacity_end.unwrap_or(*opacity),
                            grayscale: *grayscale,
                            contrast: *contrast,
                            zoom_start: *zoom_start,
                            zoom_end: *zoom_end,
                            border_color: *border_color,
                            border_width: *border_width,
                            visible_start: *visible_start,
                            visible_end: *visible_end,
                        });
                    }
                    Layer::TextBox {
                        text,
                        rect,
                        font_size,
                        line_height,
                        color,
                        font_family,
                        bold,
                        align,
                        typewriter,
                        redact_words,
                        corrupt,
                        glow_color,
                        glow_radius,
                        shadow_color,
                        strikethrough,
                        visible_start,
                        visible_end,
                    } => {
                        // Scale font size proportionally relative to 720p reference height so --draft looks identical!
                        let scale = height as f32 / 720.0;
                        let scaled_fs = (*font_size * scale).max(10.0);
                        let scaled_glow = ((*glow_radius as f32) * scale).round() as u32;
                        let bx = rect.x * width as f32;
                        let by = rect.y * height as f32;
                        let bw = rect.w * width as f32;
                        let bh = rect.h * height as f32;

                        let compiled = TextCompiler::decorate_compiled_text(
                            text_compiler.compile_text_box(
                                text,
                                bx,
                                by,
                                bw,
                                bh,
                                scaled_fs,
                                *line_height,
                                *color,
                                font_family.as_deref(),
                                *bold,
                                *align,
                                redact_words,
                            ),
                            *glow_color,
                            scaled_glow,
                            *shadow_color,
                            *strikethrough,
                        );

                        let is_static = typewriter.is_none()
                            && corrupt.is_none()
                            && *visible_start <= 0.001
                            && *visible_end >= 0.999
                            && !has_dynamic_below;

                        if is_static {
                            // Bake directly into static base buffer -> ZERO per-frame text work!
                            blit_compiled_text(&mut base_rgba, width, height, &compiled, None, None, 0, 0);
                        } else {
                            let corrupt_compiled = corrupt.as_ref().map(|c| {
                                TextCompiler::decorate_compiled_text(
                                    text_compiler.compile_text_box(
                                        &c.replacement_text,
                                        bx,
                                        by + (if c.strike_original { bh * 0.45 } else { 0.0 }),
                                        bw,
                                        bh,
                                        scaled_fs * 1.06,
                                        *line_height,
                                        c.color,
                                        font_family.as_deref(),
                                        true,
                                        *align,
                                        &[],
                                    ),
                                    Some(c.color),
                                    (6.0 * scale).round() as u32,
                                    *shadow_color,
                                    None,
                                )
                            });
                            dynamic_layers.push(CompiledLayer::DynamicText {
                                compiled,
                                typewriter_start: typewriter.as_ref().map(|t| t.start),
                                typewriter_end: typewriter.as_ref().map(|t| t.end).unwrap_or(1.0),
                                show_cursor: typewriter.as_ref().map(|t| t.show_cursor).unwrap_or(false),
                                corrupt_at: corrupt.as_ref().map(|c| c.at),
                                corrupt_text: corrupt_compiled,
                                strike_original: corrupt
                                    .as_ref()
                                    .map(|c| c.strike_original)
                                    .unwrap_or(false),
                                visible_start: *visible_start,
                                visible_end: *visible_end,
                            });
                        }
                    }
                    Layer::MarqueeText {
                        text,
                        y,
                        font_size,
                        color,
                        font_family,
                        bold,
                        glow_color,
                        glow_radius,
                        speed_px_per_sec,
                    } => {
                        has_dynamic_below = true;
                        let scale = height as f32 / 720.0;
                        let scaled_fs = (*font_size * scale).max(12.0);
                        let scaled_glow = ((*glow_radius as f32) * scale).round() as u32;
                        let by = (*y * height as f32) - scaled_fs * 0.65;
                        let raw_compiled = text_compiler.compile_text_box(
                            text,
                            0.0,
                            by,
                            16_000.0,
                            scaled_fs * 2.0,
                            scaled_fs,
                            1.3,
                            *color,
                            font_family.as_deref(),
                            *bold,
                            vstruc_core::TextAlign::Left,
                            &[],
                        );
                        let text_w = raw_compiled
                            .line_rects
                            .first()
                            .map(|r| r.w)
                            .unwrap_or(width as i32);
                        let cycle_width = (text_w + (width as i32 / 10)).max(width as i32);
                        let compiled = TextCompiler::decorate_compiled_text(
                            raw_compiled,
                            glow_color.or(Some(*color)),
                            scaled_glow.max(1),
                            Some(Rgba::new(0, 0, 0, 175)),
                            None,
                        );
                        dynamic_layers.push(CompiledLayer::MarqueeText {
                            compiled,
                            cycle_width,
                            speed_px_per_sec: *speed_px_per_sec * scale,
                        });
                    }
                    Layer::Waveform {
                        rect,
                        color,
                        glow_color,
                        strands,
                        amplitude,
                        frequency,
                    } => {
                        has_dynamic_below = true;
                        dynamic_layers.push(CompiledLayer::DynamicWaveform {
                            rect: *rect,
                            color: *color,
                            glow_color: glow_color.unwrap_or(*color),
                            strands: (*strands).clamp(1, 5),
                            amplitude: *amplitude,
                            frequency: *frequency,
                        });
                    }
                    Layer::TimecodeHud {
                        camera_label,
                        date_label,
                        start_seconds,
                        mode,
                        color,
                    } => {
                        dynamic_layers.push(CompiledLayer::TimecodeHud {
                            camera_label: camera_label.clone(),
                            date_label: date_label.clone(),
                            start_seconds: *start_seconds,
                            mode: *mode,
                            color: *color,
                        });
                    }
                    Layer::ProceduralNoise {
                        rect,
                        opacity,
                        monochrome,
                    } => {
                        dynamic_layers.push(CompiledLayer::ProceduralNoise {
                            rect: *rect,
                            opacity: *opacity,
                            monochrome: *monochrome,
                        });
                    }
                }
            }

            compiled_clips.push(CompiledClip {
                resolved: rc.clone(),
                static_base: Arc::new(base_rgba),
                dynamic_layers,
            });
        }

        Ok(Self {
            width,
            height,
            clips: compiled_clips,
            hud_atlas,
        })
    }

    /// Renders a single frame into `out_rgba` using the cached static base + dynamic overlays.
    pub fn render_clip_frame(
        &self,
        clip: &CompiledClip,
        local_frame: u32,
        global_frame: u32,
        fps: u32,
        seed: u64,
        out_rgba: &mut [u8],
    ) {
        let total = clip.resolved.frame_count.max(1);
        let progress = (local_frame as f32) / (total as f32);

        // 1. Copy pre-rasterized static base buffer (instant memcpy!)
        out_rgba.copy_from_slice(&clip.static_base);

        // 2. Render dynamic layers
        for layer in &clip.dynamic_layers {
            match layer {
                CompiledLayer::DynamicSolidRect {
                    rect,
                    color,
                    border_color,
                    border_width,
                } => {
                    draw_solid_rect_into_rgba(
                        out_rgba,
                        self.width,
                        self.height,
                        *rect,
                        *color,
                        *border_color,
                        *border_width,
                    );
                }
                CompiledLayer::DynamicCctvRoom {
                    rect,
                    entity_appear_at,
                    zoom_end,
                } => {
                    draw_procedural_cctv_room(
                        out_rgba,
                        self.width,
                        self.height,
                        *rect,
                        progress,
                        *entity_appear_at,
                        *zoom_end,
                        global_frame,
                        seed,
                    );
                }
                CompiledLayer::DynamicImage {
                    img,
                    rect,
                    fit,
                    opacity_start,
                    opacity_end,
                    grayscale,
                    contrast,
                    zoom_start,
                    zoom_end,
                    visible_start,
                    visible_end,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let local_p = ((progress - *visible_start)
                        / (*visible_end - *visible_start).max(0.001))
                    .clamp(0.0, 1.0);
                    let zoom = zoom_start + (zoom_end - zoom_start) * local_p;
                    let opacity = opacity_start + (opacity_end - opacity_start) * local_p;
                    blit_image_rgba(
                        out_rgba,
                        self.width,
                        self.height,
                        img,
                        *rect,
                        *fit,
                        opacity,
                        *grayscale,
                        *contrast,
                        zoom,
                    );
                }
                CompiledLayer::DynamicVideo {
                    video,
                    rect,
                    fit,
                    opacity_start,
                    opacity_end,
                    grayscale,
                    contrast,
                    zoom_start,
                    zoom_end,
                    border_color,
                    border_width,
                    visible_start,
                    visible_end,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let local_p = ((progress - *visible_start)
                        / (*visible_end - *visible_start).max(0.001))
                    .clamp(0.0, 1.0);
                    let zoom = zoom_start + (zoom_end - zoom_start) * local_p;
                    let opacity = opacity_start + (opacity_end - opacity_start) * local_p;
                    let start_frame_vis = (*visible_start * total as f32).floor() as u32;
                    let vid_frame = local_frame.saturating_sub(start_frame_vis);
                    let frame_slice = video.frame_at(vid_frame);
                    blit_rgba_slice(
                        out_rgba,
                        self.width,
                        self.height,
                        frame_slice,
                        video.width,
                        video.height,
                        *rect,
                        *fit,
                        opacity,
                        *grayscale,
                        *contrast,
                        zoom,
                    );
                    if let Some(bc) = border_color {
                        if *border_width > 0.1 {
                            draw_solid_rect_into_rgba(
                                out_rgba,
                                self.width,
                                self.height,
                                *rect,
                                Rgba::new(0, 0, 0, 0),
                                Some(*bc),
                                *border_width,
                            );
                        }
                    }
                }
                CompiledLayer::DynamicText {
                    compiled,
                    typewriter_start,
                    typewriter_end,
                    show_cursor,
                    corrupt_at,
                    corrupt_text,
                    strike_original,
                    visible_start,
                    visible_end,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let is_corrupted = corrupt_at.map(|at| progress >= at).unwrap_or(false);

                    let visible_chars = if let Some(tw_s) = typewriter_start {
                        if progress <= *tw_s {
                            Some(0)
                        } else if progress >= *typewriter_end {
                            None
                        } else {
                            let frac = (progress - *tw_s) / (*typewriter_end - *tw_s).max(0.001);
                            Some(((compiled.total_chars as f32) * frac).ceil() as usize)
                        }
                    } else {
                        None
                    };

                    if is_corrupted {
                        if *strike_original {
                            // Keep original text slightly dimmed + blood-red strikethrough + corrupted replacement
                            blit_compiled_text(
                                out_rgba,
                                self.width,
                                self.height,
                                compiled,
                                None,
                                Some(Rgba::new(150, 150, 150, 190)),
                                0,
                                0,
                            );
                            for lr in &compiled.line_rects {
                                fill_rect_rgba(
                                    out_rgba,
                                    self.width,
                                    self.height,
                                    lr.x - 4,
                                    lr.y + lr.h / 2 - 2,
                                    lr.w + 8,
                                    4,
                                    Rgba::BLOOD_RED,
                                );
                            }
                        }
                        if let Some(ct) = corrupt_text {
                            let jitter_x = ((xorshift64(seed ^ global_frame as u64) % 5) as i32) - 2;
                            let jitter_y =
                                ((xorshift64(seed ^ (global_frame as u64 + 77)) % 3) as i32) - 1;
                            blit_compiled_text(
                                out_rgba,
                                self.width,
                                self.height,
                                ct,
                                None,
                                None,
                                jitter_x,
                                jitter_y,
                            );
                        }
                    } else {
                        blit_compiled_text(
                            out_rgba,
                            self.width,
                            self.height,
                            compiled,
                            visible_chars,
                            None,
                            0,
                            0,
                        );
                        // Blinking phosphor block cursor during typewriter reveal
                        if *show_cursor && (global_frame / (fps.max(2) / 4).max(1)) % 2 == 0 {
                            let idx = visible_chars
                                .unwrap_or(compiled.total_chars)
                                .min(compiled.cursor_after_char.len().saturating_sub(1));
                            let cp = compiled.cursor_after_char[idx];
                            fill_rect_rgba(
                                out_rgba,
                                self.width,
                                self.height,
                                cp.x + 2,
                                cp.y + 4,
                                (cp.height / 3).max(6),
                                (cp.height - 6).max(12),
                                compiled.color,
                            );
                        }
                    }
                }
                CompiledLayer::MarqueeText {
                    compiled,
                    cycle_width,
                    speed_px_per_sec,
                } => {
                    let t_sec = local_frame as f32 / fps.max(1) as f32;
                    let shift = ((t_sec * speed_px_per_sec) as i32).rem_euclid((*cycle_width).max(1));
                    let x0 = -shift;
                    blit_compiled_text(out_rgba, self.width, self.height, compiled, None, None, x0, 0);
                    blit_compiled_text(
                        out_rgba,
                        self.width,
                        self.height,
                        compiled,
                        None,
                        None,
                        x0 + *cycle_width,
                        0,
                    );
                }
                CompiledLayer::DynamicWaveform {
                    rect,
                    color,
                    glow_color,
                    strands,
                    amplitude,
                    frequency,
                } => {
                    draw_glowing_waveform(
                        out_rgba,
                        self.width,
                        self.height,
                        *rect,
                        *color,
                        *glow_color,
                        *strands,
                        *amplitude,
                        *frequency,
                        local_frame as f32 / fps.max(1) as f32,
                    );
                }
                CompiledLayer::TimecodeHud {
                    camera_label,
                    date_label,
                    start_seconds,
                    mode,
                    color,
                } => {
                    let elapsed_sec = (local_frame / fps.max(1)) as i64;
                    let sub_frame = local_frame % fps.max(1);
                    let time_str = match mode {
                        TimecodeMode::Normal => {
                            format_hms((start_seconds + elapsed_sec).rem_euclid(86400), sub_frame)
                        }
                        TimecodeMode::Freeze => {
                            let frozen = if elapsed_sec < 2 {
                                start_seconds + elapsed_sec
                            } else {
                                start_seconds + 2
                            };
                            format_hms(frozen.rem_euclid(86400), 0)
                        }
                        TimecodeMode::Rewind => {
                            let cur = if progress < 0.35 {
                                start_seconds + elapsed_sec
                            } else {
                                start_seconds + 1 - (elapsed_sec * 3)
                            };
                            format_hms(cur.rem_euclid(86400), sub_frame)
                        }
                        TimecodeMode::Corrupt => {
                            let r = xorshift64(seed ^ global_frame as u64);
                            if (r & 3) == 0 {
                                "??:??:??:??".to_string()
                            } else {
                                format!(
                                    "{:02}:{:02}:{:02}:{:02}",
                                    (r % 99),
                                    ((r >> 8) % 99),
                                    ((r >> 16) % 99),
                                    sub_frame
                                )
                            }
                        }
                    };

                    let margin_x = (self.width as f32 * 0.045) as i32;
                    let margin_y = (self.height as f32 * 0.045) as i32;
                    let bottom_y = (self.height as f32 * 0.90) as i32;

                    // Blinking red REC indicator
                    if (global_frame / (fps / 2).max(1)) % 2 == 0 {
                        let dot = (self.height as f32 * 0.018).max(8.0) as i32;
                        fill_rect_rgba(
                            out_rgba,
                            self.width,
                            self.height,
                            margin_x,
                            margin_y + 4,
                            dot,
                            dot,
                            Rgba::BLOOD_RED,
                        );
                    }
                    self.hud_atlas.draw_string(
                        out_rgba,
                        self.width,
                        self.height,
                        margin_x + (self.height as f32 * 0.032) as i32,
                        margin_y,
                        &format!("REC  {camera_label}"),
                        *color,
                    );
                    self.hud_atlas.draw_string(
                        out_rgba,
                        self.width,
                        self.height,
                        margin_x,
                        bottom_y,
                        &format!("{date_label}  {time_str}"),
                        *color,
                    );
                }
                CompiledLayer::ProceduralNoise {
                    rect,
                    opacity,
                    monochrome,
                } => {
                    draw_procedural_noise(
                        out_rgba,
                        self.width,
                        self.height,
                        *rect,
                        *opacity,
                        *monochrome,
                        seed ^ (global_frame as u64).wrapping_mul(0xD1B5_4A32_D192_ED03),
                    );
                }
            }
        }

        // 3. Optional clip entry transition (first 3-5 frames)
        if let Some(tr) = clip.resolved.clip.transition_in {
            match tr {
                Transition::StaticFlash if local_frame < 3 => {
                    draw_procedural_noise(
                        out_rgba,
                        self.width,
                        self.height,
                        NormRect::FULL,
                        0.85,
                        true,
                        seed ^ (global_frame as u64).wrapping_mul(0x9E37_79B9),
                    );
                }
                Transition::BlackDip if local_frame < 4 => {
                    let mul = (local_frame as u32 + 1) * 64;
                    for px in out_rgba.chunks_exact_mut(4) {
                        px[0] = ((px[0] as u32 * mul) >> 8) as u8;
                        px[1] = ((px[1] as u32 * mul) >> 8) as u8;
                        px[2] = ((px[2] as u32 * mul) >> 8) as u8;
                    }
                }
                _ => {}
            }
        }
    }
}

fn format_hms(secs: i64, frame: u32) -> String {
    let h = (secs / 3600) % 24;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{h:02}:{m:02}:{s:02}:{frame:02}")
}

fn draw_solid_rect_into_rgba(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    rect: NormRect,
    color: Rgba,
    border_color: Option<Rgba>,
    border_width: f32,
) {
    let x = (rect.x * width as f32).round() as i32;
    let y = (rect.y * height as f32).round() as i32;
    let w = (rect.w * width as f32).round() as i32;
    let h = (rect.h * height as f32).round() as i32;
    fill_rect_rgba(rgba, width, height, x, y, w, h, color);

    if let Some(bc) = border_color {
        let bw = (border_width * (height as f32 / 720.0)).round().max(1.0) as i32;
        fill_rect_rgba(rgba, width, height, x, y, w, bw, bc);
        fill_rect_rgba(rgba, width, height, x, y + h - bw, w, bw, bc);
        fill_rect_rgba(rgba, width, height, x, y, bw, h, bc);
        fill_rect_rgba(rgba, width, height, x + w - bw, y, bw, h, bc);
    }
}

fn draw_color_bars(rgba: &mut [u8], width: u32, height: u32, rect: NormRect) {
    let x0 = (rect.x * width as f32).round() as i32;
    let y0 = (rect.y * height as f32).round() as i32;
    let w = (rect.w * width as f32).round() as i32;
    let h = (rect.h * height as f32).round() as i32;

    let top_bars = [
        Rgba::rgb(192, 192, 192), // White/Gray
        Rgba::rgb(192, 192, 0),   // Yellow
        Rgba::rgb(0, 192, 192),   // Cyan
        Rgba::rgb(0, 192, 0),     // Green
        Rgba::rgb(192, 0, 192),   // Magenta
        Rgba::rgb(192, 0, 0),     // Red
        Rgba::rgb(0, 0, 192),     // Blue
    ];
    let top_h = (h as f32 * 0.72) as i32;
    let mid_h = (h as f32 * 0.09) as i32;
    let bot_h = h - top_h - mid_h;

    for (i, c) in top_bars.iter().enumerate() {
        let bx0 = x0 + (w * i as i32) / 7;
        let bx1 = x0 + (w * (i as i32 + 1)) / 7;
        fill_rect_rgba(rgba, width, height, bx0, y0, bx1 - bx0, top_h, *c);
    }

    let mid_bars = [
        Rgba::rgb(0, 0, 192),
        Rgba::rgb(18, 18, 18),
        Rgba::rgb(192, 0, 192),
        Rgba::rgb(18, 18, 18),
        Rgba::rgb(0, 192, 192),
        Rgba::rgb(18, 18, 18),
        Rgba::rgb(192, 192, 192),
    ];
    for (i, c) in mid_bars.iter().enumerate() {
        let bx0 = x0 + (w * i as i32) / 7;
        let bx1 = x0 + (w * (i as i32 + 1)) / 7;
        fill_rect_rgba(rgba, width, height, bx0, y0 + top_h, bx1 - bx0, mid_h, *c);
    }

    let bot_bars = [
        Rgba::rgb(0, 33, 76),
        Rgba::rgb(235, 235, 235),
        Rgba::rgb(50, 0, 106),
        Rgba::rgb(18, 18, 18),
        Rgba::rgb(12, 12, 12),
        Rgba::rgb(26, 26, 26),
    ];
    for (i, c) in bot_bars.iter().enumerate() {
        let bx0 = x0 + (w * i as i32) / 6;
        let bx1 = x0 + (w * (i as i32 + 1)) / 6;
        fill_rect_rgba(
            rgba,
            width,
            height,
            bx0,
            y0 + top_h + mid_h,
            bx1 - bx0,
            bot_h,
            *c,
        );
    }
}

/// Renders an eerie procedural night-vision hallway CCTV scene with subtle camera zoom
/// and an optional approaching dark silhouette with faint pale eyes.
#[allow(clippy::too_many_arguments)]
fn draw_procedural_cctv_room(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    _rect: NormRect,
    progress: f32,
    entity_appear_at: Option<f32>,
    zoom_end: f32,
    global_frame: u32,
    seed: u64,
) {
    let Some(mut pm) = Pixmap::new(width, height) else {
        return;
    };
    let w = width as f32;
    let h = height as f32;
    let zoom = 1.0 + (zoom_end - 1.0) * progress;
    let tx = Transform::from_translate(-w * 0.5, -h * 0.5)
        .post_scale(zoom, zoom)
        .post_translate(w * 0.5, h * 0.5);

    // Fluorescent flicker factor
    let flick = if (xorshift64(seed ^ global_frame as u64) & 31) == 0 {
        0.55
    } else {
        1.0
    };

    // Dark greenish-gray night vision background
    pm.fill(Color::from_rgba8(12, 16, 14, 255));

    let mut paint = Paint::default();
    paint.anti_alias = true;

    // Far wall rectangle (vanishing room end)
    let fw = w * 0.30;
    let fh = h * 0.42;
    let fx = (w - fw) * 0.5;
    let fy = h * 0.25;

    // Left wall polygon
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 0.0);
    pb.line_to(fx, fy);
    pb.line_to(fx, fy + fh);
    pb.line_to(0.0, h);
    pb.close();
    if let Some(p) = pb.finish() {
        paint.set_color(Color::from_rgba8(
            (24.0 * flick) as u8,
            (31.0 * flick) as u8,
            (27.0 * flick) as u8,
            255,
        ));
        pm.fill_path(&p, &paint, FillRule::Winding, tx, None);
    }

    // Right wall polygon
    let mut pb = PathBuilder::new();
    pb.move_to(w, 0.0);
    pb.line_to(fx + fw, fy);
    pb.line_to(fx + fw, fy + fh);
    pb.line_to(w, h);
    pb.close();
    if let Some(p) = pb.finish() {
        paint.set_color(Color::from_rgba8(
            (20.0 * flick) as u8,
            (27.0 * flick) as u8,
            (23.0 * flick) as u8,
            255,
        ));
        pm.fill_path(&p, &paint, FillRule::Winding, tx, None);
    }

    // Floor polygon
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, h);
    pb.line_to(fx, fy + fh);
    pb.line_to(fx + fw, fy + fh);
    pb.line_to(w, h);
    pb.close();
    if let Some(p) = pb.finish() {
        paint.set_color(Color::from_rgba8(
            (28.0 * flick) as u8,
            (35.0 * flick) as u8,
            (30.0 * flick) as u8,
            255,
        ));
        pm.fill_path(&p, &paint, FillRule::Winding, tx, None);
    }

    // Ceiling dim fluorescent lamp strip (positioned cleanly below top CCTV HUD)
    if let Some(lamp) = Rect::from_xywh(w * 0.43, h * 0.145, w * 0.14, h * 0.026) {
        paint.set_color(Color::from_rgba8(
            (150.0 * flick) as u8,
            (175.0 * flick) as u8,
            (158.0 * flick) as u8,
            220,
        ));
        pm.fill_rect(lamp, &paint, tx, None);
    }

    // Perspective corridor wireframe lines (adds crisp CCTV architecture feel)
    let stroke = Stroke {
        width: 1.5,
        ..Default::default()
    };
    paint.set_color(Color::from_rgba8(48, 62, 54, 160));
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 0.0);
    pb.line_to(fx, fy);
    pb.move_to(w, 0.0);
    pb.line_to(fx + fw, fy);
    pb.move_to(0.0, h);
    pb.line_to(fx, fy + fh);
    pb.move_to(w, h);
    pb.line_to(fx + fw, fy + fh);
    pb.move_to(fx, fy);
    pb.line_to(fx + fw, fy);
    pb.line_to(fx + fw, fy + fh);
    pb.line_to(fx, fy + fh);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.stroke_path(&p, &paint, &stroke, tx, None);
    }

    // Dark open doorway at far end of corridor
    let dw = fw * 0.38;
    let dh = fh * 0.78;
    let dx = fx + (fw - dw) * 0.5;
    let dy = fy + fh - dh;
    if let Some(door) = Rect::from_xywh(dx, dy, dw, dh) {
        paint.set_color(Color::from_rgba8(3, 5, 4, 255));
        pm.fill_rect(door, &paint, tx, None);
    }

    // Optional eerie silhouette entity appearing in the doorway
    if let Some(appear_at) = entity_appear_at {
        if progress >= appear_at {
            let alpha_f = ((progress - appear_at) / 0.25).clamp(0.0, 1.0);
            let a = (alpha_f * 245.0) as u8;
            let cx = dx + dw * 0.5;
            let head_y = dy + dh * 0.26;
            let head_r = dw * 0.19;

            // Tall dark torso
            if let Some(body) = Rect::from_xywh(
                cx - dw * 0.24,
                head_y + head_r * 0.8,
                dw * 0.48,
                dh * 0.65,
            ) {
                paint.set_color(Color::from_rgba8(1, 2, 2, a));
                pm.fill_rect(body, &paint, tx, None);
            }
            // Head oval
            if let Some(head) = PathBuilder::from_circle(cx, head_y, head_r) {
                paint.set_color(Color::from_rgba8(2, 3, 3, a));
                pm.fill_path(&head, &paint, FillRule::Winding, tx, None);
            }
            // Two unsettling pale pinprick eyes
            let eye_a = (alpha_f * 230.0) as u8;
            paint.set_color(Color::from_rgba8(225, 245, 232, eye_a));
            let eye_dx = head_r * 0.36;
            if let Some(el) = PathBuilder::from_circle(cx - eye_dx, head_y - 1.0, 2.3) {
                pm.fill_path(&el, &paint, FillRule::Winding, tx, None);
            }
            if let Some(er) = PathBuilder::from_circle(cx + eye_dx, head_y - 1.0, 2.3) {
                pm.fill_path(&er, &paint, FillRule::Winding, tx, None);
            }
        }
    }

    // CCTV targeting crosshair reticle in center
    paint.set_color(Color::from_rgba8(120, 160, 130, 70));
    let mut pb = PathBuilder::new();
    let cx = w * 0.5;
    let cy = h * 0.5;
    pb.move_to(cx - 18.0, cy);
    pb.line_to(cx - 6.0, cy);
    pb.move_to(cx + 6.0, cy);
    pb.line_to(cx + 18.0, cy);
    pb.move_to(cx, cy - 18.0);
    pb.line_to(cx, cy - 6.0);
    pb.move_to(cx, cy + 6.0);
    pb.line_to(cx, cy + 18.0);
    if let Some(p) = pb.finish() {
        pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
    }

    rgba.copy_from_slice(pm.data());
}

/// Draws intertwined glowing multi-strand signal waveforms (inspired by minimalist noir-sketch horror).
#[allow(clippy::too_many_arguments)]
fn draw_glowing_waveform(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    rect: NormRect,
    color: Rgba,
    glow_color: Rgba,
    strands: u32,
    amplitude: f32,
    frequency: f32,
    t_sec: f32,
) {
    let rx = (rect.x * width as f32).round() as i32;
    let ry = (rect.y * height as f32).round() as i32;
    let rw = ((rect.w * width as f32).round() as u32).max(16);
    let rh = ((rect.h * height as f32).round() as u32).max(16);

    let Some(mut pm) = Pixmap::new(rw, rh) else {
        return;
    };
    let w = rw as f32;
    let h = rh as f32;
    let mid_y = h * 0.5;
    let max_amp = h * amplitude.clamp(0.05, 0.48);
    let steps = (rw / 4).clamp(48, 220) as usize;
    let scale = height as f32 / 720.0;

    let mut paint = Paint::default();
    paint.anti_alias = true;

    for s in 0..strands {
        let sf = s as f32;
        let phase = t_sec * (2.6 + sf * 0.9) + sf * 2.15;
        let freq = frequency * (0.85 + sf * 0.28);
        let strand_amp = max_amp * (1.0 - sf * 0.14);

        let mut pb = PathBuilder::new();
        for i in 0..=steps {
            let u = i as f32 / steps as f32;
            // Smooth Hann window taper so wave starts & ends gently at edges (clamp >= 0 to avoid NaN at u=1)
            let env = (std::f32::consts::PI * u).sin().max(0.0).powf(1.35);
            let y_off = (u * std::f32::consts::TAU * freq + phase).sin() * 0.68
                + (u * std::f32::consts::TAU * (freq * 1.93) - phase * 1.35).cos() * 0.32;
            let x = u * w;
            let y = mid_y + y_off * strand_amp * env;
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        let Some(path) = pb.finish() else {
            continue;
        };

        // 1. Wide soft outer bloom
        paint.set_color(Color::from_rgba8(glow_color.r, glow_color.g, glow_color.b, 38));
        let st_outer = Stroke {
            width: 14.0 * scale,
            line_cap: tiny_skia::LineCap::Round,
            line_join: tiny_skia::LineJoin::Round,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint, &st_outer, Transform::identity(), None);

        // 2. Medium halo
        paint.set_color(Color::from_rgba8(glow_color.r, glow_color.g, glow_color.b, 105));
        let st_mid = Stroke {
            width: 6.0 * scale,
            line_cap: tiny_skia::LineCap::Round,
            line_join: tiny_skia::LineJoin::Round,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint, &st_mid, Transform::identity(), None);

        // 3. Crisp bright core
        let core_r = color.r.saturating_add(35);
        let core_g = color.g.saturating_add(40);
        let core_b = color.b.saturating_add(40);
        paint.set_color(Color::from_rgba8(core_r, core_g, core_b, 240));
        let st_core = Stroke {
            width: 2.3 * scale,
            line_cap: tiny_skia::LineCap::Round,
            line_join: tiny_skia::LineJoin::Round,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint, &st_core, Transform::identity(), None);
    }

    // Additive-blend the glowing waveform pixmap onto destination RGBA
    let src = pm.data();
    let cw = width as i32;
    let ch = height as i32;
    for py in 0..rh as i32 {
        let dy = ry + py;
        if dy < 0 || dy >= ch {
            continue;
        }
        let drow = dy as usize * width as usize;
        let srow = py as usize * rw as usize;
        for px in 0..rw as i32 {
            let dx = rx + px;
            if dx < 0 || dx >= cw {
                continue;
            }
            let si = (srow + px as usize) * 4;
            if src[si + 3] == 0 {
                continue;
            }
            let di = (drow + dx as usize) * 4;
            rgba[di] = rgba[di].saturating_add(src[si]);
            rgba[di + 1] = rgba[di + 1].saturating_add(src[si + 1]);
            rgba[di + 2] = rgba[di + 2].saturating_add(src[si + 2]);
            rgba[di + 3] = 255;
        }
    }
}

fn draw_procedural_noise(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    rect: NormRect,
    opacity: f32,
    monochrome: bool,
    mut rng: u64,
) {
    let x0 = ((rect.x * width as f32).round() as i32).clamp(0, width as i32) as usize;
    let y0 = ((rect.y * height as f32).round() as i32).clamp(0, height as i32) as usize;
    let x1 = (((rect.x + rect.w) * width as f32).round() as i32).clamp(0, width as i32) as usize;
    let y1 = (((rect.y + rect.h) * height as f32).round() as i32).clamp(0, height as i32) as usize;
    let a = (opacity.clamp(0.0, 1.0) * 255.0) as u32;
    let inv = 255 - a;

    for y in y0..y1 {
        let row = y * width as usize;
        for x in x0..x1 {
            rng = xorshift64(rng);
            let idx = (row + x) * 4;
            let (nr, ng, nb) = if monochrome {
                let v = (rng & 0xFF) as u32;
                (v, v, v)
            } else {
                (
                    (rng & 0xFF) as u32,
                    ((rng >> 8) & 0xFF) as u32,
                    ((rng >> 16) & 0xFF) as u32,
                )
            };
            rgba[idx] = ((nr * a + rgba[idx] as u32 * inv) / 255) as u8;
            rgba[idx + 1] = ((ng * a + rgba[idx + 1] as u32 * inv) / 255) as u8;
            rgba[idx + 2] = ((nb * a + rgba[idx + 2] as u32 * inv) / 255) as u8;
            rgba[idx + 3] = 255;
        }
    }
}

/// Loads a raster image (PNG/JPEG/WebP) OR rasterizes an `.svg` vector file via `resvg`
/// at crisp target resolution (preserving vector sharpness even under zoom).
fn load_image_or_svg_rgba(
    path: &Path,
    target_w: u32,
    target_h: u32,
    canvas_w: u32,
    canvas_h: u32,
) -> Result<LoadedImage> {
    let is_svg = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("svg"))
        .unwrap_or(false);

    if is_svg {
        return load_svg_rgba(path, target_w, target_h);
    }

    let dyn_img = image::open(path)
        .with_context(|| format!("Failed opening image {}", path.display()))?;
    // Pre-downscale oversized photos once so per-frame zoom blitting stays ultra fast
    let max_w = canvas_w * 2;
    let max_h = canvas_h * 2;
    let resized = if dyn_img.width() > max_w || dyn_img.height() > max_h {
        dyn_img.resize(max_w, max_h, FilterType::Triangle)
    } else {
        dyn_img
    };
    let rgba = resized.to_rgba8();
    Ok(LoadedImage {
        width: rgba.width(),
        height: rgba.height(),
        rgba: Arc::new(rgba.into_raw()),
    })
}

fn load_svg_rgba(path: &Path, target_w: u32, target_h: u32) -> Result<LoadedImage> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed reading SVG file {}", path.display()))?;
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();

    let tree = resvg::usvg::Tree::from_data(&bytes, &opt)
        .with_context(|| format!("Failed parsing SVG {}", path.display()))?;
    let svg_size = tree.size();
    let src_w = svg_size.width().max(1.0);
    let src_h = svg_size.height().max(1.0);

    // Rasterize at 1.5x target bounding box (capped at 2048px) so Ken Burns zoom stays razor sharp
    let desired_w = ((target_w as f32 * 1.5).round() as u32).clamp(64, 2048);
    let desired_h = ((target_h as f32 * 1.5).round() as u32).clamp(64, 2048);
    let scale = (desired_w as f32 / src_w).min(desired_h as f32 / src_h).max(0.1);
    let out_w = ((src_w * scale).round() as u32).max(1);
    let out_h = ((src_h * scale).round() as u32).max(1);

    let mut pixmap = Pixmap::new(out_w, out_h)
        .with_context(|| format!("Failed allocating SVG pixmap {}x{}", out_w, out_h))?;
    let transform = Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // Un-premultiply tiny-skia premultiplied RGBA to straight RGBA for blit_image_rgba
    let mut raw = pixmap.take();
    for px in raw.chunks_exact_mut(4) {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = a as f32 / 255.0;
            px[0] = ((px[0] as f32 / af).min(255.0)) as u8;
            px[1] = ((px[1] as f32 / af).min(255.0)) as u8;
            px[2] = ((px[2] as f32 / af).min(255.0)) as u8;
        }
    }

    Ok(LoadedImage {
        width: out_w,
        height: out_h,
        rgba: Arc::new(raw),
    })
}

#[allow(clippy::too_many_arguments)]
fn blit_image_rgba(
    dst: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    img: &LoadedImage,
    rect: NormRect,
    fit: ImageFit,
    opacity: f32,
    grayscale: bool,
    contrast: f32,
    zoom: f32,
) {
    blit_rgba_slice(
        dst,
        canvas_w,
        canvas_h,
        &img.rgba,
        img.width,
        img.height,
        rect,
        fit,
        opacity,
        grayscale,
        contrast,
        zoom,
    );
}

#[allow(clippy::too_many_arguments)]
fn blit_rgba_slice(
    dst: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    rect: NormRect,
    fit: ImageFit,
    opacity: f32,
    grayscale: bool,
    contrast: f32,
    zoom: f32,
) {
    let rx = (rect.x * canvas_w as f32).round() as i32;
    let ry = (rect.y * canvas_h as f32).round() as i32;
    let rw = (rect.w * canvas_w as f32).round().max(1.0) as i32;
    let rh = (rect.h * canvas_h as f32).round().max(1.0) as i32;

    let src_aspect = src_w as f32 / src_h.max(1) as f32;
    let dst_aspect = rw as f32 / rh as f32;

    let base_scale = match fit {
        ImageFit::Cover => {
            if src_aspect > dst_aspect {
                src_h as f32 / rh as f32
            } else {
                src_w as f32 / rw as f32
            }
        }
        ImageFit::Contain => {
            if src_aspect > dst_aspect {
                src_w as f32 / rw as f32
            } else {
                src_h as f32 / rh as f32
            }
        }
    };
    let scale = base_scale / zoom.max(0.2);

    let x0 = rx.clamp(0, canvas_w as i32);
    let y0 = ry.clamp(0, canvas_h as i32);
    let x1 = (rx + rw).clamp(0, canvas_w as i32);
    let y1 = (ry + rh).clamp(0, canvas_h as i32);

    let cx_dst = rx as f32 + rw as f32 * 0.5;
    let cy_dst = ry as f32 + rh as f32 * 0.5;
    let cx_src = src_w as f32 * 0.5;
    let cy_src = src_h as f32 * 0.5;

    let op = opacity.clamp(0.0, 1.0);

    for py in y0..y1 {
        let sy = ((py as f32 - cy_dst) * scale + cy_src).floor() as i32;
        if sy < 0 || sy >= src_h as i32 {
            continue;
        }
        let srow = sy as usize * src_w as usize;
        let drow = py as usize * canvas_w as usize;
        for px in x0..x1 {
            let sx = ((px as f32 - cx_dst) * scale + cx_src).floor() as i32;
            if sx < 0 || sx >= src_w as i32 {
                continue;
            }
            let si = (srow + sx as usize) * 4;
            let di = (drow + px as usize) * 4;

            let mut r = src_rgba[si] as f32;
            let mut g = src_rgba[si + 1] as f32;
            let mut b = src_rgba[si + 2] as f32;
            let a = (src_rgba[si + 3] as f32 / 255.0) * op;

            if grayscale {
                let l = 0.299 * r + 0.587 * g + 0.114 * b;
                r = l;
                g = l;
                b = l;
            }
            if (contrast - 1.0).abs() > 0.01 {
                r = ((r - 128.0) * contrast + 128.0).clamp(0.0, 255.0);
                g = ((g - 128.0) * contrast + 128.0).clamp(0.0, 255.0);
                b = ((b - 128.0) * contrast + 128.0).clamp(0.0, 255.0);
            }

            let inv = 1.0 - a;
            dst[di] = (r * a + dst[di] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[di + 1] = (g * a + dst[di + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[di + 2] = (b * a + dst[di + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[di + 3] = 255;
        }
    }
}
