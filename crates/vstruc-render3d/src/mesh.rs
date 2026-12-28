//! Interleaved PBR vertex format (with GPU skinning & morph target support) + procedural mesh builders.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

/// Standard vertex format shared across procedural meshes and glTF 2.0 assets.
/// Includes skeletal joint indices & weights so rigged characters work natively on GPU.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex3d {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// XYZ tangent direction, W = bitangent handedness sign (+1 or -1).
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub joints: [u32; 4],
    pub weights: [f32; 4],
}

impl Vertex3d {
    pub const fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: &[wgpu::VertexAttribute] = &[
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 12,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 24,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 40,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 48,
                shader_location: 4,
                format: wgpu::VertexFormat::Uint32x4,
            },
            wgpu::VertexAttribute {
                offset: 64,
                shader_location: 5,
                format: wgpu::VertexFormat::Float32x4,
            },
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex3d>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: ATTRS,
        }
    }

    pub fn simple(position: Vec3, normal: Vec3, tangent: Vec4, uv: Vec2) -> Self {
        Self {
            position: position.to_array(),
            normal: normal.normalize_or(Vec3::Y).to_array(),
            tangent: tangent.to_array(),
            uv: uv.to_array(),
            joints: [0, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }
    }
}

/// Per-vertex morph target displacement stored in a GPU storage buffer (for ARKit 52 Blendshapes / glTF morph targets).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct MorphDeltaGpu {
    pub d_pos: [f32; 4],
    pub d_norm: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct CpuMesh {
    pub name: String,
    pub vertices: Vec<Vertex3d>,
    pub indices: Vec<u32>,
    /// Optional morph targets: outer Vec = target index, inner Vec = per-vertex deltas (len == vertices.len()).
    pub morph_targets: Vec<(String, Vec<MorphDeltaGpu>)>,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
}

impl CpuMesh {
    pub fn from_parts(name: impl Into<String>, vertices: Vec<Vertex3d>, indices: Vec<u32>) -> Self {
        let (aabb_min, aabb_max) = compute_aabb(&vertices);
        Self {
            name: name.into(),
            vertices,
            indices,
            morph_targets: Vec::new(),
            aabb_min,
            aabb_max,
        }
    }
}

pub fn compute_aabb(vertices: &[Vertex3d]) -> (Vec3, Vec3) {
    if vertices.is_empty() {
        return (Vec3::ZERO, Vec3::ZERO);
    }
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for v in vertices {
        let p = Vec3::from_array(v.position);
        mn = mn.min(p);
        mx = mx.max(p);
    }
    (mn, mx)
}

/// Computes orthonormal tangent vectors for indexed triangle meshes (when glTF omits `TANGENT`).
pub fn compute_tangents(vertices: &mut [Vertex3d], indices: &[u32]) {
    let mut tan1 = vec![Vec3::ZERO; vertices.len()];
    let mut tan2 = vec![Vec3::ZERO; vertices.len()];

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            continue;
        }
        let p0 = Vec3::from_array(vertices[i0].position);
        let p1 = Vec3::from_array(vertices[i1].position);
        let p2 = Vec3::from_array(vertices[i2].position);
        let w0 = Vec2::from_array(vertices[i0].uv);
        let w1 = Vec2::from_array(vertices[i1].uv);
        let w2 = Vec2::from_array(vertices[i2].uv);

        let e1 = p1 - p0;
        let e2 = p2 - p0;
        let du1 = w1.x - w0.x;
        let dv1 = w1.y - w0.y;
        let du2 = w2.x - w0.x;
        let dv2 = w2.y - w0.y;
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-8 {
            continue;
        }
        let r = 1.0 / det;
        let sdir = (e1 * dv2 - e2 * dv1) * r;
        let tdir = (e2 * du1 - e1 * du2) * r;
        tan1[i0] += sdir;
        tan1[i1] += sdir;
        tan1[i2] += sdir;
        tan2[i0] += tdir;
        tan2[i1] += tdir;
        tan2[i2] += tdir;
    }

    for i in 0..vertices.len() {
        let n = Vec3::from_array(vertices[i].normal).normalize_or(Vec3::Y);
        let t = tan1[i];
        let ortho = (t - n * n.dot(t)).normalize_or_zero();
        let tangent = if ortho.length_squared() > 1e-6 {
            ortho
        } else {
            let fallback = if n.y.abs() < 0.99 { Vec3::Y } else { Vec3::X };
            n.cross(fallback).normalize()
        };
        let handedness = if n.cross(t).dot(tan2[i]) < 0.0 {
            -1.0
        } else {
            1.0
        };
        vertices[i].tangent = [tangent.x, tangent.y, tangent.z, handedness];
    }
}

