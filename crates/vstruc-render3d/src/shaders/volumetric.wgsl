// Half-Resolution Shadow-Sampled Volumetric Fog & God Rays + Full-Resolution Composite Pass
// (Combines HDR * GTAO + SSR Reflections + Bilateral Upsampled Volumetric Lighting).

const PI: f32 = 3.14159265359;
const MAX_LIGHTS: u32 = 32u;

struct ScreenFxUniforms {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    dir_light_vp: mat4x4<f32>,
    spot_light_vp: mat4x4<f32>,
    cam_pos_time: vec4<f32>,
    res_params: vec4<f32>,        // full-res width, height, 1/w, 1/h
    fog_color_density: vec4<f32>, // rgb = fog color, w = fog density
    fog_vol_params: vec4<f32>,    // x = height_falloff, y = vol_intensity, z = vol_anisotropy, w = light_count
    fx_params: vec4<f32>,         // x = gtao_intensity, y = ssr_intensity, z = has_dir_shadow, w = has_spot_shadow
    dof_params: vec4<f32>,
    clip_planes: vec4<f32>,
    wind_flow: vec4<f32>, // M14: x = wind_dir.x, y = wind_dir.z, z = flow_speed, w = wind_gust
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

@group(0) @binding(0) var<uniform> u: ScreenFxUniforms;
@group(0) @binding(1) var<uniform> light_buf: LightBuffer;
@group(0) @binding(2) var depth_tex: texture_2d<f32>;
@group(0) @binding(3) var dir_csm_map: texture_depth_2d_array;
@group(0) @binding(4) var local_shadow_map: texture_depth_2d_array;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;
@group(0) @binding(6) var hdr_tex: texture_2d<f32>;
@group(0) @binding(7) var gtao_tex: texture_2d<f32>;
@group(0) @binding(8) var ssr_tex: texture_2d<f32>;
@group(0) @binding(9) var vol_tex: texture_2d<f32>;
@group(0) @binding(10) var lin_sampler: sampler;
@group(0) @binding(11) var ssgi_tex: texture_2d<f32>;
@group(0) @binding(12) var point_shadow_map: texture_depth_2d_array;
@group(0) @binding(13) var<uniform> shadow_data: ShadowDataUniform;
@group(0) @binding(14) var<uniform> ies_luts: IesLutBuffer;
@group(0) @binding(15) var albedo_metallic_tex: texture_2d<f32>;
@group(0) @binding(16) var normal_rough_tex: texture_2d<f32>;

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

fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = pow(max(1.0 + g2 - 2.0 * g * cos_theta, 0.05), 1.5);
    return (1.0 - g2) / (4.0 * PI * denom);
}

fn load_depth_uv(uv: vec2<f32>) -> f32 {
    let max_c = vec2<i32>(i32(u.res_params.x) - 1, i32(u.res_params.y) - 1);
    let c = clamp(vec2<i32>(uv * u.res_params.xy), vec2<i32>(0), max_c);
    return textureLoad(depth_tex, c, 0).r;
}

fn world_pos_from_depth(uv: vec2<f32>, d: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let wp = u.inv_view_proj * ndc;
    return wp.xyz / max(wp.w, 1e-6);
}

fn sample_ies_vol(ies_slot: i32, cos_theta: f32) -> f32 {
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

fn sample_shadow_layer_point(smap: texture_depth_2d_array, layer: i32, lvp: mat4x4<f32>, p: vec3<f32>) -> f32 {
    let clip = lvp * vec4<f32>(p, 1.0);
    let proj = clip.xyz / max(clip.w, 1e-5);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, 0.5 - proj.y * 0.5);
    let in_b = uv.x >= 0.002 && uv.x <= 0.998 && uv.y >= 0.002 && uv.y <= 0.998 && proj.z >= 0.0 && proj.z <= 1.0;
    let vis = textureSampleCompareLevel(
        smap,
        shadow_sampler,
        clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)),
        layer,
        clamp(proj.z - 0.002, 0.0, 1.0),
    );
    return select(1.0, vis, in_b);
}

