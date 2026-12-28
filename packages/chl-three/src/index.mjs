// Chloroform Three.js Procedural 3D Scene Authoring SDK (`chl-three`)
// Author ultra-detailed scenes in clean JS/TS using Three.js + three-bvh-csg,
// compile to standard .glb + .manifest.json, and render natively in Chloroform Metal 3 wgpu!

import * as THREE from "three";
import { Evaluator, Brush, SUBTRACTION, ADDITION, INTERSECTION } from "three-bvh-csg";
import { GLTFExporter } from "three/examples/jsm/exporters/GLTFExporter.js";
import { installGltfExporterShims } from "./node_shims.mjs";

export { THREE, Evaluator, Brush, SUBTRACTION, ADDITION, INTERSECTION };

const _csgEvaluator = new Evaluator();
_csgEvaluator.useGroups = false;

/** Deterministic seeded PRNG (Mulberry32) + 2D value/FBM noise */
export function createRng(seed = 20080512) {
  let state = (seed >>> 0) || 1;
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const range = (min, max) => min + (max - min) * next();
  const int = (min, max) => Math.floor(range(min, max + 1));
  const pick = (arr) => arr[Math.floor(next() * arr.length)];
  const hash2 = (x, y) => {
    const h = Math.sin(x * 127.1 + y * 311.7 + (seed % 997) * 13.7) * 43758.5453123;
    return h - Math.floor(h);
  };
  const noise2 = (x, y) => {
    const ix = Math.floor(x), iy = Math.floor(y);
    const fx = x - ix, fy = y - iy;
    const ux = fx * fx * (3 - 2 * fx);
    const uy = fy * fy * (3 - 2 * fy);
    const a = hash2(ix, iy);
    const b = hash2(ix + 1, iy);
    const c = hash2(ix, iy + 1);
    const d = hash2(ix + 1, iy + 1);
    return a + (b - a) * ux + (c - a) * uy + (a - b - c + d) * ux * uy;
  };
  const fbm2 = (x, y, octaves = 4) => {
    let acc = 0, amp = 0.5, freq = 1.0, norm = 0;
    for (let i = 0; i < octaves; i++) {
      acc += noise2(x * freq, y * freq) * amp;
      norm += amp;
      amp *= 0.5;
      freq *= 2.02;
    }
    return acc / Math.max(norm, 1e-5);
  };
  return { next, range, int, pick, noise2, fbm2 };
}

/**
 * Generates clean triplanar box-projected UVs on any BufferGeometry (especially ExtrudeGeometry & CSG output)
 * so stone, brick, wood, and snow textures never stretch or distort.
 */
