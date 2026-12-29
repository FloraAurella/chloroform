// Screen-Space Reflections (SSR) with Jittered Raymarching + 5-Step Binary Refinement.
// Gives wet asphalt puddles, glass, polished studio floors, and metallic surfaces real scene reflections!

struct ScreenFxUniforms {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    dir_light_vp: mat4x4<f32>,
    spot_light_vp: mat4x4<f32>,
    cam_pos_time: vec4<f32>,
    res_params: vec4<f32>,
    fog_color_density: vec4<f32>,
    fog_vol_params: vec4<f32>,
    fx_params: vec4<f32>,        // x = gtao_intensity, y = ssr_intensity, z = has_dir_shadow, w = has_spot_shadow
    dof_params: vec4<f32>,
    clip_planes: vec4<f32>,
    wind_flow: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: ScreenFxUniforms;
@group(0) @binding(1) var hdr_tex: texture_2d<f32>;
@group(0) @binding(2) var depth_tex: texture_2d<f32>;
@group(0) @binding(3) var normal_rough_tex: texture_2d<f32>;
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

fn world_pos_from_depth(uv: vec2<f32>, d: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let wp = u.inv_view_proj * ndc;
    return wp.xyz / max(wp.w, 1e-6);
}

fn view_z_from_depth(uv: vec2<f32>, d: f32) -> f32 {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let vp = u.inv_proj * ndc;
    return -vp.z / max(vp.w, 1e-6);
}

@fragment
fn fs_ssr(in: VsOut) -> @location(0) vec4<f32> {
    if (u.fx_params.y <= 0.001) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let d0 = load_depth_uv(in.uv);
    if (d0 >= 0.9999) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let nr = textureSampleLevel(normal_rough_tex, lin_sampler, in.uv, 0.0);
    let roughness = nr.a;
    if (dot(nr.xyz, nr.xyz) < 0.1 || roughness > 0.56) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let n_raw = normalize(nr.xyz);
    // Stabilize glossy upward water/puddle reflections so choppy ripples shimmer cleanly without binary speckle
    let n = select(n_raw, normalize(mix(n_raw, vec3<f32>(0.0, 1.0, 0.0), 0.55)), n_raw.y > 0.78 && roughness < 0.16);
    let wp = world_pos_from_depth(in.uv, d0);
    let v = normalize(u.cam_pos_time.xyz - wp);
    let r = normalize(reflect(-v, n));

    // Skip reflections pointing mostly straight back toward camera (hard to capture in screen space)
    let cam_fwd = normalize((u.inv_view_proj * vec4<f32>(0.0, 0.0, 1.0, 1.0)).xyz /
                            max((u.inv_view_proj * vec4<f32>(0.0, 0.0, 1.0, 1.0)).w, 1e-5) - u.cam_pos_time.xyz);
    let facing_back = clamp(dot(r, -cam_fwd), 0.0, 1.0);
    let dir_fade = 1.0 - smoothstep(0.55, 0.92, facing_back);
    if (dir_fade <= 0.01) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    let max_steps = select(52u, 24u, u.clip_planes.z < 0.5);
    let jitter = ign(in.pos.xy);
    let cam_dist = length(u.cam_pos_time.xyz - wp);
    let origin = wp + n * clamp(cam_dist * 0.008, 0.015, 0.055);

    var prev_t = 0.0;
    var step_len = clamp(cam_dist * 0.024, 0.05, 0.20);
    var t = step_len * (0.6 + jitter * 0.5);
    var hit = false;
    var hit_uv = vec2<f32>(0.0);

    for (var i = 0u; i < max_steps; i++) {
        let p = origin + r * t;
        let clip = u.view_proj * vec4<f32>(p, 1.0);
        if (clip.w <= 0.05) {
            break;
        }
        let ndc = clip.xyz / clip.w;
        let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (suv.x < 0.0 || suv.x > 1.0 || suv.y < 0.0 || suv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
            break;
        }

        let scene_d = load_depth_uv(suv);
        if (scene_d < 0.9999) {
            let ray_z = -(u.view * vec4<f32>(p, 1.0)).z;
            let scene_z = view_z_from_depth(suv, scene_d);
            let dz = ray_z - scene_z;
            let thickness = max(0.28, step_len * 2.6);
            if (dz > 0.01 && dz < thickness) {
                // 5-step binary refinement for razor-sharp reflection hit
                var lo = prev_t;
                var hi = t;
                var best_uv = suv;
                for (var b = 0u; b < 5u; b++) {
                    let mid = 0.5 * (lo + hi);
                    let mp = origin + r * mid;
                    let mclip = u.view_proj * vec4<f32>(mp, 1.0);
                    let mndc = mclip.xyz / max(mclip.w, 1e-5);
                    let muv = vec2<f32>(mndc.x * 0.5 + 0.5, 0.5 - mndc.y * 0.5);
                    let mscene_z = view_z_from_depth(muv, load_depth_uv(muv));
                    let mray_z = -(u.view * vec4<f32>(mp, 1.0)).z;
                    if (mray_z > mscene_z) {
                        hi = mid;
                        best_uv = muv;
                    } else {
                        lo = mid;
                    }
                }
                hit = true;
                hit_uv = best_uv;
                break;
            }
        }
        prev_t = t;
        t += step_len;
        step_len *= 1.08;
        if (t > 42.0) {
            break;
        }
    }

    if (!hit) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }

    // Smooth edge & roughness attenuation
    let edge_x = min(hit_uv.x, 1.0 - hit_uv.x);
    let edge_y = min(hit_uv.y, 1.0 - hit_uv.y);
    let edge_fade = smoothstep(0.0, 0.12, edge_x) * smoothstep(0.0, 0.12, edge_y);
    let rough_fade = 1.0 - smoothstep(0.06, 0.54, roughness);
    let ndotv = max(dot(n, v), 0.001);
    let fresnel = 0.20 + 0.80 * pow(1.0 - ndotv, 4.0);
    let conf = clamp(edge_fade * rough_fade * dir_fade * fresnel * u.fx_params.y, 0.0, 0.94);

    // Milestone 7: Roughness-aware Anisotropic Vertically-Elongated Wet Reflection Filter!
    // Real wet asphalt & rain-slicked streets stretch neon reflections vertically along grazing view angles.
    let is_floor = select(0.0, 1.0, n_raw.y > 0.65);
    let spread_x = (0.5 + roughness * 5.0) * u.res_params.z;
    let spread_y = (0.5 + roughness * mix(5.5, 16.5, is_floor)) * u.res_params.w;
    var refl = textureSampleLevel(hdr_tex, lin_sampler, hit_uv, 0.0).rgb * 0.28;
    refl += textureSampleLevel(hdr_tex, lin_sampler, clamp(hit_uv + vec2<f32>(0.0,  spread_y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 0.16;
    refl += textureSampleLevel(hdr_tex, lin_sampler, clamp(hit_uv + vec2<f32>(0.0, -spread_y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 0.16;
    refl += textureSampleLevel(hdr_tex, lin_sampler, clamp(hit_uv + vec2<f32>(0.0,  spread_y * 2.1), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 0.10;
    refl += textureSampleLevel(hdr_tex, lin_sampler, clamp(hit_uv + vec2<f32>(0.0, -spread_y * 2.1), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 0.10;
    refl += textureSampleLevel(hdr_tex, lin_sampler, clamp(hit_uv + vec2<f32>( spread_x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 0.10;
    refl += textureSampleLevel(hdr_tex, lin_sampler, clamp(hit_uv + vec2<f32>(-spread_x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 0.10;

    return vec4<f32>(min(refl, vec3<f32>(6.5)), conf);
}

// 5x5 depth- & roughness-aware bilateral denoiser eliminating single-pixel SSR hit/miss confetti!
@fragment
fn fs_ssr_blur(in: VsOut) -> @location(0) vec4<f32> {
    let center_d = load_depth_uv(in.uv);
    if (center_d >= 0.9999) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let center_z = view_z_from_depth(in.uv, center_d);
    let center_nr = textureSampleLevel(normal_rough_tex, lin_sampler, in.uv, 0.0);
    if (center_nr.a > 0.58) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let texel = u.res_params.zw * 1.35;
    var acc_rgb = vec3<f32>(0.0);
    var acc_a = 0.0;
    var wsum = 0.0;
    var rgb_wsum = 0.0;

    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let suv = clamp(in.uv + vec2<f32>(f32(x), f32(y)) * texel, vec2<f32>(0.0), vec2<f32>(1.0));
            let sd = load_depth_uv(suv);
            let sz = view_z_from_depth(suv, sd);
            let dz = abs(sz - center_z);
            let spatial = exp(-f32(x * x + y * y) * 0.24);
            let depth_w = exp(-dz * dz * 12.0 / max(center_z * center_z * 0.05, 0.04));
            let w = spatial * depth_w;
            let s = textureSampleLevel(hdr_tex, lin_sampler, suv, 0.0); // hdr_tex binds raw SSR in blur pass
            acc_a += s.a * w;
            wsum += w;
            let rw = w * max(s.a, 0.001);
            acc_rgb += s.rgb * rw;
            rgb_wsum += rw;
        }
    }
    let out_a = clamp(acc_a / max(wsum, 1e-4), 0.0, 0.90);
    let out_rgb = select(vec3<f32>(0.0), acc_rgb / max(rgb_wsum, 1e-4), rgb_wsum > 1e-4);
    return vec4<f32>(out_rgb, out_a);
}