fn sample_point_vol_shadow(ps: i32, p: vec3<f32>) -> f32 {
    if (ps < 0 || ps >= 4) {
        return 1.0;
    }
    let pn = shadow_data.point_pos_near[u32(ps)];
    let fr = shadow_data.point_far_rad[u32(ps)];
    if (fr.w < 0.5) {
        return 1.0;
    }
    let v = p - pn.xyz;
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
    if (zv <= pn.w || zv >= fr.x) {
        return 1.0;
    }
    let uv = vec2<f32>((xv / zv) * 0.5 + 0.5, 0.5 - (yv / zv) * 0.5);
    let depth = (fr.x / (fr.x - pn.w)) * (1.0 - pn.w / zv) - 0.002;
    return textureSampleCompareLevel(
        point_shadow_map,
        shadow_sampler,
        clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999)),
        ps * 6 + face,
        clamp(depth, 0.0, 1.0),
    );
}

// M14: 3D wind-driven animated mist density modulation
fn mist_noise(p: vec3<f32>, t: f32) -> f32 {
    let wf = u.wind_flow;
    let drift_xz = vec2<f32>(wf.x, wf.y) * (wf.z * t) + vec2<f32>(t * 0.06, t * 0.03);
    let q = p * 0.24 - vec3<f32>(drift_xz.x, t * 0.04, drift_xz.y);
    let s1 = sin(q.x * 1.7 + cos(q.z * 1.3)) * cos(q.y * 1.1 + sin(q.x * 0.9));
    let s2 = sin(q.z * 2.6 - q.x * 1.4) * 0.5;
    return 0.78 + 0.22 * clamp((s1 + s2) * 0.5 + 0.5, 0.0, 1.0);
}

@fragment
fn fs_volumetric(in: VsOut) -> @location(0) vec4<f32> {
    let vol_int = u.fog_vol_params.y;
    let base_fog = u.fog_color_density.w;
    if (vol_int <= 0.001 || base_fog <= 0.0005) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let d0 = load_depth_uv(in.uv);
    let cam_pos = u.cam_pos_time.xyz;
    let t_sec = u.cam_pos_time.w;
    let far_world = world_pos_from_depth(in.uv, select(d0, 0.9998, d0 >= 0.9999));
    let ray_vec = far_world - cam_pos;
    let total_dist = min(length(ray_vec), 44.0);
    let ray_dir = normalize(ray_vec);

    let steps = select(36u, 20u, u.clip_planes.z < 0.5);
    let dt = total_dist / f32(steps);
    let jitter = ign(in.pos.xy);
    let g = clamp(u.fog_vol_params.z, -0.2, 0.88);
    let height_falloff = u.fog_vol_params.x;
    let count = min(u32(u.fog_vol_params.w + 0.5), MAX_LIGHTS);

    var accum = vec3<f32>(0.0);
    var transmittance = 1.0;

    for (var s = 0u; s < steps; s++) {
        let dist = (f32(s) + jitter) * dt;
        let p = cam_pos + ray_dir * dist;
        let local_d = base_fog * (0.45 + 0.55 * exp(-max(p.y, 0.0) * height_falloff)) * mist_noise(p, t_sec);

        var step_light = vec3<f32>(0.0);
        for (var i = 0u; i < count; i++) {
            let light = light_buf.lights[i];
            let kind = u32(light.pos_type.w + 0.5);
            let slot = i32(round(light.spot_params.z));
            let ies_slot = i32(round(light.spot_params.w));

            if (kind == 0u) {
                // Directional sun/moon god rays (uses stabilized CSM cascades 0/1)
                let l_dir = normalize(-light.dir_range.xyz);
                var vis = 1.0;
                if (slot == 0 && shadow_data.counts.x > 0.5) {
                    let vz = max(dot(p - cam_pos, shadow_data.cam_fwd_pad.xyz), 0.0);
                    let n_casc = i32(clamp(shadow_data.csm_splits.w, 1.0, 3.0));
                    var c = n_casc - 1;
                    if (vz < shadow_data.csm_splits.x) { c = 0; }
                    else if (n_casc >= 2 && vz < shadow_data.csm_splits.y) { c = 1; }
                    vis = sample_shadow_layer_point(dir_csm_map, c, shadow_data.csm_vps[u32(c)], p);
                }
                let phase = hg_phase(dot(ray_dir, l_dir), g);
                step_light += light.color_int.rgb * light.color_int.w * 0.22 * phase * vis;
            } else {
                let to_l = light.pos_type.xyz - p;
                let ld = max(length(to_l), 0.25);
                let range = max(light.dir_range.w, 1.0);
                if (ld >= range) {
                    continue;
                }
                let l_dir = to_l / ld;
                let smooth_f = pow(clamp(1.0 - pow(ld / range, 4.0), 0.0, 1.0), 2.0);
                var atten = smooth_f / (ld * ld + 1.45);

                if (kind == 2u) {
                    let sdir = normalize(light.dir_range.xyz);
                    let theta = dot(-l_dir, sdir);
                    let eps = max(light.spot_params.x - light.spot_params.y, 0.001);
                    let cone = clamp((theta - light.spot_params.y) / eps, 0.0, 1.0);
                    atten *= cone * cone;
                    if (ies_slot >= 0) {
                        atten *= sample_ies_vol(ies_slot, theta);
                    }
                    if (slot >= 1 && slot <= 8 && cone > 0.001) {
                        let lidx = slot - 1;
                        atten *= sample_shadow_layer_point(local_shadow_map, lidx, shadow_data.local_vps[u32(lidx)], p);
                    }
                } else if (kind == 3u) {
                    let ldir = normalize(light.dir_range.xyz);
                    let cos_l = max(dot(-l_dir, ldir), 0.0);
                    let area = max(light.area_u.w * light.area_v.w, 0.05);
                    atten *= cos_l * area;
                    if (slot >= 1 && slot <= 8 && cos_l > 0.001) {
                        let lidx = slot - 1;
                        atten *= sample_shadow_layer_point(local_shadow_map, lidx, shadow_data.local_vps[u32(lidx)], p);
                    }
                } else {
                    if (ies_slot >= 0) {
                        atten *= sample_ies_vol(ies_slot, dot(-l_dir, vec3<f32>(0.0, -1.0, 0.0)));
                    }
                    if (slot >= 100 && slot < 104) {
                        atten *= sample_point_vol_shadow(slot - 100, p);
                    }
                }
                let phase = mix(0.25 / PI, hg_phase(dot(ray_dir, l_dir), g), 0.72);
                step_light += light.color_int.rgb * light.color_int.w * atten * phase;
            }
        }

        accum += step_light * local_d * dt * transmittance;
        transmittance *= exp(-local_d * dt * 0.65);
        if (transmittance < 0.05) {
            break;
        }
    }

    return vec4<f32>(min(accum * vol_int * 0.52, vec3<f32>(4.0)), 1.0);
}

