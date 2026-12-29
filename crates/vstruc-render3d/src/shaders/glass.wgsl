// Milestone 7: Forward Refractive Wet Glass & Raindrop Shader for `raster_pbr`.
// Runs after opaque PBR + GTAO + SSR + SSGI + Volumetrics, reading the resolved scene HDR
// buffer for physically plausible Screen-Space Refraction, Beer-Lambert absorption, Fresnel IBL
// reflections, direct GGX specular from all 32 lights, and animated clinging/sliding glass raindrops!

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
    shadow_params: vec4<f32>,
    extra_params: vec4<f32>,      // x = rain_ripples, y = starfield, z = aurora, w = lightning
    extra_params2: vec4<f32>,     // x = rain_intensity, y = screen_w, z = screen_h, w = micro_detail_strength
    wind_params: vec4<f32>,
    flow_params: vec4<f32>,
}

struct LightGpu {
    pos_type: vec4<f32>,
    dir_range: vec4<f32>,
    color_int: vec4<f32>,
    spot_params: vec4<f32>,
    area_u: vec4<f32>,
    area_v: vec4<f32>,
}

struct LightBuffer {
    lights: array<LightGpu, 32>,
}

struct ShadowDataUniform {
    csm_vps: array<mat4x4<f32>, 3>,
    csm_splits: vec4<f32>,
    csm_texel_world: vec4<f32>,
    local_vps: array<mat4x4<f32>, 8>,
    local_params: array<vec4<f32>, 8>,
    point_pos_near: array<vec4<f32>, 4>,
    point_far_rad: array<vec4<f32>, 4>,
    counts: vec4<f32>,
    cam_fwd_pad: vec4<f32>,
}

struct IesLutBuffer {
    profiles: array<array<vec4<f32>, 16>, 8>,
}

struct GpuInstanceData {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
}

struct ObjectUniform {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    flags: vec4<u32>,
    wind_sway: vec4<f32>,
}

struct MaterialUniform {
    base_color: vec4<f32>,
    emissive_uv: vec4<f32>,
    pbr_params: vec4<f32>,      // x = roughness, y = metallic, z = alpha_cutoff, w = ior
    shading_params: vec4<f32>,  // x = shading_model, y = clearcoat, z = clearcoat_roughness, w = transmission
    layer_macro: vec4<f32>,
    layer_micro: vec4<f32>,
    layer_wear: vec4<f32>,
    layer_wear_col: vec4<f32>,
    layer_dirt: vec4<f32>,
    layer_dirt_col: vec4<f32>,
    layer_wet: vec4<f32>,
    layer_wet_extra: vec4<f32>,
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
@group(0) @binding(6) var bg_hdr_tex: texture_2d<f32>;
@group(0) @binding(7) var scene_depth_tex: texture_2d<f32>;
@group(0) @binding(8) var lin_sampler: sampler;
@group(0) @binding(9) var dir_csm_map: texture_depth_2d_array;
@group(0) @binding(10) var local_shadow_map: texture_depth_2d_array;
@group(0) @binding(11) var point_shadow_map: texture_depth_2d_array;
@group(0) @binding(12) var shadow_sampler: sampler_comparison;
@group(0) @binding(13) var<uniform> shadow_data: ShadowDataUniform;
@group(0) @binding(14) var<uniform> ies_luts: IesLutBuffer;

@group(1) @binding(0) var<uniform> obj: ObjectUniform;
@group(1) @binding(1) var<storage, read> joint_mats: array<mat4x4<f32>>;
@group(1) @binding(2) var<storage, read> morph_deltas: array<MorphDelta>;
@group(1) @binding(3) var<storage, read> morph_weights: array<f32>;
@group(1) @binding(4) var<storage, read> instance_mats: array<GpuInstanceData>;

@group(2) @binding(0) var<uniform> mat: MaterialUniform;
@group(2) @binding(1) var albedo_tex: texture_2d<f32>;
@group(2) @binding(2) var normal_tex: texture_2d<f32>;
@group(2) @binding(3) var orm_tex: texture_2d<f32>;
@group(2) @binding(4) var emissive_tex: texture_2d<f32>;
@group(2) @binding(5) var mat_sampler: sampler;

struct VertexIn {
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) joints: vec4<u32>,
    @location(5) weights: vec4<f32>,
    @location(6) color: vec4<f32>,
}

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) v_color: vec4<f32>,
}

