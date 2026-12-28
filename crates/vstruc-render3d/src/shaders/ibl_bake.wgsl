// GPU Compute Shaders for Image-Based Lighting (IBL):
// 1. bake_env_cubemap: Physical Rayleigh-Mie Sky OR HDRI equirectangular -> RGBA16F cubemap
// 2. bake_irradiance: Diffuse hemisphere convolution -> 32x32x6 cubemap
// 3. bake_prefilter: GGX importance-sampled specular prefilter per roughness mip
// 4. bake_brdf_lut: Split-sum Cook-Torrance BRDF integration LUT (RG16F/RGBA16F)

const PI: f32 = 3.14159265359;

struct IblParams {
    sun_dir: vec4<f32>,      // xyz normalized sun direction, w = sky_preset_id (0..4)
    extra: vec4<f32>,        // x = use_hdri (0/1), y = roughness (for prefilter), z = ibl_intensity, w = out_size
}

@group(0) @binding(0) var<uniform> params: IblParams;
@group(0) @binding(1) var equirect_tex: texture_2d<f32>;
@group(0) @binding(2) var env_cube: texture_cube<f32>;
@group(0) @binding(3) var lin_sampler: sampler;
@group(0) @binding(4) var out_cube: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var out_lut: texture_storage_2d<rgba16float, write>;

fn cube_dir(face: u32, uv: vec2<f32>) -> vec3<f32> {
    let p = uv * 2.0 - vec2<f32>(1.0, 1.0);
    switch face {
        case 0u: { return normalize(vec3<f32>( 1.0, -p.y, -p.x)); } // +X
        case 1u: { return normalize(vec3<f32>(-1.0, -p.y,  p.x)); } // -X
        case 2u: { return normalize(vec3<f32>( p.x,  1.0,  p.y)); } // +Y
        case 3u: { return normalize(vec3<f32>( p.x, -1.0, -p.y)); } // -Y
        case 4u: { return normalize(vec3<f32>( p.x, -p.y,  1.0)); } // +Z
        default: { return normalize(vec3<f32>(-p.x, -p.y, -1.0)); } // -Z
    }
}

fn sky_hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453123);
}

