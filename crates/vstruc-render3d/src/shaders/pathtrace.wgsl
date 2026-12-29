// Milestone 4: WGSL GPU Compute Monte Carlo BVH Path Tracer
// Features:
// - Physical Thin-Lens Camera (true ray-traced Bokeh Depth of Field)
// - Stack-based SAH BVH traversal + watertight Möller-Trumbore triangle intersection
// - Packed 2D PBR Texture Atlas sampling (Albedo, Tangent Normal, ORM, Emissive)
// - VNDF GGX Importance Sampling (Heitz 2018) + Clearcoat top-coat + Lambertian diffuse
// - True Dielectric Glass Refraction (`ClearcoatGlass`: Snell's law, Schlick Fresnel, TIR, Beer-Lambert absorption)
// - Next Event Estimation (NEE) toward Directional, Point, Spot & physical AreaRect softbox lights
// - Chunked progressive accumulation + primary-hit Albedo & Normal/Depth AOVs for À-Trous denoising

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;
const MAX_LIGHTS: u32 = 32u;
const EPS_RAY: f32 = 0.00045;

struct PtUniforms {
    cam_pos_focal: vec4<f32>,      // xyz = pos, w = focal_mm
    cam_right_aperture: vec4<f32>, // xyz = right, w = aperture_radius_m
    cam_up_focus: vec4<f32>,       // xyz = up, w = focus_distance
    cam_fwd_fov: vec4<f32>,        // xyz = forward, w = tan_half_fov_y
    res_spp: vec4<u32>,            // x = w, y = h, z = sample_offset, w = spp_chunk
    trace_cfg: vec4<u32>,          // x = max_bounces, y = light_count, z = frame_seed, w = total_spp
    env_params: vec4<f32>,         // x = ibl_intensity, y = firefly_clamp, z = fog_density, w = fog_height_falloff
    fog_color_time: vec4<f32>,     // rgb = fog_color, w = time_sec
    sky_fx_params: vec4<f32>,      // x = starfield_intensity, y = aurora_intensity, z = lightning_flash, w = 0
    weather_params: vec4<f32>,     // x = rain_intensity, y = rain_ripples, z = micro_detail_strength, w = 0
    prev_view_proj: mat4x4<f32>,   // M13: previous frame camera view_proj for temporal reprojection
    m13_cfg: vec4<f32>,            // x = dyn_tri_count, y = adaptive_noise_thresh, z = min_adaptive_spp, w = has_prev_frame
    m13_flags: vec4<u32>,          // x = enable_adaptive, y = enable_env_mis, z = dyn_reproj_mat_count, w = frame_index
}

struct GpuBvhNode {
    aabb_min: vec3<f32>,
    left_or_first: u32,
    aabb_max: vec3<f32>,
    tri_count: u32,
}

struct GpuPtTri {
    v0_u0: vec4<f32>,
    e1_v0: vec4<f32>,
    e2_u1: vec4<f32>,
    n0_v1: vec4<f32>,
    n1_u2: vec4<f32>,
    n2_v2: vec4<f32>,
    t0_hand: vec4<f32>,
    tri_meta: vec4<u32>,
}

struct GpuPtMaterial {
    base_color: vec4<f32>,
    emissive_uv: vec4<f32>,
    pbr_params: vec4<f32>,    // x=roughness, y=metallic, z=ior, w=transmission
    coat_params: vec4<f32>,   // x=clearcoat, y=clearcoat_roughness, z=absorption_dist, w=shading_model
    albedo_rect: vec4<f32>,
    normal_rect: vec4<f32>,
    orm_rect: vec4<f32>,
    emissive_rect: vec4<f32>,
    page_ids: vec4<u32>,      // x=albedo_page, y=normal_page, z=orm_page, w=emissive_page
    layer_macro: vec4<f32>,
    layer_micro: vec4<f32>,
    layer_wear: vec4<f32>,
    layer_wear_col: vec4<f32>,
    layer_dirt: vec4<f32>,
    layer_dirt_col: vec4<f32>,
    layer_wet: vec4<f32>,
    layer_wet_extra: vec4<f32>,
}

struct GpuPtLight {
    pos_type: vec4<f32>,    // xyz = pos, w = kind (0=dir, 1=point, 2=spot, 3=area_rect)
    dir_range: vec4<f32>,   // xyz = ray dir, w = range
    color_int: vec4<f32>,   // rgb = linear color, w = scene_intensity
    u_vec_p0: vec4<f32>,    // AreaRect: xyz=u_half, w=width | Spot: x=cos_in, y=cos_out
    v_vec_p1: vec4<f32>,    // AreaRect: xyz=v_half, w=height
    phys_params: vec4<f32>, // x = radius_m (or dir angular_rad), y = use_phys_falloff, z = ies_slot, w = 0
}

struct PtLightBuffer {
    lights: array<GpuPtLight, 32>,
}

struct IesLutBuffer {
    profiles: array<array<vec4<f32>, 16>, 8>,
}

struct EnvCdf {
    marginal_cdf: array<f32, 32>,
    cond_cdf: array<f32, 2048>,
    cell_pdf_uv: array<f32, 2048>,
}

@group(0) @binding(0) var<uniform> u: PtUniforms;
@group(0) @binding(1) var<uniform> light_buf: PtLightBuffer;
@group(0) @binding(2) var<storage, read> bvh_nodes: array<GpuBvhNode>;
@group(0) @binding(3) var<storage, read> tris: array<GpuPtTri>;
@group(0) @binding(4) var<storage, read> materials: array<GpuPtMaterial>;
@group(0) @binding(5) var env_cube: texture_cube<f32>;
@group(0) @binding(6) var env_sampler: sampler;
@group(0) @binding(7) var albedo_atlas: texture_2d_array<f32>;
@group(0) @binding(8) var normal_atlas: texture_2d_array<f32>;
@group(0) @binding(9) var orm_atlas: texture_2d_array<f32>;
@group(0) @binding(10) var atlas_sampler: sampler;
@group(0) @binding(11) var<storage, read_write> accum_buf: array<vec4<f32>>;
@group(0) @binding(12) var<storage, read_write> albedo_aov: array<vec4<f32>>;
@group(0) @binding(13) var<storage, read_write> nrm_depth_aov: array<vec4<f32>>;
@group(0) @binding(14) var<uniform> ies_luts: IesLutBuffer;
@group(0) @binding(15) var<storage, read> dyn_bvh_nodes: array<GpuBvhNode>;
@group(0) @binding(16) var<storage, read> dyn_tris: array<GpuPtTri>;
@group(0) @binding(17) var<storage, read> env_cdf: EnvCdf;
@group(0) @binding(18) var<storage, read> dyn_reproj_mats: array<mat4x4<f32>>;
@group(0) @binding(19) var<storage, read_write> motion_obj_aov: array<vec4<f32>>;
@group(0) @binding(20) var<storage, read_write> moments_buf: array<vec4<f32>>;

fn sample_ies_pt(ies_slot: i32, cos_theta: f32) -> f32 {
    if (ies_slot < 0 || ies_slot >= 8) {
        return 1.0;
    }
    let theta = acos(clamp(cos_theta, -1.0, 1.0));
    let fidx = clamp(theta / PI, 0.0, 1.0) * 63.0;
    let i0 = u32(floor(fidx));
    let i1 = min(i0 + 1u, 63u);
    let frac = fidx - f32(i0);
    let p = u32(ies_slot);
    let v0 = ies_luts.profiles[p][i0 >> 2u][i0 & 3u];
    let v1 = ies_luts.profiles[p][i1 >> 2u][i1 & 3u];
    return mix(v0, v1, frac);
}

// Fast high-quality PCG32 PRNG
fn pcg_next(state: ptr<function, u32>) -> f32 {
    let old = *state;
    *state = old * 747796405u + 2891336453u;
    let word = ((old >> ((old >> 28u) + 4u)) ^ old) * 277803737u;
    let res = (word >> 22u) ^ word;
    return f32(res) * (1.0 / 4294967296.0);
}

fn rand2(state: ptr<function, u32>) -> vec2<f32> {
    return vec2<f32>(pcg_next(state), pcg_next(state));
}

fn pt_hash31(p: vec3<f32>) -> f32 {
    let q = fract(p * 0.1031);
    let r = q + dot(q, q.yzx + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn pt_noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(
            mix(pt_hash31(i + vec3<f32>(0.0, 0.0, 0.0)), pt_hash31(i + vec3<f32>(1.0, 0.0, 0.0)), w.x),
            mix(pt_hash31(i + vec3<f32>(0.0, 1.0, 0.0)), pt_hash31(i + vec3<f32>(1.0, 1.0, 0.0)), w.x),
            w.y,
        ),
        mix(
            mix(pt_hash31(i + vec3<f32>(0.0, 0.0, 1.0)), pt_hash31(i + vec3<f32>(1.0, 0.0, 1.0)), w.x),
            mix(pt_hash31(i + vec3<f32>(0.0, 1.0, 1.0)), pt_hash31(i + vec3<f32>(1.0, 1.0, 1.0)), w.x),
            w.y,
        ),
        w.z,
    );
}

fn pt_hash22(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(q) * 43758.5453);
}

