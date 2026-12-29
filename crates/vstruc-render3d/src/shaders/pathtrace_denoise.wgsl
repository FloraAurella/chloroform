// Milestone 13: SVGF-Style Temporal Reprojection + Variance-Guided 4-Pass À-Trous Wavelet Denoiser
// - Per-pixel adaptive sample count resolution via `moments_buf[idx].z`
// - Camera + dynamic-object motion-vector reprojection with 2x2 depth/normal/object/spec disocclusion rejection
// - 3x3 edge-aware neighborhood variance clipping (eliminates moving-shadow/light ghosting)
// - Unblurred temporal feedback buffer + variance-guided 4-pass À-Trous filtering + albedo remodulation

struct DenoiseUniforms {
    res_params: vec4<f32>,      // x = width, y = height, z = inv_spp_fallback, w = step_size
    cfg_params: vec4<f32>,      // x = sigma_nrm, y = sigma_depth, z = phi_luma, w = enable_denoise
    temporal_params: vec4<f32>, // x = temporal_valid (0/1), y = alpha_min, z = history_max, w = cam_move_dist
}

@group(0) @binding(0) var<uniform> d: DenoiseUniforms;
@group(0) @binding(1) var<storage, read> accum_buf: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> albedo_buf: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> nrm_depth_buf: array<vec4<f32>>;
@group(0) @binding(4) var src_tex: texture_2d<f32>;
@group(0) @binding(5) var lin_sampler: sampler;
@group(0) @binding(6) var<storage, read> motion_obj_buf: array<vec4<f32>>;
@group(0) @binding(7) var<storage, read> moments_buf: array<vec4<f32>>;
@group(0) @binding(8) var prev_illum_tex: texture_2d<f32>;
@group(0) @binding(9) var prev_moments_tex: texture_2d<f32>;
@group(0) @binding(10) var prev_nrm_depth_tex: texture_2d<f32>;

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

fn luma3(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn load_idx(coord: vec2<i32>) -> u32 {
    let w = i32(d.res_params.x);
    let h = i32(d.res_params.y);
    let c = clamp(coord, vec2<i32>(0), vec2<i32>(w - 1, h - 1));
    return u32(c.y * w + c.x);
}

fn resolve_raw_rad(coord: vec2<i32>) -> vec3<f32> {
    let idx = load_idx(coord);
    let n_samp = max(moments_buf[idx].z, 1.0);
    let rad = accum_buf[idx].rgb / n_samp;
    return select(vec3<f32>(0.0), max(rad, vec3<f32>(0.0)), all(rad == rad));
}

fn resolve_demod_pixel(coord: vec2<i32>, clamp_fireflies: bool) -> vec3<f32> {
    let idx = load_idx(coord);
    var rad = resolve_raw_rad(coord);
    if (clamp_fireflies) {
        var nb_sum = vec3<f32>(0.0);
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                if (dx == 0 && dy == 0) {
                    continue;
                }
                nb_sum += resolve_raw_rad(coord + vec2<i32>(dx, dy));
            }
        }
        let nb_avg = nb_sum * 0.125;
        rad = min(rad, nb_avg * 3.2 + vec3<f32>(0.45));
    }
    let alb_info = albedo_buf[idx];
    let is_spec = alb_info.a > 0.5;
    let denom = select(max(alb_info.rgb, vec3<f32>(0.04)), vec3<f32>(1.0), is_spec);
    return rad / denom;
}

struct TemporalOut {
    @location(0) illum_hist: vec4<f32>,   // rgb = demodulated irradiance, a = history_len
    @location(1) moments_out: vec4<f32>,  // r = m1, g = m2, b = obj_id, a = is_spec
    @location(2) nrm_depth_out: vec4<f32>,// rgb = normal, a = linear_depth
}

