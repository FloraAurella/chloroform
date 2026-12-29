// M10 Precision Geometry & Mesh Operations SDK (`chl-three/geometry`)
// Eliminates razor-sharp 90-degree CG edges and flat-sheet artifacts via:
//   - Area-weighted normals with crease-angle splitting (flat faces stay flat, bevels roll smoothly)
//   - Watertight 26-region rounded/chamfered boxes & hollow beveled frames
//   - Solidify (true physical thickness on open shells/sheets)
//   - Twist-free Bishop parallel-transport curve extrusion & multi-section surface lofting
//   - LOD-guarded midpoint subdivision & seam-safe normal displacement
//   - Real physical panel seams (panelized cladding) & mechanical fasteners
//   - Explicit GeometryBudgetTracker for near/mid/far LOD governance

import * as THREE from "three";

export const LOD_LEVELS = Object.freeze({
  near: 2,
  mid: 1,
  far: 0,
});

export function normalizeLod(lod = "near") {
  const k = String(lod || "near").toLowerCase();
  return k === "far" ? "far" : k === "mid" ? "mid" : "near";
}

/**
 * Generates clean triplanar box-projected UVs on any BufferGeometry (especially CSG, Extrude, Bevel).
 */
export function applyBoxUVLocal(geometry, uvPerMeter = 1.0) {
  const g = geometry.index ? geometry.toNonIndexed() : geometry;
  if (!g.attributes.normal) g.computeVertexNormals();
  const pos = g.attributes.position;
  const nrm = g.attributes.normal;
  const uvArr = new Float32Array(pos.count * 2);
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
    const nx = Math.abs(nrm.getX(i));
    const ny = Math.abs(nrm.getY(i));
    const nz = Math.abs(nrm.getZ(i));
    let u, v;
    if (ny >= nx && ny >= nz) {
      u = x * uvPerMeter;
      v = z * uvPerMeter;
    } else if (nx >= nz) {
      u = z * uvPerMeter;
      v = y * uvPerMeter;
    } else {
      u = x * uvPerMeter;
      v = y * uvPerMeter;
    }
    uvArr[i * 2] = u;
    uvArr[i * 2 + 1] = v;
  }
  g.setAttribute("uv", new THREE.BufferAttribute(uvArr, 2));
  return g;
}

function posKey(x, y, z) {
  return `${Math.round(x * 1e4)},${Math.round(y * 1e4)},${Math.round(z * 1e4)}`;
}

/**
 * Computes face-area-weighted vertex normals with crease-angle hard-edge splitting
 * (equivalent to Blender's Weighted Normal modifier).
 * Large planar faces stay 100% optically flat while narrow bevel strips smoothly roll specular highlights!
 */
export function computeWeightedNormals(
  geometry,
  { creaseAngleDeg = 46, areaPower = 2.0 } = {}
) {
  const g = geometry.index ? geometry.toNonIndexed() : geometry;
  const pos = g.attributes.position;
  const count = pos.count;
  const triCount = Math.floor(count / 3);
  const cosThresh = Math.cos((creaseAngleDeg * Math.PI) / 180);

  const faceNormals = new Float32Array(triCount * 3);
  const faceWeights = new Float32Array(triCount);
  const buckets = new Map();

  for (let t = 0; t < triCount; t++) {
    const i0 = t * 3;
    const ax = pos.getX(i0), ay = pos.getY(i0), az = pos.getZ(i0);
    const bx = pos.getX(i0 + 1), by = pos.getY(i0 + 1), bz = pos.getZ(i0 + 1);
    const cx = pos.getX(i0 + 2), cy = pos.getY(i0 + 2), cz = pos.getZ(i0 + 2);

    const e1x = bx - ax, e1y = by - ay, e1z = bz - az;
    const e2x = cx - ax, e2y = cy - ay, e2z = cz - az;
    const nx = e1y * e2z - e1z * e2y;
    const ny = e1z * e2x - e1x * e2z;
    const nz = e1x * e2y - e1y * e2x;
    const len = Math.hypot(nx, ny, nz);
    const area = 0.5 * len;
    if (len > 1e-10) {
      faceNormals[t * 3] = nx / len;
      faceNormals[t * 3 + 1] = ny / len;
      faceNormals[t * 3 + 2] = nz / len;
      faceWeights[t] = Math.pow(Math.max(area, 1e-8), areaPower);
    } else {
      faceNormals[t * 3] = 0;
      faceNormals[t * 3 + 1] = 1;
      faceNormals[t * 3 + 2] = 0;
      faceWeights[t] = 1e-12;
    }

    for (let k = 0; k < 3; k++) {
      const vi = i0 + k;
      const key = posKey(pos.getX(vi), pos.getY(vi), pos.getZ(vi));
      let arr = buckets.get(key);
      if (!arr) {
        arr = [];
        buckets.set(key, arr);
      }
      arr.push(t);
    }
  }

  const outNormals = new Float32Array(count * 3);
  for (let t = 0; t < triCount; t++) {
    const fnx = faceNormals[t * 3];
    const fny = faceNormals[t * 3 + 1];
    const fnz = faceNormals[t * 3 + 2];

    for (let k = 0; k < 3; k++) {
      const vi = t * 3 + k;
      const key = posKey(pos.getX(vi), pos.getY(vi), pos.getZ(vi));
      const adj = buckets.get(key);
      let sx = 0, sy = 0, sz = 0;
      for (let j = 0; j < adj.length; j++) {
        const ot = adj[j];
        const onx = faceNormals[ot * 3];
        const ony = faceNormals[ot * 3 + 1];
        const onz = faceNormals[ot * 3 + 2];
        const d = fnx * onx + fny * ony + fnz * onz;
        if (d >= cosThresh) {
          const w = faceWeights[ot];
          sx += onx * w;
          sy += ony * w;
          sz += onz * w;
        }
      }
      const sl = Math.hypot(sx, sy, sz);
      if (sl > 1e-8) {
        outNormals[vi * 3] = sx / sl;
        outNormals[vi * 3 + 1] = sy / sl;
        outNormals[vi * 3 + 2] = sz / sl;
      } else {
        outNormals[vi * 3] = fnx;
        outNormals[vi * 3 + 1] = fny;
        outNormals[vi * 3 + 2] = fnz;
      }
    }
  }

  g.setAttribute("normal", new THREE.BufferAttribute(outNormals, 3));
  return g;
}

