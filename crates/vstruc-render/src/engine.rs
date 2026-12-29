use crate::compositor::CompiledSceneBank;
use crate::encoder::{FfmpegPipeEncoder, HwAccelMode};
use crate::fx::{apply_effects, PrecomputedLuts};
use anyhow::{bail, Result};
use crossbeam_channel::bounded;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use vstruc_core::{EffectConfig, ResolvedTimeline};

// One RGBA scratch per active job, plus the producer/encoder batch pool.
fn buffer_plan(
    bytes: usize,
    frames: usize,
    threads: usize,
    requested: Option<usize>,
    budget: usize,
) -> (usize, usize) {
    let slots = (budget / bytes.max(1)).max(2);
    let limit = requested
        .unwrap_or(threads * 2)
        .clamp(1, 32)
        .min(frames.max(1));
    let depth = if frames >= 2 && slots >= 3 { 2 } else { 1 };
    let batch = limit.min(frames.max(1) / depth).min(slots / (depth + 1));
    (batch, depth)
}

#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub frame_cache: Option<std::path::PathBuf>,
    pub stable_seed: bool,
    pub range: Option<(u32, u32)>,
    pub hwaccel: HwAccelMode,
    pub draft_mode: bool,
    pub batch_size: Option<usize>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            hwaccel: HwAccelMode::Auto,
            draft_mode: false,
            batch_size: None,
            range: None,
            frame_cache: None,
            stable_seed: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderStats {
    #[serde(default)]
    pub cache_hits: u32,
    #[serde(default)]
    pub cache_misses: u32,
    #[serde(default)]
    pub cache_bypassed: u32,
    #[serde(default)]
    pub cache_write_errors: u32,
    #[serde(default)]
    pub source_start_frame: u32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub total_frames: u32,
    pub duration_sec: f32,
    pub encoder: String,
    pub compile_ms: u128,
    pub render_and_encode_ms: u128,
    pub effective_fps: f64,
    pub realtime_multiplier: f64,
}