// Jimenez 2016 Multi-Bounce Colored GTAO approximation (deep rich crevices without muddy gray shadows!)
fn gtao_multi_bounce(ao: f32, col: vec3<f32>) -> vec3<f32> {
    let albedo_est = clamp(col / (col + vec3<f32>(0.35)), vec3<f32>(0.04), vec3<f32>(0.92));
    let a =  2.0404 * albedo_est - vec3<f32>(0.3324);
    let b = -4.7951 * albedo_est + vec3<f32>(0.6417);
    let c =  2.7552 * albedo_est + vec3<f32>(0.6903);
    return clamp(vec3<f32>(ao) * ((vec3<f32>(ao) * a + b) * vec3<f32>(ao) + c), vec3<f32>(0.06), vec3<f32>(1.0));
}

fn view_z_from_depth(uv: vec2<f32>, d: f32) -> f32 {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let vp = u.inv_proj * ndc;
    return -vp.z / max(vp.w, 1e-6);
}

// Milestone 7: Centimeter-scale Screen-Space Contact Shadows along top 2 dominant lights!
// Grounds every bench leg, phone booth base, Walkman, bollard, curb & turntable foot into the scene!
fn eval_contact_shadow(uv: vec2<f32>, wp: vec3<f32>, wnrm: vec3<f32>, pixel: vec2<f32>) -> f32 {
    let count = min(u32(u.fog_vol_params.w + 0.5), MAX_LIGHTS);
    if (count == 0u) {
        return 1.0;
    }
    // Find up to 2 strongest nearby lights affecting this world point
    var best_idx0 = -1;
    var best_w0 = 0.0;
    var best_idx1 = -1;
    var best_w1 = 0.0;
    for (var i = 0u; i < count; i++) {
        let l = light_buf.lights[i];
        let kind = u32(l.pos_type.w + 0.5);
        let lum = max(l.color_int.r, max(l.color_int.g, l.color_int.b)) * l.color_int.w;
        var w = 0.0;
        if (kind == 0u) {
            w = lum * 1.4;
        } else {
            let d = length(l.pos_type.xyz - wp);
            let rng = max(l.dir_range.w, 1.0);
            if (d < rng) {
                w = lum / (d * d + 0.5);
            }
        }
        if (w > best_w0) {
            best_w1 = best_w0; best_idx1 = best_idx0;
            best_w0 = w; best_idx0 = i32(i);
        } else if (w > best_w1) {
            best_w1 = w; best_idx1 = i32(i);
        }
    }

    let noise = ign(pixel);
    var total_vis = 0.0;
    var total_w = 0.0;
    let idxs = array<i32, 2>(best_idx0, best_idx1);
    let ws = array<f32, 2>(best_w0, best_w1);

    for (var k = 0; k < 2; k++) {
        let li = idxs[k];
        if (li < 0 || ws[k] <= 0.001) {
            continue;
        }
        let light = light_buf.lights[u32(li)];
        let kind = u32(light.pos_type.w + 0.5);
        var l_dir: vec3<f32>;
        var max_march = 0.72;
        if (kind == 0u) {
            l_dir = normalize(-light.dir_range.xyz);
        } else {
            let to_l = light.pos_type.xyz - wp;
            let ld = length(to_l);
            l_dir = to_l / max(ld, 0.05);
            max_march = min(0.72, ld * 0.45);
        }
        var vis = 1.0;
        let steps = select(10u, 6u, u.clip_planes.z < 0.5);
        let center_z = -(u.view * vec4<f32>(wp, 1.0)).z;
        let thick_max = clamp(center_z * 0.036, 0.07, 0.26);
        let dz_min = 0.020 + center_z * 0.006;
        let start_wp = wp + wnrm * (0.018 + center_z * 0.004);
        for (var s = 1u; s <= steps; s++) {
            let frac = (f32(s) - 0.35 + 0.45 * noise) / f32(steps);
            let sp = start_wp + l_dir * (frac * max_march);
            let clip = u.view_proj * vec4<f32>(sp, 1.0);
            if (clip.w <= 0.05) {
                break;
            }
            let ndc = clip.xyz / clip.w;
            let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
            if (suv.x < 0.002 || suv.x > 0.998 || suv.y < 0.002 || suv.y > 0.998) {
                break;
            }
            let sd = load_depth_uv(suv);
            if (sd < 0.9999) {
                let ray_z = -(u.view * vec4<f32>(sp, 1.0)).z;
                let scene_z = view_z_from_depth(suv, sd);
                let dz = ray_z - scene_z;
                if (dz > dz_min && dz < thick_max) {
                    let fade = 1.0 - frac * 0.60;
                    vis = min(vis, 1.0 - 0.56 * fade);
                }
            }
        }
        total_vis += vis * ws[k];
        total_w += ws[k];
    }
    return select(1.0, total_vis / max(total_w, 1e-4), total_w > 0.0);
}