/**
 * Explicitly controls shading mode: `"weighted"` (face-area weighted + crease split),
 * `"smooth"` (welded smooth normals), or `"flat"` (crisp per-face normals).
 */
export function applyShading(geometry, mode = "weighted", opts = {}) {
  const m = String(mode || "weighted").toLowerCase();
  if (m === "flat") {
    const g = geometry.index ? geometry.toNonIndexed() : geometry;
    g.computeVertexNormals();
    return g;
  }
  if (m === "smooth") {
    return computeWeightedNormals(geometry, { creaseAngleDeg: 180, areaPower: 1.0 });
  }
  return computeWeightedNormals(geometry, opts);
}

/**
 * Merges multiple BufferGeometries into a single clean non-indexed BufferGeometry
 * (position + normal + uv guaranteed).
 */
export function mergeGeometries(geometries) {
  const list = geometries.filter(Boolean).map((raw) => {
    const g = raw.index ? raw.toNonIndexed() : raw.clone();
    if (!g.attributes.normal) g.computeVertexNormals();
    if (!g.attributes.uv) {
      applyBoxUVLocal(g, 1.0);
    }
    return g;
  });
  let totalVerts = 0;
  for (const g of list) totalVerts += g.attributes.position.count;
  const pos = new Float32Array(totalVerts * 3);
  const nrm = new Float32Array(totalVerts * 3);
  const uv = new Float32Array(totalVerts * 2);
  let off = 0;
  for (const g of list) {
    const c = g.attributes.position.count;
    const gp = g.attributes.position;
    const gn = g.attributes.normal;
    const gu = g.attributes.uv;
    for (let i = 0; i < c; i++) {
      const vi = off + i;
      pos[vi * 3] = gp.getX(i);
      pos[vi * 3 + 1] = gp.getY(i);
      pos[vi * 3 + 2] = gp.getZ(i);
      nrm[vi * 3] = gn.getX(i);
      nrm[vi * 3 + 1] = gn.getY(i);
      nrm[vi * 3 + 2] = gn.getZ(i);
      uv[vi * 2] = gu.getX(i);
      uv[vi * 2 + 1] = gu.getY(i);
    }
    off += c;
  }
  const merged = new THREE.BufferGeometry();
  merged.setAttribute("position", new THREE.BufferAttribute(pos, 3));
  merged.setAttribute("normal", new THREE.BufferAttribute(nrm, 3));
  merged.setAttribute("uv", new THREE.BufferAttribute(uv, 2));
  return merged;
}

/**
 * Builds a watertight 26-region rounded or chamfered box centered at origin.
 * Replaces sharp `BoxGeometry` everywhere real bevel highlights matter.
 */
