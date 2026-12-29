// M11 Acceptance Showcase — Neutral Daylight Six-Material Layered Surface & Decal Parity
// Evaluates: Concrete, Aged Wood, Painted/Rusted Metal, Glass, Fabric, Wet Asphalt + Alpha-Cutout Decals
// across Near / Mid / Far cameras with ZERO cinematic filter crutches.

export default function buildScene(ctx) {
  const { THREE, rng, geo, arch, engineMaterial, makeDataTexture, add } = ctx;

  // =========================================================================
  // 1. Layered Materials (6 Required Physical Classes + 3 Alpha-Cutout Decals)
  // =========================================================================
  const concreteWallMat = engineMaterial({
    name: "m11_concrete_wall",
    procedural: "weathered_concrete",
    color: [0.84, 0.82, 0.78],
    uvScale: 0.42,
    surfacePreset: "aged_concrete",
    layers: {
      macroScale: 0.30,
      macroAlbedoVar: 0.16,
      macroRoughnessVar: 0.16,
      wearStrength: 0.42,
      wearColor: [0.64, 0.62, 0.58],
      dirtStrength: 0.68,
      dirtColor: [0.09, 0.085, 0.075],
      wallFootHeight: 1.15,
      wallFootStrength: 0.82,
      cavityDirtStrength: 0.68,
      wetness: 0.22,
      porosity: 0.90,
    },
  });

  const concreteTrimMat = engineMaterial({
    name: "m11_concrete_trim",
    procedural: "weathered_concrete",
    color: [0.74, 0.72, 0.69],
    uvScale: 0.55,
    surfacePreset: "aged_concrete",
    layers: {
      wearStrength: 0.52,
      wearColor: [0.68, 0.66, 0.62],
      dirtStrength: 0.55,
      wallFootHeight: 0.85,
      wallFootStrength: 0.65,
      cavityDirtStrength: 0.65,
    },
  });

  const agedWoodMat = engineMaterial({
    name: "m11_aged_wood",
    procedural: "dark_walnut_wood",
    color: [0.95, 0.90, 0.84],
    uvScale: 0.85,
    surfacePreset: "weathered_wood",
    layers: {
      macroScale: 0.45,
      macroAlbedoVar: 0.15,
      wearStrength: 0.58,
      wearEdgeBias: 0.86,
      wearColor: [0.54, 0.40, 0.25],
      wearRoughness: 0.64,
      dirtStrength: 0.48,
      dustUpStrength: 0.32,
      cavityDirtStrength: 0.58,
      wallFootHeight: 0.55,
      wallFootStrength: 0.42,
    },
  });

  const paintedMetalMat = engineMaterial({
    name: "m11_painted_rusted_metal",
    procedural: "painted_cast_iron",
    color: [0.16, 0.34, 0.42],
    uvScale: 1.4,
    surfacePreset: "painted_rusted_metal",
    layers: {
      macroScale: 0.55,
      macroAlbedoVar: 0.12,
      macroRoughnessVar: 0.18,
      microScale: 20.0,
      microNormalStrength: 0.055,
      wearStrength: 0.78,
      wearEdgeBias: 0.90,
      wearColor: [0.70, 0.72, 0.75],
      wearRoughness: 0.22,
      wearMetallic: 0.94,
      dirtStrength: 0.66,
      dirtColor: [0.28, 0.10, 0.035],
      dirtRoughness: 0.90,
      dustUpStrength: 0.26,
      wallFootHeight: 0.65,
      wallFootStrength: 0.52,
      cavityDirtStrength: 0.80,
    },
  });

  const darkSteelMat = engineMaterial({
    name: "m11_dark_steel",
    procedural: "brushed_metal",
    color: [0.36, 0.38, 0.40],
    uvScale: 1.8,
    surfacePreset: "painted_rusted_metal",
    layers: {
      wearStrength: 0.45,
      wearColor: [0.75, 0.76, 0.78],
      wearRoughness: 0.20,
      wearMetallic: 0.95,
      dirtStrength: 0.45,
      dirtColor: [0.20, 0.09, 0.04],
      cavityDirtStrength: 0.60,
    },
  });

  const glassMat = engineMaterial({
    name: "m11_arch_glass",
    shadingModel: "clearcoat_glass",
    color: [0.84, 0.93, 0.94],
    roughness: 0.04,
    metallic: 0.0,
    ior: 1.52,
    transmission: 0.92,
    absorptionDistance: 0.55,
    surfacePreset: "architectural_glass",
    layers: {
      dirtStrength: 0.28,
      dirtRoughness: 0.38,
      cavityDirtStrength: 0.42,
    },
  });

  const canvasFabricMat = engineMaterial({
    name: "m11_tactile_fabric",
    procedural: "tactile_fabric",
    color: [0.58, 0.28, 0.18],
    uvScale: 2.2,
    surfacePreset: "tactile_fabric",
    layers: {
      macroScale: 0.52,
      macroAlbedoVar: 0.14,
      microScale: 30.0,
      microNormalStrength: 0.095,
      wearStrength: 0.34,
      wearColor: [0.74, 0.52, 0.42],
      wearRoughness: 0.92,
      dirtStrength: 0.48,
      dirtColor: [0.12, 0.10, 0.085],
      cavityDirtStrength: 0.65,
      dustUpStrength: 0.24,
    },
    doubleSided: true,
  });

  const linenTarpMat = engineMaterial({
    name: "m11_draped_linen",
    procedural: "woven_linen",
    color: [0.76, 0.72, 0.64],
    uvScale: 2.6,
    surfacePreset: "tactile_fabric",
    layers: {
      macroScale: 0.60,
      macroAlbedoVar: 0.14,
      microScale: 32.0,
      microNormalStrength: 0.09,
      wearStrength: 0.25,
      wearColor: [0.85, 0.82, 0.76],
      dirtStrength: 0.54,
      dirtColor: [0.14, 0.12, 0.095],
      cavityDirtStrength: 0.74,
      wallFootHeight: 0.40,
      wallFootStrength: 0.55,
    },
    doubleSided: true,
  });

  const wetAsphaltMat = engineMaterial({
    name: "m11_wet_asphalt",
    procedural: "wet_asphalt",
    color: [0.82, 0.84, 0.86],
    uvScale: 0.36,
    surfacePreset: "wet_asphalt_road",
    layers: {
      macroScale: 0.22,
      macroAlbedoVar: 0.16,
      macroRoughnessVar: 0.18,
      microScale: 22.0,
      microNormalStrength: 0.07,
      microFadeDistance: 16.0,
      wetness: 0.76,
      puddleStrength: 0.88,
      puddleLevel: 0.55,
      porosity: 0.94,
    },
  });

  const curbGraniteMat = engineMaterial({
    name: "m11_granite_curb",
    procedural: "granite_paver",
    color: [0.78, 0.77, 0.74],
    uvScale: 0.85,
    surfacePreset: "aged_concrete",
    layers: {
      wearStrength: 0.44,
      wearColor: [0.68, 0.67, 0.64],
      dirtStrength: 0.52,
      wallFootHeight: 0.25,
      wallFootStrength: 0.68,
      wetness: 0.45,
      puddleStrength: 0.15,
      porosity: 0.85,
    },
  });

  const interiorDarkMat = engineMaterial({
    name: "m11_room_interior",
    procedural: "cracked_plaster",
    color: [0.34, 0.32, 0.29],
    uvScale: 0.5,
    surfacePreset: "aged_concrete",
    layers: { dirtStrength: 0.35, wallFootHeight: 0.7, wallFootStrength: 0.4 },
  });

  // Procedural Alpha-Cutout Decal Textures (Road Crosswalk / Wall Cracks / Industrial Sticker)
  const crosswalkTex = makeDataTexture(
    512,
    512,
    (_x, _y, u, v) => {
      // 4 painted thermoplastic crosswalk bars with realistic tire-scuff chipping!
      const stripePos = (u * 4.0) % 1.0;
      const inBar = stripePos > 0.16 && stripePos < 0.84 && v > 0.08 && v < 0.92;
      const scuff = rng.fbm2(u * 14.0 + 3.1, v * 14.0 + 7.4, 4);
      const edgeWear = Math.min(Math.abs(stripePos - 0.16), Math.abs(0.84 - stripePos)) * 9.0;
      const chipMask = inBar && scuff > 0.30 - Math.min(edgeWear, 0.18);
      if (!chipMask) return [210, 208, 200, 0];
      const shade = Math.round((0.76 + scuff * 0.18) * 255);
      return [shade, Math.round(shade * 0.98), Math.round(shade * 0.93), 255];
    },
    { srgb: true }
  );
  const crosswalkDecalMat = engineMaterial({
    name: "m11_decal_crosswalk",
    map: crosswalkTex,
    color: [0.92, 0.90, 0.84],
    roughness: 0.52,
    metallic: 0.0,
    alphaCutoff: 0.45,
    surfacePreset: "wet_asphalt_road",
    layers: {
      wetness: 0.58,
      puddleStrength: 0.55,
      puddleLevel: 0.54,
      porosity: 0.55,
    },
  });

  const crackTex = makeDataTexture(
    512,
    512,
    (_x, _y, u, v) => {
      // Branching jagged structural plaster crack + water seepage halo
      const n1 = rng.fbm2(u * 8.0 + 1.3, v * 8.0 + 2.7, 4);
      const n2 = rng.fbm2(u * 18.0 + 5.1, v * 18.0 + 9.2, 3);
      const mainLine = Math.abs((u - 0.48) + (n1 - 0.5) * 0.28 + (n2 - 0.5) * 0.05);
      const branchLine = Math.abs((u - 0.48) - (v - 0.42) * 0.65 + (n1 - 0.5) * 0.18);
      const inVert = v > 0.08 && v < 0.92;
      const inBranch = v > 0.36 && v < 0.78 && u > 0.45;
      const d = Math.min(inVert ? mainLine : 1.0, inBranch ? branchLine : 1.0);
      const fadeEnd = Math.sin(Math.max(0, Math.min(1, (v - 0.08) / 0.84)) * Math.PI);
      const crack = d < 0.013 * (0.4 + 0.8 * fadeEnd);
      const chip = d < 0.028 * fadeEnd && n2 > 0.52;
      if (!crack && !chip) return [40, 38, 35, 0];
      if (crack) return [24, 22, 20, 255];
      return [92, 86, 78, 235];
    },
    { srgb: true }
  );
  const crackDecalMat = engineMaterial({
    name: "m11_decal_wall_crack",
    map: crackTex,
    color: [0.85, 0.83, 0.80],
    roughness: 0.92,
    metallic: 0.0,
    alphaCutoff: 0.45,
  });

  const hazardTex = makeDataTexture(
    256,
    256,
    (_x, _y, u, v) => {
      // High-voltage yellow/black diamond warning decal with peeled corner & grime
      const dx = Math.abs(u - 0.5);
      const dy = Math.abs(v - 0.5);
      const inRect = dx < 0.42 && dy < 0.32;
      const peel = u > 0.84 && v < 0.28;
      if (!inRect || peel) return [220, 175, 30, 0];
      const border = dx > 0.36 || dy > 0.26;
      const stripe = ((u * 8.0 + v * 8.0) % 1.0) < 0.45 && dy > 0.16;
      const grime = rng.fbm2(u * 10.0, v * 10.0, 3);
      if (border || stripe) {
        const k = Math.round((0.08 + grime * 0.08) * 255);
        return [k, k, k, 255];
      }
      // Central lightning/triangle emblem
      const inTri = dy < 0.12 && dx < (0.14 - (v - 0.38) * 0.55) && v > 0.36 && v < 0.62;
      if (inTri && Math.abs(u - 0.5) < 0.025) return [26, 24, 22, 255];
      const g = 0.78 + grime * 0.18;
      return [Math.round(230 * g), Math.round(176 * g), Math.round(32 * g), 255];
    },
    { srgb: true }
  );
  const hazardDecalMat = engineMaterial({
    name: "m11_decal_hazard",
    map: hazardTex,
    color: [1.0, 1.0, 1.0],
    roughness: 0.42,
    metallic: 0.0,
    alphaCutoff: 0.5,
  });

  // =========================================================================
  // 2. Wet Asphalt Street (28m long for near/mid/far anti-tiling & shimmer QA)
  // =========================================================================
  const roadGeo = geo.createRoundedBox(28.0, 0.14, 7.6, {
    radius: 0.015,
    chamfer: true,
    uvPerMeter: 0.45,
    lod: "mid",
  });
  roadGeo.translate(6.0, -0.07, 2.2);
  add(new THREE.Mesh(roadGeo, wetAsphaltMat));

  // Raised sidewalk along the concrete facade
  const sidewalkGeo = geo.createRoundedBox(28.0, 0.16, 3.6, {
    radius: 0.012,
    chamfer: true,
    uvPerMeter: 0.55,
    lod: "near",
  });
  sidewalkGeo.translate(6.0, 0.08, -3.4);
  add(new THREE.Mesh(sidewalkGeo, concreteTrimMat));

  // Granite curb segments separating sidewalk & wet asphalt
  const curbRun = arch.buildCurbSegmentRun({
    points: [
      [-8.0, 0.0, -1.62],
      [20.0, 0.0, -1.62],
    ],
    segmentLength: 1.0,
    curbHeight: 0.16,
    curbWidth: 0.18,
    jointGap: 0.012,
    stoneMat: curbGraniteMat,
    gutterMat: wetAsphaltMat,
    lod: "near",
  });
  add(curbRun);

  // Manhole cover embedded in wet asphalt
  const manhole = arch.buildManholeCover({
    radius: 0.38,
    frameMat: curbGraniteMat,
    lidMat: darkSteelMat,
    lod: "near",
  });
  manhole.position.set(2.4, 0.0, 0.45);
  add(manhole);

  // Alpha-Cutout Crosswalk Road Markings Decals hugging the wet asphalt
  for (let i = 0; i < 3; i++) {
    const cw = geo.createDecalPatch({
      width: 3.0,
      height: 1.8,
      offset: 0.006,
      x: -1.8 + i * 7.2,
      y: 0.0,
      z: 0.65,
      plane: "xz",
      mat: crosswalkDecalMat,
      name: `crosswalk_decal_${i}`,
    });
    add(cw);
  }

  // =========================================================================
  // 3. Concrete Architectural Facade + Recessed Window & Door + Pilasters
  // =========================================================================
  const wallResult = arch.buildThickWallWithOpenings({
    width: 14.0,
    height: 4.8,
    thickness: 0.42,
    openings: [
      { x: -2.4, y: 1.28, w: 2.1, h: 1.55 },
      { x: 1.5, y: 0.02, w: 1.18, h: 2.30 },
    ],
    wallMat: concreteWallMat,
    trimMat: concreteTrimMat,
    uvPerMeter: 0.45,
    lod: "near",
  });
  // Paint rain-shelter mask under the awning zone (x in [-4.0 .. -0.6], y < 2.95)
  wallResult.traverse((o) => {
    if (o.isMesh && o.geometry) {
      geo.paintSurfaceMask(o.geometry, (x, y) => {
        const sheltered = x > -3.9 && x < -0.9 && y < 2.95;
        return sheltered ? 0.15 : 1.0;
      });
    }
  });
  wallResult.position.set(0.5, 0.16, -4.7);
  add(wallResult);

  // Dark room backing behind window & door openings so glass refraction has real depth
  const roomBackGeo = new THREE.BoxGeometry(8.5, 4.4, 2.2);
  const roomBack = new THREE.Mesh(roomBackGeo, interiorDarkMat);
  roomBack.position.set(-0.5, 2.36, -6.05);
  add(roomBack);

  // Chamfered concrete pilasters + cornice ledge along the facade (strong convex edge wear + concave joints)
  for (const px of [-6.2, -0.35, 3.6, 7.2]) {
    const pilasterGeo = geo.createRoundedBox(0.46, 4.8, 0.28, {
      radius: 0.025,
      segments: 3,
      uvPerMeter: 0.5,
      lod: "near",
    });
    const pilaster = new THREE.Mesh(pilasterGeo, concreteTrimMat);
    pilaster.position.set(px, 2.56, -4.42);
    add(pilaster);
  }
  const corniceGeo = geo.createRoundedBox(14.6, 0.24, 0.68, {
    radius: 0.022,
    segments: 3,
    uvPerMeter: 0.5,
    lod: "near",
  });
  const cornice = new THREE.Mesh(corniceGeo, concreteTrimMat);
  cornice.position.set(0.5, 5.02, -4.55);
  add(cornice);

  // Extended distant concrete warehouse wall along +X to test mid/far anti-tiling
  const farWallGeo = geo.createRoundedBox(13.0, 4.4, 0.42, {
    radius: 0.02,
    chamfer: true,
    uvPerMeter: 0.45,
    lod: "mid",
  });
  const farWall = new THREE.Mesh(farWallGeo, concreteWallMat);
  farWall.position.set(14.0, 2.36, -4.7);
  add(farWall);

  // Alpha-Cutout Wall Crack Decal mounted flush on the front concrete facade (+Z face at z = -4.49)
  const wallCrack = geo.createDecalPatch({
    width: 1.25,
    height: 1.85,
    offset: 0.008,
    x: 4.85,
    y: 1.55,
    z: -4.49,
    plane: "xy",
    mat: crackDecalMat,
    name: "wall_crack_decal",
  });
  add(wallCrack);

  // =========================================================================
  // 4. Glass Window + Aged Timber Door + Canvas Canopy
  // =========================================================================
  const archWindow = arch.buildArchitecturalWindow({
    width: 2.1,
    height: 1.55,
    wallThickness: 0.42,
    panesX: 2,
    panesY: 2,
    frameMat: darkSteelMat,
    sillMat: concreteTrimMat,
    glassMat,
    lod: "near",
  });
  archWindow.position.set(-1.9, 0.16 + 1.28 + 1.55 * 0.5, -4.7);
  add(archWindow);

  const archDoor = arch.buildArchitecturalDoor({
    width: 1.18,
    height: 2.30,
    wallThickness: 0.42,
    withGlassUpper: true,
    frameMat: darkSteelMat,
    doorMat: agedWoodMat,
    hardwareMat: darkSteelMat,
    glassMat,
    lod: "near",
  });
  // buildArchitecturalDoor origin is at threshold bottom (y = 0)
  archDoor.position.set(2.0, 0.16 + 0.02, -4.7);
  add(archDoor);

  const canopy = arch.buildCanopy({
    width: 3.1,
    depth: 1.35,
    slopeDeg: 14,
    corrugated: false,
    frameMat: darkSteelMat,
    roofMat: canvasFabricMat,
    lod: "near",
  });
  canopy.position.set(-1.9, 3.35, -4.48);
  add(canopy);

  // =========================================================================
  // 5. Foreground Hero Material Showcase Stations (Sidewalk z = -2.7 .. -2.1)
  // =========================================================================

  // Station A: Painted & Rusted Panelized Steel Electrical Cabinet + Hazard Sticker Decal
  const cabinetGroup = new THREE.Group();
  const cabBody = new THREE.Mesh(
    geo.createRoundedBox(1.05, 1.48, 0.56, { radius: 0.022, segments: 3, uvPerMeter: 1.2, lod: "near" }),
    paintedMetalMat
  );
  cabBody.position.y = 0.78;
  cabinetGroup.add(cabBody);

  // Recessed panelized front doors with physical groove gaps & chamfered edges (triggers concave rust & convex steel wear!)
  const doorPanels = new THREE.Mesh(
    geo.createPanelizedSurface({
      width: 0.94,
      height: 1.32,
      depth: 0.032,
      cols: 2,
      rows: 2,
      gap: 0.016,
      bevel: 0.008,
      uvPerMeter: 1.4,
      lod: "near",
    }),
    paintedMetalMat
  );
  doorPanels.position.set(0, 0.79, 0.285);
  cabinetGroup.add(doorPanels);

  // Steel plinth base + corner hex bolts
  const cabPlinth = new THREE.Mesh(
    geo.createRoundedBox(1.10, 0.08, 0.62, { radius: 0.012, segments: 2, uvPerMeter: 1.4, lod: "near" }),
    darkSteelMat
  );
  cabPlinth.position.y = 0.04;
  cabinetGroup.add(cabPlinth);

  const boltGeo = geo.createFastener({ kind: "hex_bolt", radius: 0.012, height: 0.010, lod: "near" });
  if (boltGeo) {
    boltGeo.rotateX(Math.PI * 0.5);
    for (const bx of [-0.46, 0.46]) {
      for (const by of [0.18, 1.40]) {
        const bolt = new THREE.Mesh(boltGeo, darkSteelMat);
        bolt.position.set(bx, by, 0.302);
        cabinetGroup.add(bolt);
      }
    }
  }
  cabinetGroup.position.set(-0.45, 0.16, -2.55);
  add(cabinetGroup);

  // Alpha-Cutout Hazard Warning Sticker Decal on the front of the steel cabinet
  const hazardDecal = geo.createDecalPatch({
    width: 0.28,
    height: 0.24,
    offset: 0.005,
    x: -0.22,
    y: 1.15,
    z: -2.55 + 0.302,
    plane: "xy",
    mat: hazardDecalMat,
    name: "cabinet_hazard_decal",
  });
  add(hazardDecal);

  // AC Outdoor Unit mounted on wall nearby (extra painted metal + louver cavities)
  const acUnit = arch.buildAcOutdoorUnit({
    bodyMat: paintedMetalMat,
    darkMat: darkSteelMat,
    lod: "near",
  });
  acUnit.position.set(4.1, 0.58, -4.15);
  add(acUnit);

  // Station B: Aged Hardwood Workbench (Upgraded Straight-Grain Planks) + Thick Chamfered Glass Block
  const benchGroup = new THREE.Group();
  const topSlab = new THREE.Mesh(
    geo.createRoundedBox(1.55, 0.09, 0.72, { radius: 0.018, segments: 3, uvPerMeter: 0.9, lod: "near" }),
    agedWoodMat
  );
  topSlab.position.y = 0.78;
  benchGroup.add(topSlab);

  const apron = new THREE.Mesh(
    geo.createRoundedBox(1.36, 0.11, 0.56, { radius: 0.01, segments: 2, uvPerMeter: 0.9, lod: "near" }),
    agedWoodMat
  );
  apron.position.y = 0.68;
  benchGroup.add(apron);

  for (const lx of [-0.66, 0.66]) {
    for (const lz of [-0.26, 0.26]) {
      const leg = new THREE.Mesh(
        geo.createRoundedBox(0.085, 0.74, 0.085, { radius: 0.014, segments: 3, uvPerMeter: 1.0, lod: "near" }),
        agedWoodMat
      );
      leg.position.set(lx, 0.37, lz);
      benchGroup.add(leg);
    }
  }
  benchGroup.position.set(-2.35, 0.16, -2.50);
  add(benchGroup);

  // Thick Architectural Glass Display Block + Glass Cylinder resting on the wooden bench
  const glassBlock = new THREE.Mesh(
    geo.createRoundedBox(0.34, 0.42, 0.22, { radius: 0.022, segments: 4, uvPerMeter: 1.0, lod: "near" }),
    glassMat
  );
  glassBlock.position.set(-2.15, 0.16 + 0.825 + 0.21, -2.48);
  glassBlock.rotation.y = 0.28;
  add(glassBlock);

  const glassCyl = new THREE.Mesh(new THREE.CylinderGeometry(0.11, 0.11, 0.34, 36), glassMat);
  glassCyl.position.set(-2.68, 0.16 + 0.825 + 0.17, -2.44);
  add(glassCyl);

  // Station C: Draped Folded Linen Fabric over a Wooden Crate (concave fold cavities + high-freq weave)
  const crate = new THREE.Mesh(
    geo.createRoundedBox(0.86, 0.64, 0.68, { radius: 0.014, segments: 2, uvPerMeter: 1.0, lod: "near" }),
    agedWoodMat
  );
  crate.position.set(3.45, 0.16 + 0.32, -2.55);
  add(crate);

  // Lofted draped cloth with realistic hanging vertical pleats & gravity catenary over crate
  const clothSections = [];
  const segU = 22;
  const segV = 14;
  for (let iv = 0; iv <= segV; iv++) {
    const tv = iv / segV; // 0 = back drop, 0.28..0.72 = top, 1 = front drape
    const ring = [];
    for (let iu = 0; iu <= segU; iu++) {
      const tu = iu / segU;
      const lx = (tu - 0.5) * 1.06;
      const fold = Math.sin(tu * Math.PI * 7.0) * 0.032 + Math.sin(tu * Math.PI * 13.0 + 0.7) * 0.012;
      let ly, lz;
      if (tv < 0.28) {
        const d = (0.28 - tv) / 0.28;
        ly = 0.66 - d * 0.56;
        lz = -0.36 - d * 0.04 + fold * d;
      } else if (tv <= 0.72) {
        const tTop = (tv - 0.28) / 0.44;
        ly = 0.665 + Math.sin(tu * Math.PI * 5.0) * 0.008;
        lz = -0.36 + tTop * 0.72;
      } else {
        const d = (tv - 0.72) / 0.28;
        ly = 0.66 - d * 0.58;
        lz = 0.36 + d * 0.06 + fold * (0.35 + d * 0.95);
      }
      ring.push([lx, ly, lz]);
    }
    clothSections.push(ring);
  }
  // Reverse section order so lofted cloth face normals point outward (+Y top / +Z front) in both Raster & PathTrace
  clothSections.reverse();
  const clothGeo = geo.createLoftedSurface(clothSections, {
    closedRing: false,
    uvPerMeter: 1.5,
    shading: "smooth",
  });
  const clothMesh = new THREE.Mesh(clothGeo, linenTarpMat);
  clothMesh.position.set(3.45, 0.16, -2.55);
  add(clothMesh);

  // Drainpipe along the concrete wall to provide crisp geometric contrast
  const drain = arch.buildDrainpipeAndCables({
    pathPoints: [
      [0, 4.75, -0.05],
      [0, 4.45, 0.04],
      [0, 3.20, 0.04],
      [0, 1.80, 0.04],
      [0, 0.35, 0.04],
      [0, 0.12, 0.20],
    ],
    clampIndices: [1, 2, 3],
    radius: 0.045,
    pipeMat: darkSteelMat,
    clampMat: darkSteelMat,
    lod: "near",
  });
  drain.position.set(-4.35, 0.16, -4.46);
  add(drain);

  // Crisp neutral side-raking sunlight (5600K) to expose bevel wear, micro-normals & puddles honestly
  ctx.addLight({
    type: "directional",
    direction: [-0.58, -0.68, -0.45],
    color: [1.0, 0.97, 0.93],
    intensity: 3.1,
    cast_shadow: true,
  });

  // Track budget for diagnostics
  ctx.budget.record("m11_surface_showcase", ctx.scene, "near");
}