export function applyBoxUV(geometry, uvPerMeter = 1.0) {
  const g = geometry.index ? geometry.toNonIndexed() : geometry;
  g.computeVertexNormals();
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

/**
 * Creates a Three.js PBR material wired directly to Chloroform's native Rust `wgpu` engine
 * (`userData.chl` hooks into 1024px procedural PBR textures + clearcoat/glass/foliage shaders!).
 */
export function engineMaterial({
  name = "mat",
  procedural = null,
  shadingModel = null,
  color = [1.0, 1.0, 1.0],
  roughness = 0.55,
  metallic = 0.0,
  emissive = null,
  emissiveStrength = 1.0,
  ior = 1.5,
  transmission = 0.0,
  clearcoat = 0.0,
  clearcoatRoughness = 0.08,
  absorptionDistance = 0.25,
  uvScale = 1.0,
  map = null,
  doubleSided = false,
} = {}) {
  const col = new THREE.Color().setRGB(color[0], color[1], color[2], THREE.LinearSRGBColorSpace);
  const emCol = emissive
    ? new THREE.Color().setRGB(emissive[0], emissive[1], emissive[2], THREE.LinearSRGBColorSpace)
    : new THREE.Color(0x000000);

  const isPhys = transmission > 0.01 || clearcoat > 0.01 || Math.abs(ior - 1.5) > 0.01;
  const MatCtor = isPhys ? THREE.MeshPhysicalMaterial : THREE.MeshStandardMaterial;
  const params = {
    name,
    color: col,
    roughness,
    metalness: metallic,
    emissive: emCol,
    emissiveIntensity: emissive ? emissiveStrength : 0.0,
    side: doubleSided ? THREE.DoubleSide : THREE.FrontSide,
  };
  if (map) params.map = map;
  if (isPhys) {
    params.ior = ior;
    params.transmission = transmission;
    params.clearcoat = clearcoat;
    params.clearcoatRoughness = clearcoatRoughness;
  }
  const mat = new MatCtor(params);
  const chl = {};
  if (procedural) chl.procedural = procedural;
  if (shadingModel) chl.shading_model = shadingModel;
  if (uvScale !== 1.0) chl.uv_scale = uvScale;
  if (clearcoat > 0.0) {
    chl.clearcoat = clearcoat;
    chl.clearcoat_roughness = clearcoatRoughness;
  }
  if (transmission > 0.0) {
    chl.transmission = transmission;
    chl.ior = ior;
    chl.absorption_distance = absorptionDistance;
  } else if (Math.abs(ior - 1.5) > 0.01) {
    chl.ior = ior;
  }
  if (emissive && emissiveStrength > 1.0) {
    chl.emissive_strength = emissiveStrength;
  }
  if (procedural) {
    // Pass explicit linear tint so Rust procedural generator keeps exact color modulation
    chl.base_color = [color[0], color[1], color[2]];
  }
  if (Object.keys(chl).length > 0) {
    mat.userData.chl = chl;
  }
  return mat;
}

/**
 * Creates a procedural RGBA THREE.DataTexture exported losslessly into .glb (no browser canvas needed).
 * `pixelFn(x, y, u, v)` returns `[r, g, b, a]` in `0..255`.
 */
export function makeDataTexture(width, height, pixelFn, { srgb = true, repeat = [1, 1] } = {}) {
  const data = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    const v = y / Math.max(height - 1, 1);
    for (let x = 0; x < width; x++) {
      const u = x / Math.max(width - 1, 1);
      const px = pixelFn(x, y, u, v);
      const idx = (y * width + x) * 4;
      data[idx] = Math.max(0, Math.min(255, Math.round(px[0])));
      data[idx + 1] = Math.max(0, Math.min(255, Math.round(px[1])));
      data[idx + 2] = Math.max(0, Math.min(255, Math.round(px[2])));
      data[idx + 3] = px.length > 3 ? Math.max(0, Math.min(255, Math.round(px[3]))) : 255;
    }
  }
  const tex = new THREE.DataTexture(data, width, height, THREE.RGBAFormat);
  tex.colorSpace = srgb ? THREE.SRGBColorSpace : THREE.NoColorSpace;
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(repeat[0], repeat[1]);
  tex.needsUpdate = true;
  return tex;
}

function toBrush(meshOrGeom, matrix) {
  const geom = (meshOrGeom.isMesh ? meshOrGeom.geometry : meshOrGeom).clone();
  // Ensure clean indexed-compatible position/normal/uv attributes for three-bvh-csg
  if (!geom.attributes.normal) geom.computeVertexNormals();
  if (!geom.attributes.uv) {
    const count = geom.attributes.position.count;
    geom.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(count * 2), 2));
  }
  const brush = new Brush(geom);
  if (meshOrGeom.isMesh) {
    meshOrGeom.updateMatrix();
    brush.position.copy(meshOrGeom.position);
    brush.rotation.copy(meshOrGeom.rotation);
    brush.scale.copy(meshOrGeom.scale);
  }
  if (matrix) brush.applyMatrix4(matrix);
  brush.updateMatrixWorld();
  return brush;
}

/** Boolean CSG Subtraction (punch real arched doorways, recessed windows, alcoves into walls) */
export function csgSubtract(baseMesh, cutters, material, { uvPerMeter = 0.5 } = {}) {
  let result = toBrush(baseMesh);
  const list = Array.isArray(cutters) ? cutters : [cutters];
  for (const cutter of list) {
    const cb = toBrush(cutter);
    result = _csgEvaluator.evaluate(result, cb, SUBTRACTION);
  }
  const finalGeom = applyBoxUV(result.geometry, uvPerMeter);
  return new THREE.Mesh(finalGeom, material ?? baseMesh.material);
}

/** Boolean CSG Union */
export function csgUnion(meshes, material, { uvPerMeter = 0.5 } = {}) {
  let result = toBrush(meshes[0]);
  for (let i = 1; i < meshes.length; i++) {
    result = _csgEvaluator.evaluate(result, toBrush(meshes[i]), ADDITION);
  }
  const finalGeom = applyBoxUV(result.geometry, uvPerMeter);
  return new THREE.Mesh(finalGeom, material ?? meshes[0].material);
}