/// Renders a resolved timeline directly to MP4 using batched multi-core Rayon rendering
/// streamed over a bounded zero-copy channel into an FFmpeg rawvideo pipe.
pub fn render_timeline_to_mp4(
    resolved: &ResolvedTimeline,
    base_dir: &Path,
    audio_wav: Option<&Path>,
    output_mp4: &Path,
    options: &RenderOptions,
) -> Result<RenderStats> {
    if resolved.total_frames == 0 {
        bail!("Cannot render empty timeline with 0 frames");
    }

    let (lo, hi) = options.range.unwrap_or((0, resolved.total_frames));
    anyhow::ensure!(
        lo < hi && hi <= resolved.total_frames,
        "invalid frame interval"
    );
    let t_compile = Instant::now();
    let quality_3d = if options.draft_mode {
        Some(vstruc_core::Quality3dPreset::Preview)
    } else {
        None
    };
    let bank = Arc::new(CompiledSceneBank::compile_with_3d_quality(
        resolved, base_dir, quality_3d,
    )?);

    let width = resolved.timeline.spec.width;
    let height = resolved.timeline.spec.height;
    let fps = resolved.timeline.spec.fps;
    let seed = resolved.timeline.spec.seed;
    let frame_bytes = (width as usize) * (height as usize) * 4;

    // Precompute CRT LUT once if global_fx contains a CRT effect
    let crt_lut = resolved.timeline.global_fx.iter().find_map(|fx| match fx {
        EffectConfig::Crt {
            scanlines,
            vignette,
            curvature,
            ..
        } => Some(Arc::new(PrecomputedLuts::build(
            width,
            height,
            *scanlines,
            *vignette,
            if options.draft_mode { 0.0 } else { *curvature },
        ))),
        _ => None,
    });

    // Build flat frame -> (clip_idx, local_frame) lookup table for O(1) parallel indexing
    let mut frame_map: Vec<(usize, u32)> = Vec::with_capacity(resolved.total_frames as usize);
    for (ci, cc) in bank.clips.iter().enumerate() {
        for lf in lo.saturating_sub(cc.resolved.start_frame)
            ..hi.saturating_sub(cc.resolved.start_frame)
                .min(cc.resolved.frame_count)
        {
            frame_map.push((ci, lf));
        }
    }

    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    let hits = AtomicU32::new(0);
    let misses = AtomicU32::new(0);
    let errors = AtomicU32::new(0);
    let cache = options.frame_cache.as_deref().and_then(|d| {
        crate::frame_cache::FrameCache::new(
            d,
            resolved,
            &bank,
            options.draft_mode,
            options.stable_seed,
        )
        .map_err(|e| eprintln!("Frame cache disabled: {e}"))
        .ok()
    });
    let compile_ms = t_compile.elapsed().as_millis();
    let t_render = Instant::now();

    let mut encoder = FfmpegPipeEncoder::spawn(
        width,
        height,
        fps,
        audio_wav,
        output_mp4,
        options.hwaccel,
        (lo, hi),
        resolved.total_frames,
    )?;
    let encoder_name = encoder.encoder_name.clone();

    let (batch_size, pool_depth) = buffer_plan(
        frame_bytes,
        frame_map.len(),
        rayon::current_num_threads(),
        options.batch_size,
        256 << 20,
    );
    // Keep scratch lifetime scoped to this render, not every Rayon worker ever scheduled.
    let mut scratch_pool = vec![vec![0u8; frame_bytes]; batch_size];
    let (to_encoder_tx, to_encoder_rx) = bounded::<Vec<Vec<u8>>>(pool_depth);
    let (recycle_tx, recycle_rx) = bounded::<Vec<Vec<u8>>>(pool_depth);

    // Pre-allocate recycled batches
    for _ in 0..pool_depth {
        let batch_bufs: Vec<Vec<u8>> = (0..batch_size).map(|_| vec![0u8; frame_bytes]).collect();
        recycle_tx.send(batch_bufs).unwrap();
    }

    // Dedicated encoder consumer thread
    let writer_handle = std::thread::spawn(move || -> Result<()> {
        while let Ok(batch) = to_encoder_rx.recv() {
            for frame in &batch {
                encoder.write_frame(frame)?;
            }
            // Return buffer batch to producer pool
            let _ = recycle_tx.send(batch);
        }
        encoder.finish()
    });

    let global_fx = &resolved.timeline.global_fx;
    let draft_mode = options.draft_mode;
    let global_posterize_fps = global_fx.iter().find_map(|fx| match fx {
        EffectConfig::PeepholeLens { posterize_fps, .. }
            if *posterize_fps > 0 && *posterize_fps < fps =>
        {
            Some(*posterize_fps)
        }
        _ => None,
    });

    // Producer loop: render ordered batches in parallel with Rayon
    let mut frame_cursor = 0usize;
    let total_frames = frame_map.len();
    while frame_cursor < total_frames {
        let count = (total_frames - frame_cursor).min(batch_size);
        let mut batch = recycle_rx.recv().unwrap();
        let slice_map = &frame_map[frame_cursor..frame_cursor + count];

        // Parallel render only the active `count` frames in this batch
        batch[..count]
            .par_iter_mut()
            .enumerate()
            .zip(scratch_pool.par_iter_mut())
            .for_each(|((bi, frame_buf), scratch)| {
                let raw_global_frame = lo + (frame_cursor + bi) as u32;
                let (clip_idx, raw_local_frame) = slice_map[bi];
                let cc = &bank.clips[clip_idx];
                let entry = cache
                    .as_ref()
                    .and_then(|c| c.entry(clip_idx, raw_local_frame));
                if let Some(path) = &entry {
                    if crate::frame_cache::load(path, frame_buf).unwrap_or(false) {
                        hits.fetch_add(1, Relaxed);
                        return;
                    }
                    misses.fetch_add(1, Relaxed);
                }
                let seed = if options.stable_seed {
                    shot_seed(seed, &cc.resolved.clip.id)
                } else {
                    seed
                };
                let raw_global_frame = if options.stable_seed {
                    raw_local_frame
                } else {
                    raw_global_frame
                };
                let eff_posterize = cc
                    .resolved
                    .clip
                    .clip_fx
                    .iter()
                    .find_map(|fx| match fx {
                        EffectConfig::PeepholeLens { posterize_fps, .. }
                            if *posterize_fps > 0 && *posterize_fps < fps =>
                        {
                            Some(*posterize_fps)
                        }
                        _ => None,
                    })
                    .or(global_posterize_fps);

                let (local_frame, global_frame) = if let Some(pfps) = eff_posterize {
                    (
                        posterized_frame(raw_local_frame, fps, pfps),
                        posterized_frame(raw_global_frame, fps, pfps),
                    )
                } else {
                    (raw_local_frame, raw_global_frame)
                };
                let clip_progress = (local_frame as f32) / (cc.resolved.frame_count.max(1) as f32);

                bank.render_clip_frame(cc, local_frame, global_frame, fps, seed, frame_buf);

                if !cc.resolved.clip.clip_fx.is_empty() {
                    apply_effects(
                        frame_buf,
                        scratch,
                        width,
                        height,
                        &cc.resolved.clip.clip_fx,
                        crt_lut.as_deref(),
                        clip_progress,
                        global_frame,
                        seed ^ 0x1111_2222,
                        draft_mode,
                    );
                }
                if !global_fx.is_empty() {
                    apply_effects(
                        frame_buf,
                        scratch,
                        width,
                        height,
                        global_fx,
                        crt_lut.as_deref(),
                        clip_progress,
                        global_frame,
                        seed,
                        draft_mode,
                    );
                }
                if let Some(path) = entry {
                    if crate::frame_cache::store(&path, frame_buf).is_err() {
                        errors.fetch_add(1, Relaxed);
                    }
                }
            });

        // If last partial batch, truncate before sending (pool won't reuse after loop ends)
        if count < batch.len() {
            batch.truncate(count);
        }

        if to_encoder_tx.send(batch).is_err() {
            break;
        }
        frame_cursor += count;
    }

    // Signal EOF to writer thread and await completion
    drop(to_encoder_tx);
    writer_handle
        .join()
        .map_err(|_| anyhow::anyhow!("Encoder writer thread panicked"))??;

    let render_and_encode_ms = t_render.elapsed().as_millis();
    let secs = (render_and_encode_ms as f64 / 1000.0).max(0.001);
    let effective_fps = total_frames as f64 / secs;
    let realtime_multiplier = total_frames as f64 / fps as f64 / secs;

    Ok(RenderStats {
        cache_hits: hits.load(Relaxed),
        cache_misses: misses.load(Relaxed),
        cache_bypassed: total_frames as u32 - hits.load(Relaxed) - misses.load(Relaxed),
        cache_write_errors: errors.load(Relaxed),
        width,
        height,
        fps,
        source_start_frame: lo,
        total_frames: total_frames as u32,
        duration_sec: total_frames as f32 / fps as f32,
        encoder: encoder_name,
        compile_ms,
        render_and_encode_ms,
        effective_fps,
        realtime_multiplier,
    })
}

