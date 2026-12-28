use crate::fx::xorshift64;
use crate::text::{
    blit_compiled_text, blit_compiled_text_clipped, fill_rect_rgba, fill_rect_rgba_clipped,
    CompiledText, HudGlyphAtlas, PixelRect, TextCompiler,
};
use crate::video::{load_video_frames, LoadedVideo};
use anyhow::{Context, Result};
use image::imageops::FilterType;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect,
    SpreadMode, Stroke, Transform,
};
use vstruc_core::{
    Camera2d, CursorStyle, ImageFit, Layer, NormRect, ResolvedClip, ResolvedTimeline, Rgba,
    TimecodeMode, Transition,
};

thread_local! {
    static VIRT_CAM_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Normalized viewport transform for razor-sharp static camera projection.
#[derive(Debug, Clone, Copy)]
struct ViewTransform {
    offset_x: f32,
    offset_y: f32,
    zoom: f32,
}

impl ViewTransform {
    const IDENTITY: Self = Self {
        offset_x: 0.0,
        offset_y: 0.0,
        zoom: 1.0,
    };

    fn from_camera(cx: f32, cy: f32, zoom: f32) -> Self {
        let z = zoom.max(1.0);
        let view_w = 1.0 / z;
        let view_h = 1.0 / z;
        let ox = (cx - view_w * 0.5).clamp(0.0, (1.0 - view_w).max(0.0));
        let oy = (cy - view_h * 0.5).clamp(0.0, (1.0 - view_h).max(0.0));
        Self {
            offset_x: ox,
            offset_y: oy,
            zoom: z,
        }
    }

    #[inline]
    fn rect(&self, r: NormRect) -> NormRect {
        NormRect::new(
            (r.x - self.offset_x) * self.zoom,
            (r.y - self.offset_y) * self.zoom,
            r.w * self.zoom,
            r.h * self.zoom,
        )
    }

    #[inline]
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (
            (x - self.offset_x) * self.zoom,
            (y - self.offset_y) * self.zoom,
        )
    }
}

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
        clip_rect: Option<PixelRect>,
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
        clip_rect: Option<PixelRect>,
        scroll_y_start_px: f32,
        scroll_y_end_px: f32,
    },
    DynamicRoundedRect {
        rect: NormRect,
        radius_px: f32,
        color: Rgba,
        gradient_end_color: Option<Rgba>,
        border_color: Option<Rgba>,
        border_width: f32,
        shadow_color: Option<Rgba>,
        shadow_blur_px: f32,
        shadow_offset_y: f32,
        clip_rect: Option<PixelRect>,
        scroll_y_start: f32,
        scroll_y_end: f32,
        visible_start: f32,
        visible_end: f32,
    },
    DynamicSvgInline {
        img: LoadedImage,
        rect: NormRect,
        opacity: f32,
        clip_rect: Option<PixelRect>,
        scroll_y_start: f32,
        scroll_y_end: f32,
        visible_start: f32,
        visible_end: f32,
    },
    DynamicProgressBar {
        rect: NormRect,
        track_color: Rgba,
        fill_color: Rgba,
        border_color: Option<Rgba>,
        radius_px: f32,
        progress_start: f32,
        progress_end: f32,
        clip_rect: Option<PixelRect>,
        scroll_y_start: f32,
        scroll_y_end: f32,
        visible_start: f32,
        visible_end: f32,
    },
    DynamicCursor {
        style: CursorStyle,
        start_x: f32,
        start_y: f32,
        end_x: f32,
        end_y: f32,
        move_start: f32,
        move_end: f32,
        click_at: Option<f32>,
        size_px: f32,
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
    DynamicScene3d {
        scene_idx: usize,
        rect: NormRect,
        opacity: f32,
        visible_start: f32,
        visible_end: f32,
    },
}

/// Pre-compiled clip: combines a cached static RGBA base buffer with dynamic per-frame overlays.
#[derive(Debug, Clone)]
pub struct CompiledClip {
    pub resolved: ResolvedClip,
    /// Virtual canvas dimensions (equals output WxH except for moving-camera supersampled clips).
    pub virt_width: u32,
    pub virt_height: u32,
    /// Present only for moving-camera transition clips; static camera clips project directly via ViewTransform.
    pub dynamic_camera: Option<Camera2d>,
    /// Pre-rasterized static base buffer (background + static rects + color bars + static text/images).
    pub static_base: Arc<Vec<u8>>,
    pub dynamic_layers: Vec<CompiledLayer>,
}

pub struct CompiledSceneBank {
    pub width: u32,
    pub height: u32,
    pub clips: Vec<CompiledClip>,
    pub hud_atlas: HudGlyphAtlas,
    #[cfg(feature = "render3d")]
    render3d: Option<std::sync::Mutex<vstruc_render3d::Render3dEngine>>,
    #[cfg(feature = "render3d")]
    scenes_3d: Vec<vstruc_render3d::PreparedScene>,
    quality_3d_override: Option<vstruc_core::Quality3dPreset>,
}

impl CompiledSceneBank {
    pub fn compile(resolved: &ResolvedTimeline, base_dir: &Path) -> Result<Self> {
        Self::compile_with_3d_quality(resolved, base_dir, None)
    }