fn eval_pt_rain_ripple_layer(xz: vec2<f32>, t: f32, scale: f32) -> vec2<f32> {
    let p = xz * scale;
    let cell = floor(p);
    let f = fract(p);
    let rnd = pt_hash22(cell);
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

fn unpack_unorm4x8(v: u32) -> vec4<f32> {
    return vec4<f32>(
        f32(v & 0xffu) * (1.0 / 255.0),
        f32((v >> 8u) & 0xffu) * (1.0 / 255.0),
        f32((v >> 16u) & 0xffu) * (1.0 / 255.0),
        f32((v >> 24u) & 0xffu) * (1.0 / 255.0),
    );
}

struct PtLayeredSurfaceOut {
    albedo: vec3<f32>,
    roughness: f32,
    metallic: f32,
    normal: vec3<f32>,
    wet_clearcoat: f32,
}

// M11: Identical 7-layer surface evaluation matching `eval_surface_layers` in `pbr.wgsl`.
fn eval_pt_surface_layers(
    mat: GpuPtMaterial,
    wp: vec3<f32>,
    ng: vec3<f32>,
    n_in: vec3<f32>,
    v_color: vec4<f32>,
    cam_dist: f32,
    time_sec: f32,
    scene_rain: f32,
    scene_ripples: f32,
    micro_global_str: f32,
    albedo_in: vec3<f32>,
    roughness_in: f32,
    metallic_in: f32,
) -> PtLayeredSurfaceOut {
    var albedo = albedo_in;
    var roughness = roughness_in;
    var metallic = metallic_in;
    var n = n_in;
    var wet_cc = 0.0;

    // 1. Macro Layer: world-space low-frequency anti-tiling variation
    if (micro_global_str > 0.01) {
        let macro_s = max(mat.layer_macro.x, 0.02);
        let n_mac1 = pt_noise3(wp * macro_s + vec3<f32>(1.7, 0.3, 2.9));
        let n_mac2 = pt_noise3(wp * (macro_s * 2.35) + vec3<f32>(5.3, 2.1, 8.7));
        let macro_f = n_mac1 * 0.65 + n_mac2 * 0.35;
        let alb_var = (macro_f - 0.5) * 2.0 * mat.layer_macro.y * micro_global_str;
        let temp_tint = mix(vec3<f32>(0.985, 0.995, 1.015), vec3<f32>(1.015, 0.995, 0.985), n_mac2);
        albedo = clamp(albedo * (1.0 + alb_var) * temp_tint, vec3<f32>(0.002), vec3<f32>(1.0));
        let r_mac = (macro_f - 0.5) * 2.0 * mat.layer_macro.z * micro_global_str;
        roughness = clamp(roughness + r_mac * smoothstep(0.03, 0.16, roughness), 0.025, 0.98);

        // 2. Micro Layer: distance-filtered micro-relief (zero far-distance shimmer)
        let fade_dist = max(mat.layer_macro.w, 1.0);
        let micro_fade = exp(-cam_dist / fade_dist);
        let micro_s = max(mat.layer_micro.x, 0.5);
        let mid_n = pt_noise3(wp * (micro_s * 0.22) + vec3<f32>(4.1, 7.3, 1.9));
        let fine_n = pt_noise3(wp * micro_s);
        roughness = clamp(
            roughness + (fine_n - 0.5) * 2.0 * mat.layer_micro.z * micro_fade * micro_global_str * smoothstep(0.03, 0.14, roughness),
            0.025,
            0.98,
        );
        albedo *= 1.0 + (mid_n - 0.5) * 0.06 * micro_fade * micro_global_str;
        if (micro_fade > 0.04 && mat.layer_micro.y > 0.001 && roughness > 0.05) {
            let eps_m = 0.035;
            let gx = pt_noise3(wp * micro_s + vec3<f32>(eps_m, 0.0, 0.0)) - fine_n;
            let gy = pt_noise3(wp * micro_s + vec3<f32>(0.0, eps_m, 0.0)) - fine_n;
            let gz = pt_noise3(wp * micro_s + vec3<f32>(0.0, 0.0, eps_m)) - fine_n;
            let mgrad = vec3<f32>(gx, gy, gz) * (mat.layer_micro.y * micro_fade * micro_global_str);
            let n_cand = normalize(n - (mgrad - n * dot(n, mgrad)));
            if (dot(n_cand, ng) > 0.05) {
                n = n_cand;
            }
        }
    }

    // 3. Wear Layer: convex curvature edge chipping / bare substrate
    let wear_str = mat.layer_wear.x;
    if (wear_str > 0.001) {
        let chip_n = pt_noise3(wp * 4.8 + vec3<f32>(2.3, 9.1, 3.7)) * 0.65 + pt_noise3(wp * 13.5) * 0.35;
        let edge_curv = clamp(v_color.r, 0.0, 1.0);
        let edge_drive = mix(chip_n * 0.55, edge_curv * (0.55 + 0.90 * chip_n), mat.layer_wear.y);
        let wear_mask = clamp(smoothstep(0.14, 0.62, edge_drive) * wear_str * v_color.a, 0.0, 1.0);
        albedo = mix(albedo, mat.layer_wear_col.rgb * (0.88 + 0.24 * chip_n), wear_mask);
        roughness = mix(roughness, mat.layer_wear.z, wear_mask);
        metallic = mix(metallic, mat.layer_wear.w, wear_mask);
    }

    // 4. Dirt Layer: upward dust + wall-foot damp band + concave cavity grime/rust
    let dirt_str = mat.layer_dirt.x;
    if (dirt_str > 0.001) {
        let dirt_n = pt_noise3(wp * 1.45 + vec3<f32>(8.2, 1.1, 4.6)) * 0.60 + pt_noise3(wp * 5.2) * 0.40;
        let up_dust = smoothstep(0.55, 0.92, ng.y) * mat.layer_dirt.y * (0.55 + 0.70 * dirt_n);
        let foot_h = max(mat.layer_dirt.z, 0.01);
        let foot_band = select(
            0.0,
            (1.0 - smoothstep(0.0, foot_h, max(wp.y, 0.0))) * (1.0 - smoothstep(0.55, 0.88, ng.y)),
            mat.layer_dirt.z > 0.01,
        );
        let wall_foot = foot_band * mat.layer_dirt.w * (0.50 + 0.75 * dirt_n);
        let cavity_grime = clamp(v_color.g, 0.0, 1.0) * mat.layer_wear_col.w * (0.55 + 0.75 * dirt_n);
        let dirt_mask = clamp((up_dust + wall_foot + cavity_grime) * dirt_str * v_color.a, 0.0, 0.92);
        albedo = mix(albedo, mat.layer_dirt_col.rgb * (0.82 + 0.36 * dirt_n), dirt_mask);
        roughness = mix(roughness, max(roughness, mat.layer_dirt_col.w), dirt_mask);
        metallic = mix(metallic, 0.0, dirt_mask * 0.85);
    }

    // 5. Wetness Layer: local wetness + shelter-masked rain + porous darkening + low-basin puddles + streaks
    let exposure = clamp(mat.layer_wet.y * v_color.b, 0.0, 1.0);
    let eff_rain = clamp(max(mat.layer_wet.x, scene_rain * exposure), 0.0, 1.0);
    if (eff_rain > 0.01) {
        let up_w = smoothstep(0.45, 0.88, ng.y);
        let splash_w = (1.0 - smoothstep(0.05, 1.65, max(wp.y, 0.0))) * (1.0 - up_w) * 0.65;
        let streak_p = vec3<f32>(wp.x * 2.6 + wp.z * 2.6, wp.y * 0.42 + time_sec * 0.48, (wp.x - wp.z) * 2.6);
        let streak_n = pt_noise3(streak_p);
        let streak_w = smoothstep(0.56, 0.86, streak_n) * (1.0 - up_w) * 0.52;

        let basin_n = pt_noise3(vec3<f32>(wp.x * 0.34, 0.5, wp.z * 0.34)) * 0.68
                    + pt_noise3(vec3<f32>(wp.x * 0.92 + 3.1, 0.5, wp.z * 0.92 + 1.7)) * 0.32;
        let puddle_lvl = clamp(mat.layer_wet_extra.x, 0.05, 0.95);
        let puddle_raw = smoothstep(puddle_lvl + 0.10, puddle_lvl - 0.09, basin_n);
        let puddle_w = up_w * puddle_raw * mat.layer_wet.z * eff_rain;

        let top_wet = up_w * mix(0.42, 0.95, smoothstep(0.28, 0.72, 1.0 - basin_n));
        let eff_wet = clamp(max((top_wet + splash_w + streak_w) * eff_rain, puddle_w), 0.0, 1.0);
        if (eff_wet > 0.01) {
            // Physically-based porous darkening (Lekner & Dorf): rough porous dielectrics darken sharply when wet,
            // while smooth non-porous coatings (roughness < 0.08) and metals remain largely unchanged.
            let porous = (1.0 - metallic) * clamp(mat.layer_wet.w, 0.0, 1.0) * smoothstep(0.04, 0.22, roughness);
            let darkened = pow(max(albedo, vec3<f32>(0.002)), vec3<f32>(1.38)) * 0.58;
            albedo = mix(albedo, darkened, eff_wet * porous * 0.88);
            let damp_rough = mix(0.09, 0.24, clamp(1.0 - top_wet * 0.75, 0.0, 1.0));
            roughness = mix(roughness, min(roughness, damp_rough), eff_wet * 0.74);
            roughness = mix(roughness, 0.028, puddle_w);
            n = normalize(mix(n, ng, puddle_w * 0.88));
            if (streak_w > 0.05 && cam_dist < 28.0) {
                let s_grad = (pt_noise3(streak_p + vec3<f32>(0.08, 0.0, 0.08)) - streak_n) * 0.24 * eff_rain;
                let side_t = normalize(vec3<f32>(ng.z, 0.0, -ng.x) + vec3<f32>(1e-4, 0.0, 0.0));
                let n_cand = normalize(n + side_t * s_grad);
                if (dot(n_cand, ng) > 0.05) {
                    n = n_cand;
                }
            }
            wet_cc = clamp(max(eff_rain * up_w * 0.48, puddle_w * 0.85), 0.0, 0.85);
        }
    }

    if (scene_ripples > 0.001 && ng.y > 0.85 && roughness < 0.24) {
        let puddle_rip = (1.0 - smoothstep(0.05, 0.24, roughness)) * scene_ripples;
        let r1 = eval_pt_rain_ripple_layer(wp.xz, time_sec, 1.45);
        let r2 = eval_pt_rain_ripple_layer(wp.xz + vec2<f32>(3.7, 1.9), time_sec + 0.47, 2.35);
        let rip = (r1 + r2 * 0.7) * (0.14 * puddle_rip);
        let n_cand = normalize(n + vec3<f32>(rip.x, 0.0, rip.y));
        if (dot(n_cand, ng) > 0.05) {
            n = n_cand;
        }
    }

    var out: PtLayeredSurfaceOut;
    out.albedo = albedo;
    out.roughness = roughness;
    out.metallic = metallic;
    out.normal = n;
    out.wet_clearcoat = wet_cc;
    return out;
}

// Orthonormal basis from unit normal (Duff et al. 2017)
fn build_onb(n: vec3<f32>) -> mat3x3<f32> {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    let t = vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    let bt = vec3<f32>(b, s + n.y * n.y * a, -n.y);
    return mat3x3<f32>(t, bt, n);
}

fn sample_atlas(tex: texture_2d_array<f32>, rect: vec4<f32>, page: u32, uv: vec2<f32>) -> vec4<f32> {
    let tiled = fract(uv);
    let auv = rect.xy + clamp(tiled, vec2<f32>(0.001), vec2<f32>(0.999)) * rect.zw;
    return textureSampleLevel(tex, atlas_sampler, auv, i32(page), 0.0);
}

fn intersect_aabb(mn: vec3<f32>, mx: vec3<f32>, ro: vec3<f32>, inv_d: vec3<f32>, max_t: f32) -> f32 {
    let t0 = (mn - ro) * inv_d;
    let t1 = (mx - ro) * inv_d;
    let tmin = min(t0, t1);
    let tmax = max(t0, t1);
    let near_t = max(max(tmin.x, tmin.y), max(tmin.z, EPS_RAY));
    let far_t = min(min(tmax.x, tmax.y), min(tmax.z, max_t));
    return select(-1.0, near_t, far_t >= near_t);
}

struct HitRecord {
    t: f32,
    u: f32,
    v: f32,
    tri_idx: u32,
    is_dyn: u32,
}

fn trace_closest(ro: vec3<f32>, rd: vec3<f32>, max_t: f32) -> HitRecord {
    var hit: HitRecord;
    hit.t = max_t;
    hit.u = 0.0;
    hit.v = 0.0;
    hit.tri_idx = 0xffffffffu;
    hit.is_dyn = 0u;

    let inv_d = vec3<f32>(
        select(1e9, 1.0 / rd.x, abs(rd.x) > 1e-8),
        select(1e9, 1.0 / rd.y, abs(rd.y) > 1e-8),
        select(1e9, 1.0 / rd.z, abs(rd.z) > 1e-8),
    );

    var stack: array<u32, 32>;
    var sp: i32 = 0;
    let root_t = intersect_aabb(bvh_nodes[0].aabb_min, bvh_nodes[0].aabb_max, ro, inv_d, hit.t);
    if (root_t >= 0.0) {
        stack[0] = 0u;
        sp = 1;
    }

    while (sp > 0) {
        sp -= 1;
        let node = bvh_nodes[stack[sp]];
        if (node.tri_count > 0u) {
            let first = node.left_or_first;
            let end = first + node.tri_count;
            for (var ti = first; ti < end; ti++) {
                let tri = tris[ti];
                let v0 = tri.v0_u0.xyz;
                let e1 = tri.e1_v0.xyz;
                let e2 = tri.e2_u1.xyz;
                let p = cross(rd, e2);
                let det = dot(e1, p);
                if (abs(det) < 1e-8) {
                    continue;
                }
                let inv_det = 1.0 / det;
                let tv = ro - v0;
                let bu = dot(tv, p) * inv_det;
                if (bu < 0.0 || bu > 1.0) {
                    continue;
                }
                let q = cross(tv, e1);
                let bv = dot(rd, q) * inv_det;
                if (bv < 0.0 || bu + bv > 1.0) {
                    continue;
                }
                let t = dot(e2, q) * inv_det;
                if (t > EPS_RAY && t < hit.t) {
                    let mat_cand = materials[tri.tri_meta.x & 0xffffu];
                    let alpha_cut = mat_cand.layer_micro.w;
                    if (alpha_cut > 0.001) {
                        let bw_c = 1.0 - bu - bv;
                        let uv0_c = vec2<f32>(tri.v0_u0.w, tri.e1_v0.w);
                        let uv1_c = vec2<f32>(tri.e2_u1.w, tri.n0_v1.w);
                        let uv2_c = vec2<f32>(tri.n1_u2.w, tri.n2_v2.w);
                        let uv_c = (uv0_c * bw_c + uv1_c * bu + uv2_c * bv) * mat_cand.emissive_uv.w;
                        var a_val = mat_cand.base_color.a;
                        if (mat_cand.albedo_rect.z > 0.0) {
                            a_val *= sample_atlas(albedo_atlas, mat_cand.albedo_rect, mat_cand.page_ids.x, uv_c).a;
                        }
                        if (a_val < alpha_cut) {
                            continue;
                        }
                    }
                    hit.t = t;
                    hit.u = bu;
                    hit.v = bv;
                    hit.tri_idx = ti;
                    hit.is_dyn = 0u;
                }
            }
        } else {
            let l_idx = node.left_or_first;
            let r_idx = l_idx + 1u;
            let tl = intersect_aabb(bvh_nodes[l_idx].aabb_min, bvh_nodes[l_idx].aabb_max, ro, inv_d, hit.t);
            let tr = intersect_aabb(bvh_nodes[r_idx].aabb_min, bvh_nodes[r_idx].aabb_max, ro, inv_d, hit.t);
            if (tl >= 0.0 && tr >= 0.0) {
                if (sp + 2 <= 32) {
                    if (tl < tr) {
                        stack[sp] = r_idx;
                        stack[sp + 1] = l_idx;
                    } else {
                        stack[sp] = l_idx;
                        stack[sp + 1] = r_idx;
                    }
                    sp += 2;
                }
            } else if (tl >= 0.0 && sp < 32) {
                stack[sp] = l_idx;
                sp += 1;
            } else if (tr >= 0.0 && sp < 32) {
                stack[sp] = r_idx;
                sp += 1;
            }
        }
    }

    // M13: Traverse dynamic refit BVH only when active dynamic triangles exist
    if (u.m13_cfg.x > 0.5) {
        let dyn_root_t = intersect_aabb(dyn_bvh_nodes[0].aabb_min, dyn_bvh_nodes[0].aabb_max, ro, inv_d, hit.t);
        if (dyn_root_t >= 0.0) {
            stack[0] = 0u;
            sp = 1;
            while (sp > 0) {
                sp -= 1;
                let node = dyn_bvh_nodes[stack[sp]];
                if (node.tri_count > 0u) {
                    let first = node.left_or_first;
                    let end = first + node.tri_count;
                    for (var ti = first; ti < end; ti++) {
                        let tri = dyn_tris[ti];
                        let v0 = tri.v0_u0.xyz;
                        let e1 = tri.e1_v0.xyz;
                        let e2 = tri.e2_u1.xyz;
                        let p = cross(rd, e2);
                        let det = dot(e1, p);
                        if (abs(det) < 1e-8) {
                            continue;
                        }
                        let inv_det = 1.0 / det;
                        let tv = ro - v0;
                        let bu = dot(tv, p) * inv_det;
                        if (bu < 0.0 || bu > 1.0) {
                            continue;
                        }
                        let q = cross(tv, e1);
                        let bv = dot(rd, q) * inv_det;
                        if (bv < 0.0 || bu + bv > 1.0) {
                            continue;
                        }
                        let t = dot(e2, q) * inv_det;
                        if (t > EPS_RAY && t < hit.t) {
                            let mat_cand = materials[tri.tri_meta.x & 0xffffu];
                            let alpha_cut = mat_cand.layer_micro.w;
                            if (alpha_cut > 0.001) {
                                let bw_c = 1.0 - bu - bv;
                                let uv0_c = vec2<f32>(tri.v0_u0.w, tri.e1_v0.w);
                                let uv1_c = vec2<f32>(tri.e2_u1.w, tri.n0_v1.w);
                                let uv2_c = vec2<f32>(tri.n1_u2.w, tri.n2_v2.w);
                                let uv_c = (uv0_c * bw_c + uv1_c * bu + uv2_c * bv) * mat_cand.emissive_uv.w;
                                var a_val = mat_cand.base_color.a;
                                if (mat_cand.albedo_rect.z > 0.0) {
                                    a_val *= sample_atlas(albedo_atlas, mat_cand.albedo_rect, mat_cand.page_ids.x, uv_c).a;
                                }
                                if (a_val < alpha_cut) {
                                    continue;
                                }
                            }
                            hit.t = t;
                            hit.u = bu;
                            hit.v = bv;
                            hit.tri_idx = ti;
                            hit.is_dyn = 1u;
                        }
                    }
                } else {
                    let l_idx = node.left_or_first;
                    let r_idx = l_idx + 1u;
                    let tl = intersect_aabb(dyn_bvh_nodes[l_idx].aabb_min, dyn_bvh_nodes[l_idx].aabb_max, ro, inv_d, hit.t);
                    let tr = intersect_aabb(dyn_bvh_nodes[r_idx].aabb_min, dyn_bvh_nodes[r_idx].aabb_max, ro, inv_d, hit.t);
                    if (tl >= 0.0 && tr >= 0.0) {
                        if (sp + 2 <= 32) {
                            if (tl < tr) {
                                stack[sp] = r_idx;
                                stack[sp + 1] = l_idx;
                            } else {
                                stack[sp] = l_idx;
                                stack[sp + 1] = r_idx;
                            }
                            sp += 2;
                        }
                    } else if (tl >= 0.0 && sp < 32) {
                        stack[sp] = l_idx;
                        sp += 1;
                    } else if (tr >= 0.0 && sp < 32) {
                        stack[sp] = r_idx;
                        sp += 1;
                    }
                }
            }
        }
    }

    return hit;
}

// Fast shadow ray traversal with early-out on any opaque blocker + colored transmission through glass!
fn trace_shadow_transmittance(ro: vec3<f32>, rd: vec3<f32>, max_t: f32) -> vec3<f32> {
    let inv_d = vec3<f32>(
        select(1e9, 1.0 / rd.x, abs(rd.x) > 1e-8),
        select(1e9, 1.0 / rd.y, abs(rd.y) > 1e-8),
        select(1e9, 1.0 / rd.z, abs(rd.z) > 1e-8),
    );
    var stack: array<u32, 32>;
    var sp: i32 = 0;
    var trans = vec3<f32>(1.0);
    var glass_hits = 0u;

    if (intersect_aabb(bvh_nodes[0].aabb_min, bvh_nodes[0].aabb_max, ro, inv_d, max_t) >= 0.0) {
        stack[0] = 0u;
        sp = 1;
    }

    while (sp > 0) {
        sp -= 1;
        let node = bvh_nodes[stack[sp]];
        if (node.tri_count > 0u) {
            let first = node.left_or_first;
            let end = first + node.tri_count;
            for (var ti = first; ti < end; ti++) {
                let tri = tris[ti];
                let v0 = tri.v0_u0.xyz;
                let e1 = tri.e1_v0.xyz;
                let e2 = tri.e2_u1.xyz;
                let p = cross(rd, e2);
                let det = dot(e1, p);
                if (abs(det) < 1e-8) {
                    continue;
                }
                let inv_det = 1.0 / det;
                let tv = ro - v0;
                let bu = dot(tv, p) * inv_det;
                if (bu < 0.0 || bu > 1.0) {
                    continue;
                }
                let q = cross(tv, e1);
                let bv = dot(rd, q) * inv_det;
                if (bv < 0.0 || bu + bv > 1.0) {
                    continue;
                }
                let t = dot(e2, q) * inv_det;
                if (t > EPS_RAY && t < max_t) {
                    let mat = materials[tri.tri_meta.x & 0xffffu];
                    let alpha_cut = mat.layer_micro.w;
                    if (alpha_cut > 0.001) {
                        let bw_s = 1.0 - bu - bv;
                        let uv0_s = vec2<f32>(tri.v0_u0.w, tri.e1_v0.w);
                        let uv1_s = vec2<f32>(tri.e2_u1.w, tri.n0_v1.w);
                        let uv2_s = vec2<f32>(tri.n1_u2.w, tri.n2_v2.w);
                        let uv_s = (uv0_s * bw_s + uv1_s * bu + uv2_s * bv) * mat.emissive_uv.w;
                        var a_val = mat.base_color.a;
                        if (mat.albedo_rect.z > 0.0) {
                            a_val *= sample_atlas(albedo_atlas, mat.albedo_rect, mat.page_ids.x, uv_s).a;
                        }
                        if (a_val < alpha_cut) {
                            continue;
                        }
                    }
                    let tr = mat.pbr_params.w;
                    if (tr < 0.15) {
                        return vec3<f32>(0.0);
                    }
                    if (glass_hits < 2u) {
                        let tint = mix(vec3<f32>(1.0), clamp(mat.base_color.rgb, vec3<f32>(0.18), vec3<f32>(1.0)), 0.55);
                        trans *= tint * (tr * 0.88);
                        glass_hits += 1u;
                    }
                }
            }
        } else {
            let l_idx = node.left_or_first;
            let r_idx = l_idx + 1u;
            let tl = intersect_aabb(bvh_nodes[l_idx].aabb_min, bvh_nodes[l_idx].aabb_max, ro, inv_d, max_t);
            let tr_t = intersect_aabb(bvh_nodes[r_idx].aabb_min, bvh_nodes[r_idx].aabb_max, ro, inv_d, max_t);
            if (tl >= 0.0 && sp < 32) {
                stack[sp] = l_idx;
                sp += 1;
            }
            if (tr_t >= 0.0 && sp < 32) {
                stack[sp] = r_idx;
                sp += 1;
            }
        }
    }

    if (u.m13_cfg.x > 0.5 && intersect_aabb(dyn_bvh_nodes[0].aabb_min, dyn_bvh_nodes[0].aabb_max, ro, inv_d, max_t) >= 0.0) {
        stack[0] = 0u;
        sp = 1;
        while (sp > 0) {
            sp -= 1;
            let node = dyn_bvh_nodes[stack[sp]];
            if (node.tri_count > 0u) {
                let first = node.left_or_first;
                let end = first + node.tri_count;
                for (var ti = first; ti < end; ti++) {
                    let tri = dyn_tris[ti];
                    let v0 = tri.v0_u0.xyz;
                    let e1 = tri.e1_v0.xyz;
                    let e2 = tri.e2_u1.xyz;
                    let p = cross(rd, e2);
                    let det = dot(e1, p);
                    if (abs(det) < 1e-8) {
                        continue;
                    }
                    let inv_det = 1.0 / det;
                    let tv = ro - v0;
                    let bu = dot(tv, p) * inv_det;
                    if (bu < 0.0 || bu > 1.0) {
                        continue;
                    }
                    let q = cross(tv, e1);
                    let bv = dot(rd, q) * inv_det;
                    if (bv < 0.0 || bu + bv > 1.0) {
                        continue;
                    }
                    let t = dot(e2, q) * inv_det;
                    if (t > EPS_RAY && t < max_t) {
                        let mat = materials[tri.tri_meta.x & 0xffffu];
                        let alpha_cut = mat.layer_micro.w;
                        if (alpha_cut > 0.001) {
                            let bw_s = 1.0 - bu - bv;
                            let uv0_s = vec2<f32>(tri.v0_u0.w, tri.e1_v0.w);
                            let uv1_s = vec2<f32>(tri.e2_u1.w, tri.n0_v1.w);
                            let uv2_s = vec2<f32>(tri.n1_u2.w, tri.n2_v2.w);
                            let uv_s = (uv0_s * bw_s + uv1_s * bu + uv2_s * bv) * mat.emissive_uv.w;
                            var a_val = mat.base_color.a;
                            if (mat.albedo_rect.z > 0.0) {
                                a_val *= sample_atlas(albedo_atlas, mat.albedo_rect, mat.page_ids.x, uv_s).a;
                            }
                            if (a_val < alpha_cut) {
                                continue;
                            }
                        }
                        let tr = mat.pbr_params.w;
                        if (tr < 0.15) {
                            return vec3<f32>(0.0);
                        }
                        if (glass_hits < 2u) {
                            let tint = mix(vec3<f32>(1.0), clamp(mat.base_color.rgb, vec3<f32>(0.18), vec3<f32>(1.0)), 0.55);
                            trans *= tint * (tr * 0.88);
                            glass_hits += 1u;
                        }
                    }
                }
            } else {
                let l_idx = node.left_or_first;
                let r_idx = l_idx + 1u;
                let tl = intersect_aabb(dyn_bvh_nodes[l_idx].aabb_min, dyn_bvh_nodes[l_idx].aabb_max, ro, inv_d, max_t);
                let tr_t = intersect_aabb(dyn_bvh_nodes[r_idx].aabb_min, dyn_bvh_nodes[r_idx].aabb_max, ro, inv_d, max_t);
                if (tl >= 0.0 && sp < 32) {
                    stack[sp] = l_idx;
                    sp += 1;
                }
                if (tr_t >= 0.0 && sp < 32) {
                    stack[sp] = r_idx;
                    sp += 1;
                }
            }
        }
    }
    return trans;
}

fn fresnel_schlick(cos_t: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_t, 0.0, 1.0), 5.0);
}