export function createRoundedBox(
  width = 1.0,
  height = 1.0,
  depth = 1.0,
  {
    radius = 0.015,
    segments = 3,
    chamfer = false,
    uvPerMeter = 1.0,
    shading = "weighted",
    lod = "near",
  } = {}
) {
  const effLod = normalizeLod(lod);
  const r = Math.min(Math.max(radius, 0.0005), Math.min(width, height, depth) * 0.45);
  const seg = chamfer
    ? 1
    : effLod === "far"
      ? 1
      : effLod === "mid"
        ? Math.min(Math.max(1, segments), 2)
        : Math.max(1, Math.min(segments, 6));

  // Subdivide a unit cube into (2*seg + 1) cells per axis, placing interior bands tightly on the bevel zones
  const axisCoords = (halfLen) => {
    const inner = Math.max(0, halfLen - r);
    const coords = [];
    for (let i = 0; i <= seg; i++) {
      const a = (i / seg) * (Math.PI * 0.5);
      coords.push(-inner - Math.cos(a) * r);
    }
    for (let i = 0; i <= seg; i++) {
      const a = (i / seg) * (Math.PI * 0.5);
      coords.push(inner + Math.sin(a) * r);
    }
    return coords;
  };

  const hx = width * 0.5;
  const hy = height * 0.5;
  const hz = depth * 0.5;
  const ix = Math.max(0, hx - r);
  const iy = Math.max(0, hy - r);
  const iz = Math.max(0, hz - r);

  // Build exact beveled box by mapping BoxGeometry grid points onto the rounded box surface
  const gridN = seg * 2 + 1;
  const raw = new THREE.BoxGeometry(width, height, depth, gridN, gridN, gridN);
  const pos = raw.attributes.position;

  const xs = axisCoords(hx);
  const ys = axisCoords(hy);
  const zs = axisCoords(hz);
  const snapAxis = (val, half, table) => {
    const t = ((val / half) + 1) * 0.5; // [0..1]
    const idx = Math.max(0, Math.min(table.length - 1, Math.round(t * (table.length - 1))));
    return table[idx];
  };

  for (let i = 0; i < pos.count; i++) {
    let x = snapAxis(pos.getX(i), hx, xs);
    let y = snapAxis(pos.getY(i), hy, ys);
    let z = snapAxis(pos.getZ(i), hz, zs);

    // Clamp onto inner core and push along radial direction by exact radius `r`
    const cx = Math.max(-ix, Math.min(ix, x));
    const cy = Math.max(-iy, Math.min(iy, y));
    const cz = Math.max(-iz, Math.min(iz, z));
    const dx = x - cx;
    const dy = y - cy;
    const dz = z - cz;
    const dLen = Math.hypot(dx, dy, dz);
    if (dLen > 1e-6) {
      x = cx + (dx / dLen) * r;
      y = cy + (dy / dLen) * r;
      z = cz + (dz / dLen) * r;
    }
    pos.setXYZ(i, x, y, z);
  }

  let geo = raw.toNonIndexed();
  geo = applyShading(geo, shading, { creaseAngleDeg: chamfer ? 32 : 52, areaPower: 2.2 });
  applyBoxUVLocal(geo, uvPerMeter);
  return geo;
}

function addRoundedRectPath(pathOrShape, x, y, w, h, r, clockwise = false) {
  const cr = Math.min(Math.max(r, 0), Math.min(w, h) * 0.45);
  const x0 = x - w * 0.5;
  const x1 = x + w * 0.5;
  const y0 = y - h * 0.5;
  const y1 = y + h * 0.5;
  if (cr <= 1e-4) {
    if (!clockwise) {
      pathOrShape.moveTo(x0, y0);
      pathOrShape.lineTo(x1, y0);
      pathOrShape.lineTo(x1, y1);
      pathOrShape.lineTo(x0, y1);
      pathOrShape.closePath();
    } else {
      pathOrShape.moveTo(x0, y0);
      pathOrShape.lineTo(x0, y1);
      pathOrShape.lineTo(x1, y1);
      pathOrShape.lineTo(x1, y0);
      pathOrShape.closePath();
    }
    return;
  }
  if (!clockwise) {
    pathOrShape.moveTo(x0 + cr, y0);
    pathOrShape.lineTo(x1 - cr, y0);
    pathOrShape.quadraticCurveTo(x1, y0, x1, y0 + cr);
    pathOrShape.lineTo(x1, y1 - cr);
    pathOrShape.quadraticCurveTo(x1, y1, x1 - cr, y1);
    pathOrShape.lineTo(x0 + cr, y1);
    pathOrShape.quadraticCurveTo(x0, y1, x0, y1 - cr);
    pathOrShape.lineTo(x0, y0 + cr);
    pathOrShape.quadraticCurveTo(x0, y0, x0 + cr, y0);
    pathOrShape.closePath();
  } else {
    pathOrShape.moveTo(x0 + cr, y0);
    pathOrShape.quadraticCurveTo(x0, y0, x0, y0 + cr);
    pathOrShape.lineTo(x0, y1 - cr);
    pathOrShape.quadraticCurveTo(x0, y1, x0 + cr, y1);
    pathOrShape.lineTo(x1 - cr, y1);
    pathOrShape.quadraticCurveTo(x1, y1, x1, y1 - cr);
    pathOrShape.lineTo(x1, y0 + cr);
    pathOrShape.quadraticCurveTo(x1, y0, x1 - cr, y0);
    pathOrShape.closePath();
  }
}

/**
 * Builds a true hollow beveled rectangular or rounded frame centered at origin (Z-aligned depth).
 */