/// Builds a horizontal XZ ground plane centered at origin with world-scaled UVs.
pub fn make_plane(width: f32, depth: f32, uv_repeat_x: f32, uv_repeat_z: f32) -> CpuMesh {
    let hw = width * 0.5;
    let hd = depth * 0.5;
    let n = Vec3::Y;
    let t = Vec4::new(1.0, 0.0, 0.0, 1.0);
    let vertices = vec![
        Vertex3d::simple(Vec3::new(-hw, 0.0, hd), n, t, Vec2::new(0.0, uv_repeat_z)),
        Vertex3d::simple(
            Vec3::new(hw, 0.0, hd),
            n,
            t,
            Vec2::new(uv_repeat_x, uv_repeat_z),
        ),
        Vertex3d::simple(Vec3::new(hw, 0.0, -hd), n, t, Vec2::new(uv_repeat_x, 0.0)),
        Vertex3d::simple(Vec3::new(-hw, 0.0, -hd), n, t, Vec2::new(0.0, 0.0)),
    ];
    let indices = vec![0, 1, 2, 0, 2, 3];
    CpuMesh::from_parts("plane", vertices, indices)
}

/// Builds a box centered at origin where every face maps UVs cleanly in `[0..1] x [0..1]`
/// (ideal for framed signboards, lit curtain windows, posters, and screens).
pub fn make_unit_uv_box(sx: f32, sy: f32, sz: f32) -> CpuMesh {
    let mut m = make_box(sx, sy, sz, 1.0);
    // Reset each quad's 4 vertices to [0,1], [1,1], [1,0], [0,0]
    for quad in m.vertices.chunks_exact_mut(4) {
        quad[0].uv = [0.0, 1.0];
        quad[1].uv = [1.0, 1.0];
        quad[2].uv = [1.0, 0.0];
        quad[3].uv = [0.0, 0.0];
    }
    m.name = "unit_uv_box".into();
    m
}

/// Builds a box centered at origin with crisp per-face normals, tangents, and world-space UV tiling.
pub fn make_box(sx: f32, sy: f32, sz: f32, uv_per_meter: f32) -> CpuMesh {
    let hx = sx * 0.5;
    let hy = sy * 0.5;
    let hz = sz * 0.5;
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);

    let faces: [([Vec3; 4], Vec3, Vec3, f32, f32); 6] = [
        // +Z front
        (
            [
                Vec3::new(-hx, -hy, hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(-hx, hy, hz),
            ],
            Vec3::Z,
            Vec3::X,
            sx,
            sy,
        ),
        // -Z back
        (
            [
                Vec3::new(hx, -hy, -hz),
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, hy, -hz),
                Vec3::new(hx, hy, -hz),
            ],
            Vec3::NEG_Z,
            Vec3::NEG_X,
            sx,
            sy,
        ),
        // +X right
        (
            [
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(hx, hy, hz),
            ],
            Vec3::X,
            Vec3::NEG_Z,
            sz,
            sy,
        ),
        // -X left
        (
            [
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, -hy, hz),
                Vec3::new(-hx, hy, hz),
                Vec3::new(-hx, hy, -hz),
            ],
            Vec3::NEG_X,
            Vec3::Z,
            sz,
            sy,
        ),
        // +Y top
        (
            [
                Vec3::new(-hx, hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(-hx, hy, -hz),
            ],
            Vec3::Y,
            Vec3::X,
            sx,
            sz,
        ),
        // -Y bottom
        (
            [
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(-hx, -hy, hz),
            ],
            Vec3::NEG_Y,
            Vec3::X,
            sx,
            sz,
        ),
    ];

    for (pts, normal, tangent, uw, uh) in faces {
        let base = vertices.len() as u32;
        let u = (uw * uv_per_meter).max(0.25);
        let v = (uh * uv_per_meter).max(0.25);
        let t4 = Vec4::new(tangent.x, tangent.y, tangent.z, 1.0);
        vertices.push(Vertex3d::simple(pts[0], normal, t4, Vec2::new(0.0, v)));
        vertices.push(Vertex3d::simple(pts[1], normal, t4, Vec2::new(u, v)));
        vertices.push(Vertex3d::simple(pts[2], normal, t4, Vec2::new(u, 0.0)));
        vertices.push(Vertex3d::simple(pts[3], normal, t4, Vec2::new(0.0, 0.0)));
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    CpuMesh::from_parts("box", vertices, indices)
}

