// M10 Neutral Side-Lit Geometry & Scene Assembly Acceptance Benchmark
// Showcases all 4 mandatory M10 §6.4 deliverables using 100% general reusable SDK APIs:
//   1. Real-thickness wall + multi-layer door/window (beveled frame, glazing beads, solid glass, drip sill)
//   2. Segmented weathered curbstones with physical expansion joints + crowned road + cast-iron manhole
//   3. Precision metallic AC outdoor condenser unit (rounded sheet metal, panel gap, grille, blades, brackets, hex bolts)
//   4. Multi-scale height-field terrain + density-varying rock/weed/leaf scatter with grounding & collision exclusion

export default function buildScene(ctx) {
  const { THREE, rng, engineMaterial, geo, arch, terrain, budget } = ctx;

  // Bind M9 calibrated 2K daylight HDRI
  ctx.assets.hdri("studio_daylight_2k");

  // --- Shared Neutral Real-World Materials ---
  const plasterMat = engineMaterial({
    name: "m10_facade_plaster",
    procedural: "cracked_plaster",
    color: [0.84, 0.81, 0.76],
    uvScale: 0.7,
  });
  const concreteTrimMat = engineMaterial({
    name: "m10_concrete_trim",
    procedural: "weathered_concrete",
    color: [0.74, 0.73, 0.71],
    uvScale: 0.9,
  });
  const darkTimberMat = engineMaterial({
    name: "m10_window_frame_timber",
    procedural: "dark_walnut_wood",
    color: [0.46, 0.36, 0.28],
    roughness: 0.44,
    uvScale: 1.4,
  });
  const paintedDoorMat = engineMaterial({
    name: "m10_painted_door",
    color: [0.22, 0.30, 0.34],
    roughness: 0.36,
    metallic: 0.04,
    clearcoat: 0.35,
    clearcoatRoughness: 0.14,
  });
  const brassHardwareMat = engineMaterial({
    name: "m10_brushed_brass_hw",
    procedural: "brushed_brass",
    color: [0.92, 0.78, 0.46],
    roughness: 0.24,
    metallic: 0.94,
  });
  const glassMat = engineMaterial({
    name: "m10_solid_clear_glass",
    shadingModel: "clearcoat_glass",
    color: [0.86, 0.94, 0.96],
    roughness: 0.04,
    ior: 1.52,
    transmission: 0.92,
    absorptionDistance: 0.45,
  });
  const corrugatedMetalMat = engineMaterial({
    name: "m10_corrugated_canopy",
    procedural: "corrugated_metal",
    color: [0.68, 0.70, 0.72],
    roughness: 0.34,
    metallic: 0.82,
  });
  const acSheetMat = engineMaterial({
    name: "m10_ac_enamel_sheet",
    procedural: "painted_cast_iron",
    color: [0.82, 0.81, 0.77],
    roughness: 0.32,
    metallic: 0.25,
    clearcoat: 0.4,
    clearcoatRoughness: 0.18,
  });
  const darkSteelMat = engineMaterial({
    name: "m10_dark_steel",
    procedural: "brushed_metal",
    color: [0.20, 0.22, 0.24],
    roughness: 0.38,
    metallic: 0.88,
  });
  const boltSteelMat = engineMaterial({
    name: "m10_galvanized_bolts",
    color: [0.76, 0.78, 0.80],
    roughness: 0.24,
    metallic: 0.94,
  });
  const copperPipeMat = engineMaterial({
    name: "m10_copper_pipe",
    color: [0.82, 0.46, 0.30],
    roughness: 0.28,
    metallic: 0.95,
  });
  const curbGraniteMat = engineMaterial({
    name: "m10_curb_granite",
    procedural: "granite_paver",
    color: [0.72, 0.71, 0.69],
    uvScale: 1.2,
  });
  const sidewalkMat = engineMaterial({
    name: "m10_sidewalk_pavers",
    procedural: "granite_paver",
    color: [0.66, 0.65, 0.63],
    uvScale: 1.6,
  });
  const roadAsphaltMat = engineMaterial({
    name: "m10_road_asphalt",
    procedural: "wet_asphalt",
    color: [0.46, 0.47, 0.49],
    uvScale: 1.4,
  });
  const castIronMat = engineMaterial({
    name: "m10_cast_iron_manhole",
    procedural: "rusted_iron",
    color: [0.34, 0.32, 0.30],
    roughness: 0.56,
    metallic: 0.78,
  });
  const soilMat = engineMaterial({
    name: "m10_terrain_soil",
    procedural: "weathered_concrete",
    color: [0.34, 0.30, 0.24],
    roughness: 0.88,
    uvScale: 1.3,
  });
  const rockMat = engineMaterial({
    name: "m10_granite_rock",
    procedural: "terrazzo_stone",
    color: [0.52, 0.51, 0.49],
    roughness: 0.76,
    uvScale: 1.5,
  });
  const weedMat = engineMaterial({
    name: "m10_wild_weeds",
    shadingModel: "foliage_subsurface",
    color: [0.22, 0.38, 0.17],
    roughness: 0.68,
    doubleSided: true,
  });
  const leafMat = engineMaterial({
    name: "m10_fallen_leaves",
    shadingModel: "foliage_subsurface",
    color: [0.56, 0.34, 0.16],
    roughness: 0.62,
    doubleSided: true,
  });

  // =========================================================================
  // 1. Real-Thickness Facade Wall + Multi-Layer Architectural Door & Window
  // =========================================================================
  const wallY = 0.16; // sits flush atop sidewalk elevation
  const wallZ = -1.60;
  const wallThickness = 0.28;

  const facadeWall = arch.buildThickWallWithOpenings({
    width: 6.4,
    height: 3.35,
    thickness: wallThickness,
    openings: [
      { x: -1.55, y: 0.0, w: 0.98, h: 2.16 },   // Door opening
      { x: 0.32, y: 0.90, w: 1.24, h: 1.48 },   // Window opening
    ],
    bevel: 0.008,
    baseboard: { height: 0.16, depth: 0.025 },
    cornice: { height: 0.13, overhang: 0.075 },
    wallMat: plasterMat,
    trimMat: concreteTrimMat,
    lod: "near",
  });
  facadeWall.position.set(0.0, wallY, wallZ);
  ctx.add(facadeWall);
  budget.record("facade_wall", facadeWall, "near");

  // Dark recessed interior backing room behind door/window so glass refracts real depth
  const interiorBack = new THREE.Mesh(
    geo.createRoundedBox(6.0, 3.2, 0.14, { radius: 0.006, lod: "far" }),
    engineMaterial({ name: "m10_interior_wall", color: [0.42, 0.38, 0.33], roughness: 0.85 })
  );
  interiorBack.position.set(0.0, wallY + 1.6, wallZ - 1.35);
  ctx.add(interiorBack);
  const interiorFloor = new THREE.Mesh(
    geo.createRoundedBox(6.0, 0.16, 1.5, { radius: 0.004, lod: "far" }),
    darkTimberMat
  );
  interiorFloor.position.set(0.0, wallY - 0.08, wallZ - 0.72);
  ctx.add(interiorFloor);

  // Multi-layer architectural door
  const door = arch.buildArchitecturalDoor({
    width: 0.98,
    height: 2.16,
    wallThickness,
    withGlassUpper: true,
    frameMat: darkTimberMat,
    doorMat: paintedDoorMat,
    hardwareMat: brassHardwareMat,
    glassMat,
    lod: "near",
  });
  door.position.set(-1.55, wallY, wallZ);
  ctx.add(door);
  budget.record("architectural_door", door, "near");

  // Overhanging corrugated metal canopy above the door
  const canopy = arch.buildCanopy({
    width: 1.56,
    depth: 0.82,
    slopeDeg: 11,
    corrugated: true,
    brackets: 2,
    roofMat: corrugatedMetalMat,
    frameMat: darkSteelMat,
    hardwareMat: boltSteelMat,
    lod: "near",
  });
  canopy.position.set(-1.55, wallY + 2.38, wallZ + wallThickness * 0.5);
  ctx.add(canopy);
  budget.record("door_canopy", canopy, "near");

  // Multi-layer architectural window (outer frame, sash, glazing beads, solid glass, sloped drip sill)
  const win = arch.buildArchitecturalWindow({
    width: 1.24,
    height: 1.48,
    wallThickness,
    panesX: 2,
    panesY: 2,
    frameMat: darkTimberMat,
    beadMat: paintedDoorMat,
    glassMat,
    sillMat: concreteTrimMat,
    hardwareMat: brassHardwareMat,
    lod: "near",
  });
  win.position.set(0.32, wallY + 0.90 + 1.48 * 0.5, wallZ);
  ctx.add(win);
  budget.record("architectural_window", win, "near");

  // =========================================================================
  // 2. Precision Metallic AC Outdoor Unit + Drainpipe on Right Facade Bay
  // =========================================================================
  const acUnit = arch.buildAcOutdoorUnit({
    width: 0.86,
    height: 0.60,
    depth: 0.34,
    bodyMat: acSheetMat,
    darkMat: darkSteelMat,
    grilleMat: boltSteelMat,
    copperMat: copperPipeMat,
    bracketMat: darkSteelMat,
    boltMat: boltSteelMat,
    lod: "near",
  });
  // Mount flush against facade front face (wall front = wallZ + wallThickness*0.5 = -1.46)
  acUnit.position.set(2.05, wallY + 1.08, wallZ + wallThickness * 0.5 + 0.24);
  ctx.add(acUnit);
  budget.record("ac_outdoor_unit", acUnit, "near");

  // Swept downspout drainpipe along building right corner
  const pipe = arch.buildDrainpipeAndCables({
    pathPoints: [
      [2.94, wallY + 3.35, wallZ + 0.21],
      [2.94, wallY + 2.20, wallZ + 0.21],
      [2.94, wallY + 1.15, wallZ + 0.21],
      [2.94, wallY + 0.22, wallZ + 0.21],
      [2.94, wallY + 0.08, wallZ + 0.34],
    ],
    radius: 0.042,
    clampIndices: [1, 2],
    pipeMat: darkSteelMat,
    clampMat: boltSteelMat,
    lod: "near",
  });
  ctx.add(pipe);
  budget.record("drainpipe", pipe, "near");

  // =========================================================================
  // 3. Sidewalk + Crowned Road + Segmented Weathered Curbstones + Manhole Cover
  // =========================================================================
  // Sidewalk slab spanning building front (x: -3.4 .. +3.25, z: -1.75 .. +0.72)
  const sidewalkGeo = geo.createPanelizedSurface({
    width: 6.65,
    height: 2.47,
    depth: 0.16,
    cols: 6,
    rows: 2,
    gap: 0.010,
    bevel: 0.008,
    jitter: 0.002,
    rng,
    uvPerMeter: 0.85,
    lod: "near",
  });
  sidewalkGeo.rotateX(-Math.PI * 0.5);
  const sidewalk = new THREE.Mesh(sidewalkGeo, sidewalkMat);
  sidewalk.position.set(-0.075, 0.08, -0.515);
  ctx.add(sidewalk);
  budget.record("sidewalk_slabs", sidewalk, "near");

  // Crowned asphalt road + segmented worn curbstones running along X (near curb at z = 0.81)
  const road = terrain.buildRoadWithCurbs({
    centerlinePoints: [
      [-4.2, 0.0, 2.35],
      [0.0, 0.0, 2.35],
      [4.2, 0.0, 2.35],
      [7.4, 0.0, 2.35],
    ],
    roadWidth: 2.90,
    crownHeight: 0.036,
    curbWidth: 0.18,
    curbHeight: 0.165,
    segmentLength: 0.90,
    jointGap: 0.016,
    wearAmp: 0.009,
    seed: 1001,
    roadMat: roadAsphaltMat,
    curbMat: curbGraniteMat,
    gutterMat: concreteTrimMat,
    leftCurb: true,
    rightCurb: false,
    lod: "near",
  });
  ctx.add(road);
  budget.record("road_and_curbs", road, "near");

  // Heavy cast-iron utility manhole cover flush on road gutter
  const manhole = arch.buildManholeCover({
    radius: 0.36,
    frameMat: castIronMat,
    lidMat: castIronMat,
    lod: "near",
  });
  manhole.position.set(0.55, 0.006, 1.48);
  ctx.add(manhole);
  budget.record("manhole_cover", manhole, "near");

  // Street sign near left curb
  const sign = arch.buildStreetSign({
    height: 2.45,
    panelWidth: 0.54,
    panelHeight: 0.40,
    poleMat: boltSteelMat,
    signMat: engineMaterial({ name: "m10_sign_face", color: [0.14, 0.36, 0.62], roughness: 0.30, metallic: 0.15 }),
    clampMat: darkSteelMat,
    lod: "mid",
  });
  sign.position.set(-2.95, 0.16, 0.48);
  ctx.add(sign);

  // =========================================================================
  // 4. Multi-Scale Terrain Verge + Density-Varying Collision-Excluded Scatter
  // =========================================================================
  // Earth verge patch immediately right of sidewalk (x: +3.25 .. +7.45, z: -2.0 .. +0.74)
  const hf = terrain.createHeightField({
    width: 4.3,
    depth: 2.8,
    segsX: 44,
    segsZ: 32,
    center: [5.38, -0.64],
    baseY: 0.18,
    seed: 1004,
    macroAmp: 0.14,
    macroFreq: 0.32,
    midAmp: 0.045,
    midFreq: 1.1,
    microAmp: 0.012,
    microFreq: 3.5,
    roadCorridor: (x, z) => {
      // Smoothly seat terrain edge flush with curb at z = 0.72 and sidewalk at x = 3.25
      const dCurb = Math.max(0, 0.74 - z);
      const dWalk = Math.max(0, x - 3.25);
      const wCurb = dCurb < 0.55 ? Math.pow(1 - dCurb / 0.55, 2) : 0;
      const wWalk = dWalk < 0.50 ? Math.pow(1 - dWalk / 0.50, 2) : 0;
      const w = Math.max(wCurb, wWalk);
      return { weight: w, targetY: 0.155 };
    },
    uvPerMeter: 0.8,
    lod: "near",
    mat: soilMat,
  });
  ctx.add(hf.mesh);
  budget.record("terrain_verge", hf.mesh, "near");

  const excludeZones = [
    // Keep clear of sidewalk, facade wall, and curbstone corridor
    { kind: "box", minX: -4.0, maxX: 3.30, minZ: -3.0, maxZ: 1.0, padding: 0.06 },
    { kind: "box", minX: -5.0, maxX: 8.5, minZ: 0.68, maxZ: 4.5, padding: 0.06 },
  ];

  // Density increases naturally along the curb edge (z near 0.4) and sidewalk margin (x near 3.5)
  const edgeDensity = (x, z) => {
    const nearCurb = Math.exp(-Math.pow(Math.max(0, 0.65 - z) * 1.1, 2));
    const nearWalk = Math.exp(-Math.pow(Math.max(0, x - 3.35) * 0.9, 2));
    return Math.min(1.0, 0.25 + 0.55 * nearCurb + 0.45 * nearWalk);
  };

  // Scatter faceted procedural rocks (strict pairwise & static collision exclusion)
  const rockScatter = terrain.scatterOnSurface({
    rng,
    surface: hf,
    bounds: { minX: 3.45, maxX: 7.15, minZ: -1.75, maxZ: 0.56 },
    count: 26,
    minDist: 0.34,
    itemRadius: 0.14,
    scaleRange: [0.65, 1.55],
    densityFn: edgeDensity,
    excludeZones,
    alignToNormal: true,
    normalAlignStrength: 0.9,
    sinkBias: 0.020,
    lodCameraPos: [4.8, 0.9, 2.0],
    lodDistances: [2.8, 6.0],
    createInstance: (pt, i) =>
      terrain.buildProceduralRock({
        radius: 0.13,
        seed: 4100 + i * 17,
        mat: rockMat,
        lod: pt.lod,
      }),
  });
  ctx.add(rockScatter.group);
  budget.record("scatter_rocks", rockScatter.group, "near");

  // Scatter wild weed tufts avoiding all placed rocks + static exclusion zones!
  const weedScatter = terrain.scatterOnSurface({
    rng,
    surface: hf,
    bounds: { minX: 3.40, maxX: 7.20, minZ: -1.75, maxZ: 0.60 },
    count: 42,
    minDist: 0.22,
    itemRadius: 0.10,
    scaleRange: [0.7, 1.35],
    densityFn: edgeDensity,
    excludeZones,
    existingPlacements: rockScatter.placements,
    alignToNormal: true,
    normalAlignStrength: 0.5,
    sinkBias: 0.012,
    lodCameraPos: [4.8, 0.9, 2.0],
    lodDistances: [2.8, 6.0],
    createInstance: (pt, i) =>
      terrain.buildProceduralFoliageClump({
        kind: "weed",
        radius: 0.14,
        height: 0.22,
        seed: 5200 + i * 23,
        mat: weedMat,
        lod: pt.lod,
      }),
  });
  ctx.add(weedScatter.group);
  budget.record("scatter_weeds", weedScatter.group, "near");

  // Scatter curled fallen leaves around rock bases & curb edge
  const leafScatter = terrain.scatterOnSurface({
    rng,
    surface: hf,
    bounds: { minX: 3.40, maxX: 7.10, minZ: -1.60, maxZ: 0.60 },
    count: 24,
    minDist: 0.26,
    itemRadius: 0.09,
    scaleRange: [0.8, 1.25],
    densityFn: edgeDensity,
    excludeZones,
    existingPlacements: rockScatter.placements,
    alignToNormal: true,
    normalAlignStrength: 0.95,
    sinkBias: 0.002,
    lodCameraPos: [4.8, 0.9, 2.0],
    lodDistances: [2.8, 6.0],
    createInstance: (pt, i) =>
      terrain.buildProceduralFoliageClump({
        kind: "fallen_leaves",
        radius: 0.16,
        seed: 6300 + i * 19,
        mat: leafMat,
        lod: pt.lod,
      }),
  });
  ctx.add(leafScatter.group);
  budget.record("scatter_leaves", leafScatter.group, "near");

  // =========================================================================
  // Neutral Raking Side Light (exposes every bevel, seam, bolt & contact edge!)
  // =========================================================================
  ctx.addLight({
    type: "directional",
    direction: [-0.80, -0.46, -0.38],
    color: [1.0, 0.97, 0.92],
    intensity: 3.6,
    cast_shadow: true,
  });
  ctx.addLight({
    type: "area_rect",
    pos: [-4.5, 3.8, 4.2],
    target: [1.2, 1.1, -0.6],
    width: 3.2,
    height: 2.2,
    color: [0.84, 0.91, 1.0],
    intensity: 8.5,
    visible: false,
  });
}