fn distribution_ggx(ndoth: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = (ndoth * ndoth) * (a2 - 1.0) + 1.0;
    return a2 / max(PI * d * d, 1e-6);
}

fn smith_g1(ndotv: f32, a: f32) -> f32 {
    let a2 = a * a;
    return (2.0 * ndotv) / max(ndotv + sqrt(a2 + (1.0 - a2) * ndotv * ndotv), 1e-5);
}

// Heitz (2018) VNDF GGX Importance Sampling in local Z-up tangent space
fn sample_ggx_vndf(ve: vec3<f32>, alpha: f32, r: vec2<f32>) -> vec3<f32> {
    let vh = normalize(vec3<f32>(alpha * ve.x, alpha * ve.y, max(ve.z, 0.001)));
    let lensq = vh.x * vh.x + vh.y * vh.y;
    let t1 = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(-vh.y, vh.x, 0.0) * inverseSqrt(lensq), lensq > 1e-7);
    let t2 = cross(vh, t1);
    let rad = sqrt(clamp(r.x, 0.0, 0.9999));
    let phi = TAU * r.y;
    let p1 = rad * cos(phi);
    let s = 0.5 * (1.0 + vh.z);
    let p2 = (1.0 - s) * sqrt(max(1.0 - p1 * p1, 0.0)) + s * (rad * sin(phi));
    let nh = p1 * t1 + p2 * t2 + sqrt(max(0.0, 1.0 - p1 * p1 - p2 * p2)) * vh;
    return normalize(vec3<f32>(alpha * nh.x, alpha * nh.y, max(0.0, nh.z)));
}

