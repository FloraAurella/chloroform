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
    wind_params: vec4<f32>,       // M14: x = wind_dir.x, y = wind_dir.z, z = wind_speed, w = wind_gust
    flow_params: vec4<f32>,       // M14: x = water_current.x, y = water_current.y, z = fog_flow_speed, w = 0
}

struct LightGpu {
    pos_type: vec4<f32>,      // xyz = position (point/spot/area), w = kind (0=dir, 1=point, 2=spot, 3=area_rect)
    dir_range: vec4<f32>,     // xyz = normalized direction (ray travel dir), w = range
    color_int: vec4<f32>,     // rgb = linear color, w = scene_intensity
    spot_params: vec4<f32>,   // x = cos_inner, y = cos_outer, z = shadow_slot (-1=none, 0=dir CSM, 1..8=local atlas, 100..103=point cube), w = ies_slot
    area_u: vec4<f32>,        // AreaRect: xyz=half-width axis, w=width | Point/Spot: x=radius_m, y=use_phys_falloff | Dir: x=angular_rad
    area_v: vec4<f32>,        // AreaRect: xyz=half-height axis, w=height
}

struct LightBuffer {
    lights: array<LightGpu, 32>,
}

struct ShadowDataUniform {
    csm_vps: array<mat4x4<f32>, 3>,
    csm_splits: vec4<f32>,           // [split0, split1, split2, cascade_count]
    csm_texel_world: vec4<f32>,      // [tex0, tex1, tex2, dir_angular_rad]
    local_vps: array<mat4x4<f32>, 8>,
    local_params: array<vec4<f32>, 8>, // [texel_uv, softness_scale, is_area, range]
    point_pos_near: array<vec4<f32>, 4>, // [pos.xyz, near]
    point_far_rad: array<vec4<f32>, 4>,  // [far, radius_m, texel_uv, active]
    counts: vec4<f32>,               // [has_csm, local_count, point_count, csm_texel_uv]
    cam_fwd_pad: vec4<f32>,          // [cam_fwd.xyz, 0]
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
    flags: vec4<u32>,    // x = skin_offset OR instance_base, y = bit0:use_skin | bit1:use_instancing, z = morph_count, w = vertex_count
    wind_sway: vec4<f32>,// M14: x = amplitude_m, y = frequency_hz, z = stiffness, w = height_exponent
}

