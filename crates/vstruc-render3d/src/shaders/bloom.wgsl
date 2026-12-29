// Dual-Kawase HDR Bloom + M6 Black Pro-Mist / Halation Diffusion & Anamorphic Horizontal Streak Passes.

struct BloomParams {
    texel_size: vec2<f32>,
    threshold: f32,
    knee: f32,
}

@group(0) @binding(0) var<uniform> params: BloomParams;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var lin_sampler: sampler;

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

@fragment
fn fs_prefilter(in: VsOut) -> @location(0) vec4<f32> {
    let t = params.texel_size;
    let c = (
        textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x, -t.y)).rgb +
        textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x, -t.y)).rgb +
        textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x,  t.y)).rgb +
        textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x,  t.y)).rgb
    ) * 0.25;
    let lum = max(c.r, max(c.g, c.b));
    let soft = clamp(lum - params.threshold + params.knee, 0.0, 2.0 * params.knee);
    let contrib = max(lum - params.threshold, (soft * soft) / max(4.0 * params.knee, 1e-4)) / max(lum, 1e-4);
    return vec4<f32>(min(c * contrib, vec3<f32>(24.0)), 1.0);
}

// M6: Low-threshold soft optical diffusion prefilter for Black Pro-Mist, 35mm Halation & Clarity
@fragment
fn fs_promist_prefilter(in: VsOut) -> @location(0) vec4<f32> {
    let t = params.texel_size * 1.6;
    var c = textureSample(src_tex, lin_sampler, in.uv).rgb * 2.0;
    c += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x, -t.y)).rgb;
    c += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x, -t.y)).rgb;
    c += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x,  t.y)).rgb;
    c += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x,  t.y)).rgb;
    c /= 6.0;
    // Soft rolloff preserving midtone/highlight creamy glow without blowing up dark shadows
    let lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let mask = smoothstep(params.threshold, params.threshold + max(params.knee, 0.25), lum);
    return vec4<f32>(min(c * (0.28 + 0.72 * mask), vec3<f32>(16.0)), 1.0);
}

// M6: Wide 1D Horizontal Anamorphic Lens Flare Streak Pass (silky continuous 17-tap kernel)
@fragment
fn fs_anamorphic_streak(in: VsOut) -> @location(0) vec4<f32> {
    let step_x = params.texel_size.x * max(params.threshold, 1.0);
    let weights = array<f32, 9>(0.162, 0.148, 0.124, 0.098, 0.072, 0.050, 0.032, 0.019, 0.010);
    var acc = textureSample(src_tex, lin_sampler, in.uv).rgb * weights[0];
    var w_sum = weights[0];
    for (var i = 1; i < 9; i++) {
        let dx = step_x * f32(i) * 1.12;
        let w = weights[i];
        acc += textureSample(src_tex, lin_sampler, clamp(in.uv + vec2<f32>( dx, 0.0), vec2<f32>(0.0), vec2<f32>(1.0))).rgb * w;
        acc += textureSample(src_tex, lin_sampler, clamp(in.uv + vec2<f32>(-dx, 0.0), vec2<f32>(0.0), vec2<f32>(1.0))).rgb * w;
        w_sum += w * 2.0;
    }
    return vec4<f32>(min(acc / max(w_sum, 1e-4), vec3<f32>(18.0)), 1.0);
}

@fragment
fn fs_downsample(in: VsOut) -> @location(0) vec4<f32> {
    let t = params.texel_size;
    var sum = textureSample(src_tex, lin_sampler, in.uv).rgb * 4.0;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x, -t.y)).rgb;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x, -t.y)).rgb;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x,  t.y)).rgb;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x,  t.y)).rgb;
    return vec4<f32>(sum * 0.125, 1.0);
}

@fragment
fn fs_upsample(in: VsOut) -> @location(0) vec4<f32> {
    let t = params.texel_size;
    var sum = vec3<f32>(0.0);
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x * 2.0, 0.0)).rgb;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x,  t.y)).rgb * 2.0;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( 0.0,  t.y * 2.0)).rgb;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x,  t.y)).rgb * 2.0;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x * 2.0, 0.0)).rgb;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( t.x, -t.y)).rgb * 2.0;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>( 0.0, -t.y * 2.0)).rgb;
    sum += textureSample(src_tex, lin_sampler, in.uv + vec2<f32>(-t.x, -t.y)).rgb * 2.0;
    return vec4<f32>(sum / 12.0, 1.0);
}