// Pass 0: Albedo Demodulation + SVGF Temporal Reprojection + 3x3 Neighborhood Variance Clipping
@fragment
fn fs_temporal_reproject(in: VsOut) -> TemporalOut {
    let coord = vec2<i32>(in.pos.xy);
    let w = i32(d.res_params.x);
    let h = i32(d.res_params.y);
    let idx = load_idx(coord);

    let c_nd = nrm_depth_buf[idx];
    let c_nrm = c_nd.xyz;
    let c_depth = c_nd.w;
    let c_alb = albedo_buf[idx];
    let c_is_spec = c_alb.a > 0.5;
    let c_mo = motion_obj_buf[idx];
    let c_mv = c_mo.xy;
    let c_obj_id = c_mo.z;

    let cur_demod = resolve_demod_pixel(coord, true);
    let cur_luma = luma3(cur_demod);

    // Combine current frame mean with intra-frame sample variance (gives real variance even on frame 0!)
    let denom = select(max(c_alb.rgb, vec3<f32>(0.04)), vec3<f32>(1.0), c_is_spec);
    let denom_luma = max(luma3(denom), 0.04);
    let n_samp = max(moments_buf[idx].z, 1.0);
    let raw_m1 = moments_buf[idx].x / n_samp;
    let raw_m2 = moments_buf[idx].y / n_samp;
    let intra_var = max(raw_m2 - raw_m1 * raw_m1, 0.0) / (denom_luma * denom_luma);
    let cur_m1 = cur_luma;
    let cur_m2 = cur_luma * cur_luma + min(intra_var / n_samp, 25.0);

    var out: TemporalOut;
    out.nrm_depth_out = vec4<f32>(c_nrm, c_depth);

    // Sky pixels bypass temporal accumulation (prevents horizon smear on fast camera pans)
    if (c_depth >= 900.0 || dot(c_nrm, c_nrm) < 0.1) {
        out.illum_hist = vec4<f32>(cur_demod, 1.0);
        out.moments_out = vec4<f32>(cur_m1, cur_m1 * cur_m1, 0.0, 1.0);
        return out;
    }

    var final_illum = cur_demod;
    var final_hist = 1.0;
    var final_m1 = cur_m1;
    var final_m2 = cur_m2;

    if (d.temporal_params.x > 0.5 && abs(c_mv.x) < 2.0 && abs(c_mv.y) < 2.0) {
        let cur_uv = (vec2<f32>(coord) + vec2<f32>(0.5)) / vec2<f32>(f32(w), f32(h));
        let prev_uv = cur_uv + c_mv;

        if (prev_uv.x >= 0.0 && prev_uv.x <= 1.0 && prev_uv.y >= 0.0 && prev_uv.y <= 1.0) {
            let prev_f = prev_uv * vec2<f32>(f32(w), f32(h)) - vec2<f32>(0.5);
            let p0 = vec2<i32>(floor(prev_f));
            let frac = clamp(prev_f - vec2<f32>(p0), vec2<f32>(0.0), vec2<f32>(1.0));
            let bw = array<f32, 4>(
                (1.0 - frac.x) * (1.0 - frac.y),
                frac.x * (1.0 - frac.y),
                (1.0 - frac.x) * frac.y,
                frac.x * frac.y,
            );
            let offs = array<vec2<i32>, 4>(
                vec2<i32>(0, 0),
                vec2<i32>(1, 0),
                vec2<i32>(0, 1),
                vec2<i32>(1, 1),
            );

            let depth_tol = max(c_depth * 0.06, 0.04) + d.temporal_params.w * 1.15;
            var acc_illum = vec3<f32>(0.0);
            var acc_hist = 0.0;
            var acc_m1 = 0.0;
            var acc_m2 = 0.0;
            var w_valid = 0.0;

            for (var ti = 0u; ti < 4u; ti++) {
                let tc = p0 + offs[ti];
                if (tc.x < 0 || tc.x >= w || tc.y < 0 || tc.y >= h) {
                    continue;
                }
                let p_nd = textureLoad(prev_nrm_depth_tex, tc, 0);
                if (p_nd.w >= 900.0) {
                    continue;
                }
                if (abs(c_depth - p_nd.w) > depth_tol) {
                    continue;
                }
                if (dot(c_nrm, p_nd.xyz) < 0.88) {
                    continue;
                }
                let p_mom = textureLoad(prev_moments_tex, tc, 0);
                if (abs(c_obj_id - p_mom.b) > 0.5) {
                    continue;
                }
                if (abs(c_alb.a - p_mom.a) > 0.5) {
                    continue;
                }
                let p_il = textureLoad(prev_illum_tex, tc, 0);
                let wt = bw[ti];
                acc_illum += p_il.rgb * wt;
                acc_hist += p_il.a * wt;
                acc_m1 += p_mom.r * wt;
                acc_m2 += p_mom.g * wt;
                w_valid += wt;
            }

            if (w_valid > 0.01) {
                var prev_illum = acc_illum / w_valid;
                var prev_hist = acc_hist / w_valid;
                let prev_m1 = acc_m1 / w_valid;
                let prev_m2 = acc_m2 / w_valid;

                // 3x3 edge-aware neighborhood variance clipping prevents ghosting from moving shadows/lights
                var nb_m1 = cur_demod;
                var nb_m2 = cur_demod * cur_demod;
                var nb_w = 1.0;
                for (var dy = -1; dy <= 1; dy++) {
                    for (var dx = -1; dx <= 1; dx++) {
                        if (dx == 0 && dy == 0) {
                            continue;
                        }
                        let nc = clamp(coord + vec2<i32>(dx, dy), vec2<i32>(0), vec2<i32>(w - 1, h - 1));
                        let n_idx = load_idx(nc);
                        let n_nd = nrm_depth_buf[n_idx];
                        if (n_nd.w >= 900.0) {
                            continue;
                        }
                        if (abs(c_depth - n_nd.w) > max(c_depth * 0.08, 0.05)) {
                            continue;
                        }
                        if (dot(c_nrm, n_nd.xyz) < 0.85) {
                            continue;
                        }
                        if (abs(albedo_buf[n_idx].a - c_alb.a) > 0.5) {
                            continue;
                        }
                        let n_col = resolve_demod_pixel(nc, false);
                        nb_m1 += n_col;
                        nb_m2 += n_col * n_col;
                        nb_w += 1.0;
                    }
                }
                let mean_nb = nb_m1 / nb_w;
                let std_nb = sqrt(max(nb_m2 / nb_w - mean_nb * mean_nb, vec3<f32>(0.0)));
                let gamma = select(2.6, 1.8, c_is_spec);
                let box_min = max(mean_nb - std_nb * gamma - vec3<f32>(0.06), vec3<f32>(0.0));
                let box_max = mean_nb + std_nb * gamma + vec3<f32>(0.06);
                let clamped_prev = clamp(prev_illum, box_min, box_max);
                let clamp_delta = length(prev_illum - clamped_prev);
                prev_illum = clamped_prev;

                // If history was strongly clipped (moving shadow/light edge), react faster
                if (clamp_delta > max(luma3(mean_nb) * 0.45, 0.12)) {
                    prev_hist = min(prev_hist, 3.0);
                }

                let hist_max = max(d.temporal_params.z, 1.0);
                final_hist = min(prev_hist + 1.0, hist_max);
                let alpha_floor = select(
                    clamp(d.temporal_params.y, 0.04, 0.5),
                    max(d.temporal_params.y, 0.22),
                    c_is_spec,
                );
                let alpha = max(1.0 / final_hist, alpha_floor);
                let alpha_m = max(1.0 / final_hist, 0.20);

                final_illum = mix(prev_illum, cur_demod, alpha);
                final_m1 = mix(prev_m1, cur_m1, alpha_m);
                final_m2 = mix(prev_m2, cur_m2, alpha_m);
            }
        }
    }

    out.illum_hist = vec4<f32>(final_illum, final_hist);
    out.moments_out = vec4<f32>(final_m1, final_m2, c_obj_id, c_alb.a);
    return out;
}

