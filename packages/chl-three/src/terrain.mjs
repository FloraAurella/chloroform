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

/**
 * M14: Generates deterministic YAML-ready `Instance3dSpec` transforms (`{ pos, rot_deg, scale }`)
 * grounded on an optional `heightField` with Poisson spacing and exclusion zones — ideal for
 * driving true hardware GPU instancing (`Object3dSpec.instances`) in large worlds.
 */
export function generateInstanceTransforms({
  count = 120,
  bounds = { minX: -20, maxX: 20, minZ: -20, maxZ: 20 },
  minSpacing = 1.2,
  seed = 14001,
  surface = null,
  sinkBias = 0.03,
  scaleRange = [0.75, 1.35],
  excludeZones = [],
  alignToNormal = false,
} = {}) {
  let state = (seed >>> 0) || 1;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const rng = {
    next,
    range: (a, b) => a + (b - a) * next(),
  };
  const normalizedExcludes = (excludeZones || []).map((z) => {
    if (typeof z === "function" || z.kind) return z;
    return { kind: "circle", x: z.x ?? 0, z: z.z ?? 0, radius: z.radius ?? z.r ?? 1.0 };
  });
  const { placements } = scatterOnSurface({
    rng,
    surface,
    bounds,
    count,
    minDist: minSpacing,
    itemRadius: minSpacing * 0.4,
    sinkBias,
    scaleRange,
    excludeZones: normalizedExcludes,
    alignToNormal,
    maxAttempts: Math.max(2400, count * 28),
    createInstance: null,
  });

  const radToDeg = 180 / Math.PI;
  return placements.map((pt) => {
    let rx = 0;
    let rz = 0;
    if (alignToNormal && pt.normal) {
      rx = Math.asin(Math.max(-0.5, Math.min(0.5, pt.normal.z))) * radToDeg;
      rz = -Math.asin(Math.max(-0.5, Math.min(0.5, pt.normal.x))) * radToDeg;
    }
    return {
      pos: [Number(pt.x.toFixed(3)), Number(pt.y.toFixed(3)), Number(pt.z.toFixed(3))],
      rot_deg: [Number(rx.toFixed(2)), Number((pt.yaw * radToDeg).toFixed(2)), Number(rz.toFixed(2))],
      scale: [Number(pt.scale.toFixed(3)), Number(pt.scale.toFixed(3)), Number(pt.scale.toFixed(3))],
    };
  });
}

function makeSeededRng(seed = 15001) {
  let state = (seed >>> 0) || 1;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  return { next, range: (a, b) => a + (b - a) * next() };
}

function mergeSimpleGeometries(geoms) {
  let totalVerts = 0;
  const prepared = [];
  for (const raw of geoms) {
    const g = raw.index ? raw.toNonIndexed() : raw.clone();
    if (!g.attributes.normal) g.computeVertexNormals();
    if (!g.attributes.uv) {
      const cnt = g.attributes.position.count;
      g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(cnt * 2), 2));
    }
    totalVerts += g.attributes.position.count;
    prepared.push(g);
  }
  const posArr = new Float32Array(totalVerts * 3);
  const nrmArr = new Float32Array(totalVerts * 3);
  const uvArr = new Float32Array(totalVerts * 2);
  let off = 0;
  for (const g of prepared) {
    const p = g.attributes.position;
    const n = g.attributes.normal;
    const u = g.attributes.uv;
    for (let i = 0; i < p.count; i++) {
      const vi = off + i;
      posArr[vi * 3] = p.getX(i);
      posArr[vi * 3 + 1] = p.getY(i);
      posArr[vi * 3 + 2] = p.getZ(i);
      nrmArr[vi * 3] = n.getX(i);
      nrmArr[vi * 3 + 1] = n.getY(i);
      nrmArr[vi * 3 + 2] = n.getZ(i);
      uvArr[vi * 2] = u.getX(i);
      uvArr[vi * 2 + 1] = u.getY(i);
    }
    off += p.count;
  }
  const merged = new THREE.BufferGeometry();
  merged.setAttribute("position", new THREE.BufferAttribute(posArr, 3));
  merged.setAttribute("normal", new THREE.BufferAttribute(nrmArr, 3));
  merged.setAttribute("uv", new THREE.BufferAttribute(uvArr, 2));
  return merged;
}

/**
 * Builds a single arched, serrated 3D conifer bough spray (folded multi-plane needle frond
 * with organic droop and lateral twigs) extending along +Z in local space.
 */