export function createRoundedFrame({
  width = 1.2,
  height = 1.5,
  depth = 0.12,
  border = 0.075,
  bevel = 0.008,
  cornerRadius = 0.0,
  uvPerMeter = 1.0,
  shading = "weighted",
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const b = Math.min(border, Math.min(width, height) * 0.45);
  const bev = Math.min(Math.max(bevel, 0.001), Math.min(b * 0.35, depth * 0.35));
  const bevSegs = effLod === "far" ? 1 : effLod === "mid" ? 2 : 3;

  const shape = new THREE.Shape();
  addRoundedRectPath(shape, 0, 0, width - bev * 2, height - bev * 2, cornerRadius, false);

  const innerW = Math.max(0.02, width - b * 2 + bev * 2);
  const innerH = Math.max(0.02, height - b * 2 + bev * 2);
  const hole = new THREE.Path();
  addRoundedRectPath(hole, 0, 0, innerW, innerH, Math.max(0, cornerRadius - b * 0.5), true);
  shape.holes.push(hole);

  const coreDepth = Math.max(0.004, depth - bev * 2);
  let geo = new THREE.ExtrudeGeometry(shape, {
    depth: coreDepth,
    bevelEnabled: true,
    bevelThickness: bev,
    bevelSize: bev,
    bevelSegments: bevSegs,
    curveSegments: effLod === "far" ? 6 : 12,
  });
  geo.translate(0, 0, -coreDepth * 0.5);
  geo = applyShading(geo, shading, { creaseAngleDeg: 45, areaPower: 2.2 });
  applyBoxUVLocal(geo, uvPerMeter);
  return geo;
}

/**
 * Gives any open 2D/3D surface real physical solid thickness (front shell + reversed back shell + stitched rim walls).
 */
export function solidifySurface(
  geometry,
  { thickness = 0.02, centerBias = 0.0, uvPerMeter = 1.0, shading = "weighted" } = {}
) {
  const src = geometry.index ? geometry.toNonIndexed() : geometry.clone();
  // Weld smooth vertex normals across coincident points so offset shells stay watertight
  const smooth = computeWeightedNormals(src, { creaseAngleDeg: 180, areaPower: 1.0 });
  const pos = smooth.attributes.position;
  const nrm = smooth.attributes.normal;
  const triCount = Math.floor(pos.count / 3);

  const halfF = thickness * (0.5 + centerBias * 0.5);
  const halfB = thickness * (0.5 - centerBias * 0.5);

  const outPos = [];
  const edgeMap = new Map();
  const pushTri = (a, b, c) => {
    outPos.push(a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]);
  };

  for (let t = 0; t < triCount; t++) {
    const fPts = [];
    const bPts = [];
    const keys = [];
    for (let k = 0; k < 3; k++) {
      const i = t * 3 + k;
      const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
      const nx = nrm.getX(i), ny = nrm.getY(i), nz = nrm.getZ(i);
      fPts.push([x + nx * halfF, y + ny * halfF, z + nz * halfF]);
      bPts.push([x - nx * halfB, y - ny * halfB, z - nz * halfB]);
      keys.push(posKey(x, y, z));
    }
    // Front face (CCW) and Back face (reversed winding)
    pushTri(fPts[0], fPts[1], fPts[2]);
    pushTri(bPts[0], bPts[2], bPts[1]);

    // Track directed edges to find open boundary perimeter
    for (let e = 0; e < 3; e++) {
      const eNext = (e + 1) % 3;
      const kA = keys[e];
      const kB = keys[eNext];
      const revKey = `${kB}->${kA}`;
      if (edgeMap.has(revKey)) {
        edgeMap.delete(revKey);
      } else {
        edgeMap.set(`${kA}->${kB}`, {
          fa: fPts[e],
          fb: fPts[eNext],
          ba: bPts[e],
          bb: bPts[eNext],
        });
      }
    }
  }

  // Stitch boundary rim quads cleanly
  for (const edge of edgeMap.values()) {
    pushTri(edge.fa, edge.ba, edge.bb);
    pushTri(edge.fa, edge.bb, edge.fb);
  }

  let out = new THREE.BufferGeometry();
  out.setAttribute("position", new THREE.BufferAttribute(new Float32Array(outPos), 3));
  out = applyShading(out, shading, { creaseAngleDeg: 42, areaPower: 2.0 });
  applyBoxUVLocal(out, uvPerMeter);
  return out;
}

/**
 * Twist-free Bishop Parallel Transport curve extrusion of any 2D cross-section profile along a 3D path.
 * `profile2D`: array of `[u, v]` pairs in local cross-section space.
 * `pathPoints3D`: array of `[x, y, z]` or `THREE.Vector3` control points.
 */
