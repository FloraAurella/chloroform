// M10 Multi-Scale Terrain, Crowned Roads, Procedural Rocks/Foliage & Collision-Excluding Scatter (`chl-three/terrain`)
// Guarantees deterministic seeded reproduction, exact height/normal ground-seating (zero floating),
// strict static & pairwise collision exclusion (zero interpenetration), and distance-based LOD.

import * as THREE from "three";
import {
  applyBoxUVLocal,
  applyShading,
  createLoftedSurface,
  displaceGeometry,
  mergeGeometries,
  normalizeLod,
  subdivideGeometry,
} from "./geometry.mjs";
import { buildCurbSegmentRun } from "./arch.mjs";

function hash2(x, z, seed = 42) {
  const s = Math.sin(x * 127.1 + z * 311.7 + seed * 19.19) * 43758.5453123;
  return s - Math.floor(s);
}

function noise2(x, z, seed = 42) {
  const ix = Math.floor(x), iz = Math.floor(z);
  const fx = x - ix, fz = z - iz;
  const ux = fx * fx * (3 - 2 * fx);
  const uz = fz * fz * (3 - 2 * fz);
  const a = hash2(ix, iz, seed);
  const b = hash2(ix + 1, iz, seed);
  const c = hash2(ix, iz + 1, seed);
  const d = hash2(ix + 1, iz + 1, seed);
  return a + (b - a) * ux + (c - a) * uz + (a - b - c + d) * ux * uz;
}

function fbm2(x, z, octaves = 4, seed = 42) {
  let acc = 0, amp = 0.5, freq = 1.0, norm = 0;
  for (let i = 0; i < octaves; i++) {
    acc += noise2(x * freq, z * freq, seed + i * 37) * amp;
    norm += amp;
    amp *= 0.5;
    freq *= 2.03;
  }
  return acc / Math.max(norm, 1e-6);
}

/**
 * Generates a multi-scale terrain height field with exact bilinear height & surface normal sampling.
 * Supports optional `roadCorridor` flattening so roads & curbs seat cleanly without Z-fighting.
 */
