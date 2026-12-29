//! CPU-Built 8-Bin Surface Area Heuristic (SAH) Flat BVH for the M4 WGSL GPU Compute Path Tracer.

use crate::mesh::CpuMesh;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// Flat GPU BVH node (32 bytes, 16-byte aligned).
/// - Internal node (`tri_count == 0`): left child = `left_or_first`, right child = `left_or_first + 1`.
/// - Leaf node (`tri_count > 0`): triangle slice `[left_or_first .. left_or_first + tri_count)`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuBvhNode {
    pub aabb_min: [f32; 3],
    pub left_or_first: u32,
    pub aabb_max: [f32; 3],
    pub tri_count: u32,
}

/// World-space packed triangle for fast Möller-Trumbore intersection & smooth shading (128 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuPtTri {
    pub v0_u0: [f32; 4],   // xyz = v0, w = uv0.x
    pub e1_v0: [f32; 4],   // xyz = v1 - v0, w = uv0.y
    pub e2_u1: [f32; 4],   // xyz = v2 - v0, w = uv1.x
    pub n0_v1: [f32; 4],   // xyz = n0, w = uv1.y
    pub n1_u2: [f32; 4],   // xyz = n1, w = uv2.x
    pub n2_v2: [f32; 4],   // xyz = n2, w = uv2.y
    pub t0_hand: [f32; 4], // xyz = tangent, w = bitangent sign
    /// M11/M13: x = (object_id << 16) | (mat_id & 0xFFFF) (0 = static, >=1 = dynamic object),
    /// y/z/w = unorm4x8-packed vertex colors [v0, v1, v2] (convex_curv, concave_cavity, mask_b, mask_a)
    pub meta: [u32; 4],
}

#[inline]
pub fn pack_unorm4x8(c: [f32; 4]) -> u32 {
    let r = (c[0].clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c[1].clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c[2].clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c[3].clamp(0.0, 1.0) * 255.0).round() as u32;
    r | (g << 8) | (b << 16) | (a << 24)
}

#[derive(Debug, Clone)]
pub struct BuiltBvh {
    pub nodes: Vec<GpuBvhNode>,
    pub triangles: Vec<GpuPtTri>,
}

/// M13: Result of updating a `DynamicBvhState` for a new animation frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DynamicBvhUpdateKind {
    Empty,
    Refit,
    Rebuild,
}

/// M13: Persistent dynamic-geometry BVH that prefers O(N) bottom-up AABB refit over SAH rebuild.
#[derive(Debug, Clone, Default)]
pub struct DynamicBvhState {
    pub nodes: Vec<GpuBvhNode>,
    pub triangles: Vec<GpuPtTri>,
    tri_order: Vec<usize>,
    initial_root_area: f32,
}

impl DynamicBvhState {
    pub fn update(&mut self, fresh_raw_tris: Vec<GpuPtTri>) -> DynamicBvhUpdateKind {
        if fresh_raw_tris.is_empty() {
            self.nodes = vec![GpuBvhNode {
                aabb_min: [0.0; 3],
                left_or_first: 0,
                aabb_max: [0.0; 3],
                tri_count: 0,
            }];
            self.triangles = vec![GpuPtTri::zeroed()];
            self.tri_order.clear();
            self.initial_root_area = 0.0;
            return DynamicBvhUpdateKind::Empty;
        }

        // Fast path: topology & triangle count unchanged -> O(N) scatter + bottom-up AABB refit!
        if !self.nodes.is_empty() && fresh_raw_tris.len() == self.tri_order.len() {
            self.triangles.clear();
            self.triangles.reserve(self.tri_order.len());
            for &raw_idx in &self.tri_order {
                self.triangles.push(fresh_raw_tris[raw_idx]);
            }
            let cur_area = refit_bvh_bottom_up(&mut self.nodes, &self.triangles);
            if cur_area <= self.initial_root_area * 2.2 + 0.5 {
                return DynamicBvhUpdateKind::Refit;
            }
        }

        // Structural change or SAH surface-area bloat > 2.2x -> clean SAH rebuild
        let (built, order, root_area) = build_sah_bvh_with_order(fresh_raw_tris);
        self.nodes = built.nodes;
        self.triangles = built.triangles;
        self.tri_order = order;
        self.initial_root_area = root_area;
        DynamicBvhUpdateKind::Rebuild
    }

