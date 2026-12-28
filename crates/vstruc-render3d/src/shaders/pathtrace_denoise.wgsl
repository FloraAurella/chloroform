// Milestone 4: Albedo-Demodulated 4-Pass À-Trous Edge-Aware Wavelet Denoiser
// Preserves crisp PBR textures (marble veins, wood grain, terrazzo chips), specular glass edges,
// and silhouette sharpness while removing Monte Carlo path-tracing variance cleanly at 16–32 SPP.

struct DenoiseUniforms {
    res_params: vec4<f32>, // x = width, y = height, z = inv_spp, w = step_size
    cfg_params: vec4<f32>, // x = sigma_nrm, y = sigma_depth, z = sigma_luma, w = enable_denoise
}

@group(0) @binding(0) var<uniform> d: DenoiseUniforms;
@group(0) @binding(1) var<storage, read> accum_buf: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> albedo_buf: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> nrm_depth_buf: array<vec4<f32>>;
@group(0) @binding(4) var src_tex: texture_2d<f32>;
@group(0) @binding(5) var lin_sampler: sampler;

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

fn load_idx(coord: vec2<i32>) -> u32 {
    let w = i32(d.res_params.x);
    let h = i32(d.res_params.y);
    let c = clamp(coord, vec2<i32>(0), vec2<i32>(w - 1, h - 1));
    return u32(c.y * w + c.x);
}

// Pass 0: Resolve accumulated radiance / SPP, apply gentle 3x3 firefly outlier clamp & demodulate diffuse albedo
@fragment
fn fs_demodulate(in: VsOut) -> @location(0) vec4<f32> {
    let coord = vec2<i32>(in.pos.xy);
    let idx = load_idx(coord);
    var rad = accum_buf[idx].rgb * d.res_params.z;
    if (d.cfg_params.w < 0.5) {
        return vec4<f32>(rad, 1.0);
    }

    // Mild neighborhood firefly suppression (clamps isolated single-pixel caustic spikes > 3x local mean)
    var nb_sum = vec3<f32>(0.0);
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            if (dx == 0 && dy == 0) {
                continue;
            }
            nb_sum += accum_buf[load_idx(coord + vec2<i32>(dx, dy))].rgb * d.res_params.z;
        }
    }
    let nb_avg = nb_sum * 0.125;
    rad = min(rad, nb_avg * 3.2 + vec3<f32>(0.45));

    let alb_info = albedo_buf[idx];
    let is_spec = alb_info.a > 0.5;
    let denom = select(max(alb_info.rgb, vec3<f32>(0.04)), vec3<f32>(1.0), is_spec);
    return vec4<f32>(rad / denom, alb_info.a);
}

// Passes 1..4: 5x5 À-Trous Wavelet Filter with Normal + Depth + Albedo + Luminance edge stopping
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

    let c_alb = albedo_buf[c_idx];
    let c_is_spec = c_alb.a > 0.5;
    let c_luma = dot(center.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    // Tighter filter on glass/mirrors so refraction edges & reflections stay crisp!
    let luma_sigma = select(d.cfg_params.z, d.cfg_params.z * 0.35, c_is_spec);
    let depth_sigma = max(c_depth * d.cfg_params.y, 0.015);

    let k = array<f32, 3>(1.0, 2.0 / 3.0, 1.0 / 6.0);
    var acc = center.rgb;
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
            let s_col = textureLoad(src_tex, sc, 0).rgb;
            let s_alb = albedo_buf[s_idx];

            // Strongly damp cross-bleed across diffuse <-> glass/specular boundaries without hard 1px halo
            let spec_gate = select(1.0, 0.08, abs(s_alb.a - c_alb.a) > 0.5);

            let w_n = pow(max(dot(c_nrm, s_nd.xyz), 0.0), d.cfg_params.x);
            let dz = abs(c_depth - s_nd.w) / depth_sigma;
            let w_z = exp(-dz * dz);
            let s_luma = dot(s_col, vec3<f32>(0.2126, 0.7152, 0.0722));
            let dl = abs(c_luma - s_luma) / max(luma_sigma * (0.25 + c_luma), 0.08);
            let w_l = exp(-dl * dl);

            let kw = k[abs(dx)] * k[abs(dy)];
            let wt = kw * w_n * w_z * w_l * spec_gate;
            acc += s_col * wt;
            w_sum += wt;
        }
    }

    return vec4<f32>(acc / max(w_sum, 1e-5), center.a);
}

struct RemodOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) linear_depth: f32,
}

// Final Pass: Remodulate denoised irradiance with crisp surface albedo + export linear depth AOV for M5 VFX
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