struct MaterialUniform {
    base_color: vec4<f32>,
    emissive_uv: vec4<f32>,     // rgb = emissive linear, w = uv_scale
    pbr_params: vec4<f32>,      // x = roughness, y = metallic, z = alpha_cutoff, w = ior
    shading_params: vec4<f32>,  // x = shading_model (0=PBR, 1=Ocean, 2=Foliage, 3=Terrain, 7=ClearcoatGlass), y = clearcoat, z = clearcoat_roughness, w = transmission
    layer_macro: vec4<f32>,     // [macro_scale, macro_albedo_var, macro_rough_var, micro_fade_dist]
    layer_micro: vec4<f32>,     // [micro_scale, micro_normal_str, micro_rough_var, alpha_cutoff]
    layer_wear: vec4<f32>,      // [wear_str, wear_edge_bias, wear_rough, wear_metallic]
    layer_wear_col: vec4<f32>,  // [wear_r, wear_g, wear_b, cavity_dirt_str]
    layer_dirt: vec4<f32>,      // [dirt_str, dust_up_str, wall_foot_h, wall_foot_str]
    layer_dirt_col: vec4<f32>,  // [dirt_r, dirt_g, dirt_b, dirt_rough]
    layer_wet: vec4<f32>,       // [wetness, rain_exposure, puddle_str, porosity]
    layer_wet_extra: vec4<f32>, // [puddle_level, 0, 0, 0]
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
@group(0) @binding(6) var dir_csm_map: texture_depth_2d_array;
@group(0) @binding(7) var local_shadow_map: texture_depth_2d_array;
@group(0) @binding(8) var shadow_sampler: sampler_comparison;
@group(0) @binding(9) var point_shadow_map: texture_depth_2d_array;
@group(0) @binding(10) var<uniform> shadow_data: ShadowDataUniform;
@group(0) @binding(11) var<uniform> ies_luts: IesLutBuffer;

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

fn eval_wind_offset(local_pos: vec3<f32>, world_pos: vec3<f32>, wind_p: vec4<f32>, sway: vec4<f32>, t_sec: f32) -> vec3<f32> {
    let amp = sway.x;
    let speed = wind_p.z;
    if (amp <= 0.0001 || speed <= 0.001) {
        return vec3<f32>(0.0);
    }
    let wdir_raw = vec2<f32>(wind_p.x, wind_p.y);
    let wlen = length(wdir_raw);
    let wdir = select(vec2<f32>(1.0, 0.0), wdir_raw / max(wlen, 1e-4), wlen > 1e-4);
    let freq = max(sway.y, 0.15);
    let stiff = max(sway.z, 0.1);
    let h_exp = clamp(sway.w, 0.25, 4.0);
    let h_norm = clamp(max(local_pos.y, 0.0) / 1.5, 0.0, 2.5);
    let h_weight = pow(h_norm, h_exp);
    let phase = dot(world_pos.xz, wdir) * 0.45 + world_pos.x * 0.23 - world_pos.z * 0.19;
    let gust = 1.0 + wind_p.w * (0.55 * sin(t_sec * 0.65 + phase * 0.35) + 0.45 * cos(t_sec * 1.15 - phase * 0.2));
    let speed_factor = clamp(speed / 4.0, 0.0, 2.5) / stiff;
    let primary = sin(t_sec * freq * 6.2831853 + phase);
    let flutter = 0.28 * sin(t_sec * freq * 14.3 + phase * 2.7 + local_pos.y * 2.1);
    let disp = (primary * 0.72 + flutter + 0.22 * gust) * amp * h_weight * speed_factor * gust;
    let perp = vec2<f32>(-wdir.y, wdir.x);
    let side = 0.25 * cos(t_sec * freq * 4.9 + phase * 1.4) * amp * h_weight * speed_factor;
    return vec3<f32>(wdir.x * disp + perp.x * side, -abs(disp) * 0.12, wdir.y * disp + perp.y * side);
}

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world_tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) v_color: vec4<f32>,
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

    var model_m = obj.model;
    var normal_m = obj.normal_mat;
    if ((obj.flags.y & 2u) != 0u) {
        let inst = instance_mats[obj.flags.x + in.instance_index];
        model_m = inst.model;
        normal_m = inst.normal_mat;
    }

    var world_pos4: vec4<f32>;
    var world_nrm: vec3<f32>;
    var world_tan: vec3<f32>;

    if ((obj.flags.y & 1u) != 0u) {
        let base = obj.flags.x;
        let skin = joint_mats[base + in.joints.x] * in.weights.x
                 + joint_mats[base + in.joints.y] * in.weights.y
                 + joint_mats[base + in.joints.z] * in.weights.z
                 + joint_mats[base + in.joints.w] * in.weights.w;
        let model_skin = model_m * skin;
        world_pos4 = model_skin * vec4<f32>(pos, 1.0);
        world_nrm = normalize((model_skin * vec4<f32>(nrm, 0.0)).xyz);
        world_tan = normalize((model_skin * vec4<f32>(in.tangent.xyz, 0.0)).xyz);
    } else {
        world_pos4 = model_m * vec4<f32>(pos, 1.0);
        world_nrm = normalize((normal_m * vec4<f32>(nrm, 0.0)).xyz);
        world_tan = normalize((model_m * vec4<f32>(in.tangent.xyz, 0.0)).xyz);
    }

    // M14: Coherent global wind-sway displacement (anchored at local y <= 0)
    if (obj.wind_sway.x > 0.0001 && frame.wind_params.z > 0.001) {
        let w_off = eval_wind_offset(pos, world_pos4.xyz, frame.wind_params, obj.wind_sway, frame.camera_pos.w);
        world_pos4 = vec4<f32>(world_pos4.xyz + w_off, 1.0);
    }

    var out: VsOut;
    out.clip_pos = frame.view_proj * world_pos4;
    out.world_pos = world_pos4.xyz;
    out.world_normal = world_nrm;
    out.world_tangent = vec4<f32>(world_tan, in.tangent.w);
    out.uv = in.uv;
    out.v_color = in.color;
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