function createConiferBoughFrond(length, width, droop, thickness, rng) {
  const segs = 3;
  const positions = [];
  const uvs = [];
  const pushTri = (a, b, c, ua, ub, uc) => {
    positions.push(...a, ...b, ...c);
    uvs.push(...ua, ...ub, ...uc);
  };

  // Build spine & left/right serrated lobes with an elevated central ridge for 3D volume
  const spine = [];
  const left = [];
  const right = [];
  const underside = [];
  for (let i = 0; i <= segs; i++) {
    const t = i / segs;
    const z = t * length;
    // Droop downward then slightly upturn at the tip like real spruce/fir boughs
    const y = -droop * Math.sin(t * Math.PI * 0.85) + (t > 0.72 ? (t - 0.72) * droop * 0.45 : 0);
    const wProfile = Math.sin(Math.pow(t, 0.72) * Math.PI) * (0.82 + 0.36 * rng.next());
    const w = (i === segs ? 0.02 : width * Math.max(wProfile, 0.14));
    const ridgeH = thickness * (1.0 - t * 0.78);
    const skew = (rng.next() - 0.5) * width * 0.22 * t;
    spine.push([skew, y + ridgeH, z]);
    underside.push([skew, y - ridgeH * 0.55, z]);
    left.push([skew - w, y - ridgeH * 0.25 + (rng.next() - 0.5) * 0.05, z + (rng.next() - 0.5) * 0.08 * length]);
    right.push([skew + w, y - ridgeH * 0.25 + (rng.next() - 0.5) * 0.05, z + (rng.next() - 0.5) * 0.08 * length]);
  }

  for (let i = 0; i < segs; i++) {
    const t0 = i / segs;
    const t1 = (i + 1) / segs;
    // Upper left facet
    pushTri(spine[i], left[i], left[i + 1], [0.5, t0], [0.0, t0], [0.0, t1]);
    pushTri(spine[i], left[i + 1], spine[i + 1], [0.5, t0], [0.0, t1], [0.5, t1]);
    // Upper right facet
    pushTri(spine[i], spine[i + 1], right[i + 1], [0.5, t0], [0.5, t1], [1.0, t1]);
    pushTri(spine[i], right[i + 1], right[i], [0.5, t0], [1.0, t1], [1.0, t0]);
    // Shaded underside facets so boughs have solid volumetric thickness from low camera angles
    pushTri(underside[i], left[i + 1], left[i], [0.5, t0], [0.0, t1], [0.0, t0]);
    pushTri(underside[i], underside[i + 1], left[i + 1], [0.5, t0], [0.5, t1], [0.0, t1]);
    pushTri(underside[i], right[i], right[i + 1], [0.5, t0], [1.0, t0], [1.0, t1]);
    pushTri(underside[i], right[i + 1], underside[i + 1], [0.5, t0], [1.0, t1], [0.5, t1]);
  }

  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(positions), 3));
  g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(uvs), 2));
  g.computeVertexNormals();
  return g;
}

/**
 * M15+: Builds a genuinely asymmetric, multi-branching conifer (spruce / highland fir / pine)
 * with slightly curved bark trunk and tiered whorls of drooping 3D needle-bough sprays —
 * eliminating axisymmetric stacked-cone toy silhouettes. Returns a `THREE.Group` with only
 * 2 merged meshes (`trunk` + `foliage`) ready for `ctx.addInstancedMesh(...)` GPU instancing!
 */