fn sample_cosine_hemisphere(r: vec2<f32>) -> vec3<f32> {
    let rad = sqrt(clamp(r.x, 0.0, 1.0));
    let phi = TAU * r.y;
    return vec3<f32>(rad * cos(phi), rad * sin(phi), sqrt(max(0.0, 1.0 - r.x)));
}

fn eval_cook_torrance(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    albedo: vec3<f32>,
    roughness: f32,
    metallic: f32,
    f0: vec3<f32>,
    clearcoat: f32,
    cc_rough: f32,
) -> vec3<f32> {
    let ndotl = max(dot(n, l), 0.0);
    let ndotv = max(dot(n, v), 0.001);
    if (ndotl <= 0.0) {
        return vec3<f32>(0.0);
    }
    let h = normalize(v + l);
    let ndoth = max(dot(n, h), 0.0);
    let vdoth = max(dot(v, h), 0.0);

    let a = max(roughness * roughness, 0.002);
    let d = distribution_ggx(ndoth, a);
    let g = smith_g1(ndotv, a) * smith_g1(ndotl, a);
    let f = fresnel_schlick(vdoth, f0);
    let spec = (d * g * f) / max(4.0 * ndotv * ndotl, 0.001);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    var brdf = kd * (albedo / PI) + spec;

    if (clearcoat > 0.001) {
        let acc = max(cc_rough * cc_rough, 0.002);
        let dcc = distribution_ggx(ndoth, acc);
        let gcc = smith_g1(ndotv, acc) * smith_g1(ndotl, acc);
        let fcc = fresnel_schlick(vdoth, vec3<f32>(0.04));
        brdf += ((dcc * gcc * fcc) / max(4.0 * ndotv * ndotl, 0.001)) * clearcoat;
    }
    return brdf * ndotl;
}

fn pt_sky_hash3(p_in: vec3<f32>) -> f32 {
    var p = fract(p_in * 0.3183099 + vec3<f32>(0.1, 0.2, 0.3));
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

fn pt_sky_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let uu = f * f * (3.0 - 2.0 * f);
    let a = pt_sky_hash3(vec3<f32>(i.x, i.y, 1.0));
    let b = pt_sky_hash3(vec3<f32>(i.x + 1.0, i.y, 1.0));
    let c = pt_sky_hash3(vec3<f32>(i.x, i.y + 1.0, 1.0));
    let d = pt_sky_hash3(vec3<f32>(i.x + 1.0, i.y + 1.0, 1.0));
    return mix(mix(a, b, uu.x), mix(c, d, uu.x), uu.y);
}

fn eval_sky(rd: vec3<f32>) -> vec3<f32> {
    var col = textureSampleLevel(env_cube, env_sampler, rd, 0.0).rgb * u.env_params.x;
    let t = u.fog_color_time.w;
    let star_int = u.sky_fx_params.x;
    if (star_int > 0.001 && rd.y > 0.02) {
        let p1 = rd * 135.0;
        let h1 = pt_sky_hash3(floor(p1));
        if (h1 > 0.968) {
            let d = length(fract(p1) - vec3<f32>(0.5));
            let b = smoothstep(0.24, 0.02, d) * pow((h1 - 0.968) / 0.032, 1.6) * 3.5;
            col += vec3<f32>(0.85, 0.91, 1.0) * b * smoothstep(0.04, 0.28, rd.y) * star_int;
        }
    }
    let aur_int = u.sky_fx_params.y;
    if (aur_int > 0.001 && rd.y > 0.04) {
        let horiz = rd.xz / max(rd.y + 0.22, 0.25);
        var acc = vec3<f32>(0.0);
        for (var i = 0; i < 3; i++) {
            let fi = f32(i);
            let q = horiz * (0.78 + fi * 0.3) + vec2<f32>(t * (0.04 + fi * 0.012), -t * 0.025 + fi * 1.7);
            let wave = sin(q.x * 2.1 + pt_sky_noise2(q * 1.3) * 3.4) * 0.5 + 0.5;
            let ribbon = pow(clamp(1.0 - abs(q.y * 0.55 - (wave - 0.5) * 1.4), 0.0, 1.0), 4.0);
            let bc = mix(vec3<f32>(0.14, 0.94, 0.58), vec3<f32>(0.28, 0.44, 0.98), clamp(fi * 0.4 + rd.y * 0.4, 0.0, 1.0));
            acc += bc * ribbon * (0.42 - fi * 0.09);
        }
        let elev = smoothstep(0.06, 0.26, rd.y) * (1.0 - smoothstep(0.62, 0.95, rd.y));
        col += acc * elev * aur_int;
    }
    let flash = u.sky_fx_params.z;
    if (flash > 0.005) {
        col += vec3<f32>(0.55, 0.68, 0.95) * flash * smoothstep(-0.05, 0.55, rd.y) * 0.85;
    }
    let fog_d = u.env_params.z;
    if (fog_d > 0.0001) {
        let horizon = pow(1.0 - clamp(abs(rd.y), 0.0, 1.0), 3.0);
        let fog_amt = clamp(horizon * (1.0 - exp(-fog_d * 48.0)), 0.0, 0.90);
        col = mix(col, u.fog_color_time.rgb, fog_amt);
    }
    return col;
}