export function createCurveExtrusion(
  profile2D,
  pathPoints3D,
  {
    tubularSegments = 32,
    closed = false,
    capEnds = true,
    uvPerMeter = 1.0,
    shading = "weighted",
    lod = "near",
  } = {}
) {
  const effLod = normalizeLod(lod);
  const segs =
    effLod === "far"
      ? Math.max(6, Math.round(tubularSegments * 0.35))
      : effLod === "mid"
        ? Math.max(10, Math.round(tubularSegments * 0.65))
        : Math.max(4, tubularSegments);

  const pts = pathPoints3D.map((p) =>
    p.isVector3 ? p.clone() : new THREE.Vector3(p[0], p[1], p[2])
  );
  const curve = new THREE.CatmullRomCurve3(pts, closed, "centripetal", 0.5);
  const samples = [];
  const tangents = [];
  const arcLens = [0];
  for (let i = 0; i <= segs; i++) {
    const t = i / segs;
    const p = curve.getPoint(t);
    samples.push(p);
    tangents.push(curve.getTangent(t).normalize());
    if (i > 0) {
      arcLens.push(arcLens[i - 1] + p.distanceTo(samples[i - 1]));
    }
  }

  // Compute twist-free Bishop parallel-transport frames
  const normals = [];
  const binormals = [];
  const t0 = tangents[0];
  const refUp = Math.abs(t0.y) < 0.92 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0);
  let nCur = new THREE.Vector3().crossVectors(refUp, t0).normalize();
  let bCur = new THREE.Vector3().crossVectors(t0, nCur).normalize();
  normals.push(nCur.clone());
  binormals.push(bCur.clone());

  for (let i = 1; i <= segs; i++) {
    const prevT = tangents[i - 1];
    const curT = tangents[i];
    const axis = new THREE.Vector3().crossVectors(prevT, curT);
    const axisLen = axis.length();
    if (axisLen > 1e-6) {
      axis.divideScalar(axisLen);
      const angle = Math.acos(Math.max(-1, Math.min(1, prevT.dot(curT))));
      const q = new THREE.Quaternion().setFromAxisAngle(axis, angle);
      nCur = nCur.clone().applyQuaternion(q).normalize();
    }
    bCur = new THREE.Vector3().crossVectors(curT, nCur).normalize();
    nCur = new THREE.Vector3().crossVectors(bCur, curT).normalize();
    normals.push(nCur.clone());
    binormals.push(bCur.clone());
  }

  const ringCount = profile2D.length;
  const ringLens = [0];
  for (let k = 1; k <= ringCount; k++) {
    const pA = profile2D[k - 1];
    const pB = profile2D[k % ringCount];
    ringLens.push(ringLens[k - 1] + Math.hypot(pB[0] - pA[0], pB[1] - pA[1]));
  }

  const sections = [];
  for (let i = 0; i <= segs; i++) {
    const p = samples[i];
    const n = normals[i];
    const b = binormals[i];
    const ring = [];
    for (let k = 0; k < ringCount; k++) {
      const [pu, pv] = profile2D[k];
      ring.push([
        p.x + n.x * pu + b.x * pv,
        p.y + n.y * pu + b.y * pv,
        p.z + n.z * pu + b.z * pv,
      ]);
    }
    sections.push(ring);
  }

  return createLoftedSurface(sections, {
    closedRing: true,
    capStart: !closed && capEnds,
    capEnd: !closed && capEnds,
    uvPerMeter,
    shading,
    uLengths: ringLens,
    vLengths: arcLens,
  });
}

/**
 * Multi-section surface loft connecting ordered 3D cross-section rings.
 */
export function createLoftedSurface(
  sections3D,
  {
    closedRing = true,
    capStart = false,
    capEnd = false,
    uvPerMeter = 1.0,
    shading = "weighted",
    uLengths = null,
    vLengths = null,
  } = {}
) {
  const numSec = sections3D.length;
  const ringN = sections3D[0].length;
  const toArr = (p) => (p.isVector3 ? [p.x, p.y, p.z] : [p[0], p[1], p[2]]);
  const secs = sections3D.map((r) => r.map(toArr));

  const outPos = [];
  const outUv = [];
  const pushVert = (p, u, v) => {
    outPos.push(p[0], p[1], p[2]);
    outUv.push(u, v);
  };

  const kMax = closedRing ? ringN : ringN - 1;
  for (let s = 0; s < numSec - 1; s++) {
    const v0 = vLengths ? vLengths[s] * uvPerMeter : s * 0.25 * uvPerMeter;
    const v1 = vLengths ? vLengths[s + 1] * uvPerMeter : (s + 1) * 0.25 * uvPerMeter;
    for (let k = 0; k < kMax; k++) {
      const kn = (k + 1) % ringN;
      const u0 = uLengths ? uLengths[k] * uvPerMeter : (k / ringN) * uvPerMeter;
      const u1 = uLengths ? uLengths[k + 1] * uvPerMeter : ((k + 1) / ringN) * uvPerMeter;
      const p00 = secs[s][k];
      const p10 = secs[s][kn];
      const p01 = secs[s + 1][k];
      const p11 = secs[s + 1][kn];
      pushVert(p00, u0, v0);
      pushVert(p10, u1, v0);
      pushVert(p11, u1, v1);

      pushVert(p00, u0, v0);
      pushVert(p11, u1, v1);
      pushVert(p01, u0, v1);
    }
  }

  const addCap = (ring, flip) => {
    let cx = 0, cy = 0, cz = 0;
    for (const p of ring) {
      cx += p[0]; cy += p[1]; cz += p[2];
    }
    const c = [cx / ring.length, cy / ring.length, cz / ring.length];
    for (let k = 0; k < ring.length; k++) {
      const kn = (k + 1) % ring.length;
      if (flip) {
        pushVert(c, 0.5, 0.5);
        pushVert(ring[kn], 1, 0);
        pushVert(ring[k], 0, 0);
      } else {
        pushVert(c, 0.5, 0.5);
        pushVert(ring[k], 0, 0);
        pushVert(ring[kn], 1, 0);
      }
    }
  };
  if (capStart) addCap(secs[0], true);
  if (capEnd) addCap(secs[numSec - 1], false);

  let geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(outPos), 3));
  geo.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(outUv), 2));
  geo = applyShading(geo, shading, { creaseAngleDeg: 45, areaPower: 2.0 });
  return geo;
}

