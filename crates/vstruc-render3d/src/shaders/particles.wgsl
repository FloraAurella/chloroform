// Milestone 5: Unified Depth-Tested GPU 3D Venue VFX Particle Shader
// Supports Snowfall, Rain Streaks, Billowing Smoke/Steam, HDR Embers/Fireflies, Dust Motes, and Ground Mist.
// Works identically in both `raster_pbr` (NDC R32Float depth) and `pathtrace` (linear AOV depth) before Bloom & AgX.

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;
const MAX_LIGHTS: u32 = 32u;

struct VfxFrameUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos_time: vec4<f32>,   // xyz = cam pos, w = time_sec
    cam_right_near: vec4<f32>, // xyz = right, w = near
    cam_up_far: vec4<f32>,     // xyz = up, w = far
    cam_fwd_mode: vec4<f32>,   // xyz = fwd, w = depth_mode (0=NDC, 1=linear ray dist)
    res_lights: vec4<f32>,     // x = w, y = h, z = light_count, w = seed
}

struct VfxLightGpu {
    pos_type: vec4<f32>,
    dir_range: vec4<f32>,
    color_int: vec4<f32>,
    spot_params: vec4<f32>,
}

struct VfxLightBuffer {
    lights: array<VfxLightGpu, 32>,
}

struct VfxEmitterUniform {
    pos_kind: vec4<f32>,      // xyz = emitter origin/center, w = kind (0=snow,1=rain,2=smoke,3=embers,4=dust,5=mist)
    wind_param0: vec4<f32>,   // xyz = wind/vel, w = volume_radius or rise_height
    color_opacity: vec4<f32>, // rgb = color, w = opacity or HDR intensity
    shape_params: vec4<f32>,  // x = size, y = turbulence/spread, z = speed/pulse, w = extra (emit_r/thickness/streak_len)
    meta_params: vec4<f32>,   // x = count, y = emitter_seed, z = soft_fade_dist, w = ambient_boost
}

@group(0) @binding(0) var<uniform> vf: VfxFrameUniforms;
@group(0) @binding(1) var<uniform> light_buf: VfxLightBuffer;
@group(0) @binding(2) var depth_tex: texture_2d<f32>;

@group(1) @binding(0) var<uniform> em: VfxEmitterUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,    // [-1..1]^2
    @location(1) world_pos: vec3<f32>,
    @location(2) depth_info: vec4<f32>,  // x = view_z, y = ray_dist, z = soft_fade, w = life_alpha
    @location(3) style_info: vec4<f32>,  // x = kind, y = rand_seed, z = bokeh_factor, w = age
}

