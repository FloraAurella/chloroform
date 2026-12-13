use vstruc_core::EffectConfig;

#[inline]
pub fn xorshift64(mut x: u64) -> u64 {
    if x == 0 {
        x = 0x9E37_79B9_7F4A_7C15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// Precomputed per-resolution lookup tables for O(1) CRT warp, scanlines, and vignette.
#[derive(Debug, Clone)]
pub struct PrecomputedLuts {
    pub width: u32,
    pub height: u32,
    /// Flat pixel index remap for barrel curvature (-1 => out of screen / bezel black).
    pub barrel_remap: Vec<i32>,
    /// Fixed-point [0..=256] per-pixel brightness multiplier combining scanlines + radial vignette.
    pub scan_vignette: Vec<u16>,
    pub has_curvature: bool,
}

impl PrecomputedLuts {
    pub fn build(width: u32, height: u32, scanlines: f32, vignette: f32, curvature: f32) -> Self {
        let w = width as usize;
        let h = height as usize;
        let total = w * h;
        let has_curvature = curvature > 0.002;
        let mut barrel_remap = if has_curvature {
            vec![-1i32; total]
        } else {
            Vec::new()
        };
        let mut scan_vignette = vec![256u16; total];

        let inv_w = 1.0 / (width.max(1) as f32);
        let inv_h = 1.0 / (height.max(1) as f32);

        for y in 0..h {
            let ny = (y as f32 + 0.5) * inv_h * 2.0 - 1.0;
            // Alternating dark scanline every 2nd row (or smooth sine)
            let scan_mul = if y % 2 == 1 {
                1.0 - scanlines.clamp(0.0, 0.85)
            } else {
                1.0 + scanlines.clamp(0.0, 0.5) * 0.08
            };

            for x in 0..w {
                let nx = (x as f32 + 0.5) * inv_w * 2.0 - 1.0;
                let r2 = nx * nx + ny * ny;

                // Smooth CRT radial vignette
                let vig = (1.0 - r2 * vignette.clamp(0.0, 1.0) * 0.42).clamp(0.18, 1.0);
                let combined = (scan_mul * vig * 256.0).clamp(0.0, 270.0) as u16;
                scan_vignette[y * w + x] = combined;

                if has_curvature {
                    let k = curvature.clamp(0.0, 0.35);
                    let factor = 1.0 + k * r2;
                    let sx = (nx * factor * 0.5 + 0.5) * (width as f32);
                    let sy = (ny * factor * 0.5 + 0.5) * (height as f32);
                    if sx >= 0.0 && sx < width as f32 && sy >= 0.0 && sy < height as f32 {
                        barrel_remap[y * w + x] = ((sy as usize) * w + (sx as usize)) as i32;
                    } else {
                        barrel_remap[y * w + x] = -1;
                    }
                }
            }
        }

        Self {
            width,
            height,
            barrel_remap,
            scan_vignette,
            has_curvature,
        }
    }
}

/// Applies an effect list to `frame` in-place using `scratch` as a zero-alloc ping-pong buffer.
#[allow(clippy::too_many_arguments)]
pub fn apply_effects(
    frame: &mut [u8],
    scratch: &mut [u8],
    width: u32,
    height: u32,
    effects: &[EffectConfig],
    crt_lut: Option<&PrecomputedLuts>,
    clip_progress: f32,
    frame_idx: u32,
    seed: u64,
    draft_mode: bool,
) {
    for (ei, fx) in effects.iter().enumerate() {
        let fx_seed = seed
            ^ ((frame_idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ ((ei as u64).wrapping_mul(0x517C_C1B7));
        match fx {
            EffectConfig::Shake {
                amplitude,
                start,
                end,
            } => {
                if clip_progress >= *start && clip_progress <= *end && *amplitude > 0.1 {
                    let r1 = xorshift64(fx_seed);
                    let r2 = xorshift64(r1);
                    let dx = (((r1 & 0xFFFF) as f32 / 65535.0) * 2.0 - 1.0) * amplitude;
                    let dy = (((r2 & 0xFFFF) as f32 / 65535.0) * 2.0 - 1.0) * amplitude;
                    shift_frame(frame, scratch, width, height, dx.round() as i32, dy.round() as i32);
                }
            }
            EffectConfig::GlitchBurst {
                start,
                end,
                intensity,
                invert_flash,
            } => {
                if clip_progress >= *start && clip_progress <= *end {
                    apply_glitch_burst(
                        frame,
                        scratch,
                        width,
                        height,
                        *intensity,
                        *invert_flash,
                        fx_seed,
                    );
                }
            }
            EffectConfig::ColorGrade {
                contrast,
                saturation,
                red_tint,
                warmth,
            } => {
                apply_color_grade(frame, *contrast, *saturation, *red_tint, *warmth);
            }
            EffectConfig::Vhs {
                chroma_bleed,
                rgb_shift,
                grain,
                tracking_noise,
                dropouts,
            } => {
                apply_vhs(
                    frame,
                    scratch,
                    width,
                    height,
                    if draft_mode { 0 } else { *chroma_bleed },
                    if draft_mode { (*rgb_shift).min(1) } else { *rgb_shift },
                    *grain,
                    *tracking_noise,
                    *dropouts,
                    frame_idx,
                    fx_seed,
                );
            }
            EffectConfig::Crt {
                scanlines,
                vignette,
                curvature,
                flicker,
            } => {
                apply_crt(
                    frame,
                    scratch,
                    width,
                    height,
                    crt_lut,
                    *scanlines,
                    *vignette,
                    if draft_mode { 0.0 } else { *curvature },
                    *flicker,
                    fx_seed,
                );
            }
        }
    }
}

fn shift_frame(frame: &mut [u8], scratch: &mut [u8], width: u32, height: u32, dx: i32, dy: i32) {
    if dx == 0 && dy == 0 {
        return;
    }
    scratch.copy_from_slice(frame);
    let w = width as i32;
    let h = height as i32;
    for y in 0..h {
        let sy = (y - dy).clamp(0, h - 1) as usize;
        let dst_row = (y as usize) * (w as usize) * 4;
        let src_row = sy * (w as usize) * 4;
        for x in 0..w {
            let sx = (x - dx).clamp(0, w - 1) as usize;
            let di = dst_row + (x as usize) * 4;
            let si = src_row + sx * 4;
            frame[di..di + 4].copy_from_slice(&scratch[si..si + 4]);
        }
    }
}

fn apply_color_grade(frame: &mut [u8], contrast: f32, saturation: f32, red_tint: f32, warmth: f32) {
    let c = contrast.clamp(0.2, 3.0);
    let sat = saturation.clamp(0.0, 2.5);
    let rt = red_tint.clamp(0.0, 1.0);
    let w = warmth.clamp(-1.0, 1.0);
    for px in frame.chunks_exact_mut(4) {
        let mut r = px[0] as f32;
        let mut g = px[1] as f32;
        let mut b = px[2] as f32;

        // Saturation
        if (sat - 1.0).abs() > 0.01 {
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            r = luma + (r - luma) * sat;
            g = luma + (g - luma) * sat;
            b = luma + (b - luma) * sat;
        }
        // Contrast around mid-gray
        if (c - 1.0).abs() > 0.01 {
            r = (r - 128.0) * c + 128.0;
            g = (g - 128.0) * c + 128.0;
            b = (b - 128.0) * c + 128.0;
        }
        // Analog TV warm/cool tube shift
        if w.abs() > 0.01 {
            r += w * 18.0;
            g += w * 7.0;
            b -= w * 22.0;
        }
        // Optional blood-red corruption tint
        if rt > 0.01 {
            r = r + (235.0 - r) * rt * 0.55;
            g *= 1.0 - rt * 0.65;
            b *= 1.0 - rt * 0.65;
        }

        px[0] = r.clamp(0.0, 255.0) as u8;
        px[1] = g.clamp(0.0, 255.0) as u8;
        px[2] = b.clamp(0.0, 255.0) as u8;
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_vhs(
    frame: &mut [u8],
    scratch: &mut [u8],
    width: u32,
    height: u32,
    chroma_bleed: u32,
    rgb_shift: i32,
    grain: f32,
    tracking_noise: f32,
    dropouts: f32,
    frame_idx: u32,
    mut rng: u64,
) {
    let w = width as usize;
    let h = height as usize;

    // 1. O(W*H) horizontal chroma smear using fixed-point multiply-shift (zero divisions per pixel!)
    if chroma_bleed >= 2 {
        let radius = chroma_bleed.min(12) as usize;
        let window = (radius * 2 + 1) as i32;
        let inv_window = (65536 + window / 2) / window;
        for y in 0..h {
            let row = &mut frame[y * w * 4..(y + 1) * w * 4];
            let srow = &mut scratch[y * w * 4..(y + 1) * w * 4];
            srow.copy_from_slice(row);

            let mut sum_dr: i32 = 0;
            let mut sum_db: i32 = 0;

            #[inline(always)]
            fn sample_chroma(srow: &[u8], sx: usize) -> (i32, i32) {
                let i = sx * 4;
                let r = srow[i] as i32;
                let g = srow[i + 1] as i32;
                let b = srow[i + 2] as i32;
                let yv = (77 * r + 150 * g + 29 * b) >> 8;
                (r - yv, b - yv)
            }

            for dx in -(radius as isize)..=(radius as isize) {
                let sx = dx.clamp(0, (w - 1) as isize) as usize;
                let (dr, db) = sample_chroma(srow, sx);
                sum_dr += dr;
                sum_db += db;
            }

            for x in 0..w {
                let i = x * 4;
                let r0 = srow[i] as i32;
                let g0 = srow[i + 1] as i32;
                let b0 = srow[i + 2] as i32;
                let yv = (77 * r0 + 150 * g0 + 29 * b0) >> 8;

                let avg_dr = (sum_dr * inv_window) >> 16;
                let avg_db = (sum_db * inv_window) >> 16;
                let avg_dg = -((130 * avg_dr + 50 * avg_db) >> 8);

                row[i] = (yv + avg_dr).clamp(0, 255) as u8;
                row[i + 1] = (yv + avg_dg).clamp(0, 255) as u8;
                row[i + 2] = (yv + avg_db).clamp(0, 255) as u8;

                let old_x = x.saturating_sub(radius);
                let new_x = (x + radius + 1).min(w - 1);
                let (odr, odb) = sample_chroma(srow, old_x);
                let (ndr, ndb) = sample_chroma(srow, new_x);
                sum_dr += ndr - odr;
                sum_db += ndb - odb;
            }
        }
    }

    // 2. Fused pass: Horizontal RGB separation + VHS tracking tear/jitter + division-free magnetic grain
    let grain_amp = if grain > 0.005 {
        (grain.clamp(0.0, 1.0) * 52.0) as i32
    } else {
        0
    };

    if rgb_shift > 0 || tracking_noise > 0.01 {
        scratch.copy_from_slice(frame);
        let shift = rgb_shift.clamp(0, 12);
        let head_switch_start = h.saturating_sub((h / 36).max(6));
        let tracking_band_y = ((frame_idx as usize * 7) % h.max(1)) as isize;
        let tracking_band_h = ((h as f32) * 0.035 * tracking_noise) as isize;
        let wi = w as i32;

        for y in 0..h {
            rng = xorshift64(rng);
            let mut row_jitter: i32 = 0;

            if y >= head_switch_start {
                row_jitter = ((y - head_switch_start) as i32 * 2) + ((rng & 3) as i32);
            } else if tracking_noise > 0.05 {
                let dist = (y as isize - tracking_band_y).abs();
                if dist < tracking_band_h {
                    let jitter_mag = ((tracking_noise * 10.0) as i32).max(2);
                    row_jitter = (((rng & 0xFF) as i32 * (jitter_mag * 2 + 1)) >> 8) - jitter_mag;
                } else if (rng & 0x3FF) < (tracking_noise * 24.0) as u64 {
                    row_jitter = ((rng & 3) as i32) - 1;
                }
            }

            let dst_row = &mut frame[y * w * 4..(y + 1) * w * 4];
            let src_row = &scratch[y * w * 4..(y + 1) * w * 4];
            for x in 0..w {
                let xi = x as i32 + row_jitter;
                let rx = (xi + shift).clamp(0, wi - 1) as usize;
                let gx = xi.clamp(0, wi - 1) as usize;
                let bx = (xi - shift).clamp(0, wi - 1) as usize;
                let di = x * 4;
                if grain_amp > 0 {
                    rng = xorshift64(rng);
                    // Zero-division centered noise in [-grain_amp, +grain_amp]
                    let n = ((((rng >> 48) as i32 & 0xFF) - 128) * grain_amp) >> 7;
                    dst_row[di] = (src_row[rx * 4] as i32 + n).clamp(0, 255) as u8;
                    dst_row[di + 1] = (src_row[gx * 4 + 1] as i32 + n).clamp(0, 255) as u8;
                    dst_row[di + 2] = (src_row[bx * 4 + 2] as i32 + n).clamp(0, 255) as u8;
                    dst_row[di + 3] = 255;
                } else {
                    dst_row[di] = src_row[rx * 4];
                    dst_row[di + 1] = src_row[gx * 4 + 1];
                    dst_row[di + 2] = src_row[bx * 4 + 2];
                    dst_row[di + 3] = 255;
                }
            }
        }
    } else if grain_amp > 0 {
        for px in frame.chunks_exact_mut(4) {
            rng = xorshift64(rng);
            let n = ((((rng >> 48) as i32 & 0xFF) - 128) * grain_amp) >> 7;
            px[0] = (px[0] as i32 + n).clamp(0, 255) as u8;
            px[1] = (px[1] as i32 + n).clamp(0, 255) as u8;
            px[2] = (px[2] as i32 + n).clamp(0, 255) as u8;
        }
    }

    // 4. Random white horizontal tape dropouts (magnetic flecks)
    if dropouts > 0.01 {
        let max_streaks = (dropouts * 5.0).ceil() as usize;
        for _ in 0..max_streaks {
            rng = xorshift64(rng);
            if ((rng & 0xFF) as f32 / 255.0) > dropouts {
                continue;
            }
            let y = (rng as usize >> 8) % h;
            let len = (12 + ((rng >> 20) % ((w as u64 / 6).max(16)))) as usize;
            let x0 = ((rng >> 32) as usize) % w.saturating_sub(len).max(1);
            let bright = (180 + ((rng >> 48) % 75)) as u8;
            let row = &mut frame[y * w * 4..(y + 1) * w * 4];
            for x in x0..(x0 + len).min(w) {
                let i = x * 4;
                row[i] = row[i].max(bright);
                row[i + 1] = row[i + 1].max(bright);
                row[i + 2] = row[i + 2].max(bright);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_crt(
    frame: &mut [u8],
    scratch: &mut [u8],
    width: u32,
    height: u32,
    crt_lut: Option<&PrecomputedLuts>,
    scanlines: f32,
    vignette: f32,
    curvature: f32,
    flicker: f32,
    rng: u64,
) {
    let w = width as usize;
    let h = height as usize;

    // Subtle global phosphor flicker
    let flicker_mul: u32 = if flicker > 0.001 {
        let delta = (((rng & 0xFF) as f32 / 255.0) * 2.0 - 1.0) * flicker;
        ((1.0 + delta) * 256.0).clamp(200.0, 290.0) as u32
    } else {
        256
    };

    if let Some(lut) = crt_lut {
        if lut.width == width && lut.height == height {
            if lut.has_curvature {
                scratch.copy_from_slice(frame);
                for idx in 0..(w * h) {
                    let src_idx = lut.barrel_remap[idx];
                    let di = idx * 4;
                    if src_idx < 0 {
                        frame[di] = 4;
                        frame[di + 1] = 4;
                        frame[di + 2] = 6;
                        frame[di + 3] = 255;
                    } else {
                        let si = (src_idx as usize) * 4;
                        let m = ((lut.scan_vignette[idx] as u32) * flicker_mul) >> 8;
                        frame[di] = ((scratch[si] as u32 * m) >> 8).min(255) as u8;
                        frame[di + 1] = ((scratch[si + 1] as u32 * m) >> 8).min(255) as u8;
                        frame[di + 2] = ((scratch[si + 2] as u32 * m) >> 8).min(255) as u8;
                        frame[di + 3] = 255;
                    }
                }
            } else {
                for (idx, px) in frame.chunks_exact_mut(4).enumerate() {
                    let m = ((lut.scan_vignette[idx] as u32) * flicker_mul) >> 8;
                    px[0] = ((px[0] as u32 * m) >> 8).min(255) as u8;
                    px[1] = ((px[1] as u32 * m) >> 8).min(255) as u8;
                    px[2] = ((px[2] as u32 * m) >> 8).min(255) as u8;
                }
            }
            return;
        }
    }

    // Fallback dynamic build if no matching LUT cached
    let temp = PrecomputedLuts::build(width, height, scanlines, vignette, curvature);
    apply_crt(
        frame,
        scratch,
        width,
        height,
        Some(&temp),
        scanlines,
        vignette,
        curvature,
        flicker,
        rng,
    );
}

fn apply_glitch_burst(
    frame: &mut [u8],
    scratch: &mut [u8],
    width: u32,
    height: u32,
    intensity: f32,
    invert_flash: bool,
    mut rng: u64,
) {
    let w = width as usize;
    let h = height as usize;
    scratch.copy_from_slice(frame);

    let slices = (3 + (intensity * 10.0) as usize).min(16);
    let max_shift = (width as f32 * 0.14 * intensity.clamp(0.1, 1.0)) as i32;

    for _ in 0..slices {
        rng = xorshift64(rng);
        let y0 = (rng as usize) % h;
        let sh = (4 + ((rng >> 16) as usize) % ((h / 12).max(8))).min(h - y0);
        let dx = (((rng >> 28) % ((max_shift as u64 * 2 + 1).max(1))) as i32) - max_shift;
        let rgb_split = ((rng >> 40) % 9) as i32 + 2;

        for y in y0..(y0 + sh) {
            let dst = &mut frame[y * w * 4..(y + 1) * w * 4];
            let src = &scratch[y * w * 4..(y + 1) * w * 4];
            let wi = w as i32;
            for x in 0..w {
                let xi = x as i32 + dx;
                let rx = (xi + rgb_split).rem_euclid(wi) as usize;
                let gx = xi.rem_euclid(wi) as usize;
                let bx = (xi - rgb_split).rem_euclid(wi) as usize;
                let di = x * 4;
                dst[di] = src[rx * 4];
                dst[di + 1] = src[gx * 4 + 1];
                dst[di + 2] = src[bx * 4 + 2];
                dst[di + 3] = 255;
            }
        }
    }

    if invert_flash && (rng & 7) == 0 {
        for px in frame.chunks_exact_mut(4) {
            px[0] = 255 - px[0];
            px[1] = 255 - px[1];
            px[2] = 255 - px[2];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vhs_and_crt_are_deterministic_for_same_seed_and_frame() {
        let w = 160u32;
        let h = 120u32;
        let lut = PrecomputedLuts::build(w, h, 0.25, 0.4, 0.08);
        let fx = vec![
            EffectConfig::Vhs {
                chroma_bleed: 4,
                rgb_shift: 2,
                grain: 0.2,
                tracking_noise: 0.4,
                dropouts: 0.3,
            },
            EffectConfig::Crt {
                scanlines: 0.25,
                vignette: 0.4,
                curvature: 0.08,
                flicker: 0.03,
            },
        ];

        let mut a = vec![120u8; (w * h * 4) as usize];
        let mut b = a.clone();
        let mut sa = vec![0u8; a.len()];
        let mut sb = vec![0u8; b.len()];

        apply_effects(&mut a, &mut sa, w, h, &fx, Some(&lut), 0.5, 42, 999, false);
        apply_effects(&mut b, &mut sb, w, h, &fx, Some(&lut), 0.5, 42, 999, false);
        assert_eq!(a, b);
    }
}
