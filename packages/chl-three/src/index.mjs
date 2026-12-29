// Chloroform Three.js Procedural 3D Scene Authoring SDK (`chl-three`)
// Author ultra-detailed scenes in clean JS/TS using Three.js + three-bvh-csg,
// compile to standard .glb + .manifest.json, and render natively in Chloroform Metal 3 wgpu!

import fs from "node:fs";
import path from "node:path";
import * as THREE from "three";
import { Evaluator, Brush, SUBTRACTION, ADDITION, INTERSECTION } from "three-bvh-csg";
import { GLTFExporter } from "three/examples/jsm/exporters/GLTFExporter.js";
import { installGltfExporterShims } from "./node_shims.mjs";
import {
  discoverCatalogPath,
  loadAssetCatalog,
  probeImageHeader,
  sha256File,
} from "./catalog.mjs";
import * as geo from "./geometry.mjs";
import * as arch from "./arch.mjs";
import * as terrain from "./terrain.mjs";

export {
  THREE,
  Evaluator,
  Brush,
  SUBTRACTION,
  ADDITION,
  INTERSECTION,
  discoverCatalogPath,
  loadAssetCatalog,
  geo,
  arch,
  terrain,
};
export * from "./geometry.mjs";
export * from "./arch.mjs";
export * from "./terrain.mjs";

export const TEXTURE_QUALITY_LIMITS = {
  preview: 1024,
  standard: 2048,
  cinema: 4096,
  reference: 4096,
  hero: 4096,
};

export function resolveMaxTextureSize({ textureQuality = "standard", maxTextureSize = null } = {}) {
  if (typeof maxTextureSize === "number" && Number.isFinite(maxTextureSize) && maxTextureSize >= 64) {
    return Math.round(maxTextureSize);
  }
  const key = String(textureQuality || "standard").toLowerCase();
  return TEXTURE_QUALITY_LIMITS[key] ?? 2048;
}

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

function normalizeSurfaceLayers(layers) {
  if (!layers || typeof layers !== "object") return null;
  const mapKey = {
    macroScale: "macro_scale",
    macroAlbedoVar: "macro_albedo_var",
    macroRoughnessVar: "macro_roughness_var",
    microScale: "micro_scale",
    microNormalStrength: "micro_normal_strength",
    microRoughnessVar: "micro_roughness_var",
    microFadeDistance: "micro_fade_distance",
    wearStrength: "wear_strength",
    wearEdgeBias: "wear_edge_bias",
    wearColor: "wear_color",
    wearRoughness: "wear_roughness",
    wearMetallic: "wear_metallic",
    dirtStrength: "dirt_strength",
    dirtColor: "dirt_color",
    dirtRoughness: "dirt_roughness",
    dustUpStrength: "dust_up_strength",
    wallFootHeight: "wall_foot_height",
    wallFootStrength: "wall_foot_strength",
    cavityDirtStrength: "cavity_dirt_strength",
    wetness: "wetness",
    rainExposure: "rain_exposure",
    puddleStrength: "puddle_strength",
    puddleLevel: "puddle_level",
    porosity: "porosity",
  };
  const out = {};
  for (const [k, v] of Object.entries(layers)) {
    if (v === undefined || v === null) continue;
    const snake = mapKey[k] || k;
    out[snake] = v;
  }
  return Object.keys(out).length > 0 ? out : null;
}

/**
 * M12: Converts a blackbody color temperature in Kelvin [1500..20000] to normalized linear sRGB
 * (6500K D65 ≈ [1, 1, 1], matching `vstruc-render3d::lighting::kelvin_to_linear_rgb`).
 */