fn hash11(p_in: f32) -> f32 {
    var p = fract(p_in * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return fract(p);
}

fn hash41(id: u32, seed: f32) -> vec4<f32> {
    let f = f32(id) + seed * 131.73;
    return vec4<f32>(
        hash11(f * 1.13 + 0.17),
        hash11(f * 2.71 + 19.31),
        hash11(f * 4.37 + 53.89),
        hash11(f * 7.19 + 97.43),
    );
}

fn wrap_coord(v: f32, center: f32, half_extent: f32) -> f32 {
    let span = half_extent * 2.0;
    let rel = v - (center - half_extent);
    let wrapped = rel - floor(rel / span) * span;
    return (center - half_extent) + wrapped;
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let q = quad[vi];
    let t = vf.cam_pos_time.w;
    let cam_pos = vf.cam_pos_time.xyz;
    let cam_right = vf.cam_right_near.xyz;
    let cam_up = vf.cam_up_far.xyz;
    let cam_fwd = vf.cam_fwd_mode.xyz;
    let kind = u32(em.pos_kind.w + 0.5);
    let r = hash41(ii, em.meta_params.y);

    var center = vec3<f32>(0.0);
    var sx = em.shape_params.x;
    var sy = em.shape_params.x;
    var rot = r.w * TAU;
    var life_alpha = 1.0;
    var bokeh = 0.0;
    var age = r.w;
    var use_vel_align = false;
    var vel_dir = vec3<f32>(0.0, -1.0, 0.0);

    if (kind == 0u) {
        // Snowfall: camera-following seamless wrap volume with gentle curl gusts & near-lens bokeh
        let rad = max(em.wind_param0.w, 4.0);
        let turb = em.shape_params.y;
        let base_p = (r.xyz * 2.0 - vec3<f32>(1.0)) * rad;
        let phase = r.w * TAU + t * (0.65 + r.x * 0.55);
        let sway = vec3<f32>(
            sin(phase + base_p.y * 0.35) * 0.65 * turb,
            cos(phase * 0.7 + base_p.x * 0.25) * 0.12 * turb,
            cos(phase * 0.85 + base_p.z * 0.35) * 0.55 * turb,
        );
        let fall_scale = 0.72 + r.y * 0.56;
        let raw_p = base_p + em.wind_param0.xyz * (t * fall_scale) + sway;
        center = vec3<f32>(
            wrap_coord(raw_p.x, cam_pos.x, rad),
            wrap_coord(raw_p.y, cam_pos.y + 1.5, rad * 0.65),
            wrap_coord(raw_p.z, cam_pos.z, rad),
        );
        // Keep snow above y = -0.3
        if (center.y < -0.2) {
            center.y += rad * 1.3;
        }
        let dist = length(center - cam_pos);
        // Near-camera bokeh enlargement + gentle edge fade so snow never pops at volume boundary
        let size_var = 0.62 + r.z * 0.92;
        bokeh = clamp((3.2 - dist) / 2.6, 0.0, 1.0);
        let s = em.shape_params.x * size_var * (1.0 + bokeh * 1.35);
        sx = s;
        sy = s;
        let near_fade = smoothstep(0.65, 1.55, dist);
        let far_fade = 1.0 - smoothstep(rad * 0.72, rad * 0.98, dist);
        life_alpha = near_fade * far_fade * (1.0 - bokeh * 0.42);
        rot = r.w * TAU + t * (0.4 + r.x * 0.6);
    } else if (kind == 1u) {
        // Rain: fast angled velocity-aligned streaks
        let rad = max(em.wind_param0.w, 4.0);
        let base_p = (r.xyz * 2.0 - vec3<f32>(1.0)) * rad;
        let spd_var = 0.82 + r.w * 0.36;
        let raw_p = base_p + em.wind_param0.xyz * (t * spd_var);
        center = vec3<f32>(
            wrap_coord(raw_p.x, cam_pos.x, rad),
            wrap_coord(raw_p.y, cam_pos.y + 1.0, rad * 0.6),
            wrap_coord(raw_p.z, cam_pos.z, rad),
        );
        let dist = length(center - cam_pos);
        use_vel_align = true;
        vel_dir = normalize(em.wind_param0.xyz + vec3<f32>(0.0, -0.001, 0.0));
        sx = max(em.shape_params.x, 0.008);
        sy = max(em.shape_params.w, 0.25) * (0.75 + r.w * 0.5);
        life_alpha = smoothstep(0.8, 1.8, dist) * (1.0 - smoothstep(rad * 0.7, rad * 0.98, dist));
    } else if (kind == 2u) {
        // Smoke / Chimney Plume / Fountain Steam: rising expanding FBM billows
        let rise_h = max(em.wind_param0.w, 0.5);
        let rise_spd = max(em.shape_params.z, 0.05);
        let cycle = rise_h / rise_spd;
        age = fract(r.w + t / max(cycle, 0.2));
        let emit_r = em.shape_params.w;
        let spread = em.shape_params.y;
        let ang = r.x * TAU + age * 1.4;
        let rad_now = emit_r * sqrt(r.y) + spread * pow(age, 0.85) * (0.45 + 0.55 * r.z);
        let drift = em.wind_param0.xyz * (age * cycle * 0.55);
        center = em.pos_kind.xyz + vec3<f32>(
            cos(ang) * rad_now + drift.x + sin(t * 0.7 + r.y * TAU) * 0.22 * age,
            age * rise_h + drift.y,
            sin(ang) * rad_now + drift.z + cos(t * 0.6 + r.x * TAU) * 0.22 * age,
        );
        let s = em.shape_params.x * (0.45 + 1.45 * pow(age, 0.72)) * (0.8 + 0.4 * r.z);
        sx = s;
        sy = s;
        rot = r.x * TAU + age * (r.y - 0.5) * 2.6;
        let fade_in = smoothstep(0.0, 0.15, age);
        let fade_out = 1.0 - smoothstep(0.48, 1.0, age);
        life_alpha = fade_in * fade_out;
    } else if (kind == 3u) {
        // Embers / Fireflies / Magic Motes: glowing HDR pulsing particles
        let h_span = max(em.wind_param0.w, 0.5);
        let spread = max(em.shape_params.y, 0.25);
        let rise_spd = em.shape_params.z;
        let ang = r.x * TAU;
        let rad_now = spread * sqrt(r.y);
        let pulse_spd = max(em.shape_params.w, 0.5);
        if (abs(rise_spd) > 0.02) {
            let cycle = h_span / max(abs(rise_spd), 0.05);
            age = fract(r.w + t / max(cycle, 0.5));
            let y_off = select(age * h_span, (1.0 - age) * h_span, rise_spd < 0.0);
            let swirl = vec3<f32>(
                sin(t * 1.3 + r.x * 13.0) * 0.45,
                0.0,
                cos(t * 1.1 + r.y * 17.0) * 0.45,
            );
            center = em.pos_kind.xyz + vec3<f32>(cos(ang) * rad_now, y_off, sin(ang) * rad_now) + swirl;
            life_alpha = smoothstep(0.0, 0.15, age) * (1.0 - smoothstep(0.65, 1.0, age));
        } else {
            // Gently hovering fireflies
            let bob = vec3<f32>(
                sin(t * 0.75 + r.x * 19.0) * 0.65,
                sin(t * 0.95 + r.z * 23.0) * 0.38,
                cos(t * 0.68 + r.y * 17.0) * 0.65,
            );
            center = em.pos_kind.xyz + vec3<f32>(cos(ang) * rad_now, r.z * h_span, sin(ang) * rad_now) + bob;
            life_alpha = 1.0;
        }
        let pulse = 0.45 + 0.55 * (0.5 + 0.5 * sin(t * pulse_spd + r.w * TAU * 3.0));
        life_alpha *= pulse;
        let s = em.shape_params.x * (0.65 + r.z * 0.85);
        sx = s;
        sy = s;
    } else if (kind == 4u) {
        // Dust Motes: slow floating sunlit/lamplit particles in camera volume
        let rad = max(em.wind_param0.w, 3.0);
        let base_p = (r.xyz * 2.0 - vec3<f32>(1.0)) * rad;
        let drift = vec3<f32>(
            sin(t * 0.28 + r.x * 17.0) * 0.55 + t * 0.08,
            cos(t * 0.22 + r.y * 21.0) * 0.35,
            sin(t * 0.25 + r.z * 19.0) * 0.55,
        );
        let raw_p = base_p + drift;
        center = vec3<f32>(
            wrap_coord(raw_p.x, cam_pos.x, rad),
            wrap_coord(raw_p.y, cam_pos.y + 0.5, rad * 0.55),
            wrap_coord(raw_p.z, cam_pos.z, rad),
        );
        let dist = length(center - cam_pos);
        let s = em.shape_params.x * (0.6 + r.w * 0.9);
        sx = s;
        sy = s;
        let shimmer = 0.55 + 0.45 * sin(t * 1.4 + r.w * TAU * 4.0);
        life_alpha = shimmer * smoothstep(0.6, 1.8, dist) * (1.0 - smoothstep(rad * 0.65, rad * 0.98, dist));
    } else {
        // GroundMist (kind == 5): wide soft drifting low-altitude mist bank
        let rad = max(em.wind_param0.w, 2.0);
        let thick = max(em.shape_params.w, 0.2);
        let drift_spd = em.shape_params.z;
        let ang = r.x * TAU;
        let dist_r = rad * sqrt(r.y);
        let base_x = cos(ang) * dist_r + sin(t * drift_spd * 0.45 + r.z * TAU) * 1.4;
        let base_z = sin(ang) * dist_r + cos(t * drift_spd * 0.38 + r.w * TAU) * 1.4;
        center = vec3<f32>(
            em.pos_kind.x + base_x,
            em.pos_kind.y + (r.z - 0.35) * thick,
            em.pos_kind.z + base_z,
        );
        let s = em.shape_params.x * (0.75 + r.w * 0.75);
        sx = s * 1.75;
        sy = s * 0.78;
        rot = (r.w - 0.5) * 0.5 + sin(t * 0.15 + r.x * TAU) * 0.15;
        let edge_fade = 1.0 - smoothstep(rad * 0.65, rad, dist_r);
        life_alpha = edge_fade;
    }

    var out: VsOut;
    let to_p = center - cam_pos;
    let view_z = dot(to_p, cam_fwd);
    let ray_dist = length(to_p);
    if (view_z < vf.cam_right_near.w + 0.12 || life_alpha <= 0.002) {
        out.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        out.local_uv = vec2<f32>(0.0);
        out.world_pos = center;
        out.depth_info = vec4<f32>(0.0);
        out.style_info = vec4<f32>(0.0);
        return out;
    }

    var right_ax: vec3<f32>;
    var up_ax: vec3<f32>;
    if (use_vel_align) {
        up_ax = vel_dir;
        let side = cross(cam_fwd, up_ax);
        let side_len = length(side);
        right_ax = select(cam_right, side / max(side_len, 1e-4), side_len > 1e-3);
    } else {
        let cr = cos(rot);
        let sr = sin(rot);
        right_ax = cam_right * cr - cam_up * sr;
        up_ax = cam_right * sr + cam_up * cr;
    }

    let world_p = center + right_ax * (q.x * sx) + up_ax * (q.y * sy);
    out.pos = vf.view_proj * vec4<f32>(world_p, 1.0);
    out.local_uv = q;
    out.world_pos = world_p;
    out.depth_info = vec4<f32>(view_z, ray_dist, em.meta_params.z, life_alpha);
    out.style_info = vec4<f32>(em.pos_kind.w, r.w, bokeh, age);
    return out;
}

// Smooth 2D value noise + 3-octave FBM for soft smoke & ground mist puffs
fn vhash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let d = dot(q, q + 45.32);
    return fract((q.x + d) * (q.y + d));
}

