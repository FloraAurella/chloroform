// Zero-dependency Rust 3D Perspective Outdoor & Corridor Renderer for `vstruc`.
// Generates two 1280x720@30fps 3D-modeled MP4 clips via FFmpeg pipe:
//   1. assets/outdoor_3d_courtyard.mp4: bedroom curtains parting -> 3D tilt-down onto wet red-lit courtyard
//   2. assets/outdoor_3d_entrance.mp4 : 3D apartment unit entrance CCTV corridor with approaching silhouette

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const W: usize = 1280;
const H: usize = 720;
const FPS: usize = 30;

#[derive(Clone, Copy)]
struct Vec3(f32, f32, f32);

fn project(p: Vec3, cam: Vec3, pitch: f32, yaw: f32, fov_deg: f32) -> (f32, f32, f32) {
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

    let f = (W as f32 * 0.5) / (fov_deg.to_radians() * 0.5).tan();
    let zs = z2.max(0.05);
    (W as f32 * 0.5 + (x2 / zs) * f, H as f32 * 0.5 - (y2 / zs) * f, z2)
}

fn fill_quad(img: &mut [f32], pts: [(f32, f32); 4], col: [f32; 3], alpha: f32) {
    let mut min_x = W as f32;
    let mut max_x = 0.0f32;
    let mut min_y = H as f32;
    let mut max_y = 0.0f32;
    for &(x, y) in &pts {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let x0 = (min_x.floor() as i32).clamp(0, (W - 1) as i32) as usize;
    let x1 = (max_x.ceil() as i32).clamp(0, (W - 1) as i32) as usize;
    let y0 = (min_y.floor() as i32).clamp(0, (H - 1) as i32) as usize;
    let y1 = (max_y.ceil() as i32).clamp(0, (H - 1) as i32) as usize;
    if x1 <= x0 || y1 <= y0 {
        return;
    }

    // Winding sign via shoelace area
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
        let row = y * W * 3;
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

fn project_quad(pts: [Vec3; 4], cam: Vec3, pitch: f32, yaw: f32) -> Option<[(f32, f32); 4]> {
    let mut out = [(0.0, 0.0); 4];
    for i in 0..4 {
        let (u, v, z) = project(pts[i], cam, pitch, yaw, 62.0);
        if z < 0.35 {
            return None;
        }
        out[i] = (u, v);
    }
    Some(out)
}

fn spawn_encoder(out_path: &Path) -> std::process::Child {
    Command::new("ffmpeg")
        .args([
            "-y", "-loglevel", "error",
            "-f", "rawvideo", "-vcodec", "rawvideo",
            "-pix_fmt", "rgb24",
            "-s", &format!("{}x{}", W, H),
            "-r", &FPS.to_string(),
            "-i", "pipe:0",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "18",
            "-pix_fmt", "yuv420p", "-movflags", "+faststart",
        ])
        .arg(out_path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("Failed spawning ffmpeg")
}

fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

fn render_courtyard(out_dir: &Path) {
    let out_path = out_dir.join("outdoor_3d_courtyard.mp4");
    let mut child = spawn_encoder(&out_path);
    let mut stdin = child.stdin.take().unwrap();
    let total_frames = FPS * 6; // 6.0s

    let blocks: &[(f32, f32, f32, f32, u32)] = &[
        (-22.0, -7.5, 23.0, 26.0, 11),
        (-6.0, 8.5, 25.0, 32.0, 22),
        (10.0, 24.0, 22.0, 24.0, 33),
        (-20.0, -12.0, 22.0, 11.0, 44),
        (12.0, 20.0, 22.0, 11.0, 55),
    ];

    let n_rain = 460usize;
    let rain: Vec<(f32, f32, f32)> = (0..n_rain)
        .map(|i| {
            let k = i as u32 * 3 + 17;
            (
                hash_u32(k) * 32.0 - 16.0,
                hash_u32(k + 1) * 26.0,
                2.5 + hash_u32(k + 2) * 32.0,
            )
        })
        .collect();

    let mut img = vec![0.0f32; W * H * 3];
    let mut rgb = vec![0u8; W * H * 3];

    for f in 0..total_frames {
        let t = f as f32 / FPS as f32;
        let u = f as f32 / (total_frames - 1) as f32;
        let ease = u * u * (3.0 - 2.0 * u);

        let cam = Vec3(0.18 * (t * 0.9).sin(), 16.5 - 1.3 * ease, -1.0 + 2.5 * ease);
        let pitch = 0.24 + 0.28 * ease; // positive pitch looks DOWN onto the 3D courtyard & streetlamp!
        let yaw = 0.04 * (t * 0.65).sin();

        // 1. Stormy midnight sky with moody cold blue-slate horizon & red light pollution
        for y in 0..H {
            let ny = y as f32 / H as f32;
            let r = 18.0 + 36.0 * ny.powf(1.5);
            let g = 24.0 + 26.0 * ny.powf(1.4);
            let b = 38.0 + 30.0 * (1.0 - ny).powf(1.2);
            let row = y * W * 3;
            for x in 0..W {
                let idx = row + x * 3;
                img[idx] = r;
                img[idx + 1] = g;
                img[idx + 2] = b;
            }
        }

        // 2. 3D Wet Asphalt Ground Plane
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
        ) {
            fill_quad(&mut img, gq, [28.0, 32.0, 40.0], 1.0);
        }

        // Perspective courtyard curbs & wet crosswalk bands
        for &xl in &[-4.5f32, 4.5, -11.0, 11.0] {
            if let Some(q) = project_quad(
                [
                    Vec3(xl - 0.18, 0.02, 5.0),
                    Vec3(xl + 0.18, 0.02, 5.0),
                    Vec3(xl + 0.18, 0.02, 34.0),
                    Vec3(xl - 0.18, 0.02, 34.0),
                ],
                cam,
                pitch,
                yaw,
            ) {
                fill_quad(&mut img, q, [58.0, 64.0, 76.0], 0.72);
            }
        }

        // 3. 3D Surrounding Apartment Blocks + Lit/Crimson Windows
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
            ) {
                let shade = (78.0 - bz0 * 0.9).max(34.0);
                fill_quad(&mut img, fq, [shade * 0.85, shade * 0.94, shade * 1.12], 1.0);

                let cols = (((bx1 - bx0) / 2.6) as usize).max(3);
                for r in 0..6 {
                    for c in 0..cols {
                        let roll = hash_u32(bseed * 1000 + (r as u32) * 37 + c as u32);
                        let wx0 = bx0 + 0.65 + c as f32 * ((bx1 - bx0 - 1.3) / cols as f32);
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
                        ) {
                            let wcol = if roll < 0.06 {
                                [235.0, 42.0, 38.0] // eerie crimson lit apartment!
                            } else if roll < 0.22 {
                                [205.0, 178.0, 112.0] // warm dim bedroom lamp
                            } else {
                                [16.0, 20.0, 26.0] // dark recessed window frame
                            };
                            fill_quad(&mut img, wq, wcol, 0.92);
                        }
                    }
                }
            }
        }

        // 4. 3D Streetlamp (shifting orange -> intense blood-red) + Volumetric Red Cone & Wet Puddle
        let lamp_x = 0.8f32;
        let lamp_z = 16.5f32;
        let lamp_h = 6.8f32;
        let red_shift = ((u - 0.12) / 0.42).clamp(0.0, 1.0);
        let flicker = if (2.1 < t && t < 2.24) || (4.3 < t && t < 4.42) {
            0.55
        } else {
            1.0
        };
        let lr = (235.0 + 20.0 * red_shift) * flicker;
        let lg = (135.0 * (1.0 - 0.82 * red_shift)) * flicker;
        let lb = (55.0 * (1.0 - 0.78 * red_shift)) * flicker;

        let (hu, hv, hz) = project(Vec3(lamp_x, lamp_h, lamp_z), cam, pitch, yaw, 62.0);
        let (bu, bv, bz) = project(Vec3(lamp_x, 0.0, lamp_z), cam, pitch, yaw, 62.0);

        if bz > 1.0 && hz > 1.0 {
            for y in 0..H {
                let fy = y as f32;
                let dv_b = (fy - bv) / (H as f32 * 0.20);
                let dv_h = (fy - hv) / 185.0;
                let streak_y = if fy > bv {
                    let sy = (fy - bv) / 210.0;
                    (-sy * sy).exp()
                } else {
                    0.0
                };
                let row = y * W * 3;
                for x in 0..W {
                    let fx = x as f32;
                    let du_b = (fx - bu) / (W as f32 * 0.30);
                    let puddle = (-(du_b * du_b + dv_b * dv_b) * 1.25).exp() * 0.85;
                    let sx = (fx - bu) / 36.0;
                    let streak = (-sx * sx).exp() * streak_y * 0.55;

                    let du_h = (fx - hu) / 185.0;
                    let hd = (du_h * du_h + dv_h * dv_h).sqrt();
                    let halo = (-hd * 2.5).exp() * 1.15 + (-hd * 0.9).exp() * 0.42;

                    let m = puddle + streak + halo;
                    if m > 0.004 {
                        let idx = row + x * 3;
                        img[idx] += lr * m;
                        img[idx + 1] += lg * m;
                        img[idx + 2] += lb * m;
                    }
                }
            }
        }

        // Lamp pole
        if let Some(pq) = project_quad(
            [
                Vec3(lamp_x - 0.10, 0.0, lamp_z),
                Vec3(lamp_x + 0.10, 0.0, lamp_z),
                Vec3(lamp_x + 0.07, lamp_h, lamp_z),
                Vec3(lamp_x - 0.07, lamp_h, lamp_z),
            ],
            cam,
            pitch,
            yaw,
        ) {
            fill_quad(&mut img, pq, [20.0, 18.0, 20.0], 1.0);
        }

        // 5. 3D Motionless Red-Raincoat Figure beneath the lamp (pale upturned face emerges after 3.4s!)
        let fx_w = lamp_x - 1.15;
        let fz_w = lamp_z - 0.55;
        if let Some(cq) = project_quad(
            [
                Vec3(fx_w - 0.44, 0.12, fz_w),
                Vec3(fx_w + 0.44, 0.12, fz_w),
                Vec3(fx_w + 0.30, 1.56, fz_w),
                Vec3(fx_w - 0.30, 1.56, fz_w),
            ],
            cam,
            pitch,
            yaw,
        ) {
            fill_quad(&mut img, cq, [96.0 * flicker, 12.0, 14.0], 0.98);
        }
        let (fhu, fhv, fhz) = project(Vec3(fx_w, 1.76, fz_w), cam, pitch, yaw, 62.0);
        if fhz > 1.0 {
            let rad = (185.0 / fhz).max(5.0);
            let r_hood2 = (rad * 1.25).powi(2);
            let r_face2 = (rad * 0.72).powi(2);
            let face_a = ((t - 3.3) / 0.85).clamp(0.0, 1.0);
            let y0 = ((fhv - rad * 1.4).floor() as i32).clamp(0, (H - 1) as i32) as usize;
            let y1 = ((fhv + rad * 1.4).ceil() as i32).clamp(0, (H - 1) as i32) as usize;
            let x0 = ((fhu - rad * 1.4).floor() as i32).clamp(0, (W - 1) as i32) as usize;
            let x1 = ((fhu + rad * 1.4).ceil() as i32).clamp(0, (W - 1) as i32) as usize;
            for y in y0..=y1 {
                let dy = y as f32 - fhv;
                let row = y * W * 3;
                for x in x0..=x1 {
                    let dx = x as f32 - fhu;
                    let d2 = dx * dx + dy * dy;
                    if d2 < r_hood2 {
                        let idx = row + x * 3;
                        img[idx] = 74.0 * flicker;
                        img[idx + 1] = 10.0;
                        img[idx + 2] = 12.0;
                        if face_a > 0.01 && d2 < r_face2 {
                            img[idx] = img[idx] * (1.0 - face_a) + 220.0 * face_a;
                            img[idx + 1] = img[idx + 1] * (1.0 - face_a) + 208.0 * face_a;
                            img[idx + 2] = img[idx + 2] * (1.0 - face_a) + 200.0 * face_a;
                        }
                    }
                }
            }
        }

        // 6. 3D Falling Rain Streaks
        for &(rx, ry0, rz) in &rain {
            let cy = (ry0 - t * 14.8).rem_euclid(26.0);
            let (u1, v1, z1) = project(Vec3(rx, cy + 0.50, rz), cam, pitch, yaw, 62.0);
            let (u2, v2, z2) = project(Vec3(rx + 0.08, cy, rz), cam, pitch, yaw, 62.0);
            if z1 < 1.2 || z2 < 1.2 {
                continue;
            }
            let steps = ((v2 - v1).abs().ceil() as i32).clamp(2, 16);
            let amp = (320.0 / z1).min(58.0);
            for s in 0..steps {
                let k = s as f32 / steps as f32;
                let px = (u1 + (u2 - u1) * k) as i32;
                let py = (v1 + (v2 - v1) * k) as i32;
                if px >= 0 && px < W as i32 && py >= 0 && py < H as i32 {
                    let idx = (py as usize * W + px as usize) * 3;
                    img[idx] += amp * 0.78;
                    img[idx + 1] += amp * 0.85;
                    img[idx + 2] += amp;
                }
            }
        }

        // 7. Foreground Dark Bedroom Parting Curtains (opening over first 1.75s) + Window Frame + Vignette
        let open = (t / 1.75).clamp(0.0, 1.0).powf(1.25);
        let cw = (W as f32 * (0.48 - 0.37 * open)) as usize;
        for y in 0..H {
            let ny = y as f32 / H as f32;
            let frame_bar = y < 22 || y >= H - 26;
            let row = y * W * 3;
            for x in 0..W {
                let idx = row + x * 3;
                if x < cw {
                    let fold = 0.72 + 0.28 * (x as f32 * 0.09).sin();
                    img[idx] = img[idx] * 0.07 + 12.0 * fold;
                    img[idx + 1] = img[idx + 1] * 0.07 + 11.0 * fold;
                    img[idx + 2] = img[idx + 2] * 0.07 + 14.0 * fold;
                } else if x >= W - cw {
                    let fold = 0.72 + 0.28 * ((W - x) as f32 * 0.09).sin();
                    img[idx] = img[idx] * 0.07 + 12.0 * fold;
                    img[idx + 1] = img[idx + 1] * 0.07 + 11.0 * fold;
                    img[idx + 2] = img[idx + 2] * 0.07 + 14.0 * fold;
                }
                if frame_bar {
                    img[idx] *= 0.16;
                    img[idx + 1] *= 0.16;
                    img[idx + 2] *= 0.16;
                }
                let nx = x as f32 / W as f32;
                let vig = (1.0 - 0.42 * (((nx - 0.5) * 1.4).powi(2) + ((ny - 0.5) * 1.4).powi(2)))
                    .clamp(0.35, 1.0);
                rgb[idx] = (img[idx] * vig).clamp(0.0, 255.0) as u8;
                rgb[idx + 1] = (img[idx + 1] * vig).clamp(0.0, 255.0) as u8;
                rgb[idx + 2] = (img[idx + 2] * vig).clamp(0.0, 255.0) as u8;
            }
        }

        stdin.write_all(&rgb).unwrap();
    }

    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
    println!("Rendered 3D outdoor courtyard -> {}", out_path.display());
}

