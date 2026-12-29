// Physical Optical Bokeh Depth of Field (Thin-Lens CoC + Golden-Angle Vogel Disk Gather).

struct ScreenFxUniforms {
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    dir_light_vp: mat4x4<f32>,
    spot_light_vp: mat4x4<f32>,
    cam_pos_time: vec4<f32>,
    res_params: vec4<f32>,
    fog_color_density: vec4<f32>,
    fog_vol_params: vec4<f32>,
    fx_params: vec4<f32>,
    dof_params: vec4<f32>,       // x = focal_mm, y = aperture_fstop, z = focus_dist_m, w = max_blur_px
    clip_planes: vec4<f32>,
    wind_flow: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: ScreenFxUniforms;
@group(0) @binding(1) var src_hdr: texture_2d<f32>;
@group(0) @binding(2) var depth_tex: texture_2d<f32>;
@group(0) @binding(3) var lin_sampler: sampler;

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

fn load_depth_uv(uv: vec2<f32>) -> f32 {
    let max_c = vec2<i32>(i32(u.res_params.x) - 1, i32(u.res_params.y) - 1);
    let c = clamp(vec2<i32>(uv * u.res_params.xy), vec2<i32>(0), max_c);
    return textureLoad(depth_tex, c, 0).r;
}

fn linear_z_m(uv: vec2<f32>) -> f32 {
    let d = load_depth_uv(uv);
    if (d >= 0.9999) {
        return u.clip_planes.y;
    }
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let vp = u.inv_proj * ndc;
    return max(-vp.z / max(vp.w, 1e-6), u.clip_planes.x);
}

fn compute_coc_px(z_m: f32) -> f32 {
    let f_m = u.dof_params.x * 0.001; // focal length in meters
    let fstop = u.dof_params.y;
    let focus_m = max(u.dof_params.z, f_m + 0.15);
    let max_px = u.dof_params.w * (u.res_params.y / 720.0);
    // Physical thin-lens circle of confusion on 24mm sensor height
    let aperture_diam = f_m / max(fstop, 0.7);
    let coc_m = abs(aperture_diam * (f_m * (z_m - focus_m)) / max(z_m * (focus_m - f_m), 1e-4));
    let coc_px = (coc_m / 0.024) * u.res_params.y;
    return clamp(coc_px, 0.0, max_px);
}

@fragment
fn fs_dof(in: VsOut) -> @location(0) vec4<f32> {
    let center = textureSampleLevel(src_hdr, lin_sampler, in.uv, 0.0).rgb;
    if (u.dof_params.y <= 0.05 || u.clip_planes.z < 0.5) {
        return vec4<f32>(center, 1.0);
    }

    let z0 = linear_z_m(in.uv);
    let coc0 = compute_coc_px(z0);
    if (coc0 < 0.45) {
        return vec4<f32>(center, 1.0);
    }

    let samples = 28u;
    let golden_angle = 2.39996323;
    let texel = u.res_params.zw;
    var acc = center;
    var wsum = 1.0;

    for (var i = 1u; i <= samples; i++) {
        let r = sqrt((f32(i) + 0.5) / f32(samples)) * coc0;
        let theta = f32(i) * golden_angle;
        let offset = vec2<f32>(cos(theta), sin(theta)) * r * texel;
        let suv = clamp(in.uv + offset, vec2<f32>(0.0), vec2<f32>(1.0));
        let sz = linear_z_m(suv);
        let scoc = compute_coc_px(sz);

        // Prevent sharp foreground edges from leaking onto blurred background
        var w = select(1.0, clamp(scoc / max(coc0, 0.5), 0.15, 1.0), sz < z0 - 0.15);
        let sc = textureSampleLevel(src_hdr, lin_sampler, suv, 0.0).rgb;
        // Highlight bokeh energy preservation
        let lum = max(sc.r, max(sc.g, sc.b));
        w *= 1.0 + clamp(lum - 0.8, 0.0, 3.0) * 0.35;

        acc += sc * w;
        wsum += w;
    }

    return vec4<f32>(acc / max(wsum, 1e-4), 1.0);
}
