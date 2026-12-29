// M10 Automated Geometry Integrity, Weighted Normals, LOD Budget, Determinism & Collision-Exclusion Tests
import assert from "node:assert/strict";
import {
  THREE,
  createRng,
  geo,
  arch,
  terrain,
  exportSceneToGlb,
} from "../src/index.mjs";

function triCountOf(objOrGeo) {
  if (objOrGeo.isBufferGeometry) {
    return objOrGeo.index
      ? objOrGeo.index.count / 3
      : objOrGeo.attributes.position.count / 3;
  }
  let sum = 0;
  objOrGeo.traverse((o) => {
    if (o.isMesh && o.geometry) sum += triCountOf(o.geometry);
  });
  return Math.round(sum);
}

function assertCleanGeometry(g, label) {
  assert.ok(g.attributes.position && g.attributes.position.count >= 3, `${label}: has positions`);
  assert.ok(g.attributes.normal, `${label}: has normals`);
  assert.ok(g.attributes.uv, `${label}: has UVs`);
  const pos = g.attributes.position;
  const nrm = g.attributes.normal;
  for (let i = 0; i < pos.count; i++) {
    assert.ok(Number.isFinite(pos.getX(i)) && Number.isFinite(pos.getY(i)) && Number.isFinite(pos.getZ(i)), `${label}: finite pos`);
    const len = Math.hypot(nrm.getX(i), nrm.getY(i), nrm.getZ(i));
    assert.ok(Math.abs(len - 1.0) < 1e-2, `${label}: unit normal (got ${len})`);
  }
}

// 1. RoundedBox + Weighted Normals + LOD triangle budget scaling
const rbNear = geo.createRoundedBox(1.0, 0.8, 0.6, { radius: 0.04, segments: 3, lod: "near" });
const rbMid = geo.createRoundedBox(1.0, 0.8, 0.6, { radius: 0.04, segments: 3, lod: "mid" });
const rbFar = geo.createRoundedBox(1.0, 0.8, 0.6, { radius: 0.04, segments: 3, lod: "far" });
assertCleanGeometry(rbNear, "RoundedBox near");
assertCleanGeometry(rbMid, "RoundedBox mid");
assertCleanGeometry(rbFar, "RoundedBox far");
assert.ok(triCountOf(rbNear) > triCountOf(rbMid), "near > mid tris");
assert.ok(triCountOf(rbMid) > triCountOf(rbFar), "mid > far tris");

// Verify top flat face vertices (at y = +0.4, right along the bevel seam!) stay optically flat via weighted normals
const pos = rbNear.attributes.position;
const nrm = rbNear.attributes.normal;
let checkedTop = 0;
for (let i = 0; i < pos.count; i++) {
  if (Math.abs(pos.getY(i) - 0.4) < 1e-3 && Math.abs(pos.getX(i)) <= 0.461 && Math.abs(pos.getZ(i)) <= 0.261) {
    assert.ok(nrm.getY(i) > 0.99, `top face seam must stay optically flat via weighted normals (ny=${nrm.getY(i)})`);
    checkedTop++;
  }
}
assert.ok(checkedTop > 0, "found top face flat-region vertices");

// 2. Solidify Surface produces real solid thickness
const flatSheet = new THREE.PlaneGeometry(1.0, 1.0, 4, 4);
const solid = geo.solidifySurface(flatSheet, { thickness: 0.04 });
assertCleanGeometry(solid, "solidifySurface");
solid.computeBoundingBox();
const thick = solid.boundingBox.max.z - solid.boundingBox.min.z;
assert.ok(Math.abs(thick - 0.04) < 1e-3, `solidify thickness expected 0.04, got ${thick}`);

// 3. RoundedFrame + Bishop Curve Extrusion + Loft + Panelized Surface + Fastener LOD guard
const frame = geo.createRoundedFrame({ width: 1.2, height: 1.5, depth: 0.12, border: 0.08 });
assertCleanGeometry(frame, "createRoundedFrame");

const circleProf = Array.from({ length: 8 }, (_, k) => [
  Math.cos((k / 8) * Math.PI * 2) * 0.04,
  Math.sin((k / 8) * Math.PI * 2) * 0.04,
]);
const pipeGeo = geo.createCurveExtrusion(circleProf, [[0, 0, 0], [0, 1, 0], [0.4, 1.4, 0.3], [0.8, 1.4, 0.3]], {
  tubularSegments: 20,
});
assertCleanGeometry(pipeGeo, "createCurveExtrusion");

const panelGeo = geo.createPanelizedSurface({ width: 2, height: 1, depth: 0.04, cols: 3, rows: 2 });
assertCleanGeometry(panelGeo, "createPanelizedSurface");

