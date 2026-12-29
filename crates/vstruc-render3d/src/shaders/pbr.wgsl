// Cook-Torrance Metallic-Roughness PBR + Normal Mapping + Animated Rain Ripples + Split-Sum IBL
// + Poisson PCF Soft Shadows + Multi-Light + Exponential Height Fog + GPU Skinning + Morph Targets
// + MRT G-Buffer output (HDR color + World Normal/Roughness).

const PI: f32 = 3.14159265359;
const MAX_LIGHTS: u32 = 32u;

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,        // xyz = cam world pos, w = time_sec
    fog_color_density: vec4<f32>, // rgb = fog color, w = fog density
    fog_params: vec4<f32>,        // x = height falloff, y = ibl_intensity, z = light_count, w = has_dir_shadow
    dir_light_vp: mat4x4<f32>,
    spot_light_vp: mat4x4<f32>,
    shadow_params: vec4<f32>,     // x = dir_texel_size, y = spot_texel_size, z = has_spot_shadow, w = spot_light_idx
    extra_params: vec4<f32>,      // x = rain_ripples, y = starfield, z = aurora, w = lightning
    extra_params2: vec4<f32>,     // x = rain_intensity (dynamic wetness & streaks), y = screen_w, z = screen_h, w = micro_detail
}

struct LightGpu {
    pos_type: vec4<f32>,      // xyz = position (point/spot), w = kind (0=dir, 1=point, 2=spot)
    dir_range: vec4<f32>,     // xyz = normalized direction (ray travel dir), w = range
    color_int: vec4<f32>,     // rgb = linear color, w = intensity
    spot_params: vec4<f32>,   // x = cos_inner, y = cos_outer, z = shadow_slot (-1=none, 0=dir, 1=spot), w = unused
}

struct LightBuffer {
    lights: array<LightGpu, 32>,
}

struct ObjectUniform {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    flags: vec4<u32>, // x = skin_offset, y = use_skin, z = morph_count, w = vertex_count
}

struct MaterialUniform {
    base_color: vec4<f32>,
    emissive_uv: vec4<f32>,     // rgb = emissive linear, w = uv_scale
    pbr_params: vec4<f32>,      // x = roughness, y = metallic, z = alpha_cutoff, w = ior
    shading_params: vec4<f32>,  // x = shading_model (0=PBR, 1=Ocean, 2=Foliage, 3=Terrain, 7=ClearcoatGlass), y = clearcoat, z = clearcoat_roughness, w = transmission
}

struct MorphDelta {
    d_pos: vec4<f32>,
    d_norm: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var<uniform> light_buf: LightBuffer;
@group(0) @binding(2) var irradiance_cube: texture_cube<f32>;
@group(0) @binding(3) var prefilter_cube: texture_cube<f32>;
@group(0) @binding(4) var brdf_lut: texture_2d<f32>;
@group(0) @binding(5) var ibl_sampler: sampler;
@group(0) @binding(6) var dir_shadow_map: texture_depth_2d;
@group(0) @binding(7) var spot_shadow_map: texture_depth_2d;
@group(0) @binding(8) var shadow_sampler: sampler_comparison;

@group(1) @binding(0) var<uniform> obj: ObjectUniform;
@group(1) @binding(1) var<storage, read> joint_mats: array<mat4x4<f32>>;
@group(1) @binding(2) var<storage, read> morph_deltas: array<MorphDelta>;
@group(1) @binding(3) var<storage, read> morph_weights: array<f32>;

@group(2) @binding(0) var<uniform> mat: MaterialUniform;
@group(2) @binding(1) var albedo_tex: texture_2d<f32>;
@group(2) @binding(2) var normal_tex: texture_2d<f32>;
@group(2) @binding(3) var orm_tex: texture_2d<f32>;
@group(2) @binding(4) var emissive_tex: texture_2d<f32>;
@group(2) @binding(5) var mat_sampler: sampler;

struct VertexIn {
    @builtin(vertex_index) vertex_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) joints: vec4<u32>,
    @location(5) weights: vec4<f32>,
}

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
}

struct FsOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
    @location(2) albedo_aov: vec4<f32>,
}

