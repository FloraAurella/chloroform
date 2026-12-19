use anyhow::{Context, Result};
use image::{ImageBuffer, Rgb};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

const WALLPAPER_FILENAME: &str = "xp_bliss_photo_v3.png";
const WP_W: u32 = 1920;
const WP_H: u32 = 1080;

/// Ensures a cached, pure-Rust procedurally synthesized photorealistic 2000s sunlit rolling-hill
/// desktop wallpaper exists on disk, returning its path for crisp high-zoom rendering.
pub fn ensure_procedural_bliss_wallpaper(cache_dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(cache_dir)
        .with_context(|| format!("Failed creating cache dir {}", cache_dir.display()))?;
    let out_path = cache_dir.join(WALLPAPER_FILENAME);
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
                let (r, g, b) = sample_bliss_pixel(u, v, x as u32, y as u32);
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
fn sample_bliss_pixel(u: f32, v: f32, px: u32, py: u32) -> (u8, u8, u8) {
    // 1. Rolling terrain profile heights (normalized screen Y, smaller = higher)
    let ridge_y =
        0.665 - 0.045 * ((u - 0.86) * 4.5).cos().max(0.0) - 0.018 * fbm2(u * 6.5 + 1.3, 2.7, 4)
            + 0.025 * (1.0 - smoothstep(0.65, 1.0, u));

    let back_hill_y = 0.638 + 0.048 * (u * 3.1 - 0.4).sin() - 0.020 * ((u - 0.25) * 4.0).cos()
        + 0.008 * fbm2(u * 5.0 + 4.1, 1.2, 3);

    // Classic iconic sunlit foreground rolling hill sloping from mid-left down toward right valley
    let front_hill_y = 0.565 + 0.125 * smoothstep(0.0, 0.88, u) - 0.032 * (u * 4.2 + 0.5).sin()
        + 0.005 * fbm2(u * 7.0 + 9.2, 3.4, 3);

    let grain = (hash2d(px, py) - 0.5) * 0.010;

    // 2. Sky + Perspective Volumetric Cumulus Clouds
    let sky_t = (v / 0.72).clamp(0.0, 1.0);
    let mut col = sky_gradient(sky_t);

    if v < front_hill_y + 0.02 {
        // Gentle perspective cloud plane + volumetric cumulus billows (avoid over-squashing into streaks)
        let elev = (0.94 - v * 0.58).max(0.32);
        let cx = (u - 0.45) / elev * 1.45 + 2.4;
        let cy = (v * 1.95) / elev + 1.1;

        let warp_x = fbm2(cx * 0.65 + 2.1, cy * 0.65 + 0.7, 4) * 0.78;
        let warp_y = fbm2(cx * 0.65 + 8.3, cy * 0.65 + 5.1, 4) * 0.62;

        // Sculpted cumulus cloud banks + natural ragged fBm billow edges
        let billow = fbm2(cx * 0.92 + warp_x, cy * 1.05 + warp_y, 5);
        let puffs = fbm2(cx * 2.35 - warp_y * 0.45, cy * 2.45 + warp_x * 0.45, 4);
        let cirrus_n = fbm2(cx * 0.48 + u * 1.6, cy * 1.55, 4);

        // Iconic sunlit cumulus clusters floating in mid-right & upper sky
        let c1 = (-(((u - 0.76) / 0.24).powi(2) + ((v - 0.34) / 0.16).powi(2))).exp();
        let c2 = (-(((u - 0.52) / 0.20).powi(2) + ((v - 0.46) / 0.13).powi(2))).exp();
        let c3 = (-(((u - 0.88) / 0.22).powi(2) + ((v - 0.14) / 0.14).powi(2))).exp();
        let c4 = (-(((u - 0.28) / 0.22).powi(2) + ((v - 0.28) / 0.14).powi(2))).exp() * 0.75;
        let bank = (c1 + c2 * 0.9 + c3 * 0.85 + c4).clamp(0.0, 1.35);

        let density_raw = billow * 0.62 + puffs * 0.26 + bank * 0.44 - 0.64;
        let cloud_alpha = smoothstep(0.0, 0.28, density_raw);

        // Directional sunlit rim shading (sun high upper-left)
        let d_sun = fbm2((cx - 0.12) * 0.92 + warp_x, (cy - 0.16) * 1.05 + warp_y, 4) * 0.62
            + fbm2(
                (cx - 0.12) * 2.35 - warp_y * 0.45,
                (cy - 0.16) * 2.45 + warp_x * 0.45,
                3,
            ) * 0.26
            + bank * 0.44
            - 0.64;
        let lit = ((density_raw - d_sun) * 4.2 + 0.64 - v * 0.22).clamp(0.0, 1.0);

        // Cool atmospheric blue-gray underside vs pure sunlit white cumulus crown
        let c_shadow = [0.62, 0.73, 0.86];
        let c_bright = [1.0, 0.996, 0.99];
        let cloud_col = lerp3(c_shadow, c_bright, smoothstep(0.10, 0.82, lit));

        // Delicate wispy cirrus trails across high cobalt sky
        let cirrus_a = smoothstep(0.58, 0.84, cirrus_n) * 0.26 * (1.0 - sky_t * 0.40);
        col = lerp3(col, [0.92, 0.96, 1.0], cirrus_a);

        // Soft horizon blend
        let horiz_fade = 1.0 - smoothstep(0.56, 0.72, v) * 0.25;
        col = lerp3(col, cloud_col, (cloud_alpha * horiz_fade).clamp(0.0, 0.98));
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
        let micro_sparkle = value_noise(u * 420.0, v * 580.0);

        // Sunlit upper-left ridge vs lush deep shadowed lower-right trough
        let sun_slope = (1.0 - h_depth * 0.55) * (0.72 + 0.34 * (1.0 - u * 0.65));
        let cloud_shadow = smoothstep(0.32, 0.74, macro_shade);

        let dark_grass = [0.16, 0.37, 0.055];
        let mid_grass = [0.34, 0.60, 0.095];
        let bright_grass = [0.56, 0.78, 0.16];
        let golden_tip = [0.74, 0.87, 0.28];

        let base_tone = (sun_slope * 0.68 + cloud_shadow * 0.38 - 0.12).clamp(0.0, 1.0);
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
            smoothstep(0.70, 0.96, micro_sparkle) * (0.14 + 0.16 * h_depth),
        );

        // Subtle distant atmospheric warmth right along the hill crest
        let crest_haze = (1.0 - smoothstep(0.0, 0.07, h_depth)) * 0.10;
        gcol = lerp3(gcol, [0.55, 0.74, 0.54], crest_haze);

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
    let zenith = [0.11, 0.35, 0.83];
    let mid = [0.27, 0.53, 0.91];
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
