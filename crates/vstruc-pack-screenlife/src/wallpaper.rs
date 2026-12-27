use anyhow::{Context, Result};
use image::{ImageBuffer, Rgb};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

const WALLPAPER_FILENAME: &str = "xp_bliss_meadow_v5.png";
const WP_W: u32 = 1920;
const WP_H: u32 = 1080;

/// Ensures a cached, pure-Rust procedurally synthesized photorealistic 2000s sunlit rolling-hill
/// desktop wallpaper exists on disk, returning its path for crisp high-zoom rendering.
pub fn ensure_procedural_bliss_wallpaper(cache_dir: &Path) -> Result<PathBuf> {
    cached_meadow(cache_dir, false)
}

pub(crate) fn qingchuan(cache_dir: &Path) -> Result<PathBuf> {
    cached_meadow(cache_dir, true)
}

/// Ensures a cached procedural Mac OS X Snow Leopard–inspired cosmic Aurora wallpaper.
pub fn ensure_macos_aurora_wallpaper(cache_dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(cache_dir)
        .with_context(|| format!("Failed creating cache dir {}", cache_dir.display()))?;
    let out_path = cache_dir.join("macos_aurora_v1.png");
    if out_path.exists() {
        return Ok(out_path.canonicalize().unwrap_or(out_path));
    }
    let mut rgb = vec![0u8; (WP_W * WP_H * 3) as usize];
    let row_stride = (WP_W * 3) as usize;
    rgb.par_chunks_mut(row_stride)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / (WP_H - 1) as f32;
            for x in 0..WP_W as usize {
                let u = x as f32 / (WP_W - 1) as f32;
                let (r, g, b) = sample_aurora_pixel(u, v, x as u32, y as u32);
                let idx = x * 3;
                row[idx] = r;
                row[idx + 1] = g;
                row[idx + 2] = b;
            }
        });
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_raw(WP_W, WP_H, rgb).context("Failed building aurora wallpaper")?;
    img.save(&out_path)?;
    Ok(out_path.canonicalize().unwrap_or(out_path))
}

/// Ensures a cached procedural classic Mac OS X Tiger/Panther Aqua blue silk-wave wallpaper.
pub fn ensure_macos_aqua_wave_wallpaper(cache_dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(cache_dir)
        .with_context(|| format!("Failed creating cache dir {}", cache_dir.display()))?;
    let out_path = cache_dir.join("macos_aqua_wave_v1.png");
    if out_path.exists() {
        return Ok(out_path.canonicalize().unwrap_or(out_path));
    }
    let mut rgb = vec![0u8; (WP_W * WP_H * 3) as usize];
    let row_stride = (WP_W * 3) as usize;
    rgb.par_chunks_mut(row_stride)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / (WP_H - 1) as f32;
            for x in 0..WP_W as usize {
                let u = x as f32 / (WP_W - 1) as f32;
                let wave1 = (u * 5.2 + v * 3.1 + 0.4 * (v * 8.0).sin()).sin() * 0.5 + 0.5;
                let wave2 = (u * 2.8 - v * 4.5 + 0.35 * (u * 6.0).cos()).sin() * 0.5 + 0.5;
                let silk = (wave1 * 0.58 + wave2 * 0.42).powf(1.3);
                let glow = (1.0 - ((u - 0.55).hypot(v - 0.35) * 1.15).min(1.0)).powf(1.6);
                let r = (14.0 + silk * 44.0 + glow * 52.0).clamp(0.0, 255.0) as u8;
                let g = (76.0 + silk * 92.0 + glow * 64.0).clamp(0.0, 255.0) as u8;
                let b = (158.0 + silk * 78.0 + glow * 26.0).clamp(0.0, 255.0) as u8;
                let idx = x * 3;
                row[idx] = r;
                row[idx + 1] = g;
                row[idx + 2] = b;
            }
        });
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_raw(WP_W, WP_H, rgb).context("Failed building aqua wave wallpaper")?;
    img.save(&out_path)?;
    Ok(out_path.canonicalize().unwrap_or(out_path))
}