// Pass 1: Variance Estimation (combines temporal moments with 3x3 spatial variance for low-history / disoccluded pixels)
@fragment
fn fs_variance_estimate(in: VsOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(in.pos.xy);
    let w = i32(d.res_params.x);
    let h = i32(d.res_params.y);
    let c_idx = load_idx(coord);
    let c_illum = textureLoad(src_tex, clamp(coord, vec2<i32>(0), vec2<i32>(w - 1, h - 1)), 0);
    let c_nd = nrm_depth_buf[c_idx];
    if (c_nd.w >= 900.0 || dot(c_nd.xyz, c_nd.xyz) < 0.1) {
        return vec4<f32>(c_illum.rgb, 0.0);
    }

    let c_mom = textureLoad(prev_moments_tex, clamp(coord, vec2<i32>(0), vec2<i32>(w - 1, h - 1)), 0);
    let hist_len = max(c_illum.a, 1.0);
    var variance = max(c_mom.g - c_mom.r * c_mom.r, 0.0);

    if (hist_len < 4.0) {
        let c_alb = albedo_buf[c_idx];
        let depth_sigma = max(c_nd.w * d.cfg_params.y, 0.015);
        var sum_w = 1.0;
        var sum_l = luma3(c_illum.rgb);
        var sum_l2 = sum_l * sum_l;
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                if (dx == 0 && dy == 0) {
                    continue;
                }
                let sc = clamp(coord + vec2<i32>(dx, dy), vec2<i32>(0), vec2<i32>(w - 1, h - 1));
                let s_idx = load_idx(sc);
                let s_nd = nrm_depth_buf[s_idx];
                if (s_nd.w >= 900.0) {
                    continue;
                }
                if (abs(albedo_buf[s_idx].a - c_alb.a) > 0.5) {
                    continue;
                }
                let w_n = pow(max(dot(c_nd.xyz, s_nd.xyz), 0.0), d.cfg_params.x * 0.5);
                let dz = abs(c_nd.w - s_nd.w) / depth_sigma;
                let w_z = exp(-dz * dz);
                let wt = w_n * w_z;
                let sl = luma3(textureLoad(src_tex, sc, 0).rgb);
                sum_l += sl * wt;
                sum_l2 += sl * sl * wt;
                sum_w += wt;
            }
        }
        let m1_s = sum_l / max(sum_w, 1e-4);
        let var_s = max(sum_l2 / max(sum_w, 1e-4) - m1_s * m1_s, 0.0);
        let blend = clamp((4.0 - hist_len) / 4.0, 0.0, 1.0);
        variance = max(variance, var_s * (1.0 + blend));
    }

    return vec4<f32>(c_illum.rgb, clamp(variance, 0.0, 64.0));
}