export function kelvinToRgb(kelvin) {
  const rawSrgb = (k) => {
    const t = Math.max(1500, Math.min(20000, k)) / 100;
    const r = t <= 66 ? 1.0 : Math.max(0, Math.min(1, (329.69873 * Math.pow(t - 60, -0.13320476)) / 255));
    const g =
      t <= 66
        ? Math.max(0, Math.min(1, (99.4708 * Math.log(t) - 161.11957) / 255))
        : Math.max(0, Math.min(1, (288.12216 * Math.pow(t - 60, -0.07551485)) / 255));
    const b =
      t >= 66
        ? 1.0
        : t <= 19
          ? 0.0
          : Math.max(0, Math.min(1, (138.51773 * Math.log(t - 10) - 305.0448) / 255));
    return [r, g, b];
  };
  const toLin = (c) => (c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
  const s = rawSrgb(kelvin);
  const d = rawSrgb(6500);
  const lin = [
    toLin(s[0]) / Math.max(toLin(d[0]), 1e-4),
    toLin(s[1]) / Math.max(toLin(d[1]), 1e-4),
    toLin(s[2]) / Math.max(toLin(d[2]), 1e-4),
  ];
  const lum = Math.max(0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2], 1e-4);
  return [lin[0] / lum, lin[1] / lum, lin[2] / lum];
}

/**
 * M12: Normalizes a declarative physical light specification (camelCase or snake_case)
 * into a Rust `Light3dSpec`-compatible object supporting `lumens`, `candela`, `lux`, `nits`,
 * `temperature_k`, `radius`, `angular_diameter_deg`, `ies_profile`, `cast_shadow`, and `shadow_priority`.
 */
export function physicalLight(spec = {}) {
  const keyMap = {
    temperatureK: "temperature_k",
    castShadow: "cast_shadow",
    iesProfile: "ies_profile",
    angularDiameterDeg: "angular_diameter_deg",
    shadowPriority: "shadow_priority",
    innerConeDeg: "inner_cone_deg",
    outerConeDeg: "outer_cone_deg",
    colorEnd: "color_end",
  };
  const out = {};
  for (const [k, v] of Object.entries(spec)) {
    if (v === undefined || v === null) continue;
    out[keyMap[k] || k] = v;
  }
  return out;
}

/**
 * Creates a Three.js PBR material wired directly to Chloroform's native Rust `wgpu` engine
 * (`userData.chl` hooks into 1024px procedural PBR textures, M11 7-layer surfaces, & clearcoat/glass shaders!).
 */
