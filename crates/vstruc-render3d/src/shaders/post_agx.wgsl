// Milestone 6: Cinema HDR Atmospheric Grading & Optical Lens Filter Post-Processing Pass
// Pipeline:
//   Optical Lens Distortion -> Chromatic Aberration -> Depth-Based Aerial Perspective
//   -> HDR Bloom + Black Pro-Mist Diffusion + 35mm Film Halation + Anamorphic Horizontal Streaks
//   -> White Balance (Temperature/Tint) -> Exposure -> AgX / ACES / Reinhard Tone Mapping
//   -> 3-Way Lift/Gamma/Gain -> Split Toning -> Clarity -> Vibrance/Saturation/Contrast/Black Lift
//   -> Hardware Trilinear 3D .cube LUT -> Colored Vignette -> Luminance-Weighted 35mm Film Grain -> sRGB.

struct PostUniforms {
    inv_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    cam_pos_motion: vec4<f32>,  // xyz = cam_pos, w = shutter_scale (0 = off)
    motion_cfg: vec4<f32>,      // x = sample_count, y = max_blur_px, z = 0, w = 0
    params0: vec4<f32>,         // x = exposure_mult, y = bloom_intensity, z = vignette, w = chroma_aberration
    params1: vec4<f32>,         // x = tone_map_mode, y = saturation, z = contrast, w = vibrance
    wb_grade: vec4<f32>,        // x = temperature, y = tint, z = black_lift, w = clarity
    optical0: vec4<f32>,        // x = halation_intensity, y = promist_intensity, z = anamorphic_flare, w = lens_distortion
    optical1: vec4<f32>,        // x = film_grain, y = lut_intensity, z = lut_size, w = time_seed
    shadow_tint_s: vec4<f32>,   // rgb = shadow_tint, w = shadow_tint_strength
    highlight_tint_s: vec4<f32>,// rgb = highlight_tint, w = highlight_tint_strength
    lift_v: vec4<f32>,          // rgb = lift, w = 0
    gamma_v: vec4<f32>,         // rgb = gamma, w = 0
    gain_v: vec4<f32>,          // rgb = gain, w = 0
    anamorphic_col: vec4<f32>,  // rgb = anamorphic_tint, w = 0
    vignette_col: vec4<f32>,    // rgb = vignette_color, w = 0
    aerial_col_d: vec4<f32>,    // rgb = aerial_tint, w = aerial_density
    depth_cfg: vec4<f32>,       // x = aerial_start_m, y = depth_mode (0=NDC, 1=linear), z = near, w = far
    res_info: vec4<f32>,        // x = width, y = height, z = 1/w, w = 1/h
}

@group(0) @binding(0) var<uniform> post: PostUniforms;
@group(0) @binding(1) var hdr_tex: texture_2d<f32>;
@group(0) @binding(2) var bloom_tex: texture_2d<f32>;
@group(0) @binding(3) var promist_tex: texture_2d<f32>;
@group(0) @binding(4) var anamorphic_tex: texture_2d<f32>;
@group(0) @binding(5) var depth_tex: texture_2d<f32>;
@group(0) @binding(6) var lut_tex: texture_3d<f32>;
@group(0) @binding(7) var lin_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    let p = pts[vi];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

// Troy Sobotka / Blender AgX Filmic Tone Mapping
fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return   15.5     * x4 * x2
           - 40.14    * x4 * x
           + 31.96    * x4
           - 6.868    * x2 * x
           + 0.4298   * x2
           + 0.1191   * x
           - 0.00232;
}