/**
 * Deterministic 1->4 midpoint triangle subdivision (strictly LOD-bounded so far objects stay lightweight).
 */
export function subdivideGeometry(geometry, { levels = 1, lod = "near" } = {}) {
  const effLod = normalizeLod(lod);
  const maxLevels = effLod === "far" ? 0 : effLod === "mid" ? Math.min(levels, 1) : Math.min(levels, 3);
  let cur = geometry.index ? geometry.toNonIndexed() : geometry.clone();
  if (!cur.attributes.uv) applyBoxUVLocal(cur, 1.0);

  for (let lv = 0; lv < maxLevels; lv++) {
    const pos = cur.attributes.position;
    const uv = cur.attributes.uv;
    const triCount = Math.floor(pos.count / 3);
    const nextPos = new Float32Array(triCount * 4 * 3 * 3);
    const nextUv = new Float32Array(triCount * 4 * 3 * 2);
    let vp = 0;
    let vu = 0;

    const emit = (p, t) => {
      nextPos[vp++] = p[0]; nextPos[vp++] = p[1]; nextPos[vp++] = p[2];
      nextUv[vu++] = t[0]; nextUv[vu++] = t[1];
    };
    const mid3 = (a, b) => [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5];
    const mid2 = (a, b) => [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];

    for (let i = 0; i < triCount; i++) {
      const i0 = i * 3;
      const p0 = [pos.getX(i0), pos.getY(i0), pos.getZ(i0)];
      const p1 = [pos.getX(i0 + 1), pos.getY(i0 + 1), pos.getZ(i0 + 1)];
      const p2 = [pos.getX(i0 + 2), pos.getY(i0 + 2), pos.getZ(i0 + 2)];
      const u0 = [uv.getX(i0), uv.getY(i0)];
      const u1 = [uv.getX(i0 + 1), uv.getY(i0 + 1)];
      const u2 = [uv.getX(i0 + 2), uv.getY(i0 + 2)];

      const m01 = mid3(p0, p1), m12 = mid3(p1, p2), m20 = mid3(p2, p0);
      const t01 = mid2(u0, u1), t12 = mid2(u1, u2), t20 = mid2(u2, u0);

      emit(p0, u0); emit(m01, t01); emit(m20, t20);
      emit(m01, t01); emit(p1, u1); emit(m12, t12);
      emit(m20, t20); emit(m12, t12); emit(p2, u2);
      emit(m01, t01); emit(m12, t12); emit(m20, t20);
    }

    cur = new THREE.BufferGeometry();
    cur.setAttribute("position", new THREE.BufferAttribute(nextPos, 3));
    cur.setAttribute("uv", new THREE.BufferAttribute(nextUv, 2));
  }
  cur.computeVertexNormals();
  return cur;
}

/**
 * Seam-safe normal-direction geometric displacement (strictly skipped on `lod === "far"`).
 * Evaluates welded smooth normals at coincident positions so non-indexed triangles never split open!
 */
export function displaceGeometry(
  geometry,
  heightFn,
  { amplitude = 0.015, lod = "near", maskFn = null, shading = "weighted" } = {}
) {
  const effLod = normalizeLod(lod);
  if (effLod === "far" || Math.abs(amplitude) < 1e-6) {
    return geometry;
  }
  const effAmp = effLod === "mid" ? amplitude * 0.5 : amplitude;
  const g = computeWeightedNormals(geometry, { creaseAngleDeg: 180, areaPower: 1.0 });
  const pos = g.attributes.position;
  const nrm = g.attributes.normal;

  // Cache displacement per quantized position so shared vertices move identically (watertight!)
  const dispCache = new Map();
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
    const key = posKey(x, y, z);
    let dVec = dispCache.get(key);
    if (!dVec) {
      const nx = nrm.getX(i), ny = nrm.getY(i), nz = nrm.getZ(i);
      const mask = maskFn ? maskFn(x, y, z, nx, ny, nz) : 1.0;
      const h = heightFn(x, y, z, nx, ny, nz) * effAmp * mask;
      dVec = [x + nx * h, y + ny * h, z + nz * h];
      dispCache.set(key, dVec);
    }
    pos.setXYZ(i, dVec[0], dVec[1], dVec[2]);
  }
  pos.needsUpdate = true;
  return applyShading(g, shading, { creaseAngleDeg: 48, areaPower: 2.0 });
}