    pub fn compile_with_3d_quality(
        resolved: &ResolvedTimeline,
        base_dir: &Path,
        quality_3d_override: Option<vstruc_core::Quality3dPreset>,
    ) -> Result<Self> {
        let width = resolved.timeline.spec.width;
        let height = resolved.timeline.spec.height;
        let mut text_compiler = TextCompiler::new(resolved.timeline.spec.fonts_dir.as_deref());
        let hud_size = (height as f32 * 0.036).clamp(14.0, 32.0);
        let hud_atlas = text_compiler.compile_hud_atlas(hud_size);

        let mut compiled_clips = Vec::with_capacity(resolved.clips.len());
        let mut svg_cache: HashMap<(u64, u32, u32), LoadedImage> = HashMap::new();
        let mut img_cache: HashMap<(std::path::PathBuf, u32, u32), LoadedImage> = HashMap::new();
        #[cfg(feature = "render3d")]
        let mut render3d_engine: Option<vstruc_render3d::Render3dEngine> = None;
        #[cfg(feature = "render3d")]
        let mut scenes_3d: Vec<vstruc_render3d::PreparedScene> = Vec::new();

        for rc in &resolved.clips {
            // Dual-track camera strategy:
            // - Static hold camera -> direct ViewTransform into output WxH (100% vector-sharp glyphs, 0 extra RAM)
            // - Moving pan/zoom camera -> supersampled virtual canvas (up to 1.5x) sampled smoothly per frame
            let (cw, ch, vt, dynamic_camera) = canvas(rc, width, height);
            let px_scale_1080 = (ch as f32 / 1080.0) * vt.zoom;
            let px_scale_720 = (ch as f32 / 720.0) * vt.zoom;

            let mut pixmap = Pixmap::new(cw, ch).context("Failed allocating clip pixmap")?;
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
                        let trect = vt.rect(*rect);
                        let tbw = *border_width * vt.zoom;
                        if !has_dynamic_below {
                            draw_solid_rect_into_rgba(
                                &mut base_rgba,
                                cw,
                                ch,
                                trect,
                                *color,
                                *border_color,
                                tbw,
                            );
                        } else {
                            dynamic_layers.push(CompiledLayer::DynamicSolidRect {
                                rect: trect,
                                color: *color,
                                border_color: *border_color,
                                border_width: tbw,
                            });
                        }
                    }
                    Layer::ColorBars { rect } => {
                        draw_color_bars(&mut base_rgba, cw, ch, vt.rect(*rect));
                    }
                    Layer::ProceduralCctvRoom {
                        rect,
                        entity_appear_at,
                        zoom_end,
                    } => {
                        has_dynamic_below = true;
                        dynamic_layers.push(CompiledLayer::DynamicCctvRoom {
                            rect: vt.rect(*rect),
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
                        clip_rect,
                    } => {
                        let trect = vt.rect(*rect);
                        if !rect_intersects_unit(trect) {
                            continue;
                        }
                        let tclip = clip_rect.map(|c| norm_to_pixel_rect(vt.rect(c), cw, ch));
                        let abs = if path.is_absolute() {
                            path.clone()
                        } else {
                            base_dir.join(path)
                        };
                        let target_w = ((trect.w * cw as f32).ceil() as u32).clamp(32, 2400);
                        let target_h = ((trect.h * ch as f32).ceil() as u32).clamp(32, 2400);
                        let cache_key = (abs.clone(), target_w, target_h);
                        let img = if let Some(cached) = img_cache.get(&cache_key) {
                            cached.clone()
                        } else {
                            let loaded = load_image_or_svg_rgba(&abs, target_w, target_h, cw, ch)?;
                            img_cache.insert(cache_key, loaded.clone());
                            loaded
                        };
                        let op_end = opacity_end.unwrap_or(*opacity);
                        let is_animated = (*zoom_start - *zoom_end).abs() > 0.002
                            || (*opacity - op_end).abs() > 0.002
                            || *visible_start > 0.001
                            || *visible_end < 0.999;
                        if !is_animated && !has_dynamic_below {
                            blit_rgba_slice_clipped(
                                &mut base_rgba,
                                cw,
                                ch,
                                &img.rgba,
                                img.width,
                                img.height,
                                trect,
                                *fit,
                                *opacity,
                                *grayscale,
                                *contrast,
                                *zoom_start,
                                tclip,
                            );
                        } else {
                            has_dynamic_below = true;
                            dynamic_layers.push(CompiledLayer::DynamicImage {
                                img,
                                rect: trect,
                                fit: *fit,
                                opacity_start: *opacity,
                                opacity_end: op_end,
                                grayscale: *grayscale,
                                contrast: *contrast,
                                zoom_start: *zoom_start,
                                zoom_end: *zoom_end,
                                visible_start: *visible_start,
                                visible_end: *visible_end,
                                clip_rect: tclip,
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
                        let trect = vt.rect(*rect);
                        let abs = if path.is_absolute() {
                            path.clone()
                        } else {
                            base_dir.join(path)
                        };
                        let target_w = ((trect.w * cw as f32).ceil() as u32).clamp(32, 2400);
                        let target_h = ((trect.h * ch as f32).ceil() as u32).clamp(32, 2400);
                        let video = load_video_frames(
                            &abs,
                            target_w,
                            target_h,
                            cw,
                            ch,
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
                            rect: trect,
                            fit: *fit,
                            opacity_start: *opacity,
                            opacity_end: opacity_end.unwrap_or(*opacity),
                            grayscale: *grayscale,
                            contrast: *contrast,
                            zoom_start: *zoom_start,
                            zoom_end: *zoom_end,
                            border_color: *border_color,
                            border_width: *border_width * vt.zoom,
                            visible_start: *visible_start,
                            visible_end: *visible_end,
                        });
                    }
                    Layer::TextBox {
                        reading_role: _,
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
                        clip_rect,
                        scroll_y_start,
                        scroll_y_end,
                        highlight_bg,
                    } => {
                        let trect = vt.rect(*rect);
                        let tclip = clip_rect.map(|c| norm_to_pixel_rect(vt.rect(c), cw, ch));
                        // Scale font size proportionally relative to 720p reference height & camera zoom
                        let scaled_fs = (*font_size * px_scale_720).max(8.0);
                        let scaled_glow = ((*glow_radius as f32) * px_scale_720).round() as u32;
                        let bx = trect.x * cw as f32;
                        let by = trect.y * ch as f32;
                        let bw = trect.w * cw as f32;
                        let bh = trect.h * ch as f32;

                        let mut compiled = TextCompiler::decorate_compiled_text(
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
                        compiled.highlight_bg = *highlight_bg;

                        let s0_px = *scroll_y_start * vt.zoom * ch as f32;
                        let s1_px = *scroll_y_end * vt.zoom * ch as f32;
                        let has_scroll_anim = (s0_px - s1_px).abs() > 0.5;
                        let is_static = typewriter.is_none()
                            && corrupt.is_none()
                            && !has_scroll_anim
                            && *visible_start <= 0.001
                            && *visible_end >= 0.999
                            && !has_dynamic_below;

                        if is_static {
                            blit_compiled_text_clipped(
                                &mut base_rgba,
                                cw,
                                ch,
                                &compiled,
                                None,
                                None,
                                0,
                                s0_px.round() as i32,
                                tclip,
                            );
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
                                    (6.0 * px_scale_720).round() as u32,
                                    *shadow_color,
                                    None,
                                )
                            });
                            has_dynamic_below = true;
                            dynamic_layers.push(CompiledLayer::DynamicText {
                                compiled,
                                typewriter_start: typewriter.as_ref().map(|t| t.start),
                                typewriter_end: typewriter.as_ref().map(|t| t.end).unwrap_or(1.0),
                                show_cursor: typewriter
                                    .as_ref()
                                    .map(|t| t.show_cursor)
                                    .unwrap_or(false),
                                corrupt_at: corrupt.as_ref().map(|c| c.at),
                                corrupt_text: corrupt_compiled,
                                strike_original: corrupt
                                    .as_ref()
                                    .map(|c| c.strike_original)
                                    .unwrap_or(false),
                                visible_start: *visible_start,
                                visible_end: *visible_end,
                                clip_rect: tclip,
                                scroll_y_start_px: s0_px,
                                scroll_y_end_px: s1_px,
                            });
                        }
                    }
                    Layer::RoundedRect {
                        rect,
                        radius_px,
                        color,
                        gradient_end_color,
                        border_color,
                        border_width,
                        shadow_color,
                        shadow_blur_px,
                        shadow_offset_y,
                        clip_rect,
                        scroll_y_start,
                        scroll_y_end,
                        visible_start,
                        visible_end,
                    } => {
                        let trect = vt.rect(*rect);
                        let tclip = clip_rect.map(|c| norm_to_pixel_rect(vt.rect(c), cw, ch));
                        let rad = (*radius_px * px_scale_1080).max(0.0);
                        let bw = (*border_width * px_scale_1080).max(0.0);
                        let sblur = (*shadow_blur_px * px_scale_1080).max(0.0);
                        let soff = *shadow_offset_y * px_scale_1080;
                        let s0 = *scroll_y_start * vt.zoom;
                        let s1 = *scroll_y_end * vt.zoom;
                        let is_static = (s0 - s1).abs() < 1e-4
                            && *visible_start <= 0.001
                            && *visible_end >= 0.999
                            && !has_dynamic_below;
                        if is_static {
                            let shifted = NormRect::new(trect.x, trect.y + s0, trect.w, trect.h);
                            if rect_intersects_unit(shifted) {
                                draw_rounded_rect_into_rgba(
                                    &mut base_rgba,
                                    cw,
                                    ch,
                                    shifted,
                                    rad,
                                    *color,
                                    *gradient_end_color,
                                    *border_color,
                                    bw,
                                    *shadow_color,
                                    sblur,
                                    soff,
                                    tclip,
                                );
                            }
                        } else {
                            has_dynamic_below = true;
                            dynamic_layers.push(CompiledLayer::DynamicRoundedRect {
                                rect: trect,
                                radius_px: rad,
                                color: *color,
                                gradient_end_color: *gradient_end_color,
                                border_color: *border_color,
                                border_width: bw,
                                shadow_color: *shadow_color,
                                shadow_blur_px: sblur,
                                shadow_offset_y: soff,
                                clip_rect: tclip,
                                scroll_y_start: s0,
                                scroll_y_end: s1,
                                visible_start: *visible_start,
                                visible_end: *visible_end,
                            });
                        }
                    }
                    Layer::SvgInline {
                        svg,
                        rect,
                        opacity,
                        clip_rect,
                        scroll_y_start,
                        scroll_y_end,
                        visible_start,
                        visible_end,
                    } => {
                        let trect = vt.rect(*rect);
                        let tclip = clip_rect.map(|c| norm_to_pixel_rect(vt.rect(c), cw, ch));
                        let s0 = *scroll_y_start * vt.zoom;
                        let s1 = *scroll_y_end * vt.zoom;
                        let shifted0 = NormRect::new(trect.x, trect.y + s0, trect.w, trect.h);
                        let shifted1 = NormRect::new(trect.x, trect.y + s1, trect.w, trect.h);
                        if !rect_intersects_unit(shifted0) && !rect_intersects_unit(shifted1) {
                            continue;
                        }
                        let target_w = ((trect.w * cw as f32).ceil() as u32).clamp(16, 2400);
                        let target_h = ((trect.h * ch as f32).ceil() as u32).clamp(16, 2400);
                        let mut hasher = std::collections::hash_map::DefaultHasher::new();
                        svg.hash(&mut hasher);
                        let key = (hasher.finish(), target_w, target_h);
                        let img = if let Some(cached) = svg_cache.get(&key) {
                            cached.clone()
                        } else {
                            let loaded = rasterize_svg_bytes(svg.as_bytes(), target_w, target_h)?;
                            svg_cache.insert(key, loaded.clone());
                            loaded
                        };
                        let is_static = (s0 - s1).abs() < 1e-4
                            && *visible_start <= 0.001
                            && *visible_end >= 0.999
                            && !has_dynamic_below;
                        if is_static {
                            blit_rgba_slice_clipped(
                                &mut base_rgba,
                                cw,
                                ch,
                                &img.rgba,
                                img.width,
                                img.height,
                                shifted0,
                                ImageFit::Contain,
                                *opacity,
                                false,
                                1.0,
                                1.0,
                                tclip,
                            );
                        } else {
                            has_dynamic_below = true;
                            dynamic_layers.push(CompiledLayer::DynamicSvgInline {
                                img,
                                rect: trect,
                                opacity: *opacity,
                                clip_rect: tclip,
                                scroll_y_start: s0,
                                scroll_y_end: s1,
                                visible_start: *visible_start,
                                visible_end: *visible_end,
                            });
                        }
                    }
                    Layer::ProgressBar {
                        rect,
                        track_color,
                        fill_color,
                        border_color,
                        radius_px,
                        progress_start,
                        progress_end,
                        clip_rect,
                        scroll_y_start,
                        scroll_y_end,
                        visible_start,
                        visible_end,
                    } => {
                        let trect = vt.rect(*rect);
                        let tclip = clip_rect.map(|c| norm_to_pixel_rect(vt.rect(c), cw, ch));
                        let rad = (*radius_px * px_scale_1080).max(0.0);
                        let s0 = *scroll_y_start * vt.zoom;
                        let s1 = *scroll_y_end * vt.zoom;
                        let is_static = (*progress_start - *progress_end).abs() < 1e-4
                            && (s0 - s1).abs() < 1e-4
                            && *visible_start <= 0.001
                            && *visible_end >= 0.999
                            && !has_dynamic_below;
                        if is_static {
                            let shifted = NormRect::new(trect.x, trect.y + s0, trect.w, trect.h);
                            draw_progress_bar_into_rgba(
                                &mut base_rgba,
                                cw,
                                ch,
                                shifted,
                                *track_color,
                                *fill_color,
                                *border_color,
                                rad,
                                *progress_start,
                                tclip,
                            );
                        } else {
                            has_dynamic_below = true;
                            dynamic_layers.push(CompiledLayer::DynamicProgressBar {
                                rect: trect,
                                track_color: *track_color,
                                fill_color: *fill_color,
                                border_color: *border_color,
                                radius_px: rad,
                                progress_start: *progress_start,
                                progress_end: *progress_end,
                                clip_rect: tclip,
                                scroll_y_start: s0,
                                scroll_y_end: s1,
                                visible_start: *visible_start,
                                visible_end: *visible_end,
                            });
                        }
                    }
                    Layer::Cursor {
                        style,
                        start_x,
                        start_y,
                        end_x,
                        end_y,
                        move_start,
                        move_end,
                        click_at,
                        size_px,
                        visible_start,
                        visible_end,
                    } => {
                        let (sx, sy) = vt.point(*start_x, *start_y);
                        let (ex, ey) = vt.point(*end_x, *end_y);
                        has_dynamic_below = true;
                        dynamic_layers.push(CompiledLayer::DynamicCursor {
                            style: *style,
                            start_x: sx,
                            start_y: sy,
                            end_x: ex,
                            end_y: ey,
                            move_start: *move_start,
                            move_end: *move_end,
                            click_at: *click_at,
                            size_px: (*size_px * px_scale_1080).max(12.0),
                            visible_start: *visible_start,
                            visible_end: *visible_end,
                        });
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
                        let scaled_fs = (*font_size * px_scale_720).max(12.0);
                        let scaled_glow = ((*glow_radius as f32) * px_scale_720).round() as u32;
                        let (_, ty) = vt.point(0.0, *y);
                        let by = (ty * ch as f32) - scaled_fs * 0.65;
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
                            .unwrap_or(cw as i32);
                        let cycle_width = (text_w + (cw as i32 / 10)).max(cw as i32);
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
                            speed_px_per_sec: *speed_px_per_sec * px_scale_720,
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
                            rect: vt.rect(*rect),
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
                            rect: vt.rect(*rect),
                            opacity: *opacity,
                            monochrome: *monochrome,
                        });
                    }
                    Layer::Scene3d {
                        rect,
                        opacity,
                        scene,
                        visible_start,
                        visible_end,
                    } => {
                        #[cfg(feature = "render3d")]
                        {
                            if render3d_engine.is_none() {
                                render3d_engine = Some(
                                    vstruc_render3d::Render3dEngine::new()
                                        .context("Failed initializing native GPU 3D engine")?,
                                );
                            }
                            let eng = render3d_engine.as_mut().expect("render3d initialized");
                            let prepared = eng
                                .prepare_scene(scene, base_dir)
                                .with_context(|| format!("Failed preparing 3D scene for clip '{}'", rc.clip.id))?;
                            let scene_idx = scenes_3d.len();
                            scenes_3d.push(prepared);
                            has_dynamic_below = true;
                            dynamic_layers.push(CompiledLayer::DynamicScene3d {
                                scene_idx,
                                rect: vt.rect(*rect),
                                opacity: *opacity,
                                visible_start: *visible_start,
                                visible_end: *visible_end,
                            });
                        }
                        #[cfg(not(feature = "render3d"))]
                        {
                            let _ = (rect, opacity, scene, visible_start, visible_end);
                            anyhow::bail!("Layer::Scene3d requires `vstruc-render` built with the `render3d` feature");
                        }
                    }
                }
            }

            compiled_clips.push(CompiledClip {
                resolved: rc.clone(),
                virt_width: cw,
                virt_height: ch,
                dynamic_camera,
                static_base: Arc::new(base_rgba),
                dynamic_layers,
            });
        }

        Ok(Self {
            width,
            height,
            clips: compiled_clips,
            hud_atlas,
            #[cfg(feature = "render3d")]
            render3d: render3d_engine.map(std::sync::Mutex::new),
            #[cfg(feature = "render3d")]
            scenes_3d,
            quality_3d_override,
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

        if let Some(cam) = &clip.dynamic_camera {
            let vw = clip.virt_width;
            let vh = clip.virt_height;
            let needed = (vw as usize) * (vh as usize) * 4;
            VIRT_CAM_BUF.with(|cell| {
                let mut vbuf = cell.borrow_mut();
                if vbuf.len() != needed {
                    vbuf.resize(needed, 0);
                }
                self.render_layers_into(
                    clip,
                    local_frame,
                    global_frame,
                    fps,
                    seed,
                    progress,
                    vw,
                    vh,
                    &mut vbuf,
                );
                sample_camera_bilinear(
                    &vbuf,
                    vw,
                    vh,
                    out_rgba,
                    self.width,
                    self.height,
                    cam,
                    cam.frame_progress(local_frame, total),
                );
            });
        } else {
            self.render_layers_into(
                clip,
                local_frame,
                global_frame,
                fps,
                seed,
                progress,
                self.width,
                self.height,
                out_rgba,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_layers_into(
        &self,
        clip: &CompiledClip,
        local_frame: u32,
        global_frame: u32,
        fps: u32,
        seed: u64,
        progress: f32,
        cw: u32,
        ch: u32,
        out_rgba: &mut [u8],
    ) {
        let total = clip.resolved.frame_count.max(1);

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
                        cw,
                        ch,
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
                        cw,
                        ch,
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
                    clip_rect,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let local_p = ((progress - *visible_start)
                        / (*visible_end - *visible_start).max(0.001))
                    .clamp(0.0, 1.0);
                    let zoom = zoom_start + (zoom_end - zoom_start) * local_p;
                    let opacity = opacity_start + (opacity_end - opacity_start) * local_p;
                    blit_rgba_slice_clipped(
                        out_rgba, cw, ch, &img.rgba, img.width, img.height, *rect, *fit, opacity,
                        *grayscale, *contrast, zoom, *clip_rect,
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
                        cw,
                        ch,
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
                                cw,
                                ch,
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
                    clip_rect,
                    scroll_y_start_px,
                    scroll_y_end_px,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let local_p = ((progress - *visible_start)
                        / (*visible_end - *visible_start).max(0.001))
                    .clamp(0.0, 1.0);
                    let scroll_y = (scroll_y_start_px
                        + (scroll_y_end_px - scroll_y_start_px) * ease_out_cubic(local_p))
                    .round() as i32;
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
                            blit_compiled_text_clipped(
                                out_rgba,
                                cw,
                                ch,
                                compiled,
                                None,
                                Some(Rgba::new(150, 150, 150, 190)),
                                0,
                                scroll_y,
                                *clip_rect,
                            );
                            for lr in &compiled.line_rects {
                                fill_rect_rgba_clipped(
                                    out_rgba,
                                    cw,
                                    ch,
                                    lr.x - 4,
                                    lr.y + scroll_y + lr.h / 2 - 2,
                                    lr.w + 8,
                                    4,
                                    Rgba::BLOOD_RED,
                                    *clip_rect,
                                );
                            }
                        }
                        if let Some(ct) = corrupt_text {
                            let jitter_x =
                                ((xorshift64(seed ^ global_frame as u64) % 5) as i32) - 2;
                            let jitter_y =
                                ((xorshift64(seed ^ (global_frame as u64 + 77)) % 3) as i32) - 1;
                            blit_compiled_text_clipped(
                                out_rgba,
                                cw,
                                ch,
                                ct,
                                None,
                                None,
                                jitter_x,
                                scroll_y + jitter_y,
                                *clip_rect,
                            );
                        }
                    } else {
                        blit_compiled_text_clipped(
                            out_rgba,
                            cw,
                            ch,
                            compiled,
                            visible_chars,
                            None,
                            0,
                            scroll_y,
                            *clip_rect,
                        );
                        // Blinking caret during typewriter reveal
                        if *show_cursor && (global_frame / (fps.max(2) / 4).max(1)) % 2 == 0 {
                            let idx = visible_chars
                                .unwrap_or(compiled.total_chars)
                                .min(compiled.cursor_after_char.len().saturating_sub(1));
                            let cp = compiled.cursor_after_char[idx];
                            fill_rect_rgba_clipped(
                                out_rgba,
                                cw,
                                ch,
                                cp.x + 2,
                                cp.y + scroll_y + 2,
                                (cp.height / 12).clamp(2, 4),
                                (cp.height - 2).max(12),
                                compiled.color,
                                *clip_rect,
                            );
                        }
                    }
                }
                CompiledLayer::DynamicRoundedRect {
                    rect,
                    radius_px,
                    color,
                    gradient_end_color,
                    border_color,
                    border_width,
                    shadow_color,
                    shadow_blur_px,
                    shadow_offset_y,
                    clip_rect,
                    scroll_y_start,
                    scroll_y_end,
                    visible_start,
                    visible_end,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let local_p = ((progress - *visible_start)
                        / (*visible_end - *visible_start).max(0.001))
                    .clamp(0.0, 1.0);
                    let sy =
                        scroll_y_start + (scroll_y_end - scroll_y_start) * ease_out_cubic(local_p);
                    let shifted = NormRect::new(rect.x, rect.y + sy, rect.w, rect.h);
                    draw_rounded_rect_into_rgba(
                        out_rgba,
                        cw,
                        ch,
                        shifted,
                        *radius_px,
                        *color,
                        *gradient_end_color,
                        *border_color,
                        *border_width,
                        *shadow_color,
                        *shadow_blur_px,
                        *shadow_offset_y,
                        *clip_rect,
                    );
                }
                CompiledLayer::DynamicSvgInline {
                    img,
                    rect,
                    opacity,
                    clip_rect,
                    scroll_y_start,
                    scroll_y_end,
                    visible_start,
                    visible_end,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let local_p = ((progress - *visible_start)
                        / (*visible_end - *visible_start).max(0.001))
                    .clamp(0.0, 1.0);
                    let sy =
                        scroll_y_start + (scroll_y_end - scroll_y_start) * ease_out_cubic(local_p);
                    let shifted = NormRect::new(rect.x, rect.y + sy, rect.w, rect.h);
                    blit_rgba_slice_clipped(
                        out_rgba,
                        cw,
                        ch,
                        &img.rgba,
                        img.width,
                        img.height,
                        shifted,
                        ImageFit::Contain,
                        *opacity,
                        false,
                        1.0,
                        1.0,
                        *clip_rect,
                    );
                }
                CompiledLayer::DynamicProgressBar {
                    rect,
                    track_color,
                    fill_color,
                    border_color,
                    radius_px,
                    progress_start,
                    progress_end,
                    clip_rect,
                    scroll_y_start,
                    scroll_y_end,
                    visible_start,
                    visible_end,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let local_p = ((progress - *visible_start)
                        / (*visible_end - *visible_start).max(0.001))
                    .clamp(0.0, 1.0);
                    let sy =
                        scroll_y_start + (scroll_y_end - scroll_y_start) * ease_out_cubic(local_p);
                    let val = progress_start + (progress_end - progress_start) * local_p;
                    let shifted = NormRect::new(rect.x, rect.y + sy, rect.w, rect.h);
                    draw_progress_bar_into_rgba(
                        out_rgba,
                        cw,
                        ch,
                        shifted,
                        *track_color,
                        *fill_color,
                        *border_color,
                        *radius_px,
                        val,
                        *clip_rect,
                    );
                }
                CompiledLayer::DynamicCursor {
                    style,
                    start_x,
                    start_y,
                    end_x,
                    end_y,
                    move_start,
                    move_end,
                    click_at,
                    size_px,
                    visible_start,
                    visible_end,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    let t = if progress <= *move_start {
                        0.0
                    } else if progress >= *move_end {
                        1.0
                    } else {
                        let u = (progress - *move_start) / (*move_end - *move_start).max(0.001);
                        ease_in_out_cubic(u)
                    };
                    // Subtle human wrist curvature along a gentle quadratic Bézier arc when sweeping > 2.5%
                    let dx = end_x - start_x;
                    let dy = end_y - start_y;
                    let dist = dx.hypot(dy);
                    let (cx, cy) = if dist > 0.025 {
                        let bend = (dist * 0.075).clamp(0.0, 0.036);
                        let nx = -dy / dist;
                        let ny = dx / dist;
                        let arc = 4.0 * t * (1.0 - t) * bend;
                        (start_x + dx * t + nx * arc, start_y + dy * t + ny * arc)
                    } else {
                        (start_x + dx * t, start_y + dy * t)
                    };
                    let click_phase = click_at.and_then(|ca| {
                        let dt = progress - ca;
                        if (0.0..=0.14).contains(&dt) {
                            Some(dt / 0.14)
                        } else {
                            None
                        }
                    });
                    draw_cursor_into_rgba(
                        out_rgba,
                        cw,
                        ch,
                        *style,
                        cx * cw as f32,
                        cy * ch as f32,
                        *size_px,
                        click_phase,
                    );
                }
                CompiledLayer::MarqueeText {
                    compiled,
                    cycle_width,
                    speed_px_per_sec,
                } => {
                    let t_sec = local_frame as f32 / fps.max(1) as f32;
                    let shift =
                        ((t_sec * speed_px_per_sec) as i32).rem_euclid((*cycle_width).max(1));
                    let x0 = -shift;
                    blit_compiled_text(out_rgba, cw, ch, compiled, None, None, x0, 0);
                    blit_compiled_text(
                        out_rgba,
                        cw,
                        ch,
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
                        cw,
                        ch,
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

                    let margin_x = (cw as f32 * 0.045) as i32;
                    let margin_y = (ch as f32 * 0.045) as i32;
                    let bottom_y = (ch as f32 * 0.90) as i32;

                    // Blinking red REC indicator
                    if !camera_label.is_empty() {
                        if (global_frame / (fps / 2).max(1)) % 2 == 0 {
                            let dot = (ch as f32 * 0.018).max(8.0) as i32;
                            fill_rect_rgba(
                                out_rgba,
                                cw,
                                ch,
                                margin_x,
                                margin_y + 4,
                                dot,
                                dot,
                                Rgba::BLOOD_RED,
                            );
                        }
                        self.hud_atlas.draw_string(
                            out_rgba,
                            cw,
                            ch,
                            margin_x + (ch as f32 * 0.032) as i32,
                            margin_y,
                            &format!("REC  {camera_label}"),
                            *color,
                        );
                    }
                    self.hud_atlas.draw_string(
                        out_rgba,
                        cw,
                        ch,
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
                        cw,
                        ch,
                        *rect,
                        *opacity,
                        *monochrome,
                        seed ^ (global_frame as u64).wrapping_mul(0xD1B5_4A32_D192_ED03),
                    );
                }
                CompiledLayer::DynamicScene3d {
                    scene_idx,
                    rect,
                    opacity,
                    visible_start,
                    visible_end,
                } => {
                    if progress < *visible_start || progress > *visible_end {
                        continue;
                    }
                    #[cfg(feature = "render3d")]
                    if let (Some(eng_mtx), Some(prepared)) =
                        (&self.render3d, self.scenes_3d.get(*scene_idx))
                    {
                        let local_p = ((progress - *visible_start)
                            / (*visible_end - *visible_start).max(0.001))
                        .clamp(0.0, 1.0);
                        let time_sec =
                            prepared.spec.time_offset_sec + local_frame as f32 / fps.max(1) as f32;
                        let is_full = rect.x.abs() < 1e-4
                            && rect.y.abs() < 1e-4
                            && (rect.w - 1.0).abs() < 1e-4
                            && (rect.h - 1.0).abs() < 1e-4;
                        let rw = ((rect.w * cw as f32).round() as u32).clamp(64, cw.max(64));
                        let rh = ((rect.h * ch as f32).round() as u32).clamp(64, ch.max(64));
                        let req = vstruc_render3d::FrameRenderRequest {
                            width: if is_full { cw } else { rw },
                            height: if is_full { ch } else { rh },
                            progress: local_p,
                            time_sec,
                            quality_override: self.quality_3d_override,
                        };
                        if let Ok(mut eng) = eng_mtx.lock() {
                            if let Ok(rgba3d) = eng.render_frame(prepared, req) {
                                if is_full
                                    && *opacity >= 0.999
                                    && rgba3d.len() == out_rgba.len()
                                {
                                    out_rgba.copy_from_slice(&rgba3d);
                                } else {
                                    blit_rgba_slice_clipped(
                                        out_rgba,
                                        cw,
                                        ch,
                                        &rgba3d,
                                        req.width,
                                        req.height,
                                        *rect,
                                        ImageFit::Cover,
                                        *opacity,
                                        false,
                                        1.0,
                                        1.0,
                                        None,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        // 3. Optional clip entry transition (first 3-5 frames)
        if let Some(tr) = clip.resolved.clip.transition_in {
            match tr {
                Transition::StaticFlash if local_frame < 3 => {
                    draw_procedural_noise(
                        out_rgba,
                        cw,
                        ch,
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
            if let Some(body) =
                Rect::from_xywh(cx - dw * 0.24, head_y + head_r * 0.8, dw * 0.48, dh * 0.65)
            {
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
        paint.set_color(Color::from_rgba8(
            glow_color.r,
            glow_color.g,
            glow_color.b,
            38,
        ));
        let st_outer = Stroke {
            width: 14.0 * scale,
            line_cap: tiny_skia::LineCap::Round,
            line_join: tiny_skia::LineJoin::Round,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint, &st_outer, Transform::identity(), None);

        // 2. Medium halo
        paint.set_color(Color::from_rgba8(
            glow_color.r,
            glow_color.g,
            glow_color.b,
            105,
        ));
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

    let dyn_img =
        image::open(path).with_context(|| format!("Failed opening image {}", path.display()))?;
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
    let scale = (desired_w as f32 / src_w)
        .min(desired_h as f32 / src_h)
        .max(0.1);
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

#[inline]
fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

#[inline]
fn ease_in_out_cubic(t: f32) -> f32 {
    let p = t.clamp(0.0, 1.0);
    if p < 0.5 {
        4.0 * p * p * p
    } else {
        1.0 - (-2.0 * p + 2.0).powi(3) * 0.5
    }
}

#[inline]
fn rect_intersects_unit(r: NormRect) -> bool {
    r.w > 0.0 && r.h > 0.0 && r.x < 1.05 && r.y < 1.05 && (r.x + r.w) > -0.05 && (r.y + r.h) > -0.05
}

#[inline]
fn norm_to_pixel_rect(r: NormRect, cw: u32, ch: u32) -> PixelRect {
    PixelRect {
        x: (r.x * cw as f32).round() as i32,
        y: (r.y * ch as f32).round() as i32,
        w: (r.w * cw as f32).round().max(1.0) as i32,
        h: (r.h * ch as f32).round().max(1.0) as i32,
    }
}

fn rasterize_svg_bytes(bytes: &[u8], target_w: u32, target_h: u32) -> Result<LoadedImage> {
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_data(bytes, &opt).context("Failed parsing inline SVG")?;
    let svg_size = tree.size();
    let src_w = svg_size.width().max(1.0);
    let src_h = svg_size.height().max(1.0);
    let desired_w = ((target_w as f32 * 1.25).round() as u32).clamp(24, 2400);
    let desired_h = ((target_h as f32 * 1.25).round() as u32).clamp(24, 2400);
    let scale = (desired_w as f32 / src_w)
        .min(desired_h as f32 / src_h)
        .max(0.05);
    let out_w = ((src_w * scale).round() as u32).max(1);
    let out_h = ((src_h * scale).round() as u32).max(1);

    let mut pixmap = Pixmap::new(out_w, out_h).context("Failed allocating inline SVG pixmap")?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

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

fn build_rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    if w <= 0.5 || h <= 0.5 {
        return None;
    }
    let rad = r.clamp(0.0, (w * 0.5).min(h * 0.5));
    let mut pb = PathBuilder::new();
    if rad < 0.5 {
        pb.push_rect(Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    // Standard cubic Bezier quarter-circle kappa (~0.55228475)
    let k = rad * 0.55228475;
    let x1 = x + w;
    let y1 = y + h;
    pb.move_to(x + rad, y);
    pb.line_to(x1 - rad, y);
    pb.cubic_to(x1 - rad + k, y, x1, y + rad - k, x1, y + rad);
    pb.line_to(x1, y1 - rad);
    pb.cubic_to(x1, y1 - rad + k, x1 - rad + k, y1, x1 - rad, y1);
    pb.line_to(x + rad, y1);
    pb.cubic_to(x + rad - k, y1, x, y1 - rad + k, x, y1 - rad);
    pb.line_to(x, y + rad);
    pb.cubic_to(x, y + rad - k, x + rad - k, y, x + rad, y);
    pb.close();
    pb.finish()
}

/// Alpha-blends a premultiplied tiny-skia Pixmap into a straight-RGBA destination buffer with optional clipping.
#[allow(clippy::too_many_arguments)]
fn blend_pixmap_into_rgba(
    dst: &mut [u8],
    cw: u32,
    ch: u32,
    pm: &Pixmap,
    base_x: i32,
    base_y: i32,
    clip: Option<PixelRect>,
) {
    let (min_x, min_y, max_x, max_y) = match clip {
        Some(c) => (
            c.x.max(0),
            c.y.max(0),
            (c.x + c.w).min(cw as i32),
            (c.y + c.h).min(ch as i32),
        ),
        None => (0, 0, cw as i32, ch as i32),
    };
    let pw = pm.width() as i32;
    let ph = pm.height() as i32;
    if base_x >= max_x || base_y >= max_y || base_x + pw <= min_x || base_y + ph <= min_y {
        return;
    }
    let sx0 = 0.max(min_x - base_x);
    let sy0 = 0.max(min_y - base_y);
    let sx1 = pw.min(max_x - base_x);
    let sy1 = ph.min(max_y - base_y);
    let src = pm.data();

    for sy in sy0..sy1 {
        let dy = (base_y + sy) as usize;
        let drow = dy * cw as usize;
        let srow = sy as usize * pw as usize;
        for sx in sx0..sx1 {
            let si = (srow + sx as usize) * 4;
            let sa = src[si + 3] as u32;
            if sa == 0 {
                continue;
            }
            let di = (drow + (base_x + sx) as usize) * 4;
            if sa == 255 {
                dst[di] = src[si];
                dst[di + 1] = src[si + 1];
                dst[di + 2] = src[si + 2];
                dst[di + 3] = 255;
            } else {
                // src is premultiplied: out = src_premul + dst * (1 - sa)
                let inv = 255 - sa;
                dst[di] = (src[si] as u32 + ((dst[di] as u32 * inv) / 255)).min(255) as u8;
                dst[di + 1] =
                    (src[si + 1] as u32 + ((dst[di + 1] as u32 * inv) / 255)).min(255) as u8;
                dst[di + 2] =
                    (src[si + 2] as u32 + ((dst[di + 2] as u32 * inv) / 255)).min(255) as u8;
                dst[di + 3] = 255;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rounded_rect_into_rgba(
    dst: &mut [u8],
    cw: u32,
    ch: u32,
    rect: NormRect,
    radius_px: f32,
    color: Rgba,
    gradient_end_color: Option<Rgba>,
    border_color: Option<Rgba>,
    border_width: f32,
    shadow_color: Option<Rgba>,
    shadow_blur_px: f32,
    shadow_offset_y: f32,
    clip: Option<PixelRect>,
) {
    let rx = rect.x * cw as f32;
    let ry = rect.y * ch as f32;
    let rw = (rect.w * cw as f32).max(1.0);
    let rh = (rect.h * ch as f32).max(1.0);

    let pad_blur = if shadow_color.is_some() {
        (shadow_blur_px.ceil() as i32).clamp(0, 28)
    } else {
        0
    };
    let pad_border = border_width.ceil() as i32 + 2;
    let pad = pad_blur + pad_border + shadow_offset_y.abs().ceil() as i32;

    let bx = rx.floor() as i32 - pad;
    let by = ry.floor() as i32 - pad;
    let bw = (rw.ceil() as i32 + pad * 2).clamp(2, (cw as i32 * 2).max(4096)) as u32;
    let bh = (rh.ceil() as i32 + pad * 2).clamp(2, (ch as i32 * 2).max(4096)) as u32;

    // Early cull if completely offscreen or outside clip
    if bx >= cw as i32 || by >= ch as i32 || bx + bw as i32 <= 0 || by + bh as i32 <= 0 {
        return;
    }

    let Some(mut pm) = Pixmap::new(bw, bh) else {
        return;
    };
    let lx = rx - bx as f32;
    let ly = ry - by as f32;

    // 1. Optional multi-ring soft drop shadow (6 smooth quadratic rings)
    if let Some(sc) = shadow_color {
        if sc.a > 0 && shadow_blur_px > 0.5 {
            let rings = 6usize;
            for r_i in 0..rings {
                let frac = (r_i + 1) as f32 / rings as f32;
                let expand = shadow_blur_px * frac;
                let falloff = (1.0 - frac * 0.80).powi(2);
                let ring_a = ((sc.a as f32) * falloff * 1.45 / rings as f32)
                    .round()
                    .clamp(1.0, 255.0) as u8;
                if let Some(sp) = build_rounded_rect_path(
                    lx - expand * 0.52,
                    ly + shadow_offset_y - expand * 0.34,
                    rw + expand * 1.04,
                    rh + expand * 0.92,
                    radius_px + expand * 0.48,
                ) {
                    let mut p = Paint::default();
                    p.anti_alias = true;
                    p.set_color_rgba8(sc.r, sc.g, sc.b, ring_a);
                    pm.fill_path(&sp, &p, FillRule::Winding, Transform::identity(), None);
                }
            }
        }
    }

    // 2. Main rounded rect body (solid or vertical linear gradient)
    if color.a > 0 || gradient_end_color.map(|g| g.a > 0).unwrap_or(false) {
        if let Some(path) = build_rounded_rect_path(lx, ly, rw, rh, radius_px) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            if let Some(end_c) = gradient_end_color {
                if let Some(grad) = LinearGradient::new(
                    Point::from_xy(lx, ly),
                    Point::from_xy(lx, ly + rh),
                    vec![
                        GradientStop::new(
                            0.0,
                            Color::from_rgba8(color.r, color.g, color.b, color.a),
                        ),
                        GradientStop::new(
                            1.0,
                            Color::from_rgba8(end_c.r, end_c.g, end_c.b, end_c.a),
                        ),
                    ],
                    SpreadMode::Pad,
                    Transform::identity(),
                ) {
                    paint.shader = grad;
                } else {
                    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
                }
            } else {
                paint.set_color_rgba8(color.r, color.g, color.b, color.a);
            }
            pm.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // 3. Optional crisp stroke border
    if let Some(bc) = border_color {
        if border_width > 0.1 && bc.a > 0 {
            let inset = border_width * 0.5;
            if let Some(path) = build_rounded_rect_path(
                lx + inset,
                ly + inset,
                (rw - border_width).max(1.0),
                (rh - border_width).max(1.0),
                (radius_px - inset).max(0.0),
            ) {
                let mut paint = Paint::default();
                paint.anti_alias = true;
                paint.set_color_rgba8(bc.r, bc.g, bc.b, bc.a);
                let stroke = Stroke {
                    width: border_width,
                    ..Stroke::default()
                };
                pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
    }

    blend_pixmap_into_rgba(dst, cw, ch, &pm, bx, by, clip);
}

#[allow(clippy::too_many_arguments)]
fn draw_progress_bar_into_rgba(
    dst: &mut [u8],
    cw: u32,
    ch: u32,
    rect: NormRect,
    track_color: Rgba,
    fill_color: Rgba,
    border_color: Option<Rgba>,
    radius_px: f32,
    progress: f32,
    clip: Option<PixelRect>,
) {
    draw_rounded_rect_into_rgba(
        dst,
        cw,
        ch,
        rect,
        radius_px,
        track_color,
        None,
        border_color,
        if border_color.is_some() { 1.2 } else { 0.0 },
        None,
        0.0,
        0.0,
        clip,
    );
    let p = progress.clamp(0.0, 1.0);
    if p > 0.005 {
        let fill_rect = NormRect::new(rect.x, rect.y, rect.w * p, rect.h);
        draw_rounded_rect_into_rgba(
            dst, cw, ch, fill_rect, radius_px, fill_color, None, None, 0.0, None, 0.0, 0.0, clip,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cursor_into_rgba(
    dst: &mut [u8],
    cw: u32,
    ch: u32,
    style: CursorStyle,
    tip_x: f32,
    tip_y: f32,
    size_px: f32,
    click_phase: Option<f32>,
) {
    let press_scale = if let Some(cp) = click_phase {
        if cp < 0.45 {
            0.88
        } else {
            1.0
        }
    } else {
        1.0
    };
    let s = (size_px * press_scale).clamp(12.0, 128.0);
    let pad = (s * 0.9).ceil() as i32;
    let bx = tip_x.floor() as i32 - pad;
    let by = tip_y.floor() as i32 - pad;
    let bw = (s.ceil() as i32 + pad * 2).max(16) as u32;
    let bh = (s.ceil() as i32 + pad * 2).max(16) as u32;
    let Some(mut pm) = Pixmap::new(bw, bh) else {
        return;
    };
    let ox = tip_x - bx as f32;
    let oy = tip_y - by as f32;

    // Optional subtle click ring ripple
    if let Some(cp) = click_phase {
        let ring_r = 4.0 + cp * s * 0.65;
        let alpha = ((1.0 - cp) * 145.0).round().clamp(0.0, 255.0) as u8;
        if let Some(circle) = PathBuilder::from_circle(ox, oy, ring_r) {
            let mut p = Paint::default();
            p.anti_alias = true;
            p.set_color_rgba8(66, 138, 245, alpha);
            let st = Stroke {
                width: 2.0,
                ..Stroke::default()
            };
            pm.stroke_path(&circle, &p, &st, Transform::identity(), None);
        }
    }

    match style {
        CursorStyle::Arrow => {
            // Classic crisp Windows XP arrow polygon
            let pts = [
                (0.00, 0.00),
                (0.00, 0.92),
                (0.24, 0.70),
                (0.40, 1.00),
                (0.53, 0.94),
                (0.37, 0.64),
                (0.68, 0.64),
            ];
            let mut pb = PathBuilder::new();
            pb.move_to(ox + pts[0].0 * s, oy + pts[0].1 * s);
            for &(px, py) in &pts[1..] {
                pb.line_to(ox + px * s, oy + py * s);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                // Soft drop shadow
                let mut sp = Paint::default();
                sp.anti_alias = true;
                sp.set_color_rgba8(0, 0, 0, 72);
                pm.fill_path(
                    &path,
                    &sp,
                    FillRule::Winding,
                    Transform::from_translate(1.8, 2.2),
                    None,
                );
                // White fill
                let mut fp = Paint::default();
                fp.anti_alias = true;
                fp.set_color_rgba8(255, 255, 255, 255);
                pm.fill_path(&path, &fp, FillRule::Winding, Transform::identity(), None);
                // Crisp black outline
                let mut bp = Paint::default();
                bp.anti_alias = true;
                bp.set_color_rgba8(12, 12, 12, 255);
                let stroke = Stroke {
                    width: (s * 0.065).clamp(1.2, 2.6),
                    ..Stroke::default()
                };
                pm.stroke_path(&path, &bp, &stroke, Transform::identity(), None);
            }
        }
        CursorStyle::Hand => {
            // Classic Windows XP pointing hand cursor (hotspot at index fingertip (ox, oy))
            let pts = [
                (-0.07, 0.04),
                (0.00, -0.02),
                (0.08, 0.04),
                (0.08, 0.36),
                (0.16, 0.33),
                (0.23, 0.38),
                (0.23, 0.44),
                (0.31, 0.37),
                (0.38, 0.42),
                (0.38, 0.48),
                (0.45, 0.43),
                (0.51, 0.49),
                (0.51, 0.72),
                (0.41, 0.90),
                (0.35, 1.00),
                (-0.02, 1.00),
                (-0.08, 0.88),
                (-0.26, 0.67),
                (-0.34, 0.56),
                (-0.27, 0.48),
                (-0.18, 0.50),
                (-0.07, 0.60),
            ];
            let mut pb = PathBuilder::new();
            pb.move_to(ox + pts[0].0 * s, oy + pts[0].1 * s);
            for &(px, py) in &pts[1..] {
                pb.line_to(ox + px * s, oy + py * s);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let mut sp = Paint::default();
                sp.anti_alias = true;
                sp.set_color_rgba8(0, 0, 0, 72);
                pm.fill_path(
                    &path,
                    &sp,
                    FillRule::Winding,
                    Transform::from_translate(1.8, 2.2),
                    None,
                );
                let mut fp = Paint::default();
                fp.anti_alias = true;
                fp.set_color_rgba8(255, 255, 255, 255);
                pm.fill_path(&path, &fp, FillRule::Winding, Transform::identity(), None);
                let mut bp = Paint::default();
                bp.anti_alias = true;
                bp.set_color_rgba8(14, 14, 14, 255);
                let stroke = Stroke {
                    width: (s * 0.062).clamp(1.2, 2.4),
                    ..Stroke::default()
                };
                pm.stroke_path(&path, &bp, &stroke, Transform::identity(), None);

                // Inner finger-separation crease lines
                let mut creases = PathBuilder::new();
                for (fx, fy0, fy1) in [(0.10, 0.55, 0.76), (0.23, 0.55, 0.76), (0.36, 0.56, 0.76)] {
                    creases.move_to(ox + fx * s, oy + fy0 * s);
                    creases.line_to(ox + fx * s, oy + fy1 * s);
                }
                if let Some(cpath) = creases.finish() {
                    let cstroke = Stroke {
                        width: (s * 0.048).clamp(1.0, 1.9),
                        ..Stroke::default()
                    };
                    pm.stroke_path(&cpath, &bp, &cstroke, Transform::identity(), None);
                }
            }
        }
        CursorStyle::Wait => {
            // Classic Windows XP "AppStarting" cursor: white arrow + miniature blue-glass hourglass beside it
            let pts = [
                (0.00, 0.00),
                (0.00, 0.86),
                (0.22, 0.65),
                (0.37, 0.94),
                (0.49, 0.88),
                (0.34, 0.60),
                (0.63, 0.60),
            ];
            let mut pb = PathBuilder::new();
            pb.move_to(ox + pts[0].0 * s, oy + pts[0].1 * s);
            for &(px, py) in &pts[1..] {
                pb.line_to(ox + px * s, oy + py * s);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                let mut sp = Paint::default();
                sp.anti_alias = true;
                sp.set_color_rgba8(0, 0, 0, 70);
                pm.fill_path(
                    &path,
                    &sp,
                    FillRule::Winding,
                    Transform::from_translate(1.8, 2.2),
                    None,
                );
                let mut fp = Paint::default();
                fp.anti_alias = true;
                fp.set_color_rgba8(255, 255, 255, 255);
                pm.fill_path(&path, &fp, FillRule::Winding, Transform::identity(), None);
                let mut bp = Paint::default();
                bp.anti_alias = true;
                bp.set_color_rgba8(14, 14, 14, 255);
                let stroke = Stroke {
                    width: (s * 0.06).clamp(1.2, 2.4),
                    ..Stroke::default()
                };
                pm.stroke_path(&path, &bp, &stroke, Transform::identity(), None);
            }
            // Miniature XP hourglass at (ox + 0.56*s, oy + 0.08*s)
            let hx = ox + 0.56 * s;
            let hy = oy + 0.06 * s;
            let hw = 0.34 * s;
            let hh = 0.48 * s;
            let mut glass = PathBuilder::new();
            glass.move_to(hx, hy + hh * 0.12);
            glass.line_to(hx + hw, hy + hh * 0.12);
            glass.line_to(hx + hw * 0.56, hy + hh * 0.50);
            glass.line_to(hx + hw, hy + hh * 0.88);
            glass.line_to(hx, hy + hh * 0.88);
            glass.line_to(hx + hw * 0.44, hy + hh * 0.50);
            glass.close();
            if let Some(gpath) = glass.finish() {
                let mut gp = Paint::default();
                gp.anti_alias = true;
                gp.set_color_rgba8(218, 238, 255, 245);
                pm.fill_path(&gpath, &gp, FillRule::Winding, Transform::identity(), None);
                let mut gstroke_p = Paint::default();
                gstroke_p.anti_alias = true;
                gstroke_p.set_color_rgba8(26, 74, 148, 255);
                let gst = Stroke {
                    width: (s * 0.052).clamp(1.1, 2.1),
                    ..Stroke::default()
                };
                pm.stroke_path(&gpath, &gstroke_p, &gst, Transform::identity(), None);
            }
            // Top & bottom wooden/blue caps + golden sand mound
            let mut caps = PathBuilder::new();
            caps.move_to(hx - hw * 0.08, hy + hh * 0.08);
            caps.line_to(hx + hw * 1.08, hy + hh * 0.08);
            caps.move_to(hx - hw * 0.08, hy + hh * 0.92);
            caps.line_to(hx + hw * 1.08, hy + hh * 0.92);
            if let Some(cpath) = caps.finish() {
                let mut cp = Paint::default();
                cp.anti_alias = true;
                cp.set_color_rgba8(24, 62, 128, 255);
                let cst = Stroke {
                    width: (s * 0.07).clamp(1.4, 2.8),
                    ..Stroke::default()
                };
                pm.stroke_path(&cpath, &cp, &cst, Transform::identity(), None);
            }
            let mut sand = PathBuilder::new();
            sand.move_to(hx + hw * 0.22, hy + hh * 0.84);
            sand.line_to(hx + hw * 0.50, hy + hh * 0.64);
            sand.line_to(hx + hw * 0.78, hy + hh * 0.84);
            sand.close();
            if let Some(spath) = sand.finish() {
                let mut sp = Paint::default();
                sp.anti_alias = true;
                sp.set_color_rgba8(224, 168, 56, 255);
                pm.fill_path(&spath, &sp, FillRule::Winding, Transform::identity(), None);
            }
        }
        CursorStyle::IBeam => {
            // Standard OS I-Beam hotspot is at the vertical center (ox, oy) so clicking
            // inside an input field centers the I-Beam and click ripple squarely on the text line.
            let mut pb = PathBuilder::new();
            let half_w = s * 0.18;
            let half_h = s * 0.42;
            pb.move_to(ox - half_w, oy - half_h);
            pb.line_to(ox + half_w, oy - half_h);
            pb.move_to(ox, oy - half_h);
            pb.line_to(ox, oy + half_h);
            pb.move_to(ox - half_w, oy + half_h);
            pb.line_to(ox + half_w, oy + half_h);
            if let Some(path) = pb.finish() {
                // High-contrast dual-stroke I-Beam (visible on both dark Gemini & bright XP surfaces)
                let mut halo = Paint::default();
                halo.anti_alias = true;
                halo.set_color_rgba8(245, 248, 255, 210);
                let halo_stroke = Stroke {
                    width: (s * 0.13).clamp(2.8, 4.8),
                    ..Stroke::default()
                };
                pm.stroke_path(&path, &halo, &halo_stroke, Transform::identity(), None);

                let mut p = Paint::default();
                p.anti_alias = true;
                p.set_color_rgba8(18, 20, 24, 255);
                let stroke = Stroke {
                    width: (s * 0.065).clamp(1.4, 2.5),
                    ..Stroke::default()
                };
                pm.stroke_path(&path, &p, &stroke, Transform::identity(), None);
            }
        }
    }

    blend_pixmap_into_rgba(dst, cw, ch, &pm, bx, by, None);
}

#[allow(clippy::too_many_arguments)]
fn blit_rgba_slice_clipped(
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
    clip: Option<PixelRect>,
) {
    let rx = (rect.x * canvas_w as f32).round() as i32;
    let ry = (rect.y * canvas_h as f32).round() as i32;
    let rw = (rect.w * canvas_w as f32).round().max(1.0) as i32;
    let rh = (rect.h * canvas_h as f32).round().max(1.0) as i32;

    let (min_x, min_y, max_x, max_y) = match clip {
        Some(c) => (
            c.x.max(0),
            c.y.max(0),
            (c.x + c.w).min(canvas_w as i32),
            (c.y + c.h).min(canvas_h as i32),
        ),
        None => (0, 0, canvas_w as i32, canvas_h as i32),
    };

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

    // A projected clip can be entirely outside a zoomed viewport.
    if min_x >= max_x || min_y >= max_y {
        return;
    }
    let x0 = rx.clamp(min_x, max_x);
    let y0 = ry.clamp(min_y, max_y);
    let x1 = (rx + rw).clamp(min_x, max_x);
    let y1 = (ry + rh).clamp(min_y, max_y);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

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
            let a = (src_rgba[si + 3] as f32 / 255.0) * op;
            if a <= 0.002 {
                continue;
            }
            let di = (drow + px as usize) * 4;
            let mut r = src_rgba[si] as f32;
            let mut g = src_rgba[si + 1] as f32;
            let mut b = src_rgba[si + 2] as f32;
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

/// Bilinearly samples a Camera2d viewport from a supersampled virtual canvas into `out_rgba`.
#[allow(clippy::too_many_arguments)]
fn sample_camera_bilinear(
    src: &[u8],
    sw: u32,
    sh: u32,
    dst: &mut [u8],
    dw: u32,
    dh: u32,
    cam: &Camera2d,
    progress: f32,
) {
    let (cx, cy, zoom) = cam.eval(progress);
    let view_w = 1.0 / zoom.max(1.0);
    let view_h = 1.0 / zoom.max(1.0);
    let ox = (cx - view_w * 0.5).clamp(0.0, (1.0 - view_w).max(0.0));
    let oy = (cy - view_h * 0.5).clamp(0.0, (1.0 - view_h).max(0.0));

    let sw_f = (sw - 1) as f32;
    let sh_f = (sh - 1) as f32;
    let dw_inv = 1.0 / dw.max(1) as f32;
    let dh_inv = 1.0 / dh.max(1) as f32;
    let sw_u = sw as usize;

    for py in 0..dh {
        let v = oy + (py as f32 + 0.5) * dh_inv * view_h;
        let fy = (v * sh_f).clamp(0.0, sh_f);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh as usize - 1);
        let wy = fy - y0 as f32;
        let iwy = 1.0 - wy;
        let r0 = y0 * sw_u;
        let r1 = y1 * sw_u;
        let drow = py as usize * dw as usize;

        for px in 0..dw {
            let u = ox + (px as f32 + 0.5) * dw_inv * view_w;
            let fx = (u * sw_f).clamp(0.0, sw_f);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(sw as usize - 1);
            let wx = fx - x0 as f32;
            let iwx = 1.0 - wx;

            let w00 = iwx * iwy;
            let w10 = wx * iwy;
            let w01 = iwx * wy;
            let w11 = wx * wy;

            let i00 = (r0 + x0) * 4;
            let i10 = (r0 + x1) * 4;
            let i01 = (r1 + x0) * 4;
            let i11 = (r1 + x1) * 4;
            let di = (drow + px as usize) * 4;

            dst[di] = (src[i00] as f32 * w00
                + src[i10] as f32 * w10
                + src[i01] as f32 * w01
                + src[i11] as f32 * w11) as u8;
            dst[di + 1] = (src[i00 + 1] as f32 * w00
                + src[i10 + 1] as f32 * w10
                + src[i01 + 1] as f32 * w01
                + src[i11 + 1] as f32 * w11) as u8;
            dst[di + 2] = (src[i00 + 2] as f32 * w00
                + src[i10 + 2] as f32 * w10
                + src[i01 + 2] as f32 * w01
                + src[i11 + 2] as f32 * w11) as u8;
            dst[di + 3] = 255;
        }
    }
}

fn canvas(
    rc: &ResolvedClip,
    width: u32,
    height: u32,
) -> (u32, u32, ViewTransform, Option<Camera2d>) {
    match rc.clip.camera.clone() {
        Some(cam) if cam.is_static() => (
            width,
            height,
            ViewTransform::from_camera(cam.start_cx, cam.start_cy, cam.start_zoom),
            None,
        ),
        Some(cam) => {
            let max_z = cam
                .keyframes
                .iter()
                .fold(cam.start_zoom.max(cam.end_zoom), |z, k| z.max(k.zoom));
            let ss = max_z.clamp(1.0, 2.2);
            let vw = (((width as f32 * ss).round() as u32) & !1).max(width);
            let vh = (((height as f32 * ss).round() as u32) & !1).max(height);
            (vw, vh, ViewTransform::IDENTITY, Some(cam))
        }
        None => (width, height, ViewTransform::IDENTITY, None),
    }
}

#[derive(Debug)]
pub struct LayoutCheck {
    pub evidence_frame: u32,
    pub clip: usize,
    pub layer: usize,
    pub start: u32,
    pub end: u32,
    pub bounds: [f32; 4],
    pub overflow: bool,
    pub clipped: bool,
    pub unsafe_edge: bool,
    pub reading: Option<(vstruc_core::ReadingRole, f32, f32)>,
}
/// Shape without a height limit so the renderer's discarded lines are included.
pub fn audit_layout(r: &ResolvedTimeline, (lo, hi): (u32, u32)) -> Vec<LayoutCheck> {
    let spec = &r.timeline.spec;
    let mut tc = TextCompiler::new(spec.fonts_dir.as_deref());
    let mut out = vec![];
    for (clip, rc) in r.clips.iter().enumerate() {
        let (w, h, vt, cam) = canvas(rc, spec.width, spec.height);
        let (w, h) = (w as f32, h as f32);
        for (layer, l) in rc.clip.layers.iter().enumerate() {
            let Layer::TextBox {
                text,
                rect,
                font_size,
                line_height,
                font_family,
                bold,
                align,
                color,
                clip_rect,
                visible_start,
                visible_end,
                scroll_y_start,
                scroll_y_end,
                typewriter,
                reading_role,
                ..
            } = l
            else {
                continue;
            };
            if text.trim().is_empty() || color.a == 0 {
                continue;
            }
            let b = vt.rect(*rect);
            let fs = (font_size * h / 720. * vt.zoom).max(8.);
            let (_, needed) = tc.measure_text_bounds(
                text,
                b.w * w,
                fs,
                *line_height,
                font_family.as_deref(),
                *bold,
            );
            let run = tc.compile_text_box(
                text,
                b.x * w,
                b.y * h,
                b.w * w,
                needed + fs,
                fs,
                *line_height,
                *color,
                font_family.as_deref(),
                *bold,
                *align,
                &[],
            );
            if run.glyphs.is_empty() {
                continue;
            }
            let [x, y, right, bottom] = run.glyphs.iter().fold(
                [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
                |[a, b, c, d], g| {
                    [
                        a.min(g.x as f32),
                        b.min(g.y as f32),
                        c.max(g.x as f32 + g.width as f32),
                        d.max(g.y as f32 + g.height as f32),
                    ]
                },
            );
            let n = rc.frame_count;
            let start = ((*visible_start * n as f32).ceil() as u32).min(n);
            let end = ((*visible_end * n as f32).floor() as u32)
                .saturating_add(1)
                .min(n);
            let viewport = clip_rect
                .map(|c| vt.rect(c))
                .unwrap_or(NormRect::new(0., 0., 1., 1.));
            let mut visible = 0;
            let mut first = None;
            let mut last = 0;
            let mut worst = None;
            for f in start.max(lo.saturating_sub(rc.start_frame))
                ..end.min(hi.saturating_sub(rc.start_frame))
            {
                let p = f as f32 / n as f32;
                if typewriter.as_ref().is_some_and(|t| p <= t.start) {
                    continue;
                }
                let dy = ((scroll_y_start
                    + (scroll_y_end - scroll_y_start)
                        * ease_out_cubic(
                            ((p - visible_start) / (visible_end - visible_start).max(0.001))
                                .clamp(0., 1.),
                        ))
                    * vt.zoom
                    * h)
                    .round();
                let v = cam
                    .as_ref()
                    .map(|c| {
                        let (a, b, z) = c.eval(c.frame_progress(f, n));
                        ViewTransform::from_camera(a, b, z)
                    })
                    .unwrap_or(ViewTransform::IDENTITY);
                let (a, b) = v.point(x / w, (y + dy) / h);
                let (c, d) = v.point(right / w, (bottom + dy) / h);
                let mask = v.rect(viewport);
                let edges = [
                    mask.x.max(0.),
                    mask.y.max(0.),
                    (mask.x + mask.w).min(1.),
                    (mask.y + mask.h).min(1.),
                ];
                let hidden = c <= edges[0] || d <= edges[1] || a >= edges[2] || b >= edges[3];
                if hidden && (clip_rect.is_some() || cam.is_some()) {
                    continue;
                }
                first.get_or_insert(f);
                last = f + 1;
                let cut = hidden
                    || a < edges[0] - 0.002
                    || b < edges[1] - 0.002
                    || c > edges[2] + 0.002
                    || d > edges[3] + 0.002;
                let edge = a < 0.05 || b < 0.05 || c > 0.95 || d > 0.95;
                if !cut && typewriter.as_ref().is_none_or(|t| p >= t.end) {
                    visible += 1;
                }
                let score = (cut, edge);
                if worst.as_ref().is_none_or(|(old, _)| score > *old) {
                    worst = Some((score, ([a, b, c, d], f)));
                }
            }
            if let (Some(f), Some(((clipped, unsafe_edge), (bounds, evidence)))) = (first, worst) {
                let units = text
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .map(|c| if c.is_ascii() { 0.5 } else { 1. })
                    .sum::<f32>();
                out.push(LayoutCheck {
                    evidence_frame: rc.start_frame + evidence,
                    clip,
                    layer,
                    start: rc.start_frame + f,
                    end: rc.start_frame + last,
                    bounds,
                    overflow: bottom > (b.y + b.h) * h + 1. || right > (b.x + b.w) * w + 1.,
                    clipped,
                    unsafe_edge,
                    reading: reading_role.map(|role| {
                        (
                            role,
                            visible as f32 / spec.fps as f32,
                            (units / 6.).max(0.6),
                        )
                    }),
                });
            }
        }
    }
    out
}

#[test]
fn projected_clip_outside_viewport_is_empty() {
    let mut pixels = [0u8; 64];
    for (x, y) in [(-20, 0), (10, 0), (0, -20), (0, 10)] {
        blit_rgba_slice_clipped(
            &mut pixels,
            4,
            4,
            &[255; 4],
            1,
            1,
            NormRect::FULL,
            ImageFit::Contain,
            1.,
            false,
            1.,
            1.,
            Some(PixelRect { x, y, w: 4, h: 4 }),
        );
    }
    assert_eq!(pixels, [0; 64]);
}