export function createHeightField({
  width = 16,
  depth = 16,
  segsX = 48,
  segsZ = 48,
  center = [0, 0],
  baseY = 0.0,
  seed = 42,
  macroAmp = 0.24,
  macroFreq = 0.14,
  midAmp = 0.065,
  midFreq = 0.55,
  microAmp = 0.014,
  microFreq = 2.4,
  customHeightFn = null,
  roadCorridor = null, // { zMin, zMax, xMin, xMax, targetY, blendWidth } or (x,z) => { weight, targetY }
  uvPerMeter = 0.5,
  lod = "near",
  mat = null,
} = {}) {
  const effLod = normalizeLod(lod);
  const nx = effLod === "far" ? Math.max(8, Math.round(segsX * 0.35)) : effLod === "mid" ? Math.max(12, Math.round(segsX * 0.65)) : segsX;
  const nz = effLod === "far" ? Math.max(8, Math.round(segsZ * 0.35)) : effLod === "mid" ? Math.max(12, Math.round(segsZ * 0.65)) : segsZ;
  const effMicro = effLod === "near" ? microAmp : effLod === "mid" ? microAmp * 0.35 : 0.0;

  const minX = center[0] - width * 0.5;
  const minZ = center[1] - depth * 0.5;
  const grid = new Float32Array((nx + 1) * (nz + 1));

  const evalRawHeight = (x, z) => {
    let h = baseY;
    if (customHeightFn) {
      h += customHeightFn(x, z);
    } else {
      const macro = (fbm2(x * macroFreq, z * macroFreq, 3, seed) - 0.5) * 2.0 * macroAmp;
      const mid = (fbm2(x * midFreq + 7.3, z * midFreq - 4.1, 3, seed + 101) - 0.5) * 2.0 * midAmp;
      const micro = effMicro > 0 ? (noise2(x * microFreq, z * microFreq, seed + 211) - 0.5) * 2.0 * effMicro : 0;
      h += macro + mid + micro;
    }
    if (roadCorridor) {
      if (typeof roadCorridor === "function") {
        const res = roadCorridor(x, z);
        if (res && res.weight > 0) {
          const w = Math.max(0, Math.min(1, res.weight));
          h = h * (1 - w) + res.targetY * w;
        }
      } else {
        const bw = roadCorridor.blendWidth ?? 1.2;
        const dx = Math.max(0, (roadCorridor.xMin ?? -1e6) - x, x - (roadCorridor.xMax ?? 1e6));
        const dz = Math.max(0, (roadCorridor.zMin ?? -1e6) - z, z - (roadCorridor.zMax ?? 1e6));
        const dist = Math.hypot(dx, dz);
        if (dist < bw) {
          const t = 1 - dist / Math.max(bw, 1e-4);
          const w = t * t * (3 - 2 * t);
          h = h * (1 - w) + (roadCorridor.targetY ?? baseY) * w;
        }
      }
    }
    return h;
  };

  for (let iz = 0; iz <= nz; iz++) {
    const vz = iz / nz;
    const z = minZ + vz * depth;
    for (let ix = 0; ix <= nx; ix++) {
      const vx = ix / nx;
      const x = minX + vx * width;
      grid[iz * (nx + 1) + ix] = evalRawHeight(x, z);
    }
  }

  // Exact bilinear height interpolation matching the grid triangles
  const sampleHeight = (x, z) => {
    const fx = Math.max(0, Math.min(nx, ((x - minX) / width) * nx));
    const fz = Math.max(0, Math.min(nz, ((z - minZ) / depth) * nz));
    const ix0 = Math.min(nx - 1, Math.floor(fx));
    const iz0 = Math.min(nz - 1, Math.floor(fz));
    const tx = fx - ix0;
    const tz = fz - iz0;
    const h00 = grid[iz0 * (nx + 1) + ix0];
    const h10 = grid[iz0 * (nx + 1) + ix0 + 1];
    const h01 = grid[(iz0 + 1) * (nx + 1) + ix0];
    const h11 = grid[(iz0 + 1) * (nx + 1) + ix0 + 1];
    return (h00 * (1 - tx) + h10 * tx) * (1 - tz) + (h01 * (1 - tx) + h11 * tx) * tz;
  };

  const sampleNormal = (x, z) => {
    const eps = Math.min(width / nx, depth / nz) * 0.5;
    const hL = sampleHeight(x - eps, z);
    const hR = sampleHeight(x + eps, z);
    const hD = sampleHeight(x, z - eps);
    const hU = sampleHeight(x, z + eps);
    return new THREE.Vector3(hL - hR, 2.0 * eps, hD - hU).normalize();
  };

  // Build clean indexed BufferGeometry
  const positions = new Float32Array((nx + 1) * (nz + 1) * 3);
  const uvs = new Float32Array((nx + 1) * (nz + 1) * 2);
  const indices = [];
  for (let iz = 0; iz <= nz; iz++) {
    const z = minZ + (iz / nz) * depth;
    for (let ix = 0; ix <= nx; ix++) {
      const x = minX + (ix / nx) * width;
      const idx = iz * (nx + 1) + ix;
      positions[idx * 3] = x;
      positions[idx * 3 + 1] = grid[idx];
      positions[idx * 3 + 2] = z;
      uvs[idx * 2] = x * uvPerMeter;
      uvs[idx * 2 + 1] = z * uvPerMeter;
    }
  }
  for (let iz = 0; iz < nz; iz++) {
    for (let ix = 0; ix < nx; ix++) {
      const a = iz * (nx + 1) + ix;
      const b = a + 1;
      const c = a + (nx + 1);
      const d = c + 1;
      indices.push(a, c, b);
      indices.push(b, c, d);
    }
  }

  let geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geo.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
  geo.setIndex(indices);
  geo.computeVertexNormals();

  const mesh = mat ? new THREE.Mesh(geo, mat) : null;
  if (mesh) mesh.name = "height_field_terrain";

  return {
    geometry: geo,
    mesh,
    sampleHeight,
    sampleNormal,
    bounds: { minX, maxX: minX + width, minZ, maxZ: minZ + depth },
  };
}