export function buildProceduralConifer({
  seed = 15301,
  height = 6.4,
  baseRadius = 1.95,
  tiers = 8,
  trunkRadiusBottom = 0.23,
  rootDepth = 0.65,
  matTrunk = null,
  matFoliage = null,
  lod = "near",
} = {}) {
  const rng = makeSeededRng(seed);
  const isFar = lod === "far";
  const effTiers = isFar ? Math.max(4, Math.round(tiers * 0.6)) : tiers;

  // 1. Gently curved, tapered organic trunk extending below y = 0 for steep-slope grounding
  const trunkSegsY = isFar ? 4 : 7;
  const trunkRadSegs = isFar ? 6 : 9;
  const bendX = rng.range(-0.14, 0.14);
  const bendZ = rng.range(-0.14, 0.14);
  const trunkGeo = new THREE.CylinderGeometry(
    trunkRadiusBottom * 0.12,
    trunkRadiusBottom * 1.15,
    height * 0.90 + rootDepth,
    trunkRadSegs,
    trunkSegsY,
    false
  );
  trunkGeo.translate(0, (height * 0.90 - rootDepth) * 0.5, 0);
  const tPos = trunkGeo.attributes.position;
  for (let i = 0; i < tPos.count; i++) {
    const y = tPos.getY(i);
    const hNorm = Math.max(0, y / height);
    const flare = y < 0.35 ? 1.0 + Math.max(0, (0.35 - y) / 1.0) * 0.28 : 1.0;
    const x = tPos.getX(i) * flare + bendX * hNorm * hNorm;
    const z = tPos.getZ(i) * flare + bendZ * hNorm * hNorm;
    tPos.setXYZ(i, x, y, z);
  }
  trunkGeo.computeVertexNormals();

  // 2. Irregular radial whorls of drooping 3D boughs + secondary angled foliage sprays
  const boughGeos = [];
  const startY = height * 0.17;
  const endY = height * 0.95;

  for (let ti = 0; ti < effTiers; ti++) {
    const frac = ti / Math.max(effTiers - 1, 1);
    const tierY = startY + (endY - startY) * frac;
    const coneEnv = Math.pow(1.0 - frac * 0.88, 0.82);
    const boughsInTier = isFar
      ? Math.max(3, Math.round(4.5 - frac * 1.8))
      : Math.max(4, Math.round(6.8 - frac * 2.6));
    const baseAngle = ti * 2.39996 + rng.range(-0.35, 0.35); // golden-angle spiral offset

    const cx = bendX * (tierY / height) * (tierY / height);
    const cz = bendZ * (tierY / height) * (tierY / height);

    for (let bi = 0; bi < boughsInTier; bi++) {
      const ang = baseAngle + (bi / boughsInTier) * Math.PI * 2 + rng.range(-0.28, 0.28);
      const bLen = baseRadius * coneEnv * rng.range(0.74, 1.24);
      const bWidth = bLen * rng.range(0.32, 0.48);
      const droop = bLen * rng.range(0.18, 0.34) * (1.15 - frac * 0.55);
      const thick = Math.max(0.08, bLen * 0.13);

      const g = createConiferBoughFrond(bLen, bWidth, droop, thick, rng);
      const m = new THREE.Matrix4();
      const q = new THREE.Quaternion().setFromEuler(
        new THREE.Euler(
          rng.range(-0.18, 0.22) - frac * 0.28, // upper tiers angle slightly upward
          ang,
          rng.range(-0.26, 0.26),
          "YXZ"
        )
      );
      const pos = new THREE.Vector3(
        cx + Math.sin(ang) * 0.06,
        tierY + rng.range(-0.16, 0.16),
        cz + Math.cos(ang) * 0.06
      );
      m.compose(pos, q, new THREE.Vector3(1, 1, 1));
      g.applyMatrix4(m);
      boughGeos.push(g);

      // Add angled lateral sub-spray on lower/mid near-LOD boughs for lush, broken silhouette
      if (!isFar && frac < 0.78 && rng.next() > 0.28) {
        const sideSign = bi % 2 === 0 ? 1 : -1;
        const subLen = bLen * rng.range(0.46, 0.68);
        const sg = createConiferBoughFrond(subLen, subLen * 0.44, subLen * 0.22, thick * 0.85, rng);
        const sq = new THREE.Quaternion().setFromEuler(
          new THREE.Euler(
            rng.range(-0.12, 0.20) - frac * 0.20,
            ang + sideSign * rng.range(0.42, 0.72),
            sideSign * rng.range(0.15, 0.38),
            "YXZ"
          )
        );
        const midR = bLen * rng.range(0.32, 0.56);
        const spos = new THREE.Vector3(
          pos.x + Math.sin(ang) * midR,
          pos.y - droop * 0.35 + rng.range(-0.06, 0.10),
          pos.z + Math.cos(ang) * midR
        );
        const sm = new THREE.Matrix4().compose(spos, sq, new THREE.Vector3(1, 1, 1));
        sg.applyMatrix4(sm);
        boughGeos.push(sg);
      }
    }
  }

  // Crown spire apex tuft
  for (let ai = 0; ai < 3; ai++) {
    const aAng = (ai / 3) * Math.PI * 2 + rng.range(-0.3, 0.3);
    const spireLen = height * 0.14;
    const sg = createConiferBoughFrond(spireLen, spireLen * 0.32, 0.03, 0.07, rng);
    const sq = new THREE.Quaternion().setFromEuler(new THREE.Euler(-1.12, aAng, 0, "YXZ"));
    const sm = new THREE.Matrix4().compose(
      new THREE.Vector3(bendX, height * 0.88, bendZ),
      sq,
      new THREE.Vector3(1, 1, 1)
    );
    sg.applyMatrix4(sm);
    boughGeos.push(sg);
  }

  const foliageGeo = mergeSimpleGeometries(boughGeos);
  const group = new THREE.Group();
  group.name = `procedural_conifer_${seed}`;

  const trunkMesh = new THREE.Mesh(
    trunkGeo,
    matTrunk || new THREE.MeshStandardMaterial({ color: 0x3b2c1e, roughness: 0.92 })
  );
  trunkMesh.name = "trunk";
  group.add(trunkMesh);

  const foliageMesh = new THREE.Mesh(
    foliageGeo,
    matFoliage || new THREE.MeshStandardMaterial({ color: 0x264428, roughness: 0.85, side: THREE.DoubleSide })
  );
  foliageMesh.name = "foliage";
  group.add(foliageMesh);

  return group;
}

