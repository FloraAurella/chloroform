// M11 Automated Verification: Layered surface IR, vertex surface mask (COLOR_0), and Alpha-Cutout Decal patches.
import assert from "node:assert/strict";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  THREE,
  createSceneContext,
  engineMaterial,
  makeDataTexture,
  exportSceneToGlb,
  geo,
} from "../src/index.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "../../..");

function extractGlbJson(glbBytes) {
  const view = new DataView(glbBytes.buffer, glbBytes.byteOffset, glbBytes.byteLength);
  assert.equal(view.getUint32(0, true), 0x46546c67, "GLB magic header");
  const jsonLen = view.getUint32(12, true);
  const jsonType = view.getUint32(16, true);
  assert.equal(jsonType, 0x4e4f534a, "GLB JSON chunk");
  const jsonStr = new TextDecoder().decode(glbBytes.subarray(20, 20 + jsonLen));
  return JSON.parse(jsonStr);
}

async function run() {
  const ctx = createSceneContext({
    seed: 20261111,
    catalogPath: path.join(repoRoot, "assets/catalog.yaml"),
    baseDir: repoRoot,
  });

  // 1. engineMaterial camelCase -> snake_case layer normalization + surfacePreset + alphaCutoff
  const metalMat = engineMaterial({
    name: "test_rusted_metal",
    procedural: "painted_cast_iron",
    color: [0.2, 0.35, 0.45],
    surfacePreset: "painted_rusted_metal",
    layers: {
      wearStrength: 0.72,
      wearEdgeBias: 0.9,
      wallFootHeight: 0.85,
      cavityDirtStrength: 0.66,
      rainExposure: 0.4,
    },
  });
  assert.equal(metalMat.userData.chl.surface_preset, "painted_rusted_metal");
  assert.equal(metalMat.userData.chl.layers.wear_strength, 0.72);
  assert.equal(metalMat.userData.chl.layers.wall_foot_height, 0.85);
  assert.equal(metalMat.userData.chl.layers.cavity_dirt_strength, 0.66);
  assert.equal(metalMat.userData.chl.layers.rain_exposure, 0.4);

  // 2. Scanned catalog material overlaid with M11 surface layers
  const scannedLayered = ctx.assets.material("calibration_pbr_2k", {
    surfacePreset: "aged_concrete",
    layers: { wetness: 0.55, porosity: 0.9 },
  });
  assert.equal(scannedLayered.userData.chl.asset_id, "calibration_pbr_2k");
  assert.equal(scannedLayered.userData.chl.surface_preset, "aged_concrete");
  assert.equal(scannedLayered.userData.chl.layers.wetness, 0.55);

  // 3. paintSurfaceMask writes COLOR_0 RGBA cleanly
  const boxGeo = geo.createRoundedBox(1.0, 1.0, 1.0, { radius: 0.03, segments: 2 });
  geo.paintSurfaceMask(boxGeo, (x) => (x > 0 ? 0.2 : 1.0));
  assert.ok(boxGeo.attributes.color, "paintSurfaceMask must attach color attribute");
  assert.equal(boxGeo.attributes.color.itemSize, 4);
  let sawSheltered = false;
  let sawExposed = false;
  for (let i = 0; i < boxGeo.attributes.color.count; i++) {
    const b = boxGeo.attributes.color.getZ(i);
    if (Math.abs(b - 0.2) < 1e-4) sawSheltered = true;
    if (Math.abs(b - 1.0) < 1e-4) sawExposed = true;
  }
  assert.ok(sawSheltered && sawExposed, "paintSurfaceMask must preserve sheltered/exposed B channel");
  ctx.add(new THREE.Mesh(boxGeo, metalMat));

  // 4. createDecalPatch conforms to undulating heightfield & carries alpha_cutoff
  const decalTex = makeDataTexture(32, 32, (_x, _y, u, v) => {
    const border = u < 0.2 || u > 0.8 || v < 0.2 || v > 0.8;
    return border ? [230, 220, 40, 255] : [0, 0, 0, 0];
  });
  const decalMat = engineMaterial({
    name: "test_decal",
    map: decalTex,
    alphaCutoff: 0.48,
    roughness: 0.6,
  });
  const mockSurface = {
    heightAt: (wx, wz) => 0.25 + 0.05 * wx - 0.02 * wz,
  };
  const decalMesh = geo.createDecalPatch({
    width: 1.0,
    height: 1.0,
    offset: 0.008,
    segsX: 4,
    segsZ: 4,
    surface: mockSurface,
    x: 2.0,
    z: -1.0,
    plane: "xz",
    mat: decalMat,
  });
  assert.equal(decalMesh.castShadow, false, "decal patches must disable castShadow");
  const dPos = decalMesh.geometry.attributes.position;
  for (let i = 0; i < dPos.count; i++) {
    const vx = dPos.getX(i), vy = dPos.getY(i), vz = dPos.getZ(i);
    const expectedY = mockSurface.heightAt(vx, vz) + 0.008;
    assert.ok(Math.abs(vy - expectedY) < 1e-5, `decal vertex y=${vy} must conform to surface+offset=${expectedY}`);
  }
  ctx.add(decalMesh);

  // 5. Export GLB & verify glTF JSON preserves userData.chl layers, alphaMode MASK, and COLOR_0
  const { glb } = await exportSceneToGlb(ctx.scene, { textureQuality: "standard" });
  const gltf = extractGlbJson(glb);

  const exportedMetal = gltf.materials.find((m) => m.name === "test_rusted_metal");
  assert.ok(exportedMetal, "exported GLB must contain test_rusted_metal");
  assert.equal(exportedMetal.extras?.chl?.surface_preset, "painted_rusted_metal");
  assert.equal(exportedMetal.extras?.chl?.layers?.wear_strength, 0.72);

  const exportedDecal = gltf.materials.find((m) => m.name === "test_decal");
  assert.ok(exportedDecal, "exported GLB must contain test_decal");
  assert.equal(exportedDecal.alphaMode, "MASK");
  assert.ok(Math.abs(exportedDecal.alphaCutoff - 0.48) < 1e-3);
  assert.equal(exportedDecal.extras?.chl?.alpha_cutoff, 0.48);

  const hasColor0 = gltf.meshes.some((mesh) =>
    mesh.primitives.some((p) => p.attributes && p.attributes.COLOR_0 !== undefined)
  );
  assert.ok(hasColor0, "exported GLB must preserve COLOR_0 vertex surface mask");

  console.log("PASS: m11_layers_test (layered material IR, COLOR_0 mask, heightfield decal & GLB export)");
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