/// Request to render a single frame at `(clip_idx, local_frame)` without encoding a video.
#[derive(Debug, Clone, Copy)]
pub struct PreviewSampleRequest {
    pub clip_idx: usize,
    pub local_frame: u32,
    pub global_frame: u32,
}

/// Rendered RGBA preview frame alongside its exact timeline timing metadata.
#[derive(Debug, Clone)]
pub struct PreviewFrame {
    pub clip_idx: usize,
    pub clip_id: String,
    pub global_frame: u32,
    pub local_frame: u32,
    pub timestamp_sec: f32,
    pub clip_start_sec: f32,
    pub clip_end_sec: f32,
    pub clip_duration_sec: f32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Fast-preview renderer: compiles ONLY the subset of clips referenced by `requests`,
/// renders only those frames in parallel with Rayon, and skips FFmpeg encoding completely.
pub fn render_preview_frames(
    resolved: &ResolvedTimeline,
    base_dir: &Path,
    requests: &[PreviewSampleRequest],
    draft_fx: bool,
) -> Result<Vec<PreviewFrame>> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    let width = resolved.timeline.spec.width;
    let height = resolved.timeline.spec.height;
    let fps = resolved.timeline.spec.fps.max(1);
    let seed = resolved.timeline.spec.seed;

    // Compile ONLY the unique clips needed for the requested preview frames!
    let mut unique_indices: Vec<usize> = requests
        .iter()
        .map(|r| r.clip_idx)
        .filter(|&i| i < resolved.clips.len())
        .collect();
    unique_indices.sort_unstable();
    unique_indices.dedup();

    let mut index_map = std::collections::HashMap::with_capacity(unique_indices.len());
    let mut subset_clips = Vec::with_capacity(unique_indices.len());
    for (sub_i, &orig_i) in unique_indices.iter().enumerate() {
        index_map.insert(orig_i, sub_i);
        subset_clips.push(resolved.clips[orig_i].clone());
    }