export function engineMaterial({
  name = "mat",
  procedural = null,
  shadingModel = null,
  surfacePreset = null,
  layers = null,
  alphaCutoff = 0.0,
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
  if (alphaCutoff > 0.0) {
    params.alphaTest = alphaCutoff;
  }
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
  if (surfacePreset) chl.surface_preset = surfacePreset;
  const normLayers = normalizeSurfaceLayers(layers);
  if (normLayers) chl.layers = normLayers;
  if (alphaCutoff > 0.0) chl.alpha_cutoff = alphaCutoff;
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
export function createSceneContext({
  seed = 20080512,
  catalogPath = null,
  baseDir = null,
  textureQuality = "standard",
  maxTextureSize = null,
} = {}) {
  const scene = new THREE.Scene();
  const rng = createRng(seed);
  const lights = [];
  const vfx = [];
  const cameras = {};
  const shots = [];
  const film = {};
  const anchors = {};
  const externalObjects = [];
  const instancedPrototypes = [];
  const assetDependencies = [];
  const depSeen = new Set();
  const budget = new geo.GeometryBudgetTracker();
  let environmentHdri = null;

  const resolvedCatalogPath = catalogPath
    ? path.resolve(catalogPath)
    : discoverCatalogPath(baseDir || process.cwd());
  let loadedCatalog = null;

  function ensureCatalog() {
    if (loadedCatalog) return loadedCatalog;
    if (!resolvedCatalogPath) {
      throw new Error(
        "No 3D asset catalog (`assets/catalog.yaml`) found. Pass `--catalog <path>` or create `assets/catalog.yaml`."
      );
    }
    loadedCatalog = loadAssetCatalog(resolvedCatalogPath);
    return loadedCatalog;
  }

  function recordDependency({ id, kind, absPath, license }) {
    const key = `${id}|${kind}|${absPath}`;
    if (depSeen.has(key)) return;
    depSeen.add(key);
    const dims = probeImageHeader(absPath);
    assetDependencies.push({
      id,
      kind,
      path: absPath,
      sha256: sha256File(absPath),
      source_width: dims.width,
      source_height: dims.height,
      license: license || "unknown",
    });
  }

  function resolveCatalogEntry(id, expectedKinds) {
    const cat = ensureCatalog();
    const entry = cat.assets[id];
    if (!entry) {
      throw new Error(
        `Asset '${id}' not found in catalog ${cat.path}. Available: ${Object.keys(cat.assets).join(", ")}`
      );
    }
    if (expectedKinds && !expectedKinds.includes(entry.kind)) {
      throw new Error(
        `Asset '${id}' has kind '${entry.kind}', expected one of [${expectedKinds.join(", ")}]`
      );
    }
    return { cat, entry };
  }

  const assets = {
    catalogPath: resolvedCatalogPath,
    list() {
      const cat = ensureCatalog();
      return Object.keys(cat.assets);
    },
    /**
     * M9.4: Resolves a catalog GLB/glTF model and schedules native lossless Rust `Object3dSpec::Gltf`
     * mounting (zero GLTFExporter re-encoding loss) while returning a placement handle.
     */
    model(
      id,
      {
        quality = null,
        position = [0, 0, 0],
        rotation = [0, 0, 0],
        scale = 1.0,
        castShadow = true,
        materialOverrides = {},
      } = {}
    ) {
      const { cat, entry } = resolveCatalogEntry(id, ["model", "vegetation"]);
      if (!entry.path) {
        throw new Error(`Model asset '${id}' in ${cat.path} has no 'path' field`);
      }
      const absPath = path.resolve(cat.dir, entry.path);
      if (!fs.existsSync(absPath)) {
        throw new Error(`Model asset '${id}' file not found: ${absPath}`);
      }
      recordDependency({ id, kind: entry.kind, absPath, license: entry.license });

      const entryScale = typeof entry.scale === "number" ? entry.scale : 1.0;
      const scaleVec = Array.isArray(scale)
        ? [scale[0] * entryScale, scale[1] * entryScale, scale[2] * entryScale]
        : [scale * entryScale, scale * entryScale, scale * entryScale];

      const objSpec = {
        type: "gltf",
        path: absPath,
        pos: position,
        rot_deg: rotation,
        scale: scaleVec,
        cast_shadow: castShadow,
        material_overrides: materialOverrides,
      };
      externalObjects.push(objSpec);

      // Return lightweight Three.js Group handle so callers can inspect transform/anchor
      const handle = new THREE.Group();
      handle.name = `asset_model_${id}`;
      handle.position.set(position[0], position[1], position[2]);
      handle.scale.set(scaleVec[0], scaleVec[1], scaleVec[2]);
      handle.userData.chlAsset = { id, path: absPath, quality: quality || entry.quality };
      return handle;
    },

    /**
     * M9.4: Resolves a catalog PBR material set (albedo/normal/orm) into a Three.js material
     * wired directly to native lossless full-res Rust PBR texture loading (`userData.chl`).
     */
    material(
      id,
      {
        quality = null,
        hero = null,
        color = [1.0, 1.0, 1.0],
        roughness = 1.0,
        metallic = 1.0,
        uvScale = 1.0,
        clearcoat = 0.0,
        clearcoatRoughness = 0.08,
        surfacePreset = null,
        layers = null,
        alphaCutoff = 0.0,
        doubleSided = false,
      } = {}
    ) {
      const { cat, entry } = resolveCatalogEntry(id, ["material", "decal"]);
      const rootDir = entry.root ? path.resolve(cat.dir, entry.root) : cat.dir;
      const maps = entry.maps || {};
      const resolvedMaps = {};
      for (const [slot, rel] of Object.entries(maps)) {
        if (!rel) continue;
        const absMap = path.resolve(rootDir, rel);
        if (!fs.existsSync(absMap)) {
          throw new Error(`Material asset '${id}' missing '${slot}' texture: ${absMap}`);
        }
        recordDependency({ id: `${id}:${slot}`, kind: "texture", absPath: absMap, license: entry.license });
        resolvedMaps[slot] = absMap;
      }
      if (Object.keys(resolvedMaps).length === 0) {
        throw new Error(`Material asset '${id}' in ${cat.path} declares no maps`);
      }

      const effQuality = String(quality || entry.quality || "standard").toLowerCase();
      const isHero =
        hero !== null
          ? Boolean(hero)
          : Boolean(entry.hero) || ["hero", "cinema", "reference"].includes(effQuality);

      const mat = engineMaterial({
        name: `asset_mat_${id}`,
        color,
        roughness,
        metallic,
        uvScale,
        clearcoat,
        clearcoatRoughness,
        surfacePreset,
        layers,
        alphaCutoff,
        doubleSided,
      });
      const chl = {
        ...(mat.userData.chl || {}),
        asset_id: id,
        quality_tier: effQuality,
        hero: isHero,
      };
      if (entry.meters_per_tile) chl.meters_per_tile = entry.meters_per_tile;
      if (resolvedMaps.albedo) chl.albedo_map = resolvedMaps.albedo;
      if (resolvedMaps.normal) chl.normal_map = resolvedMaps.normal;
      if (resolvedMaps.orm) chl.roughness_metallic_map = resolvedMaps.orm;
      mat.userData.chl = chl;
      return mat;
    },

    /**
     * M9.4: Resolves a catalog Radiance `.hdr` environment map and records it for the scene world.
     */
    hdri(id) {
      const { cat, entry } = resolveCatalogEntry(id, ["hdri"]);
      if (!entry.path) {
        throw new Error(`HDRI asset '${id}' in ${cat.path} has no 'path' field`);
      }
      const absPath = path.resolve(cat.dir, entry.path);
      if (!fs.existsSync(absPath)) {
        throw new Error(`HDRI asset '${id}' file not found: ${absPath}`);
      }
      recordDependency({ id, kind: "hdri", absPath, license: entry.license });
      environmentHdri = absPath;
      return { id, path: absPath, quality: entry.quality || "standard", license: entry.license };
    },
  };

  return {
    THREE,
    scene,
    rng,
    lights,
    vfx,
    cameras,
    shots,
    film,
    anchors,
    externalObjects,
    instancedPrototypes,
    assetDependencies,
    get environmentHdri() {
      return environmentHdri;
    },
    exportOptions: {
      textureQuality,
      maxTextureSize: resolveMaxTextureSize({ textureQuality, maxTextureSize }),
    },
    assets,
    geo,
    arch,
    terrain,
    budget,
    // Compatibility aliases routed strictly through the unified `ctx.assets` resolver
    loadAssetGlb: (id, opts) => assets.model(id, opts),
    loadScannedMaterial: (id, opts) => assets.material(id, opts),
    add(obj) {
      scene.add(obj);
      return obj;
    },
    addLight(lightSpec) {
      const normalized = physicalLight(lightSpec);
      lights.push(normalized);
      return normalized;
    },
    kelvinToRgb,
    physicalLight,
    addVfx(vfxSpec) {
      vfx.push(vfxSpec);
      return vfxSpec;
    },
    addCamera(name, camSpec) {
      cameras[name] = camSpec;
      return camSpec;
    },
    setFilm(spec = {}) {
      Object.assign(film, spec);
      return film;
    },
    addShot(shot) {
      if (!shot || typeof shot.id !== "string" || !shot.id.trim()) {
        throw new Error("ctx.addShot requires a non-empty string id");
      }
      shots.push({ duration: 4, ...shot });
      return shots[shots.length - 1];
    },
    addAnchor(name, pos) {
      anchors[name] = pos;
      return pos;
    },
    /** M14: Mounts a native `Object3dSpec` (e.g. hardware-instanced primitive/parametric/glTF with LOD & wind_sway). */
    addObject(objSpec) {
      externalObjects.push(objSpec);
      return objSpec;
    },
    /**
     * M15+: Exports any custom Three.js Mesh/Group prototype to a cached sub-GLB and mounts it
     * as a native hardware GPU-instanced `gltf` object with spatial chunk culling, LOD distances,
     * and coherent `wind_sway`!
     */
    addInstancedMesh(
      meshOrGroup,
      {
        name = null,
        pos = null,
        rot_deg = null,
        scale = null,
        keyframes = null,
        instances = [],
        windSway: swaySpec = null,
        wind_sway = null,
        castShadow = true,
        cast_shadow = null,
        minDistanceM = null,
        min_distance_m = null,
        maxDistanceM = null,
        max_distance_m = null,
        minScreenPx = null,
        min_screen_px = null,
      } = {}
    ) {
      const idx = instancedPrototypes.length;
      const protoName = (name || meshOrGroup?.name || `inst_proto_${idx}`)
        .replace(/[^a-zA-Z0-9_-]+/g, "_")
        .slice(0, 40);
      const protoScene = new THREE.Scene();
      protoScene.name = protoName;
      protoScene.add(meshOrGroup);
      const objSpec = {
        type: "gltf",
        path: "", // Filled by exportInstancedPrototypes / build-scene.mjs
        instances,
        cast_shadow: cast_shadow ?? castShadow,
      };
      if (pos) objSpec.pos = pos;
      if (rot_deg) objSpec.rot_deg = rot_deg;
      if (scale) objSpec.scale = scale;
      if (Array.isArray(keyframes) && keyframes.length > 0) objSpec.keyframes = keyframes;
      const effSway = wind_sway ?? swaySpec;
      if (effSway) objSpec.wind_sway = effSway;
      const effMinD = min_distance_m ?? minDistanceM;
      if (effMinD != null) objSpec.min_distance_m = effMinD;
      const effMaxD = max_distance_m ?? maxDistanceM;
      if (effMaxD != null) objSpec.max_distance_m = effMaxD;
      const effMinPx = min_screen_px ?? minScreenPx;
      if (effMinPx != null) objSpec.min_screen_px = effMinPx;

      instancedPrototypes.push({ index: idx, name: protoName, scene: protoScene, objSpec });
      externalObjects.push(objSpec);
      return objSpec;
    },
    windSway,
    physicalCamera,
    generateInstanceTransforms: terrain.generateInstanceTransforms,
    engineMaterial,
    makeDataTexture,
    applyBoxUV,
    csgSubtract,
    csgUnion,
    placeOnGround,
    scatterPoisson: (opts) => scatterPoisson({ rng, ...opts }),
  };
}

/**
 * Exports a Three.js Scene to binary GLB (Uint8Array) + scene & texture fidelity statistics.
 * M9.5: Replaces the hardcoded 1024 limit with explicit `textureQuality` / `maxTextureSize`.
 */
export async function exportSceneToGlb(
  scene,
  { textureQuality = "standard", maxTextureSize = null, budget = null } = {}
) {
  installGltfExporterShims();
  scene.updateMatrixWorld(true);

  const effMaxTex = resolveMaxTextureSize({ textureQuality, maxTextureSize });

  let triCount = 0;
  let meshCount = 0;
  const matSet = new Set();
  const texSet = new Set();
  const bounds = new THREE.Box3();
  scene.traverse((obj) => {
    if (obj.isMesh && obj.geometry) {
      meshCount++;
      const g = obj.geometry;
      if (g.index) triCount += g.index.count / 3;
      else if (g.attributes.position) triCount += g.attributes.position.count / 3;
      const mats = Array.isArray(obj.material) ? obj.material : obj.material ? [obj.material] : [];
      for (const m of mats) {
        matSet.add(m);
        for (const slot of ["map", "normalMap", "roughnessMap", "metalnessMap", "aoMap", "emissiveMap"]) {
          if (m[slot]) texSet.add({ mat: m.name || "mat", slot, tex: m[slot] });
        }
      }
      bounds.expandByObject(obj);
    }
  });

  const textures = [];
  for (const { mat, slot, tex } of texSet) {
    const sw = tex.image?.width || 0;
    const sh = tex.image?.height || 0;
    const maxDim = Math.max(sw, sh, 1);
    const scale = maxDim > effMaxTex ? effMaxTex / maxDim : 1.0;
    const ew = sw > 0 ? Math.max(1, Math.floor(sw * scale)) : 0;
    const eh = sh > 0 ? Math.max(1, Math.floor(sh * scale)) : 0;
    textures.push({
      material: mat,
      slot,
      sourceWidth: sw,
      sourceHeight: sh,
      exportedWidth: ew,
      exportedHeight: eh,
      maxTextureSize: effMaxTex,
      scaled: ew !== sw || eh !== sh,
    });
  }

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
      { binary: true, maxTextureSize: effMaxTex }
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
      textures,
      geometryBudget: budget ? budget.summary(Math.round(triCount), meshCount) : null,
    },
    exportOptions: {
      textureQuality: String(textureQuality || "standard").toLowerCase(),
      maxTextureSize: effMaxTex,
    },
  };
}