fn sample_ies_profile(ies_slot: i32, cos_theta: f32) -> f32 {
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

fn shadow_rot_angle(pixel_xy: vec2<f32>) -> f32 {
    let ign = fract(52.9829189 * fract(dot(pixel_xy, vec2<f32>(0.06711056, 0.00583715))));
    return ign * 6.2831853;
}

fn sample_shadow_layer_pcf(
    smap: texture_depth_2d_array,
    layer: i32,
    light_vp: mat4x4<f32>,
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    l_dir: vec3<f32>,
    pixel_xy: vec2<f32>,
    texel_uv: f32,
    normal_bias_world: f32,
    depth_bias: f32,
    pcf_radius_scale: f32,
) -> f32 {
    let ndotl = max(dot(normal, l_dir), 0.0);
    let slope = 1.0 - ndotl;
    // Scale receiver normal bias with PCF filter radius so wide soft-sun disks never self-occlude steep hillsides!
    let pcf_bias_mul = max(pcf_radius_scale * 0.55, 1.0);
    let offset_pos = world_pos + normal * (normal_bias_world * (0.55 + 1.65 * slope) * pcf_bias_mul);
    let clip = light_vp * vec4<f32>(offset_pos, 1.0);
    let proj = clip.xyz / max(clip.w, 1e-5);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    let depth = proj.z - (depth_bias * (1.1 + 2.1 * slope) * max(pcf_radius_scale * 0.45, 1.0));

    let in_bounds = uv.x >= 0.002 && uv.x <= 0.998 && uv.y >= 0.002 && uv.y <= 0.998 && depth >= 0.0 && depth <= 1.0;

    let poisson = array<vec2<f32>, 12>(
        vec2<f32>(-0.326, -0.406), vec2<f32>(-0.840, -0.074),
        vec2<f32>(-0.696,  0.457), vec2<f32>(-0.203,  0.621),
        vec2<f32>( 0.962, -0.195), vec2<f32>( 0.473, -0.480),
        vec2<f32>( 0.519,  0.767), vec2<f32>( 0.185, -0.893),
        vec2<f32>( 0.507,  0.064), vec2<f32>( 0.896,  0.412),
        vec2<f32>(-0.322, -0.933), vec2<f32>(-0.792, -0.598),
    );
    let ang = shadow_rot_angle(pixel_xy);
    let ca = cos(ang);
    let sa = sin(ang);
    let radius = texel_uv * pcf_radius_scale;
    var vis = 0.0;
    for (var i = 0u; i < 12u; i++) {
        let p = poisson[i];
        let rp = vec2<f32>(p.x * ca - p.y * sa, p.x * sa + p.y * ca);
        let su = clamp(uv + rp * radius, vec2<f32>(0.0), vec2<f32>(1.0));
        vis += textureSampleCompareLevel(smap, shadow_sampler, su, layer, clamp(depth, 0.0, 1.0));
    }
    vis /= 12.0;
    // Smooth 6% frustum-border fade prevents hard shadow-frustum clip lines on walls/rooms
    let edge_d = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let edge_blend = smoothstep(0.0, 0.06, edge_d);
    let vis_smooth = mix(1.0, vis, edge_blend);
    return select(1.0, vis_smooth, in_bounds);
}

fn sample_dir_csm_shadow(world_pos: vec3<f32>, normal: vec3<f32>, l_dir: vec3<f32>, pixel_xy: vec2<f32>) -> f32 {
    if (shadow_data.counts.x < 0.5) {
        return 1.0;
    }
    let view_z = max(dot(world_pos - frame.camera_pos.xyz, shadow_data.cam_fwd_pad.xyz), 0.0);
    let n_casc = i32(clamp(shadow_data.csm_splits.w, 1.0, 3.0));
    var c = n_casc - 1;
    if (view_z < shadow_data.csm_splits.x) {
        c = 0;
    } else if (n_casc >= 2 && view_z < shadow_data.csm_splits.y) {
        c = 1;
    }

    let tex_uv = shadow_data.counts.w;
    let ang_scale = clamp(shadow_data.csm_texel_world.w * 240.0, 1.35, 3.8);
    let tw0 = select(
        select(shadow_data.csm_texel_world.z, shadow_data.csm_texel_world.y, c == 1),
        shadow_data.csm_texel_world.x,
        c == 0,
    );
    let vis0 = sample_shadow_layer_pcf(
        dir_csm_map,
        c,
        shadow_data.csm_vps[u32(c)],
        world_pos,
        normal,
        l_dir,
        pixel_xy,
        tex_uv,
        max(tw0 * 0.92, 0.006),
        0.00065,
        ang_scale,
    );

    // Smooth 15% cascade cross-fade to eliminate any visible seam
    if (c + 1 < n_casc) {
        let split_d = select(shadow_data.csm_splits.y, shadow_data.csm_splits.x, c == 0);
        let blend_start = split_d * 0.85;
        if (view_z > blend_start) {
            let t_blend = clamp((view_z - blend_start) / max(split_d - blend_start, 0.1), 0.0, 1.0);
            let tw1 = select(shadow_data.csm_texel_world.z, shadow_data.csm_texel_world.y, c == 0);
            let vis1 = sample_shadow_layer_pcf(
                dir_csm_map,
                c + 1,
                shadow_data.csm_vps[u32(c + 1)],
                world_pos,
                normal,
                l_dir,
                pixel_xy,
                tex_uv,
                max(tw1 * 0.92, 0.009),
                0.00075,
                ang_scale,
            );
            return mix(vis0, vis1, t_blend);
        }
    }
    return vis0;
}

fn eval_point_face_tap(slot: i32, v: vec3<f32>, near: f32, far: f32) -> f32 {
    let av = abs(v);
    var face = 0;
    var xv = 0.0;
    var yv = 0.0;
    var zv = 0.0;
    if (av.x >= av.y && av.x >= av.z) {
        if (v.x >= 0.0) {
            face = 0; xv = v.z; yv = v.y; zv = v.x;
        } else {
            face = 1; xv = -v.z; yv = v.y; zv = -v.x;
        }
    } else if (av.y >= av.x && av.y >= av.z) {
        if (v.y >= 0.0) {
            face = 2; xv = v.x; yv = v.z; zv = v.y;
        } else {
            face = 3; xv = v.x; yv = -v.z; zv = -v.y;
        }
    } else {
        if (v.z >= 0.0) {
            face = 4; xv = -v.x; yv = v.y; zv = v.z;
        } else {
            face = 5; xv = v.x; yv = v.y; zv = -v.z;
        }
    }
    if (zv <= near || zv >= far) {
        return 1.0;
    }
    let uv = vec2<f32>((xv / zv) * 0.5 + 0.5, 0.5 - (yv / zv) * 0.5);
    let depth = (far / (far - near)) * (1.0 - near / zv) - 0.0014;
    let layer = slot * 6 + face;
    return textureSampleCompareLevel(
        point_shadow_map,
        shadow_sampler,
        clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999)),
        layer,
        clamp(depth, 0.0, 1.0),
    );
}