/**
 * Builds a panelized surface with real recessed physical seams/gaps & individually chamfered plates.
 */
export function createPanelizedSurface({
  width = 2.0,
  height = 1.2,
  depth = 0.03,
  cols = 2,
  rows = 2,
  gap = 0.008,
  bevel = 0.004,
  jitter = 0.0,
  rng = null,
  uvPerMeter = 1.0,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  if (effLod === "far") {
    return createRoundedBox(width, height, depth, {
      radius: bevel,
      chamfer: true,
      uvPerMeter,
      lod: "far",
    });
  }
  const panelW = (width - gap * (cols - 1)) / cols;
  const panelH = (height - gap * (rows - 1)) / rows;
  const parts = [];
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const zOff = jitter > 0 && rng ? rng.range(-jitter, jitter) : 0;
      const g = createRoundedBox(panelW, panelH, depth, {
        radius: Math.min(bevel, depth * 0.35),
        segments: effLod === "mid" ? 1 : 2,
        uvPerMeter,
        lod: effLod,
      });
      const px = -width * 0.5 + panelW * 0.5 + c * (panelW + gap);
      const py = -height * 0.5 + panelH * 0.5 + r * (panelH + gap);
      g.translate(px, py, zOff);
      parts.push(g);
    }
  }
  return mergeGeometries(parts);
}

/**
 * Creates a reusable mechanical fastener (`hex_bolt`, `rivet`, `phillips_screw`) aligned along +Y.
 * Automatically returns `null` when `lod === "far"` to respect triangle budgets.
 */
export function createFastener({
  kind = "hex_bolt",
  radius = 0.008,
  height = 0.006,
  withWasher = true,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  if (effLod === "far") return null;

  const parts = [];
  let baseY = 0;
  if (withWasher && effLod === "near") {
    const washerH = height * 0.28;
    const washer = new THREE.CylinderGeometry(radius * 1.45, radius * 1.45, washerH, 12);
    washer.translate(0, washerH * 0.5, 0);
    parts.push(washer);
    baseY = washerH;
  }

  if (kind === "rivet") {
    const dome = new THREE.SphereGeometry(
      radius,
      effLod === "near" ? 10 : 6,
      effLod === "near" ? 6 : 4,
      0,
      Math.PI * 2,
      0,
      Math.PI * 0.5
    );
    dome.scale(1, height / Math.max(radius, 1e-4), 1);
    dome.translate(0, baseY, 0);
    parts.push(dome);
  } else if (kind === "phillips_screw") {
    const head = new THREE.CylinderGeometry(radius * 0.92, radius, height, effLod === "near" ? 12 : 8);
    head.translate(0, baseY + height * 0.5, 0);
    parts.push(head);
  } else {
    // Hex bolt head + chamfered top cap
    const hex = new THREE.CylinderGeometry(radius, radius, height * 0.85, 6);
    hex.translate(0, baseY + height * 0.425, 0);
    parts.push(hex);
    if (effLod === "near") {
      const cap = new THREE.CylinderGeometry(radius * 0.82, radius, height * 0.18, 6);
      cap.translate(0, baseY + height * 0.91, 0);
      parts.push(cap);
    }
  }

  let geo = mergeGeometries(parts);
  geo = applyShading(geo, "weighted", { creaseAngleDeg: 38, areaPower: 1.5 });
  applyBoxUVLocal(geo, 12.0);
  return geo;
}

/**
 * Tracks geometric LOD distribution & enforces triangle budget discipline across a scene.
 */
export class GeometryBudgetTracker {
  constructor({ maxTriangles = 350000, maxMeshes = 8000 } = {}) {
    this.maxTriangles = maxTriangles;
    this.maxMeshes = maxMeshes;
    this.byLod = { near: 0, mid: 0, far: 0 };
    this.components = [];
  }

  record(name, object3d, lod = "near") {
    const effLod = normalizeLod(lod);
    let tris = 0;
    let meshes = 0;
    object3d.traverse((o) => {
      if (o.isMesh && o.geometry) {
        meshes++;
        const g = o.geometry;
        tris += g.index ? g.index.count / 3 : g.attributes.position.count / 3;
      }
    });
    const tRound = Math.round(tris);
    this.byLod[effLod] += tRound;
    this.components.push({ name, lod: effLod, meshes, triangles: tRound });
    return { meshes, triangles: tRound };
  }

  summary(sceneTriangles = null, sceneMeshes = null) {
    const trackedTris = this.byLod.near + this.byLod.mid + this.byLod.far;
    const totalTris = sceneTriangles ?? trackedTris;
    const warnings = [];
    if (totalTris > this.maxTriangles) {
      warnings.push(`Scene triangle count ${totalTris} exceeds budget ${this.maxTriangles}`);
    }
    if (sceneMeshes !== null && sceneMeshes > this.maxMeshes) {
      warnings.push(`Scene mesh count ${sceneMeshes} exceeds budget ${this.maxMeshes}`);
    }
    return {
      maxTriangles: this.maxTriangles,
      maxMeshes: this.maxMeshes,
      trackedTrianglesByLod: { ...this.byLod },
      componentCount: this.components.length,
      warnings,
    };
  }
}

/**
 * M11: Paints a per-vertex surface mask (`COLOR_0` RGBA) onto any BufferGeometry.
 * Convention matched identically by Raster PBR and PathTrace:
 * - `R`: convex edge curvature (`0` leaves R/G auto-baked by Rust when both R and G are 0)
 * - `G`: concave cavity / crease dirt mask
 * - `B`: spatial rain exposure mask (`1.0` exposed, `0.0` dry under eaves/canopy)
 * - `A`: overall wear/dirt layer weight (`1.0` full, `0.0` clean)
 *
 * `maskFn(x, y, z, nx, ny, nz)` may return:
 * - a scalar `b` (interpreted as `[0, 0, b, 1]`, keeping automatic geometric curvature/cavity!),
 * - an array `[r, g, b, a]`, or
 * - an object `{ r, g, b, a }` / `{ curvature, cavity, rainExposure, weight }`.
 */
export function paintSurfaceMask(geometry, maskFn) {
  if (!geometry.attributes.normal) {
    geometry.computeVertexNormals();
  }
  const pos = geometry.attributes.position;
  const nrm = geometry.attributes.normal;
  const colors = new Float32Array(pos.count * 4);
  const clamp01 = (v) => Math.max(0, Math.min(1, Number.isFinite(v) ? v : 0));

  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i), z = pos.getZ(i);
    const nx = nrm.getX(i), ny = nrm.getY(i), nz = nrm.getZ(i);
    const res = maskFn(x, y, z, nx, ny, nz);
    let r = 0, g = 0, b = 1, a = 1;
    if (typeof res === "number") {
      b = clamp01(res);
    } else if (Array.isArray(res)) {
      r = clamp01(res[0] ?? 0);
      g = clamp01(res[1] ?? 0);
      b = clamp01(res[2] ?? 1);
      a = clamp01(res[3] ?? 1);
    } else if (res && typeof res === "object") {
      r = clamp01(res.r ?? res.curvature ?? 0);
      g = clamp01(res.g ?? res.cavity ?? 0);
      b = clamp01(res.b ?? res.rainExposure ?? 1);
      a = clamp01(res.a ?? res.weight ?? 1);
    }
    colors[i * 4] = r;
    colors[i * 4 + 1] = g;
    colors[i * 4 + 2] = b;
    colors[i * 4 + 3] = a;
  }
  geometry.setAttribute("color", new THREE.BufferAttribute(colors, 4));
  return geometry;
}

