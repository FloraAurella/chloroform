// Depth-only shadow caster pass (supports rigid meshes, GPU instancing, wind sway, skeletal skinning, and morph targets).

struct ShadowLightUniform {
    light_vp: mat4x4<f32>,
    wind_params: vec4<f32>, // x = wind_dir.x, y = wind_dir.z, z = wind_speed, w = wind_gust
    time_pad: vec4<f32>,    // x = time_sec, yzw = 0
}

struct GpuInstanceData {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
}

struct ObjectUniform {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    flags: vec4<u32>,    // x = skin_offset OR instance_base, y = bit0:use_skin | bit1:use_instancing, z = morph_count, w = vertex_count
    wind_sway: vec4<f32>,// x = amplitude_m, y = frequency_hz, z = stiffness, w = height_exponent
}

struct MorphDelta {
    d_pos: vec4<f32>,
    d_norm: vec4<f32>,
}

@group(0) @binding(0) var<uniform> light: ShadowLightUniform;
@group(1) @binding(0) var<uniform> obj: ObjectUniform;
@group(1) @binding(1) var<storage, read> joint_mats: array<mat4x4<f32>>;
@group(1) @binding(2) var<storage, read> morph_deltas: array<MorphDelta>;
@group(1) @binding(3) var<storage, read> morph_weights: array<f32>;
@group(1) @binding(4) var<storage, read> instance_mats: array<GpuInstanceData>;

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

fn eval_wind_offset_shadow(local_pos: vec3<f32>, world_pos: vec3<f32>, wind_p: vec4<f32>, sway: vec4<f32>, t_sec: f32) -> vec3<f32> {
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

@vertex
fn vs_main(in: VertexIn) -> @builtin(position) vec4<f32> {
    var pos = in.position;

    // Apply morph targets (blendshapes)
    let m_count = obj.flags.z;
    let v_count = obj.flags.w;
    for (var m = 0u; m < m_count; m++) {
        let w = morph_weights[m];
        if (abs(w) > 0.0001) {
            pos += morph_deltas[m * v_count + in.vertex_index].d_pos.xyz * w;
        }
    }

    var model_m = obj.model;
    if ((obj.flags.y & 2u) != 0u) {
        model_m = instance_mats[obj.flags.x + in.instance_index].model;
    }

    var world_pos: vec4<f32>;
    if ((obj.flags.y & 1u) != 0u) {
        let base = obj.flags.x;
        let skin = joint_mats[base + in.joints.x] * in.weights.x
                 + joint_mats[base + in.joints.y] * in.weights.y
                 + joint_mats[base + in.joints.z] * in.weights.z
                 + joint_mats[base + in.joints.w] * in.weights.w;
        world_pos = model_m * (skin * vec4<f32>(pos, 1.0));
    } else {
        world_pos = model_m * vec4<f32>(pos, 1.0);
    }

    if (obj.wind_sway.x > 0.0001 && light.wind_params.z > 0.001) {
        let w_off = eval_wind_offset_shadow(pos, world_pos.xyz, light.wind_params, obj.wind_sway, light.time_pad.x);
        world_pos = vec4<f32>(world_pos.xyz + w_off, 1.0);
    }

    return light.light_vp * world_pos;
}