fn sample_point_cube_shadow(slot: i32, world_pos: vec3<f32>, normal: vec3<f32>, l_dir: vec3<f32>, pixel_xy: vec2<f32>) -> f32 {
    if (slot < 0 || slot >= 4) {
        return 1.0;
    }
    let pn = shadow_data.point_pos_near[u32(slot)];
    let fr = shadow_data.point_far_rad[u32(slot)];
    if (fr.w < 0.5) {
        return 1.0;
    }
    let l_pos = pn.xyz;
    let near = pn.w;
    let far = fr.x;
    let light_rad = fr.y;
    let ndotl = max(dot(normal, l_dir), 0.0);
    let base_v = (world_pos + normal * (0.026 * (1.25 - 0.75 * ndotl))) - l_pos;
    let dist = max(length(base_v), 0.05);
    if (dist >= far) {
        return 1.0;
    }
    // Cross-face tangent-disk soft PCF scaled by physical bulb radius & texel size
    let d_norm = base_v / dist;
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(d_norm.y) > 0.92);
    let t1 = normalize(cross(d_norm, up));
    let t2 = cross(d_norm, t1);
    let spread = clamp(max(light_rad * 0.45, dist * fr.z * 2.2), 0.006, 0.14);
    let poisson = array<vec2<f32>, 8>(
        vec2<f32>(-0.707, -0.707), vec2<f32>( 0.707, -0.707),
        vec2<f32>(-0.707,  0.707), vec2<f32>( 0.707,  0.707),
        vec2<f32>( 0.000, -0.380), vec2<f32>( 0.000,  0.380),
        vec2<f32>(-0.380,  0.000), vec2<f32>( 0.380,  0.000),
    );
    let ang = shadow_rot_angle(pixel_xy);
    let ca = cos(ang);
    let sa = sin(ang);
    var vis = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let p = poisson[i];
        let rp = vec2<f32>(p.x * ca - p.y * sa, p.x * sa + p.y * ca);
        let tap_v = base_v + (t1 * rp.x + t2 * rp.y) * spread;
        vis += eval_point_face_tap(slot, tap_v, near, far);
    }
    return vis / 8.0;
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

    let flow = frame.flow_params.xy;
    let p1 = xz * 0.24 - flow * (t * 0.48) + vec2<f32>(t * 0.14, t * 0.09);
    let warp = vec2<f32>(
        noise3(vec3<f32>(p1.x, p1.y, t * 0.16)),
        noise3(vec3<f32>(p1.x + 5.2, p1.y + 1.3, t * 0.16)),
    ) * 1.25;
    let h1 = noise3(vec3<f32>(p1 + warp * 0.50, t * 0.22)) * 0.56;
    let h2 = noise3(vec3<f32>(xz * 0.68 - flow * (t * 0.85) + vec2<f32>(-t * 0.22, t * 0.18) + warp * 0.30, t * 0.40)) * (0.26 * f_mid);
    let h3 = noise3(vec3<f32>(xz * 1.75 - flow * (t * 1.35) + vec2<f32>(t * 0.35, -t * 0.25), t * 0.78)) * (0.12 * f_hi);
    let h4 = noise3(vec3<f32>(xz * 4.20 - flow * (t * 1.95) + vec2<f32>(-t * 0.45, t * 0.40), t * 1.15)) * (0.06 * f_cap);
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