    let subset_resolved = ResolvedTimeline {
        timeline: resolved.timeline.clone(),
        clips: subset_clips,
        audio_events: Vec::new(),
        total_frames: resolved.total_frames,
        total_duration_sec: resolved.total_duration_sec,
    };
    let quality_3d = if draft_fx {
        Some(vstruc_core::Quality3dPreset::Preview)
    } else {
        None
    };
    let bank = Arc::new(CompiledSceneBank::compile_with_3d_quality(
        &subset_resolved,
        base_dir,
        quality_3d,
    )?);
    let crt_lut = resolved.timeline.global_fx.iter().find_map(|fx| match fx {
        EffectConfig::Crt {
            scanlines,
            vignette,
            curvature,
            ..
        } => Some(Arc::new(PrecomputedLuts::build(
            width,
            height,
            *scanlines,
            *vignette,
            if draft_fx { 0.0 } else { *curvature },
        ))),
        _ => None,
    });
    let global_fx = &resolved.timeline.global_fx;
    let frame_bytes = (width as usize) * (height as usize) * 4;

    let frames: Vec<PreviewFrame> = requests
        .par_iter()
        .filter_map(|req| {
            let &sub_idx = index_map.get(&req.clip_idx)?;
            let cc = &bank.clips[sub_idx];
            let local_frame = req
                .local_frame
                .min(cc.resolved.frame_count.saturating_sub(1));
            let global_frame = req.global_frame;
            let clip_progress = (local_frame as f32) / (cc.resolved.frame_count.max(1) as f32);

            let mut frame_buf = vec![0u8; frame_bytes];
            let mut scratch = vec![0u8; frame_bytes];
            bank.render_clip_frame(cc, local_frame, global_frame, fps, seed, &mut frame_buf);

            if !cc.resolved.clip.clip_fx.is_empty() {
                apply_effects(
                    &mut frame_buf,
                    &mut scratch,
                    width,
                    height,
                    &cc.resolved.clip.clip_fx,
                    crt_lut.as_deref(),
                    clip_progress,
                    global_frame,
                    seed ^ 0x1111_2222,
                    draft_fx,
                );
            }
            if !global_fx.is_empty() {
                apply_effects(
                    &mut frame_buf,
                    &mut scratch,
                    width,
                    height,
                    global_fx,
                    crt_lut.as_deref(),
                    clip_progress,
                    global_frame,
                    seed,
                    draft_fx,
                );
            }

            let rc = &cc.resolved;
            Some(PreviewFrame {
                clip_idx: req.clip_idx,
                clip_id: rc.clip.id.clone(),
                global_frame,
                local_frame,
                timestamp_sec: global_frame as f32 / fps as f32,
                clip_start_sec: rc.start_sec,
                clip_end_sec: rc.start_sec + rc.duration_sec,
                clip_duration_sec: rc.duration_sec,
                width,
                height,
                rgba: frame_buf,
            })
        })
        .collect();

    Ok(frames)
}

/// Saves a single rendered `PreviewFrame` to a PNG file.
pub fn save_preview_frame_png(frame: &PreviewFrame, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let img = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
        .ok_or_else(|| anyhow::anyhow!("Invalid RGBA frame dimensions for preview PNG"))?;
    img.save(path)?;
    Ok(())
}

fn fmt_mmss(sec: f32) -> String {
    let s = sec.max(0.0);
    let mins = (s / 60.0).floor() as u32;
    let rem = s - mins as f32 * 60.0;
    format!("{mins:02}:{rem:04.1}")
}