@vertex
fn vs_main(in: VertexIn) -> VsOut {
    var model_m = obj.model;
    var normal_m = obj.normal_mat;
    if ((obj.flags.y & 2u) != 0u) {
        let inst = instance_mats[obj.flags.x + in.instance_index];
        model_m = inst.model;
        normal_m = inst.normal_mat;
    }
    let world_pos4 = model_m * vec4<f32>(in.position, 1.0);
    let world_nrm = normalize((normal_m * vec4<f32>(in.normal, 0.0)).xyz);
    let world_tan = normalize((model_m * vec4<f32>(in.tangent.xyz, 0.0)).xyz);

    var out: VsOut;
    out.clip_pos = frame.view_proj * world_pos4;
    out.world_pos = world_pos4.xyz;
    out.world_normal = world_nrm;
    out.world_tangent = vec4<f32>(world_tan, in.tangent.w);
    out.uv = in.uv;
    out.v_color = in.color;
    return out;
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<f32>(dot(p, vec2<f32>(127.1, 311.7)), dot(p, vec2<f32>(269.5, 183.3)));
    return fract(sin(q) * 43758.5453);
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

fn sample_ies_glass(ies_slot: i32, cos_theta: f32) -> f32 {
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

fn sample_glass_shadow(slot: i32, world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    if (slot == 0 && shadow_data.counts.x > 0.5) {
        let view_z = max(dot(world_pos - frame.camera_pos.xyz, shadow_data.cam_fwd_pad.xyz), 0.0);
        let n_casc = i32(clamp(shadow_data.csm_splits.w, 1.0, 3.0));
        var c = n_casc - 1;
        if (view_z < shadow_data.csm_splits.x) { c = 0; }
        else if (n_casc >= 2 && view_z < shadow_data.csm_splits.y) { c = 1; }
        let clip = shadow_data.csm_vps[u32(c)] * vec4<f32>(world_pos + normal * 0.02, 1.0);
        let proj = clip.xyz / max(clip.w, 1e-5);
        let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
        let in_b = uv.x >= 0.002 && uv.x <= 0.998 && uv.y >= 0.002 && uv.y <= 0.998 && proj.z >= 0.0 && proj.z <= 1.0;
        let vis = textureSampleCompareLevel(dir_csm_map, shadow_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), c, clamp(proj.z - 0.0015, 0.0, 1.0));
        return select(1.0, vis, in_b);
    }
    if (slot >= 1 && slot <= 8) {
        let lidx = slot - 1;
        let clip = shadow_data.local_vps[u32(lidx)] * vec4<f32>(world_pos + normal * 0.02, 1.0);
        let proj = clip.xyz / max(clip.w, 1e-5);
        let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
        let in_b = uv.x >= 0.002 && uv.x <= 0.998 && uv.y >= 0.002 && uv.y <= 0.998 && proj.z >= 0.0 && proj.z <= 1.0;
        let vis = textureSampleCompareLevel(local_shadow_map, shadow_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), lidx, clamp(proj.z - 0.0015, 0.0, 1.0));
        return select(1.0, vis, in_b);
    }
    if (slot >= 100 && slot < 104) {
        let ps = slot - 100;
        let pn = shadow_data.point_pos_near[u32(ps)];
        let fr = shadow_data.point_far_rad[u32(ps)];
        if (fr.w < 0.5) { return 1.0; }
        let v = (world_pos + normal * 0.02) - pn.xyz;
        let av = abs(v);
        var face = 0; var xv = 0.0; var yv = 0.0; var zv = 0.0;
        if (av.x >= av.y && av.x >= av.z) {
            if (v.x >= 0.0) { face = 0; xv = v.z; yv = v.y; zv = v.x; }
            else { face = 1; xv = -v.z; yv = v.y; zv = -v.x; }
        } else if (av.y >= av.x && av.y >= av.z) {
            if (v.y >= 0.0) { face = 2; xv = v.x; yv = v.z; zv = v.y; }
            else { face = 3; xv = v.x; yv = -v.z; zv = -v.y; }
        } else {
            if (v.z >= 0.0) { face = 4; xv = -v.x; yv = v.y; zv = v.z; }
            else { face = 5; xv = v.x; yv = v.y; zv = -v.z; }
        }
        if (zv <= pn.w || zv >= fr.x) { return 1.0; }
        let uv = vec2<f32>((xv / zv) * 0.5 + 0.5, 0.5 - (yv / zv) * 0.5);
        let depth = (fr.x / (fr.x - pn.w)) * (1.0 - pn.w / zv) - 0.0016;
        return textureSampleCompareLevel(point_shadow_map, shadow_sampler, clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999)), ps * 6 + face, clamp(depth, 0.0, 1.0));
    }
    return 1.0;
}

