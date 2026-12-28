// Depth-only shadow caster pass (supports rigid meshes, GPU skeletal skinning, and morph targets).

struct ShadowLightUniform {
    light_vp: mat4x4<f32>,
}

struct ObjectUniform {
    model: mat4x4<f32>,
    normal_mat: mat4x4<f32>,
    flags: vec4<u32>, // x = skin_offset, y = use_skin, z = morph_count, w = vertex_count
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

struct VertexIn {
    @builtin(vertex_index) vertex_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) tangent: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) joints: vec4<u32>,
    @location(5) weights: vec4<f32>,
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

    var world_pos: vec4<f32>;
    if (obj.flags.y != 0u) {
        let base = obj.flags.x;
        let skin = joint_mats[base + in.joints.x] * in.weights.x
                 + joint_mats[base + in.joints.y] * in.weights.y
                 + joint_mats[base + in.joints.z] * in.weights.z
                 + joint_mats[base + in.joints.w] * in.weights.w;
        world_pos = obj.model * (skin * vec4<f32>(pos, 1.0));
    } else {
        world_pos = obj.model * vec4<f32>(pos, 1.0);
    }

    return light.light_vp * world_pos;
}