fn sky_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(sky_hash2(i), sky_hash2(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(sky_hash2(i + vec2<f32>(0.0, 1.0)), sky_hash2(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn sky_fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var a = 0.5;
    for (var i = 0; i < 4; i++) {
        v += a * sky_noise(p);
        p = p * 2.07 + vec2<f32>(13.1, 7.7);
        a *= 0.5;
    }
    return v;
}

fn eval_physical_sky(dir: vec3<f32>) -> vec3<f32> {
    let d = normalize(dir);
    let sun = normalize(params.sun_dir.xyz);
    let preset = u32(params.sun_dir.w + 0.5);
    let up = clamp(d.y, 0.0, 1.0);
    let horizon = pow(1.0 - abs(d.y), 4.0);
    let cos_theta = max(dot(d, sun), 0.0);

    // 0: NightOvercast — moody rainy urban night with subtle warm horizon light pollution
    if (preset == 0u) {
        let zenith = vec3<f32>(0.012, 0.020, 0.042);
        let horiz_col = vec3<f32>(0.055, 0.068, 0.095);
        let warm_pollute = vec3<f32>(0.09, 0.048, 0.022) * pow(max(0.0, 1.0 - abs(d.y) * 2.2), 2.5) * (0.45 + 0.55 * max(0.0, -d.z));
        var sky = mix(horiz_col, zenith, pow(up, 0.55)) + warm_pollute;
        sky += vec3<f32>(0.10, 0.14, 0.22) * pow(cos_theta, 24.0);
        if (d.y < 0.0) {
            sky = mix(horiz_col * 0.65, vec3<f32>(0.008, 0.010, 0.015), clamp(-d.y * 3.0, 0.0, 1.0));
        }
        return sky;
    }
    // 1: ClearDay — Rayleigh-Mie coastal daylight with sunlit cumulus wisps
    if (preset == 1u) {
        let zenith = vec3<f32>(0.14, 0.38, 0.88);
        let horiz_col = vec3<f32>(0.74, 0.86, 1.00);
        let mie = vec3<f32>(1.0, 0.93, 0.80) * (0.38 * pow(cos_theta, 8.0) + 7.5 * pow(cos_theta, 256.0));
        var sky = mix(horiz_col, zenith, pow(up, 0.48)) + mie;
        if (d.y > 0.03) {
            let cuv = d.xz / (d.y + 0.22) * 0.85;
            let c = smoothstep(0.48, 0.78, sky_fbm(cuv)) * smoothstep(0.03, 0.24, d.y) * 0.72;
            let cloud_lit = mix(vec3<f32>(0.78, 0.84, 0.92), vec3<f32>(1.45, 1.38, 1.25), pow(cos_theta, 3.0));
            sky = mix(sky, cloud_lit, c);
        } else if (d.y < 0.0) {
            sky = mix(horiz_col * 0.45, vec3<f32>(0.05, 0.10, 0.16), clamp(-d.y * 3.0, 0.0, 1.0));
        }
        return sky;
    }
    // 2: GoldenHour — high-contrast Mediterranean coastal sunset (deep cobalt zenith + warm glowing horizon & clouds)
    if (preset == 2u) {
        let zenith = vec3<f32>(0.035, 0.095, 0.28);
        let mid = vec3<f32>(0.24, 0.25, 0.36);
        let horiz_col = vec3<f32>(1.15, 0.52, 0.22);
        var sky = mix(mid, zenith, pow(up, 0.52));
        sky = mix(sky, horiz_col, pow(1.0 - up, 3.6) * 0.90);
        sky += vec3<f32>(1.75, 0.88, 0.36) * (0.55 * pow(cos_theta, 10.0) + 14.0 * pow(cos_theta, 240.0));
        if (d.y > 0.02) {
            let cuv = d.xz / (d.y + 0.18) * 0.95;
            let c1 = sky_fbm(cuv);
            let c2 = sky_fbm(cuv * 2.1 + vec2<f32>(4.2, 1.8));
            let cloud_mask = smoothstep(0.46, 0.78, c1 * 0.72 + c2 * 0.28) * smoothstep(0.02, 0.18, d.y) * 0.78;
            let cloud_shadow = vec3<f32>(0.12, 0.14, 0.24);
            let cloud_gold = vec3<f32>(1.95, 0.92, 0.38);
            let rim = clamp(pow(cos_theta, 2.4) * 0.85 + (1.0 - c2) * 0.30, 0.0, 1.0);
            let cloud_col = mix(cloud_shadow, cloud_gold, rim);
            sky = mix(sky, cloud_col, cloud_mask);
        } else if (d.y < 0.0) {
            sky = mix(horiz_col * 0.22, vec3<f32>(0.015, 0.032, 0.062), clamp(-d.y * 3.5, 0.0, 1.0));
        }
        return sky;
    }
    // 3: RainyOvercast — soft cool daylight cloud deck
    if (preset == 3u) {
        let zenith = vec3<f32>(0.24, 0.29, 0.36);
        let horiz_col = vec3<f32>(0.50, 0.55, 0.62);
        var sky = mix(horiz_col, zenith, pow(up, 0.65));
        sky += vec3<f32>(0.20, 0.22, 0.25) * pow(cos_theta, 6.0);
        if (d.y < 0.0) {
            sky = mix(horiz_col * 0.4, vec3<f32>(0.06, 0.065, 0.075), clamp(-d.y * 3.0, 0.0, 1.0));
        }
        return sky;
    }
    // 4: StudioNeutral — clean softbox lookdev dome (overhead key + warm/cool side cards)
    var studio = mix(vec3<f32>(0.14, 0.15, 0.17), vec3<f32>(0.24, 0.26, 0.30), pow(up, 0.7));
    // Overhead softbox
    let top_box = smoothstep(0.68, 0.90, d.y);
    studio += vec3<f32>(2.4, 2.38, 2.32) * top_box;
    // Key warm softbox right-front
    let key_dir = normalize(vec3<f32>(0.72, 0.42, 0.55));
    studio += vec3<f32>(2.8, 2.55, 2.20) * smoothstep(0.86, 0.95, dot(d, key_dir));
    // Cool rim strip left-back
    let rim_dir = normalize(vec3<f32>(-0.78, 0.32, -0.52));
    studio += vec3<f32>(1.25, 1.65, 2.30) * smoothstep(0.84, 0.94, dot(d, rim_dir));
    if (d.y < 0.0) {
        studio = mix(vec3<f32>(0.12, 0.12, 0.13), vec3<f32>(0.05, 0.05, 0.055), clamp(-d.y * 2.5, 0.0, 1.0));
    }
    return studio;
}

@compute @workgroup_size(8, 8, 1)
fn bake_env_cubemap(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = u32(params.extra.w);
    if (gid.x >= size || gid.y >= size || gid.z >= 6u) {
        return;
    }
    let uv = (vec2<f32>(gid.xy) + vec2<f32>(0.5)) / f32(size);
    let dir = cube_dir(gid.z, uv);

    var color: vec3<f32>;
    if (params.extra.x > 0.5) {
        let phi = atan2(dir.z, dir.x);
        let theta = asin(clamp(dir.y, -1.0, 1.0));
        let eq_uv = vec2<f32>(phi / (2.0 * PI) + 0.5, 0.5 - theta / PI);
        color = textureSampleLevel(equirect_tex, lin_sampler, eq_uv, 0.0).rgb;
    } else {
        color = eval_physical_sky(dir);
    }
    color = clamp(color * params.extra.z, vec3<f32>(0.0), vec3<f32>(64.0));
    textureStore(out_cube, vec2<i32>(gid.xy), i32(gid.z), vec4<f32>(color, 1.0));
}

@compute @workgroup_size(8, 8, 1)
fn bake_irradiance(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = u32(params.extra.w);
    if (gid.x >= size || gid.y >= size || gid.z >= 6u) {
        return;
    }
    let uv = (vec2<f32>(gid.xy) + vec2<f32>(0.5)) / f32(size);
    let n = cube_dir(gid.z, uv);
    let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(n.y) < 0.99);
    let right = normalize(cross(up, n));
    let bitangent = cross(n, right);

    var irradiance = vec3<f32>(0.0);
    var samples = 0.0;
    let delta = 0.095;
    var phi = 0.0;
    while (phi < 2.0 * PI) {
        var theta = 0.0;
        while (theta < 0.5 * PI) {
            let st = sin(theta);
            let ct = cos(theta);
            let tangent_sample = vec3<f32>(st * cos(phi), st * sin(phi), ct);
            let sample_vec = tangent_sample.x * right + tangent_sample.y * bitangent + tangent_sample.z * n;
            irradiance += textureSampleLevel(env_cube, lin_sampler, sample_vec, 1.0).rgb * ct * st;
            samples += 1.0;
            theta += delta;
        }
        phi += delta;
    }
    irradiance = PI * irradiance / max(samples, 1.0);
    textureStore(out_cube, vec2<i32>(gid.xy), i32(gid.z), vec4<f32>(irradiance, 1.0));
}

fn radical_inverse_vdc(bits_in: u32) -> f32 {
    var bits = (bits_in << 16u) | (bits_in >> 16u);
    bits = ((bits & 0x55555555u) << 1u) | ((bits & 0xAAAAAAAAu) >> 1u);
    bits = ((bits & 0x33333333u) << 2u) | ((bits & 0xCCCCCCCCu) >> 2u);
    bits = ((bits & 0x0F0F0F0Fu) << 4u) | ((bits & 0xF0F0F0F0u) >> 4u);
    bits = ((bits & 0x00FF00FFu) << 8u) | ((bits & 0xFF00FF00u) >> 8u);
    return f32(bits) * 2.3283064365386963e-10;
}

fn hammersley(i: u32, n: u32) -> vec2<f32> {
    return vec2<f32>(f32(i) / f32(n), radical_inverse_vdc(i));
}

fn importance_sample_ggx(xi: vec2<f32>, n: vec3<f32>, roughness: f32) -> vec3<f32> {
    let a = roughness * roughness;
    let phi = 2.0 * PI * xi.x;
    let cos_theta = sqrt((1.0 - xi.y) / (1.0 + (a * a - 1.0) * xi.y));
    let sin_theta = sqrt(max(1.0 - cos_theta * cos_theta, 0.0));
    let h = vec3<f32>(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta);
    let up = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.z) < 0.999);
    let tangent = normalize(cross(up, n));
    let bitangent = cross(n, tangent);
    return normalize(tangent * h.x + bitangent * h.y + n * h.z);
}