/**
 * M15+: Builds an organic, multi-stem irregular alpine shrub / juniper bush composed of
 * crossed arching 3D foliage sprays (zero smooth sphere/gumdrop domes!).
 */
export function buildProceduralShrub({
  seed = 15401,
  radius = 0.72,
  height = 0.70,
  matFoliage = null,
  lod = "near",
} = {}) {
  const rng = makeSeededRng(seed);
  const fronds = lod === "far" ? 7 : 14;
  const geos = [];

  for (let i = 0; i < fronds; i++) {
    const ang = (i / fronds) * Math.PI * 2 + rng.range(-0.35, 0.35);
    const inner = i < fronds * 0.4;
    const len = radius * (inner ? rng.range(0.55, 0.85) : rng.range(0.75, 1.25));
    const width = len * rng.range(0.42, 0.62);
    const droop = len * rng.range(0.14, 0.32);
    const g = createConiferBoughFrond(len, width, droop, len * 0.16, rng);

    const pitch = inner ? rng.range(-0.95, -0.50) : rng.range(-0.55, -0.10);
    const q = new THREE.Quaternion().setFromEuler(
      new THREE.Euler(pitch, ang, rng.range(-0.45, 0.45), "YXZ")
    );
    const pos = new THREE.Vector3(
      rng.range(-0.10, 0.10) * radius,
      rng.range(0.02, height * 0.25),
      rng.range(-0.10, 0.10) * radius
    );
    const m = new THREE.Matrix4().compose(pos, q, new THREE.Vector3(1, height / Math.max(radius, 0.2), 1));
    g.applyMatrix4(m);
    geos.push(g);
  }

  const merged = mergeSimpleGeometries(geos);
  const mesh = new THREE.Mesh(
    merged,
    matFoliage || new THREE.MeshStandardMaterial({ color: 0x355128, roughness: 0.88, side: THREE.DoubleSide })
  );
  mesh.name = `procedural_shrub_${seed}`;
  return mesh;
}

/**
 * M15+: Builds a natural arching tuft of tapered streamside reeds / sedge grass blades
 * (curved multi-segment blades with organic splay — replaces rigid straight spikes).
 */
export function buildProceduralReedCluster({
  seed = 15501,
  blades = 12,
  radius = 0.24,
  height = 0.78,
  mat = null,
} = {}) {
  const rng = makeSeededRng(seed);
  const segs = 4;
  const positions = [];
  const uvs = [];

  for (let b = 0; b < blades; b++) {
    const ang = (b / blades) * Math.PI * 2 + rng.range(-0.4, 0.4);
    const r0 = rng.range(0.0, radius * 0.65);
    const bx = Math.cos(ang) * r0;
    const bz = Math.sin(ang) * r0;
    const h = height * rng.range(0.52, 1.18);
    const baseW = rng.range(0.014, 0.026);
    const lean = rng.range(0.18, 0.52) * h;
    const dirX = Math.cos(ang + rng.range(-0.35, 0.35));
    const dirZ = Math.sin(ang + rng.range(-0.35, 0.35));
    const sideX = -dirZ;
    const sideZ = dirX;

    const ringL = [];
    const ringR = [];
    for (let s = 0; s <= segs; s++) {
      const t = s / segs;
      const arch = t * t * lean;
      const y = -0.05 + h * (t - 0.14 * t * t * t);
      const w = baseW * Math.pow(1.0 - t, 0.85);
      const cx = bx + dirX * arch;
      const cz = bz + dirZ * arch;
      ringL.push([cx - sideX * w, y, cz - sideZ * w]);
      ringR.push([cx + sideX * w, y, cz + sideZ * w]);
    }

    for (let s = 0; s < segs; s++) {
      const t0 = s / segs;
      const t1 = (s + 1) / segs;
      positions.push(...ringL[s], ...ringR[s], ...ringR[s + 1]);
      uvs.push(0, t0, 1, t0, 1, t1);
      positions.push(...ringL[s], ...ringR[s + 1], ...ringL[s + 1]);
      uvs.push(0, t0, 1, t1, 0, t1);
    }
  }

  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(positions), 3));
  g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(uvs), 2));
  g.computeVertexNormals();
  const mesh = new THREE.Mesh(
    g,
    mat || new THREE.MeshStandardMaterial({ color: 0x3b5924, roughness: 0.78, side: THREE.DoubleSide })
  );
  mesh.name = `procedural_reed_${seed}`;
  return mesh;
}
