// Horizon-Based Ground-Truth Ambient Occlusion (GTAO) + Depth-Aware Bilateral Blur.

const PI: f32 = 3.14159265359;

struct ScreenFxUniforms {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    dir_light_vp: mat4x4<f32>,
    spot_light_vp: mat4x4<f32>,
    cam_pos_time: vec4<f32>,
    res_params: vec4<f32>,       // x = w, y = h, z = 1/w, w = 1/h
    fog_color_density: vec4<f32>,
    fog_vol_params: vec4<f32>,
    fx_params: vec4<f32>,        // x = gtao_intensity, y = ssr_intensity, z = has_dir_shadow, w = has_spot_shadow
    dof_params: vec4<f32>,
    clip_planes: vec4<f32>,      // x = near, y = far, z = quality_level, w = shadow_texel
    wind_flow: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: ScreenFxUniforms;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var normal_rough_tex: texture_2d<f32>;
@group(0) @binding(3) var ao_src_tex: texture_2d<f32>;
@group(0) @binding(4) var lin_sampler: sampler;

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

fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

fn load_depth_uv(uv: vec2<f32>) -> f32 {
    let max_c = vec2<i32>(i32(u.res_params.x) - 1, i32(u.res_params.y) - 1);
    let c = clamp(vec2<i32>(uv * u.res_params.xy), vec2<i32>(0), max_c);
    return textureLoad(depth_tex, c, 0).r;
}

fn view_pos_from_depth(uv: vec2<f32>, d: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let vp = u.inv_proj * ndc;
    return vp.xyz / max(vp.w, 1e-6);
}

@fragment
fn fs_gtao(in: VsOut) -> @location(0) vec4<f32> {
    let d0 = load_depth_uv(in.uv);
    if (d0 >= 0.9999 || u.fx_params.x <= 0.001) {
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }
    let nr = textureSampleLevel(normal_rough_tex, lin_sampler, in.uv, 0.0);
    if (dot(nr.xyz, nr.xyz) < 0.1) {
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }

    let vpos = view_pos_from_depth(in.uv, d0);
    let wnrm = normalize(nr.xyz);
    let vnrm = normalize((u.view * vec4<f32>(wnrm, 0.0)).xyz);
    let depth_m = max(-vpos.z, 0.12);
    let proj_scale = abs(u.proj[1][1]) * 0.5;
    let aspect_corr = vec2<f32>(u.res_params.y / max(u.res_params.x, 1.0), 1.0);
    let noise = ign(in.pos.xy);
    let dir_count = select(6u, 4u, u.clip_planes.z < 0.5);

    // 1. M12 Dual-Scale Contact + Architectural GTAO (tight 0.18m tabletop micro-contact + 0.95m bounce)
    let micro_world_r = 0.18;
    let mid_world_r = 0.95;
    let micro_screen_r = clamp((micro_world_r * proj_scale) / depth_m, 0.0025, 0.028);
    let mid_screen_r = clamp((mid_world_r * proj_scale) / depth_m, 0.005, 0.085);

    var occ_micro = 0.0;
    var occ_mid = 0.0;
    for (var di = 0u; di < dir_count; di++) {
        let angle = (f32(di) + noise) * (2.0 * PI / f32(dir_count));
        let step_dir = vec2<f32>(cos(angle), sin(angle)) * aspect_corr;

        var max_h_micro = 0.0;
        var max_h_mid = 0.0;
        // 2 tight contact steps + 4 architectural steps per direction
        for (var si = 1u; si <= 2u; si++) {
            let frac = (f32(si) - 0.3 + 0.3 * fract(noise * 5.31 + f32(di))) / 2.0;
            let suv = in.uv + step_dir * (micro_screen_r * frac);
            if (suv.x > 0.002 && suv.x < 0.998 && suv.y > 0.002 && suv.y < 0.998) {
                let sd = load_depth_uv(suv);
                if (sd < 0.9999) {
                    let delta = view_pos_from_depth(suv, sd) - vpos;
                    let dist = sqrt(max(dot(delta, delta), 1e-6));
                    let falloff = clamp(1.0 - dist / (micro_world_r * 1.4), 0.0, 1.0);
                    let h = max(dot(vnrm, delta / dist) - 0.08, 0.0) * falloff * falloff;
                    max_h_micro = max(max_h_micro, h);
                }
            }
        }
        for (var si = 1u; si <= 4u; si++) {
            let frac = (f32(si) - 0.35 + 0.35 * fract(noise * 7.13 + f32(di))) / 4.0;
            let suv = in.uv + step_dir * (mid_screen_r * frac);
            if (suv.x < 0.002 || suv.x > 0.998 || suv.y < 0.002 || suv.y > 0.998) {
                continue;
            }
            let sd = load_depth_uv(suv);
            if (sd >= 0.9999) {
                continue;
            }
            let delta = view_pos_from_depth(suv, sd) - vpos;
            let dist = sqrt(max(dot(delta, delta), 1e-6));
            let falloff = clamp(1.0 - dist / (mid_world_r * 1.45), 0.0, 1.0);
            let horizon = max(dot(vnrm, delta / dist) - 0.10, 0.0) * falloff * falloff;
            max_h_mid = max(max_h_mid, horizon);
        }
        occ_micro += max_h_micro;
        occ_mid += max_h_mid;
    }

    let ao_micro = 1.0 - clamp((occ_micro / f32(dir_count)) * 1.45 * u.fx_params.x, 0.0, 0.68);
    let ao_mid = 1.0 - clamp((occ_mid / f32(dir_count)) * 1.60 * u.fx_params.x, 0.0, 0.85);
    let ao = clamp(min(ao_mid, ao_micro * 0.55 + ao_mid * 0.45), 0.10, 1.0);

    // 2. M12 Wide-Radius Upper-Hemisphere Architectural Enclosure Probe (`sky_visibility` in .g)
    // Open outdoor scenes see sky (depth == 1.0) above -> sky_vis ~ 1.0; indoor ceilings/walls lower sky_vis naturally!
    let wide_world_r = 3.4;
    let wide_screen_r = clamp((wide_world_r * proj_scale) / depth_m, 0.035, 0.28);
    var sky_occ = 0.0;
    let sky_dirs = 6u;
    for (var di = 0u; di < sky_dirs; di++) {
        // Focus probes on upper hemisphere (angles -PI..0 in screen space = upward!)
        let angle = -PI * ((f32(di) + 0.25 + 0.5 * noise) / f32(sky_dirs));
        let step_dir = vec2<f32>(cos(angle), sin(angle)) * aspect_corr;
        var blocked = 0.0;
        for (var si = 1u; si <= 3u; si++) {
            let frac = f32(si) / 3.0;
            let suv = in.uv + step_dir * (wide_screen_r * frac);
            if (suv.x < 0.004 || suv.x > 0.996 || suv.y < 0.004 || suv.y > 0.996) {
                continue;
            }
            let sd = load_depth_uv(suv);
            if (sd < 0.9995) {
                let spos = view_pos_from_depth(suv, sd);
                let delta = spos - vpos;
                let dist = sqrt(max(dot(delta, delta), 1e-6));
                if (dist > 0.25 && dist < 6.5) {
                    let up_block = max(dot(vnrm, delta / dist) - 0.05, 0.0);
                    let w_dist = clamp(1.0 - dist / 6.5, 0.15, 1.0);
                    blocked = max(blocked, smoothstep(0.08, 0.45, up_block) * w_dist);
                }
            }
        }
        sky_occ += blocked;
    }
    let sky_vis = clamp(1.0 - (sky_occ / f32(sky_dirs)) * 0.72, 0.26, 1.0);
    return vec4<f32>(ao, sky_vis, ao_micro, 1.0);
}

@fragment
fn fs_gtao_blur(in: VsOut) -> @location(0) vec4<f32> {
    let center_d = load_depth_uv(in.uv);
    if (center_d >= 0.9999) {
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }
    let center_z = -view_pos_from_depth(in.uv, center_d).z;
    let texel = u.res_params.zw;

    var sum = vec2<f32>(0.0);
    var wsum = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let suv = clamp(in.uv + vec2<f32>(f32(x), f32(y)) * texel * 1.25, vec2<f32>(0.0), vec2<f32>(1.0));
            let sd = load_depth_uv(suv);
            let sz = -view_pos_from_depth(suv, sd).z;
            let dz = abs(sz - center_z);
            let spatial = exp(-f32(x * x + y * y) * 0.22);
            let depth_w = exp(-dz * dz * 18.0 / max(center_z * center_z * 0.04, 0.02));
            let w = spatial * depth_w;
            let s = textureSampleLevel(ao_src_tex, lin_sampler, suv, 0.0).rg;
            sum += s * w;
            wsum += w;
        }
    }
    let out_rg = clamp(sum / max(wsum, 1e-4), vec2<f32>(0.10, 0.26), vec2<f32>(1.0, 1.0));
    return vec4<f32>(out_rg.x, out_rg.y, out_rg.x, 1.0);
}