@compute @workgroup_size(8, 8, 1)
fn bake_prefilter(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = u32(params.extra.w);
    if (gid.x >= size || gid.y >= size || gid.z >= 6u) {
        return;
    }
    let uv = (vec2<f32>(gid.xy) + vec2<f32>(0.5)) / f32(size);
    let n = cube_dir(gid.z, uv);
    let r = n;
    let v = r;
    let roughness = clamp(params.extra.y, 0.02, 1.0);

    let sample_count = 64u;
    var prefiltered = vec3<f32>(0.0);
    var total_weight = 0.0;
    for (var i = 0u; i < sample_count; i++) {
        let xi = hammersley(i, sample_count);
        let h = importance_sample_ggx(xi, n, roughness);
        let l = normalize(2.0 * dot(v, h) * h - v);
        let ndotl = max(dot(n, l), 0.0);
        if (ndotl > 0.0) {
            prefiltered += textureSampleLevel(env_cube, lin_sampler, l, 0.0).rgb * ndotl;
            total_weight += ndotl;
        }
    }
    prefiltered = prefiltered / max(total_weight, 1e-4);
    textureStore(out_cube, vec2<i32>(gid.xy), i32(gid.z), vec4<f32>(prefiltered, 1.0));
}

fn geometry_schlick_ggx_ibl(ndotv: f32, roughness: f32) -> f32 {
    let k = (roughness * roughness) * 0.5;
    return ndotv / max(ndotv * (1.0 - k) + k, 1e-5);
}