fn vnoise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = vhash2(i);
    let b = vhash2(i + vec2<f32>(1.0, 0.0));
    let c = vhash2(i + vec2<f32>(0.0, 1.0));
    let d = vhash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm3(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var acc = 0.0;
    var amp = 0.54;
    for (var i = 0; i < 3; i++) {
        acc += vnoise2(p) * amp;
        p = p * 2.05 + vec2<f32>(17.3, 9.7);
        amp *= 0.5;
    }
    return acc;
}

fn sample_scene_depth_m(frag_xy: vec2<f32>) -> f32 {
    let max_c = vec2<i32>(i32(vf.res_lights.x) - 1, i32(vf.res_lights.y) - 1);
    let coord = clamp(vec2<i32>(frag_xy), vec2<i32>(0), max_c);
    let d = textureLoad(depth_tex, coord, 0).r;
    if (vf.cam_fwd_mode.w > 0.5) {
        // PathTrace linear world ray distance AOV
        return select(d, 1000.0, d <= 0.001 || d >= 900.0);
    }
    // Raster PBR NDC depth
    if (d >= 0.9999) {
        return vf.cam_up_far.w;
    }
    let uv = frag_xy / max(vf.res_lights.xy, vec2<f32>(1.0));
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let vp = vf.inv_proj * ndc;
    return max(-vp.z / max(vp.w, 1e-6), vf.cam_right_near.w);
}