/// Builds a UV sphere centered at origin.
pub fn make_sphere(radius: f32, rings: u32, sectors: u32) -> CpuMesh {
    let rings = rings.max(8);
    let sectors = sectors.max(12);
    let mut vertices = Vec::with_capacity(((rings + 1) * (sectors + 1)) as usize);
    let mut indices = Vec::with_capacity((rings * sectors * 6) as usize);

    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * PI;
        let sin_phi = phi.sin();
        let cos_phi = phi.cos();
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * TAU;
            let nx = sin_phi * theta.cos();
            let ny = cos_phi;
            let nz = sin_phi * theta.sin();
            let normal = Vec3::new(nx, ny, nz);
            let tangent = Vec3::new(-theta.sin(), 0.0, theta.cos()).normalize_or(Vec3::X);
            vertices.push(Vertex3d::simple(
                normal * radius,
                normal,
                Vec4::new(tangent.x, tangent.y, tangent.z, 1.0),
                Vec2::new(u * 2.0, v),
            ));
        }
    }

    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let a = r * stride + s;
            let b = (r + 1) * stride + s;
            let c = (r + 1) * stride + (s + 1);
            let d = r * stride + (s + 1);
            indices.extend_from_slice(&[a, d, b, b, d, c]);
        }
    }

    CpuMesh::from_parts("sphere", vertices, indices)
}

/// Builds a vertical Y-axis cylinder centered at origin with top & bottom caps.
pub fn make_cylinder(radius_top: f32, radius_bottom: f32, height: f32, segments: u32) -> CpuMesh {
    let segments = segments.max(8);
    let hh = height * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    // Side wall
    let slope = (radius_bottom - radius_top) / height.max(1e-4);
    for i in 0..=segments {
        let u = i as f32 / segments as f32;
        let theta = u * TAU;
        let (st, ct) = theta.sin_cos();
        let n = Vec3::new(ct, slope, st).normalize();
        let t = Vec4::new(-st, 0.0, ct, 1.0);
        vertices.push(Vertex3d::simple(
            Vec3::new(ct * radius_bottom, -hh, st * radius_bottom),
            n,
            t,
            Vec2::new(u * 2.0, 1.0),
        ));
        vertices.push(Vertex3d::simple(
            Vec3::new(ct * radius_top, hh, st * radius_top),
            n,
            t,
            Vec2::new(u * 2.0, 0.0),
        ));
    }
    for i in 0..segments {
        let b0 = i * 2;
        let t0 = b0 + 1;
        let b1 = b0 + 2;
        let t1 = b0 + 3;
        indices.extend_from_slice(&[b0, t0, b1, b1, t0, t1]);
    }

    // Top cap
    let top_center = vertices.len() as u32;
    vertices.push(Vertex3d::simple(
        Vec3::new(0.0, hh, 0.0),
        Vec3::Y,
        Vec4::new(1.0, 0.0, 0.0, 1.0),
        Vec2::splat(0.5),
    ));
    let top_ring_start = vertices.len() as u32;
    for i in 0..=segments {
        let theta = (i as f32 / segments as f32) * TAU;
        let (st, ct) = theta.sin_cos();
        vertices.push(Vertex3d::simple(
            Vec3::new(ct * radius_top, hh, st * radius_top),
            Vec3::Y,
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            Vec2::new(0.5 + 0.5 * ct, 0.5 + 0.5 * st),
        ));
    }
    for i in 0..segments {
        indices.extend_from_slice(&[top_center, top_ring_start + i + 1, top_ring_start + i]);
    }

    // Bottom cap
    let bot_center = vertices.len() as u32;
    vertices.push(Vertex3d::simple(
        Vec3::new(0.0, -hh, 0.0),
        Vec3::NEG_Y,
        Vec4::new(1.0, 0.0, 0.0, 1.0),
        Vec2::splat(0.5),
    ));
    let bot_ring_start = vertices.len() as u32;
    for i in 0..=segments {
        let theta = (i as f32 / segments as f32) * TAU;
        let (st, ct) = theta.sin_cos();
        vertices.push(Vertex3d::simple(
            Vec3::new(ct * radius_bottom, -hh, st * radius_bottom),
            Vec3::NEG_Y,
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            Vec2::new(0.5 + 0.5 * ct, 0.5 + 0.5 * st),
        ));
    }
    for i in 0..segments {
        indices.extend_from_slice(&[bot_center, bot_ring_start + i, bot_ring_start + i + 1]);
    }

    CpuMesh::from_parts("cylinder", vertices, indices)
}

