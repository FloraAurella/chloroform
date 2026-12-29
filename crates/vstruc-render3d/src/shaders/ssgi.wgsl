// Milestone 7: Half-Resolution Screen-Space Global Illumination (SSGI) + Depth/Normal Bilateral Blur.
// Bounces colorful indirect light from neon signs, warm shopfronts, lamps & sunlit walls onto
// nearby matte & damp surfaces for cohesive photographic color bleed!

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
    res_params: vec4<f32>,
    fog_color_density: vec4<f32>,
    fog_vol_params: vec4<f32>,
    fx_params: vec4<f32>,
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

fn build_onb(n: vec3<f32>) -> mat3x3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    let t = vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    let bt = vec3<f32>(b, s + n.y * n.y * a, -n.y);
    return mat3x3<f32>(t, bt, n);
}

@fragment
fn fs_ssgi(in: VsOut) -> @location(0) vec4<f32> {
    let d0 = load_depth_uv(in.uv);
    if (d0 >= 0.9999) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let nr = textureSampleLevel(normal_rough_tex, lin_sampler, in.uv, 0.0);
    if (dot(nr.xyz, nr.xyz) < 0.1) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let n = normalize(nr.xyz);
    let wp = world_pos_from_depth(in.uv, d0);
    let onb = build_onb(n);

    let ray_count = select(8u, 4u, u.clip_planes.z < 0.5);
    let steps = 6u;
    let noise = ign(in.pos.xy);
    let noise2 = ign(in.pos.xy + vec2<f32>(17.3, 31.7));
    var gi_accum = vec3<f32>(0.0);

    for (var ri = 0u; ri < ray_count; ri++) {
        // Golden-ratio + IGN stratified hemisphere sampling (eliminates discrete radial fan spokes!)
        let u1 = fract(noise + f32(ri) / f32(ray_count));
        let u2 = fract(noise2 + f32(ri) * 0.618034);
        let phi = u1 * (2.0 * PI);
        let elev = sqrt(clamp(0.18 + 0.78 * u2, 0.05, 0.99));
        let sin_t = sqrt(max(1.0 - elev * elev, 0.0));
        let local_dir = vec3<f32>(cos(phi) * sin_t, sin(phi) * sin_t, elev);
        let ray_dir = normalize(onb * local_dir);

        var t = 0.22 + 0.28 * fract(noise * 5.7 + f32(ri) * 0.37);
        var step_len = 0.36;
        for (var si = 0u; si < steps; si++) {
            let p = wp + n * 0.06 + ray_dir * t;
            let clip = u.view_proj * vec4<f32>(p, 1.0);
            if (clip.w <= 0.05) {
                break;
            }
            let ndc = clip.xyz / clip.w;
            let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
            if (suv.x < 0.01 || suv.x > 0.99 || suv.y < 0.01 || suv.y > 0.99 || ndc.z < 0.0 || ndc.z > 1.0) {
                break;
            }
            let sd = load_depth_uv(suv);
            if (sd < 0.9999) {
                let ray_z = -(u.view * vec4<f32>(p, 1.0)).z;
                let scene_z = view_z_from_depth(suv, sd);
                let dz = ray_z - scene_z;
                let thick = max(0.75, step_len * 2.2);
                if (dz > 0.02 && dz < thick) {
                    let hit_hdr = min(textureSampleLevel(hdr_tex, lin_sampler, suv, 0.0).rgb, vec3<f32>(2.4));
                    let edge_x = smoothstep(0.0, 0.10, min(suv.x, 1.0 - suv.x));
                    let edge_y = smoothstep(0.0, 0.10, min(suv.y, 1.0 - suv.y));
                    let dist_atten = 1.0 / (1.0 + t * t * 0.22);
                    let cos_w = max(dot(n, ray_dir), 0.0);
                    gi_accum += hit_hdr * (edge_x * edge_y * dist_atten * cos_w);
                    break;
                }
            }
            t += step_len;
            step_len *= 1.42;
        }
    }

    let gi = (gi_accum / f32(ray_count)) * 0.52;
    return vec4<f32>(min(gi, vec3<f32>(1.2)), 1.0);
}

// 7x7 Depth- & Normal-Aware Bilateral Denoiser on Half-Res SSGI (silky smooth color bounce!)
@fragment
fn fs_ssgi_blur(in: VsOut) -> @location(0) vec4<f32> {
    let center_d = load_depth_uv(in.uv);
    if (center_d >= 0.9999) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let center_z = view_z_from_depth(in.uv, center_d);
    let center_n = normalize(textureSampleLevel(normal_rough_tex, lin_sampler, in.uv, 0.0).xyz + vec3<f32>(0.0, 0.0001, 0.0));
    let texel = u.res_params.zw * 2.8;

    var acc = vec3<f32>(0.0);
    var wsum = 0.0;
    for (var y = -3; y <= 3; y++) {
        for (var x = -3; x <= 3; x++) {
            let suv = clamp(in.uv + vec2<f32>(f32(x), f32(y)) * texel, vec2<f32>(0.002), vec2<f32>(0.998));
            let sd = load_depth_uv(suv);
            let sz = view_z_from_depth(suv, sd);
            let sn = normalize(textureSampleLevel(normal_rough_tex, lin_sampler, suv, 0.0).xyz + vec3<f32>(0.0, 0.0001, 0.0));
            let dz = abs(sz - center_z);
            let spatial = exp(-f32(x * x + y * y) * 0.14);
            let depth_w = exp(-dz * dz * 10.0 / max(center_z * center_z * 0.05, 0.04));
            let nrm_w = pow(max(dot(center_n, sn), 0.0), 4.0);
            let w = spatial * depth_w * nrm_w;
            // hdr_tex binds raw half-res SSGI in blur pass
            acc += textureSampleLevel(hdr_tex, lin_sampler, suv, 0.0).rgb * w;
            wsum += w;
        }
    }
    return vec4<f32>(acc / max(wsum, 1e-4), 1.0);
}