@vertex
fn vs_main(in: VertexIn) -> VsOut {
    var pos = in.position;
    var nrm = in.normal;

    let m_count = obj.flags.z;
    let v_count = obj.flags.w;
    for (var m = 0u; m < m_count; m++) {
        let w = morph_weights[m];
        if (abs(w) > 0.0001) {
            let delta = morph_deltas[m * v_count + in.vertex_index];
            pos += delta.d_pos.xyz * w;
            nrm += delta.d_norm.xyz * w;
        }
    }

    var world_pos4: vec4<f32>;
    var world_nrm: vec3<f32>;
    var world_tan: vec3<f32>;

    if (obj.flags.y != 0u) {
        let base = obj.flags.x;
        let skin = joint_mats[base + in.joints.x] * in.weights.x
                 + joint_mats[base + in.joints.y] * in.weights.y
                 + joint_mats[base + in.joints.z] * in.weights.z
                 + joint_mats[base + in.joints.w] * in.weights.w;
        let model_skin = obj.model * skin;
        world_pos4 = model_skin * vec4<f32>(pos, 1.0);
        world_nrm = normalize((model_skin * vec4<f32>(nrm, 0.0)).xyz);
        world_tan = normalize((model_skin * vec4<f32>(in.tangent.xyz, 0.0)).xyz);
    } else {
        world_pos4 = obj.model * vec4<f32>(pos, 1.0);
        world_nrm = normalize((obj.normal_mat * vec4<f32>(nrm, 0.0)).xyz);
        world_tan = normalize((obj.model * vec4<f32>(in.tangent.xyz, 0.0)).xyz);
    }

    var out: VsOut;
    out.clip_pos = frame.view_proj * world_pos4;
    out.world_pos = world_pos4.xyz;
    out.world_normal = world_nrm;
    out.world_tangent = vec4<f32>(world_tan, in.tangent.w);
    out.uv = in.uv;
    return out;
}

fn distribution_ggx(ndoth: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let d = (ndoth * ndoth) * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, 1e-6);
}

fn geometry_schlick_ggx(ndotv: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    return ndotv / max(ndotv * (1.0 - k) + k, 1e-5);
}

fn geometry_smith(ndotv: f32, ndotl: f32, roughness: f32) -> f32 {
    return geometry_schlick_ggx(ndotv, roughness) * geometry_schlick_ggx(ndotl, roughness);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn fresnel_schlick_roughness(cos_theta: f32, f0: vec3<f32>, roughness: f32) -> vec3<f32> {
    return f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(q) * 43758.5453);
}

// Animated concentric raindrop ripple perturbation in XZ plane for wet puddles
fn eval_rain_ripple_layer(xz: vec2<f32>, t: f32, scale: f32) -> vec2<f32> {
    let p = xz * scale;
    let cell = floor(p);
    let f = fract(p);
    let rnd = hash22(cell);
    let phase = fract(t * 0.85 + rnd.x * 7.13 + rnd.y * 3.91);
    let center = vec2<f32>(0.25 + 0.5 * rnd.x, 0.25 + 0.5 * rnd.y);
    let dvec = f - center;
    let dist = length(dvec);
    let radius = phase * 0.48;
    let ring = dist - radius;
    let env = exp(-ring * ring * 95.0) * (1.0 - phase) * smoothstep(0.0, 0.08, phase);
    let wave = cos(ring * 42.0) * env;
    let dir = select(vec2<f32>(0.0), dvec / max(dist, 1e-4), dist > 1e-4);
    return dir * wave;
}