// M13: 64×32 HDRI/Sky 2D CDF Importance Sampling + Solid-Angle PDF for Veach MIS
fn sample_env_importance(r: vec2<f32>) -> vec4<f32> {
    var lo = 0u;
    var hi = 31u;
    for (var it = 0u; it < 5u; it++) {
        let mid = (lo + hi) >> 1u;
        if (env_cdf.marginal_cdf[mid] < r.y) {
            lo = min(mid + 1u, 31u);
        } else {
            hi = mid;
        }
    }
    let iv = lo;
    let prev_m = select(0.0, env_cdf.marginal_cdf[iv - 1u], iv > 0u);
    let sub_v = clamp((r.y - prev_m) / max(env_cdf.marginal_cdf[iv] - prev_m, 1e-6), 0.0, 0.9999);

    let row_off = iv * 64u;
    var clo = 0u;
    var chi = 63u;
    for (var it = 0u; it < 6u; it++) {
        let mid = (clo + chi) >> 1u;
        if (env_cdf.cond_cdf[row_off + mid] < r.x) {
            clo = min(mid + 1u, 63u);
        } else {
            chi = mid;
        }
    }
    let iu = clo;
    let prev_c = select(0.0, env_cdf.cond_cdf[row_off + iu - 1u], iu > 0u);
    let sub_u = clamp((r.x - prev_c) / max(env_cdf.cond_cdf[row_off + iu] - prev_c, 1e-6), 0.0, 0.9999);

    let eu = (f32(iu) + sub_u) / 64.0;
    let ev = (f32(iv) + sub_v) / 32.0;
    let polar = ev * PI;
    let phi = (eu - 0.5) * TAU;
    let sp = sin(polar);
    let dir = normalize(vec3<f32>(sp * cos(phi), cos(polar), sp * sin(phi)));
    let pdf_uv = env_cdf.cell_pdf_uv[row_off + iu];
    let pdf_omega = pdf_uv / max(2.0 * PI * PI * max(sp, 1e-4), 1e-5);
    return vec4<f32>(dir, pdf_omega);
}

fn eval_env_pdf_omega(dir: vec3<f32>) -> f32 {
    let phi = atan2(dir.z, dir.x);
    let eu = clamp(phi / TAU + 0.5, 0.0, 0.9999);
    let ev = clamp(0.5 - asin(clamp(dir.y, -1.0, 1.0)) / PI, 0.0, 0.9999);
    let iu = min(u32(eu * 64.0), 63u);
    let iv = min(u32(ev * 32.0), 31u);
    let sin_polar = max(sqrt(max(1.0 - dir.y * dir.y, 0.0)), 1e-4);
    return env_cdf.cell_pdf_uv[iv * 64u + iu] / max(2.0 * PI * PI * sin_polar, 1e-5);
}

fn eval_bsdf_pdf(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, roughness: f32, spec_prob: f32) -> f32 {
    let ndotl = max(dot(n, l), 0.0);
    if (ndotl <= 0.0) {
        return 0.0;
    }
    let ndotv = max(dot(n, v), 0.001);
    let h = normalize(v + l);
    let ndoth = max(dot(n, h), 0.001);
    let alpha = max(roughness * roughness, 0.004);
    let pdf_spec = (distribution_ggx(ndoth, alpha) * smith_g1(ndotv, alpha)) / max(4.0 * ndotv, 1e-4);
    let pdf_diff = ndotl / PI;
    return spec_prob * pdf_spec + (1.0 - spec_prob) * pdf_diff;
}

struct LightPick {
    idx: u32,
    pdf: f32,
}

// M13: Zero-array O(1)-register Weighted Reservoir Sampling for local irradiance-weighted multi-light IS
fn eval_light_importance(i: u32, hit_p: vec3<f32>, n: vec3<f32>, ng: vec3<f32>) -> f32 {
    let lt = light_buf.lights[i];
    let lkind = u32(lt.pos_type.w + 0.5);
    let lum = max(0.2126 * lt.color_int.r + 0.7152 * lt.color_int.g + 0.0722 * lt.color_int.b, 0.02) * max(lt.color_int.w, 0.0);
    if (lum <= 1e-5) {
        return 0.0;
    }
    if (lkind == 0u) {
        let l_dir = normalize(-lt.dir_range.xyz);
        if (dot(ng, l_dir) > -0.1) {
            return lum * max(dot(n, l_dir), 0.08);
        }
        return 0.0;
    }
    let to_l = lt.pos_type.xyz - hit_p;
    let d2 = dot(to_l, to_l);
    if (lkind == 3u) {
        let d = max(sqrt(d2), 0.1);
        let l_dir = to_l / d;
        let cos_l = max(dot(-l_dir, normalize(lt.dir_range.xyz)), 0.0);
        let area = max(lt.u_vec_p0.w * lt.v_vec_p1.w, 0.01);
        if (cos_l > 0.001 && dot(ng, l_dir) > -0.25) {
            return lum * area * cos_l * max(dot(n, l_dir), 0.10) / (d2 + 0.25);
        }
        return 0.0;
    }
    let rng_l = max(lt.dir_range.w, 0.5);
    let rng2 = rng_l * rng_l;
    if (d2 >= rng2) {
        return 0.0;
    }
    let d = max(sqrt(d2), 0.05);
    let l_dir = to_l / d;
    if (dot(ng, l_dir) <= -0.15) {
        return 0.0;
    }
    let r2_norm = d2 / rng2;
    let fall = max(1.0 - r2_norm * r2_norm, 0.0);
    let l_rad = max(lt.phys_params.x, 0.015);
    let floor_r2 = select(0.35, l_rad * l_rad, lt.phys_params.y > 0.5);
    var att = (fall * fall) / (d2 + floor_r2);
    if (lkind == 2u) {
        let theta = dot(-l_dir, normalize(lt.dir_range.xyz));
        let eps = max(lt.u_vec_p0.x - lt.u_vec_p0.y, 0.001);
        let cone = clamp((theta - lt.u_vec_p0.y) / eps, 0.0, 1.0);
        att *= cone * cone;
    }
    return lum * att * max(dot(n, l_dir), 0.08);
}

fn pick_important_light(hit_p: vec3<f32>, n: vec3<f32>, ng: vec3<f32>, light_count: u32, rng: ptr<function, u32>) -> LightPick {
    var res: LightPick;
    if (light_count <= 1u) {
        res.idx = 0u;
        res.pdf = 1.0;
        return res;
    }
    var sum_w = 0.0;
    var picked_idx = 0u;
    var picked_w = 0.0;
    for (var i = 0u; i < light_count; i++) {
        let wi = eval_light_importance(i, hit_p, n, ng);
        if (wi > 0.0) {
            sum_w += wi;
            if (pcg_next(rng) * sum_w < wi) {
                picked_idx = i;
                picked_w = wi;
            }
        }
    }
    if (sum_w <= 1e-6) {
        res.idx = min(u32(pcg_next(rng) * f32(light_count)), light_count - 1u);
        res.pdf = 1.0 / f32(light_count);
        return res;
    }
    res.idx = picked_idx;
    res.pdf = max(picked_w / sum_w, 1e-5);
    return res;
}