/** Grounds an Object3D so its lowest world-space bounding-box point rests flush at `groundY` */
export function placeOnGround(obj, groundY = 0) {
  obj.updateMatrixWorld(true);
  const box = new THREE.Box3().setFromObject(obj);
  if (Number.isFinite(box.min.y)) {
    const targetY = typeof groundY === "function" ? groundY(obj.position.x, obj.position.z) : groundY;
    obj.position.y += targetY - box.min.y;
    obj.updateMatrixWorld(true);
  }
  return obj;
}

/** Deterministic Poisson-like scattered placement within rectangular bounds */
export function scatterPoisson({
  rng,
  count = 20,
  minDist = 2.0,
  bounds = { minX: -20, maxX: 20, minZ: -20, maxZ: 20 },
  filter = null,
  maxAttempts = 800,
}) {
  const pts = [];
  const minD2 = minDist * minDist;
  for (let attempt = 0; attempt < maxAttempts && pts.length < count; attempt++) {
    const x = rng.range(bounds.minX, bounds.maxX);
    const z = rng.range(bounds.minZ, bounds.maxZ);
    if (filter && !filter(x, z)) continue;
    let ok = true;
    for (const p of pts) {
      const dx = p.x - x, dz = p.z - z;
      if (dx * dx + dz * dz < minD2) {
        ok = false;
        break;
      }
    }
    if (ok) pts.push({ x, z });
  }
  return pts;
}

/** Creates the authoring context passed to `export default function buildScene(ctx)` */
export function createSceneContext({ seed = 20080512 } = {}) {
  const scene = new THREE.Scene();
  const rng = createRng(seed);
  const lights = [];
  const vfx = [];
  const cameras = {};
  const anchors = {};

  return {
    THREE,
    scene,
    rng,
    lights,
    vfx,
    cameras,
    anchors,
    add(obj) {
      scene.add(obj);
      return obj;
    },
    addLight(lightSpec) {
      lights.push(lightSpec);
      return lightSpec;
    },
    addVfx(vfxSpec) {
      vfx.push(vfxSpec);
      return vfxSpec;
    },
    addCamera(name, camSpec) {
      cameras[name] = camSpec;
      return camSpec;
    },
    addAnchor(name, pos) {
      anchors[name] = pos;
      return pos;
    },
    engineMaterial,
    makeDataTexture,
    applyBoxUV,
    csgSubtract,
    csgUnion,
    placeOnGround,
    scatterPoisson: (opts) => scatterPoisson({ rng, ...opts }),
  };
}

/** Exports a Three.js Scene to binary GLB (Uint8Array) + scene statistics */
export async function exportSceneToGlb(scene) {
  installGltfExporterShims();
  scene.updateMatrixWorld(true);

  let triCount = 0;
  let meshCount = 0;
  const matSet = new Set();
  const bounds = new THREE.Box3();
  scene.traverse((obj) => {
    if (obj.isMesh && obj.geometry) {
      meshCount++;
      const g = obj.geometry;
      if (g.index) triCount += g.index.count / 3;
      else if (g.attributes.position) triCount += g.attributes.position.count / 3;
      if (Array.isArray(obj.material)) obj.material.forEach((m) => matSet.add(m));
      else if (obj.material) matSet.add(obj.material);
      bounds.expandByObject(obj);
    }
  });

  const exporter = new GLTFExporter();
  const glbBuffer = await new Promise((resolve, reject) => {
    exporter.parse(
      scene,
      (result) => {
        if (result instanceof ArrayBuffer) {
          resolve(new Uint8Array(result));
        } else {
          reject(new Error("GLTFExporter did not return binary ArrayBuffer"));
        }
      },
      (err) => reject(err),
      { binary: true, maxTextureSize: 1024 }
    );
  });

  return {
    glb: glbBuffer,
    stats: {
      meshes: meshCount,
      triangles: Math.round(triCount),
      materials: matSet.size,
      boundsMin: bounds.isEmpty() ? [0, 0, 0] : [bounds.min.x, bounds.min.y, bounds.min.z],
      boundsMax: bounds.isEmpty() ? [0, 0, 0] : [bounds.max.x, bounds.max.y, bounds.max.z],
    },
  };
}