// Passes 2..5: Variance-Guided 5x5 À-Trous Wavelet Filter (Normal + Depth + Spec + Variance-Scaled Luma)
@fragment
fn fs_atrous(in: VsOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(in.pos.xy);
    let w = i32(d.res_params.x);
    let h = i32(d.res_params.y);
    let step_i = max(i32(d.res_params.w + 0.5), 1);

    let c_idx = load_idx(coord);
    let center = textureLoad(src_tex, clamp(coord, vec2<i32>(0), vec2<i32>(w - 1, h - 1)), 0);
    let c_nd = nrm_depth_buf[c_idx];
    let c_nrm = c_nd.xyz;
    let c_depth = c_nd.w;

    // Sky pixels pass straight through untouched
    if (c_depth >= 900.0 || dot(c_nrm, c_nrm) < 0.1) {
        return center;
    }

    // 3x3 Gaussian-smoothed variance estimate (SVGF §4.2)
    var var_blur = 0.0;
    let g3 = array<f32, 3>(0.25, 0.5, 0.25);
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let vc = clamp(coord + vec2<i32>(dx, dy), vec2<i32>(0), vec2<i32>(w - 1, h - 1));
            var_blur += textureLoad(src_tex, vc, 0).a * g3[dx + 1] * g3[dy + 1];
        }
    }

    let c_alb = albedo_buf[c_idx];
    let c_is_spec = c_alb.a > 0.5;
    let c_luma = luma3(center.rgb);
    let phi_l = select(d.cfg_params.z, d.cfg_params.z * 0.42, c_is_spec);
    let sigma_l = max(phi_l * sqrt(max(var_blur, 1e-4)) + 0.045 * (0.35 + c_luma), 0.05);
    let depth_sigma = max(c_depth * d.cfg_params.y, 0.015);

    let k = array<f32, 3>(1.0, 2.0 / 3.0, 1.0 / 6.0);
    var acc = center.rgb;
    var var_acc = center.a;
    var w_sum = 1.0;

    for (var dy = -2; dy <= 2; dy++) {
        for (var dx = -2; dx <= 2; dx++) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            let sc = clamp(coord + vec2<i32>(dx * step_i, dy * step_i), vec2<i32>(0), vec2<i32>(w - 1, h - 1));
            let s_idx = load_idx(sc);
            let s_nd = nrm_depth_buf[s_idx];
            if (s_nd.w >= 900.0) {
                continue;
            }
            let s_tex = textureLoad(src_tex, sc, 0);
            let s_alb = albedo_buf[s_idx];

            // Strongly damp cross-bleed across diffuse <-> glass/specular boundaries without hard 1px halo
            let spec_gate = select(1.0, 0.08, abs(s_alb.a - c_alb.a) > 0.5);

            let w_n = pow(max(dot(c_nrm, s_nd.xyz), 0.0), d.cfg_params.x);
            let dz = abs(c_depth - s_nd.w) / depth_sigma;
            let w_z = exp(-dz * dz);
            let s_luma = luma3(s_tex.rgb);
            let dl = abs(c_luma - s_luma) / sigma_l;
            let w_l = exp(-min(dl * dl, 20.0));

            let kw = k[abs(dx)] * k[abs(dy)];
            let wt = kw * w_n * w_z * w_l * spec_gate;
            acc += s_tex.rgb * wt;
            var_acc += wt * wt * s_tex.a;
            w_sum += wt;
        }
    }

    let inv_w = 1.0 / max(w_sum, 1e-5);
    return vec4<f32>(acc * inv_w, var_acc * inv_w * inv_w);
}