/// Composites sampled preview frames into a labeled high-contrast contact sheet PNG in pure Rust
/// (zero FFmpeg required), stamping each tile with index, clip ID, timestamp, and clip duration.
#[allow(clippy::too_many_arguments)]
pub fn build_preview_contact_sheet(
    frames: &[PreviewFrame],
    title: &str,
    total_duration_sec: f32,
    total_clips: usize,
    cols: u32,
    tile_width: u32,
    fonts_dir: Option<&Path>,
    output_png: &Path,
) -> Result<(u32, u32)> {
    if frames.is_empty() {
        bail!("Cannot build preview contact sheet with 0 frames");
    }
    if let Some(parent) = output_png.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let eff_cols = cols.max(1).min(frames.len() as u32);
    let eff_rows = (frames.len() as u32).div_ceil(eff_cols);
    let src_w = frames[0].width.max(1);
    let src_h = frames[0].height.max(1);
    let tw = tile_width.max(240);
    let th = ((tw as f64 * src_h as f64 / src_w as f64).round() as u32).max(120);

    let pad: u32 = 12;
    let margin: u32 = 16;
    let header_h: u32 = 44;
    let footer_h: u32 = 28;
    let cell_h = th + footer_h;

    let sheet_w = margin * 2 + eff_cols * tw + (eff_cols.saturating_sub(1)) * pad;
    let sheet_h = margin * 2 + header_h + eff_rows * cell_h + (eff_rows.saturating_sub(1)) * pad;

    let mut canvas = vec![0u8; (sheet_w as usize) * (sheet_h as usize) * 4];
    // Dark matte studio background (#0E1117)
    for px in canvas.chunks_exact_mut(4) {
        px[0] = 14;
        px[1] = 17;
        px[2] = 23;
        px[3] = 255;
    }

    let mut tc = crate::text::TextCompiler::new(fonts_dir);

    // Top studio header bar
    crate::text::fill_rect_rgba(
        &mut canvas,
        sheet_w,
        sheet_h,
        0,
        0,
        sheet_w as i32,
        header_h as i32,
        vstruc_core::Rgba::rgb(20, 25, 34),
    );
    crate::text::fill_rect_rgba(
        &mut canvas,
        sheet_w,
        sheet_h,
        0,
        header_h as i32 - 1,
        sheet_w as i32,
        1,
        vstruc_core::Rgba::rgb(44, 52, 68),
    );
    let header_left = format!("FAST PREVIEW · {title}");
    let header_right = format!(
        "Total {} ({total_duration_sec:.1}s)  ·  {total_clips} clips  ·  {} keyframes",
        fmt_mmss(total_duration_sec),
        frames.len()
    );
    let hl_w = (sheet_w as f32 * 0.56).max(200.0);
    let hr_w = (sheet_w as f32 * 0.40).max(200.0);
    let h_left_c = tc.compile_text_box(
        &header_left,
        margin as f32,
        12.0,
        hl_w,
        24.0,
        16.0,
        1.25,
        vstruc_core::Rgba::rgb(236, 241, 248),
        Some("sans"),
        true,
        vstruc_core::TextAlign::Left,
        &[],
    );
    crate::text::blit_compiled_text(&mut canvas, sheet_w, sheet_h, &h_left_c, None, None, 0, 0);
    let h_right_c = tc.compile_text_box(
        &header_right,
        (sheet_w as f32 - margin as f32 - hr_w).max(0.0),
        14.0,
        hr_w,
        22.0,
        13.5,
        1.25,
        vstruc_core::Rgba::rgb(152, 174, 212),
        Some("monospace"),
        false,
        vstruc_core::TextAlign::Right,
        &[],
    );
    crate::text::blit_compiled_text(&mut canvas, sheet_w, sheet_h, &h_right_c, None, None, 0, 0);

    // Resize tiles in parallel
    let resized_tiles: Vec<image::RgbaImage> = frames
        .par_iter()
        .map(|f| {
            let src = image::RgbaImage::from_raw(f.width, f.height, f.rgba.clone())
                .unwrap_or_else(|| image::RgbaImage::new(1, 1));
            if f.width == tw && f.height == th {
                src
            } else {
                image::imageops::resize(&src, tw, th, image::imageops::FilterType::Triangle)
            }
        })
        .collect();

    for (idx, (f, tile)) in frames.iter().zip(resized_tiles.iter()).enumerate() {
        let col = (idx as u32) % eff_cols;
        let row = (idx as u32) / eff_cols;
        let tx = margin + col * (tw + pad);
        let ty = margin + header_h + row * (cell_h + pad);

        // Tile card frame border
        crate::text::fill_rect_rgba(
            &mut canvas,
            sheet_w,
            sheet_h,
            tx as i32 - 1,
            ty as i32 - 1,
            tw as i32 + 2,
            cell_h as i32 + 2,
            vstruc_core::Rgba::rgb(42, 50, 66),
        );

        // Copy resized frame pixels into sheet canvas
        let tile_raw = tile.as_raw();
        for y in 0..th {
            let dst_off = (((ty + y) * sheet_w + tx) as usize) * 4;
            let src_off = ((y * tw) as usize) * 4;
            let row_bytes = (tw as usize) * 4;
            canvas[dst_off..dst_off + row_bytes]
                .copy_from_slice(&tile_raw[src_off..src_off + row_bytes]);
        }

        // Crisp dark label bar beneath each frame
        let fy = ty + th;
        crate::text::fill_rect_rgba(
            &mut canvas,
            sheet_w,
            sheet_h,
            tx as i32,
            fy as i32,
            tw as i32,
            footer_h as i32,
            vstruc_core::Rgba::rgb(22, 26, 35),
        );

        let left_lbl = format!("#{:02}  {}", idx + 1, f.clip_id);
        let right_lbl = format!(
            "{}  ({:.1}s)",
            fmt_mmss(f.timestamp_sec),
            f.clip_duration_sec
        );
        let lw = (tw as f32 * 0.62).max(100.0);
        let rw = (tw as f32 * 0.36).max(80.0);
        let lc = tc.compile_text_box(
            &left_lbl,
            tx as f32 + 8.0,
            fy as f32 + 6.0,
            lw,
            20.0,
            12.5,
            1.2,
            vstruc_core::Rgba::rgb(232, 238, 248),
            Some("monospace"),
            true,
            vstruc_core::TextAlign::Left,
            &[],
        );
        crate::text::blit_compiled_text(&mut canvas, sheet_w, sheet_h, &lc, None, None, 0, 0);
        let rc_txt = tc.compile_text_box(
            &right_lbl,
            (tx + tw) as f32 - rw - 8.0,
            fy as f32 + 6.0,
            rw,
            20.0,
            12.0,
            1.2,
            vstruc_core::Rgba::rgb(138, 184, 252),
            Some("monospace"),
            false,
            vstruc_core::TextAlign::Right,
            &[],
        );
        crate::text::blit_compiled_text(&mut canvas, sheet_w, sheet_h, &rc_txt, None, None, 0, 0);
    }

    let out_img = image::RgbaImage::from_raw(sheet_w, sheet_h, canvas)
        .ok_or_else(|| anyhow::anyhow!("Failed creating preview contact sheet buffer"))?;
    out_img.save(output_png)?;
    Ok((sheet_w, sheet_h))
}