fn sample_shadow_pcf(
    smap: texture_depth_2d,
    light_vp: mat4x4<f32>,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    l_dir: vec3<f32>,
    texel_size: f32,
) -> f32 {
    let ndotl = max(dot(normal, l_dir), 0.0);
    let offset_pos = world_pos + normal * (0.022 * (1.0 - ndotl) + 0.007);
    let clip = light_vp * vec4<f32>(offset_pos, 1.0);
    let proj = clip.xyz / max(clip.w, 1e-5);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    let depth = proj.z - 0.0011;

    let in_bounds = uv.x >= 0.002 && uv.x <= 0.998 && uv.y >= 0.002 && uv.y <= 0.998 && depth >= 0.0 && depth <= 1.0;

    let poisson = array<vec2<f32>, 12>(
        vec2<f32>(-0.326, -0.406), vec2<f32>(-0.840, -0.074),
        vec2<f32>(-0.696,  0.457), vec2<f32>(-0.203,  0.621),
        vec2<f32>( 0.962, -0.195), vec2<f32>( 0.473, -0.480),
        vec2<f32>( 0.519,  0.767), vec2<f32>( 0.185, -0.893),
        vec2<f32>( 0.507,  0.064), vec2<f32>( 0.896,  0.412),
        vec2<f32>(-0.322, -0.933), vec2<f32>(-0.792, -0.598),
    );
    let radius = texel_size * 2.1;
    var vis = 0.0;
    for (var i = 0u; i < 12u; i++) {
        let su = clamp(uv + poisson[i] * radius, vec2<f32>(0.0), vec2<f32>(1.0));
        vis += textureSampleCompareLevel(smap, shadow_sampler, su, clamp(depth, 0.0, 1.0));
    }
    vis /= 12.0;
    return select(1.0, vis, in_bounds);
}

fn hash31(p: vec3<f32>) -> f32 {
    let q = fract(p * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(
            mix(hash31(i + vec3<f32>(0.0, 0.0, 0.0)), hash31(i + vec3<f32>(1.0, 0.0, 0.0)), u.x),
            mix(hash31(i + vec3<f32>(0.0, 1.0, 0.0)), hash31(i + vec3<f32>(1.0, 1.0, 0.0)), u.x),
            u.y,
        ),
        mix(
            mix(hash31(i + vec3<f32>(0.0, 0.0, 1.0)), hash31(i + vec3<f32>(1.0, 0.0, 1.0)), u.x),
            mix(hash31(i + vec3<f32>(0.0, 1.0, 1.0)), hash31(i + vec3<f32>(1.0, 1.0, 1.0)), u.x),
            u.y,
        ),
        u.z,
    );
}

fn fbm3_rock(p_in: vec3<f32>) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 4; i++) {
        sum += amp * noise3(p);
        p = p * 2.13 + vec3<f32>(7.1, 3.7, 5.3);
        amp *= 0.5;
    }
    return sum;
}

// Distance-filtered organic ocean wave heightfield (prevents distant high-freq pixel aliasing!)
fn ocean_wave_height(xz: vec2<f32>, t: f32, cam_dist: f32) -> f32 {
    let f_mid = exp(-cam_dist * 0.018);
    let f_hi  = exp(-cam_dist * 0.055);
    let f_cap = exp(-cam_dist * 0.14);

    let p1 = xz * 0.24 + vec2<f32>(t * 0.28, t * 0.18);
    let warp = vec2<f32>(
        noise3(vec3<f32>(p1.x, p1.y, t * 0.16)),
        noise3(vec3<f32>(p1.x + 5.2, p1.y + 1.3, t * 0.16)),
    ) * 1.25;
    let h1 = noise3(vec3<f32>(p1 + warp * 0.50, t * 0.22)) * 0.56;
    let h2 = noise3(vec3<f32>(xz * 0.68 + vec2<f32>(-t * 0.46, t * 0.38) + warp * 0.30, t * 0.40)) * (0.26 * f_mid);
    let h3 = noise3(vec3<f32>(xz * 1.75 + vec2<f32>(t * 0.85, -t * 0.65), t * 0.78)) * (0.12 * f_hi);
    let h4 = noise3(vec3<f32>(xz * 4.20 + vec2<f32>(-t * 1.25, t * 1.05), t * 1.15)) * (0.06 * f_cap);
    return h1 + h2 + h3 + h4;
}

