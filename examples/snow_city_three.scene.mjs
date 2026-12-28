// Milestone 5 Pure-Script Three.js Showcase: "Frostspire Belfry Square" (冬夜雪城 · 钟楼冰泉广场)
// Demonstrates:
// - Real Three.js Shapes with Gothic pointed-arch holes & CSG recessed house doorways
// - Procedural DataTexture ornate clock face exported losslessly into .glb
// - Organic branching snow-laden Nordic spruce trees (`buildNordicSpruce`)
// - Native `vstruc-render3d` 1024px `packed_snow`, `red_brick`, `terrazzo_stone`, `clearcoat_glass`
// - Automatic manifest export of 20+ street/window lights & chimney/fountain/mist VFX anchors

import { THREE, applyBoxUV, placeOnGround } from "../packages/chl-three/src/index.mjs";
import {
  buildGothicArchWall,
  buildHalfTimberHouse,
  buildNordicSpruce,
  buildRecessedWindow,
  buildStreetLamp,
} from "../packages/chl-three/src/kit.mjs";

function makeClockDialTexture(ctx) {
  const size = 512;
  const cx = size * 0.5;
  const cy = size * 0.5;
  const maxR = size * 0.48;
  return ctx.makeDataTexture(
    size,
    size,
    (x, y) => {
      const dx = x - cx;
      const dy = y - cy;
      const r = Math.hypot(dx, dy) / maxR;
      if (r > 1.0) return [38, 42, 48, 255];

      const ang = Math.atan2(dy, dx); // -PI..PI
      // Warm glowing antique parchment glass center
      let cr = 252 - r * 38;
      let cg = 212 - r * 54;
      let cb = 128 - r * 52;

      // Outer bronze bezel & inner filigree ring
      if (r > 0.91 || (r > 0.72 && r < 0.75) || (r > 0.14 && r < 0.17)) {
        return [48, 38, 28, 255];
      }
      // 12 radial hour markers
      const aNorm = ((ang + Math.PI * 2.5) % (Math.PI * 2)) / (Math.PI * 2);
      const tickPos = (aNorm * 12) % 1;
      const distToTick = Math.min(tickPos, 1 - tickPos);
      if (r > 0.75 && r < 0.90 && distToTick < 0.055) {
        return [32, 24, 18, 255];
      }
      // Subtle radial stained-glass leading lines
      const leadPos = (aNorm * 24) % 1;
      if (r > 0.17 && r < 0.72 && Math.min(leadPos, 1 - leadPos) < 0.018) {
        cr *= 0.65; cg *= 0.65; cb *= 0.65;
      }

      // Crisp dark iron clock hands (11:50 winter midnight!)
      // Hour hand pointing ~ -105 deg (just before 12)
      const hAng = -Math.PI * 0.58;
      const hDot = (dx * Math.cos(hAng) + dy * Math.sin(hAng)) / maxR;
      const hPerp = Math.abs(-dx * Math.sin(hAng) + dy * Math.cos(hAng)) / maxR;
      if (hDot > -0.08 && hDot < 0.54 && hPerp < 0.032 * (1 - hDot * 0.45)) {
        return [20, 18, 20, 255];
      }
      // Minute hand pointing ~ -30 deg (at 10)
      const mAng = -Math.PI * 0.82;
      const mDot = (dx * Math.cos(mAng) + dy * Math.sin(mAng)) / maxR;
      const mPerp = Math.abs(-dx * Math.sin(mAng) + dy * Math.cos(mAng)) / maxR;
      if (mDot > -0.10 && mDot < 0.78 && mPerp < 0.022 * (1 - mDot * 0.45)) {
        return [20, 18, 20, 255];
      }
      // Center boss
      if (r < 0.06) return [28, 24, 22, 255];

      return [cr, cg, cb, 255];
    },
    { srgb: true }
  );
}

