// Fullscreen HDR Skybox Pass (MRT output: writes sky HDR + sentinel normal=(0,0,0), roughness=1.0).
// Milestone 5: Adds procedural twinkling starfield, rippling polar aurora curtains, and storm lightning glow.

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,        // xyz = cam pos, w = time_sec
    fog_color_density: vec4<f32>,
    fog_params: vec4<f32>,
    dir_light_vp: mat4x4<f32>,
    spot_light_vp: mat4x4<f32>,
    shadow_params: vec4<f32>,
    extra_params: vec4<f32>,      // x = ripples, y = starfield_intensity, z = aurora_intensity, w = lightning_flash
    extra_params2: vec4<f32>,     // x = rain_intensity, y = screen_w, z = screen_h, w = micro_detail
    wind_params: vec4<f32>,
    flow_params: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var env_cube: texture_cube<f32>;
@group(0) @binding(2) var env_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

struct FsOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
    @location(2) albedo_aov: vec4<f32>,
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
    out.pos = vec4<f32>(p, 0.99999, 1.0);
    out.ndc = p;
    return out;
}

fn sky_hash3(p_in: vec3<f32>) -> f32 {
    var p = fract(p_in * 0.3183099 + vec3<f32>(0.1, 0.2, 0.3));
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

fn sky_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = sky_hash3(vec3<f32>(i.x, i.y, 1.0));
    let b = sky_hash3(vec3<f32>(i.x + 1.0, i.y, 1.0));
    let c = sky_hash3(vec3<f32>(i.x, i.y + 1.0, 1.0));
    let d = sky_hash3(vec3<f32>(i.x + 1.0, i.y + 1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn eval_starfield(dir: vec3<f32>, t: f32, intensity: f32) -> vec3<f32> {
    if (intensity <= 0.001 || dir.y <= 0.02) {
        return vec3<f32>(0.0);
    }
    let elev_mask = smoothstep(0.04, 0.28, dir.y);
    var stars = vec3<f32>(0.0);
    // Two star density layers (crisp bright guide stars + fine background stardust)
    let p1 = dir * 135.0;
    let c1 = floor(p1);
    let f1 = fract(p1) - vec3<f32>(0.5);
    let h1 = sky_hash3(c1);
    if (h1 > 0.968) {
        let d = length(f1);
        let tw = 0.72 + 0.28 * sin(t * (2.2 + h1 * 4.0) + h1 * 62.0);
        let b = smoothstep(0.24, 0.02, d) * pow((h1 - 0.968) / 0.032, 1.6) * tw * 3.8;
        let tint = mix(vec3<f32>(0.78, 0.88, 1.0), vec3<f32>(1.0, 0.91, 0.76), fract(h1 * 43.1));
        stars += tint * b;
    }
    let p2 = dir * 240.0;
    let c2 = floor(p2);
    let f2 = fract(p2) - vec3<f32>(0.5);
    let h2 = sky_hash3(c2 + vec3<f32>(19.0, 7.0, 31.0));
    if (h2 > 0.974) {
        let d = length(f2);
        let b = smoothstep(0.22, 0.03, d) * ((h2 - 0.974) / 0.026) * 1.4;
        stars += vec3<f32>(0.82, 0.89, 1.0) * b;
    }
    return stars * elev_mask * intensity;
}

fn eval_aurora(dir: vec3<f32>, t: f32, intensity: f32) -> vec3<f32> {
    if (intensity <= 0.001 || dir.y <= 0.04) {
        return vec3<f32>(0.0);
    }
    let col_a = vec3<f32>(0.14, 0.94, 0.58);
    let col_b = vec3<f32>(0.28, 0.44, 0.98);
    let horiz = dir.xz / max(dir.y + 0.22, 0.25);
    var acc = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let fi = f32(i);
        let scale = 0.75 + fi * 0.28;
        let q = horiz * scale + vec2<f32>(t * (0.04 + fi * 0.012), -t * 0.025 + fi * 1.7);
        let wave = sin(q.x * 2.1 + sky_noise2(q * 1.3) * 3.4) * 0.5 + 0.5;
        let ribbon = pow(clamp(1.0 - abs(q.y * 0.55 - (wave - 0.5) * 1.4), 0.0, 1.0), 4.2);
        let shimmer = 0.6 + 0.4 * sky_noise2(vec2<f32>(q.x * 4.5, t * 0.18 + fi * 3.1));
        let band_col = mix(col_a, col_b, clamp(fi / 3.0 + dir.y * 0.45, 0.0, 1.0));
        acc += band_col * ribbon * shimmer * (0.42 - fi * 0.07);
    }
    let elev = smoothstep(0.06, 0.26, dir.y) * (1.0 - smoothstep(0.62, 0.95, dir.y));
    return acc * elev * intensity;
}

@fragment
fn fs_main(in: VsOut) -> FsOut {
    let world_far = frame.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let dir = normalize(world_far.xyz / world_far.w - frame.camera_pos.xyz);
    let t = frame.camera_pos.w;
    var col = textureSample(env_cube, env_sampler, dir).rgb * frame.fog_params.y;

    // M5 Sky Atmosphere VFX (stars, aurora, storm lightning cloud scatter)
    col += eval_starfield(dir, t, frame.extra_params.y);
    col += eval_aurora(dir, t, frame.extra_params.z);
    let flash = frame.extra_params.w;
    if (flash > 0.005) {
        let cloud_glow = smoothstep(-0.05, 0.55, dir.y);
        col += vec3<f32>(0.55, 0.68, 0.95) * flash * cloud_glow * 0.85;
    }

    let fog_d = frame.fog_color_density.w;
    if (fog_d > 0.0001) {
        let horizon = pow(1.0 - clamp(abs(dir.y), 0.0, 1.0), 3.0);
        let fog_amount = clamp(horizon * (1.0 - exp(-fog_d * 48.0)), 0.0, 0.92);
        col = mix(col, frame.fog_color_density.rgb, fog_amount);
    }
    var out: FsOut;
    out.hdr_color = vec4<f32>(col, 1.0);
    out.normal_rough = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.albedo_aov = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    return out;
}