struct LayeredSurfaceOut {
    albedo: vec3<f32>,
    roughness: f32,
    metallic: f32,
    ao: f32,
    normal: vec3<f32>,
    wet_clearcoat: f32,
}

// M11: Unified 7-Layer Real Surface Evaluation (Macro / Micro / Wear / Dirt / Wetness).
// Kept mathematically identical to `eval_pt_surface_layers` in `pathtrace.wgsl`.
fn eval_surface_layers(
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
    ao_in: f32,
) -> LayeredSurfaceOut {
    var albedo = albedo_in;
    var roughness = roughness_in;
    var metallic = metallic_in;
    var ao = ao_in;
    var n = n_in;
    var wet_cc = 0.0;

    // 1. Macro Layer: world-space low-frequency value/temperature & roughness breakup (anti-tiling)
    if (micro_global_str > 0.01) {
        let macro_s = max(mat.layer_macro.x, 0.02);
        let n_mac1 = noise3(wp * macro_s + vec3<f32>(1.7, 0.3, 2.9));
        let n_mac2 = noise3(wp * (macro_s * 2.35) + vec3<f32>(5.3, 2.1, 8.7));
        let macro_f = n_mac1 * 0.65 + n_mac2 * 0.35;
        let alb_var = (macro_f - 0.5) * 2.0 * mat.layer_macro.y * micro_global_str;
        let temp_tint = mix(vec3<f32>(0.985, 0.995, 1.015), vec3<f32>(1.015, 0.995, 0.985), n_mac2);
        albedo = clamp(albedo * (1.0 + alb_var) * temp_tint, vec3<f32>(0.002), vec3<f32>(1.0));
        let r_mac = (macro_f - 0.5) * 2.0 * mat.layer_macro.z * micro_global_str;
        roughness = clamp(roughness + r_mac * smoothstep(0.03, 0.16, roughness), 0.025, 0.98);

        // 2. Micro Layer: distance-filtered high-frequency normal & roughness micro-relief (zero far shimmer)
        let fade_dist = max(mat.layer_macro.w, 1.0);
        let micro_fade = exp(-cam_dist / fade_dist);
        let micro_s = max(mat.layer_micro.x, 0.5);
        let mid_n = noise3(wp * (micro_s * 0.22) + vec3<f32>(4.1, 7.3, 1.9));
        let fine_n = noise3(wp * micro_s);
        roughness = clamp(
            roughness + (fine_n - 0.5) * 2.0 * mat.layer_micro.z * micro_fade * micro_global_str * smoothstep(0.03, 0.14, roughness),
            0.025,
            0.98,
        );
        albedo *= 1.0 + (mid_n - 0.5) * 0.06 * micro_fade * micro_global_str;
        if (micro_fade > 0.04 && mat.layer_micro.y > 0.001 && roughness > 0.05) {
            let eps_m = 0.035;
            let gx = noise3(wp * micro_s + vec3<f32>(eps_m, 0.0, 0.0)) - fine_n;
            let gy = noise3(wp * micro_s + vec3<f32>(0.0, eps_m, 0.0)) - fine_n;
            let gz = noise3(wp * micro_s + vec3<f32>(0.0, 0.0, eps_m)) - fine_n;
            let mgrad = vec3<f32>(gx, gy, gz) * (mat.layer_micro.y * micro_fade * micro_global_str);
            n = normalize(n - (mgrad - n * dot(n, mgrad)));
        }
    }

    // 3. Wear Layer: convex curvature edge chipping / rubbed paint / bare substrate exposure
    let wear_str = mat.layer_wear.x;
    if (wear_str > 0.001) {
        let chip_n = noise3(wp * 4.8 + vec3<f32>(2.3, 9.1, 3.7)) * 0.65 + noise3(wp * 13.5) * 0.35;
        let edge_curv = clamp(v_color.r, 0.0, 1.0);
        let edge_drive = mix(chip_n * 0.55, edge_curv * (0.55 + 0.90 * chip_n), mat.layer_wear.y);
        let wear_mask = clamp(smoothstep(0.14, 0.62, edge_drive) * wear_str * v_color.a, 0.0, 1.0);
        albedo = mix(albedo, mat.layer_wear_col.rgb * (0.88 + 0.24 * chip_n), wear_mask);
        roughness = mix(roughness, mat.layer_wear.z, wear_mask);
        metallic = mix(metallic, mat.layer_wear.w, wear_mask);
    }

    // 4. Dirt Layer: upward dust + wall-foot damp grime band + concave cavity grime/rust
    let dirt_str = mat.layer_dirt.x;
    if (dirt_str > 0.001) {
        let dirt_n = noise3(wp * 1.45 + vec3<f32>(8.2, 1.1, 4.6)) * 0.60 + noise3(wp * 5.2) * 0.40;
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
        ao = mix(ao, ao * 0.52, clamp(cavity_grime * dirt_str, 0.0, 0.85));
    }

    // 5. Wetness Layer: local wetness + shelter-masked rain + porous darkening + low-basin puddles + vertical streaks
    let exposure = clamp(mat.layer_wet.y * v_color.b, 0.0, 1.0);
    let eff_rain = clamp(max(mat.layer_wet.x, scene_rain * exposure), 0.0, 1.0);
    if (eff_rain > 0.01) {
        let up_w = smoothstep(0.45, 0.88, ng.y);
        let splash_w = (1.0 - smoothstep(0.05, 1.65, max(wp.y, 0.0))) * (1.0 - up_w) * 0.65;
        let streak_p = vec3<f32>(wp.x * 2.6 + wp.z * 2.6, wp.y * 0.42 + time_sec * 0.48, (wp.x - wp.z) * 2.6);
        let streak_n = noise3(streak_p);
        let streak_w = smoothstep(0.56, 0.86, streak_n) * (1.0 - up_w) * 0.52;

        let basin_n = noise3(vec3<f32>(wp.x * 0.34, 0.5, wp.z * 0.34)) * 0.68
                    + noise3(vec3<f32>(wp.x * 0.92 + 3.1, 0.5, wp.z * 0.92 + 1.7)) * 0.32;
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
                let s_grad = (noise3(streak_p + vec3<f32>(0.08, 0.0, 0.08)) - streak_n) * 0.24 * eff_rain;
                let side_t = normalize(vec3<f32>(ng.z, 0.0, -ng.x) + vec3<f32>(1e-4, 0.0, 0.0));
                n = normalize(n + side_t * s_grad);
            }
            wet_cc = clamp(max(eff_rain * up_w * 0.48, puddle_w * 0.85), 0.0, 0.85);
        }
    }

    if (scene_ripples > 0.001 && ng.y > 0.85 && roughness < 0.24) {
        let puddle_rip = (1.0 - smoothstep(0.05, 0.24, roughness)) * scene_ripples;
        let r1 = eval_rain_ripple_layer(wp.xz, time_sec, 1.45);
        let r2 = eval_rain_ripple_layer(wp.xz + vec2<f32>(3.7, 1.9), time_sec + 0.47, 2.35);
        let rip = (r1 + r2 * 0.7) * (0.14 * puddle_rip);
        n = normalize(n + vec3<f32>(rip.x, 0.0, rip.y));
    }

    var res: LayeredSurfaceOut;
    res.albedo = albedo;
    res.roughness = roughness;
    res.metallic = metallic;
    res.ao = ao;
    res.normal = n;
    res.wet_clearcoat = wet_cc;
    return res;
}