fn project_world_to_uv(wp: vec3<f32>) -> vec2<f32> {
    let clip = frame.view_proj * vec4<f32>(wp, 1.0);
    let ndc = clip.xyz / max(clip.w, 1e-5);
    return vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
}

fn world_pos_from_screen_depth(uv: vec2<f32>, d: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let wp = frame.inv_view_proj * ndc;
    return wp.xyz / max(wp.w, 1e-6);
}

// Animated sliding + clinging raindrop normal perturbation on glass panes!
fn eval_glass_raindrops(p2: vec2<f32>, t: f32) -> vec3<f32> {
    // 1. Sliding larger gravity drops in elongated cells
    let grid = p2 * vec2<f32>(11.0, 4.5);
    let cell = floor(grid);
    let f = fract(grid) - vec2<f32>(0.5);
    let rnd = hash22(cell);
    let phase = fract(t * (0.14 + rnd.x * 0.16) + rnd.y * 6.28);
    let y_drop = 0.38 - phase * 0.76;
    let x_drop = (rnd.x - 0.5) * 0.48 + sin(phase * 14.0 + rnd.y * 9.0) * 0.08;
    let d = vec2<f32>((f.x - x_drop) * 1.0, (f.y - y_drop) * 2.4);
    let r2 = dot(d, d);
    let drop_mask = smoothstep(0.055, 0.008, r2);
    var n_off = d * (-drop_mask * 3.4);

    // 2. Fine clinging micro-beads (rain condensation)
    let g2 = p2 * 28.0;
    let c2 = floor(g2);
    let f2 = fract(g2) - vec2<f32>(0.5);
    let r2_rnd = hash22(c2 + vec2<f32>(17.3, 9.1));
    let bead_pos = (r2_rnd - vec2<f32>(0.5)) * 0.58;
    let bd = f2 - bead_pos;
    let b_mask = smoothstep(0.048, 0.006, dot(bd, bd)) * step(0.45, r2_rnd.x);
    n_off += bd * (-b_mask * 2.0);

    let wet_trail = clamp(drop_mask + b_mask * 0.65, 0.0, 1.0);
    return vec3<f32>(n_off.x, n_off.y, wet_trail);
}