#[inline]
fn sample_aurora_pixel(u: f32, v: f32, px: u32, py: u32) -> (u8, u8, u8) {
    // Deep cosmic indigo base + sweeping Snow Leopard magenta/violet/cyan nebula ribbon + starfield
    let mut r = 0.03 + 0.08 * (1.0 - v) + 0.05 * u;
    let mut g = 0.04 + 0.06 * (1.0 - v);
    let mut b = 0.14 + 0.18 * (1.0 - v * 0.65);

    let curve_y = 0.56 - 0.24 * (u * 3.1 - 0.6).sin() + 0.08 * fbm2(u * 4.0 + 1.2, v * 3.5, 4);
    let dist = (v - curve_y).abs();
    let ribbon = (-dist * 7.2).exp();
    let veil = (-((v - (curve_y - 0.12)).abs()) * 4.5).exp()
        * (0.55 + 0.45 * fbm2(u * 6.5, v * 5.0 + 2.1, 4));
    let pink_w = (0.35 + 0.65 * (u * 2.4 + 0.5).sin().max(0.0)) * ribbon;
    let cyan_w = (0.40 + 0.60 * (u * 2.1 - 1.1).cos().max(0.0)) * veil;

    r += pink_w * 0.68 + cyan_w * 0.22 + veil * 0.16;
    g += pink_w * 0.18 + cyan_w * 0.46 + ribbon * 0.12;
    b += pink_w * 0.54 + cyan_w * 0.66 + ribbon * 0.34;

    // Subtle crisp starfield in upper dark space
    let star_h = hash2d(px / 2, py / 2);
    if star_h > 0.9968 {
        let twinkle = ((star_h - 0.9968) / 0.0032).powf(1.5) * (0.55 + 0.45 * (1.0 - v));
        r += twinkle * 0.95;
        g += twinkle * 0.95;
        b += twinkle * 1.0;
    }

    let grain = (hash2d(px, py) - 0.5) * 0.012;
    (
        ((r + grain).clamp(0.0, 1.0) * 255.0) as u8,
        ((g + grain).clamp(0.0, 1.0) * 255.0) as u8,
        ((b + grain).clamp(0.0, 1.0) * 255.0) as u8,
    )
}
fn cached_meadow(cache_dir: &Path, qc: bool) -> Result<PathBuf> {
    std::fs::create_dir_all(cache_dir)
        .with_context(|| format!("Failed creating cache dir {}", cache_dir.display()))?;
    let out_path = cache_dir.join(if qc {
        "qingchuan_summer_v2.png"
    } else {
        WALLPAPER_FILENAME
    });
    if out_path.exists() {
        return Ok(out_path.canonicalize().unwrap_or(out_path));
    }

    let mut rgb = vec![0u8; (WP_W * WP_H * 3) as usize];
    let row_stride = (WP_W * 3) as usize;

    rgb.par_chunks_mut(row_stride)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / (WP_H - 1) as f32;
            for x in 0..WP_W as usize {
                let u = x as f32 / (WP_W - 1) as f32;
                let (r, g, b) = sample_bliss_pixel(u, v, x as u32, y as u32, qc);
                let idx = x * 3;
                row[idx] = r;
                row[idx + 1] = g;
                row[idx + 2] = b;
            }
        });

    let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
        ImageBuffer::from_raw(WP_W, WP_H, rgb).context("Failed building wallpaper buffer")?;
    img.save(&out_path)
        .with_context(|| format!("Failed saving wallpaper {}", out_path.display()))?;
    Ok(out_path.canonicalize().unwrap_or(out_path))
}