/**
 * M11: Creates a Z-fighting-free Alpha-Cutout Decal patch (`road markings`, `cracks`, `posters`, `oil stains`)
 * that conforms to either a flat wall (`plane: "xy" | "zy"`) or an undulating heightfield (`plane: "xz"` + `surface`).
 * Works identically across both `raster_pbr` and `pathtrace` (zero fake rectangular shadows).
 */
export function createDecalPatch({
  width = 1.0,
  height = 1.0,
  offset = 0.005,
  segsX = 1,
  segsZ = 1,
  surface = null,
  x = 0,
  y = 0,
  z = 0,
  yaw = 0,
  plane = "xz",
  mat = null,
  name = "decal_patch",
} = {}) {
  const sx = Math.max(1, Math.round(segsX));
  const sz = Math.max(1, Math.round(segsZ));
  let geo;
  if (plane === "xz") {
    geo = new THREE.PlaneGeometry(width, height, sx, sz);
    geo.rotateX(-Math.PI * 0.5);
    const pos = geo.attributes.position;
    const cosY = Math.cos(yaw);
    const sinY = Math.sin(yaw);
    for (let i = 0; i < pos.count; i++) {
      const lx = pos.getX(i);
      const lz = pos.getZ(i);
      const wx = x + lx * cosY + lz * sinY;
      const wz = z - lx * sinY + lz * cosY;
      const baseY = surface && typeof surface.heightAt === "function" ? surface.heightAt(wx, wz) : y;
      pos.setXYZ(i, wx, baseY + offset, wz);
    }
    pos.needsUpdate = true;
    geo.computeVertexNormals();
  } else {
    geo = new THREE.PlaneGeometry(width, height, sx, sz);
    if (plane === "zy") {
      geo.rotateY(Math.PI * 0.5);
      geo.translate(x + offset, y, z);
    } else {
      geo.translate(0, 0, offset);
      if (Math.abs(yaw) > 1e-5) geo.rotateY(yaw);
      geo.translate(x, y, z);
    }
    geo.computeVertexNormals();
  }

  if (!mat) return geo;
  const mesh = new THREE.Mesh(geo, mat);
  mesh.name = name;
  mesh.castShadow = false;
  mesh.receiveShadow = true;
  return mesh;
}

export const createDecalMesh = createDecalPatch;