fn eval_ocean_normal(xz: vec2<f32>, t: f32, cam_dist: f32) -> vec3<f32> {
    let e = max(0.16, cam_dist * 0.0045);
    let hc = ocean_wave_height(xz, t, cam_dist);
    let hx = ocean_wave_height(xz + vec2<f32>(e, 0.0), t, cam_dist);
    let hz = ocean_wave_height(xz + vec2<f32>(0.0, e), t, cam_dist);
    let strength = 0.24 * clamp(exp(-cam_dist * 0.0045), 0.18, 1.0);
    return normalize(vec3<f32>((hc - hx) / e * strength, 1.0, (hc - hz) / e * strength));
}

@fragment
fn fs_main(in: VsOut) -> FsOut {
    let uv = in.uv * mat.emissive_uv.w;
    let shading_model = u32(mat.shading_params.x + 0.5);

    let albedo_s = textureSample(albedo_tex, mat_sampler, uv);
    let alpha = albedo_s.a * mat.base_color.a;
    if (mat.pbr_params.z > 0.001 && alpha < mat.pbr_params.z) {
        discard;
    }
    var albedo = albedo_s.rgb * mat.base_color.rgb;

    let orm = textureSample(orm_tex, mat_sampler, uv);
    var ao = orm.r;
    var roughness = clamp(orm.g * mat.pbr_params.x, 0.03, 1.0);
    var metallic = clamp(orm.b * mat.pbr_params.y, 0.0, 1.0);

    let ng = normalize(in.world_normal);
    let t_raw = in.world_tangent.xyz;
    let t = normalize(t_raw - ng * dot(ng, t_raw));
    let b = cross(ng, t) * in.world_tangent.w;
    let n_map = textureSample(normal_tex, mat_sampler, uv).xyz * 2.0 - vec3<f32>(1.0);
    var n = normalize(t * n_map.x + b * n_map.y + ng * max(n_map.z, 0.001));

    var foam_factor = 0.0;
    let cam_dist = length(frame.camera_pos.xyz - in.world_pos);
    if (shading_model == 1u) {
        // Physically-based animated coastal ocean water with distance anti-aliasing
        let t_sec = frame.camera_pos.w;
        n = eval_ocean_normal(in.world_pos.xz, t_sec, cam_dist);
        let shallow = clamp(albedo_s.r, 0.0, 1.0);
        let foam_mask = clamp(albedo_s.g, 0.0, 1.0);
        let deep_col = vec3<f32>(0.005, 0.028, 0.062);
        let shallow_col = vec3<f32>(0.018, 0.150, 0.172);
        let surf_n = noise3(vec3<f32>(in.world_pos.xz * 0.65, t_sec * 0.55));
        let surf_wave = 0.5 + 0.5 * sin(foam_mask * 14.0 - t_sec * 2.2 + surf_n * 3.6);
        foam_factor = clamp(foam_mask * (0.35 + 0.65 * surf_wave) * smoothstep(0.18, 0.85, surf_n + foam_mask), 0.0, 0.90);
        albedo = mix(mix(deep_col, shallow_col, shallow), vec3<f32>(0.84, 0.88, 0.92), foam_factor);
        // Slightly increase effective far-water micro-roughness to prevent distant sparkle aliasing
        let dist_rough = clamp(cam_dist * 0.0012, 0.0, 0.14);
        roughness = mix(0.055 + dist_rough, 0.65, foam_factor);
        metallic = 0.0;
        ao = 1.0;
    } else if (shading_model == 3u) {
        // Distance-filtered world-space 3D coastal cliff/rock/grass detail (zero UV stretching, zero sub-pixel grain!)
        let wp = in.world_pos;
        let slope = 1.0 - clamp(ng.y, 0.0, 1.0);
        let fine_fade = exp(-cam_dist * 0.045);
        let strata_p = vec3<f32>(wp.x * 0.34, wp.y * 1.15, wp.z * 0.34);
        let rock_macro = fbm3_rock(strata_p);
        let rock_crack = 1.0 - abs(noise3(wp * 1.35 + vec3<f32>(0.0, rock_macro * 1.1, 0.0)) * 2.0 - 1.0);
        let rock_fine = mix(0.5, noise3(wp * 3.4), fine_fade);

        let eps = max(0.14, cam_dist * 0.004);
        let h0 = rock_macro * 0.68 + rock_crack * 0.22 * fine_fade + rock_fine * 0.10;
        let hx = fbm3_rock(strata_p + vec3<f32>(eps * 0.34, 0.0, 0.0)) * 0.68 + rock_fine * 0.10;
        let hy = fbm3_rock(strata_p + vec3<f32>(0.0, eps * 1.15, 0.0)) * 0.68 + rock_fine * 0.10;
        let hz = fbm3_rock(strata_p + vec3<f32>(0.0, 0.0, eps * 0.34)) * 0.68 + rock_fine * 0.10;
        let grad = vec3<f32>(hx - h0, hy - h0, hz - h0) / eps;
        let bump_str = mix(0.14, 0.44, smoothstep(0.14, 0.38, slope)) * clamp(exp(-cam_dist * 0.01), 0.35, 1.0);
        n = normalize(ng - (grad - ng * dot(ng, grad)) * bump_str);

        let cliff_w = smoothstep(0.15, 0.36, slope);
        let wet_w = 1.0 - smoothstep(0.1, 1.35, wp.y);
        let strata_band = 0.70 + 0.30 * sin(wp.y * 2.4 + rock_macro * 4.2);
        let rock_col = mix(vec3<f32>(0.11, 0.105, 0.098), vec3<f32>(0.26, 0.22, 0.18), rock_macro * strata_band)
                     * (0.80 + 0.24 * rock_crack);
        let grass_detail = albedo * (0.86 + 0.26 * rock_fine);
        albedo = mix(grass_detail, rock_col, cliff_w);
        albedo = mix(albedo, vec3<f32>(0.036, 0.040, 0.046) * (0.75 + 0.4 * rock_macro), wet_w);
        roughness = mix(mix(0.88, 0.78 + 0.14 * (1.0 - rock_crack), cliff_w), 0.18, wet_w);
        ao = clamp(ao * (0.70 + 0.30 * rock_crack), 0.35, 1.0);
    } else {
        // Milestone 7: World-Space Micro-Surface Imperfection & Dynamic Rain Wetness Engine!
        // Eliminates flat CG "plastic" uniformity on ALL materials (painted iron, concrete, wood, metal, plaster).
        let wp = in.world_pos;
        let micro_str = clamp(frame.extra_params2.w, 0.0, 1.5);
        if (micro_str > 0.01) {
            let fine_fade = exp(-cam_dist * 0.055);
            let macro_var = noise3(wp * 0.42 + vec3<f32>(1.7, 0.3, 2.9));
            let mid_var = noise3(wp * 2.15 + vec3<f32>(4.1, 7.3, 1.9));
            let fine_grain = noise3(wp * 11.5);

            // Organic roughness breakup & subtle albedo weathering variation
            let r_delta = ((macro_var - 0.5) * 0.14 + (mid_var - 0.5) * 0.08) * micro_str;
            roughness = clamp(roughness + r_delta * smoothstep(0.04, 0.16, roughness), 0.025, 0.98);
            albedo *= 1.0 + (macro_var - 0.5) * 0.10 * micro_str + (mid_var - 0.5) * 0.05 * micro_str * fine_fade;

            // Micro-normal surface grain (orange-peel cast metal / masonry micro-relief)
            if (fine_fade > 0.05 && roughness > 0.06) {
                let eps_m = 0.04;
                let gx = noise3(wp * 11.5 + vec3<f32>(eps_m, 0.0, 0.0)) - fine_grain;
                let gy = noise3(wp * 11.5 + vec3<f32>(0.0, eps_m, 0.0)) - fine_grain;
                let gz = noise3(wp * 11.5 + vec3<f32>(0.0, 0.0, eps_m)) - fine_grain;
                let mgrad = vec3<f32>(gx, gy, gz) * (0.042 * fine_fade * micro_str);
                n = normalize(n - (mgrad - n * dot(n, mgrad)));
            }
        }

        // Dynamic Physical Rain Wetness (Porous Darkening + Splash Zone + Vertical Rainwater Drip Streaks!)
        let rain_wet = clamp(frame.extra_params2.x, 0.0, 1.0);
        if (rain_wet > 0.02) {
            let t_sec = frame.camera_pos.w;
            let up_w = smoothstep(0.45, 0.88, ng.y);
            // Ground rain-splash dark band on lower 1.65m of vertical facades/columns/booths
            let splash_w = (1.0 - smoothstep(0.05, 1.65, wp.y)) * (1.0 - up_w) * 0.68;
            // Animated downward vertical rainwater streaks on walls & facades
            let streak_p = vec3<f32>(wp.x * 2.6 + wp.z * 2.6, wp.y * 0.42 + t_sec * 0.48, (wp.x - wp.z) * 2.6);
            let streak_n = noise3(streak_p);
            let streak_w = smoothstep(0.56, 0.86, streak_n) * (1.0 - up_w) * 0.55;
            // Macro puddle-sheet variation on upward horizontal surfaces
            let sheet_n = noise3(vec3<f32>(wp.x * 0.38, 0.5, wp.z * 0.38));
            let top_wet = up_w * mix(0.45, 1.0, smoothstep(0.32, 0.68, sheet_n));

            let eff_wet = clamp((top_wet + splash_w + streak_w) * rain_wet, 0.0, 1.0);
            if (eff_wet > 0.01) {
                // Physical porous darkening: water fills air pockets, increasing internal light absorption
                let porous = (1.0 - metallic) * (1.0 - smoothstep(0.02, 0.14, roughness) * 0.5);
                let darkened = pow(max(albedo, vec3<f32>(0.002)), vec3<f32>(1.32)) * 0.78;
                albedo = mix(albedo, darkened, eff_wet * porous * 0.72);
                // Thin water film drops surface roughness dramatically for rich grazing neon reflections!
                let wet_rough = mix(0.055, 0.22, clamp(1.0 - top_wet * 0.75, 0.0, 1.0));
                roughness = mix(roughness, min(roughness, wet_rough), eff_wet * 0.78);
                // Vertical streak micro-normal glint
                if (streak_w > 0.05 && cam_dist < 28.0) {
                    let s_grad = (noise3(streak_p + vec3<f32>(0.08, 0.0, 0.08)) - streak_n) * 0.26 * rain_wet;
                    let side_t = normalize(vec3<f32>(ng.z, 0.0, -ng.x) + vec3<f32>(1e-4, 0.0, 0.0));
                    n = normalize(n + side_t * s_grad);
                }
            }
        }

        // Animated concentric raindrop ripples on upward-facing smooth wet puddles
        let ripple_amp = frame.extra_params.x;
        if (ripple_amp > 0.001 && ng.y > 0.85 && roughness < 0.24) {
            let puddle_w = (1.0 - smoothstep(0.05, 0.24, roughness)) * ripple_amp;
            let t_sec = frame.camera_pos.w;
            let r1 = eval_rain_ripple_layer(in.world_pos.xz, t_sec, 1.45);
            let r2 = eval_rain_ripple_layer(in.world_pos.xz + vec2<f32>(3.7, 1.9), t_sec + 0.47, 2.35);
            let rip = (r1 + r2 * 0.7) * (0.14 * puddle_w);
            n = normalize(n + vec3<f32>(rip.x, 0.0, rip.y));
        }
    }

    let v = normalize(frame.camera_pos.xyz - in.world_pos);
    let ndotv = max(dot(n, v), 0.001);

    let ior_r = (mat.pbr_params.w - 1.0) / (mat.pbr_params.w + 1.0);
    let f0 = select(
        mix(vec3<f32>(ior_r * ior_r), albedo, metallic),
        mix(vec3<f32>(0.022), vec3<f32>(0.04), foam_factor),
        shading_model == 1u,
    );

    // Pre-sample split-sum BRDF LUT once so both direct lighting & IBL get Multi-Scattering GGX energy compensation!
    let brdf = textureSampleLevel(brdf_lut, ibl_sampler, vec2<f32>(ndotv, roughness), 0.0).rg;
    let ess = clamp(brdf.x + brdf.y, 0.18, 1.0);
    let multi_scatter_comp = vec3<f32>(1.0) + f0 * (1.0 / ess - 1.0);

    var lo = vec3<f32>(0.0);
    let count = min(u32(frame.fog_params.z + 0.5), MAX_LIGHTS);
    for (var i = 0u; i < count; i++) {
        let light = light_buf.lights[i];
        let kind = u32(light.pos_type.w + 0.5);
        var l: vec3<f32>;
        var atten = 1.0;
        var spec_rough = roughness;
        var spec_norm = 1.0;

        if (kind == 0u) {
            l = normalize(-light.dir_range.xyz);
        } else {
            let to_light = light.pos_type.xyz - in.world_pos;
            let dist = max(length(to_light), 0.05);
            l = to_light / dist;
            let range = max(light.dir_range.w, 1.0);
            let smooth_falloff = pow(clamp(1.0 - pow(dist / range, 4.0), 0.0, 1.0), 2.0);
            atten = smooth_falloff / (dist * dist + 0.35);

            // Milestone 7: Physical Sphere-Radius Area Light Specular (Karis/UE4 Representative Point)
            // Replaces tiny needle-point CG specular pinpricks with lush, rounded physical bulb reflections!
            let light_radius = clamp(0.16 + sqrt(max(light.color_int.w, 0.0)) * 0.035, 0.16, 0.42);
            let a_orig = max(roughness * roughness, 0.0016);
            let a_prime = clamp(a_orig + light_radius / (2.0 * dist), 0.0016, 1.0);
            spec_rough = sqrt(a_prime);
            spec_norm = clamp((a_orig / a_prime) * (a_orig / a_prime), 0.15, 1.0);

            if (kind == 2u) {
                let spot_dir = normalize(light.dir_range.xyz);
                let theta = dot(-l, spot_dir);
                let eps = max(light.spot_params.x - light.spot_params.y, 0.001);
                let cone = clamp((theta - light.spot_params.y) / eps, 0.0, 1.0);
                atten *= cone * cone;
            }
        }

        let ndotl = max(dot(n, l), 0.0);
        if (ndotl <= 0.0 || atten <= 0.00001) {
            continue;
        }

        var shadow = 1.0;
        let slot = i32(round(light.spot_params.z));
        if (slot == 0 && frame.fog_params.w > 0.5) {
            shadow = sample_shadow_pcf(
                dir_shadow_map,
                frame.dir_light_vp,
                in.world_pos,
                ng,
                l,
                frame.shadow_params.x,
            );
        } else if (slot == 1 && frame.shadow_params.z > 0.5) {
            shadow = sample_shadow_pcf(
                spot_shadow_map,
                frame.spot_light_vp,
                in.world_pos,
                ng,
                l,
                frame.shadow_params.y,
            );
        }

        let h = normalize(v + l);
        let ndoth = max(dot(n, h), 0.0);
        let vdoth = max(dot(v, h), 0.0);

        let d = distribution_ggx(ndoth, spec_rough);
        let g = geometry_smith(ndotv, ndotl, spec_rough);
        let f = fresnel_schlick(vdoth, f0);

        let spec = (d * g * f) / max(4.0 * ndotv * ndotl, 0.001) * spec_norm * multi_scatter_comp;
        let ks = f;
        let kd = (vec3<f32>(1.0) - ks) * (1.0 - metallic);
        let radiance = light.color_int.rgb * light.color_int.w * atten * shadow;
        lo += (kd * albedo / PI + spec) * radiance * ndotl;

        // M4/M7 Clearcoat glossy top-coat specular lobe (also activated dynamically by wet rain film!)
        let wet_cc = clamp(frame.extra_params2.x * smoothstep(0.5, 0.9, ng.y) * 0.55, 0.0, 0.55);
        let cc = max(mat.shading_params.y, wet_cc);
        if (cc > 0.001) {
            let cc_r = clamp(min(mat.shading_params.z, mix(0.24, 0.055, wet_cc)), 0.02, 0.6);
            let d_cc = distribution_ggx(ndoth, cc_r);
            let g_cc = geometry_smith(ndotv, ndotl, cc_r);
            let f_cc = fresnel_schlick(vdoth, vec3<f32>(0.04));
            let spec_cc = (d_cc * g_cc * f_cc) / max(4.0 * ndotv * ndotl, 0.001);
            lo += spec_cc * cc * radiance * ndotl;
        }

        // Foliage backlit subsurface translucency (warm sunlit leaves & coastal pines)
        if (shading_model == 2u) {
            let back_scatter = pow(clamp(dot(v, -l), 0.0, 1.0), 3.0) * 0.45 + 0.14;
            lo += albedo * vec3<f32>(1.15, 1.05, 0.65) * radiance * back_scatter;
        }
    }

    let f_ibl = fresnel_schlick_roughness(ndotv, f0, roughness);
    let kd_ibl = (vec3<f32>(1.0) - f_ibl) * (1.0 - metallic);
    let irradiance = textureSampleLevel(irradiance_cube, ibl_sampler, n, 0.0).rgb;
    let diffuse_ibl = irradiance * albedo;

    let r = reflect(-v, n);
    let max_mip = f32(max(textureNumLevels(prefilter_cube), 1u) - 1u);
    let prefiltered = textureSampleLevel(prefilter_cube, ibl_sampler, r, roughness * max_mip).rgb;
    let spec_ibl = prefiltered * (f0 * brdf.x + brdf.y) * multi_scatter_comp;

    var ambient = (kd_ibl * diffuse_ibl + spec_ibl) * ao * frame.fog_params.y;
    if (shading_model == 1u) {
        // Deep sapphire/emerald ocean body + physically accurate Fresnel sky reflection (zero washed-out lift)
        let fresnel_w = 0.02 + 0.98 * pow(1.0 - ndotv, 5.0);
        let water_body = albedo * (irradiance * 0.95 + vec3<f32>(0.03, 0.09, 0.13));
        ambient = mix(water_body, prefiltered * frame.fog_params.y * 0.82, clamp(fresnel_w, 0.02, 0.88));
    } else if (shading_model == 7u) {
        // Fallback if glass ever rendered in opaque pass (normally routed to M7 Forward Refractive Glass Pass!)
        let f_glass = fresnel_schlick(ndotv, f0);
        let refr_dir = refract(-v, n, 1.0 / max(mat.pbr_params.w, 1.02));
        let refr_env = textureSampleLevel(prefilter_cube, ibl_sampler, refr_dir, roughness * 2.0).rgb * albedo;
        ambient = mix(refr_env, prefiltered, clamp(f_glass.r * 1.4, 0.08, 0.96)) * frame.fog_params.y;
    } else {
        let wet_cc_ibl = clamp(frame.extra_params2.x * smoothstep(0.5, 0.9, ng.y) * 0.45, 0.0, 0.45);
        let cc_ibl = max(mat.shading_params.y, wet_cc_ibl);
        if (cc_ibl > 0.001) {
            let cc_r = clamp(min(mat.shading_params.z, mix(0.24, 0.06, wet_cc_ibl)), 0.02, 0.6);
            let cc_env = textureSampleLevel(prefilter_cube, ibl_sampler, r, cc_r * max_mip).rgb;
            let f_cc = fresnel_schlick(ndotv, vec3<f32>(0.04));
            ambient += cc_env * f_cc * cc_ibl * frame.fog_params.y;
        }
    }
    let em_s = textureSample(emissive_tex, mat_sampler, uv).rgb;
    let emissive = em_s * mat.emissive_uv.rgb;

    var color = ambient + lo + emissive;

    // Exponential atmospheric height fog
    let fog_d = frame.fog_color_density.w;
    if (fog_d > 0.0001) {
        let dist = length(frame.camera_pos.xyz - in.world_pos);
        let height_factor = exp(-max(in.world_pos.y, 0.0) * frame.fog_params.x);
        let fog_amount = 1.0 - exp(-dist * fog_d * (0.45 + 0.55 * height_factor));
        color = mix(color, frame.fog_color_density.rgb, clamp(fog_amount, 0.0, 0.94));
    }

    var out: FsOut;
    out.hdr_color = vec4<f32>(color, alpha);
    out.normal_rough = vec4<f32>(n, roughness);
    out.albedo_aov = vec4<f32>(clamp(albedo, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    return out;
}