/// Builds a thin catenary power cable sagging between two 3D points.
pub fn make_cable(start: Vec3, end: Vec3, sag: f32, radius: f32, steps: u32) -> CpuMesh {
    let steps = steps.max(6);
    let ring = 5u32;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let p = start.lerp(end, t) - Vec3::Y * (4.0 * sag * t * (1.0 - t));
        let next_t = ((i + 1).min(steps) as f32) / steps as f32;
        let prev_t = (i.saturating_sub(1) as f32) / steps as f32;
        let p_next = start.lerp(end, next_t) - Vec3::Y * (4.0 * sag * next_t * (1.0 - next_t));
        let p_prev = start.lerp(end, prev_t) - Vec3::Y * (4.0 * sag * prev_t * (1.0 - prev_t));
        let dir = (p_next - p_prev).normalize_or(Vec3::X);
        let side = dir.cross(Vec3::Y).normalize_or(Vec3::Z);
        let up = side.cross(dir).normalize();

        for j in 0..=ring {
            let a = (j as f32 / ring as f32) * TAU;
            let n = (side * a.cos() + up * a.sin()).normalize();
            vertices.push(Vertex3d::simple(
                p + n * radius,
                n,
                Vec4::new(dir.x, dir.y, dir.z, 1.0),
                Vec2::new(t * 4.0, j as f32 / ring as f32),
            ));
        }
    }

    let stride = ring + 1;
    for i in 0..steps {
        for j in 0..ring {
            let a = i * stride + j;
            let b = (i + 1) * stride + j;
            let c = (i + 1) * stride + j + 1;
            let d = i * stride + j + 1;
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    CpuMesh::from_parts("cable", vertices, indices)
}

/// Builds a chamfered/beveled architectural box whose 12 edges and 8 corners catch realistic
/// specular rim highlights instead of razor-sharp synthetic CG edges.
pub fn make_beveled_box(sx: f32, sy: f32, sz: f32, bevel: f32, uv_per_meter: f32) -> CpuMesh {
    let b = bevel.min(sx * 0.25).min(sy * 0.25).min(sz * 0.25).max(0.002);
    let hx = sx * 0.5;
    let hy = sy * 0.5;
    let hz = sz * 0.5;
    let ix = (hx - b).max(0.001);
    let iy = (hy - b).max(0.001);
    let iz = (hz - b).max(0.001);

    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let mut push_quad = |p: [Vec3; 4], n: Vec3, u_axis: Vec3, v_axis: Vec3| {
        let base = vertices.len() as u32;
        let nn = n.normalize_or(Vec3::Y);
        let t = (u_axis - nn * nn.dot(u_axis)).normalize_or(Vec3::X);
        let t4 = Vec4::new(t.x, t.y, t.z, 1.0);
        for pt in p {
            let u = pt.dot(u_axis) * uv_per_meter;
            let v = -pt.dot(v_axis) * uv_per_meter;
            vertices.push(Vertex3d::simple(pt, nn, t4, Vec2::new(u, v)));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    // 6 main inset faces
    // +Z
    push_quad(
        [
            Vec3::new(-ix, -iy, hz),
            Vec3::new(ix, -iy, hz),
            Vec3::new(ix, iy, hz),
            Vec3::new(-ix, iy, hz),
        ],
        Vec3::Z,
        Vec3::X,
        Vec3::Y,
    );
    // -Z
    push_quad(
        [
            Vec3::new(ix, -iy, -hz),
            Vec3::new(-ix, -iy, -hz),
            Vec3::new(-ix, iy, -hz),
            Vec3::new(ix, iy, -hz),
        ],
        Vec3::NEG_Z,
        Vec3::NEG_X,
        Vec3::Y,
    );
    // +X
    push_quad(
        [
            Vec3::new(hx, -iy, iz),
            Vec3::new(hx, -iy, -iz),
            Vec3::new(hx, iy, -iz),
            Vec3::new(hx, iy, iz),
        ],
        Vec3::X,
        Vec3::NEG_Z,
        Vec3::Y,
    );
    // -X
    push_quad(
        [
            Vec3::new(-hx, -iy, -iz),
            Vec3::new(-hx, -iy, iz),
            Vec3::new(-hx, iy, iz),
            Vec3::new(-hx, iy, -iz),
        ],
        Vec3::NEG_X,
        Vec3::Z,
        Vec3::Y,
    );
    // +Y
    push_quad(
        [
            Vec3::new(-ix, hy, iz),
            Vec3::new(ix, hy, iz),
            Vec3::new(ix, hy, -iz),
            Vec3::new(-ix, hy, -iz),
        ],
        Vec3::Y,
        Vec3::X,
        Vec3::NEG_Z,
    );
    // -Y
    push_quad(
        [
            Vec3::new(-ix, -hy, -iz),
            Vec3::new(ix, -hy, -iz),
            Vec3::new(ix, -hy, iz),
            Vec3::new(-ix, -hy, iz),
        ],
        Vec3::NEG_Y,
        Vec3::X,
        Vec3::Z,
    );

    // 12 beveled edges
    // 4 top horizontal chamfers
    push_quad(
        [
            Vec3::new(-ix, iy, hz),
            Vec3::new(ix, iy, hz),
            Vec3::new(ix, hy, iz),
            Vec3::new(-ix, hy, iz),
        ],
        Vec3::new(0.0, 1.0, 1.0),
        Vec3::X,
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(ix, iy, -hz),
            Vec3::new(-ix, iy, -hz),
            Vec3::new(-ix, hy, -iz),
            Vec3::new(ix, hy, -iz),
        ],
        Vec3::new(0.0, 1.0, -1.0),
        Vec3::NEG_X,
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(hx, iy, iz),
            Vec3::new(hx, iy, -iz),
            Vec3::new(ix, hy, -iz),
            Vec3::new(ix, hy, iz),
        ],
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::NEG_Z,
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(-hx, iy, -iz),
            Vec3::new(-hx, iy, iz),
            Vec3::new(-ix, hy, iz),
            Vec3::new(-ix, hy, -iz),
        ],
        Vec3::new(-1.0, 1.0, 0.0),
        Vec3::Z,
        Vec3::Y,
    );

    // 4 bottom horizontal chamfers
    push_quad(
        [
            Vec3::new(-ix, -hy, iz),
            Vec3::new(ix, -hy, iz),
            Vec3::new(ix, -iy, hz),
            Vec3::new(-ix, -iy, hz),
        ],
        Vec3::new(0.0, -1.0, 1.0),
        Vec3::X,
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(ix, -hy, -iz),
            Vec3::new(-ix, -hy, -iz),
            Vec3::new(-ix, -iy, -hz),
            Vec3::new(ix, -iy, -hz),
        ],
        Vec3::new(0.0, -1.0, -1.0),
        Vec3::NEG_X,
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(ix, -hy, iz),
            Vec3::new(ix, -hy, -iz),
            Vec3::new(hx, -iy, -iz),
            Vec3::new(hx, -iy, iz),
        ],
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::NEG_Z,
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(-ix, -hy, -iz),
            Vec3::new(-ix, -hy, iz),
            Vec3::new(-hx, -iy, iz),
            Vec3::new(-hx, -iy, -iz),
        ],
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::Z,
        Vec3::Y,
    );

    // 4 vertical corner chamfers
    push_quad(
        [
            Vec3::new(ix, -iy, hz),
            Vec3::new(hx, -iy, iz),
            Vec3::new(hx, iy, iz),
            Vec3::new(ix, iy, hz),
        ],
        Vec3::new(1.0, 0.0, 1.0),
        Vec3::new(1.0, 0.0, -1.0).normalize(),
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(hx, -iy, -iz),
            Vec3::new(ix, -iy, -hz),
            Vec3::new(ix, iy, -hz),
            Vec3::new(hx, iy, -iz),
        ],
        Vec3::new(1.0, 0.0, -1.0),
        Vec3::new(-1.0, 0.0, -1.0).normalize(),
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(-ix, -iy, -hz),
            Vec3::new(-hx, -iy, -iz),
            Vec3::new(-hx, iy, -iz),
            Vec3::new(-ix, iy, -hz),
        ],
        Vec3::new(-1.0, 0.0, -1.0),
        Vec3::new(-1.0, 0.0, 1.0).normalize(),
        Vec3::Y,
    );
    push_quad(
        [
            Vec3::new(-hx, -iy, iz),
            Vec3::new(-ix, -iy, hz),
            Vec3::new(-ix, iy, hz),
            Vec3::new(-hx, iy, iz),
        ],
        Vec3::new(-1.0, 0.0, 1.0),
        Vec3::new(1.0, 0.0, 1.0).normalize(),
        Vec3::Y,
    );

    // 8 corner bevel triangles
    for &sx_s in &[-1.0f32, 1.0] {
        for &sy_s in &[-1.0f32, 1.0] {
            for &sz_s in &[-1.0f32, 1.0] {
                let p_x = Vec3::new(sx_s * hx, sy_s * iy, sz_s * iz);
                let p_y = Vec3::new(sx_s * ix, sy_s * hy, sz_s * iz);
                let p_z = Vec3::new(sx_s * ix, sy_s * iy, sz_s * hz);
                let n = Vec3::new(sx_s, sy_s, sz_s).normalize();
                let t = n.cross(Vec3::Y).normalize_or(Vec3::X);
                let t4 = Vec4::new(t.x, t.y, t.z, 1.0);
                let base = vertices.len() as u32;
                let tri = if sx_s * sy_s * sz_s > 0.0 {
                    [p_x, p_y, p_z]
                } else {
                    [p_x, p_z, p_y]
                };
                for pt in tri {
                    vertices.push(Vertex3d::simple(
                        pt,
                        n,
                        t4,
                        Vec2::new(pt.x * uv_per_meter, pt.y * uv_per_meter),
                    ));
                }
                indices.extend_from_slice(&[base, base + 1, base + 2]);
            }
        }
    }

    CpuMesh::from_parts("beveled_box", vertices, indices)
}