#[test]
fn frame_budget_limits_pool_and_scratch() {
    for (bytes, frames, threads, budget) in [
        (1280 * 720 * 4, 1, 12, 256 << 20),
        (1920 * 1080 * 4, 300, 32, 256 << 20),
        (3840 * 2160 * 4, 900, 64, 256 << 20),
        (400, 2, 4, 1),
    ] {
        let (batch, depth) = buffer_plan(bytes, frames, threads, None, budget);
        assert!(batch >= 1 && depth >= 1 && batch * depth <= frames);
        assert!(bytes * (batch * depth + batch.min(threads)) <= budget.max(2 * bytes));
    }
    assert_eq!(buffer_plan(4, 4, 2, Some(0), 1), (1, 1));
}

#[test]
fn fractional_cadence_holds_across_batches() {
    for (fps, target) in [(30, 8), (30, 20), (24, 8)] {
        let frames: Vec<_> = (0..fps * 60).collect();
        let sampled: Vec<_> = frames
            .chunks(7)
            .flat_map(|batch| batch.iter().map(|&i| posterized_frame(i, fps, target)))
            .collect();
        assert_eq!(sampled.len(), frames.len());
        for (second, chunk) in sampled.chunks(fps as usize).enumerate() {
            assert_eq!(chunk[0], second as u32 * fps);
            assert_eq!(
                chunk.windows(2).filter(|pair| pair[0] != pair[1]).count() + 1,
                target as usize
            );
        }
    }
}

// Select the first source frame in each target-time bucket, without cumulative rounding.
fn posterized_frame(frame: u32, fps: u32, target: u32) -> u32 {
    let bucket = frame as u64 * target as u64 / fps as u64;
    (bucket * fps as u64).div_ceil(target as u64) as u32
}

fn shot_seed(seed: u64, id: &str) -> u64 {
    id.bytes().fold(seed ^ 0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}
#[test]
fn stable_shots() {
    assert_ne!(shot_seed(12, "aa"), shot_seed(12, "bb"));
    assert_ne!(shot_seed(12, "aa"), shot_seed(13, "aa"));
}
