//! Interleaved PBR vertex format (with GPU skinning & morph target support) + procedural mesh builders.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

/// Standard vertex format shared across procedural meshes and glTF 2.0 assets.
/// Includes skeletal joint indices & weights plus M11 per-vertex surface masks:
/// `color = [convex_curvature, concave_cavity, spatial_mask, mask_weight]`.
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
    /// M11: R = convex edge curvature, G = concave cavity/crease, B = spatial/rain mask, A = mask weight.
    pub color: [f32; 4],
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
            wgpu::VertexAttribute {
                offset: 80,
                shader_location: 6,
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
            color: [0.0, 0.0, 1.0, 1.0],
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
    pub fn from_parts(
        name: impl Into<String>,
        mut vertices: Vec<Vertex3d>,
        indices: Vec<u32>,
    ) -> Self {
        bake_vertex_curvature_and_cavity(&mut vertices, &indices);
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

/// M11: Automatically bakes scale-invariant geometric convex edge curvature (`color[0]`) and
/// concave crease/cavity (`color[1]`) into `Vertex3d.color` while preserving `color[2]` (spatial mask)
/// and `color[3]` (mask weight). Works seamlessly on both welded smooth meshes and hard-edged UV-split meshes.
pub fn bake_vertex_curvature_and_cavity(vertices: &mut [Vertex3d], indices: &[u32]) {
    use std::collections::HashMap;
    if vertices.is_empty() || indices.len() < 3 {
        return;
    }

    // 1. Weld coincident geometric vertices across UV/hard-edge splits (1 mm spatial grid)
    let mut pos_map: HashMap<(i64, i64, i64), usize> = HashMap::with_capacity(vertices.len());
    let mut vert_cluster = vec![0usize; vertices.len()];
    let mut cluster_pos: Vec<Vec3> = Vec::new();

    for (vi, v) in vertices.iter().enumerate() {
        let p = Vec3::from_array(v.position);
        let key = (
            (p.x * 1000.0).round() as i64,
            (p.y * 1000.0).round() as i64,
            (p.z * 1000.0).round() as i64,
        );
        let cid = *pos_map.entry(key).or_insert_with(|| {
            let id = cluster_pos.len();
            cluster_pos.push(p);
            id
        });
        vert_cluster[vi] = cid;
    }

    let c_count = cluster_pos.len();
    let mut cluster_nrm = vec![Vec3::ZERO; c_count];
    let mut cluster_dir_sum = vec![Vec3::ZERO; c_count];
    let mut cluster_dir_cnt = vec![0.0f32; c_count];

    // 2. Accumulate area-weighted outward cluster normals and normalized neighbor edge directions
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            continue;
        }
        let c0 = vert_cluster[i0];
        let c1 = vert_cluster[i1];
        let c2 = vert_cluster[i2];
        if c0 == c1 || c1 == c2 || c2 == c0 {
            continue;
        }
        let p0 = cluster_pos[c0];
        let p1 = cluster_pos[c1];
        let p2 = cluster_pos[c2];
        let fnrm = (p1 - p0).cross(p2 - p0);
        if fnrm.length_squared() < 1e-12 {
            continue;
        }
        // Normalize face normal contribution slightly blended with area so thin bevels and large faces both register cleanly
        let n_dir = fnrm.normalize();
        let w_area = fnrm.length().sqrt().max(1e-4);
        let wn = n_dir * w_area;
        cluster_nrm[c0] += wn;
        cluster_nrm[c1] += wn;
        cluster_nrm[c2] += wn;

        let edges = [(c0, c1), (c1, c2), (c2, c0)];
        for (a, b) in edges {
            let d = (cluster_pos[b] - cluster_pos[a]).normalize_or_zero();
            if d.length_squared() > 0.5 {
                cluster_dir_sum[a] += d;
                cluster_dir_cnt[a] += 1.0;
                cluster_dir_sum[b] -= d;
                cluster_dir_cnt[b] += 1.0;
            }
        }
    }

    // 3. Signed projection of mean neighbor direction onto outward cluster normal:
    //    - Convex edge/bevel/corner: neighbors lie behind N => dot(mean_dir, N) < 0 => R (convex)
    //    - Concave inner crease/groove: neighbors lie in front of N => dot(mean_dir, N) > 0 => G (cavity)
    //    - Flat interior face: neighbors lie in tangent plane => dot ≈ 0 => R = 0, G = 0
    let mut cluster_convex = vec![0.0f32; c_count];
    let mut cluster_cavity = vec![0.0f32; c_count];

    for c in 0..c_count {
        if cluster_dir_cnt[c] <= 0.5 || cluster_nrm[c].length_squared() < 1e-10 {
            continue;
        }
        let n = cluster_nrm[c].normalize();
        let mean_dir = cluster_dir_sum[c] / cluster_dir_cnt[c];
        let signed = mean_dir.dot(n);
        // Smooth deadzone suppresses gentle large-radius curvature while capturing both crisp & multi-segment beveled edges/creases
        let convex_t = ((-signed - 0.06) / 0.34).clamp(0.0, 1.0);
        let cavity_t = ((signed - 0.06) / 0.34).clamp(0.0, 1.0);
        cluster_convex[c] = convex_t * convex_t * (3.0 - 2.0 * convex_t);
        cluster_cavity[c] = cavity_t * cavity_t * (3.0 - 2.0 * cavity_t);
    }

    for (vi, v) in vertices.iter_mut().enumerate() {
        let c = vert_cluster[vi];
        v.color[0] = cluster_convex[c];
        v.color[1] = cluster_cavity[c];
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
    let b = bevel
        .min(sx * 0.25)
        .min(sy * 0.25)
        .min(sz * 0.25)
        .max(0.002);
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
        let n1 =
            (dir.x * 3.1 + ph).sin() * (dir.y * 2.7 - ph * 0.6).cos() * (dir.z * 3.3 + 0.5).sin();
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
        let n = (pts[1] - pts[0])
            .cross(pts[2] - pts[0])
            .normalize_or(Vec3::Y);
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

// ============================================================================
// Milestone 4: High-Precision Declarative Parametric Geometry Builders
// ============================================================================

/// M10: Computes face-area-weighted normals with crease-angle splitting on an indexed `CpuMesh`.
/// Keeps large planar faces optically flat while rolling normals smoothly over chamfered edges.
pub fn apply_weighted_normals(mesh: &mut CpuMesh, crease_angle_deg: f32) {
    use std::collections::HashMap;
    let tri_count = mesh.indices.len() / 3;
    if tri_count == 0 {
        return;
    }
    let cos_thresh = crease_angle_deg.to_radians().cos();
    let mut face_n = vec![Vec3::Y; tri_count];
    let mut face_w = vec![1e-8f32; tri_count];
    let mut buckets: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    let qkey = |p: [f32; 3]| -> (i32, i32, i32) {
        (
            (p[0] * 1e4).round() as i32,
            (p[1] * 1e4).round() as i32,
            (p[2] * 1e4).round() as i32,
        )
    };

    for t in 0..tri_count {
        let i0 = mesh.indices[t * 3] as usize;
        let i1 = mesh.indices[t * 3 + 1] as usize;
        let i2 = mesh.indices[t * 3 + 2] as usize;
        let p0 = Vec3::from_array(mesh.vertices[i0].position);
        let p1 = Vec3::from_array(mesh.vertices[i1].position);
        let p2 = Vec3::from_array(mesh.vertices[i2].position);
        let cross = (p1 - p0).cross(p2 - p0);
        let len = cross.length();
        if len > 1e-9 {
            face_n[t] = cross / len;
            let area = 0.5 * len;
            face_w[t] = area * area;
        }
        for vi in [i0, i1, i2] {
            buckets
                .entry(qkey(mesh.vertices[vi].position))
                .or_default()
                .push(t);
        }
    }

    // Assign each vertex its face-weighted normal against all coincident faces within crease angle
    for t in 0..tri_count {
        let fn_t = face_n[t];
        for k in 0..3 {
            let vi = mesh.indices[t * 3 + k] as usize;
            let key = qkey(mesh.vertices[vi].position);
            let mut acc = Vec3::ZERO;
            if let Some(adj) = buckets.get(&key) {
                for &ot in adj {
                    if fn_t.dot(face_n[ot]) >= cos_thresh {
                        acc += face_n[ot] * face_w[ot];
                    }
                }
            }
            let n = if acc.length_squared() > 1e-10 {
                acc.normalize()
            } else {
                fn_t
            };
            mesh.vertices[vi].normal = n.to_array();
        }
    }
    compute_tangents(&mut mesh.vertices, &mesh.indices);
}

/// M10: Builds a hollow beveled rectangular architectural/mechanical frame centered at origin (Z depth).
pub fn make_rounded_frame(
    width: f32,
    height: f32,
    depth: f32,
    border: f32,
    bevel: f32,
    uv_per_meter: f32,
) -> CpuMesh {
    let w = width.max(0.05);
    let h = height.max(0.05);
    let d = depth.max(0.01);
    let b = border.clamp(0.01, w.min(h) * 0.45);
    let bev = bevel.clamp(0.001, b.min(d) * 0.35);

    // Assemble 4 clean beveled frame bars with exact non-overlapping miter/butt bounds
    let inner_h = (h - b * 2.0).max(0.01);
    let mut parts = Vec::with_capacity(4);
    let top_bar = make_beveled_box(w, b, d, bev, uv_per_meter);
    let bot_bar = make_beveled_box(w, b, d, bev, uv_per_meter);
    let left_bar = make_beveled_box(b, inner_h, d, bev, uv_per_meter);
    let right_bar = make_beveled_box(b, inner_h, d, bev, uv_per_meter);

    parts.push((top_bar, Vec3::new(0.0, h * 0.5 - b * 0.5, 0.0)));
    parts.push((bot_bar, Vec3::new(0.0, -h * 0.5 + b * 0.5, 0.0)));
    parts.push((left_bar, Vec3::new(-w * 0.5 + b * 0.5, 0.0, 0.0)));
    parts.push((right_bar, Vec3::new(w * 0.5 - b * 0.5, 0.0, 0.0)));

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (part, offset) in parts {
        let base = vertices.len() as u32;
        for mut v in part.vertices {
            v.position[0] += offset.x;
            v.position[1] += offset.y;
            v.position[2] += offset.z;
            vertices.push(v);
        }
        indices.extend(part.indices.into_iter().map(|i| i + base));
    }
    let mut out = CpuMesh::from_parts("rounded_frame", vertices, indices);
    apply_weighted_normals(&mut out, 48.0);
    out
}

/// Builds a parametric mesh directly from a YAML `ParametricShape3d` specification.
pub fn build_parametric_mesh(shape: &vstruc_core::ParametricShape3d) -> CpuMesh {
    match shape {
        vstruc_core::ParametricShape3d::BeveledBox {
            size,
            bevel,
            uv_per_meter,
            weighted_normals,
        } => {
            let mut m = make_beveled_box(
                size[0].max(1e-4),
                size[1].max(1e-4),
                size[2].max(1e-4),
                (*bevel).max(0.0),
                (*uv_per_meter).max(0.05),
            );
            if *weighted_normals {
                apply_weighted_normals(&mut m, 52.0);
            }
            m
        }
        vstruc_core::ParametricShape3d::RoundedFrame {
            width,
            height,
            depth,
            border,
            bevel,
            uv_per_meter,
        } => make_rounded_frame(
            *width,
            *height,
            *depth,
            *border,
            *bevel,
            (*uv_per_meter).max(0.05),
        ),
        vstruc_core::ParametricShape3d::Lathe {
            profile,
            segments,
            profile_subdivisions,
            close_caps,
        } => make_lathe(profile, *segments, *profile_subdivisions, *close_caps),
        vstruc_core::ParametricShape3d::Extrude {
            polygon,
            depth,
            bevel,
            bevel_segments,
        } => make_extrude(polygon, *depth, *bevel, *bevel_segments),
        vstruc_core::ParametricShape3d::Torus {
            major_radius,
            minor_radius,
            major_segments,
            minor_segments,
        } => make_torus_ring(
            (*major_radius).max(1e-4),
            (*minor_radius).max(1e-4),
            (*major_segments).max(12),
            (*minor_segments).max(8),
        ),
        vstruc_core::ParametricShape3d::Tube {
            points,
            radius,
            tubular_segments,
            radial_segments,
            closed,
        } => make_tube(
            points,
            *radius,
            *tubular_segments,
            *radial_segments,
            *closed,
        ),
        vstruc_core::ParametricShape3d::SubdivPlane {
            width,
            depth,
            segs_x,
            segs_z,
            displacement_amp,
            displacement_freq,
            seed,
        } => make_subdiv_plane(
            *width,
            *depth,
            *segs_x,
            *segs_z,
            *displacement_amp,
            *displacement_freq,
            *seed,
        ),
    }
}

fn catmull_rom_2d(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

fn catmull_rom_3d(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Builds a smooth axisymmetric solid of revolution around the Y axis from 2D `[radius, y]` points,
/// supporting optional Catmull-Rom profile upsampling, analytical normals, and clean polar caps.
pub fn make_lathe(
    raw_profile: &[[f32; 2]],
    segments: u32,
    profile_subdivisions: u32,
    close_caps: bool,
) -> CpuMesh {
    let segs = segments.clamp(12, 160) as usize;
    let mut pts: Vec<Vec2> = raw_profile
        .iter()
        .map(|p| Vec2::new(p[0].max(0.0), p[1]))
        .collect();
    if pts.len() < 2 {
        return make_cylinder(0.2, 0.2, 0.4, 32);
    }

    // Optional Catmull-Rom subdivision for silky-smooth revolved silhouettes (glass stems, vases, domes)
    let sub = profile_subdivisions.min(8) as usize;
    if sub > 0 && pts.len() >= 3 {
        let n = pts.len();
        let mut smooth = Vec::with_capacity((n - 1) * (sub + 1) + 1);
        for i in 0..(n - 1) {
            let p0 = pts[i.saturating_sub(1)];
            let p1 = pts[i];
            let p2 = pts[i + 1];
            let p3 = pts[(i + 2).min(n - 1)];
            for s in 0..=sub {
                if i > 0 && s == 0 {
                    continue;
                }
                let t = s as f32 / (sub + 1) as f32;
                let mut q = catmull_rom_2d(p0, p1, p2, p3, t);
                q.x = q.x.max(0.0);
                smooth.push(q);
            }
        }
        smooth.push(*pts.last().unwrap());
        pts = smooth;
    }

    // Ensure profile runs bottom-to-top or preserve user order while computing consistent outward normals
    let mut arc_len = vec![0.0f32; pts.len()];
    for i in 1..pts.len() {
        arc_len[i] = arc_len[i - 1] + (pts[i] - pts[i - 1]).length();
    }
    let total_arc = arc_len.last().copied().unwrap_or(1.0).max(1e-4);

    // Determine winding orientation based on overall Y progression (ascending profile -> outward +R)
    let y_sign = if pts.last().unwrap().y >= pts[0].y {
        1.0f32
    } else {
        -1.0f32
    };

    let rows = pts.len();
    let cols = segs + 1;
    let mut vertices = Vec::with_capacity(rows * cols + 2 * cols);
    let mut indices = Vec::with_capacity((rows - 1) * segs * 6);

    for r in 0..rows {
        let prev = pts[r.saturating_sub(1)];
        let next = pts[(r + 1).min(rows - 1)];
        let dp = next - prev; // (dr, dy)
                              // Outward radial normal in (r, y) plane: perpendicular to (dr, dy)
        let n_2d = Vec2::new(dp.y * y_sign, -dp.x * y_sign).normalize_or(Vec2::X);
        let rad = pts[r].x;
        let y = pts[r].y;
        let v_uv = arc_len[r] / total_arc;

        for c in 0..cols {
            let u = c as f32 / segs as f32;
            let theta = u * TAU;
            let (st, ct) = theta.sin_cos();
            let pos = Vec3::new(rad * ct, y, rad * st);
            let nrm = Vec3::new(n_2d.x * ct, n_2d.y, n_2d.x * st).normalize_or(Vec3::Y);
            let tan = Vec4::new(-st, 0.0, ct, 1.0);
            vertices.push(Vertex3d::simple(
                pos,
                nrm,
                tan,
                Vec2::new(u * 2.0, v_uv * 2.0),
            ));
        }
    }

    for r in 0..(rows - 1) {
        for c in 0..segs {
            let i00 = (r * cols + c) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + cols as u32;
            let i11 = i01 + 1;
            if y_sign > 0.0 {
                indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
            } else {
                indices.extend_from_slice(&[i00, i10, i01, i10, i11, i01]);
            }
        }
    }

    // Optional clean flat bottom & top caps when profile endpoints have radius > 0
    if close_caps {
        let mut add_cap = |p: Vec2, normal_y: f32| {
            if p.x < 1e-4 {
                return;
            }
            let n = Vec3::new(0.0, normal_y, 0.0);
            let t = Vec4::new(1.0, 0.0, 0.0, 1.0);
            let center_idx = vertices.len() as u32;
            vertices.push(Vertex3d::simple(
                Vec3::new(0.0, p.y, 0.0),
                n,
                t,
                Vec2::splat(0.5),
            ));
            let ring_start = vertices.len() as u32;
            for c in 0..cols {
                let u = c as f32 / segs as f32;
                let theta = u * TAU;
                let (st, ct) = theta.sin_cos();
                vertices.push(Vertex3d::simple(
                    Vec3::new(p.x * ct, p.y, p.x * st),
                    n,
                    t,
                    Vec2::new(0.5 + 0.5 * ct, 0.5 + 0.5 * st),
                ));
            }
            for c in 0..segs as u32 {
                let a = ring_start + c;
                let b = ring_start + c + 1;
                if normal_y > 0.0 {
                    indices.extend_from_slice(&[center_idx, b, a]);
                } else {
                    indices.extend_from_slice(&[center_idx, a, b]);
                }
            }
        };
        add_cap(pts[0], -y_sign);
        add_cap(*pts.last().unwrap(), y_sign);
    }

    CpuMesh::from_parts("parametric_lathe", vertices, indices)
}

fn polygon_signed_area_2d(poly: &[Vec2]) -> f32 {
    let mut area = 0.0f32;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        area += a.x * b.y - b.x * a.y;
    }
    area * 0.5
}

fn point_in_tri_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let cross = |u: Vec2, v: Vec2, w: Vec2| (v.x - u.x) * (w.y - u.y) - (v.y - u.y) * (w.x - u.x);
    let c1 = cross(a, b, p);
    let c2 = cross(b, c, p);
    let c3 = cross(c, a, p);
    c1 >= -1e-6 && c2 >= -1e-6 && c3 >= -1e-6
}

/// Triangulates a simple CCW 2D polygon (convex or concave, e.g. Roman arches & frames) via ear clipping.
fn ear_clip_ccw(poly: &[Vec2]) -> Vec<[usize; 3]> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    let mut rem: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = 0usize;

    while rem.len() > 3 && guard < n * n + 8 {
        guard += 1;
        let m = rem.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = rem[(i + m - 1) % m];
            let curr = rem[i];
            let next = rem[(i + 1) % m];
            let a = poly[prev];
            let b = poly[curr];
            let c = poly[next];
            let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if cross <= 1e-7 {
                continue; // Reflex vertex
            }
            let mut any_inside = false;
            for &other in &rem {
                if other == prev || other == curr || other == next {
                    continue;
                }
                if point_in_tri_2d(poly[other], a, b, c) {
                    any_inside = true;
                    break;
                }
            }
            if !any_inside {
                tris.push([prev, curr, next]);
                rem.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Fallback fan for nearly-collinear degenerate inputs
            tris.push([rem[0], rem[1], rem[2]]);
            rem.remove(1);
        }
    }
    if rem.len() == 3 {
        tris.push([rem[0], rem[1], rem[2]]);
    }
    tris
}

/// Extrudes an arbitrary simple 2D polygon along `Z` (`[-depth/2 .. +depth/2]`) with optional smooth
/// front/back chamfered bevels (ideal for architectural arches, recessed frames, moldings, and walls).
pub fn make_extrude(raw_poly: &[[f32; 2]], depth: f32, bevel: f32, bevel_segments: u32) -> CpuMesh {
    let mut poly: Vec<Vec2> = raw_poly.iter().map(|p| Vec2::new(p[0], p[1])).collect();
    // Deduplicate closing vertex if user repeated first point at end
    if poly.len() > 2 && (poly[0] - *poly.last().unwrap()).length() < 1e-5 {
        poly.pop();
    }
    if poly.len() < 3 {
        return make_beveled_box(1.0, 1.0, depth.max(0.05), bevel.max(0.0), 1.0);
    }
    // Enforce CCW orientation in XY plane
    if polygon_signed_area_2d(&poly) < 0.0 {
        poly.reverse();
    }

    let n = poly.len();
    let half_d = depth.max(0.005) * 0.5;
    let bev = bevel.clamp(0.0, half_d * 0.45);
    let bsegs = if bev > 1e-5 {
        bevel_segments.clamp(1, 6) as usize
    } else {
        0
    };

    // Compute per-vertex inward miter normals for bevel inset
    let mut inset_dirs = vec![Vec2::ZERO; n];
    for i in 0..n {
        let p_prev = poly[(i + n - 1) % n];
        let p_curr = poly[i];
        let p_next = poly[(i + 1) % n];
        let e0 = (p_curr - p_prev).normalize_or(Vec2::X);
        let e1 = (p_next - p_curr).normalize_or(Vec2::X);
        // For CCW polygon, inward normal of edge (dx, dy) is (-dy, dx)
        let n0 = Vec2::new(-e0.y, e0.x);
        let n1 = Vec2::new(-e1.y, e1.x);
        let miter = (n0 + n1).normalize_or(n0);
        let denom = miter.dot(n0).abs().max(0.38);
        inset_dirs[i] = miter / denom;
    }

    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    // Build profile rings along Z from back (-half_d) to front (+half_d):
    // Each ring is `(z, inset_amount)`
    let mut rings: Vec<(f32, f32)> = Vec::new();
    if bsegs > 0 {
        for s in 0..=bsegs {
            let a = (s as f32 / bsegs as f32) * std::f32::consts::FRAC_PI_2;
            let z = -half_d + bev * (1.0 - a.cos());
            let inset = bev * (1.0 - a.sin());
            rings.push((z, inset));
        }
        for s in 0..=bsegs {
            let a = (s as f32 / bsegs as f32) * std::f32::consts::FRAC_PI_2;
            let z = half_d - bev + bev * a.sin();
            let inset = bev * (1.0 - a.cos());
            rings.push((z, inset));
        }
    } else {
        rings.push((-half_d, 0.0));
        rings.push((half_d, 0.0));
    }

    // Triangulate front & back caps using inset polygon vertices
    let cap_poly: Vec<Vec2> = (0..n).map(|i| poly[i] + inset_dirs[i] * bev).collect();
    let cap_tris = ear_clip_ccw(&cap_poly);

    // Front cap (+Z)
    let front_base = vertices.len() as u32;
    for &p in &cap_poly {
        vertices.push(Vertex3d::simple(
            Vec3::new(p.x, p.y, half_d),
            Vec3::Z,
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            Vec2::new(p.x, p.y),
        ));
    }
    for [a, b, c] in &cap_tris {
        indices.extend_from_slice(&[
            front_base + *a as u32,
            front_base + *b as u32,
            front_base + *c as u32,
        ]);
    }

    // Back cap (-Z)
    let back_base = vertices.len() as u32;
    for &p in &cap_poly {
        vertices.push(Vertex3d::simple(
            Vec3::new(p.x, p.y, -half_d),
            Vec3::NEG_Z,
            Vec4::new(-1.0, 0.0, 0.0, 1.0),
            Vec2::new(-p.x, p.y),
        ));
    }
    for [a, b, c] in &cap_tris {
        indices.extend_from_slice(&[
            back_base + *a as u32,
            back_base + *c as u32,
            back_base + *b as u32,
        ]);
    }

    // Perimeter side walls + chamfer bevel strips (split per edge for crisp architectural wall corners!)
    let mut u_acc = 0.0f32;
    for i in 0..n {
        let i_next = (i + 1) % n;
        let edge_len = (poly[i_next] - poly[i]).length().max(1e-4);
        let u0 = u_acc;
        let u1 = u_acc + edge_len;
        u_acc = u1;

        for ri in 0..(rings.len() - 1) {
            let (z0, in0) = rings[ri];
            let (z1, in1) = rings[ri + 1];
            let a2 = poly[i] + inset_dirs[i] * in0;
            let b2 = poly[i_next] + inset_dirs[i_next] * in0;
            let c2 = poly[i_next] + inset_dirs[i_next] * in1;
            let d2 = poly[i] + inset_dirs[i] * in1;

            let p0 = Vec3::new(a2.x, a2.y, z0);
            let p1 = Vec3::new(b2.x, b2.y, z0);
            let p2 = Vec3::new(c2.x, c2.y, z1);
            let p3 = Vec3::new(d2.x, d2.y, z1);

            let nrm = (p1 - p0).cross(p3 - p0).normalize_or(Vec3::Y);
            let tan_v = (p1 - p0).normalize_or(Vec3::X);
            let tan4 = Vec4::new(tan_v.x, tan_v.y, tan_v.z, 1.0);
            let base = vertices.len() as u32;
            vertices.push(Vertex3d::simple(p0, nrm, tan4, Vec2::new(u0, z0)));
            vertices.push(Vertex3d::simple(p1, nrm, tan4, Vec2::new(u1, z0)));
            vertices.push(Vertex3d::simple(p2, nrm, tan4, Vec2::new(u1, z1)));
            vertices.push(Vertex3d::simple(p3, nrm, tan4, Vec2::new(u0, z1)));
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    CpuMesh::from_parts("parametric_extrude", vertices, indices)
}

/// Builds a smooth 3D Catmull-Rom swept tube using Bishop parallel-transport frames (zero twist kinks).
pub fn make_tube(
    raw_points: &[[f32; 3]],
    radius: f32,
    tubular_segments: u32,
    radial_segments: u32,
    closed: bool,
) -> CpuMesh {
    let pts: Vec<Vec3> = raw_points.iter().map(|p| Vec3::from_array(*p)).collect();
    if pts.len() < 2 {
        return make_cylinder(radius.max(0.01), radius.max(0.01), 0.5, 24);
    }
    let t_segs = tubular_segments.clamp(8, 256) as usize;
    let r_segs = radial_segments.clamp(8, 64) as usize;
    let rad = radius.max(1e-4);

    // Sample smooth curve centers
    let n = pts.len();
    let sample_curve = |u: f32| -> Vec3 {
        if n == 2 {
            return pts[0].lerp(pts[1], u);
        }
        let spans = if closed { n } else { n - 1 };
        let scaled = u * spans as f32;
        let idx = (scaled.floor() as usize).min(spans - 1);
        let frac = scaled - idx as f32;
        let get = |k: isize| -> Vec3 {
            if closed {
                pts[k.rem_euclid(n as isize) as usize]
            } else {
                pts[k.clamp(0, (n - 1) as isize) as usize]
            }
        };
        catmull_rom_3d(
            get(idx as isize - 1),
            get(idx as isize),
            get(idx as isize + 1),
            get(idx as isize + 2),
            frac,
        )
    };

    let ring_count = t_segs + 1;
    let mut centers = Vec::with_capacity(ring_count);
    for i in 0..ring_count {
        centers.push(sample_curve(i as f32 / t_segs as f32));
    }

    let mut tangents = Vec::with_capacity(ring_count);
    for i in 0..ring_count {
        let prev = if i == 0 {
            if closed {
                centers[t_segs - 1]
            } else {
                centers[0]
            }
        } else {
            centers[i - 1]
        };
        let next = if i == t_segs {
            if closed {
                centers[1]
            } else {
                centers[t_segs]
            }
        } else {
            centers[i + 1]
        };
        tangents.push((next - prev).normalize_or(Vec3::Y));
    }

    // Parallel-transport (Bishop) frame along curve
    let mut normals = Vec::with_capacity(ring_count);
    let mut binormals = Vec::with_capacity(ring_count);
    let ref_up = if tangents[0].y.abs() < 0.92 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let mut n_cur = tangents[0].cross(ref_up).normalize_or(Vec3::X);
    let mut b_cur = tangents[0].cross(n_cur).normalize_or(Vec3::Z);
    normals.push(n_cur);
    binormals.push(b_cur);

    for i in 1..ring_count {
        let t_prev = tangents[i - 1];
        let t_curr = tangents[i];
        let axis = t_prev.cross(t_curr);
        let sin_a = axis.length();
        if sin_a > 1e-5 {
            let cos_a = t_prev.dot(t_curr).clamp(-1.0, 1.0);
            let angle = sin_a.atan2(cos_a);
            let q = glam::Quat::from_axis_angle(axis / sin_a, angle);
            n_cur = (q * n_cur).normalize();
        }
        n_cur = (n_cur - t_curr * n_cur.dot(t_curr)).normalize_or(n_cur);
        b_cur = t_curr.cross(n_cur).normalize();
        normals.push(n_cur);
        binormals.push(b_cur);
    }

    let cols = r_segs + 1;
    let mut vertices = Vec::with_capacity(ring_count * cols);
    let mut indices = Vec::with_capacity(t_segs * r_segs * 6);
    let mut len_acc = 0.0f32;

    for i in 0..ring_count {
        if i > 0 {
            len_acc += (centers[i] - centers[i - 1]).length();
        }
        let c_pos = centers[i];
        let n_f = normals[i];
        let b_f = binormals[i];
        let t_f = tangents[i];
        for j in 0..cols {
            let v = j as f32 / r_segs as f32;
            let phi = v * TAU;
            let (sp, cp) = phi.sin_cos();
            let radial = (n_f * cp + b_f * sp).normalize();
            let pos = c_pos + radial * rad;
            vertices.push(Vertex3d::simple(
                pos,
                radial,
                Vec4::new(t_f.x, t_f.y, t_f.z, 1.0),
                Vec2::new(len_acc / (rad * TAU).max(0.05), v),
            ));
        }
    }

    for i in 0..t_segs {
        for j in 0..r_segs {
            let a = (i * cols + j) as u32;
            let b = a + 1;
            let c = a + cols as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    // End caps if open tube
    if !closed {
        let mut add_end = |center: Vec3, normal: Vec3, flip: bool| {
            let ci = vertices.len() as u32;
            let ref_t = if normal.y.abs() < 0.9 {
                Vec3::Y
            } else {
                Vec3::X
            };
            let u_ax = normal.cross(ref_t).normalize();
            let v_ax = normal.cross(u_ax).normalize();
            let tan4 = Vec4::new(u_ax.x, u_ax.y, u_ax.z, 1.0);
            vertices.push(Vertex3d::simple(center, normal, tan4, Vec2::splat(0.5)));
            let r0 = vertices.len() as u32;
            for j in 0..cols {
                let phi = (j as f32 / r_segs as f32) * TAU;
                let (sp, cp) = phi.sin_cos();
                let pos = center + (u_ax * cp + v_ax * sp) * rad;
                vertices.push(Vertex3d::simple(
                    pos,
                    normal,
                    tan4,
                    Vec2::new(0.5 + 0.5 * cp, 0.5 + 0.5 * sp),
                ));
            }
            for j in 0..r_segs as u32 {
                if flip {
                    indices.extend_from_slice(&[ci, r0 + j + 1, r0 + j]);
                } else {
                    indices.extend_from_slice(&[ci, r0 + j, r0 + j + 1]);
                }
            }
        };
        add_end(centers[0], -tangents[0], false);
        add_end(centers[t_segs], tangents[t_segs], false);
    }

    CpuMesh::from_parts("parametric_tube", vertices, indices)
}

/// Builds a subdivided plane with optional smooth multi-octave organic displacement (cloth runner, stone, terrain).
pub fn make_subdiv_plane(
    width: f32,
    depth: f32,
    segs_x: u32,
    segs_z: u32,
    disp_amp: f32,
    disp_freq: f32,
    seed: u64,
) -> CpuMesh {
    let sx = segs_x.clamp(2, 160) as usize;
    let sz = segs_z.clamp(2, 160) as usize;
    let cols = sx + 1;
    let rows = sz + 1;
    let hw = width.max(0.01) * 0.5;
    let hd = depth.max(0.01) * 0.5;
    let phase = (seed % 10_000) as f32 * 0.137;

    let eval_h = |u: f32, v: f32| -> f32 {
        if disp_amp.abs() < 1e-6 {
            return 0.0;
        }
        let f = disp_freq.max(0.05);
        // Smooth trigonometric multi-octave wave + gentle edge taper so draped linen sits flush on tables
        let edge = (u * PI).sin().powf(0.45) * (v * PI).sin().powf(0.45);
        let w1 = (u * f * TAU + phase).sin() * (v * f * PI * 1.3 + phase * 0.7).cos();
        let w2 = ((u * 2.1 + v * 0.9) * f * TAU + phase * 1.9).sin() * 0.45;
        let w3 = ((u * 0.7 - v * 2.4) * f * TAU + phase * 0.4).cos() * 0.25;
        disp_amp * edge * (w1 * 0.55 + w2 * 0.30 + w3 * 0.15)
    };

    let mut vertices = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        let v = r as f32 / sz as f32;
        let z = -hd + v * depth;
        for c in 0..cols {
            let u = c as f32 / sx as f32;
            let x = -hw + u * width;
            let y = eval_h(u, v);
            vertices.push(Vertex3d::simple(
                Vec3::new(x, y, z),
                Vec3::Y,
                Vec4::new(1.0, 0.0, 0.0, 1.0),
                Vec2::new(u * width.max(0.5), v * depth.max(0.5)),
            ));
        }
    }

    let mut indices = Vec::with_capacity(sx * sz * 6);
    for r in 0..sz {
        for c in 0..sx {
            let a = (r * cols + c) as u32;
            let b = a + 1;
            let d = a + cols as u32;
            let e = d + 1;
            indices.extend_from_slice(&[a, d, b, b, d, e]);
        }
    }

    recompute_smooth_normals_and_tangents(&mut vertices, &indices);
    CpuMesh::from_parts("parametric_subdiv_plane", vertices, indices)
}