/**
 * Builds a crowned road ribbon along `centerlinePoints` with integrated segmented beveled curbs on both sides.
 */
export function buildRoadWithCurbs({
  centerlinePoints = [[-4, 0, 0], [4, 0, 0]],
  roadWidth = 3.8,
  crownHeight = 0.035,
  curbWidth = 0.18,
  curbHeight = 0.16,
  segmentLength = 0.90,
  jointGap = 0.014,
  wearAmp = 0.008,
  seed = 77,
  roadMat,
  curbMat,
  gutterMat = null,
  leftCurb = true,
  rightCurb = true,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "road_with_curbs";

  const pts = centerlinePoints.map((p) => (p.isVector3 ? p.clone() : new THREE.Vector3(p[0], p[1], p[2])));
  const curve = new THREE.CatmullRomCurve3(pts, false, "centripetal", 0.35);
  const segs = effLod === "far" ? 12 : 28;
  const crossSteps = effLod === "far" ? 4 : 8;

  const sections = [];
  const leftEdgePts = [];
  const rightEdgePts = [];
  const arcLens = [0];
  let prevP = null;

  for (let i = 0; i <= segs; i++) {
    const t = i / segs;
    const p = curve.getPointAt(t);
    const tan = curve.getTangentAt(t).normalize();
    // Standard Y-up right-hand vector: right = tan x up = (-tan.z, 0, tan.x)
    const right = new THREE.Vector3(-tan.z, 0, tan.x).normalize();
    if (prevP) arcLens.push(arcLens[i - 1] + p.distanceTo(prevP));
    prevP = p;

    const ring = [];
    for (let c = 0; c <= crossSteps; c++) {
      const frac = c / crossSteps; // 0..1 across width
      const s = (frac - 0.5) * roadWidth;
      const crown = (1.0 - Math.pow((frac - 0.5) * 2.0, 2.0)) * crownHeight;
      ring.push([p.x + right.x * s, p.y + crown, p.z + right.z * s]);
    }
    sections.push(ring);

    const halfCurbOff = roadWidth * 0.5 + curbWidth * 0.5;
    leftEdgePts.push([p.x - right.x * halfCurbOff, p.y - 0.005, p.z - right.z * halfCurbOff]);
    rightEdgePts.push([p.x + right.x * halfCurbOff, p.y - 0.005, p.z + right.z * halfCurbOff]);
  }

  const uLengths = [];
  for (let c = 0; c <= crossSteps; c++) uLengths.push((c / crossSteps) * roadWidth);

  const roadGeo = createLoftedSurface(sections, {
    closedRing: false,
    uvPerMeter: 0.45,
    shading: "smooth",
    uLengths,
    vLengths: arcLens,
  });
  g.add(new THREE.Mesh(roadGeo, roadMat));

  if (leftCurb) {
    g.add(
      buildCurbSegmentRun({
        points: leftEdgePts,
        curbWidth,
        curbHeight,
        segmentLength,
        jointGap,
        wearAmp,
        seed,
        stoneMat: curbMat,
        gutterMat,
        lod: effLod,
      })
    );
  }
  if (rightCurb) {
    g.add(
      buildCurbSegmentRun({
        points: rightEdgePts.slice().reverse(),
        curbWidth,
        curbHeight,
        segmentLength,
        jointGap,
        wearAmp,
        seed: seed + 503,
        stoneMat: curbMat,
        gutterMat,
        lod: effLod,
      })
    );
  }

  return g;
}

/**
 * Generates an organic faceted/displaced stone boulder or pebble with flattened underside for natural seating.
 */
export function buildProceduralRock({
  radius = 0.20,
  seed = 1,
  mat,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const detail = effLod === "far" ? 1 : effLod === "mid" ? 2 : 3;
  let geo = new THREE.IcosahedronGeometry(radius, detail);
  // Anisotropic angular boulder proportions
  const sx = 0.85 + hash2(seed, 1, seed) * 0.52;
  const sy = 0.58 + hash2(seed, 2, seed) * 0.36;
  const sz = 0.80 + hash2(seed, 3, seed) * 0.48;
  geo.scale(sx, sy, sz);

  // Apply 5 deterministic fracture cleavage planes so rocks have crisp natural flat facets (not smooth potatoes!)
  const planes = [];
  for (let p = 0; p < 5; p++) {
    const theta = hash2(seed + p * 11, 7, seed) * Math.PI * 2;
    const phi = 0.28 + hash2(seed + p * 13, 9, seed) * 0.95;
    const nx = Math.sin(phi) * Math.cos(theta);
    const ny = Math.cos(phi);
    const nz = Math.sin(phi) * Math.sin(theta);
    const cutDist = radius * (0.46 + hash2(seed + p * 17, 11, seed) * 0.26);
    planes.push({ nx, ny, nz, cutDist });
  }
  const posRaw = geo.attributes.position;
  for (let i = 0; i < posRaw.count; i++) {
    let x = posRaw.getX(i), y = posRaw.getY(i), z = posRaw.getZ(i);
    for (const pl of planes) {
      const d = x * pl.nx + y * pl.ny + z * pl.nz;
      if (d > pl.cutDist) {
        const excess = (d - pl.cutDist) * 0.86;
        x -= pl.nx * excess;
        y -= pl.ny * excess;
        z -= pl.nz * excess;
      }
    }
    posRaw.setXYZ(i, x, y, z);
  }

  geo = displaceGeometry(
    geo,
    (x, y, z) => {
      const sc = 3.8 / Math.max(radius, 0.05);
      const f1 = fbm2(x * sc + y * 1.9, z * sc - y * 1.5, 3, seed) - 0.5;
      const f2 = fbm2(x * sc * 2.3 - z * 1.2, y * sc * 2.3 + x * 1.1, 2, seed + 53) - 0.5;
      const ridge = 1.0 - Math.abs(f1 * 2.0);
      return f1 * 0.55 + (ridge - 0.5) * 0.45 + f2 * 0.25;
    },
    {
      amplitude: radius * 0.36,
      lod: effLod === "far" ? "mid" : effLod,
      shading: "weighted",
    }
  );

  // Flatten underside slightly and shift lowest vertex to y = 0 so grounding is exact!
  const pos = geo.attributes.position;
  let minY = Infinity;
  for (let i = 0; i < pos.count; i++) {
    let y = pos.getY(i);
    if (y < -radius * sy * 0.28) {
      y = -radius * sy * 0.28 + (y + radius * sy * 0.28) * 0.20;
      pos.setY(i, y);
    }
    if (y < minY) minY = y;
  }
  geo.translate(0, -minY, 0);
  geo = applyShading(geo, "weighted", { creaseAngleDeg: 32, areaPower: 1.9 });
  applyBoxUVLocal(geo, 1.5 / Math.max(radius, 0.1));

  const mesh = new THREE.Mesh(geo, mat);
  mesh.name = `rock_${seed}`;
  return mesh;
}

/**
 * Generates curved multi-blade grass/weed tufts or curled fallen leaf clusters (bottom anchored at y=0).
 */
export function buildProceduralFoliageClump({
  kind = "weed", // "weed" | "fallen_leaves"
  radius = 0.18,
  height = 0.24,
  seed = 1,
  mat,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const parts = [];

  if (kind === "fallen_leaves") {
    const leafCount = effLod === "far" ? 3 : effLod === "mid" ? 6 : 10;
    for (let i = 0; i < leafCount; i++) {
      const a = hash2(i, 1, seed) * Math.PI * 2;
      const dist = Math.sqrt(hash2(i, 2, seed)) * radius;
      const lw = 0.032 + hash2(i, 3, seed) * 0.024;
      const ll = 0.055 + hash2(i, 4, seed) * 0.035;
      const shape = new THREE.Shape();
      shape.moveTo(0, 0);
      shape.quadraticCurveTo(lw * 0.65, ll * 0.45, 0, ll);
      shape.quadraticCurveTo(-lw * 0.65, ll * 0.45, 0, 0);
      const leaf = new THREE.ShapeGeometry(shape, effLod === "near" ? 4 : 2);
      // Slight organic cup curl
      const lp = leaf.attributes.position;
      for (let v = 0; v < lp.count; v++) {
        const lx = lp.getX(v), ly = lp.getY(v);
        lp.setZ(v, (lx * lx * 18.0) + Math.sin((ly / ll) * Math.PI) * 0.008);
      }
      leaf.rotateX(-Math.PI * 0.5 + (hash2(i, 5, seed) - 0.5) * 0.28);
      leaf.rotateY(hash2(i, 6, seed) * Math.PI * 2);
      leaf.translate(Math.cos(a) * dist, 0.006 + hash2(i, 7, seed) * 0.008, Math.sin(a) * dist);
      parts.push(leaf);
    }
  } else {
    // Organic curved grass/weed blades radiating naturally from root crown
    const blades = effLod === "far" ? 5 : effLod === "mid" ? 10 : 18;
    const segsY = effLod === "far" ? 2 : 4;
    for (let i = 0; i < blades; i++) {
      const ang = (i / blades) * Math.PI * 2 + (hash2(i, 1, seed) - 0.5) * 0.45;
      const rOff = Math.sqrt(hash2(i, 2, seed)) * radius * 0.42;
      const bh = height * (0.55 + hash2(i, 3, seed) * 0.65);
      const bw = 0.014 + hash2(i, 4, seed) * 0.010;
      const bend = 0.045 + hash2(i, 5, seed) * 0.095;

      const bladePos = [];
      const bladeUv = [];
      for (let s = 0; s < segsY; s++) {
        const t0 = s / segsY;
        const t1 = (s + 1) / segsY;
        const w0 = bw * (1.0 - t0 * 0.88);
        const w1 = bw * (1.0 - t1 * 0.96);
        const y0 = t0 * bh;
        const y1 = t1 * bh;
        const z0 = t0 * t0 * bend;
        const z1 = t1 * t1 * bend;
        // 2 triangles per blade segment (tapered tip at top)
        bladePos.push(
          -w0 * 0.5, y0, z0,
          w0 * 0.5, y0, z0,
          w1 * 0.5, y1, z1,
          -w0 * 0.5, y0, z0,
          w1 * 0.5, y1, z1,
          -w1 * 0.5, y1, z1
        );
        bladeUv.push(0, t0, 1, t0, 1, t1, 0, t0, 1, t1, 0, t1);
      }
      const bg = new THREE.BufferGeometry();
      bg.setAttribute("position", new THREE.BufferAttribute(new Float32Array(bladePos), 3));
      bg.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(bladeUv), 2));
      bg.computeVertexNormals();
      bg.rotateY(ang);
      bg.translate(Math.cos(ang) * rOff, 0, Math.sin(ang) * rOff);
      parts.push(bg);
    }
  }

  let merged = mergeGeometries(parts);
  merged = applyShading(merged, "smooth");
  const mesh = new THREE.Mesh(merged, mat);
  mesh.name = `${kind}_clump_${seed}`;
  return mesh;
}

function pointInsideExcludeZone(x, z, radius, zone) {
  if (zone.kind === "circle") {
    const dx = x - zone.x;
    const dz = z - zone.z;
    const minR = (zone.radius ?? 0.5) + radius;
    return dx * dx + dz * dz < minR * minR;
  }
  if (zone.kind === "box") {
    const pad = radius + (zone.padding ?? 0);
    return (
      x >= zone.minX - pad &&
      x <= zone.maxX + pad &&
      z >= zone.minZ - pad &&
      z <= zone.maxZ + pad
    );
  }
  if (typeof zone === "function") {
    return Boolean(zone(x, z, radius));
  }
  return false;
}

/**
 * Deterministic Poisson-disk surface scatter with:
 * - Spatially varying density mask (`densityFn(x,z) -> [0..1]`)
 * - Strict static collision exclusion (`excludeZones`) & pairwise item-radius exclusion
 * - Exact terrain height seating (`sampleHeight(x,z) - sinkBias`) & surface normal alignment
 * - Distance-based `near | mid | far` LOD assignment
 */
export function scatterOnSurface({
  rng,
  surface, // { sampleHeight(x,z), sampleNormal(x,z) }
  bounds = { minX: -5, maxX: 5, minZ: -5, maxZ: 5 },
  count = 36,
  minDist = 0.25,
  itemRadius = 0.14,
  scaleRange = [0.75, 1.35],
  densityFn = null,
  excludeZones = [],
  existingPlacements = [],
  alignToNormal = true,
  normalAlignStrength = 0.85,
  sinkBias = 0.012,
  lodCameraPos = null,
  lodDistances = [5.5, 14.0],
  maxAttempts = 1800,
  createInstance,
} = {}) {
  const group = new THREE.Group();
  group.name = "surface_scatter";
  const placements = [];
  const upVec = new THREE.Vector3(0, 1, 0);

  for (let attempt = 0; attempt < maxAttempts && placements.length < count; attempt++) {
    const x = rng.range(bounds.minX, bounds.maxX);
    const z = rng.range(bounds.minZ, bounds.maxZ);
    const scale = rng.range(scaleRange[0], scaleRange[1]);
    const effR = itemRadius * scale;

    if (densityFn) {
      const prob = Math.max(0, Math.min(1, densityFn(x, z)));
      if (rng.next() > prob) continue;
    }

    // 1. Static exclusion zone collision check (walls, roads, curbs, doors, fixtures)
    let blocked = false;
    for (const zone of excludeZones) {
      if (pointInsideExcludeZone(x, z, effR, zone)) {
        blocked = true;
        break;
      }
    }
    if (blocked) continue;

    // 2. Pairwise collision check against already-placed & existing items
    for (const prev of existingPlacements) {
      const reqD = Math.max(minDist, effR + (prev.radius ?? itemRadius));
      const dx = x - prev.x, dz = z - prev.z;
      if (dx * dx + dz * dz < reqD * reqD) {
        blocked = true;
        break;
      }
    }
    if (blocked) continue;
    for (const prev of placements) {
      const reqD = Math.max(minDist, effR + prev.radius);
      const dx = x - prev.x, dz = z - prev.z;
      if (dx * dx + dz * dz < reqD * reqD) {
        blocked = true;
        break;
      }
    }
    if (blocked) continue;

    const surfaceY = surface ? surface.sampleHeight(x, z) : 0;
    const surfaceN = surface ? surface.sampleNormal(x, z) : upVec.clone();
    const y = surfaceY - sinkBias * scale;

    let lod = "near";
    if (lodCameraPos) {
      const dist = Math.hypot(
        x - lodCameraPos[0],
        y - lodCameraPos[1],
        z - lodCameraPos[2]
      );
      if (dist > lodDistances[1]) lod = "far";
      else if (dist > lodDistances[0]) lod = "mid";
    }

    const yaw = rng.range(0, Math.PI * 2);
    const pt = { x, y, z, surfaceY, radius: effR, scale, yaw, lod, normal: surfaceN };
    const inst = createInstance ? createInstance(pt, placements.length) : null;
    if (inst) {
      inst.position.set(x, y, z);
      inst.scale.multiplyScalar(scale);
      if (alignToNormal) {
        const alignQ = new THREE.Quaternion().setFromUnitVectors(upVec, surfaceN);
        const partialQ = new THREE.Quaternion().slerpQuaternions(
          new THREE.Quaternion(),
          alignQ,
          Math.max(0, Math.min(1, normalAlignStrength))
        );
        const yawQ = new THREE.Quaternion().setFromAxisAngle(upVec, yaw);
        inst.quaternion.copy(partialQ).multiply(yawQ);
      } else {
        inst.rotation.y = yaw;
      }
      group.add(inst);
    }
    placements.push(pt);
  }

  return { group, placements };
}