fn tonemap_agx(color_in: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.842479062253094,  0.0423282422610123, 0.0423756549057051),
        vec3<f32>(0.0784335999999992, 0.878468636469772,  0.0784336),
        vec3<f32>(0.0792237451477643, 0.0791661274605434, 0.879142973793104),
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>( 1.19687900512017,   -0.0528968517574562, -0.0529716355144438),
        vec3<f32>(-0.0980208811401368,  1.15190312990417,   -0.0980434501171241),
        vec3<f32>(-0.0990297440797205, -0.0989611768448433,  1.15107367264116),
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;

    var val = agx_mat * max(color_in, vec3<f32>(1e-6));
    val = clamp(log2(val), vec3<f32>(min_ev), vec3<f32>(max_ev));
    val = (val - vec3<f32>(min_ev)) / (max_ev - min_ev);
    val = agx_default_contrast_approx(val);
    val = agx_mat_inv * val;
    return pow(clamp(val, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}

fn tonemap_aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0031308)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((max(c, vec3<f32>(0.04045)) + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn sample_linear_depth_m(uv: vec2<f32>) -> f32 {
    let max_c = vec2<i32>(i32(post.res_info.x) - 1, i32(post.res_info.y) - 1);
    let c = clamp(vec2<i32>(uv * post.res_info.xy), vec2<i32>(0), max_c);
    let d = textureLoad(depth_tex, c, 0).r;
    if (post.depth_cfg.y > 0.5) {
        // PathTrace linear world ray distance AOV
        return select(d, 1000.0, d <= 0.001 || d >= 900.0);
    }
    if (d >= 0.9999) {
        return post.depth_cfg.w;
    }
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let vp = post.inv_proj * ndc;
    return max(-vp.z / max(vp.w, 1e-6), post.depth_cfg.z);
}

fn grain_hash(p: vec2<f32>, t: f32) -> f32 {
    let q = fract(vec3<f32>(p.x * 0.1031, p.y * 0.1030, t * 0.0973));
    let d = dot(q, q.yzx + vec3<f32>(33.33));
    return fract((q.x + q.y) * q.z + d);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    // 1. Optical radial lens distortion (with automatic edge compensation so corners never clip)
    let k_dist = post.optical0.w;
    var uv = in.uv;
    if (abs(k_dist) > 0.0005) {
        let c0 = in.uv - vec2<f32>(0.5, 0.5);
        let r2 = dot(c0, c0);
        let zoom = 1.0 / (1.0 + max(k_dist, 0.0) * 0.52);
        uv = clamp(vec2<f32>(0.5, 0.5) + c0 * (1.0 + k_dist * r2) * zoom, vec2<f32>(0.0), vec2<f32>(1.0));
    }

    let centered = uv - vec2<f32>(0.5, 0.5);
    let dist2 = dot(centered, centered);
    let ca = post.params0.w * dist2 * 2.5;

    let r = textureSample(hdr_tex, lin_sampler, clamp(uv + centered * ca, vec2<f32>(0.0), vec2<f32>(1.0))).r;
    let g = textureSample(hdr_tex, lin_sampler, uv).g;
    let b = textureSample(hdr_tex, lin_sampler, clamp(uv - centered * ca, vec2<f32>(0.0), vec2<f32>(1.0))).b;
    var hdr = vec3<f32>(r, g, b);

    // 1b. M14: Physical Shutter-Angle Depth-Aware Camera Motion Blur (shared across Raster & PathTrace)
    let shutter_scale = post.cam_pos_motion.w;
    if (shutter_scale > 0.001) {
        let c_depth_m = sample_linear_depth_m(uv);
        let ndc_xy = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
        var wp: vec3<f32>;
        if (post.depth_cfg.y > 0.5) {
            let p_far4 = post.inv_view_proj * vec4<f32>(ndc_xy, 1.0, 1.0);
            let ray_d = normalize(p_far4.xyz / max(p_far4.w, 1e-6) - post.cam_pos_motion.xyz);
            wp = post.cam_pos_motion.xyz + ray_d * min(c_depth_m, 400.0);
        } else {
            let max_c = vec2<i32>(i32(post.res_info.x) - 1, i32(post.res_info.y) - 1);
            let c_i = clamp(vec2<i32>(uv * post.res_info.xy), vec2<i32>(0), max_c);
            let raw_d = min(textureLoad(depth_tex, c_i, 0).r, 0.9999);
            let wp4 = post.inv_view_proj * vec4<f32>(ndc_xy, raw_d, 1.0);
            wp = wp4.xyz / max(wp4.w, 1e-6);
        }
        let prev_clip = post.prev_view_proj * vec4<f32>(wp, 1.0);
        if (prev_clip.w > 0.001) {
            let prev_ndc = prev_clip.xyz / prev_clip.w;
            let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
            var vel = (uv - prev_uv) * shutter_scale;
            let vel_px = length(vel * post.res_info.xy);
            let max_px = post.motion_cfg.y;
            if (vel_px > 0.35) {
                if (vel_px > max_px) {
                    vel *= max_px / vel_px;
                }
                let n_samp = clamp(i32(post.motion_cfg.x + 0.5), 4, 16);
                let inv_nm1 = 1.0 / f32(max(n_samp - 1, 1));
                var mb_acc = hdr;
                var mb_w = 1.0;
                for (var mi = 0; mi < 16; mi++) {
                    if (mi >= n_samp) {
                        break;
                    }
                    let frac = f32(mi) * inv_nm1 - 0.5;
                    let suv = clamp(uv + vel * frac, vec2<f32>(0.0), vec2<f32>(1.0));
                    let s_depth = sample_linear_depth_m(suv);
                    let depth_tol = max(c_depth_m * 0.16, 0.45);
                    let w_d = select(0.12, 1.0, abs(s_depth - c_depth_m) <= depth_tol);
                    mb_acc += textureSampleLevel(hdr_tex, lin_sampler, suv, 0.0).rgb * w_d;
                    mb_w += w_d;
                }
                hdr = mb_acc / mb_w;
            }
        }
    }

    // 2. Depth-Based Atmospheric Aerial Perspective Grading (before optical flares so distant lights stay misty)
    let aerial_d = post.aerial_col_d.w;
    if (aerial_d > 0.001) {
        let depth_m = sample_linear_depth_m(uv);
        let start_m = post.depth_cfg.x;
        let is_sky = depth_m >= min(post.depth_cfg.w * 0.92, 850.0);
        let eff_dist = select(max(depth_m - start_m, 0.0), 36.0, is_sky);
        let aerial_amt = (1.0 - exp(-eff_dist * 0.030 * (0.4 + aerial_d))) * aerial_d * select(0.58, 0.24, is_sky);
        // Protect very bright practical light sources so streetlamps cut through the mist
        let hdr_luma = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let light_punch = 1.0 - smoothstep(1.2, 4.5, hdr_luma) * 0.72;
        hdr = mix(hdr, post.aerial_col_d.rgb * (0.35 + hdr_luma * 0.42), clamp(aerial_amt * light_punch, 0.0, 0.65));
    }

    // 3. HDR Optical Cinema Filters (Bloom + Black Pro-Mist + 35mm Halation + Anamorphic Streaks)
    let bloom = textureSample(bloom_tex, lin_sampler, uv).rgb;
    let promist = textureSample(promist_tex, lin_sampler, uv).rgb;
    hdr += bloom * post.params0.y;

    let promist_int = post.optical0.y;
    if (promist_int > 0.001) {
        // Black Pro-Mist wraps highlights & bright midtones in a silky veil while preserving deep blacks
        let pm_luma = dot(promist, vec3<f32>(0.2126, 0.7152, 0.0722));
        let black_guard = smoothstep(0.025, 0.24, pm_luma);
        hdr += promist * promist_int * 0.34 * black_guard;
    }

    let halation_int = post.optical0.x;
    if (halation_int > 0.001) {
        // 35mm celluloid film halation: bright energy scattering back through red-sensitive layer
        let halo_src = max(bloom * 0.75 + promist * 0.35 - vec3<f32>(0.18), vec3<f32>(0.0));
        let halo_energy = dot(halo_src, vec3<f32>(0.55, 0.35, 0.10));
        hdr += vec3<f32>(1.0, 0.23, 0.055) * halo_energy * halation_int * 0.55;
    }

    let ana_int = post.optical0.z;
    if (ana_int > 0.001) {
        let streak = textureSample(anamorphic_tex, lin_sampler, uv).rgb;
        let s_energy = dot(streak, vec3<f32>(0.33, 0.42, 0.25));
        hdr += post.anamorphic_col.rgb * s_energy * ana_int * 0.72;
    }

    // 4. Physical White Balance (Temperature & Tint in Linear HDR) + Exposure
    let temp = post.wb_grade.x;
    let tint_v = post.wb_grade.y;
    let wb_mult = vec3<f32>(
        1.0 + temp * 0.26 + tint_v * 0.08,
        1.0 - tint_v * 0.16,
        1.0 - temp * 0.28 + tint_v * 0.08,
    );
    hdr = max(hdr * wb_mult, vec3<f32>(0.0)) * post.params0.x;

    // 5. Filmic Tone Mapping (AgX / ACES / Reinhard)
    let mode = u32(post.params1.x + 0.5);
    var col: vec3<f32>;
    if (mode == 0u) {
        col = tonemap_agx(hdr);
    } else if (mode == 1u) {
        col = tonemap_aces(hdr);
    } else {
        col = hdr / (vec3<f32>(1.0) + hdr);
    }

    // 6. Cinema 3-Way Color Wheels (Lift / Gamma / Gain)
    col = max(col * post.gain_v.rgb + post.lift_v.rgb * (vec3<f32>(1.0) - col), vec3<f32>(0.0));
    col = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0) / max(post.gamma_v.rgb, vec3<f32>(0.15)));

    // 7. Split Toning (Shadows Tint & Highlights Tint)
    let luma0 = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (post.shadow_tint_s.w > 0.001) {
        let sh_w = pow(1.0 - smoothstep(0.02, 0.58, luma0), 1.35) * post.shadow_tint_s.w;
        let tinted_sh = col * mix(vec3<f32>(1.0), post.shadow_tint_s.rgb * 1.35, 0.65)
            + post.shadow_tint_s.rgb * (0.045 * sh_w);
        col = mix(col, tinted_sh, clamp(sh_w, 0.0, 0.85));
    }
    if (post.highlight_tint_s.w > 0.001) {
        let hi_w = pow(smoothstep(0.28, 0.92, luma0), 1.2) * post.highlight_tint_s.w;
        let tinted_hi = col * mix(vec3<f32>(1.0), post.highlight_tint_s.rgb, clamp(hi_w * 0.85, 0.0, 0.85));
        col = mix(col, tinted_hi, clamp(hi_w, 0.0, 0.85));
    }

    // 8. Local Midtone Clarity / Soft-Focus Dreaminess
    let clarity = post.wb_grade.w;
    if (abs(clarity) > 0.001) {
        let soft_ldr = tonemap_agx(promist * post.params0.x);
        let mid_mask = 4.0 * luma0 * (1.0 - luma0);
        col = clamp(col + (col - soft_ldr) * clarity * 0.42 * (0.35 + 0.65 * mid_mask), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // 9. Smart Vibrance + Saturation + Contrast + Filmic Black Toe Lift
    let luma1 = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    let vib = post.params1.w;
    if (abs(vib) > 0.001) {
        let max_c = max(col.r, max(col.g, col.b));
        let min_c = min(col.r, min(col.g, col.b));
        let cur_sat = max_c - min_c;
        let vib_gain = 1.0 + vib * (1.0 - cur_sat) * 0.95;
        col = clamp(mix(vec3<f32>(luma1), col, vib_gain), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let luma2 = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = mix(vec3<f32>(luma2), col, post.params1.y);
    col = clamp((col - vec3<f32>(0.18)) * post.params1.z + vec3<f32>(0.18), vec3<f32>(0.0), vec3<f32>(1.0));

    let black_lift = post.wb_grade.z;
    if (black_lift > 0.0005) {
        col = vec3<f32>(black_lift) + col * (1.0 - black_lift);
    }

    // 10. Optional Hardware Trilinear 3D `.cube` LUT Grading (in sRGB domain)
    var srgb_col = linear_to_srgb(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)));
    let lut_int = post.optical1.y;
    if (lut_int > 0.001 && post.optical1.z > 1.5) {
        let n = post.optical1.z;
        let uvw = (srgb_col * (n - 1.0) + vec3<f32>(0.5)) / n;
        let lut_srgb = textureSampleLevel(lut_tex, lin_sampler, uvw, 0.0).rgb;
        srgb_col = mix(srgb_col, lut_srgb, clamp(lut_int, 0.0, 1.0));
        col = srgb_to_linear(srgb_col);
    }

    // 11. Colored Optical Vignette
    let vig_amt = post.params0.z * clamp(dist2 * 2.15, 0.0, 1.0);
    col = mix(col, post.vignette_col.rgb, clamp(vig_amt, 0.0, 0.88));
    srgb_col = linear_to_srgb(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)));

    // 12. Organic Luminance-Weighted 35mm Photographic Film Grain (zero digital confetti!)
    let grain_amt = post.optical1.x;
    if (grain_amt > 0.001) {
        let px = floor(in.pos.xy);
        let t_seed = post.optical1.w;
        // Triangular zero-mean photographic emulsion noise
        let n1 = grain_hash(px, t_seed);
        let n2 = grain_hash(px + vec2<f32>(19.7, 37.3), t_seed + 1.37);
        let tri = (n1 + n2) - 1.0;
        let sl = dot(srgb_col, vec3<f32>(0.2126, 0.7152, 0.0722));
        // Strongest in midtones, gentle in pure shadows and bright highlights
        let weight = (4.0 * sl * (1.0 - sl) * 0.78 + 0.22);
        srgb_col = clamp(srgb_col + vec3<f32>(tri * grain_amt * 0.068 * weight), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    return vec4<f32>(srgb_col, 1.0);
}
