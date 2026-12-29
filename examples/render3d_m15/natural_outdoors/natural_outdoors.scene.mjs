/**
 * M15 Cross-Scene Acceptance — Scene C: `natural_outdoors`
 * Upgraded with:
 * - True asymmetric multi-branch conifers (3 distinct species x LOD0/LOD1) via `ctx.addInstancedMesh`
 *   + `terrain.buildProceduralConifer` — completely replacing smooth plastic stacked-cone `lathe` trees!
 * - Organic multi-stem alpine shrubs (`buildProceduralShrub`) & curving streamside reed clusters
 *   (`buildProceduralReedCluster`) hardware-instanced with coherent global `wind_sway`
 * - Grounded gnarled fallen bankside log with root buttress & broken branch stubs (replaces floating tube)
 * - Raised overlapping distant misty highland ridges closing the far upstream horizon cleanly at t = 9.5s
 */
export default async function buildScene(ctx) {
  const {
    THREE,
    rng,
    geo,
    terrain,
    engineMaterial,
    makeDataTexture,
    generateInstanceTransforms,
    windSway,
  } = ctx;

  const WORLD_SIZE = 128;
  const HALF_W = WORLD_SIZE * 0.5;
  const WATER_Y = 0.45;

  const hash2 = (x, z, seed = 15301) => {
    const s = Math.sin(x * 127.1 + z * 311.7 + seed * 19.19) * 43758.5453123;
    return s - Math.floor(s);
  };
  const noise2 = (x, z, seed = 15301) => {
    const ix = Math.floor(x);
    const iz = Math.floor(z);
    const fx = x - ix;
    const fz = z - iz;
    const ux = fx * fx * (3 - 2 * fx);
    const uz = fz * fz * (3 - 2 * fz);
    const a = hash2(ix, iz, seed);
    const b = hash2(ix + 1, iz, seed);
    const c = hash2(ix, iz + 1, seed);
    const d = hash2(ix + 1, iz + 1, seed);
    return a + (b - a) * ux + (c - a) * uz + (a - b - c + d) * ux * uz;
  };
  const fbm2 = (x, z, octaves = 4, seed = 15301) => {
    let acc = 0;
    let amp = 0.5;
    let freq = 1.0;
    let norm = 0;
    for (let i = 0; i < octaves; i++) {
      acc += noise2(x * freq, z * freq, seed + i * 41) * amp;
      norm += amp;
      amp *= 0.5;
      freq *= 2.03;
    }
    return acc / Math.max(norm, 1e-6);
  };
  const smoothstep = (e0, e1, x) => {
    const d = e1 - e0;
    const t = Math.max(0, Math.min(1, (x - e0) / (Math.abs(d) < 1e-6 ? 1e-6 : d)));
    return t * t * (3 - 2 * t);
  };

  // Graceful winding alpine stream curving left behind forested highland hills
  const streamX = (z) => {
    const bend = z < -12 ? -Math.pow((-12 - z) * 0.088, 1.55) * 7.2 : 0.0;
    return Math.sin(z * 0.072 + 0.35) * 3.6 + Math.cos(z * 0.036 - 0.55) * 1.3 + bend;
  };
  const streamHalfWidth = (z) => 2.75 + 0.50 * Math.sin(z * 0.11 + 0.8);

  // Camera walkthrough spline (synced with natural_outdoors.yaml keyframes)
  const camCurve = new THREE.CatmullRomCurve3([
    new THREE.Vector3(2.8, 2.85, 18.5),
    new THREE.Vector3(3.3, 2.65, 7.8),
    new THREE.Vector3(0.4, 2.75, -2.5),
    new THREE.Vector3(-2.8, 3.05, -12.5),
  ]);
  const camSamples = [];
  for (let i = 0; i <= 80; i++) {
    camSamples.push(camCurve.getPoint(i / 80));
  }
  const distToCamPathXZ = (x, z) => {
    let minD2 = Infinity;
    for (const p of camSamples) {
      const dx = x - p.x;
      const dz = z - p.z;
      const d2 = dx * dx + dz * dz;
      if (d2 < minD2) minD2 = d2;
    }
    return Math.sqrt(minD2);
  };

  // Multi-scale highland valley height function with overlapping far mountain wall closing z < -34!
  const valleyHeight = (x, z) => {
    const rx = streamX(z);
    const hw = streamHalfWidth(z);
    const dRiver = Math.abs(x - rx);

    const bedT = smoothstep(hw * 0.68, hw + 2.8, dRiver);
    const meadowT = smoothstep(hw + 2.0, hw + 13.0, dRiver);
    const hillT = smoothstep(hw + 9.5, 44.0, dRiver);

    const macro = (fbm2(x * 0.045, z * 0.045, 4, 15301) - 0.5) * 3.6;
    const mid = (fbm2(x * 0.14 + 4.7, z * 0.14 - 3.2, 3, 15359) - 0.5) * 0.72;
    const micro = (noise2(x * 0.55, z * 0.55, 15401) - 0.5) * 0.12;

    const bedY = WATER_Y - 0.78 + micro * 0.5;
    const bankY = WATER_Y + 0.34 + meadowT * 1.40 + macro * 0.24 * meadowT + mid * 0.42 + micro;

    const ridgeN = fbm2(x * 0.058 - 2.1, z * 0.052 + 5.4, 4, 15467);
    const ridgeSharp = 1.0 - Math.abs(fbm2(x * 0.088 + 8.3, z * 0.082 - 1.9, 3, 15493) * 2.0 - 1.0);
    const hillBoost = hillT * hillT * (7.2 + ridgeN * 7.8 + ridgeSharp * 2.6);

    const wideValleyT = smoothstep(hw + 2.0, hw + 18.0, dRiver);
    const backT = smoothstep(-20.0, -56.0, z);
    const rightPromontory =
      smoothstep(-10.0, -32.0, z) * smoothstep(rx + hw + 1.8, rx + hw + 16.0, x);
    // Distant mountain wall across the far back (-Z and far -X) so t = 9.5s sees layered misty peaks
    const farBackdrop = smoothstep(-34.0, -60.0, z) * (10.5 + ridgeN * 11.0 + ridgeSharp * 4.5);
    const farLeftPeak = smoothstep(-24.0, -58.0, x) * smoothstep(-14.0, -48.0, z) * (9.0 + ridgeN * 9.0);
    const backRidge =
      wideValleyT * backT * backT * (8.5 + ridgeN * 9.0 + ridgeSharp * 2.8) +
      rightPromontory * (5.2 + ridgeN * 4.6) +
      farBackdrop +
      farLeftPeak;

    return bedY * (1 - bedT) + (bankY + hillBoost + backRidge) * bedT;
  };

  // =========================================================================
  // 1. Multi-Scale Sculpted Terrain (144x144) + Rich 1024x1024 Soil/Moss/Cobble Map
  // =========================================================================
  const srgbEncode = (lin) => {
    const c = Math.max(0, Math.min(1, lin));
    return c <= 0.0031308 ? c * 12.92 : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
  };

  const terrainTex = makeDataTexture(
    1024,
    1024,
    (_px, _py, u, v) => {
      const x = -HALF_W + u * WORLD_SIZE;
      const z = -HALF_W + v * WORLD_SIZE;
      const rx = streamX(z);
      const hw = streamHalfWidth(z);
      const dRiver = Math.abs(x - rx);
      const h = valleyHeight(x, z);

      const eps = 0.65;
      const hx = valleyHeight(x + eps, z) - valleyHeight(x - eps, z);
      const hz = valleyHeight(x, z + eps) - valleyHeight(x, z - eps);
      const slope = Math.hypot(hx, hz) / (2 * eps);

      const nMacro = fbm2(x * 0.11 + 1.9, z * 0.11 - 2.3, 4, 15511);
      const nPatch = fbm2(x * 0.36 - 5.1, z * 0.36 + 3.7, 3, 15551);
      const nPebble = noise2(x * 3.8, z * 3.8, 15601);
      const nGrain = noise2(x * 9.5, z * 9.5, 15641);

      const wetCobble = [0.052, 0.054, 0.056];
      const dampPeat = [0.095, 0.068, 0.044];
      const deepMoss = [0.046, 0.108, 0.038];
      const highlandGrass = [0.102, 0.152, 0.054];
      const heatherOchre = [0.158, 0.108, 0.048];
      const highlandRock = [0.135, 0.132, 0.128];

      const mossW = smoothstep(0.28, 0.68, nMacro);
      const heatherW = smoothstep(0.50, 0.78, nPatch) * smoothstep(1.0, 4.0, h);
      let r = highlandGrass[0] * (1 - mossW) + deepMoss[0] * mossW;
      let g = highlandGrass[1] * (1 - mossW) + deepMoss[1] * mossW;
      let b = highlandGrass[2] * (1 - mossW) + deepMoss[2] * mossW;

      r = r * (1 - heatherW) + heatherOchre[0] * heatherW;
      g = g * (1 - heatherW) + heatherOchre[1] * heatherW;
      b = b * (1 - heatherW) + heatherOchre[2] * heatherW;

      const soilW = Math.min(
        1,
        smoothstep(hw + 3.6, hw + 0.4, dRiver) * (0.62 + 0.32 * nPatch) +
          smoothstep(0.24, 0.48, slope) * 0.45 * nPatch
      );
      r = r * (1 - soilW) + dampPeat[0] * soilW;
      g = g * (1 - soilW) + dampPeat[1] * soilW;
      b = b * (1 - soilW) + dampPeat[2] * soilW;

      const cobbleW = smoothstep(hw + 1.25, hw - 0.3, dRiver);
      const cobbleSpeck = 0.72 + 0.56 * nPebble;
      r = r * (1 - cobbleW) + wetCobble[0] * cobbleSpeck * cobbleW;
      g = g * (1 - cobbleW) + wetCobble[1] * cobbleSpeck * cobbleW;
      b = b * (1 - cobbleW) + wetCobble[2] * cobbleSpeck * cobbleW;

      const screeW = smoothstep(0.34, 0.66, slope);
      r = r * (1 - screeW) + highlandRock[0] * screeW;
      g = g * (1 - screeW) + highlandRock[1] * screeW;
      b = b * (1 - screeW) + highlandRock[2] * screeW;

      const microBreakup = 0.72 + 0.36 * nPebble + 0.24 * (nGrain - 0.5);
      return [
        srgbEncode(r * microBreakup) * 255,
        srgbEncode(g * microBreakup) * 255,
        srgbEncode(b * microBreakup) * 255,
        255,
      ];
    },
    { srgb: true, repeat: [1, 1] }
  );

  const terrainMat = engineMaterial({
    name: "m15_highland_terrain",
    shadingModel: "terrain_triplanar",
    map: terrainTex,
    color: [1.0, 1.0, 1.0],
    roughness: 0.90,
    uvScale: 1.0,
  });

  const hf = terrain.createHeightField({
    width: WORLD_SIZE,
    depth: WORLD_SIZE,
    segsX: 144,
    segsZ: 144,
    center: [0, 0],
    baseY: 0.0,
    seed: 15301,
    customHeightFn: valleyHeight,
    uvPerMeter: 1.0,
    mat: terrainMat,
  });

  {
    const pos = hf.geometry.attributes.position;
    const uv = hf.geometry.attributes.uv;
    for (let i = 0; i < pos.count; i++) {
      uv.setXY(i, (pos.getX(i) + HALF_W) / WORLD_SIZE, (pos.getZ(i) + HALF_W) / WORLD_SIZE);
    }
    uv.needsUpdate = true;
  }
  ctx.add(hf.mesh);

  // Verify camera spline clearance above terrain & stream
  let minCamTerrainClearance = Infinity;
  for (const p of camSamples) {
    const ty = hf.sampleHeight(p.x, p.z);
    const clr = p.y - Math.max(ty, WATER_Y);
    if (clr < minCamTerrainClearance) minCamTerrainClearance = clr;
  }
  if (minCamTerrainClearance < 1.2) {
    throw new Error(`Camera spline too close to terrain/water: ${minCamTerrainClearance.toFixed(2)}m`);
  }

  // =========================================================================
  // 2. Granite Boulders, Grounded Gnarled Fallen Log & Dry-Stone Cairn
  // =========================================================================
  const wetRiverRockMat = engineMaterial({
    name: "m15_wet_river_granite",
    procedural: "weathered_concrete",
    surfacePreset: "aged_concrete",
    layers: {
      wearStrength: 0.16,
      dirtStrength: 0.54,
      dirtColor: [0.055, 0.105, 0.045],
      wetness: 0.62,
      porosity: 0.85,
    },
    color: [0.22, 0.24, 0.23],
    roughness: 0.68,
    uvScale: 1.8,
  });

  const mossyRockMat = engineMaterial({
    name: "m15_mossy_boulder",
    procedural: "weathered_concrete",
    surfacePreset: "aged_concrete",
    layers: {
      wearStrength: 0.16,
      dirtStrength: 0.56,
      dirtColor: [0.075, 0.135, 0.050],
      dustUpStrength: 0.35,
      wetness: 0.18,
      porosity: 0.80,
    },
    color: [0.28, 0.29, 0.27],
    roughness: 0.86,
    uvScale: 1.6,
  });

  const heroRiverBoulders = [
    { z: 13.5, dx: -2.8, r: 0.95, seed: 151 },
    { z: 11.4, dx: 2.75, r: 0.82, seed: 152 },
    { z: 9.8, dx: -0.95, r: 0.58, seed: 153 },
    { z: 5.8, dx: -2.7, r: 1.12, seed: 154 },
    { z: 3.4, dx: 1.35, r: 0.66, seed: 155 },
    { z: 0.6, dx: 3.1, r: 1.18, seed: 156 },
    { z: -2.2, dx: -2.55, r: 0.94, seed: 157 },
    { z: -5.4, dx: 0.95, r: 0.62, seed: 158 },
    { z: -8.2, dx: 2.85, r: 1.24, seed: 159 },
    { z: -11.8, dx: -2.9, r: 1.15, seed: 160 },
    { z: -15.4, dx: 1.25, r: 0.78, seed: 161 },
    { z: -19.2, dx: -2.4, r: 1.28, seed: 162 },
    { z: -23.5, dx: 2.65, r: 1.15, seed: 163 },
    { z: -28.0, dx: -2.2, r: 1.32, seed: 164 },
  ];

  const staticExcludes = [];

  for (const spec of heroRiverBoulders) {
    const x = streamX(spec.z) + spec.dx;
    const z = spec.z;
    const rock = terrain.buildProceduralRock({
      radius: spec.r,
      seed: spec.seed,
      mat: wetRiverRockMat,
      lod: "near",
    });
    const groundY = hf.sampleHeight(x, z);
    rock.position.set(x, groundY - spec.r * 0.25, z);
    rock.rotation.y = rng.range(0, Math.PI * 2);
    ctx.add(rock);
    staticExcludes.push({ kind: "circle", x, z, radius: spec.r * 1.2 });
  }

  // Grounded, moss-crusted fallen log nestled into the left damp bank with broken branch stubs
  const barkMat = engineMaterial({
    name: "m15_spruce_bark",
    procedural: "walnut_furniture",
    surfacePreset: "weathered_wood",
    layers: {
      wearStrength: 0.08,
      dirtStrength: 0.50,
      dirtColor: [0.06, 0.11, 0.04],
      dustUpStrength: 0.35,
      wetness: 0.24,
    },
    color: [0.24, 0.19, 0.14],
    roughness: 0.90,
    uvScale: 2.6,
  });

  {
    const logGroup = new THREE.Group();
    logGroup.name = "fallen_driftwood_log";
    const logPtsXZ = [
      [streamX(12.4) - 6.6, 12.6],
      [streamX(11.3) - 5.4, 11.4],
      [streamX(10.2) - 4.4, 10.3],
      [streamX(9.1) - 3.6, 9.2],
    ];
    // Embed log snugly into mossy ground (`+ 0.05` so lower half sits firmly inside terrain!)
    const logPath3D = logPtsXZ.map(([lx, lz]) => {
      const ly = hf.sampleHeight(lx, lz) + 0.05;
      staticExcludes.push({ kind: "circle", x: lx, z: lz, radius: 0.95 });
      return [lx, ly, lz];
    });
    const profile = [];
    const segs = 14;
    for (let i = 0; i < segs; i++) {
      const a = (i / segs) * Math.PI * 2;
      const r = 0.15 + 0.025 * Math.sin(a * 3 + 0.4) + 0.014 * Math.cos(a * 5);
      profile.push([Math.cos(a) * r, Math.sin(a) * r]);
    }
    const logGeo = geo.createCurveExtrusion(profile, logPath3D, {
      tubularSegments: 24,
      closed: false,
      capEnds: true,
      uvPerMeter: 1.8,
      shading: "weighted",
      lod: "near",
    });
    logGroup.add(new THREE.Mesh(logGeo, barkMat));

    // Broken weathered branch stubs sprouting naturally off the fallen trunk
    const stubs = [
      { pt: logPath3D[1], len: 0.68, rx: 0.35, ry: 0.6, rz: -0.55 },
      { pt: logPath3D[2], len: 0.52, rx: -0.25, ry: 1.8, rz: 0.62 },
    ];
    for (const st of stubs) {
      const sg = new THREE.CylinderGeometry(0.032, 0.068, st.len, 8);
      sg.translate(0, st.len * 0.5, 0);
      const sm = new THREE.Mesh(sg, barkMat);
      sm.position.set(st.pt[0], st.pt[1] + 0.04, st.pt[2]);
      sm.rotation.set(st.rx, st.ry, st.rz);
      logGroup.add(sm);
    }
    ctx.add(logGroup);
  }

  // Stacked highland dry-stone cairn perched on a grassy right-bank knoll
  {
    const cairnZ = -1.5;
    const cairnX = streamX(cairnZ) + 5.6;
    const baseGround = hf.sampleHeight(cairnX, cairnZ);
    const cairnGroup = new THREE.Group();
    cairnGroup.name = "highland_stone_cairn";
    let curY = baseGround - 0.09;
    const tiers = [
      { r: 0.44, sy: 0.46, seed: 201 },
      { r: 0.35, sy: 0.44, seed: 202 },
      { r: 0.27, sy: 0.42, seed: 203 },
      { r: 0.20, sy: 0.44, seed: 204 },
      { r: 0.13, sy: 0.48, seed: 205 },
    ];
    for (const t of tiers) {
      const st = terrain.buildProceduralRock({
        radius: t.r,
        seed: t.seed,
        mat: mossyRockMat,
        lod: "near",
      });
      st.scale.set(1.12, t.sy, 1.05);
      st.position.set(
        cairnX + rng.range(-0.02, 0.02),
        curY,
        cairnZ + rng.range(-0.02, 0.02)
      );
      st.rotation.y = rng.range(0, Math.PI * 2);
      st.updateMatrixWorld(true);
      const box = new THREE.Box3().setFromObject(st);
      curY = box.max.y - 0.032;
      cairnGroup.add(st);
    }
    ctx.add(cairnGroup);
    staticExcludes.push({ kind: "circle", x: cairnX, z: cairnZ, radius: 1.5 });
  }

  // Foreground scattered sculpted granite rocks
  const nearRocksResult = terrain.scatterOnSurface({
    rng,
    surface: hf,
    bounds: { minX: -22, maxX: 22, minZ: -26, maxZ: 22 },
    count: 46,
    minDist: 1.85,
    itemRadius: 0.52,
    scaleRange: [0.65, 1.65],
    densityFn: (x, z) => {
      const dRiver = Math.abs(x - streamX(z));
      const hw = streamHalfWidth(z);
      if (dRiver < hw + 0.5) return 0;
      if (distToCamPathXZ(x, z) < 2.4) return 0;
      return dRiver < hw + 11.5 ? 0.92 : 0.5;
    },
    excludeZones: staticExcludes,
    alignToNormal: true,
    normalAlignStrength: 0.65,
    sinkBias: 0.14,
    createInstance: (pt, idx) =>
      terrain.buildProceduralRock({
        radius: 0.38,
        seed: 300 + idx,
        mat: mossyRockMat,
        lod: pt.lod,
      }),
  });
  ctx.add(nearRocksResult.group);
  for (const p of nearRocksResult.placements) {
    staticExcludes.push({ kind: "circle", x: p.x, z: p.z, radius: p.radius * 1.15 });
  }

  // =========================================================================
  // 3. Flowing Alpine Stream (`ocean_water` + `water_current`)
  // =========================================================================
  const waterMaskTex = makeDataTexture(
    512,
    512,
    (_px, _py, u, v) => {
      const x = -HALF_W + u * WORLD_SIZE;
      const z = -HALF_W + v * WORLD_SIZE;
      const bedY = valleyHeight(x, z);
      const waterDepth = Math.max(0, WATER_Y - bedY);

      const shallow = 0.22 + (1.0 - smoothstep(0.06, 0.72, waterDepth)) * 0.66;
      const nFoam = fbm2(x * 1.65, z * 1.15, 3, 15701);
      const shoreEdge = (1.0 - smoothstep(0.01, 0.14, waterDepth)) * smoothstep(0.35, 0.78, nFoam);
      const foam = Math.max(0, Math.min(0.22, shoreEdge * 0.22));

      return [srgbEncode(shallow) * 255, srgbEncode(foam) * 255, 0, 255];
    },
    { srgb: true, repeat: [1, 1] }
  );

  const waterMat = engineMaterial({
    name: "m15_alpine_stream_water",
    shadingModel: "ocean_water",
    map: waterMaskTex,
    color: [1.0, 1.0, 1.0],
    roughness: 0.055,
    uvScale: 1.0,
  });

  {
    const segW = 60;
    const segD = 60;
    const positions = new Float32Array((segW + 1) * (segD + 1) * 3);
    const normals = new Float32Array((segW + 1) * (segD + 1) * 3);
    const uvs = new Float32Array((segW + 1) * (segD + 1) * 2);
    const indices = [];
    for (let iz = 0; iz <= segD; iz++) {
      const vz = iz / segD;
      const z = -HALF_W + vz * WORLD_SIZE;
      for (let ix = 0; ix <= segW; ix++) {
        const vx = ix / segW;
        const x = -HALF_W + vx * WORLD_SIZE;
        const idx = iz * (segW + 1) + ix;
        positions[idx * 3] = x;
        positions[idx * 3 + 1] = WATER_Y;
        positions[idx * 3 + 2] = z;
        normals[idx * 3] = 0;
        normals[idx * 3 + 1] = 1;
        normals[idx * 3 + 2] = 0;
        uvs[idx * 2] = vx;
        uvs[idx * 2 + 1] = vz;
      }
    }
    for (let iz = 0; iz < segD; iz++) {
      for (let ix = 0; ix < segW; ix++) {
        const a = iz * (segW + 1) + ix;
        const b = a + 1;
        const c = a + (segW + 1);
        const d = c + 1;
        indices.push(a, c, b, b, c, d);
      }
    }
    const waterGeo = new THREE.BufferGeometry();
    waterGeo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    waterGeo.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
    waterGeo.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
    waterGeo.setIndex(indices);
    const waterMesh = new THREE.Mesh(waterGeo, waterMat);
    waterMesh.name = "alpine_stream_surface";
    ctx.add(waterMesh);
  }

  // =========================================================================
  // 4. Wide-Area Hardware GPU-Instanced Organic Forest, Shrubs, Reeds & Boulders
  // =========================================================================
  const camCorridorExclude = (minCamDist) => (x, z, r) => distToCamPathXZ(x, z) < minCamDist + r;
  const riverExclude = (extraMargin) => (x, z, r) =>
    Math.abs(x - streamX(z)) < streamHalfWidth(z) + extraMargin + r;

  // 4a. Hardware-instanced faceted granite boulders (real buildProceduralRock prototypes!)
  const instRocks = generateInstanceTransforms({
    count: 230,
    bounds: { minX: -54, maxX: 54, minZ: -56, maxZ: 38 },
    minSpacing: 2.6,
    seed: 15801,
    surface: hf,
    sinkBias: 0.24,
    scaleRange: [0.55, 1.55],
    alignToNormal: true,
    excludeZones: [...staticExcludes, riverExclude(0.8), camCorridorExclude(2.5)],
  });
  const instRockProto = terrain.buildProceduralRock({
    radius: 0.62,
    seed: 15801,
    mat: mossyRockMat,
    lod: "mid",
  });
  ctx.addInstancedMesh(instRockProto, {
    name: "highland_boulder",
    instances: instRocks,
    castShadow: true,
    maxDistanceM: 105.0,
    minScreenPx: 3.0,
  });

  // 4b. Asymmetric Multi-Branch Conifers (3 species x LOD0/LOD1 = 340+ wind-swaying real conifers!)
  const instTreesAll = generateInstanceTransforms({
    count: 350,
    bounds: { minX: -58, maxX: 58, minZ: -60, maxZ: 34 },
    minSpacing: 3.3,
    seed: 15812,
    surface: hf,
    sinkBias: 0.14,
    scaleRange: [0.82, 1.72],
    alignToNormal: false,
    excludeZones: [...staticExcludes, riverExclude(2.8), camCorridorExclude(3.8)],
  });

  const treeBuckets = [
    instTreesAll.filter((_, i) => i % 3 === 0),
    instTreesAll.filter((_, i) => i % 3 === 1),
    instTreesAll.filter((_, i) => i % 3 === 2),
  ];

  const spruceWind = windSway({
    amplitudeM: 0.14,
    frequencyHz: 0.72,
    stiffness: 1.28,
    heightExponent: 1.75,
  });

  const makeNeedleMat = (name, rgb) =>
    engineMaterial({
      name,
      shadingModel: "foliage_subsurface",
      procedural: "tactile_fabric",
      layers: {
        macroScale: 0.28,
        macroAlbedoVar: 0.18,
        macroRoughnessVar: 0.12,
        microScale: 24.0,
        microNormalStrength: 0.10,
        wearStrength: 0.0,
        dirtStrength: 0.18,
        dirtColor: [0.025, 0.045, 0.02],
        dustUpStrength: 0.0,
      },
      color: rgb,
      roughness: 0.88,
      uvScale: 4.0,
      doubleSided: true,
    });

  const speciesSpecs = [
    {
      name: "blue_spruce",
      seed: 15311,
      height: 6.8,
      baseRadius: 1.85,
      tiers: 9,
      mat: makeNeedleMat("m15_needles_spruce", [0.046, 0.102, 0.068]),
    },
    {
      name: "highland_fir",
      seed: 15322,
      height: 6.3,
      baseRadius: 2.05,
      tiers: 8,
      mat: makeNeedleMat("m15_needles_fir", [0.062, 0.122, 0.050]),
    },
    {
      name: "alpine_pine",
      seed: 15333,
      height: 5.9,
      baseRadius: 1.95,
      tiers: 8,
      mat: makeNeedleMat("m15_needles_pine", [0.082, 0.128, 0.046]),
    },
  ];

  for (let si = 0; si < speciesSpecs.length; si++) {
    const sp = speciesSpecs[si];
    const bucket = treeBuckets[si];
    const lod0 = terrain.buildProceduralConifer({
      seed: sp.seed,
      height: sp.height,
      baseRadius: sp.baseRadius,
      tiers: sp.tiers,
      matTrunk: barkMat,
      matFoliage: sp.mat,
      lod: "near",
    });
    ctx.addInstancedMesh(lod0, {
      name: `${sp.name}_lod0`,
      instances: bucket,
      castShadow: true,
      minDistanceM: 0.0,
      maxDistanceM: 56.0,
      windSway: spruceWind,
    });

    const lod1 = terrain.buildProceduralConifer({
      seed: sp.seed,
      height: sp.height,
      baseRadius: sp.baseRadius,
      tiers: sp.tiers,
      matTrunk: barkMat,
      matFoliage: sp.mat,
      lod: "far",
    });
    ctx.addInstancedMesh(lod1, {
      name: `${sp.name}_lod1`,
      instances: bucket,
      castShadow: true,
      minDistanceM: 56.0,
      maxDistanceM: 160.0,
      windSway: spruceWind,
    });
  }

  // 4c. Multi-Stem Organic Alpine Juniper & Heather Shrubs (no smooth gumdrop domes!)
  const instShrubs = generateInstanceTransforms({
    count: 185,
    bounds: { minX: -48, maxX: 48, minZ: -52, maxZ: 32 },
    minSpacing: 2.3,
    seed: 15823,
    surface: hf,
    sinkBias: 0.08,
    scaleRange: [0.65, 1.32],
    alignToNormal: false,
    excludeZones: [...staticExcludes, riverExclude(1.5), camCorridorExclude(2.5)],
  });

  const shrubWind = windSway({
    amplitudeM: 0.10,
    frequencyHz: 1.18,
    stiffness: 0.92,
    heightExponent: 1.45,
  });

  const shrubMatA = makeNeedleMat("m15_shrub_juniper", [0.072, 0.125, 0.048]);
  const shrubMatB = makeNeedleMat("m15_shrub_heather", [0.115, 0.118, 0.052]);

  ctx.addInstancedMesh(
    terrain.buildProceduralShrub({ seed: 15411, radius: 0.78, height: 0.72, matFoliage: shrubMatA, lod: "near" }),
    {
      name: "alpine_juniper",
      instances: instShrubs.filter((_, i) => i % 2 === 0),
      castShadow: true,
      maxDistanceM: 72.0,
      minScreenPx: 3.0,
      windSway: shrubWind,
    }
  );
  ctx.addInstancedMesh(
    terrain.buildProceduralShrub({ seed: 15422, radius: 0.72, height: 0.64, matFoliage: shrubMatB, lod: "near" }),
    {
      name: "alpine_heather",
      instances: instShrubs.filter((_, i) => i % 2 === 1),
      castShadow: true,
      maxDistanceM: 72.0,
      minScreenPx: 3.0,
      windSway: shrubWind,
    }
  );

  // 4d. Arching Streamside Sedge & Reed Tufts (replaces stiff straight polygon spikes!)
  const instReedTufts = generateInstanceTransforms({
    count: 280,
    bounds: { minX: -28, maxX: 28, minZ: -40, maxZ: 26 },
    minSpacing: 0.68,
    seed: 15834,
    surface: hf,
    sinkBias: 0.03,
    scaleRange: [0.72, 1.35],
    alignToNormal: false,
    excludeZones: [
      ...staticExcludes,
      (x, z, r) => {
        const d = Math.abs(x - streamX(z));
        const hw = streamHalfWidth(z);
        return d < hw + 0.06 + r * 0.25 || d > hw + 3.6;
      },
      camCorridorExclude(1.25),
    ],
  });

  const reedWind = windSway({
    amplitudeM: 0.16,
    frequencyHz: 1.75,
    stiffness: 0.60,
    heightExponent: 1.35,
  });

  const reedMatA = engineMaterial({
    name: "m15_sedge_green",
    shadingModel: "foliage_subsurface",
    color: [0.085, 0.140, 0.048],
    roughness: 0.78,
    doubleSided: true,
  });
  const reedMatB = engineMaterial({
    name: "m15_sedge_golden",
    shadingModel: "foliage_subsurface",
    color: [0.145, 0.148, 0.056],
    roughness: 0.80,
    doubleSided: true,
  });

  ctx.addInstancedMesh(
    terrain.buildProceduralReedCluster({ seed: 15511, blades: 13, radius: 0.26, height: 0.82, mat: reedMatA }),
    {
      name: "streamside_reed_a",
      instances: instReedTufts.filter((_, i) => i % 2 === 0),
      castShadow: false,
      maxDistanceM: 46.0,
      minScreenPx: 3.0,
      windSway: reedWind,
    }
  );
  ctx.addInstancedMesh(
    terrain.buildProceduralReedCluster({ seed: 15522, blades: 11, radius: 0.24, height: 0.68, mat: reedMatB }),
    {
      name: "streamside_reed_b",
      instances: instReedTufts.filter((_, i) => i % 2 === 1),
      castShadow: false,
      maxDistanceM: 46.0,
      minScreenPx: 3.0,
      windSway: reedWind,
    }
  );
}
