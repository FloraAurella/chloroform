use crate::schema::{Scene3dPreset, Scene3dSpec};
use anyhow::{bail, Context, Result};
use image::{Rgb, RgbImage};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy)]
struct Vec3(f32, f32, f32);

fn project(p: Vec3, cam: Vec3, pitch: f32, yaw: f32, w: usize, h: usize) -> (f32, f32, f32) {
    let rx = p.0 - cam.0;
    let ry = p.1 - cam.1;
    let rz = p.2 - cam.2;
    let (cy, sy) = ((-yaw).cos(), (-yaw).sin());
    let (cp, sp) = ((-pitch).cos(), (-pitch).sin());
    let x1 = rx * cy + rz * sy;
    let y1 = ry;
    let z1 = -rx * sy + rz * cy;
    let x2 = x1;
    let y2 = y1 * cp - z1 * sp;
    let z2 = y1 * sp + z1 * cp;
    let f = (w as f32 * 0.5) / (62.0f32.to_radians() * 0.5).tan();
    let zs = z2.max(0.05);
    (
        w as f32 * 0.5 + (x2 / zs) * f,
        h as f32 * 0.5 - (y2 / zs) * f,
        z2,
    )
}

fn project_quad(
    pts: [Vec3; 4],
    cam: Vec3,
    pitch: f32,
    yaw: f32,
    w: usize,
    h: usize,
) -> Option<[(f32, f32); 4]> {
    let mut out = [(0.0, 0.0); 4];
    for i in 0..4 {
        let (u, v, z) = project(pts[i], cam, pitch, yaw, w, h);
        if z < 0.35 {
            return None;
        }
        out[i] = (u, v);
    }
    Some(out)
}

fn fill_quad(img: &mut [f32], w: usize, h: usize, pts: [(f32, f32); 4], col: [f32; 3], alpha: f32) {
    let mut min_x = w as f32;
    let mut max_x = 0.0f32;
    let mut min_y = h as f32;
    let mut max_y = 0.0f32;
    for &(x, y) in &pts {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let x0 = (min_x.floor() as i32).clamp(0, (w - 1) as i32) as usize;
    let x1 = (max_x.ceil() as i32).clamp(0, (w - 1) as i32) as usize;
    let y0 = (min_y.floor() as i32).clamp(0, (h - 1) as i32) as usize;
    let y1 = (max_y.ceil() as i32).clamp(0, (h - 1) as i32) as usize;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let mut area = 0.0f32;
    for i in 0..4 {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) & 3];
        area += (bx - ax) * (by + ay);
    }
    let pos_wind = area >= 0.0;
    let inv = 1.0 - alpha;

    for y in y0..=y1 {
        let fy = y as f32 + 0.5;
        let row = y * w * 3;
        for x in x0..=x1 {
            let fx = x as f32 + 0.5;
            let mut inside = true;
            for i in 0..4 {
                let (ax, ay) = pts[i];
                let (bx, by) = pts[(i + 1) & 3];
                let cross = (bx - ax) * (fy - ay) - (by - ay) * (fx - ax);
                if (pos_wind && cross > 0.0) || (!pos_wind && cross < 0.0) {
                    inside = false;
                    break;
                }
            }
            if inside {
                let idx = row + x * 3;
                if alpha >= 0.999 {
                    img[idx] = col[0];
                    img[idx + 1] = col[1];
                    img[idx + 2] = col[2];
                } else {
                    img[idx] = img[idx] * inv + col[0] * alpha;
                    img[idx + 1] = img[idx + 1] * inv + col[1] * alpha;
                    img[idx + 2] = img[idx + 2] * inv + col[2] * alpha;
                }
            }
        }
    }
}

fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