/// Builds a horizontal torus ring (ideal for brass inlays, pipe collars, and architectural details).
pub fn make_torus_ring(major_r: f32, minor_r: f32, segs: u32, tube_segs: u32) -> CpuMesh {
    let segs = segs.max(16);
    let tube_segs = tube_segs.max(8);
    let mut vertices = Vec::with_capacity(((segs + 1) * (tube_segs + 1)) as usize);
    let mut indices = Vec::with_capacity((segs * tube_segs * 6) as usize);

    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let phi = u * TAU;
        let (sp, cp) = phi.sin_cos();
        let center = Vec3::new(cp * major_r, 0.0, sp * major_r);
        let radial = Vec3::new(cp, 0.0, sp);
        let tangent = Vec3::new(-sp, 0.0, cp);
        for j in 0..=tube_segs {
            let v = j as f32 / tube_segs as f32;
            let theta = v * TAU;
            let (st, ct) = theta.sin_cos();
            let normal = (radial * ct + Vec3::Y * st).normalize();
            let pos = center + normal * minor_r;
            vertices.push(Vertex3d::simple(
                pos,
                normal,
                Vec4::new(tangent.x, tangent.y, tangent.z, 1.0),
                Vec2::new(u * 4.0, v),
            ));
        }
    }

    let stride = tube_segs + 1;
    for i in 0..segs {
        for j in 0..tube_segs {
            let a = i * stride + j;
            let b = (i + 1) * stride + j;
            let c = (i + 1) * stride + (j + 1);
            let d = i * stride + (j + 1);
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    CpuMesh::from_parts("torus_ring", vertices, indices)
}

/// Builds a parametric lofted wooden fishing boat hull (pointed raked bow at +Z, flared sheerline,
/// V-keel bilge, flat stern transom at -Z, plus enclosed deck) with smooth normals & tangents.
pub fn make_boat_hull(length: f32, beam: f32, depth: f32) -> CpuMesh {
    let stations = 24usize;
    let ring_pts = 15usize; // port sheer -> keel -> starboard sheer
    let mut vertices: Vec<Vertex3d> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let eval_station = |s_t: f32| -> (f32, f32, f32, f32) {
        // s_t in [0=stern -L/2, 1=bow +L/2]
        let z = (s_t - 0.5) * length;
        // Full beam amidships, tapered stern (0.68), sharp pointed bow (0.0)
        let width_profile = if s_t < 0.5 {
            let u = s_t / 0.5;
            0.68 + 0.32 * (u * std::f32::consts::FRAC_PI_2).sin()
        } else {
            let u = (s_t - 0.5) / 0.5;
            (1.0 - u.powf(1.55)).max(0.0)
        };
        let half_w = (beam * 0.5) * width_profile;
        // Graceful sheerline curve rising toward the bow and slightly at stern
        let sheer_y = depth * (0.42 + 0.24 * (s_t - 0.35).powi(2) + 0.16 * s_t.powi(3));
        // Keel rises slightly at very front bow stem
        let keel_y = -depth * (0.48 - 0.28 * s_t.powf(3.5));
        (z, half_w, sheer_y, keel_y)
    };

    // Outer hull skin loft
    for si in 0..=stations {
        let s_t = si as f32 / stations as f32;
        let (z, half_w, sheer_y, keel_y) = eval_station(s_t);
        for ri in 0..=ring_pts {
            let r_t = ri as f32 / ring_pts as f32; // 0 = port sheer, 0.5 = keel, 1 = stbd sheer
            let ang = (r_t - 0.5) * PI; // -PI/2 .. +PI/2
            let x = half_w * ang.sin();
            let y_blend = ang.cos().powf(0.75); // rounded bilge chine
            let y = sheer_y * (1.0 - y_blend) + keel_y * y_blend;
            let p = Vec3::new(x, y, z);
            vertices.push(Vertex3d::simple(
                p,
                Vec3::Y,
                Vec4::new(0.0, 0.0, 1.0, 1.0),
                Vec2::new(s_t * 2.0, r_t),
            ));
        }
    }

    let stride = (ring_pts + 1) as u32;
    for si in 0..stations as u32 {
        for ri in 0..ring_pts as u32 {
            let a = si * stride + ri;
            let b = (si + 1) * stride + ri;
            let c = (si + 1) * stride + (ri + 1);
            let d = si * stride + (ri + 1);
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    // Flat stern transom cap at si = 0
    let (z0, hw0, sy0, ky0) = eval_station(0.0);
    let stern_center = vertices.len() as u32;
    vertices.push(Vertex3d::simple(
        Vec3::new(0.0, (sy0 + ky0) * 0.5, z0),
        Vec3::NEG_Z,
        Vec4::new(1.0, 0.0, 0.0, 1.0),
        Vec2::splat(0.5),
    ));
    let stern_ring_base = vertices.len() as u32;
    for ri in 0..=ring_pts {
        let r_t = ri as f32 / ring_pts as f32;
        let ang = (r_t - 0.5) * PI;
        let x = hw0 * ang.sin();
        let y_blend = ang.cos().powf(0.75);
        let y = sy0 * (1.0 - y_blend) + ky0 * y_blend;
        vertices.push(Vertex3d::simple(
            Vec3::new(x, y, z0),
            Vec3::NEG_Z,
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            Vec2::new(r_t, 0.5),
        ));
    }
    for ri in 0..ring_pts as u32 {
        indices.extend_from_slice(&[stern_center, stern_ring_base + ri + 1, stern_ring_base + ri]);
    }

    // Wooden deck slightly below sheerline
    let deck_base = vertices.len() as u32;
    for si in 0..=stations {
        let s_t = si as f32 / stations as f32;
        let (z, half_w, sheer_y, _) = eval_station(s_t);
        let dy = sheer_y - depth * 0.10;
        let dw = half_w * 0.94;
        vertices.push(Vertex3d::simple(
            Vec3::new(-dw, dy, z),
            Vec3::Y,
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            Vec2::new(0.0, s_t * 3.0),
        ));
        vertices.push(Vertex3d::simple(
            Vec3::new(dw, dy, z),
            Vec3::Y,
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            Vec2::new(1.0, s_t * 3.0),
        ));
    }
    for si in 0..stations as u32 {
        let a = deck_base + si * 2;
        let b = a + 1;
        let c = a + 3;
        let d = a + 2;
        indices.extend_from_slice(&[a, b, c, a, c, d]);
    }

    recompute_smooth_normals_and_tangents(&mut vertices, &indices);
    CpuMesh::from_parts("boat_hull", vertices, indices)
}

/// Builds a craggy fractured coastal boulder or organic foliage cluster via 3D ridged displacement.
pub fn make_displaced_rock(
    radius: f32,
    sx: f32,
    sy: f32,
    sz: f32,
    roughness_amp: f32,
    seed: u32,
) -> CpuMesh {
    let mut mesh = make_sphere(radius, 22, 30);
    let ph = seed as f32 * 1.371;
    for v in &mut mesh.vertices {
        let p = Vec3::from_array(v.position);
        let dir = p.normalize_or(Vec3::Y);
        // Multi-frequency angular rocky strata displacement
        let n1 = (dir.x * 3.1 + ph).sin() * (dir.y * 2.7 - ph * 0.6).cos() * (dir.z * 3.3 + 0.5).sin();
        let n2 = ((dir.x * 6.4 - dir.z * 5.2 + ph).sin()).abs();
        let n3 = (dir.y * 8.5 + dir.x * 4.2 + ph * 1.3).cos() * 0.5;
        let disp = 1.0 + roughness_amp * (n1 * 0.55 - n2 * 0.35 + n3 * 0.22);
        let q = Vec3::new(p.x * sx * disp, p.y * sy * disp, p.z * sz * disp);
        v.position = q.to_array();
    }
    recompute_smooth_normals_and_tangents(&mut mesh.vertices, &mesh.indices);
    let (mn, mx) = compute_aabb(&mesh.vertices);
    mesh.aabb_min = mn;
    mesh.aabb_max = mx;
    mesh.name = "displaced_rock".into();
    mesh
}

/// Builds an authentic pitched gable roof with overhanging eaves for Mediterranean coastal cottages.
pub fn make_pitched_roof(width: f32, depth: f32, ridge_h: f32, uv_per_meter: f32) -> CpuMesh {
    let hw = width * 0.5;
    let hd = depth * 0.5;
    let thick = 0.14;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    let mut add_quad = |pts: [Vec3; 4], uw: f32, uh: f32| {
        let base = vertices.len() as u32;
        let n = (pts[1] - pts[0]).cross(pts[2] - pts[0]).normalize_or(Vec3::Y);
        let t = (pts[1] - pts[0]).normalize_or(Vec3::X);
        let t4 = Vec4::new(t.x, t.y, t.z, 1.0);
        let u = (uw * uv_per_meter).max(0.5);
        let v = (uh * uv_per_meter).max(0.5);
        vertices.push(Vertex3d::simple(pts[0], n, t4, Vec2::new(0.0, v)));
        vertices.push(Vertex3d::simple(pts[1], n, t4, Vec2::new(u, v)));
        vertices.push(Vertex3d::simple(pts[2], n, t4, Vec2::new(u, 0.0)));
        vertices.push(Vertex3d::simple(pts[3], n, t4, Vec2::new(0.0, 0.0)));
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    };

    let slope_len = hw.hypot(ridge_h);
    // Left roof slope (-X)
    add_quad(
        [
            Vec3::new(-hw, 0.0, hd),
            Vec3::new(-hw, 0.0, -hd),
            Vec3::new(0.0, ridge_h, -hd),
            Vec3::new(0.0, ridge_h, hd),
        ],
        depth,
        slope_len,
    );
    // Right roof slope (+X)
    add_quad(
        [
            Vec3::new(hw, 0.0, -hd),
            Vec3::new(hw, 0.0, hd),
            Vec3::new(0.0, ridge_h, hd),
            Vec3::new(0.0, ridge_h, -hd),
        ],
        depth,
        slope_len,
    );
    // Underside soffits so eaves look solid from below
    add_quad(
        [
            Vec3::new(-hw, -thick, -hd),
            Vec3::new(-hw, -thick, hd),
            Vec3::new(0.0, ridge_h - thick, hd),
            Vec3::new(0.0, ridge_h - thick, -hd),
        ],
        depth,
        slope_len,
    );
    add_quad(
        [
            Vec3::new(hw, -thick, hd),
            Vec3::new(hw, -thick, -hd),
            Vec3::new(0.0, ridge_h - thick, -hd),
            Vec3::new(0.0, ridge_h - thick, hd),
        ],
        depth,
        slope_len,
    );

    CpuMesh::from_parts("pitched_roof", vertices, indices)
}

/// Builds the front & back triangular gable pediment walls under a pitched roof
/// (so gable walls use the house plaster/stone material instead of roof tiles).
pub fn make_gable_end_walls(width: f32, depth: f32, ridge_h: f32, uv_per_meter: f32) -> CpuMesh {
    let hw = width * 0.5;
    let hd = depth * 0.5;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut add_tri = |a: Vec3, b: Vec3, c: Vec3| {
        let base = vertices.len() as u32;
        let n = (b - a).cross(c - a).normalize_or(Vec3::Z);
        let t = (b - a).normalize_or(Vec3::X);
        let t4 = Vec4::new(t.x, t.y, t.z, 1.0);
        let u = (width * uv_per_meter).max(0.5);
        let v = (ridge_h * uv_per_meter).max(0.5);
        vertices.push(Vertex3d::simple(a, n, t4, Vec2::new(0.0, v)));
        vertices.push(Vertex3d::simple(b, n, t4, Vec2::new(u, v)));
        vertices.push(Vertex3d::simple(c, n, t4, Vec2::new(u * 0.5, 0.0)));
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    };
    add_tri(
        Vec3::new(-hw, -0.05, hd),
        Vec3::new(hw, -0.05, hd),
        Vec3::new(0.0, ridge_h, hd),
    );
    add_tri(
        Vec3::new(hw, -0.05, -hd),
        Vec3::new(-hw, -0.05, -hd),
        Vec3::new(0.0, ridge_h, -hd),
    );
    CpuMesh::from_parts("gable_end_walls", vertices, indices)
}

/// Builds a smooth curved copper cupola dome for a lighthouse lantern roof.
pub fn make_cupola_dome(radius: f32, height: f32, rings: u32, sectors: u32) -> CpuMesh {
    let rings = rings.max(10);
    let sectors = sectors.max(20);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for r in 0..=rings {
        let v = r as f32 / rings as f32; // 0 = base, 1 = apex
        let ang = v * std::f32::consts::FRAC_PI_2;
        // Graceful ogee lighthouse dome profile
        let rad = radius * (ang.cos().powf(0.85));
        let y = height * (ang.sin().powf(0.95));
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * TAU;
            let (st, ct) = theta.sin_cos();
            let pos = Vec3::new(ct * rad, y, st * rad);
            let n = Vec3::new(ct * ang.cos(), ang.sin() + 0.2, st * ang.cos()).normalize();
            let t = Vec4::new(-st, 0.0, ct, 1.0);
            vertices.push(Vertex3d::simple(pos, n, t, Vec2::new(u * 3.0, v)));
        }
    }

    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let a = r * stride + s;
            let b = (r + 1) * stride + s;
            let c = (r + 1) * stride + (s + 1);
            let d = r * stride + (s + 1);
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    CpuMesh::from_parts("cupola_dome", vertices, indices)
}

pub fn recompute_smooth_normals_and_tangents(vertices: &mut [Vertex3d], indices: &[u32]) {
    let mut acc = vec![Vec3::ZERO; vertices.len()];
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            continue;
        }
        let p0 = Vec3::from_array(vertices[i0].position);
        let p1 = Vec3::from_array(vertices[i1].position);
        let p2 = Vec3::from_array(vertices[i2].position);
        let fnrm = (p1 - p0).cross(p2 - p0);
        acc[i0] += fnrm;
        acc[i1] += fnrm;
        acc[i2] += fnrm;
    }
    for (v, n) in vertices.iter_mut().zip(acc.into_iter()) {
        v.normal = n.normalize_or(Vec3::Y).to_array();
    }
    compute_tangents(vertices, indices);
}