@compute @workgroup_size(8, 8, 1)
fn cs_pathtrace(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = u.res_spp.x;
    let h = u.res_spp.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let pix_idx = gid.y * w + gid.x;
    let sample_offset = u.res_spp.z;
    let spp_chunk = u.res_spp.w;

    // M13 Two-Pass Variance-Guided Adaptive Sampling: skip already-converged pixels in later chunks!
    var prev_moments = vec4<f32>(0.0);
    if (sample_offset > 0u) {
        prev_moments = moments_buf[pix_idx];
        if (u.m13_flags.x != 0u && prev_moments.z >= u.m13_cfg.z) {
            let n_done = max(prev_moments.z, 1.0);
            let mean_l = prev_moments.x / n_done;
            let var_l = max(prev_moments.y / n_done - mean_l * mean_l, 0.0);
            let std_err = sqrt(var_l / n_done);
            if (std_err / (mean_l + 0.08) < u.m13_cfg.y) {
                return;
            }
        }
    }

    let aspect = f32(w) / max(f32(h), 1.0);
    let tan_half_y = u.cam_fwd_fov.w;
    let tan_half_x = tan_half_y * aspect;

    let max_bounces = u.trace_cfg.x;
    let light_count = min(u.trace_cfg.y, MAX_LIGHTS);
    let firefly_clamp = max(u.env_params.y, 2.0);
    let use_env_mis = (u.m13_flags.y != 0u) && (u.env_params.x >= 0.15);

    var rad_sum = vec3<f32>(0.0);
    var luma_sum = 0.0;
    var luma_sq_sum = 0.0;
    var first_albedo = vec3<f32>(1.0);
    var first_nrm = vec3<f32>(0.0, 0.0, 0.0);
    var first_depth = 1000.0;
    var first_is_specular = 0.0;
    var first_roughness = 1.0;
    var first_mv = vec2<f32>(-10.0, -10.0);
    var first_obj_id = 0u;

    for (var s = 0u; s < spp_chunk; s++) {
        let sample_idx = sample_offset + s;
        var rng = (gid.x * 1973u) ^ (gid.y * 9277u) ^ (sample_idx * 26699u) ^ (u.trace_cfg.z * 7919u) | 1u;

        // Stratified subpixel jitter (sample 0 uses pixel center for crisp motion vectors & AOVs!)
        let jit = select(rand2(&rng), vec2<f32>(0.5, 0.5), sample_idx == 0u);
        let ndc_x = ((f32(gid.x) + jit.x) / f32(w)) * 2.0 - 1.0;
        let ndc_y = 1.0 - ((f32(gid.y) + jit.y) / f32(h)) * 2.0;

        let pinhole_dir = normalize(
            u.cam_fwd_fov.xyz
            + u.cam_right_aperture.xyz * (ndc_x * tan_half_x)
            + u.cam_up_focus.xyz * (ndc_y * tan_half_y)
        );

        // Physical thin-lens ray-traced Depth of Field!
        var ro = u.cam_pos_focal.xyz;
        var rd = pinhole_dir;
        let ap_r = u.cam_right_aperture.w;
        if (ap_r > 0.0001) {
            let focus_t = u.cam_up_focus.w / max(dot(pinhole_dir, u.cam_fwd_fov.xyz), 0.1);
            let focus_pt = ro + pinhole_dir * focus_t;
            let lr = rand2(&rng);
            let r_disk = sqrt(lr.x) * ap_r;
            let ang = TAU * lr.y;
            let lens_off = u.cam_right_aperture.xyz * (r_disk * cos(ang)) + u.cam_up_focus.xyz * (r_disk * sin(ang));
            ro += lens_off;
            rd = normalize(focus_pt - ro);
        }

        var throughput = vec3<f32>(1.0);
        var radiance = vec3<f32>(0.0);
        var inside_medium = false;
        var medium_absorb = vec3<f32>(0.0);
        var prev_bsdf_pdf = 1.0;
        var prev_was_delta = true;

        for (var bounce = 0u; bounce < max_bounces; bounce++) {
            let hit = trace_closest(ro, rd, 1e6);
            if (hit.tri_idx == 0xffffffffu) {
                var sky_col = eval_sky(rd);
                if (bounce > 0u) {
                    sky_col = min(sky_col, vec3<f32>(firefly_clamp));
                    if (bounce == 1u && use_env_mis && !prev_was_delta) {
                        let p_env = eval_env_pdf_omega(rd);
                        let w_mis = prev_bsdf_pdf / max(prev_bsdf_pdf + p_env, 1e-6);
                        sky_col *= w_mis;
                    }
                }
                radiance += throughput * sky_col;
                if (bounce == 0u && s == 0u && sample_offset == 0u) {
                    first_albedo = vec3<f32>(1.0);
                    first_nrm = vec3<f32>(0.0);
                    first_depth = 1000.0;
                    first_is_specular = 1.0;
                    first_roughness = 1.0;
                    first_obj_id = 0u;
                    first_mv = vec2<f32>(0.0, 0.0);
                }
                break;
            }

            // Apply Beer-Lambert exponential volume absorption when traveling inside colored glass!
            if (inside_medium) {
                throughput *= exp(-medium_absorb * hit.t);
            }

            var tri: GpuPtTri;
            if (hit.is_dyn != 0u) {
                tri = dyn_tris[hit.tri_idx];
            } else {
                tri = tris[hit.tri_idx];
            }
            let mat_id = tri.tri_meta.x & 0xffffu;
            let obj_id = tri.tri_meta.x >> 16u;
            let mat = materials[mat_id];
            let hit_p = ro + rd * hit.t;

            // Smooth barycentric interpolation of normal & UV
            let bw = 1.0 - hit.u - hit.v;
            let uv0 = vec2<f32>(tri.v0_u0.w, tri.e1_v0.w);
            let uv1 = vec2<f32>(tri.e2_u1.w, tri.n0_v1.w);
            let uv2 = vec2<f32>(tri.n1_u2.w, tri.n2_v2.w);
            let uv = (uv0 * bw + uv1 * hit.u + uv2 * hit.v) * mat.emissive_uv.w;

            let ng_raw = normalize(cross(tri.e1_v0.xyz, tri.e2_u1.xyz));
            var ns = normalize(tri.n0_v1.xyz * bw + tri.n1_u2.xyz * hit.u + tri.n2_v2.xyz * hit.v);
            let front_face = dot(rd, ng_raw) < 0.0;
            let ng = select(-ng_raw, ng_raw, front_face);
            if (dot(ns, ng) < 0.0) {
                ns = -ns;
            }

            // Sample tiered PBR texture pages (Layer 0 = Common, Layers 1..N = 2K/4K Hero Pages)
            var albedo_tex_rgb = vec3<f32>(1.0);
            if (mat.albedo_rect.z > 0.0) {
                albedo_tex_rgb = sample_atlas(albedo_atlas, mat.albedo_rect, mat.page_ids.x, uv).rgb;
            }
            var albedo = mat.base_color.rgb * albedo_tex_rgb;
            var roughness = clamp(mat.pbr_params.x, 0.02, 1.0);
            var metallic = clamp(mat.pbr_params.y, 0.0, 1.0);
            if (mat.orm_rect.z > 0.0) {
                let orm = sample_atlas(orm_atlas, mat.orm_rect, mat.page_ids.z, uv);
                roughness = clamp(orm.g * mat.pbr_params.x, 0.02, 1.0);
                metallic = clamp(orm.b * mat.pbr_params.y, 0.0, 1.0);
            }
            var n = ns;
            if (mat.normal_rect.z > 0.0) {
                let t_raw = tri.t0_hand.xyz;
                let t = normalize(t_raw - ns * dot(ns, t_raw));
                let bt = cross(ns, t) * tri.t0_hand.w;
                let nm = sample_atlas(normal_atlas, mat.normal_rect, mat.page_ids.y, uv).xyz * 2.0 - vec3<f32>(1.0);
                n = normalize(t * nm.x + bt * nm.y + ns * max(nm.z, 0.05));
                if (dot(n, ng) < 0.05) {
                    n = ns;
                }
            }

            var emissive = mat.emissive_uv.rgb;
            if (mat.emissive_rect.z > 0.0) {
                emissive *= sample_atlas(albedo_atlas, mat.emissive_rect, mat.page_ids.w, uv).rgb;
            }

            let ior = max(mat.pbr_params.z, 1.02);
            let transmission = clamp(mat.pbr_params.w, 0.0, 1.0);
            var clearcoat = clamp(mat.coat_params.x, 0.0, 1.0);
            var cc_rough = clamp(mat.coat_params.y, 0.02, 0.5);

            // M11: Unpack & interpolate baked curvature / cavity / spatial vertex mask (zero extra BVH bytes!)
            let vc0 = unpack_unorm4x8(tri.tri_meta.y);
            let vc1 = unpack_unorm4x8(tri.tri_meta.z);
            let vc2 = unpack_unorm4x8(tri.tri_meta.w);
            let v_color = vc0 * bw + vc1 * hit.u + vc2 * hit.v;
            let cam_dist = length(u.cam_pos_focal.xyz - hit_p);
            let shading_model = u32(mat.coat_params.w + 0.5);

            // M14: Unified flowing OceanWater / River shading parity with Raster PBR (`shading_model == 1u`)
            if (shading_model == 1u) {
                let t_sec = u.fog_color_time.w;
                let flow = vec2<f32>(u.sky_fx_params.w, u.weather_params.w);
                let wp_xz = hit_p.xz;
                let e_w = max(0.16, cam_dist * 0.0045);
                let p_c = wp_xz * 0.28 - flow * (t_sec * 0.52);
                let hc = pt_noise3(vec3<f32>(p_c, t_sec * 0.24)) * 0.62
                       + pt_noise3(vec3<f32>(wp_xz * 0.95 - flow * (t_sec * 0.95), t_sec * 0.48)) * 0.28;
                let hx = pt_noise3(vec3<f32>((wp_xz + vec2<f32>(e_w, 0.0)) * 0.28 - flow * (t_sec * 0.52), t_sec * 0.24)) * 0.62
                       + pt_noise3(vec3<f32>((wp_xz + vec2<f32>(e_w, 0.0)) * 0.95 - flow * (t_sec * 0.95), t_sec * 0.48)) * 0.28;
                let hz = pt_noise3(vec3<f32>((wp_xz + vec2<f32>(0.0, e_w)) * 0.28 - flow * (t_sec * 0.52), t_sec * 0.24)) * 0.62
                       + pt_noise3(vec3<f32>((wp_xz + vec2<f32>(0.0, e_w)) * 0.95 - flow * (t_sec * 0.95), t_sec * 0.48)) * 0.28;
                let w_str = 0.24 * clamp(exp(-cam_dist * 0.0045), 0.18, 1.0);
                n = normalize(vec3<f32>((hc - hx) / e_w * w_str, 1.0, (hc - hz) / e_w * w_str));
                let shallow = clamp(albedo_tex_rgb.r, 0.0, 1.0);
                let foam_mask = clamp(albedo_tex_rgb.g, 0.0, 1.0);
                let surf_n = pt_noise3(vec3<f32>(wp_xz * 0.65 - flow * (t_sec * 0.4), t_sec * 0.55));
                let foam_f = clamp(foam_mask * smoothstep(0.22, 0.85, surf_n + foam_mask), 0.0, 0.88);
                albedo = mix(mix(vec3<f32>(0.006, 0.032, 0.068), vec3<f32>(0.022, 0.155, 0.175), shallow), vec3<f32>(0.84, 0.88, 0.92), foam_f);
                roughness = mix(0.055 + clamp(cam_dist * 0.0012, 0.0, 0.14), 0.65, foam_f);
                metallic = 0.0;
                clearcoat = 0.85 * (1.0 - foam_f);
                cc_rough = 0.04;
            } else if (shading_model == 3u) {
                // M15+: World-space TerrainTriplanar rock/slope/shoreline parity with Raster PBR (`pbr.wgsl`)
                let wp = hit_p;
                let slope = 1.0 - clamp(ng.y, 0.0, 1.0);
                let fine_fade = exp(-cam_dist * 0.045);
                let strata_p = vec3<f32>(wp.x * 0.34, wp.y * 1.15, wp.z * 0.34);
                let rock_macro = pt_noise3(strata_p) * 0.58 + pt_noise3(strata_p * 2.13 + vec3<f32>(7.1, 3.7, 5.3)) * 0.28 + pt_noise3(strata_p * 4.5) * 0.14;
                let rock_crack = 1.0 - abs(pt_noise3(wp * 1.35 + vec3<f32>(0.0, rock_macro * 1.1, 0.0)) * 2.0 - 1.0);
                let rock_fine = mix(0.5, pt_noise3(wp * 3.4), fine_fade);
                let eps = max(0.14, cam_dist * 0.004);
                let h0 = rock_macro * 0.68 + rock_crack * 0.22 * fine_fade + rock_fine * 0.10;
                let hx = (pt_noise3(strata_p + vec3<f32>(eps * 0.34, 0.0, 0.0)) * 0.58 + pt_noise3(strata_p * 2.13 + vec3<f32>(7.1 + eps * 0.72, 3.7, 5.3)) * 0.28 + pt_noise3(strata_p * 4.5) * 0.14) * 0.68 + rock_fine * 0.10;
                let hy = (pt_noise3(strata_p + vec3<f32>(0.0, eps * 1.15, 0.0)) * 0.58 + pt_noise3(strata_p * 2.13 + vec3<f32>(7.1, 3.7 + eps * 2.45, 5.3)) * 0.28 + pt_noise3(strata_p * 4.5) * 0.14) * 0.68 + rock_fine * 0.10;
                let hz = (pt_noise3(strata_p + vec3<f32>(0.0, 0.0, eps * 0.34)) * 0.58 + pt_noise3(strata_p * 2.13 + vec3<f32>(7.1, 3.7, 5.3 + eps * 0.72)) * 0.28 + pt_noise3(strata_p * 4.5) * 0.14) * 0.68 + rock_fine * 0.10;
                let grad = vec3<f32>(hx - h0, hy - h0, hz - h0) / eps;
                let bump_str = mix(0.14, 0.44, smoothstep(0.14, 0.38, slope)) * clamp(exp(-cam_dist * 0.01), 0.35, 1.0);
                n = normalize(ng - (grad - ng * dot(ng, grad)) * bump_str);
                let cliff_w = smoothstep(0.15, 0.36, slope);
                let wet_w = 1.0 - smoothstep(0.1, 1.35, wp.y);
                let strata_band = 0.70 + 0.30 * sin(wp.y * 2.4 + rock_macro * 4.2);
                let rock_col = mix(vec3<f32>(0.11, 0.105, 0.098), vec3<f32>(0.26, 0.22, 0.18), rock_macro * strata_band) * (0.80 + 0.24 * rock_crack);
                let grass_detail = albedo * (0.86 + 0.26 * rock_fine);
                albedo = mix(grass_detail, rock_col, cliff_w);
                albedo = mix(albedo, vec3<f32>(0.036, 0.040, 0.046) * (0.75 + 0.4 * rock_macro), wet_w);
                roughness = mix(mix(0.88, 0.78 + 0.14 * (1.0 - rock_crack), cliff_w), 0.18, wet_w);
            } else if (transmission < 0.2 && (emissive.r + emissive.g + emissive.b) < 0.05) {
                let layered = eval_pt_surface_layers(
                    mat,
                    hit_p,
                    ng,
                    n,
                    v_color,
                    cam_dist,
                    u.fog_color_time.w,
                    clamp(u.weather_params.x, 0.0, 1.0),
                    u.weather_params.y,
                    clamp(u.weather_params.z, 0.0, 1.5),
                    albedo,
                    roughness,
                    metallic,
                );
                albedo = layered.albedo;
                roughness = layered.roughness;
                metallic = layered.metallic;
                n = layered.normal;
                if (layered.wet_clearcoat > clearcoat) {
                    clearcoat = layered.wet_clearcoat;
                    cc_rough = clamp(min(cc_rough, mix(0.24, 0.045, layered.wet_clearcoat)), 0.02, 0.5);
                }
            } else if (transmission >= 0.2 && mat.layer_dirt.x > 0.001) {
                let edge_uv = min(min(fract(uv.x), 1.0 - fract(uv.x)), min(fract(uv.y), 1.0 - fract(uv.y)));
                let frame_edge = 1.0 - smoothstep(0.0, 0.14, edge_uv);
                let glass_grime = clamp((frame_edge * 0.6 + v_color.g * mat.layer_wear_col.w) * mat.layer_dirt.x, 0.0, 0.65);
                if (glass_grime > 0.005) {
                    roughness = clamp(mix(roughness, max(roughness, mat.layer_dirt_col.w), glass_grime), 0.02, 0.65);
                }
            }

            // Record primary-hit AOVs + exact camera/object screen-space motion vector!
            if (bounce == 0u && s == 0u && sample_offset == 0u) {
                first_albedo = albedo;
                first_nrm = n;
                first_depth = hit.t;
                first_is_specular = select(0.0, 1.0, transmission > 0.25 || (metallic > 0.7 && roughness < 0.2));
                first_roughness = roughness;
                first_obj_id = obj_id;
                if (u.m13_cfg.w > 0.5) {
                    var prev_wp = hit_p;
                    if (obj_id > 0u && obj_id < u.m13_flags.z) {
                        prev_wp = (dyn_reproj_mats[obj_id] * vec4<f32>(hit_p, 1.0)).xyz;
                    }
                    let prev_clip = u.prev_view_proj * vec4<f32>(prev_wp, 1.0);
                    if (prev_clip.w > 0.001) {
                        let prev_ndc = prev_clip.xyz / prev_clip.w;
                        let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
                        let cur_uv = (vec2<f32>(gid.xy) + vec2<f32>(0.5)) / vec2<f32>(f32(w), f32(h));
                        first_mv = prev_uv - cur_uv;
                    }
                }
            }

            // Add surface emission
            if (emissive.r > 0.0 || emissive.g > 0.0 || emissive.b > 0.0) {
                let em_c = select(min(emissive, vec3<f32>(firefly_clamp)), emissive, bounce == 0u);
                radiance += throughput * em_c;
            }

            let v = -rd;
            let ndotv = max(dot(n, v), 0.001);

            // ================================================================
            // Branch A: Dielectric Refractive Glass (`ClearcoatGlass` / transmission > 0.2)
            // ================================================================
            if (transmission > 0.2) {
                let eta = select(ior, 1.0 / ior, front_face);
                let f0_s = pow((1.0 - ior) / (1.0 + ior), 2.0);

                let onb = build_onb(n);
                var h_world = n;
                if (roughness > 0.025) {
                    let v_local = vec3<f32>(dot(v, onb[0]), dot(v, onb[1]), max(dot(v, onb[2]), 0.001));
                    let h_local = sample_ggx_vndf(v_local, roughness * roughness, rand2(&rng));
                    h_world = normalize(onb * h_local);
                }
                let cos_i = clamp(dot(v, h_world), 0.0, 1.0);
                let f_refl = f0_s + (1.0 - f0_s) * pow(1.0 - cos_i, 5.0);
                let refr_dir = refract(-v, h_world, eta);
                let is_tir = dot(refr_dir, refr_dir) < 1e-5;

                // Direct specular highlight glint on front glass surface using importance-weighted NEE
                if (front_face && light_count > 0u) {
                    let pick = pick_important_light(hit_p, n, ng, light_count, &rng);
                    let lt = light_buf.lights[pick.idx];
                    let lkind = u32(lt.pos_type.w + 0.5);
                    let ies_slot = i32(round(lt.phys_params.z));
                    var l_dir = vec3<f32>(0.0);
                    var l_dist = 1e5;
                    var l_rad = vec3<f32>(0.0);
                    if (lkind == 0u) {
                        l_dir = normalize(-lt.dir_range.xyz);
                        l_rad = lt.color_int.rgb * lt.color_int.w;
                    } else if (lkind == 3u) {
                        let r2 = rand2(&rng) * 2.0 - vec2<f32>(1.0);
                        let lp = lt.pos_type.xyz + lt.u_vec_p0.xyz * r2.x + lt.v_vec_p1.xyz * r2.y;
                        let to_l = lp - hit_p;
                        l_dist = max(length(to_l), 0.05);
                        l_dir = to_l / l_dist;
                        let l_cos = max(dot(-l_dir, normalize(lt.dir_range.xyz)), 0.0);
                        let area = lt.u_vec_p0.w * lt.v_vec_p1.w;
                        let rng_a = max(lt.dir_range.w, 2.0);
                        let sf = pow(clamp(1.0 - pow(l_dist / rng_a, 4.0), 0.0, 1.0), 2.0);
                        l_rad = lt.color_int.rgb * lt.color_int.w * area * l_cos * sf / (l_dist * l_dist + 0.18);
                    } else {
                        let to_l = lt.pos_type.xyz - hit_p;
                        l_dist = max(length(to_l), 0.03);
                        l_dir = to_l / l_dist;
                        let range = max(lt.dir_range.w, 0.5);
                        let falloff = pow(clamp(1.0 - pow(l_dist / range, 4.0), 0.0, 1.0), 2.0);
                        let l_rad_m = max(lt.phys_params.x, 0.015);
                        let floor_r2 = select(0.35, l_rad_m * l_rad_m, lt.phys_params.y > 0.5);
                        var att = falloff / (l_dist * l_dist + floor_r2);
                        if (lkind == 2u) {
                            let sdir = normalize(lt.dir_range.xyz);
                            let theta = dot(-l_dir, sdir);
                            let eps = max(lt.u_vec_p0.x - lt.u_vec_p0.y, 0.001);
                            let cone = clamp((theta - lt.u_vec_p0.y) / eps, 0.0, 1.0);
                            att *= cone * cone;
                            if (ies_slot >= 0) { att *= sample_ies_pt(ies_slot, theta); }
                        } else if (ies_slot >= 0) {
                            att *= sample_ies_pt(ies_slot, dot(-l_dir, vec3<f32>(0.0, -1.0, 0.0)));
                        }
                        l_rad = lt.color_int.rgb * lt.color_int.w * att;
                    }
                    let ndotl = dot(n, l_dir);
                    if (ndotl > 0.0 && max(l_rad.r, max(l_rad.g, l_rad.b)) > 0.001) {
                        let h_l = normalize(v + l_dir);
                        let a_g = max(roughness * roughness, 0.003);
                        let d_g = distribution_ggx(max(dot(n, h_l), 0.0), a_g);
                        let g_g = smith_g1(ndotv, a_g) * smith_g1(ndotl, a_g);
                        let f_g = fresnel_schlick(max(dot(v, h_l), 0.0), vec3<f32>(f0_s));
                        let spec_g = (d_g * g_g * f_g) / max(4.0 * ndotv * ndotl, 0.001);
                        let vis = trace_shadow_transmittance(hit_p + ng * EPS_RAY * 2.0, l_dir, l_dist - EPS_RAY * 4.0);
                        let contrib = min((spec_g * l_rad / pick.pdf) * ndotl * vis, vec3<f32>(firefly_clamp));
                        radiance += throughput * contrib;
                    }
                }

                prev_was_delta = true;
                if (is_tir || pcg_next(&rng) < f_refl) {
                    rd = reflect(-v, h_world);
                    ro = hit_p + ng * EPS_RAY * 2.0;
                } else {
                    rd = normalize(refr_dir);
                    ro = hit_p - ng * EPS_RAY * 3.0;
                    inside_medium = front_face;
                    if (inside_medium) {
                        let safe_c = clamp(albedo, vec3<f32>(0.02), vec3<f32>(0.999));
                        medium_absorb = -log(safe_c) / max(mat.coat_params.z, 0.02);
                    } else {
                        medium_absorb = vec3<f32>(0.0);
                    }
                }
                continue;
            }

            // ================================================================
            // Branch B: Opaque Metallic-Roughness + Clearcoat PBR Surface
            // ================================================================
            let ior_r = (ior - 1.0) / (ior + 1.0);
            let f0 = mix(vec3<f32>(ior_r * ior_r), albedo, metallic);
            let f_est = fresnel_schlick(ndotv, f0);
            let spec_w = clamp(max(max(f_est.r, f_est.g), f_est.b) + clearcoat * 0.25, 0.08, 0.96);
            let spec_prob = mix(spec_w, 1.0, metallic);

            // 1. M13 Zero-Array WRS Local Irradiance-Weighted Multi-Light Importance Sampling NEE
            if (light_count > 0u) {
                let pick = pick_important_light(hit_p, n, ng, light_count, &rng);
                let lt = light_buf.lights[pick.idx];
                let lkind = u32(lt.pos_type.w + 0.5);
                let ies_slot = i32(round(lt.phys_params.z));
                var l_dir = vec3<f32>(0.0);
                var l_dist = 1e5;
                var l_rad = vec3<f32>(0.0);

                if (lkind == 0u) {
                    let sun_base = normalize(-lt.dir_range.xyz);
                    let sun_onb = build_onb(sun_base);
                    let jr = rand2(&rng);
                    let ang_rad = clamp(lt.phys_params.x, 0.001, 0.25);
                    let disk_r = sqrt(jr.x) * ang_rad;
                    let ang = TAU * jr.y;
                    l_dir = normalize(sun_base + sun_onb[0] * (disk_r * cos(ang)) + sun_onb[1] * (disk_r * sin(ang)));
                    l_dist = 1e5;
                    l_rad = lt.color_int.rgb * lt.color_int.w;
                } else if (lkind == 3u) {
                    let r2 = rand2(&rng) * 2.0 - vec2<f32>(1.0);
                    let light_pt = lt.pos_type.xyz + lt.u_vec_p0.xyz * r2.x + lt.v_vec_p1.xyz * r2.y;
                    let to_l = light_pt - hit_p;
                    l_dist = max(length(to_l), 0.05);
                    l_dir = to_l / l_dist;
                    let light_n = normalize(lt.dir_range.xyz);
                    let cos_light = max(dot(-l_dir, light_n), 0.0);
                    if (cos_light > 0.001) {
                        let area = lt.u_vec_p0.w * lt.v_vec_p1.w;
                        let rng_a = max(lt.dir_range.w, 2.0);
                        let sf = pow(clamp(1.0 - pow(l_dist / rng_a, 4.0), 0.0, 1.0), 2.0);
                        l_rad = lt.color_int.rgb * lt.color_int.w * (area * cos_light * sf) / (l_dist * l_dist + 0.18);
                    }
                } else {
                    let to_center = lt.pos_type.xyz - hit_p;
                    let center_dist = max(length(to_center), 0.03);
                    let center_dir = to_center / center_dist;
                    let l_rad_m = max(lt.phys_params.x, 0.015);
                    let use_phys = lt.phys_params.y > 0.5;
                    var light_pt = lt.pos_type.xyz;
                    if (use_phys && l_rad_m > 0.018 && center_dist > l_rad_m * 1.5) {
                        let l_onb = build_onb(center_dir);
                        let jr = rand2(&rng);
                        let dr = sqrt(jr.x) * l_rad_m;
                        let ang = TAU * jr.y;
                        light_pt += l_onb[0] * (dr * cos(ang)) + l_onb[1] * (dr * sin(ang));
                    }
                    let to_l = light_pt - hit_p;
                    l_dist = max(length(to_l), 0.03);
                    l_dir = to_l / l_dist;
                    let range = max(lt.dir_range.w, 0.5);
                    let falloff = pow(clamp(1.0 - pow(center_dist / range, 4.0), 0.0, 1.0), 2.0);
                    let floor_r2 = select(0.35, l_rad_m * l_rad_m, use_phys);
                    var atten = falloff / (center_dist * center_dist + floor_r2);
                    if (lkind == 2u) {
                        let spot_dir = normalize(lt.dir_range.xyz);
                        let theta = dot(-l_dir, spot_dir);
                        let eps = max(lt.u_vec_p0.x - lt.u_vec_p0.y, 0.001);
                        let cone = clamp((theta - lt.u_vec_p0.y) / eps, 0.0, 1.0);
                        atten *= cone * cone;
                        if (ies_slot >= 0) {
                            atten *= sample_ies_pt(ies_slot, theta);
                        }
                    } else if (ies_slot >= 0) {
                        atten *= sample_ies_pt(ies_slot, dot(-l_dir, vec3<f32>(0.0, -1.0, 0.0)));
                    }
                    l_rad = lt.color_int.rgb * lt.color_int.w * atten;
                }

                let ndotl = dot(n, l_dir);
                if (ndotl > 0.0 && max(l_rad.r, max(l_rad.g, l_rad.b)) > 0.0001) {
                    let brdf = eval_cook_torrance(n, v, l_dir, albedo, roughness, metallic, f0, clearcoat, cc_rough);
                    let vis = trace_shadow_transmittance(hit_p + ng * EPS_RAY * 2.0, l_dir, l_dist - EPS_RAY * 4.0);
                    var direct = (brdf * l_rad / pick.pdf) * vis;
                    if (bounce > 0u) {
                        direct = min(direct, vec3<f32>(firefly_clamp));
                    }
                    radiance += throughput * direct;
                }
            }

            // 2. M13 Primary-Bounce HDRI / Sky Environment Importance Sampling + Veach Balance-Heuristic MIS
            // (Unbiased: bounce 0 pairs with bounce 1 BSDF MIS; bounce >= 1 relies on BSDF sky hits at weight 1.0)
            let is_mirror_like = metallic > 0.85 && roughness < 0.06;
            if (bounce == 0u && use_env_mis && !is_mirror_like) {
                let env_s = sample_env_importance(rand2(&rng));
                let env_dir = env_s.xyz;
                let p_env = env_s.w;
                if (dot(n, env_dir) > 0.001 && dot(ng, env_dir) > 0.0 && p_env > 1e-5) {
                    let p_bsdf = eval_bsdf_pdf(n, v, env_dir, roughness, spec_prob);
                    let w_mis = p_env / max(p_env + p_bsdf, 1e-6);
                    let vis = trace_shadow_transmittance(hit_p + ng * EPS_RAY * 2.0, env_dir, 1e5);
                    if (max(vis.r, max(vis.g, vis.b)) > 0.001) {
                        let brdf = eval_cook_torrance(n, v, env_dir, albedo, roughness, metallic, f0, clearcoat, cc_rough);
                        let env_col = min(eval_sky(env_dir), vec3<f32>(firefly_clamp));
                        radiance += throughput * brdf * env_col * vis * (w_mis / p_env);
                    }
                }
            }

            // 3. Indirect Bounce Sampling (VNDF GGX Specular / Clearcoat vs Cosine Diffuse)
            let onb = build_onb(n);
            let v_local = vec3<f32>(dot(v, onb[0]), dot(v, onb[1]), max(dot(v, onb[2]), 0.001));

            if (pcg_next(&rng) < spec_prob) {
                let use_cc = clearcoat > 0.05 && pcg_next(&rng) < (clearcoat * 0.35);
                let eff_r = select(roughness, cc_rough, use_cc);
                let alpha = max(eff_r * eff_r, 0.004);
                let h_local = sample_ggx_vndf(v_local, alpha, rand2(&rng));
                let l_local = reflect(-v_local, h_local);
                if (l_local.z <= 0.001) {
                    break;
                }
                let l_world = normalize(onb * l_local);
                let vdoth = max(dot(v_local, h_local), 0.001);
                let f_l = select(fresnel_schlick(vdoth, f0), fresnel_schlick(vdoth, vec3<f32>(0.04)) * clearcoat, use_cc);
                let g2 = smith_g1(l_local.z, alpha);
                throughput *= (f_l * g2) / max(spec_prob, 0.05);
                prev_bsdf_pdf = eval_bsdf_pdf(n, v, l_world, roughness, spec_prob);
                prev_was_delta = is_mirror_like;
                rd = l_world;
            } else {
                let l_local = sample_cosine_hemisphere(rand2(&rng));
                let l_world = normalize(onb * l_local);
                let kd = (vec3<f32>(1.0) - f_est) * (1.0 - metallic);
                throughput *= (kd * albedo) / max(1.0 - spec_prob, 0.05);
                prev_bsdf_pdf = eval_bsdf_pdf(n, v, l_world, roughness, spec_prob);
                prev_was_delta = is_mirror_like;
                rd = l_world;
            }

            ro = hit_p + ng * EPS_RAY * 2.0;

            // Clamp extreme indirect throughput & Russian Roulette from bounce 3+
            throughput = min(throughput, vec3<f32>(firefly_clamp));
            if (bounce >= 2u) {
                let p_survive = clamp(max(throughput.r, max(throughput.g, throughput.b)), 0.08, 0.95);
                if (pcg_next(&rng) > p_survive) {
                    break;
                }
                throughput /= p_survive;
            }
        }

        let safe_rad = select(vec3<f32>(0.0), clamp(radiance, vec3<f32>(0.0), vec3<f32>(64.0)), all(radiance == radiance));
        let luma = dot(safe_rad, vec3<f32>(0.2126, 0.7152, 0.0722));
        rad_sum += safe_rad;
        luma_sum += luma;
        luma_sq_sum += luma * luma;
    }

    let n_chunk = f32(spp_chunk);
    if (sample_offset == 0u) {
        accum_buf[pix_idx] = vec4<f32>(rad_sum, first_roughness);
        albedo_aov[pix_idx] = vec4<f32>(first_albedo, first_is_specular);
        nrm_depth_aov[pix_idx] = vec4<f32>(first_nrm, first_depth);
        motion_obj_aov[pix_idx] = vec4<f32>(first_mv.x, first_mv.y, f32(first_obj_id), first_roughness);
        moments_buf[pix_idx] = vec4<f32>(luma_sum, luma_sq_sum, n_chunk, first_roughness);
    } else {
        let prev = accum_buf[pix_idx];
        accum_buf[pix_idx] = vec4<f32>(prev.rgb + rad_sum, prev.a);
        moments_buf[pix_idx] = vec4<f32>(
            prev_moments.x + luma_sum,
            prev_moments.y + luma_sq_sum,
            prev_moments.z + n_chunk,
            prev_moments.w,
        );
    }
}
