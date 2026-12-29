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
}

struct LightGpu {
    pos_type: vec4<f32>,
    dir_range: vec4<f32>,
    color_int: vec4<f32>,
    spot_params: vec4<f32>,
}

struct LightBuffer {
    lights: array<LightGpu, 32>,
}

struct ObjectUniform {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    flags: vec4<u32>,
}

struct MaterialUniform {
    base_color: vec4<f32>,
    emissive_uv: vec4<f32>,
    pbr_params: vec4<f32>,      // x = roughness, y = metallic, z = alpha_cutoff, w = ior
    shading_params: vec4<f32>,  // x = shading_model, y = clearcoat, z = clearcoat_roughness, w = transmission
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

@vertex
fn vs_main(in: VertexIn) -> VsOut {
    let world_pos4 = obj.model * vec4<f32>(in.position, 1.0);
    let world_nrm = normalize((obj.normal_mat * vec4<f32>(in.normal, 0.0)).xyz);
    let world_tan = normalize((obj.model * vec4<f32>(in.tangent.xyz, 0.0)).xyz);

    var out: VsOut;
    out.clip_pos = frame.view_proj * world_pos4;
    out.world_pos = world_pos4.xyz;
    out.world_normal = world_nrm;
    out.world_tangent = vec4<f32>(world_tan, in.tangent.w);
    out.uv = in.uv;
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

    // Animated raindrops clinging/sliding on wet glass in rainy scenes!
    let rain_int = clamp(frame.extra_params2.x, 0.0, 1.0);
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

    // Physical Screen-Space Refraction with subtle chromatic dispersion + roughness blur
    let refract_strength = clamp((ior - 1.0) * 0.036 / max(cam_dist * 0.25, 0.35), 0.002, 0.045);
    let n_diff = n - ng;
    let refr_offset = vec2<f32>(n.x * 0.35 + n_diff.x * 2.2, -n.y * 0.35 - n_diff.y * 2.2) * refract_strength;

    let uv_r = clamp(screen_uv + refr_offset * 1.08, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_g = clamp(screen_uv + refr_offset, vec2<f32>(0.002), vec2<f32>(0.998));
    let uv_b = clamp(screen_uv + refr_offset * 0.92, vec2<f32>(0.002), vec2<f32>(0.998));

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

    // Subtle Beer-Lambert tint absorption proportional to grazing angle
    let trans = clamp(mat.shading_params.w, 0.25, 0.98);
    let glass_tint = mix(vec3<f32>(1.0), clamp(albedo, vec3<f32>(0.18), vec3<f32>(1.0)), 0.45 + (1.0 - ndotv) * 0.35);
    let refracted = bg_col * glass_tint * mix(0.62, 0.96, trans);

    // Crisp Fresnel Environment IBL Reflection + Specular Highlights from all 32 scene lights!
    let r = reflect(-v, n);
    let max_mip = f32(max(textureNumLevels(prefilter_cube), 1u) - 1u);
    let env_refl = textureSampleLevel(prefilter_cube, ibl_sampler, r, roughness * max_mip).rgb * frame.fog_params.y;

    var spec_direct = vec3<f32>(0.0);
    let count = min(u32(frame.fog_params.z + 0.5), MAX_LIGHTS);
    for (var i = 0u; i < count; i++) {
        let light = light_buf.lights[i];
        let kind = u32(light.pos_type.w + 0.5);
        var l: vec3<f32>;
        var atten = 1.0;
        var l_rough = roughness;
        if (kind == 0u) {
            l = normalize(-light.dir_range.xyz);
        } else {
            let to_l = light.pos_type.xyz - in.world_pos;
            let dist = max(length(to_l), 0.08);
            l = to_l / dist;
            let range = max(light.dir_range.w, 1.0);
            let smooth_f = pow(clamp(1.0 - pow(dist / range, 4.0), 0.0, 1.0), 2.0);
            atten = smooth_f / (dist * dist + 0.35);
            // Physical bulb sphere area specular radius
            l_rough = clamp(roughness + 0.16 / (2.0 * dist), 0.035, 0.75);
            if (kind == 2u) {
                let sdir = normalize(light.dir_range.xyz);
                let theta = dot(-l, sdir);
                let eps = max(light.spot_params.x - light.spot_params.y, 0.001);
                let cone = clamp((theta - light.spot_params.y) / eps, 0.0, 1.0);
                atten *= cone * cone;
            }
        }
        let ndotl = max(dot(n, l), 0.0);
        if (ndotl <= 0.0 || atten <= 0.00001) {
            continue;
        }
        let h = normalize(v + l);
        let ndoth = max(dot(n, h), 0.0);
        let vdoth = max(dot(v, h), 0.0);
        let d = distribution_ggx(ndoth, l_rough);
        let g = geometry_smith(ndotv, ndotl, l_rough);
        let f = fresnel_schlick(vdoth, f0);
        let spec = (d * g * f) / max(4.0 * ndotv * ndotl, 0.001);
        spec_direct += spec * light.color_int.rgb * light.color_int.w * atten * ndotl;
    }

    // Subtle raindrop rim glint + energy-conserving reflection/refraction blend
    let refl_w = clamp(fresnel.r * 1.15 + drop_wet * 0.18 + (1.0 - trans) * 0.28, 0.06, 0.92);
    let em = textureSample(emissive_tex, mat_sampler, uv).rgb * mat.emissive_uv.rgb;
    var final_col = mix(refracted, env_refl * 1.15, refl_w) + spec_direct + em;

    // Gentle distance fog blend
    let fog_d = frame.fog_color_density.w;
    if (fog_d > 0.0001) {
        let height_f = exp(-max(in.world_pos.y, 0.0) * frame.fog_params.x);
        let fog_amt = 1.0 - exp(-cam_dist * fog_d * (0.45 + 0.55 * height_f));
        final_col = mix(final_col, frame.fog_color_density.rgb, clamp(fog_amt * 0.7, 0.0, 0.85));
    }

    return vec4<f32>(final_col, 1.0);
}