    pub fn active_tri_count(&self) -> u32 {
        self.tri_order.len() as u32
    }
}

#[derive(Clone, Copy)]
struct TriBounds {
    mn: Vec3,
    mx: Vec3,
    centroid: Vec3,
}

/// Appends a transformed `CpuMesh` into a flat triangle array for BVH construction.
/// `object_id` is encoded into the upper 16 bits of `meta[0]` (`0` = static, `1..=65535` = dynamic object ID).
pub fn append_mesh_triangles(
    out: &mut Vec<GpuPtTri>,
    mesh: &CpuMesh,
    model: Mat4,
    mat_id: u32,
    object_id: u32,
) {
    append_mesh_triangles_with_wind(
        out,
        mesh,
        model,
        mat_id,
        object_id,
        None,
        [1.0, 0.0, 0.0],
        0.0,
        0.0,
        0.0,
    );
}

/// M14: Appends a transformed `CpuMesh` with optional coherent wind-sway vertex deformation matching `pbr.wgsl`.
#[allow(clippy::too_many_arguments)]
pub fn append_mesh_triangles_with_wind(
    out: &mut Vec<GpuPtTri>,
    mesh: &CpuMesh,
    model: Mat4,
    mat_id: u32,
    object_id: u32,
    wind_sway: Option<&vstruc_core::WindSway3dSpec>,
    wind_dir: [f32; 3],
    wind_speed: f32,
    wind_gust: f32,
    time_sec: f32,
) {
    let normal_mat = model.inverse().transpose();
    let packed_mat_obj = ((object_id & 0xffff) << 16) | (mat_id & 0xffff);
    let active_wind = wind_sway.filter(|w| w.amplitude_m > 0.0001 && wind_speed > 0.001);
    for tri in mesh.indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= mesh.vertices.len() || i1 >= mesh.vertices.len() || i2 >= mesh.vertices.len() {
            continue;
        }
        let a = mesh.vertices[i0];
        let b = mesh.vertices[i1];
        let c = mesh.vertices[i2];

        let la = Vec3::from_array(a.position);
        let lb = Vec3::from_array(b.position);
        let lc = Vec3::from_array(c.position);
        let mut p0 = model.transform_point3(la);
        let mut p1 = model.transform_point3(lb);
        let mut p2 = model.transform_point3(lc);
        if let Some(sway) = active_wind {
            p0 += crate::math::evaluate_wind_offset_cpu(
                la, p0, wind_dir, wind_speed, wind_gust, sway, time_sec,
            );
            p1 += crate::math::evaluate_wind_offset_cpu(
                lb, p1, wind_dir, wind_speed, wind_gust, sway, time_sec,
            );
            p2 += crate::math::evaluate_wind_offset_cpu(
                lc, p2, wind_dir, wind_speed, wind_gust, sway, time_sec,
            );
        }
        let e1 = p1 - p0;
        let e2 = p2 - p0;
        let cross = e1.cross(e2);
        if cross.length_squared() < 1e-12 {
            continue; // Skip degenerate slivers
        }
        let geo_n = cross.normalize();

        let xf_n = |n: [f32; 3]| -> Vec3 {
            normal_mat
                .transform_vector3(Vec3::from_array(n))
                .normalize_or(geo_n)
        };
        let n0 = xf_n(a.normal);
        let n1 = xf_n(b.normal);
        let n2 = xf_n(c.normal);
        let t0 = model
            .transform_vector3(Vec3::new(a.tangent[0], a.tangent[1], a.tangent[2]))
            .normalize_or(Vec3::X);

        out.push(GpuPtTri {
            v0_u0: [p0.x, p0.y, p0.z, a.uv[0]],
            e1_v0: [e1.x, e1.y, e1.z, a.uv[1]],
            e2_u1: [e2.x, e2.y, e2.z, b.uv[0]],
            n0_v1: [n0.x, n0.y, n0.z, b.uv[1]],
            n1_u2: [n1.x, n1.y, n1.z, c.uv[0]],
            n2_v2: [n2.x, n2.y, n2.z, c.uv[1]],
            t0_hand: [t0.x, t0.y, t0.z, a.tangent[3]],
            meta: [
                packed_mat_obj,
                pack_unorm4x8(a.color),
                pack_unorm4x8(b.color),
                pack_unorm4x8(c.color),
            ],
        });
    }
}