#[inline]
fn sample_bliss_pixel(u: f32, v: f32, px: u32, py: u32, qc: bool) -> (u8, u8, u8) {
    // 1. Rolling terrain profile heights (normalized screen Y, smaller = higher)
    let ridge_y =
        0.665 - 0.045 * ((u - 0.86) * 4.5).cos().max(0.0) - 0.052 * fbm2(u * 11.5 + 1.3, 2.7, 7)
            + 0.025 * (1.0 - smoothstep(0.65, 1.0, u));

    let back_hill_y = 0.628 + 0.048 * (u * 3.1 - 0.4).sin() - 0.020 * ((u - 0.25) * 4.0).cos()
        + 0.008 * fbm2(u * 5.0 + 4.1, 1.2, 3);

    // Classic iconic sunlit foreground rolling hill sloping from mid-left down toward right valley
    let front_hill_y = 0.524 + 0.162 * smoothstep(0.0, 0.88, u) - 0.032 * (u * 4.2 + 0.5).sin()
        + 0.009 * fbm2(u * 7.0 + 9.2, 3.4, 3);

    let ridge_y = if qc {
        ridge_y - 0.047 - 0.027 * (u * 19.).sin() - 0.021 * fbm2(u * 32., 1.8, 5)
    } else {
        ridge_y
    };
    let front_hill_y = if qc {
        front_hill_y + 0.037 * (u * 6.4 + 1.3).cos() + 0.02
    } else {
        front_hill_y
    };
    let grain = (hash2d(px, py) - 0.5) * 0.010;

    // 2. Sky + Perspective Volumetric Cumulus Clouds
    let sky_t = (v / 0.72).clamp(0.0, 1.0);
    let mut col = sky_gradient(sky_t);

    if v < front_hill_y + 0.02 {
        // Separate banks and rounded towers, with progressively tighter texture
        // towards the horizon. The wind bends the high edges towards the east.
        let scale = (1.0 - v).max(0.28);
        let x = (u - 0.5) * 10. / scale;
        let y = v * 5.5 / scale;
        let x = if qc {
            x + 0.46 * (y * 2.3).sin() + 3.2
        } else {
            x
        };
        let turbulence = fbm2(x + 1.5, y, 7) - 0.5;
        let detail = fbm2(x * 3.6, y * 4.2, 5) - 0.5;
        let puffs = [
            (0.09, 0.33, 0.15, 0.065),
            (0.18, 0.30, 0.073, 0.085),
            (0.26, 0.345, 0.097, 0.039),
            (0.43, 0.136, 0.080, 0.028),
            (0.53, 0.12, 0.064, 0.026),
            (0.65, 0.35, 0.104, 0.049),
            (0.75, 0.31, 0.108, 0.093),
            (0.81, 0.245, 0.078, 0.12),
            (0.90, 0.29, 0.140, 0.079),
            (0.99, 0.21, 0.087, 0.105),
            (0.49, 0.485, 0.185, 0.041),
            (0.36, 0.46, 0.055, 0.054),
            (0.90, 0.526, 0.19, 0.04),
        ];
        let mut max_d = -10.0_f32;
        let mut ds = [(0.0_f32, 0.0_f32); 13];
        for (idx, (cx, cy, rx, ry)) in puffs.into_iter().enumerate() {
            let dy = (v - cy) / ry;
            let d = 1. - ((u - cx + (v - cy) * 0.32) / rx).powi(2) - dy * dy;
            ds[idx] = (d, dy);
            if d > max_d {
                max_d = d;
            }
        }
        // Smooth-max + softmax shading eliminates curved ellipse-boundary seams inside overlapping clouds.
        let k = 5.5_f32;
        let mut w_sum = 0.0_f32;
        let mut shade_sum = 0.0_f32;
        for &(d, dy) in &ds {
            let w = ((d - max_d) * k).clamp(-20.0, 0.0).exp();
            w_sum += w;
            shade_sum += w * dy;
        }
        let density = (max_d + w_sum.max(1e-5).ln() / k - 0.06).max(-1.0);
        let shade = (shade_sum / w_sum.max(1e-5)).clamp(-1.0, 1.0);
        let billow = turbulence * 3.8 + detail * 1.45;
        let alpha = smoothstep(-0.53, 0.51, density + billow);
        let light = (0.74 - shade * 0.34 - turbulence * 0.58 + detail * 0.38).clamp(0., 1.);
        let cloud = lerp3([0.52, 0.65, 0.84], [1., 1., 0.995], light);
        let wisps = fbm2(x * 0.38, y * 3.7 + 2. * turbulence, 5);
        col = lerp3(col, [0.84, 0.92, 1.], smoothstep(0.51, 0.88, wisps) * 0.39);
        col = lerp3(col, cloud, alpha * 0.98);
    }

    // 3. Distant blue-green foothills ridge (visible right-side beyond meadow)
    if v >= ridge_y && v < front_hill_y + 0.004 {
        let depth = ((v - ridge_y) / 0.14).clamp(0.0, 1.0);
        let ridge_tex = fbm2(u * 26.0, v * 34.0, 4);
        let ridge_top = [0.27, 0.41, 0.58];
        let ridge_bot = [0.21, 0.36, 0.46];
        let mut rcol = lerp3(ridge_top, ridge_bot, depth);
        // Subtle distant tree patches
        let patch = smoothstep(0.45, 0.72, ridge_tex);
        rcol = lerp3(rcol, [0.16, 0.29, 0.36], patch * 0.38);
        let edge_aa = smoothstep(ridge_y, ridge_y + 0.0025, v);
        if qc {
            let near = ridge_y + 0.036 + 0.028 * (u * 24.).cos() + 0.008 * fbm2(u * 100., 1.5, 4);
            let mist = lerp3([0.46, 0.60, 0.71], [0.75, 0.86, 0.90], depth);
            rcol = lerp3(
                mist,
                lerp3(rcol, [0.2, 0.47, 0.4], 0.35),
                smoothstep(near, near + 0.002, v),
            );
        }
        col = lerp3(col, rcol, edge_aa);
    }

    // 4. Mid-ground rolling green hill (back meadow)
    if v >= back_hill_y && v < front_hill_y + 0.004 {
        let depth = ((v - back_hill_y) / 0.18).clamp(0.0, 1.0);
        let g_tex = fbm2(u * 55.0, v * 120.0, 4);
        let m_col = lerp3([0.33, 0.55, 0.16], [0.21, 0.42, 0.10], depth);
        let m_lit = lerp3(m_col, [0.47, 0.68, 0.21], g_tex * 0.42);
        // Atmospheric blue-haze tint on back hill
        let hazy = lerp3(m_lit, [0.44, 0.62, 0.72], 0.16 * (1.0 - depth));
        let edge_aa = smoothstep(back_hill_y, back_hill_y + 0.0025, v);
        col = lerp3(col, hazy, edge_aa);
    }

    // 5. Iconic Sunlit Foreground Rolling Grass Meadow (rich perspective grass-blade texture!)
    if v >= front_hill_y {
        let h_depth = ((v - front_hill_y) / (1.0 - front_hill_y).max(0.08)).clamp(0.0, 1.0);
        // Perspective foreshortening: grass blades look finer near crest and fuller near bottom
        let persp = 1.0 / (0.14 + h_depth * 0.92);
        let gx = u * 18.0 * persp;
        let gy = h_depth * 34.0;

        // Organic meadow contour waves & sunlit swaths (like real California grass hillsides)
        let macro_shade = fbm2(u * 4.6 + 1.1, h_depth * 3.8 + 0.5, 4);
        let contour_stripes = fbm2(u * 14.0, h_depth * 42.0 + u * 6.0, 3);
        let fine_blades = fbm2(gx * 4.5, gy * 11.0, 3);
        let micro_sparkle = value_noise(u * 1230.0 + v * 155., v * 436.0);

        // Sunlit upper-left ridge vs lush deep shadowed lower-right trough
        let sun_slope = (1.0 - h_depth * 0.55) * (0.72 + 0.34 * (1.0 - u * 0.65));
        let cloud_shadow = smoothstep(0.32, 0.74, macro_shade);

        let dark_grass = [0.055, 0.255, 0.046];
        let mid_grass = [0.28, 0.594, 0.056];
        let bright_grass = [0.62, 0.83, 0.18];
        let golden_tip = [0.74, 0.87, 0.28];

        let base_tone = (sun_slope * 0.76 + cloud_shadow * 0.51 - 0.19
            + (contour_stripes - 0.5) * 0.19)
            .clamp(0.0, 1.0);
        let mut gcol = if base_tone < 0.55 {
            lerp3(dark_grass, mid_grass, base_tone / 0.55)
        } else {
            lerp3(mid_grass, bright_grass, (base_tone - 0.55) / 0.45)
        };

        // Layered horizontal contour ripples + vertical grass-blade contrast
        gcol = lerp3(gcol, dark_grass, (1.0 - contour_stripes) * 0.22);
        gcol = lerp3(
            gcol,
            bright_grass,
            (fine_blades - 0.42).clamp(0.0, 1.0) * 0.38,
        );
        gcol = lerp3(
            gcol,
            golden_tip,
            smoothstep(0.70, 0.96, micro_sparkle) * (0.19 + 0.43 * h_depth),
        );

        // Subtle distant atmospheric warmth right along the hill crest
        let crest_haze = (1.0 - smoothstep(0.0, 0.07, h_depth)) * 0.10;
        gcol = lerp3(gcol, [0.55, 0.74, 0.54], crest_haze);

        if qc {
            let shade = smoothstep(0.36, 0.66, fbm2(3.6 * u + 2.2, 7.1 * v + 0.9 * u, 5));
            let tuft = value_noise(u * 1700. + v * 370. + contour_stripes * 4., v * 340.);
            let blades = smoothstep(0.51, 0.97, tuft) * h_depth;
            gcol = lerp3(gcol, [0.023, 0.20, 0.125], shade * 0.40);
            gcol = lerp3(gcol, [0.88, 0.9, 0.31], blades * 0.34);
        }
        // Soft anti-aliased grass crest silhouette
        let edge_aa = smoothstep(front_hill_y, front_hill_y + 0.0022, v);
        col = lerp3(col, gcol, edge_aa);
    }

    let r = ((col[0] + grain).clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = ((col[1] + grain).clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = ((col[2] + grain).clamp(0.0, 1.0) * 255.0).round() as u8;
    (r, g, b)
}

#[inline]
fn sky_gradient(t: f32) -> [f32; 3] {
    let zenith = [0.034, 0.24, 0.685];
    let mid = [0.20, 0.54, 0.947];
    let horizon = [0.66, 0.82, 0.97];
    if t < 0.52 {
        lerp3(zenith, mid, smoothstep(0.0, 0.52, t))
    } else {
        lerp3(mid, horizon, smoothstep(0.52, 1.0, t))
    }
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash2d(x: u32, y: u32) -> f32 {
    let mut n = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        ^ 0x5BF0_3635;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn value_noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let a = hash2d(ix as u32, iy as u32);
    let b = hash2d((ix + 1) as u32, iy as u32);
    let c = hash2d(ix as u32, (iy + 1) as u32);
    let d = hash2d((ix + 1) as u32, (iy + 1) as u32);

    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
}

#[inline]
fn fbm2(mut x: f32, mut y: f32, octaves: usize) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    for _ in 0..octaves {
        sum += amp * value_noise(x, y);
        norm += amp;
        // Slight rotation per octave eliminates grid alignment artifacts
        let nx = x * 1.68 - y * 1.12 + 13.7;
        let ny = x * 1.12 + y * 1.68 + 7.3;
        x = nx;
        y = ny;
        amp *= 0.5;
    }
    sum / norm.max(1e-5)
}
