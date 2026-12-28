// Final HDR -> LDR Cinema Post-Processing Pass:
// Chromatic aberration -> HDR Bloom combine -> Physical Exposure -> AgX / ACES / Reinhard Tone Mapping
// -> Saturation / Contrast -> Optical Lens Vignette -> sRGB output.

struct PostUniforms {
    params0: vec4<f32>, // x = exposure_mult, y = bloom_intensity, z = vignette, w = chroma_aberration
    params1: vec4<f32>, // x = tone_map_mode (0=AgX, 1=ACES, 2=Reinhard), y = saturation, z = contrast, w = unused
}

@group(0) @binding(0) var<uniform> post: PostUniforms;
@group(0) @binding(1) var hdr_tex: texture_2d<f32>;
@group(0) @binding(2) var bloom_tex: texture_2d<f32>;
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

// Troy Sobotka / Blender AgX Filmic Tone Mapping (minimal analytical polynomial fit)
fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return   15.5     * x4 * x2
           - 40.14    * x4 * x
           + 31.96    * x4
           - 6.868    * x2 * x
           + 0.4298   * x2
           + 0.1191   * x
           - 0.00232;
}

fn tonemap_agx(color_in: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.842479062253094,  0.0423282422610123, 0.0423756549057051),
        vec3<f32>(0.0784335999999992, 0.878468636469772,  0.0784336),
        vec3<f32>(0.0792237451477643, 0.0791661274605434, 0.879142973793104),
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>( 1.19687900512017,   -0.0528968517574562, -0.0529716355144438),
        vec3<f32>(-0.0980208811401368,  1.15190312990417,   -0.0980434501171241),
        vec3<f32>(-0.0990297440797205, -0.0989611768448433,  1.15107367264116),
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;

    var val = agx_mat * max(color_in, vec3<f32>(1e-6));
    val = clamp(log2(val), vec3<f32>(min_ev), vec3<f32>(max_ev));
    val = (val - vec3<f32>(min_ev)) / (max_ev - min_ev);
    val = agx_default_contrast_approx(val);
    val = agx_mat_inv * val;
    // AgX output is already roughly sRGB-encoded perceptual curve -> convert back to linear for grading
    return pow(clamp(val, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}

fn tonemap_aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3<f32>(0.0031308)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let centered = in.uv - vec2<f32>(0.5, 0.5);
    let dist2 = dot(centered, centered);
    let ca = post.params0.w * dist2 * 2.5;

    let r = textureSample(hdr_tex, lin_sampler, in.uv + centered * ca).r;
    let g = textureSample(hdr_tex, lin_sampler, in.uv).g;
    let b = textureSample(hdr_tex, lin_sampler, in.uv - centered * ca).b;
    let bloom = textureSample(bloom_tex, lin_sampler, in.uv).rgb;

    var hdr = (vec3<f32>(r, g, b) + bloom * post.params0.y) * post.params0.x;

    // Tone mapping
    let mode = u32(post.params1.x + 0.5);
    var col: vec3<f32>;
    if (mode == 0u) {
        col = tonemap_agx(hdr);
    } else if (mode == 1u) {
        col = tonemap_aces(hdr);
    } else {
        col = hdr / (vec3<f32>(1.0) + hdr);
    }

    // Saturation & contrast in linear space
    let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = mix(vec3<f32>(luma), col, post.params1.y);
    col = clamp((col - vec3<f32>(0.18)) * post.params1.z + vec3<f32>(0.18), vec3<f32>(0.0), vec3<f32>(1.0));

    // Optical lens vignette
    let vig = 1.0 - post.params0.z * clamp(dist2 * 2.2, 0.0, 1.0);
    col *= clamp(vig, 0.15, 1.0);

    return vec4<f32>(linear_to_srgb(col), 1.0);
}