fn geometry_smith_ibl(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, roughness: f32) -> f32 {
    let ndotv = max(dot(n, v), 0.0);
    let ndotl = max(dot(n, l), 0.0);
    return geometry_schlick_ggx_ibl(ndotv, roughness) * geometry_schlick_ggx_ibl(ndotl, roughness);
}

@compute @workgroup_size(8, 8, 1)
fn bake_brdf_lut(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = u32(params.extra.w);
    if (gid.x >= size || gid.y >= size) {
        return;
    }
    let ndotv = max((f32(gid.x) + 0.5) / f32(size), 0.001);
    let roughness = max((f32(gid.y) + 0.5) / f32(size), 0.001);
    let v = vec3<f32>(sqrt(max(1.0 - ndotv * ndotv, 0.0)), 0.0, ndotv);
    let n = vec3<f32>(0.0, 0.0, 1.0);

    var a = 0.0;
    var b = 0.0;
    let sample_count = 128u;
    for (var i = 0u; i < sample_count; i++) {
        let xi = hammersley(i, sample_count);
        let h = importance_sample_ggx(xi, n, roughness);
        let l = normalize(2.0 * dot(v, h) * h - v);
        let ndotl = max(l.z, 0.0);
        let ndoth = max(h.z, 0.0);
        let vdoth = max(dot(v, h), 0.0);
        if (ndotl > 0.0) {
            let g = geometry_smith_ibl(n, v, l, roughness);
            let g_vis = (g * vdoth) / max(ndoth * ndotv, 1e-5);
            let fc = pow(1.0 - vdoth, 5.0);
            a += (1.0 - fc) * g_vis;
            b += fc * g_vis;
        }
    }
    a /= f32(sample_count);
    b /= f32(sample_count);
    textureStore(out_lut, vec2<i32>(gid.xy), vec4<f32>(a, b, 0.0, 1.0));
}
