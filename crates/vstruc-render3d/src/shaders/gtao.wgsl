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
    let vnrm = normalize((u.view * vec4<f32>(normalize(nr.xyz), 0.0)).xyz);
    let depth_m = max(-vpos.z, 0.15);

    // Screen-space sampling radius scaled by inverse distance (0.85m world radius)
    let world_radius = 0.85;
    let proj_scale = abs(u.proj[1][1]) * 0.5;
    let screen_radius = clamp((world_radius * proj_scale) / depth_m, 0.004, 0.075);

    let noise = ign(in.pos.xy);
    let dir_count = select(6u, 4u, u.clip_planes.z < 0.5);
    let steps = 4u;
    var occ = 0.0;

    for (var di = 0u; di < dir_count; di++) {
        let angle = (f32(di) + noise) * (2.0 * PI / f32(dir_count));
        let dir2 = vec2<f32>(cos(angle), sin(angle));
        let aspect_corr = vec2<f32>(u.res_params.y / max(u.res_params.x, 1.0), 1.0);
        let step_dir = dir2 * aspect_corr;

        var max_horizon = 0.0;
        for (var si = 1u; si <= steps; si++) {
            let frac = (f32(si) - 0.35 + 0.35 * fract(noise * 7.13 + f32(di))) / f32(steps);
            let suv = in.uv + step_dir * (screen_radius * frac);
            if (suv.x < 0.002 || suv.x > 0.998 || suv.y < 0.002 || suv.y > 0.998) {
                continue;
            }
            let sd = load_depth_uv(suv);
            if (sd >= 0.9999) {
                continue;
            }
            let spos = view_pos_from_depth(suv, sd);
            let delta = spos - vpos;
            let dist2 = dot(delta, delta);
            let dist = sqrt(max(dist2, 1e-6));
            let falloff = clamp(1.0 - dist / (world_radius * 1.45), 0.0, 1.0);
            let horizon = max(dot(vnrm, delta / dist) - 0.10, 0.0) * falloff * falloff;
            max_horizon = max(max_horizon, horizon);
        }
        occ += max_horizon;
    }

    occ = clamp((occ / f32(dir_count)) * 1.65 * u.fx_params.x, 0.0, 0.88);
    let ao = clamp(1.0 - occ, 0.12, 1.0);
    return vec4<f32>(ao, ao, ao, 1.0);
}

@fragment
fn fs_gtao_blur(in: VsOut) -> @location(0) vec4<f32> {
    let center_d = load_depth_uv(in.uv);
    if (center_d >= 0.9999) {
        return vec4<f32>(1.0, 1.0, 1.0, 1.0);
    }
    let center_z = -view_pos_from_depth(in.uv, center_d).z;
    let texel = u.res_params.zw;

    var sum = 0.0;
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
            sum += textureSampleLevel(ao_src_tex, lin_sampler, suv, 0.0).r * w;
            wsum += w;
        }
    }
    let ao = clamp(sum / max(wsum, 1e-4), 0.10, 1.0);
    return vec4<f32>(ao, ao, ao, 1.0);
}
