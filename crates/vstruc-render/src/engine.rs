use crate::compositor::CompiledSceneBank;
use crate::encoder::{FfmpegPipeEncoder, HwAccelMode};
use crate::fx::{apply_effects, PrecomputedLuts};
use anyhow::{bail, Result};
use crossbeam_channel::bounded;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use vstruc_core::{EffectConfig, ResolvedTimeline};

thread_local! {
    static WORKER_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug, Clone)]
pub struct RenderOptions {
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderStats {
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
        for lf in 0..cc.resolved.frame_count {
            frame_map.push((ci, lf));
        }
    }

    let compile_ms = t_compile.elapsed().as_millis();
    let t_render = Instant::now();

    let mut encoder = FfmpegPipeEncoder::spawn(
        width,
        height,
        fps,
        audio_wav,
        output_mp4,
        options.hwaccel,
    )?;
    let encoder_name = encoder.encoder_name.clone();

    let batch_size = options
        .batch_size
        .unwrap_or_else(|| (rayon::current_num_threads() * 2).clamp(8, 32));

    // Bounded channels for zero-allocation steady-state buffer reuse
    let pool_depth = 3usize;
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
        EffectConfig::PeepholeLens { posterize_fps, .. } if *posterize_fps > 0 && *posterize_fps < fps => {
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
            .for_each(|(bi, frame_buf)| {
                let raw_global_frame = (frame_cursor + bi) as u32;
                let (clip_idx, raw_local_frame) = slice_map[bi];
                let cc = &bank.clips[clip_idx];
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
                    let step = (fps / pfps.max(1)).max(1);
                    (
                        (raw_local_frame / step) * step,
                        (raw_global_frame / step) * step,
                    )
                } else {
                    (raw_local_frame, raw_global_frame)
                };
                let clip_progress =
                    (local_frame as f32) / (cc.resolved.frame_count.max(1) as f32);

                bank.render_clip_frame(cc, local_frame, global_frame, fps, seed, frame_buf);

                WORKER_SCRATCH.with(|cell| {
                    let mut scratch = cell.borrow_mut();
                    if scratch.len() != frame_bytes {
                        scratch.resize(frame_bytes, 0);
                    }
                    if !cc.resolved.clip.clip_fx.is_empty() {
                        apply_effects(
                            frame_buf,
                            &mut scratch,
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
                            &mut scratch,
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
                });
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
    let effective_fps = resolved.total_frames as f64 / secs;
    let realtime_multiplier = resolved.total_duration_sec as f64 / secs;

    Ok(RenderStats {
        width,
        height,
        fps,
        total_frames: resolved.total_frames,
        duration_sec: resolved.total_duration_sec,
        encoder: encoder_name,
        compile_ms,
        render_and_encode_ms,
        effective_fps,
        realtime_multiplier,
    })
}