fn render_entrance(out_dir: &Path) {
    let out_path = out_dir.join("outdoor_3d_entrance.mp4");
    let mut child = spawn_encoder(&out_path);
    let mut stdin = child.stdin.take().unwrap();
    let total_frames = FPS * 5; // 5.0s

    let cam = Vec3(0.0, 2.55, 0.0);
    let mut img = vec![0.0f32; W * H * 3];
    let mut rgb = vec![0u8; W * H * 3];

    for f in 0..total_frames {
        let t = f as f32 / FPS as f32;
        let u = f as f32 / (total_frames - 1) as f32;
        let pitch = -0.15;
        let yaw = 0.02 * (t * 0.8).sin();
        let flick = if (0.9 < t && t < 1.02) || (2.4 < t && t < 2.55) || (3.85 < t && t < 3.94) {
            0.25
        } else {
            1.0
        };

        for px in img.chunks_exact_mut(3) {
            px[0] = 8.0;
            px[1] = 10.0;
            px[2] = 9.0;
        }

        let surfaces: &[([Vec3; 4], [f32; 3])] = &[
            (
                [Vec3(-2.6, 0.0, 1.8), Vec3(2.6, 0.0, 1.8), Vec3(2.6, 0.0, 18.0), Vec3(-2.6, 0.0, 18.0)],
                [96.0 * flick, 108.0 * flick, 100.0 * flick],
            ),
            (
                [Vec3(-2.6, 3.2, 1.8), Vec3(2.6, 3.2, 1.8), Vec3(2.6, 3.2, 18.0), Vec3(-2.6, 3.2, 18.0)],
                [76.0 * flick, 86.0 * flick, 80.0 * flick],
            ),
            (
                [Vec3(-2.6, 0.0, 1.8), Vec3(-2.6, 3.2, 1.8), Vec3(-2.6, 3.2, 18.0), Vec3(-2.6, 0.0, 18.0)],
                [124.0 * flick, 136.0 * flick, 128.0 * flick],
            ),
            (
                [Vec3(2.6, 0.0, 1.8), Vec3(2.6, 3.2, 1.8), Vec3(2.6, 3.2, 18.0), Vec3(2.6, 0.0, 18.0)],
                [112.0 * flick, 124.0 * flick, 118.0 * flick],
            ),
            (
                [Vec3(-1.4, 0.0, 17.8), Vec3(1.4, 0.0, 17.8), Vec3(1.4, 2.6, 17.8), Vec3(-1.4, 2.6, 17.8)],
                [165.0 * flick, 62.0 * flick, 62.0 * flick],
            ),
        ];

        for &(pts, col) in surfaces {
            if let Some(q) = project_quad(pts, cam, pitch, yaw) {
                fill_quad(&mut img, q, col, 1.0);
            }
        }

        // Floor tile joints & wall molding bands for crisp 3D depth cues under CCTV contrast
        for z_i in (3..18).step_by(2) {
            let z = z_i as f32;
            if let Some(q) = project_quad(
                [Vec3(-2.55, 0.01, z), Vec3(2.55, 0.01, z), Vec3(2.55, 0.01, z + 0.14), Vec3(-2.55, 0.01, z + 0.14)],
                cam,
                pitch,
                yaw,
            ) {
                fill_quad(&mut img, q, [52.0 * flick, 58.0 * flick, 54.0 * flick], 0.82);
            }
            // Wall vertical pillars
            for &wx in &[-2.58f32, 2.58] {
                if let Some(wq) = project_quad(
                    [Vec3(wx, 0.0, z), Vec3(wx, 3.2, z), Vec3(wx, 3.2, z + 0.16), Vec3(wx, 0.0, z + 0.16)],
                    cam,
                    pitch,
                    yaw,
                ) {
                    fill_quad(&mut img, wq, [68.0 * flick, 76.0 * flick, 72.0 * flick], 0.78);
                }
            }
        }

        // Ceiling fluorescent tubes
        for &zl in &[6.5f32, 13.0] {
            if let Some(q) = project_quad(
                [Vec3(-0.75, 3.16, zl - 0.12), Vec3(0.75, 3.16, zl - 0.12), Vec3(0.75, 3.16, zl + 0.12), Vec3(-0.75, 3.16, zl + 0.12)],
                cam,
                pitch,
                yaw,
            ) {
                fill_quad(&mut img, q, [205.0 * flick, 232.0 * flick, 215.0 * flick], 0.95);
            }
        }

        // 3D Approaching Silhouette Walking Toward Camera (Z: 16.5 -> 5.0)
        let fz = 16.5 - 11.4 * u.powf(1.15);
        let bob = 0.06 * (t * 5.2).sin().abs();
        let fx = 0.08 * (t * 2.6).sin();
        if let Some(bq) = project_quad(
            [
                Vec3(fx - 0.42, 0.0, fz),
                Vec3(fx + 0.42, 0.0, fz),
                Vec3(fx + 0.30, 1.62 + bob, fz),
                Vec3(fx - 0.30, 1.62 + bob, fz),
            ],
            cam,
            pitch,
            yaw,
        ) {
            fill_quad(&mut img, bq, [10.0, 6.0, 7.0], 0.96);
        }
        let (hu, hv, hz) = project(Vec3(fx, 1.84 + bob, fz), cam, pitch, yaw, 62.0);
        if hz > 0.5 {
            let rad = (210.0 / hz).max(6.0);
            let r2 = rad * rad;
            let er2 = (rad * 0.15).max(1.8).powi(2);
            let y0 = ((hv - rad - 2.0).floor() as i32).clamp(0, (H - 1) as i32) as usize;
            let y1 = ((hv + rad + 2.0).ceil() as i32).clamp(0, (H - 1) as i32) as usize;
            let x0 = ((hu - rad - 2.0).floor() as i32).clamp(0, (W - 1) as i32) as usize;
            let x1 = ((hu + rad + 2.0).ceil() as i32).clamp(0, (W - 1) as i32) as usize;
            for y in y0..=y1 {
                let dy = y as f32 - hv;
                let row = y * W * 3;
                for x in x0..=x1 {
                    let dx = x as f32 - hu;
                    if dx * dx + dy * dy < r2 {
                        let idx = row + x * 3;
                        img[idx] = 12.0;
                        img[idx + 1] = 8.0;
                        img[idx + 2] = 9.0;
                        if fz < 10.8 {
                            let dx1 = x as f32 - (hu - rad * 0.28);
                            let dx2 = x as f32 - (hu + rad * 0.28);
                            if dx1 * dx1 + dy * dy < er2 || dx2 * dx2 + dy * dy < er2 {
                                img[idx] = 220.0;
                                img[idx + 1] = 232.0;
                                img[idx + 2] = 224.0;
                            }
                        }
                    }
                }
            }
        }

        for (o, &v) in rgb.iter_mut().zip(img.iter()) {
            *o = v.clamp(0.0, 255.0) as u8;
        }
        stdin.write_all(&rgb).unwrap();
    }

    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
    println!("Rendered 3D entrance corridor -> {}", out_path.display());
}

fn main() {
    let out_dir = Path::new("projects/wechat_midnight_rules/assets");
    std::fs::create_dir_all(out_dir).unwrap();
    render_courtyard(out_dir);
    render_entrance(out_dir);
}
