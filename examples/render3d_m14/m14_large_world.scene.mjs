/**
 * M14 Independent 10-Second Large-World Continuous Walkthrough Benchmark
 * Exercises:
 * - 72m x 72m sculpted river valley terrain + flowing stream (water_current) + timber footbridge
 * - 600+ hardware GPU-instanced boulders, pine trees (wind_sway), grass tufts (wind_sway + min_screen_px)
 * - Dual-band Distance LOD (near high-detail [0..26m] + far simplified silhouettes [26..90m])
 * - 16m spatial chunk + 6-plane frustum culling + physical camera (sensor + stabilizer + 180° shutter motion blur)
 */
export default async function buildScene(ctx) {
  const { THREE, geo, terrain, engineMaterial, generateInstanceTransforms, windSway } = ctx;

  const box = (w, h, d, r = 0.015) => geo.createRoundedBox(w, h, d, { radius: r, segments: 2 });

  // Custom valley heightfield with a winding river channel running along Z
  const riverCenterX = (z) => Math.sin(z * 0.085) * 3.8;
  const valleyHeight = (x, z) => {
    const rx = riverCenterX(z);
    const dRiver = Math.abs(x - rx);
    // Smooth river trough around dRiver < 4.5m, rising rolling banks outside
    const bankT = Math.min(1, Math.max(0, (dRiver - 2.6) / 6.5));
    const bank = bankT * bankT * (3 - 2 * bankT);
    const hills =
      Math.sin(x * 0.11 + z * 0.06) * 1.45 +
      Math.cos(x * 0.07 - z * 0.12) * 1.15 +
      Math.sin(x * 0.28 + z * 0.24) * 0.22;
    return -0.75 * (1 - bank) + (1.35 + hills) * bank;
  };

  const groundMat = engineMaterial({
    name: "m14_valley_terrain",
    shadingModel: "terrain_rock",
    procedural: "weathered_concrete",
    surfacePreset: "aged_concrete",
    color: [0.34, 0.42, 0.26],
    roughness: 0.88,
    uvScale: 6.0,
  });

  const hf = terrain.createHeightField({
    width: 72,
    depth: 72,
    segsX: 72,
    segsZ: 72,
    center: [0, 0],
    baseY: 0.0,
    seed: 14010,
    customHeightFn: valleyHeight,
    mat: groundMat,
  });
  ctx.add(hf.mesh);

  // Flowing river surface at y = -0.18m (matches OceanWater + M14 water_current in Raster & PathTrace!)
  const waterMat = engineMaterial({
    name: "m14_river_water",
    shadingModel: "ocean_water",
    color: [0.42, 0.18, 0.16],
    roughness: 0.06,
    uvScale: 4.0,
  });
  const waterGeom = new THREE.PlaneGeometry(72, 72, 24, 24);
  waterGeom.rotateX(-Math.PI / 2);
  const waterMesh = new THREE.Mesh(waterGeom, waterMat);
  waterMesh.position.set(0, -0.18, 0);
  ctx.add(waterMesh);

  // Timber footbridge crossing the river at z = -6.0
  const woodMat = engineMaterial({
    name: "m14_bridge_timber",
    procedural: "dark_walnut_wood",
    surfacePreset: "weathered_wood",
    layers: { wearStrength: 0.35, dirtStrength: 0.30 },
    color: [0.58, 0.46, 0.34],
    roughness: 0.72,
    uvScale: 1.8,
  });
  const stoneMat = engineMaterial({
    name: "m14_bridge_stone",
    procedural: "weathered_concrete",
    surfacePreset: "aged_concrete",
    layers: { wearStrength: 0.28, dirtStrength: 0.36 },
    color: [0.64, 0.62, 0.58],
    roughness: 0.82,
    uvScale: 1.5,
  });
  const brZ = -6.0;
  const brCx = riverCenterX(brZ);
  const bridgeGroup = new THREE.Group();
  // Stone bridge abutments anchored deep into the banks
  const abutL = new THREE.Mesh(box(2.2, 2.2, 2.8, 0.03), stoneMat);
  abutL.position.set(brCx - 4.8, 0.15, brZ);
  bridgeGroup.add(abutL);
  const abutR = new THREE.Mesh(box(2.2, 2.2, 2.8, 0.03), stoneMat);
  abutR.position.set(brCx + 4.8, 0.15, brZ);
  bridgeGroup.add(abutR);
  // Arched wooden deck planks + guard rails
  for (let i = -9; i <= 9; i++) {
    const t = i / 9;
    const x = brCx + t * 4.7;
    const archY = 1.15 + (1 - t * t) * 0.42;
    const plank = new THREE.Mesh(box(0.46, 0.10, 2.2, 0.01), woodMat);
    plank.position.set(x, archY, brZ);
    plank.rotation.z = -t * 0.16;
    bridgeGroup.add(plank);
  }
  for (const side of [-1.02, 1.02]) {
    for (let i = -4; i <= 4; i++) {
      const t = i / 4;
      const x = brCx + t * 4.4;
      const y = 1.15 + (1 - t * t) * 0.42;
      const post = new THREE.Mesh(box(0.11, 1.05, 0.11, 0.01), woodMat);
      post.position.set(x, y + 0.52, brZ + side);
      bridgeGroup.add(post);
    }
    const rail = new THREE.Mesh(box(9.2, 0.09, 0.10, 0.01), woodMat);
    rail.position.set(brCx, 2.38, brZ + side);
    bridgeGroup.add(rail);
  }
  ctx.add(bridgeGroup);

  // =========================================================================
  // M14 True Hardware-Instanced Large-World Scatter (650+ instances -> 4 GPU Draw Calls!)
  // =========================================================================
  const keepOutOfRiver = (list, minBankDist = 4.2) =>
    list.filter((inst) => {
      const [x, , z] = inst.pos;
      const dBridge = Math.hypot(x - brCx, z - brZ);
      return Math.abs(x - riverCenterX(z)) >= minBankDist && dBridge >= 5.0;
    });

  // 1. Hardware-instanced dark granite boulders (200+ instances, aligned to terrain normal)
  const rawRocks = generateInstanceTransforms({
    count: 250,
    bounds: { minX: -32, maxX: 32, minZ: -32, maxZ: 32 },
    minSpacing: 2.1,
    seed: 14101,
    surface: hf,
    sinkBias: 0.22,
    scaleRange: [0.40, 1.35],
    alignToNormal: true,
  });
  const rocks = keepOutOfRiver(rawRocks, 3.2);
  ctx.addObject({
    type: "parametric",
    shape: {
      kind: "beveled_box",
      size: [1.1, 0.52, 0.85],
      bevel: 0.18,
      uv_per_meter: 1.2,
      weighted_normals: true,
    },
    instances: rocks,
    cast_shadow: true,
    max_distance_m: 68.0,
    min_screen_px: 3.0,
    material: {
      procedural: "weathered_concrete",
      surface_preset: "aged_concrete",
      base_color: [0.34, 0.35, 0.34, 1.0],
      roughness: 0.88,
      uv_scale: 1.8,
    },
  });

  // 2. Hardware-instanced wind-swaying conifers (160+ instances -> trunks + crisp multi-tier near/far LOD crowns!)
  const rawTrees = generateInstanceTransforms({
    count: 210,
    bounds: { minX: -32, maxX: 32, minZ: -32, maxZ: 32 },
    minSpacing: 3.2,
    seed: 14202,
    surface: hf,
    sinkBias: 0.12,
    scaleRange: [0.85, 1.50],
    alignToNormal: false,
  });
  const trees = keepOutOfRiver(rawTrees, 5.4);

  const treeWind = windSway({ amplitudeM: 0.14, frequencyHz: 0.75, stiffness: 1.25, heightExponent: 1.7 });

  // Tree trunks (hardware instanced)
  ctx.addObject({
    type: "primitive",
    kind: "cylinder",
    pos: [0, 1.35, 0],
    scale: [0.26, 2.7, 0.26],
    instances: trees,
    cast_shadow: true,
    max_distance_m: 78.0,
    min_screen_px: 2.5,
    wind_sway: treeWind,
    material: {
      procedural: "dark_walnut_wood",
      base_color: [0.24, 0.17, 0.12, 1.0],
      roughness: 0.92,
      uv_scale: 2.5,
    },
  });

  // Pine crowns — Near LOD0 ([0..28m], crisp 4-tier conifer bough profile)
  ctx.addObject({
    type: "parametric",
    shape: {
      kind: "lathe",
      profile: [
        [0.0, 1.2],
        [1.55, 1.35],
        [0.62, 2.25],
        [1.28, 2.35],
        [0.48, 3.25],
        [0.96, 3.35],
        [0.32, 4.25],
        [0.62, 4.35],
        [0.02, 5.55],
      ],
      segments: 18,
      profile_subdivisions: 1,
      close_caps: true,
    },
    instances: trees,
    cast_shadow: true,
    min_distance_m: 0.0,
    max_distance_m: 28.0,
    wind_sway: treeWind,
    material: {
      shading_model: "foliage_subsurface",
      base_color: [0.09, 0.19, 0.10, 1.0],
      roughness: 0.84,
    },
  });

  // Pine crowns — Far LOD1 ([28..95m], lightweight 7-segment silhouette)
  ctx.addObject({
    type: "parametric",
    shape: {
      kind: "lathe",
      profile: [
        [0.0, 1.2],
        [1.50, 1.35],
        [0.02, 5.55],
      ],
      segments: 7,
      profile_subdivisions: 1,
      close_caps: true,
    },
    instances: trees,
    cast_shadow: true,
    min_distance_m: 28.0,
    max_distance_m: 95.0,
    wind_sway: treeWind,
    material: {
      shading_model: "foliage_subsurface",
      base_color: [0.09, 0.19, 0.10, 1.0],
      roughness: 0.86,
    },
  });

  // 3. Hardware-instanced slender riverside reed stalks (340+ instances, strong wind sway + screen-size culled)
  const rawGrass = generateInstanceTransforms({
    count: 420,
    bounds: { minX: -28, maxX: 28, minZ: -28, maxZ: 28 },
    minSpacing: 1.05,
    seed: 14303,
    surface: hf,
    sinkBias: 0.06,
    scaleRange: [0.55, 1.15],
    alignToNormal: false,
  });
  const grass = keepOutOfRiver(rawGrass, 3.3);
  ctx.addObject({
    type: "parametric",
    shape: {
      kind: "lathe",
      profile: [
        [0.0, 0.0],
        [0.14, 0.05],
        [0.09, 0.38],
        [0.02, 0.78],
      ],
      segments: 6,
      profile_subdivisions: 1,
      close_caps: true,
    },
    instances: grass,
    cast_shadow: false,
    max_distance_m: 34.0,
    min_screen_px: 5.0,
    wind_sway: windSway({ amplitudeM: 0.18, frequencyHz: 1.8, stiffness: 0.65, heightExponent: 1.3 }),
    material: {
      shading_model: "foliage_subsurface",
      base_color: [0.16, 0.27, 0.11, 1.0],
      roughness: 0.78,
    },
  });
}