@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    var hdr = textureSampleLevel(hdr_tex, lin_sampler, in.uv, 0.0).rgb;
    let gtao_rg = textureSampleLevel(gtao_tex, lin_sampler, in.uv, 0.0).rg;
    let ao = gtao_rg.r;
    let sky_vis = gtao_rg.g;
    let ssr = textureSampleLevel(ssr_tex, lin_sampler, in.uv, 0.0);
    let ssgi = textureSampleLevel(ssgi_tex, lin_sampler, in.uv, 0.0).rgb;
    let alb_met = textureSampleLevel(albedo_metallic_tex, lin_sampler, in.uv, 0.0);
    let nrm_rgh = textureSampleLevel(normal_rough_tex, lin_sampler, in.uv, 0.0);
    let d0 = load_depth_uv(in.uv);

    // Smooth 9-tap 3x3 tent upsample of half-res volumetric scattering (eliminates half-res IGN dither grain!)
    let ht = u.res_params.zw * 2.0;
    var vol = textureSampleLevel(vol_tex, lin_sampler, in.uv, 0.0).rgb * 4.0;
    vol += textureSampleLevel(vol_tex, lin_sampler, clamp(in.uv + vec2<f32>( ht.x,  0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 2.0;
    vol += textureSampleLevel(vol_tex, lin_sampler, clamp(in.uv + vec2<f32>(-ht.x,  0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 2.0;
    vol += textureSampleLevel(vol_tex, lin_sampler, clamp(in.uv + vec2<f32>( 0.0,  ht.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 2.0;
    vol += textureSampleLevel(vol_tex, lin_sampler, clamp(in.uv + vec2<f32>( 0.0, -ht.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb * 2.0;
    vol += textureSampleLevel(vol_tex, lin_sampler, clamp(in.uv + vec2<f32>( ht.x,  ht.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    vol += textureSampleLevel(vol_tex, lin_sampler, clamp(in.uv + vec2<f32>(-ht.x,  ht.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    vol += textureSampleLevel(vol_tex, lin_sampler, clamp(in.uv + vec2<f32>( ht.x, -ht.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    vol += textureSampleLevel(vol_tex, lin_sampler, clamp(in.uv + vec2<f32>(-ht.x, -ht.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
    vol /= 16.0;

    // Apply Multi-Bounce Colored GTAO + Indoor Sky-Visibility Modulation + Contact Shadows
    let lum = max(hdr.r, max(hdr.g, hdr.b));
    let emissive_protect = smoothstep(0.95, 2.6, lum);
    let colored_ao = mix(gtao_multi_bounce(ao, hdr), vec3<f32>(1.0), emissive_protect);

    var contact_vis = 1.0;
    var indoor_sky_mod = 1.0;
    if (d0 < 0.9999 && emissive_protect < 0.85 && u.fx_params.x > 0.01) {
        let wp = world_pos_from_depth(in.uv, d0);
        let wnrm = select(vec3<f32>(0.0, 1.0, 0.0), normalize(nrm_rgh.xyz), dot(nrm_rgh.xyz, nrm_rgh.xyz) > 0.05);
        contact_vis = mix(eval_contact_shadow(in.uv, wp, wnrm, in.pos.xy), 1.0, emissive_protect);
        // Geometry-driven indoor enclosure attenuation: softens over-bright outdoor sky IBL inside walled rooms
        // while preserving sunlit direct pools (high lum) and open outdoor sky (sky_vis ~ 1.0).
        let shadow_ambient_mask = 1.0 - smoothstep(0.45, 1.55, lum);
        indoor_sky_mod = mix(1.0, mix(0.38, 1.0, sky_vis), shadow_ambient_mask * 0.88);
    }

    hdr = hdr * colored_ao * contact_vis * indoor_sky_mod;

    // Add Screen-Space Indirect Color Bounce (SSGI), softly modulated by AO (stronger inside rooms!)
    if (d0 < 0.9999) {
        let bounce_boost = mix(1.48, 0.95, sky_vis);
        hdr += ssgi * mix(0.45, 1.0, ao) * (1.0 - emissive_protect * 0.7) * bounce_boost;
    }

    // M12 Physically F0-Tinted Metallic & Dielectric SSR Reflection Composite (preserves direct highlights!)
    if (d0 < 0.9999 && ssr.a > 0.002) {
        let metallic = clamp(alb_met.a, 0.0, 1.0);
        let roughness = clamp(nrm_rgh.a, 0.02, 1.0);
        let metal_tint = mix(vec3<f32>(1.0), clamp(alb_met.rgb, vec3<f32>(0.08), vec3<f32>(1.0)), metallic);
        let tinted_ssr = ssr.rgb * metal_tint;
        // Preserve crisp direct specular hotspots (> 1.8 HDR) while replacing indirect specular lobes cleanly
        let spec_hotspot_keep = 1.0 - smoothstep(1.8, 4.5, lum) * 0.65;
        let metal_refl_gain = mix(0.82, 0.94, metallic) * (1.0 - smoothstep(0.10, 0.56, roughness) * 0.35);
        let w_ssr = clamp(ssr.a * metal_refl_gain * spec_hotspot_keep, 0.0, 0.90);
        hdr = mix(hdr, tinted_ssr, w_ssr);
    }

    // Add smooth volumetric light scattering
    hdr += vol;

    return vec4<f32>(hdr, 1.0);
}