/// Builds a fast 8-bin Surface Area Heuristic (SAH) flat BVH over `raw_tris`.
pub fn build_sah_bvh(raw_tris: Vec<GpuPtTri>) -> BuiltBvh {
    build_sah_bvh_with_order(raw_tris).0
}

/// Builds a flat SAH BVH and also returns the triangle reorder mapping and initial root surface area for refit.
pub fn build_sah_bvh_with_order(raw_tris: Vec<GpuPtTri>) -> (BuiltBvh, Vec<usize>, f32) {
    if raw_tris.is_empty() {
        return (
            BuiltBvh {
                nodes: vec![GpuBvhNode {
                    aabb_min: [0.0; 3],
                    left_or_first: 0,
                    aabb_max: [0.0; 3],
                    tri_count: 0,
                }],
                triangles: vec![GpuPtTri::zeroed()],
            },
            Vec::new(),
            0.0,
        );
    }

    let n = raw_tris.len();
    let bounds: Vec<TriBounds> = raw_tris
        .iter()
        .map(|t| {
            let p0 = Vec3::new(t.v0_u0[0], t.v0_u0[1], t.v0_u0[2]);
            let p1 = p0 + Vec3::new(t.e1_v0[0], t.e1_v0[1], t.e1_v0[2]);
            let p2 = p0 + Vec3::new(t.e2_u1[0], t.e2_u1[1], t.e2_u1[2]);
            let mn = p0.min(p1).min(p2);
            let mx = p0.max(p1).max(p2);
            TriBounds {
                mn,
                mx,
                centroid: (p0 + p1 + p2) * (1.0 / 3.0),
            }
        })
        .collect();

    let mut tri_indices: Vec<usize> = (0..n).collect();
    let mut nodes: Vec<GpuBvhNode> = Vec::with_capacity(n * 2);
    nodes.push(GpuBvhNode {
        aabb_min: [0.0; 3],
        left_or_first: 0,
        aabb_max: [0.0; 3],
        tri_count: n as u32,
    });
    update_node_bounds(0, &mut nodes, &tri_indices, &bounds);
    let root_area = aabb_area(
        Vec3::from_array(nodes[0].aabb_min),
        Vec3::from_array(nodes[0].aabb_max),
    );
    subdivide_sah(0, &mut nodes, &mut tri_indices, &bounds, 0);

    let ordered_tris: Vec<GpuPtTri> = tri_indices.iter().map(|&i| raw_tris[i]).collect();
    (
        BuiltBvh {
            nodes,
            triangles: ordered_tris,
        },
        tri_indices,
        root_area,
    )
}

/// M13: O(N) bottom-up AABB refit for an existing BVH topology whose triangles moved/deformed.
/// Because `subdivide_sah` always allocates children at indices strictly greater than their parent,
/// iterating `nodes` in reverse order guarantees children are refreshed before parents.
/// Returns the updated root surface area.
pub fn refit_bvh_bottom_up(nodes: &mut [GpuBvhNode], triangles: &[GpuPtTri]) -> f32 {
    if nodes.is_empty() {
        return 0.0;
    }
    let eps = Vec3::splat(1e-4);
    for idx in (0..nodes.len()).rev() {
        let tc = nodes[idx].tri_count as usize;
        if tc > 0 {
            let first = nodes[idx].left_or_first as usize;
            let end = (first + tc).min(triangles.len());
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            for t in &triangles[first..end] {
                let p0 = Vec3::new(t.v0_u0[0], t.v0_u0[1], t.v0_u0[2]);
                let p1 = p0 + Vec3::new(t.e1_v0[0], t.e1_v0[1], t.e1_v0[2]);
                let p2 = p0 + Vec3::new(t.e2_u1[0], t.e2_u1[1], t.e2_u1[2]);
                mn = mn.min(p0).min(p1).min(p2);
                mx = mx.max(p0).max(p1).max(p2);
            }
            nodes[idx].aabb_min = (mn - eps).to_array();
            nodes[idx].aabb_max = (mx + eps).to_array();
        } else {
            let l = nodes[idx].left_or_first as usize;
            let r = l + 1;
            if r < nodes.len() {
                let mn =
                    Vec3::from_array(nodes[l].aabb_min).min(Vec3::from_array(nodes[r].aabb_min));
                let mx =
                    Vec3::from_array(nodes[l].aabb_max).max(Vec3::from_array(nodes[r].aabb_max));
                nodes[idx].aabb_min = mn.to_array();
                nodes[idx].aabb_max = mx.to_array();
            }
        }
    }
    aabb_area(
        Vec3::from_array(nodes[0].aabb_min),
        Vec3::from_array(nodes[0].aabb_max),
    )
}

