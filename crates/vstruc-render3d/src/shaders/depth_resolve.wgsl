// Resolves 1x or 4x MSAA Depth32Float buffer into an exact 1x R32Float NDC depth texture
// for GTAO, SSR, Volumetric Fog, and Physical Bokeh DoF.

@group(0) @binding(0) var depth_1x: texture_depth_2d;
@group(0) @binding(1) var depth_msaa: texture_depth_multisampled_2d;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: VsOut;
    out.pos = vec4<f32>(pts[vi], 0.0, 1.0);
    return out;
}

@fragment
fn fs_resolve_1x(in: VsOut) -> @location(0) f32 {
    let coord = vec2<i32>(in.pos.xy);
    return textureLoad(depth_1x, coord, 0);
}

@fragment
fn fs_resolve_msaa(in: VsOut) -> @location(0) f32 {
    let coord = vec2<i32>(in.pos.xy);
    // Use min (closest foreground sample) across 4 MSAA subsamples to prevent background bleeding
    let d0 = textureLoad(depth_msaa, coord, 0);
    let d1 = textureLoad(depth_msaa, coord, 1);
    let d2 = textureLoad(depth_msaa, coord, 2);
    let d3 = textureLoad(depth_msaa, coord, 3);
    return min(min(d0, d1), min(d2, d3));
}