struct RemodOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) linear_depth: f32,
}

// Final Pass (Denoised): Remodulate denoised irradiance with crisp surface albedo + export linear depth AOV
@fragment
fn fs_remodulate(in: VsOut) -> RemodOut {
    let coord = vec2<i32>(in.pos.xy);
    let w = i32(d.res_params.x);
    let h = i32(d.res_params.y);
    let idx = load_idx(coord);
    let filtered = textureLoad(src_tex, clamp(coord, vec2<i32>(0), vec2<i32>(w - 1, h - 1)), 0).rgb;
    let alb_info = albedo_buf[idx];
    let is_spec = alb_info.a > 0.5;
    let factor = select(max(alb_info.rgb, vec3<f32>(0.04)), vec3<f32>(1.0), is_spec);
    var out: RemodOut;
    out.hdr_color = vec4<f32>(filtered * factor, 1.0);
    out.linear_depth = nrm_depth_buf[idx].w;
    return out;
}

// Final Pass (Raw / Denoise Disabled): Resolve per-pixel adaptive SPP radiance + export linear depth AOV
@fragment
fn fs_raw_resolve(in: VsOut) -> RemodOut {
    let coord = vec2<i32>(in.pos.xy);
    let idx = load_idx(coord);
    var out: RemodOut;
    out.hdr_color = vec4<f32>(resolve_raw_rad(coord), 1.0);
    out.linear_depth = nrm_depth_buf[idx].w;
    return out;
}