fn eval_particle_lighting(world_p: vec3<f32>) -> vec3<f32> {
    let count = min(u32(vf.res_lights.z + 0.5), MAX_LIGHTS);
    var lit = vec3<f32>(0.24, 0.28, 0.36) * max(em.meta_params.w, 0.4);
    for (var i = 0u; i < count; i++) {
        let lt = light_buf.lights[i];
        let kind = u32(lt.pos_type.w + 0.5);
        if (kind == 0u) {
            lit += lt.color_int.rgb * lt.color_int.w * 0.24;
        } else {
            let to_l = lt.pos_type.xyz - world_p;
            let dist = max(length(to_l), 0.35);
            let range = max(lt.dir_range.w, 1.0);
            if (dist < range) {
                let smooth_f = pow(clamp(1.0 - pow(dist / range, 4.0), 0.0, 1.0), 2.0);
                var atten = smooth_f / (dist * dist + 1.2);
                if (kind == 2u) {
                    let l_dir = to_l / dist;
                    let sdir = normalize(lt.dir_range.xyz);
                    let theta = dot(-l_dir, sdir);
                    let eps = max(lt.spot_params.x - lt.spot_params.y, 0.001);
                    let cone = clamp((theta - lt.spot_params.y) / eps, 0.0, 1.0);
                    atten *= cone * cone;
                }
                lit += lt.color_int.rgb * lt.color_int.w * atten * 0.42;
            }
        }
    }
    return min(lit, vec3<f32>(4.5));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.local_uv, in.local_uv);
    if (r2 >= 1.0) {
        discard;
    }

    let scene_d = sample_scene_depth_m(in.pos.xy);
    let particle_d = select(in.depth_info.x, in.depth_info.y, vf.cam_fwd_mode.w > 0.5);
    let depth_diff = scene_d - particle_d;
    if (depth_diff <= 0.0) {
        discard;
    }
    let soft_fade = clamp(depth_diff / max(in.depth_info.z, 0.05), 0.0, 1.0);

    let kind = u32(in.style_info.x + 0.5);
    let r = sqrt(r2);
    var col = em.color_opacity.rgb;
    var alpha = 0.0;

    if (kind == 0u) {
        // Snowfall: soft crystalline core with dreamy bokeh disc when close to lens
        let bokeh = in.style_info.z;
        let core = exp(-r2 * mix(4.2, 1.8, bokeh));
        let edge = smoothstep(1.0, 0.25, r);
        let shape = mix(core * edge, smoothstep(1.0, 0.52, r) * 0.72, bokeh);
        let lit = eval_particle_lighting(in.world_pos);
        col = em.color_opacity.rgb * (vec3<f32>(0.42, 0.48, 0.60) + lit * 0.95);
        alpha = shape * in.depth_info.w * soft_fade * clamp(em.color_opacity.w, 0.1, 1.0);
    } else if (kind == 1u) {
        // Rain streak: thin crisp velocity-aligned glossy highlight
        let sx = exp(-in.local_uv.x * in.local_uv.x * 10.5);
        let sy = smoothstep(1.0, 0.12, abs(in.local_uv.y));
        let lit = eval_particle_lighting(in.world_pos);
        col = em.color_opacity.rgb * (vec3<f32>(0.35, 0.42, 0.55) + lit * 1.15);
        alpha = sx * sy * in.depth_info.w * soft_fade * 0.52;
    } else if (kind == 2u || kind == 5u) {
        // Smoke / Steam / GroundMist: billowing soft FBM cloud puff
        let seed_off = vec2<f32>(in.style_info.y * 19.3, in.style_info.y * 37.1);
        let n_val = fbm3(in.local_uv * 2.1 + seed_off + vec2<f32>(0.0, -vf.cam_pos_time.w * 0.12));
        let radial = pow(clamp(1.0 - r2, 0.0, 1.0), 1.85);
        let puff = radial * smoothstep(0.22, 0.85, n_val);
        let lit = eval_particle_lighting(in.world_pos);
        col = em.color_opacity.rgb * (vec3<f32>(0.22, 0.26, 0.34) + lit * 0.88);
        alpha = puff * in.depth_info.w * soft_fade * em.color_opacity.w;
    } else {
        // Embers (3) & DustMotes (4): glowing HDR core + soft optical halo (feeds Bloom!)
        let core = exp(-r2 * 7.5);
        let halo = 0.26 * exp(-r2 * 2.0) * (1.0 - r);
        let glow = core + halo;
        col = em.color_opacity.rgb * em.color_opacity.w * glow;
        alpha = clamp(glow * in.depth_info.w * soft_fade, 0.0, 1.0);
    }

    if (alpha <= 0.0015) {
        discard;
    }
    return vec4<f32>(col, alpha);
}