@fragment
fn fs_main(in: VsOut) -> FsOut {
    let uv = in.uv * mat.emissive_uv.w;
    let shading_model = u32(mat.shading_params.x + 0.5);

    let albedo_s = textureSample(albedo_tex, mat_sampler, uv);
    let alpha = albedo_s.a * mat.base_color.a;
    let alpha_cut = max(mat.pbr_params.z, mat.layer_micro.w);
    if (alpha_cut > 0.001 && alpha < alpha_cut) {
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
    var wet_cc_layer = 0.0;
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
        let layered = eval_surface_layers(
            in.world_pos,
            ng,
            n,
            in.v_color,
            cam_dist,
            frame.camera_pos.w,
            clamp(frame.extra_params2.x, 0.0, 1.0),
            frame.extra_params.x,
            clamp(frame.extra_params2.w, 0.0, 1.5),
            albedo,
            roughness,
            metallic,
            ao,
        );
        albedo = layered.albedo;
        roughness = layered.roughness;
        metallic = layered.metallic;
        ao = layered.ao;
        n = layered.normal;
        wet_cc_layer = layered.wet_clearcoat;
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
    var dir_shadow_vis = 1.0;
    var has_dir_light = false;
    let count = min(u32(frame.fog_params.z + 0.5), MAX_LIGHTS);
    for (var i = 0u; i < count; i++) {
        let light = light_buf.lights[i];
        let kind = u32(light.pos_type.w + 0.5);
        let slot = i32(round(light.spot_params.z));
        let ies_slot = i32(round(light.spot_params.w));

        if (kind == 3u) {
            // M12 Native Rectangular Area Light: 5-point diffuse area irradiance + Karis Closest-Point-on-Rect specular!
            let light_n = normalize(light.dir_range.xyz);
            let range = max(light.dir_range.w, 2.0);
            let to_center = light.pos_type.xyz - in.world_pos;
            let dist_c = max(length(to_center), 0.08);
            if (dist_c > range) {
                continue;
            }
            let l_center = to_center / dist_c;
            let u_half = light.area_u.xyz;
            let v_half = light.area_v.xyz;
            let area = max(light.area_u.w * light.area_v.w, 0.0025);
            let smooth_f = pow(clamp(1.0 - pow(dist_c / range, 4.0), 0.0, 1.0), 2.0);

            var shadow = 1.0;
            if (slot >= 1 && slot <= 8) {
                let lidx = slot - 1;
                let lp = shadow_data.local_params[u32(lidx)];
                // Distance-dependent soft penumbra scaled by emitter size
                let penumbra_scale = clamp(lp.y * (1.2 + dist_c * 0.25), 2.2, 7.5);
                shadow = sample_shadow_layer_pcf(
                    local_shadow_map,
                    lidx,
                    shadow_data.local_vps[u32(lidx)],
                    in.world_pos,
                    ng,
                    l_center,
                    in.clip_pos.xy,
                    lp.x,
                    0.028,
                    0.0014,
                    penumbra_scale,
                );
            }

            // 5-point rectangular quadrature for soft, wrap-around diffuse illumination (matches PathTrace area integral!)
            let offsets = array<vec2<f32>, 5>(
                vec2<f32>(0.0, 0.0),
                vec2<f32>(-0.62, -0.62), vec2<f32>( 0.62, -0.62),
                vec2<f32>(-0.62,  0.62), vec2<f32>( 0.62,  0.62),
            );
            let weights = array<f32, 5>(0.32, 0.17, 0.17, 0.17, 0.17);
            var diff_irrad = 0.0;
            for (var q = 0u; q < 5u; q++) {
                let lp_q = light.pos_type.xyz + u_half * offsets[q].x + v_half * offsets[q].y;
                let to_q = lp_q - in.world_pos;
                let dq = max(length(to_q), 0.08);
                let lq = to_q / dq;
                let nl_q = max(dot(n, lq), 0.0);
                let cos_lq = max(dot(-lq, light_n), 0.0);
                diff_irrad += weights[q] * (nl_q * cos_lq) / (dq * dq + 0.18);
            }
            let area_radiance = light.color_int.rgb * light.color_int.w * area * smooth_f * shadow;
            let f_diff = fresnel_schlick(max(dot(n, l_center), 0.0), f0);
            let kd_a = (vec3<f32>(1.0) - f_diff) * (1.0 - metallic);
            lo += (kd_a * albedo / PI) * area_radiance * diff_irrad;

            // Karis Closest-Point-on-Rectangle Representative Point Specular (real rectangular window highlights on metal!)
            let refl_r = reflect(-v, n);
            let denom = dot(refl_r, light_n);
            var rep_pt = light.pos_type.xyz;
            if (abs(denom) > 1e-4) {
                let t_plane = dot(light.pos_type.xyz - in.world_pos, light_n) / denom;
                let hit_plane = in.world_pos + refl_r * max(t_plane, 0.05);
                let rel = hit_plane - light.pos_type.xyz;
                let u_len = max(length(u_half), 0.01);
                let v_len = max(length(v_half), 0.01);
                let u_dir = u_half / u_len;
                let v_dir = v_half / v_len;
                let pu = clamp(dot(rel, u_dir), -u_len, u_len);
                let pv = clamp(dot(rel, v_dir), -v_len, v_len);
                rep_pt = light.pos_type.xyz + u_dir * pu + v_dir * pv;
            }
            let to_rep = rep_pt - in.world_pos;
            let dist_rep = max(length(to_rep), 0.08);
            let l_rep = to_rep / dist_rep;
            let ndotl_s = max(dot(n, l_rep), 0.0);
            let cos_ls = max(dot(-l_rep, light_n), 0.0);
            if (ndotl_s > 0.0 && cos_ls > 0.001) {
                let eq_rad = sqrt(area / PI);
                let a_orig = max(roughness * roughness, 0.0016);
                let a_prime = clamp(a_orig + eq_rad / (2.0 * dist_rep), 0.002, 1.0);
                let s_rough = sqrt(a_prime);
                let s_norm = clamp((a_orig / a_prime) * (a_orig / a_prime), 0.08, 1.0);
                let h_s = normalize(v + l_rep);
                let d_s = distribution_ggx(max(dot(n, h_s), 0.0), s_rough);
                let g_s = geometry_smith(ndotv, ndotl_s, s_rough);
                let f_s = fresnel_schlick(max(dot(v, h_s), 0.0), f0);
                let spec_a = (d_s * g_s * f_s) / max(4.0 * ndotv * ndotl_s, 0.001) * s_norm * multi_scatter_comp;
                let spec_att = cos_ls / (dist_rep * dist_rep + 0.18);
                lo += spec_a * area_radiance * spec_att * ndotl_s;
            }
            continue;
        }

        var l: vec3<f32>;
        var atten = 1.0;
        var spec_rough = roughness;
        var spec_norm = 1.0;

        if (kind == 0u) {
            l = normalize(-light.dir_range.xyz);
        } else {
            let to_light = light.pos_type.xyz - in.world_pos;
            let dist = max(length(to_light), 0.03);
            l = to_light / dist;
            let range = max(light.dir_range.w, 0.5);
            let smooth_falloff = pow(clamp(1.0 - pow(dist / range, 4.0), 0.0, 1.0), 2.0);
            let light_radius = max(light.area_u.x, 0.015);
            let use_phys_falloff = light.area_u.y > 0.5;
            let floor_r2 = select(0.35, light_radius * light_radius, use_phys_falloff);
            atten = smooth_falloff / (dist * dist + floor_r2);

            // Physical Sphere-Radius Representative Point Specular
            let a_orig = max(roughness * roughness, 0.0016);
            let a_prime = clamp(a_orig + light_radius / (2.0 * dist), 0.0016, 1.0);
            spec_rough = sqrt(a_prime);
            spec_norm = clamp((a_orig / a_prime) * (a_orig / a_prime), 0.12, 1.0);

            if (kind == 2u) {
                let spot_dir = normalize(light.dir_range.xyz);
                let theta = dot(-l, spot_dir);
                let eps = max(light.spot_params.x - light.spot_params.y, 0.001);
                let cone = clamp((theta - light.spot_params.y) / eps, 0.0, 1.0);
                atten *= cone * cone;
                if (ies_slot >= 0) {
                    atten *= sample_ies_profile(ies_slot, theta);
                }
            } else if (ies_slot >= 0) {
                // Point IES measured relative to nadir (-Y)
                atten *= sample_ies_profile(ies_slot, dot(-l, vec3<f32>(0.0, -1.0, 0.0)));
            }
        }

        let ndotl = max(dot(n, l), 0.0);
        if (ndotl <= 0.0 || atten <= 0.00001) {
            continue;
        }

        var shadow = 1.0;
        if (slot == 0) {
            shadow = sample_dir_csm_shadow(in.world_pos, ng, l, in.clip_pos.xy);
            dir_shadow_vis = min(dir_shadow_vis, shadow);
            has_dir_light = true;
        } else if (slot >= 1 && slot <= 8) {
            let lidx = slot - 1;
            let lp = shadow_data.local_params[u32(lidx)];
            shadow = sample_shadow_layer_pcf(
                local_shadow_map,
                lidx,
                shadow_data.local_vps[u32(lidx)],
                in.world_pos,
                ng,
                l,
                in.clip_pos.xy,
                lp.x,
                0.028,
                0.0016,
                lp.y,
            );
        } else if (slot >= 100 && slot < 104) {
            shadow = sample_point_cube_shadow(slot - 100, in.world_pos, ng, l, in.clip_pos.xy);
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

        // M4/M7/M11 Clearcoat glossy top-coat specular lobe (also activated dynamically by wet rain/puddle film!)
        let cc = max(mat.shading_params.y, wet_cc_layer);
        if (cc > 0.001) {
            let cc_r = clamp(min(mat.shading_params.z, mix(0.24, 0.045, wet_cc_layer)), 0.02, 0.6);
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
    // Physically grounded sky-hemisphere & canopy shadow occlusion for diffuse IBL:
    // downward-facing undersides (conifer boughs, overpass soffits) & deeply shadowed surfaces receive less open sky dome!
    let hemi_sky = mix(0.42, 1.0, smoothstep(-0.65, 0.25, ng.y));
    let shadow_ibl_mod = select(1.0, mix(0.68, 1.0, dir_shadow_vis), has_dir_light);
    let canopy_mod = select(1.0, mix(0.32, 0.92, smoothstep(-0.45, 0.45, ng.y)), shading_model == 2u);
    let diffuse_ibl = irradiance * albedo * (hemi_sky * shadow_ibl_mod * canopy_mod);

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
        let cc_ibl = max(mat.shading_params.y, wet_cc_layer * 0.85);
        if (cc_ibl > 0.001) {
            let cc_r = clamp(min(mat.shading_params.z, mix(0.24, 0.05, wet_cc_layer)), 0.02, 0.6);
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
    // M12: Pack metallic in albedo_aov.a for F0-accurate metallic SSR in ScreenFx (AOV PNG readback forces alpha=255)
    out.albedo_aov = vec4<f32>(clamp(albedo, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(metallic, 0.0, 1.0));
    return out;
}
