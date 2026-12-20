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
    let bank = Arc::new(CompiledSceneBank::compile(resolved, base_dir)?);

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