export default function buildScene(ctx) {
  // 1. Shared Material Palette (binding directly to Chloroform native 1024px PBR + M4 PathTrace Glass)
  const snowMat = ctx.engineMaterial({
    name: "packed_snow_ground",
    procedural: "packed_snow",
    color: [0.92, 0.96, 1.0],
    uvScale: 0.22,
  });
  const roofSnowMat = ctx.engineMaterial({
    name: "roof_snow",
    procedural: "packed_snow",
    color: [0.96, 0.98, 1.0],
    uvScale: 0.42,
  });
  const cobbleMat = ctx.engineMaterial({
    name: "plaza_stone",
    procedural: "weathered_concrete",
    color: [0.36, 0.41, 0.49],
    roughness: 0.42,
    uvScale: 0.48,
  });
  const towerStoneMat = ctx.engineMaterial({
    name: "gothic_limestone",
    procedural: "weathered_concrete",
    color: [0.58, 0.62, 0.68],
    uvScale: 0.42,
  });
  const trimStoneMat = ctx.engineMaterial({
    name: "carved_trim_stone",
    procedural: "weathered_concrete",
    color: [0.76, 0.79, 0.84],
    uvScale: 0.58,
  });
  const redBrickMat = ctx.engineMaterial({
    name: "warm_red_brick",
    procedural: "red_brick",
    color: [0.84, 0.72, 0.66],
    uvScale: 0.52,
  });
  const warmPlasterMat = ctx.engineMaterial({
    name: "alpine_plaster",
    procedural: "studio_plaster",
    color: [0.84, 0.79, 0.71],
    uvScale: 0.45,
  });
  const walnutMat = ctx.engineMaterial({
    name: "half_timber_walnut",
    procedural: "dark_walnut_wood",
    color: [0.42, 0.32, 0.24],
    uvScale: 0.75,
  });
  const slateRoofMat = ctx.engineMaterial({
    name: "dark_slate_roof",
    procedural: "weathered_concrete",
    color: [0.22, 0.26, 0.34],
    uvScale: 0.65,
  });
  const verdigrisCopperMat = ctx.engineMaterial({
    name: "verdigris_copper",
    procedural: "brushed_metal",
    color: [0.28, 0.54, 0.50],
    roughness: 0.34,
    metallic: 0.72,
    uvScale: 0.6,
  });
  const ironMat = ctx.engineMaterial({
    name: "wrought_iron",
    procedural: "brushed_metal",
    color: [0.16, 0.18, 0.22],
    roughness: 0.38,
    metallic: 0.86,
  });
  const bronzeMat = ctx.engineMaterial({
    name: "cathedral_bronze",
    procedural: "brushed_metal",
    color: [0.76, 0.56, 0.28],
    roughness: 0.28,
    metallic: 0.90,
  });
  const barkMat = ctx.engineMaterial({
    name: "spruce_bark",
    procedural: "wet_wood",
    color: [0.34, 0.26, 0.20],
    uvScale: 1.0,
  });
  const pineMat = ctx.engineMaterial({
    name: "nordic_pine_needles",
    shadingModel: "foliage_subsurface",
    color: [0.032, 0.095, 0.062],
    roughness: 0.82,
  });
  const warmWindowMat = ctx.engineMaterial({
    name: "warm_amber_window",
    color: [1.0, 0.80, 0.46],
    emissive: [1.0, 0.66, 0.28],
    emissiveStrength: 4.8,
    roughness: 0.14,
  });
  const lanternGlassMat = ctx.engineMaterial({
    name: "lantern_amber_glass",
    color: [1.0, 0.86, 0.58],
    emissive: [1.0, 0.68, 0.28],
    emissiveStrength: 9.5,
    roughness: 0.12,
  });
  const frozenIcePoolMat = ctx.engineMaterial({
    name: "frozen_mirror_ice",
    color: [0.42, 0.62, 0.78],
    roughness: 0.045,
    metallic: 0.05,
    ior: 1.31,
    clearcoat: 1.0,
    clearcoatRoughness: 0.03,
  });
  const crystalIceMat = ctx.engineMaterial({
    name: "fountain_crystal_ice",
    shadingModel: "clearcoat_glass",
    color: [0.78, 0.93, 1.0],
    roughness: 0.04,
    ior: 1.31,
    transmission: 0.94,
    clearcoat: 1.0,
    clearcoatRoughness: 0.02,
    absorptionDistance: 0.42,
  });
  const clockDialTex = makeClockDialTexture(ctx);
  const clockDialMat = ctx.engineMaterial({
    name: "stained_clock_dial",
    color: [1.0, 0.88, 0.62],
    emissive: [1.0, 0.72, 0.32],
    emissiveStrength: 1.45,
    roughness: 0.24,
    map: clockDialTex,
  });

  // 2. Sculpted Snow Ground Plane & Circular Stone Plaza
  const groundGeo = new THREE.PlaneGeometry(140, 140, 96, 96);
  groundGeo.rotateX(-Math.PI * 0.5);
  const gPos = groundGeo.attributes.position;
  for (let i = 0; i < gPos.count; i++) {
    const x = gPos.getX(i);
    const z = gPos.getZ(i);
    const rPlaza = Math.hypot(x, z - 2.0);
    // Keep central square & avenue flat for crisp architecture & ice pool; gentle rolling snowdrifts outside
    const driftMask = Math.max(0, Math.min(1, (rPlaza - 14.0) / 14.0));
    const avenueMask = Math.abs(x) < 7.2 && z > -42 && z < 26 ? 0.15 : 1.0;
    const h = (ctx.rng.fbm2(x * 0.06, z * 0.06, 4) - 0.42) * 2.8 * driftMask * avenueMask;
    gPos.setY(i, h);
  }
  groundGeo.computeVertexNormals();
  const ground = new THREE.Mesh(applyBoxUV(groundGeo, 0.14), snowMat);
  ctx.add(ground);

  // Raised circular stone plaza apron around the fountain
  const plazaDisc = new THREE.Mesh(new THREE.CylinderGeometry(11.4, 11.8, 0.14, 48), cobbleMat);
  plazaDisc.position.set(0, 0.05, 1.8);
  ctx.add(plazaDisc);

  // Stone walkway leading from foreground through the Gothic arch into the inner town
  const avenue = new THREE.Mesh(applyBoxUV(new THREE.BoxGeometry(5.2, 0.10, 62.0), 0.55), cobbleMat);
  avenue.position.set(0, 0.04, -10.0);
  ctx.add(avenue);

  // 3. Hero Landmark: 24m Gothic Copper-Spire Clock Tower (`Frostspire Belfry`) at z = -12.5
  const towerZ = -12.5;
  const towerGroup = new THREE.Group();
  towerGroup.position.set(0, 0, towerZ);

  // Ground-floor true cutout Gothic pointed-arch gatehouse
  const gateWall = buildGothicArchWall({
    width: 6.8,
    height: 6.2,
    depth: 3.4,
    archWidth: 3.4,
    archSpringY: 2.5,
    archPeakY: 4.55,
    wallMat: towerStoneMat,
    trimMat: trimStoneMat,
  });
  towerGroup.add(gateWall);

  // Hanging wrought-iron lantern inside the pointed arch vault
  const archChain = new THREE.Mesh(new THREE.CylinderGeometry(0.02, 0.02, 0.72, 6), ironMat);
  archChain.position.set(0, 4.18, 0);
  towerGroup.add(archChain);
  const archBulb = new THREE.Mesh(new THREE.CylinderGeometry(0.18, 0.13, 0.34, 6), lanternGlassMat);
  archBulb.position.set(0, 3.66, 0);
  towerGroup.add(archBulb);
  const archHood = new THREE.Mesh(new THREE.ConeGeometry(0.28, 0.20, 6), ironMat);
  archHood.position.set(0, 3.92, 0);
  towerGroup.add(archHood);

  // Stepped corner stone buttresses with snow shoulders
  for (const sx of [-1, 1]) {
    for (const sz of [-1, 1]) {
      const b1 = new THREE.Mesh(applyBoxUV(new THREE.BoxGeometry(0.95, 6.0, 0.95), 0.5), trimStoneMat);
      b1.position.set(sx * 3.45, 3.0, sz * 1.75);
      towerGroup.add(b1);
      const b1Snow = new THREE.Mesh(new THREE.BoxGeometry(1.02, 0.18, 1.02), roofSnowMat);
      b1Snow.position.set(sx * 3.45, 6.08, sz * 1.75);
      towerGroup.add(b1Snow);
    }
  }

  // Mid clock shaft (y = 6.2 .. 13.8) + stone cornice ledges with snow
  const shaft = new THREE.Mesh(applyBoxUV(new THREE.BoxGeometry(5.6, 7.6, 4.6), 0.45), towerStoneMat);
  shaft.position.set(0, 10.0, 0);
  towerGroup.add(shaft);

  for (const cy of [6.25, 13.85]) {
    const cornice = new THREE.Mesh(applyBoxUV(new THREE.BoxGeometry(6.35, 0.34, 5.25), 0.6), trimStoneMat);
    cornice.position.set(0, cy, 0);
    towerGroup.add(cornice);
    const cSnow = new THREE.Mesh(new THREE.BoxGeometry(6.42, 0.16, 5.32), roofSnowMat);
    cSnow.position.set(0, cy + 0.24, 0);
    towerGroup.add(cSnow);
  }

  // Front & back glowing stained-glass clock dials with custom DataTexture + 3D bronze bezel, ticks & iron hands
  for (const sgn of [1, -1]) {
    const dial = new THREE.Mesh(new THREE.CylinderGeometry(1.58, 1.58, 0.10, 40), clockDialMat);
    dial.rotation.x = Math.PI * 0.5;
    if (sgn < 0) dial.rotation.z = Math.PI;
    dial.position.set(0, 10.45, sgn * 2.34);
    towerGroup.add(dial);

    const bezel = new THREE.Mesh(new THREE.TorusGeometry(1.64, 0.12, 14, 40), bronzeMat);
    bezel.position.set(0, 10.45, sgn * 2.39);
    towerGroup.add(bezel);

    const innerRing = new THREE.Mesh(new THREE.TorusGeometry(1.16, 0.035, 10, 36), ironMat);
    innerRing.position.set(0, 10.45, sgn * 2.41);
    towerGroup.add(innerRing);

    // 12 physical 3D dark-iron hour markers
    for (let h = 0; h < 12; h++) {
      const a = (h / 12) * Math.PI * 2;
      const isMajor = h % 3 === 0;
      const tick = new THREE.Mesh(
        new THREE.BoxGeometry(isMajor ? 0.095 : 0.055, isMajor ? 0.30 : 0.20, 0.06),
        ironMat
      );
      const rTick = 1.32;
      tick.position.set(Math.sin(a) * rTick, 10.45 + Math.cos(a) * rTick, sgn * 2.42);
      tick.rotation.z = -a;
      towerGroup.add(tick);
    }

    // Physical 3D iron clock hands (11:50 winter midnight) — always razor sharp against glowing dial!
    const hourHand = new THREE.Mesh(new THREE.BoxGeometry(0.11, 0.92, 0.06), ironMat);
    hourHand.position.set(-0.14 * sgn, 10.45 + 0.34, sgn * 2.45);
    hourHand.rotation.z = 0.36 * sgn;
    towerGroup.add(hourHand);

    const minHand = new THREE.Mesh(new THREE.BoxGeometry(0.075, 1.30, 0.06), ironMat);
    minHand.position.set(-0.34 * sgn, 10.45 + 0.42, sgn * 2.47);
    minHand.rotation.z = 0.72 * sgn;
    towerGroup.add(minHand);

    const boss = new THREE.Mesh(new THREE.SphereGeometry(0.13, 12, 10), ironMat);
    boss.position.set(0, 10.45, sgn * 2.46);
    towerGroup.add(boss);
  }

  // Upper Open Belfry Gallery (y = 14.0 .. 17.6): 8 octagonal columns + suspended bronze bell
  const belfryFloor = new THREE.Mesh(new THREE.CylinderGeometry(2.65, 2.85, 0.36, 8), trimStoneMat);
  belfryFloor.position.set(0, 14.15, 0);
  towerGroup.add(belfryFloor);
  for (let i = 0; i < 8; i++) {
    const a = (i / 8) * Math.PI * 2 + Math.PI / 8;
    const col = new THREE.Mesh(new THREE.CylinderGeometry(0.18, 0.21, 3.25, 12), trimStoneMat);
    col.position.set(Math.cos(a) * 2.15, 15.95, Math.sin(a) * 2.15);
    towerGroup.add(col);
  }
  // Lathed cathedral bronze bell inside belfry
  const bellPts = [
    new THREE.Vector2(0.0, 0.0),
    new THREE.Vector2(0.82, 0.0),
    new THREE.Vector2(0.68, 0.22),
    new THREE.Vector2(0.50, 0.65),
    new THREE.Vector2(0.42, 1.15),
    new THREE.Vector2(0.16, 1.38),
    new THREE.Vector2(0.0, 1.42),
  ];
  const bell = new THREE.Mesh(new THREE.LatheGeometry(bellPts, 28), bronzeMat);
  bell.position.set(0, 15.1, 0);
  towerGroup.add(bell);

  // Belfry cornice & 12-sided ribbed verdigris copper spire (y = 17.6 .. 24.4)
  const belfryRoofRing = new THREE.Mesh(new THREE.CylinderGeometry(2.95, 2.75, 0.40, 8), trimStoneMat);
  belfryRoofRing.position.set(0, 17.75, 0);
  towerGroup.add(belfryRoofRing);

  const spire = new THREE.Mesh(new THREE.ConeGeometry(2.68, 6.2, 12), verdigrisCopperMat);
  spire.position.set(0, 21.05, 0);
  towerGroup.add(spire);

  // Subtle snow collar & spire finial
  const spireSnow = new THREE.Mesh(new THREE.TorusGeometry(2.62, 0.22, 10, 24), roofSnowMat);
  spireSnow.rotation.x = Math.PI * 0.5;
  spireSnow.position.set(0, 18.02, 0);
  towerGroup.add(spireSnow);

  const finialPole = new THREE.Mesh(new THREE.CylinderGeometry(0.04, 0.07, 1.35, 10), bronzeMat);
  finialPole.position.set(0, 24.55, 0);
  towerGroup.add(finialPole);
  const finialOrb = new THREE.Mesh(new THREE.SphereGeometry(0.20, 16, 12), bronzeMat);
  finialOrb.position.set(0, 24.25, 0);
  towerGroup.add(finialOrb);

  ctx.add(towerGroup);
  ctx.addAnchor("clock_tower_arch", [0, 3.4, towerZ]);

  // 4. Centerpiece: Frozen Mirror Ice Pool & Carved Crystal Fountain at (0, 0, 1.8)
  const fountainZ = 1.8;
  const fGroup = new THREE.Group();
  fGroup.position.set(0, 0, fountainZ);

  // Outer carved octagonal stone curb + snow rim
  const rimRing = new THREE.Mesh(new THREE.TorusGeometry(4.65, 0.34, 14, 36), trimStoneMat);
  rimRing.rotation.x = Math.PI * 0.5;
  rimRing.position.y = 0.28;
  fGroup.add(rimRing);

  const rimSnow = new THREE.Mesh(new THREE.TorusGeometry(4.68, 0.18, 10, 36), roofSnowMat);
  rimSnow.rotation.x = Math.PI * 0.5;
  rimSnow.position.y = 0.56;
  fGroup.add(rimSnow);

  // Frozen mirror ice surface
  const iceDisc = new THREE.Mesh(new THREE.CylinderGeometry(4.52, 4.52, 0.08, 48), frozenIcePoolMat);
  iceDisc.position.y = 0.26;
  fGroup.add(iceDisc);

  // Carved 3-tier lathed stone fountain pedestal & basins
  const fountainProfile = [
    new THREE.Vector2(0.0, 0.25),
    new THREE.Vector2(1.45, 0.25),
    new THREE.Vector2(1.25, 0.55),
    new THREE.Vector2(0.55, 0.85),
    new THREE.Vector2(0.45, 1.35),
    new THREE.Vector2(1.55, 1.68),
    new THREE.Vector2(1.62, 1.86),
    new THREE.Vector2(1.32, 1.86),
    new THREE.Vector2(0.38, 1.65),
    new THREE.Vector2(0.34, 2.38),
    new THREE.Vector2(0.95, 2.66),
    new THREE.Vector2(1.02, 2.80),
    new THREE.Vector2(0.78, 2.80),
    new THREE.Vector2(0.24, 2.62),
    new THREE.Vector2(0.20, 3.18),
    new THREE.Vector2(0.0, 3.25),
  ];
  const fountainBody = new THREE.Mesh(new THREE.LatheGeometry(fountainProfile, 40), trimStoneMat);
  fGroup.add(fountainBody);

  // Faceted refractive crystal spire & hanging icicles (true Snell refraction in M4 PathTrace!)
  const crystalCore = new THREE.Mesh(new THREE.OctahedronGeometry(0.46, 1), crystalIceMat);
  crystalCore.scale.set(0.72, 1.95, 0.72);
  crystalCore.position.y = 3.92;
  fGroup.add(crystalCore);

  // Two rings of hanging crystal icicles from upper & mid fountain basins
  for (let i = 0; i < 14; i++) {
    const a = (i / 14) * Math.PI * 2;
    const len = 0.42 + (i % 3) * 0.16;
    const icicle = new THREE.Mesh(new THREE.ConeGeometry(0.068, len, 6), crystalIceMat);
    icicle.rotation.x = Math.PI;
    icicle.position.set(Math.cos(a) * 1.46, 1.72 - len * 0.48, Math.sin(a) * 1.46);
    fGroup.add(icicle);
  }
  for (let i = 0; i < 10; i++) {
    const a = (i / 10) * Math.PI * 2 + 0.18;
    const len = 0.34 + (i % 2) * 0.14;
    const icicle = new THREE.Mesh(new THREE.ConeGeometry(0.052, len, 6), crystalIceMat);
    icicle.rotation.x = Math.PI;
    icicle.position.set(Math.cos(a) * 0.90, 2.68 - len * 0.46, Math.sin(a) * 0.90);
    fGroup.add(icicle);
  }

  ctx.add(fGroup);
  ctx.addAnchor("ice_fountain", [0, 2.1, fountainZ]);

  // 5. Six Plaza Half-Timbered Houses (Left & Right Avenue) + Four Inner-Town Houses Beyond Arch!
  const houseSpecs = [
    // Left side of main square
    { x: -11.4, z: 7.2, rotY: Math.PI * 0.46, w: 6.4, d: 5.4, h: 6.2, rh: 3.3, mat: warmPlasterMat, smoke: true },
    { x: -11.8, z: -0.8, rotY: Math.PI * 0.50, w: 6.8, d: 5.6, h: 6.8, rh: 3.5, mat: redBrickMat, smoke: true },
    { x: -10.8, z: -8.6, rotY: Math.PI * 0.56, w: 6.0, d: 5.2, h: 5.9, rh: 3.1, mat: warmPlasterMat, smoke: false },
    // Right side of main square
    { x: 11.4, z: 7.4, rotY: -Math.PI * 0.46, w: 6.4, d: 5.4, h: 6.4, rh: 3.4, mat: redBrickMat, smoke: true },
    { x: 11.8, z: -0.6, rotY: -Math.PI * 0.50, w: 6.8, d: 5.6, h: 6.1, rh: 3.2, mat: warmPlasterMat, smoke: true },
    { x: 10.8, z: -8.4, rotY: -Math.PI * 0.56, w: 6.0, d: 5.2, h: 6.5, rh: 3.3, mat: redBrickMat, smoke: false },
    // Inner town visible THROUGH the Gothic arch & explored during the 16s long take!
    { x: -6.8, z: -22.5, rotY: Math.PI * 0.45, w: 5.8, d: 5.0, h: 5.8, rh: 3.0, mat: redBrickMat, smoke: true },
    { x: 6.8, z: -22.8, rotY: -Math.PI * 0.45, w: 6.0, d: 5.0, h: 6.1, rh: 3.1, mat: warmPlasterMat, smoke: true },
    { x: 0.2, z: -32.0, rotY: 0.05, w: 7.4, d: 5.6, h: 6.8, rh: 3.6, mat: redBrickMat, smoke: true },
  ];

  houseSpecs.forEach((hs, idx) => {
    const built = buildHalfTimberHouse({
      width: hs.w,
      depth: hs.d,
      wallHeight: hs.h,
      roofHeight: hs.rh,
      floors: 2,
      windowsPerFloor: 3,
      seed: 300 + idx * 37,
      wallMat: hs.mat,
      plinthMat: towerStoneMat,
      timberMat: walnutMat,
      roofMat: slateRoofMat,
      snowMat: roofSnowMat,
      glassMat: warmWindowMat,
      chimneyMat: redBrickMat,
    });
    built.group.position.set(hs.x, 0, hs.z);
    built.group.rotation.y = hs.rotY;
    placeOnGround(built.group, 0);
    ctx.add(built.group);

    // Transform chimney top into world space and attach gentle billowing chimney Smoke VFX!
    if (hs.smoke) {
      built.group.updateMatrixWorld(true);
      const tip = new THREE.Vector3(...built.chimneyTopLocal).applyMatrix4(built.group.matrixWorld);
      ctx.addVfx({
        kind: "smoke",
        pos: [tip.x, tip.y, tip.z],
        emit_radius: 0.28,
        rise_height: 6.2,
        rise_speed: 0.72,
        spread: 2.1,
        wind: [0.55, 0.0, 0.18],
        color: [0.76, 0.80, 0.88],
        opacity: 0.28,
        particle_size: 1.05,
        count: 54,
      });
    }
  });

  // 6. Ten Ornate Cast-Iron Streetlamps Along the Square & Inner-Town Avenue + Real Point Lights
  const lampPositions = [
    [-5.8, 10.6], [5.8, 10.6],
    [-6.6, 4.6],  [6.6, 4.6],
    [-6.4, -3.2], [6.4, -3.2],
    [-5.0, -9.2], [5.0, -9.2],
    [-3.6, -18.5], [3.6, -18.5],
  ];
  lampPositions.forEach(([lx, lz]) => {
    const lamp = buildStreetLamp({
      height: 4.1,
      ironMat,
      glassMat: lanternGlassMat,
      snowMat: roofSnowMat,
    });
    lamp.position.set(lx, 0, lz);
    placeOnGround(lamp, 0.06);
    ctx.add(lamp);

    ctx.addLight({
      type: "point",
      pos: [lx, 3.85, lz],
      color: [1.0, 0.72, 0.36],
      intensity: 34.0,
      range: 15.0,
      flicker: 0.04,
    });
  });

  // Four Snow-Dusted Walnut Park Benches around the plaza
  const benchSpecs = [
    { x: -6.2, z: 1.8, ry: Math.PI * 0.5 },
    { x: 6.2, z: 1.8, ry: -Math.PI * 0.5 },
    { x: -3.2, z: 7.4, ry: Math.PI * 0.86 },
    { x: 3.2, z: 7.4, ry: -Math.PI * 0.86 },
  ];
  benchSpecs.forEach((b) => {
    const bg = new THREE.Group();
    const seat = new THREE.Mesh(new THREE.BoxGeometry(1.75, 0.09, 0.52), walnutMat);
    seat.position.y = 0.46;
    bg.add(seat);
    const back = new THREE.Mesh(new THREE.BoxGeometry(1.75, 0.46, 0.08), walnutMat);
    back.position.set(0, 0.78, -0.22);
    back.rotation.x = -0.14;
    bg.add(back);
    const snowSeat = new THREE.Mesh(new THREE.BoxGeometry(1.66, 0.06, 0.42), roofSnowMat);
    snowSeat.position.set(0, 0.53, 0.02);
    bg.add(snowSeat);
    for (const sx of [-0.72, 0.72]) {
      const leg = new THREE.Mesh(new THREE.BoxGeometry(0.10, 0.46, 0.46), ironMat);
      leg.position.set(sx, 0.23, 0);
      bg.add(leg);
    }
    bg.position.set(b.x, 0, b.z);
    bg.rotation.y = b.ry;
    placeOnGround(bg, 0.08);
    ctx.add(bg);
  });

  // 7. Eighteen Organic Branching Snow-Laden Nordic Spruce Trees
  const spruceSpots = [
    [-7.6, 12.2, 6.4, 1.75], [7.8, 12.0, 6.8, 1.80],
    [-8.4, 3.6, 5.2, 1.45],  [8.4, 3.4, 5.5, 1.50],
    [-7.6, -5.2, 6.2, 1.65], [7.6, -5.0, 6.0, 1.60],
    [-6.6, -13.2, 7.6, 2.05], [6.6, -13.2, 7.4, 2.00],
    [-12.2, -16.0, 8.2, 2.15], [12.2, -16.0, 8.5, 2.20],
    [-5.8, -27.2, 6.8, 1.80], [5.8, -27.5, 7.2, 1.85],
    [-15.5, 14.0, 8.8, 2.3], [15.5, 14.0, 8.4, 2.2],
    [-17.2, -4.5, 9.2, 2.4], [17.2, -4.5, 9.0, 2.35],
    [-11.0, -34.0, 9.6, 2.45], [11.0, -34.0, 9.4, 2.40],
  ];
  spruceSpots.forEach(([tx, tz, th, tr], i) => {
    const tree = buildNordicSpruce({
      height: th,
      baseRadius: tr,
      tiers: 9,
      seed: 900 + i * 71,
      barkMat,
      needleMat: pineMat,
      snowMat: roofSnowMat,
    });
    tree.position.set(tx, 0, tz);
    placeOnGround(tree, 0);
    ctx.add(tree);
  });

  // 8. Hero Lights (Moonlight Directional + Arch Lantern + Crystal Fountain Accent + Inner Town Warmth)
  ctx.addLight({
    type: "directional",
    direction: [-0.42, -0.78, -0.45],
    color: [0.64, 0.78, 1.0],
    intensity: 2.35,
    cast_shadow: true,
  });
  ctx.addLight({
    type: "point",
    pos: [0.0, 3.4, towerZ],
    color: [1.0, 0.72, 0.34],
    intensity: 52.0,
    range: 16.0,
    flicker: 0.05,
  });
  ctx.addLight({
    type: "point",
    pos: [1.4, 3.8, fountainZ + 1.4],
    color: [0.58, 0.86, 1.0],
    intensity: 14.0,
    range: 10.0,
    flicker: 0.0,
  });
  ctx.addLight({
    type: "point",
    pos: [0.0, 4.2, -25.0],
    color: [1.0, 0.70, 0.36],
    intensity: 65.0,
    range: 22.0,
    flicker: 0.03,
  });

  // 9. Unified 3D Venue VFX (Snowfall + Fountain Mist + Plaza Ground Mist + Warm Embers + Dust Motes)
  ctx.addVfx({
    kind: "snowfall",
    density: 0.95,
    size: 0.048,
    wind: [0.85, -1.55, 0.32],
    turbulence: 1.15,
    color: [0.92, 0.96, 1.0],
    volume_radius: 24.0,
  });
  ctx.addVfx({
    kind: "ground_mist",
    height: 0.28,
    thickness: 0.52,
    radius: 10.2,
    center: [0.0, 0.0, fountainZ],
    color: [0.60, 0.76, 0.94],
    opacity: 0.075,
    drift_speed: 0.38,
  });
  ctx.addVfx({
    kind: "embers",
    pos: [0.0, 1.0, fountainZ],
    spread_radius: 6.2,
    height: 4.2,
    rise_speed: 0.22,
    color: [1.0, 0.74, 0.32],
    intensity: 5.5,
    size: 0.052,
    count: 95,
    pulse_speed: 2.0,
  });
  ctx.addVfx({
    kind: "dust_motes",
    density: 0.55,
    color: [0.85, 0.92, 1.0],
    intensity: 1.6,
    size: 0.028,
    volume_radius: 14.0,
  });
}