@fragment
fn fs_glass(in: VsOut, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let screen_sz = max(frame.extra_params2.yz, vec2<f32>(1.0));
    let screen_uv = clamp(in.clip_pos.xy / screen_sz, vec2<f32>(0.001), vec2<f32>(0.999));

    // Exact manual depth test against resolved opaque scene depth
    let max_c = vec2<i32>(i32(screen_sz.x) - 1, i32(screen_sz.y) - 1);
    let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), max_c);
    let scene_d = textureLoad(scene_depth_tex, px, 0).r;
    if (in.clip_pos.z > scene_d + 0.00015) {
        discard;
    }

    let uv = in.uv * mat.emissive_uv.w;
    let albedo = textureSample(albedo_tex, mat_sampler, uv).rgb * mat.base_color.rgb;
    let orm = textureSample(orm_tex, mat_sampler, uv);
    var roughness = clamp(orm.g * mat.pbr_params.x, 0.02, 0.65);

    var ng = normalize(in.world_normal);
    if (!is_front) {
        ng = -ng;
    }
    let t_raw = in.world_tangent.xyz;
    let t = normalize(t_raw - ng * dot(ng, t_raw));
    let b = cross(ng, t) * in.world_tangent.w;
    let n_map = textureSample(normal_tex, mat_sampler, uv).xyz * 2.0 - vec3<f32>(1.0);
    var n = normalize(t * n_map.x + b * n_map.y + ng * max(n_map.z, 0.001));

    // M11: Subtle architectural glass edge dust/grime & micro-haze near frames and cavities
    let edge_uv = min(min(fract(in.uv.x), 1.0 - fract(in.uv.x)), min(fract(in.uv.y), 1.0 - fract(in.uv.y)));
    let frame_edge = 1.0 - smoothstep(0.0, 0.14, edge_uv);
    let glass_grime = clamp((frame_edge * 0.6 + in.v_color.g * mat.layer_wear_col.w) * mat.layer_dirt.x, 0.0, 0.65);
    if (glass_grime > 0.005) {
        roughness = clamp(mix(roughness, max(roughness, mat.layer_dirt_col.w), glass_grime), 0.02, 0.65);
    }

    // Animated raindrops clinging/sliding on wet glass in rainy scenes (respecting M11 rain_exposure & wetness)!
    let rain_exp = clamp(mat.layer_wet.y * in.v_color.b, 0.0, 1.0);
    let rain_int = clamp(max(mat.layer_wet.x, frame.extra_params2.x * rain_exp), 0.0, 1.0);
    let cam_dist = length(frame.camera_pos.xyz - in.world_pos);
    var drop_wet = 0.0;
    if (rain_int > 0.02 && cam_dist < 26.0) {
        let fade = (1.0 - smoothstep(10.0, 26.0, cam_dist)) * rain_int;
        let proj_p = select(
            vec2<f32>(in.world_pos.x + in.world_pos.z, in.world_pos.y),
            in.world_pos.xz,
            abs(ng.y) > 0.72,
        );
        let dr = eval_glass_raindrops(proj_p, frame.camera_pos.w);
        let tang_u = normalize(select(vec3<f32>(ng.z, 0.0, -ng.x), vec3<f32>(1.0, 0.0, 0.0), abs(ng.y) > 0.72));
        let tang_v = normalize(cross(ng, tang_u));
        n = normalize(n + (tang_u * dr.x + tang_v * dr.y) * (0.18 * fade));
        drop_wet = dr.z * fade;
        roughness = mix(roughness, 0.025, drop_wet * 0.8);
    }

    let v = normalize(frame.camera_pos.xyz - in.world_pos);
    let ndotv = max(dot(n, v), 0.001);
    let ior = max(mat.pbr_params.w, 1.05);
    let f0_scalar = pow((ior - 1.0) / (ior + 1.0), 2.0);
    let f0 = vec3<f32>(max(f0_scalar, 0.04));
    let fresnel = fresnel_schlick(ndotv, f0);

    // M12: True 3D Snell-Projected Screen-Space Refraction (camera-orientation invariant!)
    // Projects refracted rays `refract(-v, n, 1/ior)` at physical depth-aware optical thickness
    // through `frame.view_proj` so curved glass & windows refract accurately from EVERY camera yaw/pitch!
    var bg_dist = 0.45;
    if (scene_d < 0.9998) {
        let bg_wp = world_pos_from_screen_depth(screen_uv, scene_d);
        bg_dist = clamp(length(bg_wp - in.world_pos), 0.04, 1.8);
    }
    let optical_thickness = clamp(bg_dist * 0.55, 0.06, 0.65);
    let refr_dir_r = refract(-v, n, 1.0 / max(ior - 0.014, 1.01));
    let refr_dir_g = refract(-v, n, 1.0 / ior);
    let refr_dir_b = refract(-v, n, 1.0 / (ior + 0.014));
    let ray_r = select(-v, normalize(refr_dir_r), dot(refr_dir_r, refr_dir_r) > 1e-4);
    let ray_g = select(-v, normalize(refr_dir_g), dot(refr_dir_g, refr_dir_g) > 1e-4);
    let ray_b = select(-v, normalize(refr_dir_b), dot(refr_dir_b, refr_dir_b) > 1e-4);

    let uv_r = clamp(project_world_to_uv(in.world_pos + ray_r * optical_thickness), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(project_world_to_uv(in.world_pos + ray_g * optical_thickness), vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(project_world_to_uv(in.world_pos + ray_b * optical_thickness), vec2<f32>(0.002), vec2<f32>(0.998));

    // Guard refraction against sampling foreground objects closer than the glass itself
    let refr_px = clamp(vec2<i32>(uv_g * screen_sz), vec2<i32>(0), max_c);
    let refr_d = textureLoad(scene_depth_tex, refr_px, 0).r;
    let safe_r = select(screen_uv, uv_r, refr_d >= in.clip_pos.z - 0.0005);
    let safe_g = select(screen_uv, uv_g, refr_d >= in.clip_pos.z - 0.0005);
    let safe_b = select(screen_uv, uv_b, refr_d >= in.clip_pos.z - 0.0005);

    var bg_col = vec3<f32>(
        textureSampleLevel(bg_hdr_tex, lin_sampler, safe_r, 0.0).r,
        textureSampleLevel(bg_hdr_tex, lin_sampler, safe_g, 0.0).g,
        textureSampleLevel(bg_hdr_tex, lin_sampler, safe_b, 0.0).b,
    );
    // Frosted / condensation micro-blur when glass has roughness > 0.06
    if (roughness > 0.06) {
        let blur_r = (roughness - 0.05) * 8.0 / screen_sz;
        let b1 = textureSampleLevel(bg_hdr_tex, lin_sampler, clamp(safe_g + vec2<f32>(blur_r.x, blur_r.y), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
        let b2 = textureSampleLevel(bg_hdr_tex, lin_sampler, clamp(safe_g + vec2<f32>(-blur_r.x, blur_r.y), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
        let b3 = textureSampleLevel(bg_hdr_tex, lin_sampler, clamp(safe_g + vec2<f32>(blur_r.x, -blur_r.y), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
        let b4 = textureSampleLevel(bg_hdr_tex, lin_sampler, clamp(safe_g + vec2<f32>(-blur_r.x, -blur_r.y), vec2<f32>(0.002), vec2<f32>(0.998)), 0.0).rgb;
        bg_col = bg_col * 0.4 + (b1 + b2 + b3 + b4) * 0.15;
    }

    // Physical Beer-Lambert tint absorption proportional to grazing path length
    let trans = clamp(mat.shading_params.w, 0.25, 0.98);
    let safe_tint = clamp(albedo, vec3<f32>(0.06), vec3<f32>(0.999));
    let path_len = 0.08 / max(ndotv, 0.22);
    let beer = exp(log(safe_tint) * path_len);
    let refracted = bg_col * mix(vec3<f32>(1.0), beer, 0.72) * mix(0.68, 0.98, trans);

    // Crisp Fresnel Environment IBL Reflection + Shadowed Specular Highlights from all 32 scene lights!
    let r = reflect(-v, n);
    let max_mip = f32(max(textureNumLevels(prefilter_cube), 1u) - 1u);
    let env_refl = textureSampleLevel(prefilter_cube, ibl_sampler, r, roughness * max_mip).rgb * frame.fog_params.y;

    var spec_direct = vec3<f32>(0.0);
    let count = min(u32(frame.fog_params.z + 0.5), MAX_LIGHTS);
    for (var i = 0u; i < count; i++) {
        let light = light_buf.lights[i];
        let kind = u32(light.pos_type.w + 0.5);
        let slot = i32(round(light.spot_params.z));
        let ies_slot = i32(round(light.spot_params.w));
        var l: vec3<f32>;
        var atten = 1.0;
        var l_rough = roughness;
        if (kind == 0u) {
            l = normalize(-light.dir_range.xyz);
        } else if (kind == 3u) {
            let light_n = normalize(light.dir_range.xyz);
            let to_l = light.pos_type.xyz - in.world_pos;
            let dist = max(length(to_l), 0.08);
            l = to_l / dist;
            let cos_l = max(dot(-l, light_n), 0.0);
            let area = max(light.area_u.w * light.area_v.w, 0.01);
            atten = (area * cos_l) / (dist * dist + 0.25);
            l_rough = clamp(roughness + sqrt(area / PI) / (2.0 * dist), 0.03, 0.75);
        } else {
            let to_l = light.pos_type.xyz - in.world_pos;
            let dist = max(length(to_l), 0.05);
            l = to_l / dist;
            let range = max(light.dir_range.w, 0.5);
            let smooth_f = pow(clamp(1.0 - pow(dist / range, 4.0), 0.0, 1.0), 2.0);
            let light_rad = max(light.area_u.x, 0.015);
            let floor_r2 = select(0.35, light_rad * light_rad, light.area_u.y > 0.5);
            atten = smooth_f / (dist * dist + floor_r2);
            l_rough = clamp(roughness + light_rad / (2.0 * dist), 0.03, 0.75);
            if (kind == 2u) {
                let sdir = normalize(light.dir_range.xyz);
                let theta = dot(-l, sdir);
                let eps = max(light.spot_params.x - light.spot_params.y, 0.001);
                let cone = clamp((theta - light.spot_params.y) / eps, 0.0, 1.0);
                atten *= cone * cone;
                if (ies_slot >= 0) {
                    atten *= sample_ies_glass(ies_slot, theta);
                }
            } else if (ies_slot >= 0) {
                atten *= sample_ies_glass(ies_slot, dot(-l, vec3<f32>(0.0, -1.0, 0.0)));
            }
        }
        let ndotl = max(dot(n, l), 0.0);
        if (ndotl <= 0.0 || atten <= 0.00001) {
            continue;
        }
        let shadow = sample_glass_shadow(slot, in.world_pos, ng);
        if (shadow <= 0.001) {
            continue;
        }
        let h = normalize(v + l);
        let ndoth = max(dot(n, h), 0.0);
        let vdoth = max(dot(v, h), 0.0);
        let d = distribution_ggx(ndoth, l_rough);
        let g = geometry_smith(ndotv, ndotl, l_rough);
        let f = fresnel_schlick(vdoth, f0);
        let spec = (d * g * f) / max(4.0 * ndotv * ndotl, 0.001);
        spec_direct += spec * light.color_int.rgb * light.color_int.w * atten * shadow * ndotl;
    }

    // Subtle raindrop rim glint + energy-conserving reflection/refraction blend
    let refl_w = clamp(fresnel.r * 1.05 + drop_wet * 0.16 + (1.0 - trans) * 0.22, 0.04, 0.88);
    let em = textureSample(emissive_tex, mat_sampler, uv).rgb * mat.emissive_uv.rgb;
    var final_col = mix(refracted, env_refl * 0.88, refl_w) + spec_direct + em;

    // Gentle distance fog blend
    let fog_d = frame.fog_color_density.w;
    if (fog_d > 0.0001) {
        let height_f = exp(-max(in.world_pos.y, 0.0) * frame.fog_params.x);
        let fog_amt = 1.0 - exp(-cam_dist * fog_d * (0.45 + 0.55 * height_f));
        final_col = mix(final_col, frame.fog_color_density.rgb, clamp(fog_amt * 0.7, 0.0, 0.85));
    }

    return vec4<f32>(final_col, 1.0);
}