#[inline]
fn aabb_area(mn: Vec3, mx: Vec3) -> f32 {
    let e = (mx - mn).max(Vec3::ZERO);
    2.0 * (e.x * e.y + e.y * e.z + e.z * e.x)
}

fn update_node_bounds(
    node_idx: usize,
    nodes: &mut [GpuBvhNode],
    tri_indices: &[usize],
    bounds: &[TriBounds],
) {
    let first = nodes[node_idx].left_or_first as usize;
    let count = nodes[node_idx].tri_count as usize;
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for &ti in &tri_indices[first..first + count] {
        mn = mn.min(bounds[ti].mn);
        mx = mx.max(bounds[ti].mx);
    }
    // Slight epsilon pad avoids zero-thickness axis-aligned quad slab misses
    let eps = Vec3::splat(1e-4);
    nodes[node_idx].aabb_min = (mn - eps).to_array();
    nodes[node_idx].aabb_max = (mx + eps).to_array();
}

fn subdivide_sah(
    node_idx: usize,
    nodes: &mut Vec<GpuBvhNode>,
    tri_indices: &mut [usize],
    bounds: &[TriBounds],
    depth: u32,
) {
    const MAX_LEAF_TRIS: usize = 4;
    const MAX_DEPTH: u32 = 28;
    const BINS: usize = 8;

    let first = nodes[node_idx].left_or_first as usize;
    let count = nodes[node_idx].tri_count as usize;
    if count <= MAX_LEAF_TRIS || depth >= MAX_DEPTH {
        return;
    }

    let parent_mn = Vec3::from_array(nodes[node_idx].aabb_min);
    let parent_mx = Vec3::from_array(nodes[node_idx].aabb_max);
    let parent_cost = count as f32 * aabb_area(parent_mn, parent_mx);

    // Evaluate 8-bin SAH across X, Y, Z axes
    let mut best_axis = 0usize;
    let mut best_pos = 0.0f32;
    let mut best_cost = f32::INFINITY;

    for axis in 0..3 {
        let mut c_min = f32::INFINITY;
        let mut c_max = f32::NEG_INFINITY;
        for &ti in &tri_indices[first..first + count] {
            let c = bounds[ti].centroid[axis];
            if c < c_min {
                c_min = c;
            }
            if c > c_max {
                c_max = c;
            }
        }
        let extent = c_max - c_min;
        if extent < 1e-6 {
            continue;
        }

        let mut bin_mn = [Vec3::splat(f32::INFINITY); BINS];
        let mut bin_mx = [Vec3::splat(f32::NEG_INFINITY); BINS];
        let mut bin_cnt = [0u32; BINS];
        let scale = BINS as f32 / extent;

        for &ti in &tri_indices[first..first + count] {
            let b = (((bounds[ti].centroid[axis] - c_min) * scale) as usize).min(BINS - 1);
            bin_cnt[b] += 1;
            bin_mn[b] = bin_mn[b].min(bounds[ti].mn);
            bin_mx[b] = bin_mx[b].max(bounds[ti].mx);
        }

        let mut left_area = [0.0f32; BINS - 1];
        let mut left_cnt = [0u32; BINS - 1];
        let mut right_area = [0.0f32; BINS - 1];
        let mut right_cnt = [0u32; BINS - 1];

        let mut l_mn = Vec3::splat(f32::INFINITY);
        let mut l_mx = Vec3::splat(f32::NEG_INFINITY);
        let mut l_sum = 0u32;
        let mut r_mn = Vec3::splat(f32::INFINITY);
        let mut r_mx = Vec3::splat(f32::NEG_INFINITY);
        let mut r_sum = 0u32;

        for i in 0..(BINS - 1) {
            l_sum += bin_cnt[i];
            left_cnt[i] = l_sum;
            if bin_cnt[i] > 0 {
                l_mn = l_mn.min(bin_mn[i]);
                l_mx = l_mx.max(bin_mx[i]);
            }
            left_area[i] = if l_sum > 0 {
                aabb_area(l_mn, l_mx)
            } else {
                0.0
            };

            let ri = BINS - 1 - i;
            r_sum += bin_cnt[ri];
            right_cnt[BINS - 2 - i] = r_sum;
            if bin_cnt[ri] > 0 {
                r_mn = r_mn.min(bin_mn[ri]);
                r_mx = r_mx.max(bin_mx[ri]);
            }
            right_area[BINS - 2 - i] = if r_sum > 0 {
                aabb_area(r_mn, r_mx)
            } else {
                0.0
            };
        }

        let step = extent / BINS as f32;
        for i in 0..(BINS - 1) {
            if left_cnt[i] == 0 || right_cnt[i] == 0 {
                continue;
            }
            let cost = left_cnt[i] as f32 * left_area[i] + right_cnt[i] as f32 * right_area[i];
            if cost < best_cost {
                best_cost = cost;
                best_axis = axis;
                best_pos = c_min + (i + 1) as f32 * step;
            }
        }
    }

    if best_cost >= parent_cost {
        return;
    }

    // In-place partition around best_pos
    let mut i = first;
    let mut j = first + count - 1;
    while i <= j {
        if bounds[tri_indices[i]].centroid[best_axis] < best_pos {
            i += 1;
        } else {
            tri_indices.swap(i, j);
            if j == 0 {
                break;
            }
            j -= 1;
        }
    }
    let left_count = i - first;
    if left_count == 0 || left_count == count {
        return;
    }

    let left_idx = nodes.len();
    let right_idx = left_idx + 1;
    nodes.push(GpuBvhNode {
        aabb_min: [0.0; 3],
        left_or_first: first as u32,
        aabb_max: [0.0; 3],
        tri_count: left_count as u32,
    });
    nodes.push(GpuBvhNode {
        aabb_min: [0.0; 3],
        left_or_first: i as u32,
        aabb_max: [0.0; 3],
        tri_count: (count - left_count) as u32,
    });
    nodes[node_idx].left_or_first = left_idx as u32;
    nodes[node_idx].tri_count = 0; // Mark internal

    update_node_bounds(left_idx, nodes, tri_indices, bounds);
    update_node_bounds(right_idx, nodes, tri_indices, bounds);
    subdivide_sah(left_idx, nodes, tri_indices, bounds, depth + 1);
    subdivide_sah(right_idx, nodes, tri_indices, bounds, depth + 1);
}