/**
 * M15+: Exports all prototypes registered via `ctx.addInstancedMesh(...)` into cached `.inst_<idx>.glb`
 * files alongside `outGlb`, populating each `objSpec.path` for Rust hardware GPU instancing.
 */
export async function exportInstancedPrototypes(
  ctx,
  outGlbPath,
  { textureQuality = "standard", maxTextureSize = null } = {}
) {
  const protos = ctx?.instancedPrototypes || [];
  if (!protos.length) return [];
  const baseNoExt = outGlbPath.replace(/\.glb$/i, "");
  const exported = [];
  for (const proto of protos) {
    const protoGlb = path.resolve(`${baseNoExt}.inst_${proto.index}_${proto.name}.glb`);
    const { glb, stats } = await exportSceneToGlb(proto.scene, {
      textureQuality,
      maxTextureSize,
    });
    fs.writeFileSync(protoGlb, glb);
    proto.objSpec.path = protoGlb;
    exported.push({ name: proto.name, path: protoGlb, bytes: glb.byteLength, stats });
  }
  return exported;
}

/** M14: Normalizes wind-sway parameters into Rust `WindSway3dSpec` snake_case fields. */
export function windSway({
  amplitudeM = 0.08,
  amplitude_m = null,
  frequencyHz = 1.2,
  frequency_hz = null,
  stiffness = 1.0,
  heightExponent = 1.6,
  height_exponent = null,
} = {}) {
  return {
    amplitude_m: amplitude_m ?? amplitudeM,
    frequency_hz: frequency_hz ?? frequencyHz,
    stiffness,
    height_exponent: height_exponent ?? heightExponent,
  };
}

