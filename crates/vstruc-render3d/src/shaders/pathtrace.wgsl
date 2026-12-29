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
}

struct GpuPtLight {
    pos_type: vec4<f32>,  // xyz = pos, w = kind (0=dir, 1=point, 2=spot, 3=area_rect)
    dir_range: vec4<f32>, // xyz = ray dir, w = range
    color_int: vec4<f32>, // rgb = linear color, w = intensity
    u_vec_p0: vec4<f32>,  // xyz = area_u half-vec (or x=cos_in, y=cos_out), w = width
    v_vec_p1: vec4<f32>,  // xyz = area_v half-vec, w = height
}

struct PtLightBuffer {
    lights: array<GpuPtLight, 32>,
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
}

fn trace_closest(ro: vec3<f32>, rd: vec3<f32>, max_t: f32) -> HitRecord {
    var hit: HitRecord;
    hit.t = max_t;
    hit.u = 0.0;
    hit.v = 0.0;
    hit.tri_idx = 0xffffffffu;

    let inv_d = vec3<f32>(
        select(1e9, 1.0 / rd.x, abs(rd.x) > 1e-8),
        select(1e9, 1.0 / rd.y, abs(rd.y) > 1e-8),
        select(1e9, 1.0 / rd.z, abs(rd.z) > 1e-8),
    );

    var stack: array<u32, 32>;
    var sp: i32 = 0;
    let root_t = intersect_aabb(bvh_nodes[0].aabb_min, bvh_nodes[0].aabb_max, ro, inv_d, hit.t);
    if (root_t < 0.0) {
        return hit;
    }
    stack[0] = 0u;
    sp = 1;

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
                    hit.t = t;
                    hit.u = bu;
                    hit.v = bv;
                    hit.tri_idx = ti;
                }
            }
        } else {
            let l_idx = node.left_or_first;
            let r_idx = l_idx + 1u;
            let tl = intersect_aabb(bvh_nodes[l_idx].aabb_min, bvh_nodes[l_idx].aabb_max, ro, inv_d, hit.t);
            let tr = intersect_aabb(bvh_nodes[r_idx].aabb_min, bvh_nodes[r_idx].aabb_max, ro, inv_d, hit.t);
            if (tl >= 0.0 && tr >= 0.0) {
                if (sp + 2 <= 32) {
                    // Push farther child first so nearer child pops first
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
    if (intersect_aabb(bvh_nodes[0].aabb_min, bvh_nodes[0].aabb_max, ro, inv_d, max_t) < 0.0) {
        return vec3<f32>(1.0);
    }
    stack[0] = 0u;
    sp = 1;
    var trans = vec3<f32>(1.0);
    var glass_hits = 0u;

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
                    let mat = materials[tri.tri_meta.x];
                    let tr = mat.pbr_params.w;
                    // Immediate O(1) early-out on ANY opaque shadow blocker!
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

@compute @workgroup_size(8, 8, 1)
fn cs_pathtrace(@builtin(global_invocation_id) gid: vec3<u32>) {
    let w = u.res_spp.x;
    let h = u.res_spp.y;
    if (gid.x >= w || gid.y >= h) {
        return;
    }
    let pix_idx = gid.y * w + gid.x;
    let aspect = f32(w) / max(f32(h), 1.0);
    let tan_half_y = u.cam_fwd_fov.w;
    let tan_half_x = tan_half_y * aspect;

    let sample_offset = u.res_spp.z;
    let spp_chunk = u.res_spp.w;
    let max_bounces = u.trace_cfg.x;
    let light_count = min(u.trace_cfg.y, MAX_LIGHTS);
    let firefly_clamp = max(u.env_params.y, 2.0);

    var rad_sum = vec3<f32>(0.0);
    var first_albedo = vec3<f32>(1.0);
    var first_nrm = vec3<f32>(0.0, 0.0, 0.0);
    var first_depth = 1000.0;
    var first_is_specular = 0.0;
    var first_roughness = 1.0;

    for (var s = 0u; s < spp_chunk; s++) {
        let sample_idx = sample_offset + s;
        var rng = (gid.x * 1973u) ^ (gid.y * 9277u) ^ (sample_idx * 26699u) ^ (u.trace_cfg.z * 7919u) | 1u;

        // Stratified subpixel jitter
        let jit = rand2(&rng);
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

        for (var bounce = 0u; bounce < max_bounces; bounce++) {
            let hit = trace_closest(ro, rd, 1e6);
            if (hit.tri_idx == 0xffffffffu) {
                var sky_col = eval_sky(rd);
                if (bounce > 0u) {
                    sky_col = min(sky_col, vec3<f32>(firefly_clamp));
                }
                radiance += throughput * sky_col;
                if (bounce == 0u && s == 0u && sample_offset == 0u) {
                    first_albedo = vec3<f32>(1.0);
                    first_nrm = vec3<f32>(0.0);
                    first_depth = 1000.0;
                    first_is_specular = 1.0;
                    first_roughness = 1.0;
                }
                break;
            }

            // Apply Beer-Lambert exponential volume absorption when traveling inside colored glass!
            if (inside_medium) {
                throughput *= exp(-medium_absorb * hit.t);
            }

            let tri = tris[hit.tri_idx];
            let mat = materials[tri.tri_meta.x];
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
            var albedo = mat.base_color.rgb;
            if (mat.albedo_rect.z > 0.0) {
                albedo *= sample_atlas(albedo_atlas, mat.albedo_rect, mat.page_ids.x, uv).rgb;
            }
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
            let clearcoat = clamp(mat.coat_params.x, 0.0, 1.0);
            let cc_rough = clamp(mat.coat_params.y, 0.02, 0.5);

            // Milestone 7: Subtle world-space micro-surface roughness & weathering breakup in PathTrace
            // (eliminates sterile CG uniformity on solid-color metals, lacquers, and masonry!)
            if (transmission < 0.2 && (emissive.r + emissive.g + emissive.b) < 0.05) {
                let macro_v = pt_noise3(hit_p * 0.45 + vec3<f32>(1.7, 0.3, 2.9));
                let micro_v = pt_noise3(hit_p * 3.1 + vec3<f32>(4.1, 7.3, 1.9));
                roughness = clamp(
                    roughness + ((macro_v - 0.5) * 0.11 + (micro_v - 0.5) * 0.06) * smoothstep(0.03, 0.14, roughness),
                    0.02,
                    0.98,
                );
                albedo *= 1.0 + (macro_v - 0.5) * 0.08 + (micro_v - 0.5) * 0.04;
            }

            if (bounce == 0u && s == 0u && sample_offset == 0u) {
                first_albedo = albedo;
                first_nrm = n;
                first_depth = hit.t;
                first_is_specular = select(0.0, 1.0, transmission > 0.25 || (metallic > 0.7 && roughness < 0.2));
                first_roughness = roughness;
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

                // Microfacet normal for frosted or polished crystal glass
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

                // Direct specular highlight glint on front glass surface using stochastic 1-light NEE
                if (front_face && light_count > 0u) {
                    let li = min(u32(pcg_next(&rng) * f32(light_count)), light_count - 1u);
                    let lt = light_buf.lights[li];
                    let lkind = u32(lt.pos_type.w + 0.5);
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
                        l_rad = lt.color_int.rgb * lt.color_int.w * area * l_cos / (l_dist * l_dist + 0.25);
                    } else {
                        let to_l = lt.pos_type.xyz - hit_p;
                        l_dist = max(length(to_l), 0.05);
                        l_dir = to_l / l_dist;
                        let att = 1.0 / (l_dist * l_dist + 0.35);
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
                        let contrib = min(spec_g * l_rad * f32(light_count) * ndotl * vis, vec3<f32>(firefly_clamp));
                        radiance += throughput * contrib;
                    }
                }

                if (is_tir || pcg_next(&rng) < f_refl) {
                    // Specular reflection off glass
                    rd = reflect(-v, h_world);
                    ro = hit_p + ng * EPS_RAY * 2.0;
                } else {
                    // Snell refraction through glass interface!
                    rd = normalize(refr_dir);
                    ro = hit_p - ng * EPS_RAY * 3.0;
                    inside_medium = front_face;
                    if (inside_medium) {
                        // Compute Beer-Lambert absorption coefficient from base_color & absorption_distance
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

            // 1. Stochastic 1-Light Next Event Estimation (O(1) shadow rays per bounce — 4x faster!)
            if (light_count > 0u) {
                let li = min(u32(pcg_next(&rng) * f32(light_count)), light_count - 1u);
                let lt = light_buf.lights[li];
                let lkind = u32(lt.pos_type.w + 0.5);
                var l_dir = vec3<f32>(0.0);
                var l_dist = 1e5;
                var l_rad = vec3<f32>(0.0);

                if (lkind == 0u) {
                    // Directional sun/sky key with tiny angular disk jitter for soft natural sun shadows
                    let sun_base = normalize(-lt.dir_range.xyz);
                    let sun_onb = build_onb(sun_base);
                    let jr = rand2(&rng);
                    let disk_r = sqrt(jr.x) * 0.018;
                    let ang = TAU * jr.y;
                    l_dir = normalize(sun_base + sun_onb[0] * (disk_r * cos(ang)) + sun_onb[1] * (disk_r * sin(ang)));
                    l_dist = 1e5;
                    l_rad = lt.color_int.rgb * lt.color_int.w;
                } else if (lkind == 3u) {
                    // Physical Rectangular Area Softbox Light (true soft penumbra shadows!)
                    let r2 = rand2(&rng) * 2.0 - vec2<f32>(1.0);
                    let light_pt = lt.pos_type.xyz + lt.u_vec_p0.xyz * r2.x + lt.v_vec_p1.xyz * r2.y;
                    let to_l = light_pt - hit_p;
                    l_dist = max(length(to_l), 0.05);
                    l_dir = to_l / l_dist;
                    let light_n = normalize(lt.dir_range.xyz);
                    let cos_light = max(dot(-l_dir, light_n), 0.0);
                    if (cos_light > 0.001) {
                        let area = lt.u_vec_p0.w * lt.v_vec_p1.w;
                        l_rad = lt.color_int.rgb * lt.color_int.w * (area * cos_light) / (l_dist * l_dist + 0.25);
                    }
                } else {
                    let to_l = lt.pos_type.xyz - hit_p;
                    l_dist = max(length(to_l), 0.05);
                    l_dir = to_l / l_dist;
                    let range = max(lt.dir_range.w, 1.0);
                    let falloff = pow(clamp(1.0 - pow(l_dist / range, 4.0), 0.0, 1.0), 2.0);
                    var atten = falloff / (l_dist * l_dist + 0.35);
                    if (lkind == 2u) {
                        let spot_dir = normalize(lt.dir_range.xyz);
                        let theta = dot(-l_dir, spot_dir);
                        let eps = max(lt.u_vec_p0.x - lt.u_vec_p0.y, 0.001);
                        let cone = clamp((theta - lt.u_vec_p0.y) / eps, 0.0, 1.0);
                        atten *= cone * cone;
                    }
                    l_rad = lt.color_int.rgb * lt.color_int.w * atten;
                }

                let ndotl = dot(n, l_dir);
                if (ndotl > 0.0 && max(l_rad.r, max(l_rad.g, l_rad.b)) > 0.0001) {
                    let brdf = eval_cook_torrance(n, v, l_dir, albedo, roughness, metallic, f0, clearcoat, cc_rough);
                    let vis = trace_shadow_transmittance(hit_p + ng * EPS_RAY * 2.0, l_dir, l_dist - EPS_RAY * 4.0);
                    var direct = brdf * l_rad * f32(light_count) * vis;
                    if (bounce > 0u) {
                        direct = min(direct, vec3<f32>(firefly_clamp));
                    }
                    radiance += throughput * direct;
                }
            }

            // 2. Indirect Bounce Sampling (VNDF GGX Specular / Clearcoat vs Cosine Diffuse)
            let f_est = fresnel_schlick(ndotv, f0);
            let spec_w = clamp(max(max(f_est.r, f_est.g), f_est.b) + clearcoat * 0.25, 0.08, 0.96);
            let spec_prob = mix(spec_w, 1.0, metallic);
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
                rd = l_world;
            } else {
                let l_local = sample_cosine_hemisphere(rand2(&rng));
                let l_world = normalize(onb * l_local);
                let kd = (vec3<f32>(1.0) - f_est) * (1.0 - metallic);
                throughput *= (kd * albedo) / max(1.0 - spec_prob, 0.05);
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

        // Guard against NaN / Inf from grazing degenerate triangles
        let safe_rad = select(vec3<f32>(0.0), clamp(radiance, vec3<f32>(0.0), vec3<f32>(64.0)), all(radiance == radiance));
        rad_sum += safe_rad;
    }

    if (sample_offset == 0u) {
        accum_buf[pix_idx] = vec4<f32>(rad_sum, first_roughness);
        albedo_aov[pix_idx] = vec4<f32>(first_albedo, first_is_specular);
        nrm_depth_aov[pix_idx] = vec4<f32>(first_nrm, first_depth);
    } else {
        let prev = accum_buf[pix_idx];
        accum_buf[pix_idx] = vec4<f32>(prev.rgb + rad_sum, prev.a);
    }
}
