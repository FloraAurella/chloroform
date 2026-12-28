// Fullscreen HDR Skybox Pass (MRT output: writes sky HDR + sentinel normal=(0,0,0), roughness=1.0).

struct FrameUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    fog_color_density: vec4<f32>,
    fog_params: vec4<f32>,
    dir_light_vp: mat4x4<f32>,
    spot_light_vp: mat4x4<f32>,
    shadow_params: vec4<f32>,
    extra_params: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(0) @binding(1) var env_cube: texture_cube<f32>;
@group(0) @binding(2) var env_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

struct FsOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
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
    out.pos = vec4<f32>(p, 0.99999, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> FsOut {
    let world_far = frame.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let dir = normalize(world_far.xyz / world_far.w - frame.camera_pos.xyz);
    var col = textureSample(env_cube, env_sampler, dir).rgb;

    let fog_d = frame.fog_color_density.w;
    if (fog_d > 0.0001) {
        let horizon = pow(1.0 - clamp(abs(dir.y), 0.0, 1.0), 3.0);
        let fog_amount = clamp(horizon * (1.0 - exp(-fog_d * 48.0)), 0.0, 0.92);
        col = mix(col, frame.fog_color_density.rgb, fog_amount);
    }
    var out: FsOut;
    out.hdr_color = vec4<f32>(col, 1.0);
    out.normal_rough = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    return out;
}