/** M14: Normalizes physical cinema camera fields (sensor size, stabilizer damping, shutter motion blur). */
export function physicalCamera({
  focalLengthMm = 35.0,
  focal_length_mm = null,
  sensorHeightMm = 24.0,
  sensor_height_mm = null,
  exposureEv = 0.0,
  exposure_ev = null,
  shutterAngleDeg = 180.0,
  shutter_angle_deg = null,
  motionBlurSamples = 8,
  motion_blur_samples = null,
  stabilizerDamping = 0.0,
  stabilizer_damping = null,
  handheldShake = 0.0,
  handheld_shake = null,
  apertureFstop = null,
  aperture_fstop = null,
  focusDistance = null,
  focus_distance = null,
  keyframes = [],
  pos = [0, 1.6, 5],
  target = [0, 1.2, 0],
} = {}) {
  const out = {
    focal_length_mm: focal_length_mm ?? focalLengthMm,
    sensor_height_mm: sensor_height_mm ?? sensorHeightMm,
    exposure_ev: exposure_ev ?? exposureEv,
    shutter_angle_deg: shutter_angle_deg ?? shutterAngleDeg,
    motion_blur_samples: motion_blur_samples ?? motionBlurSamples,
    stabilizer_damping: stabilizer_damping ?? stabilizerDamping,
    handheld_shake: handheld_shake ?? handheldShake,
    pos,
    target,
    keyframes,
  };
  const ap = aperture_fstop ?? apertureFstop;
  if (ap != null) out.aperture_fstop = ap;
  const fd = focus_distance ?? focusDistance;
  if (fd != null) out.focus_distance = fd;
  return out;
}