/// CPU ray-triangle & BVH intersection helper (used by M4 unit tests to verify BVH vs brute-force).
pub fn trace_bvh_cpu(bvh: &BuiltBvh, origin: Vec3, dir: Vec3) -> Option<(f32, usize)> {
    let inv_dir = Vec3::new(
        if dir.x.abs() > 1e-8 { 1.0 / dir.x } else { 1e9 },
        if dir.y.abs() > 1e-8 { 1.0 / dir.y } else { 1e9 },
        if dir.z.abs() > 1e-8 { 1.0 / dir.z } else { 1e9 },
    );
    let mut stack = [0usize; 32];
    let mut sp = 0usize;
    stack[sp] = 0;
    sp += 1;

    let mut best_t = f32::INFINITY;
    let mut best_idx = None;

    while sp > 0 {
        sp -= 1;
        let node = bvh.nodes[stack[sp]];
        if !hit_aabb(
            Vec3::from_array(node.aabb_min),
            Vec3::from_array(node.aabb_max),
            origin,
            inv_dir,
            best_t,
        ) {
            continue;
        }
        if node.tri_count > 0 {
            let first = node.left_or_first as usize;
            let end = first + node.tri_count as usize;
            for ti in first..end {
                if let Some(t) = hit_tri_mt(&bvh.triangles[ti], origin, dir, best_t) {
                    best_t = t;
                    best_idx = Some(ti);
                }
            }
        } else if sp + 2 <= 32 {
            let l = node.left_or_first as usize;
            stack[sp] = l;
            stack[sp + 1] = l + 1;
            sp += 2;
        }
    }
    best_idx.map(|i| (best_t, i))
}