assert.ok(geo.createFastener({ kind: "hex_bolt", lod: "near" }) !== null, "near bolt exists");
assert.equal(geo.createFastener({ kind: "hex_bolt", lod: "far" }), null, "far LOD omits micro-bolts");

// 4. Displacement LOD guard: far LOD must NOT displace geometry!
const dispTestSrc = new THREE.BoxGeometry(1, 1, 1, 4, 4, 4);
const dispFar = geo.displaceGeometry(dispTestSrc.clone(), () => 1.0, { amplitude: 0.2, lod: "far" });
dispFar.computeBoundingBox();
assert.ok(Math.abs(dispFar.boundingBox.max.x - 0.5) < 1e-4, "far LOD must skip displacement");

// 5. Composable Architecture Components: LOD scaling & GLB exportability
const dummyMat = new THREE.MeshStandardMaterial({ color: 0x888888 });
const acNear = arch.buildAcOutdoorUnit({ bodyMat: dummyMat, darkMat: dummyMat, lod: "near" });
const acFar = arch.buildAcOutdoorUnit({ bodyMat: dummyMat, darkMat: dummyMat, lod: "far" });
assert.ok(triCountOf(acNear) > triCountOf(acFar) * 3, `AC unit near (${triCountOf(acNear)}) should be much richer than far (${triCountOf(acFar)})`);

const winNear = arch.buildArchitecturalWindow({ frameMat: dummyMat, glassMat: dummyMat, lod: "near" });
const winFar = arch.buildArchitecturalWindow({ frameMat: dummyMat, glassMat: dummyMat, lod: "far" });
assert.ok(triCountOf(winNear) > triCountOf(winFar), "window near > far tris");

// 6. Terrain + Collision-Excluding Deterministic Scatter Verification
const hf = terrain.createHeightField({ width: 8, depth: 8, segsX: 24, segsZ: 24, seed: 77, mat: dummyMat });
const excl = [{ kind: "box", minX: -1.2, maxX: 1.2, minZ: -1.2, maxZ: 1.2, padding: 0.1 }];
const runScatter = () =>
  terrain.scatterOnSurface({
    rng: createRng(12345),
    surface: hf,
    bounds: { minX: -3.5, maxX: 3.5, minZ: -3.5, maxZ: 3.5 },
    count: 35,
    minDist: 0.30,
    itemRadius: 0.15,
    excludeZones: excl,
    sinkBias: 0.015,
    createInstance: (pt, i) =>
      terrain.buildProceduralRock({ radius: 0.14, seed: 200 + i, mat: dummyMat, lod: pt.lod }),
  });

const sA = runScatter();
const sB = runScatter();
assert.equal(sA.placements.length, sB.placements.length, "deterministic scatter count");
assert.ok(sA.placements.length >= 20, `expected >= 20 placed items, got ${sA.placements.length}`);

for (let i = 0; i < sA.placements.length; i++) {
  const a = sA.placements[i];
  const b = sB.placements[i];
  assert.equal(a.x, b.x, "exact reproducible X");
  assert.equal(a.z, b.z, "exact reproducible Z");
  // Ground seating check (no floating!)
  const expectedY = hf.sampleHeight(a.x, a.z) - 0.015 * a.scale;
  assert.ok(Math.abs(a.y - expectedY) < 1e-5, `exact ground seating (y=${a.y}, expected=${expectedY})`);
  // Static exclusion zone check (no wall/road overlap!)
  const pad = a.radius + 0.1;
  const insideBox = a.x >= -1.2 - pad && a.x <= 1.2 + pad && a.z >= -1.2 - pad && a.z <= 1.2 + pad;
  assert.equal(insideBox, false, "placement must respect static exclusion box");
  // Pairwise non-overlap check!
  for (let j = i + 1; j < sA.placements.length; j++) {
    const o = sA.placements[j];
    const dist = Math.hypot(a.x - o.x, a.z - o.z);
    const req = Math.max(0.30, a.radius + o.radius);
    assert.ok(dist >= req - 1e-5, `zero pairwise collision overlap (${dist} < ${req})`);
  }
}

// Verify full GLB export succeeds cleanly with GeometryBudgetTracker
const testScene = new THREE.Scene();
const budget = new geo.GeometryBudgetTracker();
testScene.add(acNear, winNear, hf.mesh, sA.group);
budget.record("ac", acNear, "near");
budget.record("win", winNear, "near");
const exp = await exportSceneToGlb(testScene, { textureQuality: "standard", budget });
assert.ok(exp.glb.byteLength > 1000, "exported valid GLB");
assert.ok(exp.stats.geometryBudget.trackedTrianglesByLod.near > 0);

console.log(
  `PASS: M10 geometry integrity, weighted normals, LOD scaling, deterministic grounding & collision-exclusion tests passed! (sample GLB: ${exp.stats.triangles} tris)`
);