fn render_frame_rgb(
    spec: &Scene3dSpec,
    frame_idx: u32,
    total_frames: u32,
    img: &mut [f32],
    rgb: &mut [u8],
) {
    let w = spec.width as usize;
    let h = spec.height as usize;
    let fps = spec.fps.max(1) as f32;
    let t = frame_idx as f32 / fps;
    let u = (frame_idx as f32) / (total_frames.saturating_sub(1).max(1) as f32);
    let preset = spec.preset.unwrap_or(Scene3dPreset::RainyCourtyard);

    match preset {
        Scene3dPreset::DarkCorridor | Scene3dPreset::SubwayPlatform => {
            let cam = Vec3(0.0, 2.55, 0.0);
            let pitch = 0.14;
            let yaw = 0.02 * (t * 0.8).sin();
            let flick = if (0.9 < t && t < 1.02) || (2.4 < t && t < 2.55) {
                0.35
            } else {
                1.0
            };
            for px in img.chunks_exact_mut(3) {
                px[0] = 10.0;
                px[1] = 13.0;
                px[2] = 12.0;
            }
            let surfaces: &[([Vec3; 4], [f32; 3])] = &[
                (
                    [
                        Vec3(-2.6, 0.0, 1.8),
                        Vec3(2.6, 0.0, 1.8),
                        Vec3(2.6, 0.0, 18.0),
                        Vec3(-2.6, 0.0, 18.0),
                    ],
                    [96.0 * flick, 108.0 * flick, 100.0 * flick],
                ),
                (
                    [
                        Vec3(-2.6, 3.2, 1.8),
                        Vec3(2.6, 3.2, 1.8),
                        Vec3(2.6, 3.2, 18.0),
                        Vec3(-2.6, 3.2, 18.0),
                    ],
                    [74.0 * flick, 84.0 * flick, 78.0 * flick],
                ),
                (
                    [
                        Vec3(-2.6, 0.0, 1.8),
                        Vec3(-2.6, 3.2, 1.8),
                        Vec3(-2.6, 3.2, 18.0),
                        Vec3(-2.6, 0.0, 18.0),
                    ],
                    [122.0 * flick, 134.0 * flick, 126.0 * flick],
                ),
                (
                    [
                        Vec3(2.6, 0.0, 1.8),
                        Vec3(2.6, 3.2, 1.8),
                        Vec3(2.6, 3.2, 18.0),
                        Vec3(2.6, 0.0, 18.0),
                    ],
                    [112.0 * flick, 124.0 * flick, 118.0 * flick],
                ),
                (
                    [
                        Vec3(-1.4, 0.0, 17.8),
                        Vec3(1.4, 0.0, 17.8),
                        Vec3(1.4, 2.6, 17.8),
                        Vec3(-1.4, 2.6, 17.8),
                    ],
                    [170.0 * flick, 58.0 * flick, 58.0 * flick],
                ),
            ];
            for &(pts, col) in surfaces {
                if let Some(q) = project_quad(pts, cam, pitch, yaw, w, h) {
                    fill_quad(img, w, h, q, col, 1.0);
                }
            }
            for z_i in (3..18).step_by(2) {
                let z = z_i as f32;
                if let Some(q) = project_quad(
                    [
                        Vec3(-2.55, 0.01, z),
                        Vec3(2.55, 0.01, z),
                        Vec3(2.55, 0.01, z + 0.14),
                        Vec3(-2.55, 0.01, z + 0.14),
                    ],
                    cam,
                    pitch,
                    yaw,
                    w,
                    h,
                ) {
                    fill_quad(
                        img,
                        w,
                        h,
                        q,
                        [52.0 * flick, 58.0 * flick, 54.0 * flick],
                        0.8,
                    );
                }
            }
            for &zl in &[6.5f32, 13.0] {
                if let Some(q) = project_quad(
                    [
                        Vec3(-0.75, 3.16, zl - 0.12),
                        Vec3(0.75, 3.16, zl - 0.12),
                        Vec3(0.75, 3.16, zl + 0.12),
                        Vec3(-0.75, 3.16, zl + 0.12),
                    ],
                    cam,
                    pitch,
                    yaw,
                    w,
                    h,
                ) {
                    fill_quad(
                        img,
                        w,
                        h,
                        q,
                        [210.0 * flick, 236.0 * flick, 220.0 * flick],
                        0.95,
                    );
                }
            }
            let fz = if spec.figure_animate {
                16.5 - 11.2 * u.powf(1.15)
            } else {
                12.0
            };
            if let Some(bq) = project_quad(
                [
                    Vec3(-0.42, 0.0, fz),
                    Vec3(0.42, 0.0, fz),
                    Vec3(0.30, 1.66, fz),
                    Vec3(-0.30, 1.66, fz),
                ],
                cam,
                pitch,
                yaw,
                w,
                h,
            ) {
                fill_quad(img, w, h, bq, [12.0, 8.0, 9.0], 0.96);
            }
            for (o, &v) in rgb.iter_mut().zip(img.iter()) {
                *o = v.clamp(0.0, 255.0) as u8;
            }
        }
        Scene3dPreset::RainyCourtyard | Scene3dPreset::BedroomWindow => {
            let ease = u * u * (3.0 - 2.0 * u);
            let cam = Vec3(0.18 * (t * 0.9).sin(), 16.5 - 1.3 * ease, -1.0 + 2.5 * ease);
            let pitch = 0.24 + 0.28 * ease;
            let yaw = 0.04 * (t * 0.65).sin();

            for y in 0..h {
                let ny = y as f32 / h as f32;
                let r = 18.0 + 36.0 * ny.powf(1.5);
                let g = 24.0 + 26.0 * ny.powf(1.4);
                let b = 38.0 + 30.0 * (1.0 - ny).powf(1.2);
                let row = y * w * 3;
                for x in 0..w {
                    let idx = row + x * 3;
                    img[idx] = r;
                    img[idx + 1] = g;
                    img[idx + 2] = b;
                }
            }
            if let Some(gq) = project_quad(
                [
                    Vec3(-35.0, 0.0, 4.0),
                    Vec3(35.0, 0.0, 4.0),
                    Vec3(35.0, 0.0, 55.0),
                    Vec3(-35.0, 0.0, 55.0),
                ],
                cam,
                pitch,
                yaw,
                w,
                h,
            ) {
                fill_quad(img, w, h, gq, [28.0, 32.0, 40.0], 1.0);
            }
            let blocks: &[(f32, f32, f32, f32, u32)] = &[
                (-22.0, -7.5, 23.0, 26.0, 11),
                (-6.0, 8.5, 25.0, 32.0, 22),
                (10.0, 24.0, 22.0, 24.0, 33),
            ];
            for &(bx0, bx1, by1, bz0, bseed) in blocks {
                if let Some(fq) = project_quad(
                    [
                        Vec3(bx0, 0.0, bz0),
                        Vec3(bx1, 0.0, bz0),
                        Vec3(bx1, by1, bz0),
                        Vec3(bx0, by1, bz0),
                    ],
                    cam,
                    pitch,
                    yaw,
                    w,
                    h,
                ) {
                    let shade = (78.0 - bz0 * 0.9).max(34.0);
                    fill_quad(
                        img,
                        w,
                        h,
                        fq,
                        [shade * 0.85, shade * 0.94, shade * 1.12],
                        1.0,
                    );
                    for r in 0..6 {
                        for c in 0..4 {
                            let roll = hash_u32(bseed * 1000 + r * 37 + c);
                            let wx0 = bx0 + 0.8 + c as f32 * ((bx1 - bx0 - 1.6) / 4.0);
                            let wy0 = 2.2 + r as f32 * 3.1;
                            if let Some(wq) = project_quad(
                                [
                                    Vec3(wx0, wy0, bz0 - 0.05),
                                    Vec3(wx0 + 1.15, wy0, bz0 - 0.05),
                                    Vec3(wx0 + 1.15, wy0 + 1.55, bz0 - 0.05),
                                    Vec3(wx0, wy0 + 1.55, bz0 - 0.05),
                                ],
                                cam,
                                pitch,
                                yaw,
                                w,
                                h,
                            ) {
                                let wcol = if roll < 0.06 {
                                    [235.0, 42.0, 38.0]
                                } else if roll < 0.22 {
                                    [205.0, 178.0, 112.0]
                                } else {
                                    [16.0, 20.0, 26.0]
                                };
                                fill_quad(img, w, h, wq, wcol, 0.92);
                            }
                        }
                    }
                }
            }

            let red_shift = ((u - 0.12) / 0.42).clamp(0.0, 1.0);
            let lr = 255.0
                * (spec.lamp_color_start[0] * (1.0 - red_shift)
                    + spec.lamp_color_end[0] * red_shift);
            let lg = 255.0
                * (spec.lamp_color_start[1] * (1.0 - red_shift)
                    + spec.lamp_color_end[1] * red_shift);
            let lb = 255.0
                * (spec.lamp_color_start[2] * (1.0 - red_shift)
                    + spec.lamp_color_end[2] * red_shift);
            let (hu, hv, hz) = project(Vec3(0.8, 6.8, 16.5), cam, pitch, yaw, w, h);
            let (bu, bv, bz) = project(Vec3(0.8, 0.0, 16.5), cam, pitch, yaw, w, h);
            if bz > 1.0 && hz > 1.0 {
                for y in 0..h {
                    let fy = y as f32;
                    let dv_b = (fy - bv) / (h as f32 * 0.20);
                    let dv_h = (fy - hv) / 160.0;
                    let row = y * w * 3;
                    for x in 0..w {
                        let fx = x as f32;
                        let du_b = (fx - bu) / (w as f32 * 0.28);
                        let puddle = (-(du_b * du_b + dv_b * dv_b) * 1.3).exp() * 0.80;
                        let du_h = (fx - hu) / 160.0;
                        let hd = (du_h * du_h + dv_h * dv_h).sqrt();
                        let halo = (-hd * 2.6).exp() * 1.10;
                        let m = puddle + halo;
                        if m > 0.005 {
                            let idx = row + x * 3;
                            img[idx] += lr * m;
                            img[idx + 1] += lg * m;
                            img[idx + 2] += lb * m;
                        }
                    }
                }
            }
            if let Some(cq) = project_quad(
                [
                    Vec3(-0.75, 0.12, 16.0),
                    Vec3(0.10, 0.12, 16.0),
                    Vec3(-0.02, 1.56, 16.0),
                    Vec3(-0.63, 1.56, 16.0),
                ],
                cam,
                pitch,
                yaw,
                w,
                h,
            ) {
                fill_quad(img, w, h, cq, [96.0, 14.0, 16.0], 0.98);
            }
            let open = if spec.curtain_open {
                (t / 1.75).clamp(0.0, 1.0).powf(1.25)
            } else {
                1.0
            };
            let cw = (w as f32 * (0.48 - 0.37 * open)) as usize;
            for y in 0..h {
                let row = y * w * 3;
                for x in 0..w {
                    let idx = row + x * 3;
                    if x < cw || x >= w - cw {
                        img[idx] = img[idx] * 0.08 + 12.0;
                        img[idx + 1] = img[idx + 1] * 0.08 + 11.0;
                        img[idx + 2] = img[idx + 2] * 0.08 + 14.0;
                    }
                    rgb[idx] = img[idx].clamp(0.0, 255.0) as u8;
                    rgb[idx + 1] = img[idx + 1].clamp(0.0, 255.0) as u8;
                    rgb[idx + 2] = img[idx + 2].clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Pure-Rust zero-dependency fallback 3D single-frame PNG preview renderer.
pub fn render_fallback_preview_png(
    spec: &Scene3dSpec,
    frame: u32,
    total_frames: u32,
    out_png: &Path,
) -> Result<()> {
    let w = spec.width as usize;
    let h = spec.height as usize;
    let mut img = vec![0.0f32; w * h * 3];
    let mut rgb = vec![0u8; w * h * 3];
    render_frame_rgb(
        spec,
        frame.min(total_frames.saturating_sub(1)),
        total_frames,
        &mut img,
        &mut rgb,
    );

    if let Some(parent) = out_png.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let mut out_img = RgbImage::new(spec.width, spec.height);
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 3;
            out_img.put_pixel(
                x as u32,
                y as u32,
                Rgb([rgb[idx], rgb[idx + 1], rgb[idx + 2]]),
            );
        }
    }
    out_img
        .save(out_png)
        .with_context(|| format!("Failed saving fallback preview PNG {}", out_png.display()))?;
    Ok(())
}

/// Pure-Rust zero-dependency fallback 3D animated MP4 renderer (piped to FFmpeg).
pub fn render_fallback_mp4(spec: &Scene3dSpec, total_frames: u32, out_mp4: &Path) -> Result<()> {
    if let Some(parent) = out_mp4.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let w = spec.width as usize;
    let h = spec.height as usize;

    let mut child = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-vcodec",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            &format!("{}x{}", spec.width, spec.height),
            "-r",
            &spec.fps.max(1).to_string(),
            "-i",
            "pipe:0",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "19",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(out_mp4)
        .stdin(Stdio::piped())
        .spawn()
        .context("Failed spawning ffmpeg for software3d fallback encoder")?;

    let mut stdin = child
        .stdin
        .take()
        .context("Failed capturing ffmpeg stdin")?;
    let mut img = vec![0.0f32; w * h * 3];
    let mut rgb = vec![0u8; w * h * 3];

    for f in 0..total_frames {
        render_frame_rgb(spec, f, total_frames, &mut img, &mut rgb);
        stdin.write_all(&rgb)?;
    }
    drop(stdin);
    let status = child.wait()?;
    if !status.success() {
        bail!("FFmpeg failed encoding software3d fallback MP4");
    }
    Ok(())
}