#[inline]
fn hit_aabb(mn: Vec3, mx: Vec3, ro: Vec3, inv_d: Vec3, max_t: f32) -> bool {
    let t0 = (mn - ro) * inv_d;
    let t1 = (mx - ro) * inv_d;
    let tmin = t0.min(t1).max_element().max(1e-4);
    let tmax = t0.max(t1).min_element().min(max_t);
    tmax >= tmin
}

#[inline]
pub fn hit_tri_mt(tri: &GpuPtTri, ro: Vec3, rd: Vec3, max_t: f32) -> Option<f32> {
    let v0 = Vec3::new(tri.v0_u0[0], tri.v0_u0[1], tri.v0_u0[2]);
    let e1 = Vec3::new(tri.e1_v0[0], tri.e1_v0[1], tri.e1_v0[2]);
    let e2 = Vec3::new(tri.e2_u1[0], tri.e2_u1[1], tri.e2_u1[2]);
    let p = rd.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv_det = 1.0 / det;
    let tv = ro - v0;
    let u = tv.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = tv.cross(e1);
    let v = rd.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv_det;
    if t > 1e-4 && t < max_t {
        Some(t)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::make_box;

    #[test]
    fn dynamic_bvh_refit_matches_bruteforce_and_rebuilds_on_bloat() {
        let m = make_box(1.0, 1.0, 1.0, 1.0);
        let mut raw0 = Vec::new();
        append_mesh_triangles(
            &mut raw0,
            &m,
            Mat4::from_translation(Vec3::new(0.0, 0.5, 0.0)),
            0,
            1,
        );
        append_mesh_triangles(
            &mut raw0,
            &m,
            Mat4::from_translation(Vec3::new(2.0, 0.5, 0.0)),
            0,
            2,
        );

        let mut dyn_state = DynamicBvhState::default();
        assert_eq!(dyn_state.update(raw0), DynamicBvhUpdateKind::Rebuild);

        // Move both boxes slightly -> MUST hit O(N) Refit path and match brute-force ray hit!
        let mut raw1 = Vec::new();
        append_mesh_triangles(
            &mut raw1,
            &m,
            Mat4::from_translation(Vec3::new(0.4, 0.8, -0.3)) * Mat4::from_rotation_y(0.45),
            0,
            1,
        );
        append_mesh_triangles(
            &mut raw1,
            &m,
            Mat4::from_translation(Vec3::new(2.2, 0.6, 0.2)),
            0,
            2,
        );
        assert_eq!(dyn_state.update(raw1), DynamicBvhUpdateKind::Refit);

        let built = BuiltBvh {
            nodes: dyn_state.nodes.clone(),
            triangles: dyn_state.triangles.clone(),
        };
        let ro = Vec3::new(0.4, 0.8, 3.0);
        let rd = Vec3::NEG_Z;
        let bvh_hit = trace_bvh_cpu(&built, ro, rd).expect("refit bvh should hit moved box");
        let mut brute_t = f32::INFINITY;
        for tri in &built.triangles {
            if let Some(t) = hit_tri_mt(tri, ro, rd, brute_t) {
                brute_t = t;
            }
        }
        assert!(
            (bvh_hit.0 - brute_t).abs() < 1e-4,
            "refit t={} vs brute t={}",
            bvh_hit.0,
            brute_t
        );

        // Huge separation causes root surface area > 2.2x -> must automatically trigger Rebuild!
        let mut raw2 = Vec::new();
        append_mesh_triangles(
            &mut raw2,
            &m,
            Mat4::from_translation(Vec3::new(-15.0, 0.5, 0.0)),
            0,
            1,
        );
        append_mesh_triangles(
            &mut raw2,
            &m,
            Mat4::from_translation(Vec3::new(15.0, 0.5, 0.0)),
            0,
            2,
        );
        assert_eq!(dyn_state.update(raw2), DynamicBvhUpdateKind::Rebuild);
    }
}
