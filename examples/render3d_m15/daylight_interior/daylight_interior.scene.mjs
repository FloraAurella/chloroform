/**
 * M15 Production Acceptance — Scene A: Daylight Interior (`daylight_interior`)
 * Upgraded with:
 * - Solid-grain `walnut_furniture` for desk/chair/credenza/frame (plank `dark_walnut_wood` on floor)
 * - Authentic `woven_linen` + `tactile_fabric` on rug, armchair, cushion & pleated drapery curtains
 * - Grounded sunlit exterior courtyard beyond window (granite patio, stucco garden wall, cedar trellis & greenery)
 * - Seated warm desk lamp bulb inside brass shade + sketchbook/pen tabletop storytelling props
 */
export default async function buildScene(ctx) {
  const { THREE, geo, terrain, engineMaterial } = ctx;

  const box = (w, h, d, r = 0.01) => geo.createRoundedBox(w, h, d, { radius: r, segments: 2 });
  const lathe = (pts, segs = 52) =>
    new THREE.LatheGeometry(
      pts.map(([r, y]) => new THREE.Vector2(r, y)),
      segs
    );

  // Materials (all valid engine procedural & surfacePreset names)
  const oakFloorMat = engineMaterial({
    name: "m15a_oak_floor",
    procedural: "dark_walnut_wood",
    surfacePreset: "weathered_wood",
    layers: { wearStrength: 0.12, dirtStrength: 0.08 },
    color: [0.76, 0.62, 0.45],
    roughness: 0.42,
    uvScale: 2.6,
  });

  const plasterWallMat = engineMaterial({
    name: "m15a_plaster_wall",
    procedural: "studio_plaster",
    surfacePreset: "aged_concrete",
    layers: { wearStrength: 0.04, dirtStrength: 0.12, wallFootHeight: 0.35, wallFootStrength: 0.14 },
    color: [0.88, 0.86, 0.82],
    roughness: 0.88,
    uvScale: 2.2,
  });

  const trimWoodMat = engineMaterial({
    name: "m15a_white_trim",
    procedural: "studio_plaster",
    color: [0.91, 0.90, 0.87],
    roughness: 0.52,
    uvScale: 1.5,
  });

  // Continuous hand-rubbed walnut furniture grain (no floor-plank tile seams!)
  const deskWalnutMat = engineMaterial({
    name: "m15a_desk_walnut",
    procedural: "walnut_furniture",
    surfacePreset: "weathered_wood",
    layers: { wearStrength: 0.10, dirtStrength: 0.06 },
    color: [0.78, 0.62, 0.46],
    roughness: 0.34,
    uvScale: 1.2,
  });

  const linenFabricMat = engineMaterial({
    name: "m15a_linen_fabric",
    procedural: "woven_linen",
    surfacePreset: "tactile_fabric",
    layers: { wearStrength: 0.0, dirtStrength: 0.06 },
    color: [0.82, 0.79, 0.74],
    roughness: 0.92,
    uvScale: 4.5,
  });

  const curtainLinenMat = engineMaterial({
    name: "m15a_curtain_linen",
    procedural: "woven_linen",
    surfacePreset: "tactile_fabric",
    layers: { wearStrength: 0.0, dirtStrength: 0.04 },
    color: [0.88, 0.85, 0.80],
    roughness: 0.90,
    uvScale: 3.8,
    doubleSided: true,
  });

  const rugWoolMat = engineMaterial({
    name: "m15a_wool_rug",
    procedural: "woven_linen",
    surfacePreset: "tactile_fabric",
    layers: { wearStrength: 0.0, dirtStrength: 0.10 },
    color: [0.56, 0.59, 0.62],
    roughness: 0.95,
    uvScale: 7.5,
  });

  const cushionRustMat = engineMaterial({
    name: "m15a_cushion_rust",
    procedural: "woven_linen",
    surfacePreset: "tactile_fabric",
    layers: { wearStrength: 0.0, dirtStrength: 0.05 },
    color: [0.70, 0.35, 0.24],
    roughness: 0.90,
    uvScale: 5.5,
  });

  const brassMat = engineMaterial({
    name: "m15a_brushed_brass",
    procedural: "brushed_brass",
    color: [0.94, 0.78, 0.44],
    roughness: 0.18,
    metallic: 0.96,
  });

  const lampBulbMat = engineMaterial({
    name: "m15a_warm_bulb",
    color: [1.0, 0.88, 0.66],
    emissive: [1.0, 0.82, 0.52],
    emissiveStrength: 12.0,
    roughness: 0.2,
  });

  const darkSteelMat = engineMaterial({
    name: "m15a_dark_steel",
    procedural: "brushed_metal",
    color: [0.16, 0.17, 0.18],
    roughness: 0.34,
    metallic: 0.90,
  });

  const glassMat = engineMaterial({
    name: "m15a_crystal_glass",
    shadingModel: "clearcoat_glass",
    surfacePreset: "architectural_glass",
    color: [0.92, 0.98, 0.97],
    roughness: 0.025,
    ior: 1.52,
    transmission: 0.96,
    absorptionDistance: 0.55,
  });

  const ceramicMat = engineMaterial({
    name: "m15a_ceramic",
    color: [0.89, 0.86, 0.81],
    roughness: 0.36,
    clearcoat: 0.55,
    clearcoatRoughness: 0.14,
  });

  const bookNavyMat = engineMaterial({
    name: "m15a_book_navy",
    procedural: "tactile_fabric",
    color: [0.18, 0.26, 0.38],
    roughness: 0.80,
    uvScale: 4.0,
  });
  const bookSageMat = engineMaterial({
    name: "m15a_book_sage",
    procedural: "tactile_fabric",
    color: [0.32, 0.42, 0.34],
    roughness: 0.82,
    uvScale: 4.0,
  });
  const pagesMat = engineMaterial({
    name: "m15a_book_pages",
    color: [0.93, 0.90, 0.84],
    roughness: 0.90,
  });
  const marbleMat = engineMaterial({
    name: "m15a_marble_tray",
    procedural: "polished_marble",
    color: [0.92, 0.90, 0.87],
    roughness: 0.18,
    uvScale: 1.5,
  });

  // Exterior courtyard materials
  const courtyardWallMat = engineMaterial({
    name: "m15a_courtyard_wall",
    procedural: "cracked_plaster",
    surfacePreset: "aged_concrete",
    layers: { wearStrength: 0.12, dirtStrength: 0.24, wallFootHeight: 0.55, wallFootStrength: 0.28 },
    color: [0.82, 0.75, 0.65],
    roughness: 0.86,
    uvScale: 1.6,
  });
  const patioPaverMat = engineMaterial({
    name: "m15a_patio_pavers",
    procedural: "granite_paver",
    color: [0.64, 0.60, 0.55],
    roughness: 0.76,
    uvScale: 2.2,
  });
  const courtyardFoliageMat = engineMaterial({
    name: "m15a_courtyard_foliage",
    shadingModel: "foliage_subsurface",
    color: [0.14, 0.25, 0.11],
    roughness: 0.82,
    doubleSided: true,
  });
  const courtyardBarkMat = engineMaterial({
    name: "m15a_courtyard_bark",
    procedural: "walnut_furniture",
    color: [0.34, 0.25, 0.18],
    roughness: 0.90,
    uvScale: 2.0,
  });

  const root = new THREE.Group();
  const add = (geom, mat, x, y, z, rx = 0, ry = 0, rz = 0) => {
    const m = new THREE.Mesh(geom, mat);
    m.position.set(x, y, z);
    m.rotation.set(rx, ry, rz);
    root.add(m);
    return m;
  };

  // =========================================================================
  // 1. Room Shell (x in [-3.2..3.2], z in [-3.2..3.8], y in [0..3.1])
  // =========================================================================
  add(box(6.8, 0.16, 7.4, 0.005), oakFloorMat, 0.0, -0.08, 0.3);
  add(box(6.8, 0.18, 7.4, 0.005), plasterWallMat, 0.0, 3.19, 0.3);
  add(box(6.8, 3.1, 0.24, 0.008), plasterWallMat, 0.0, 1.55, -3.2);
  add(box(0.24, 3.1, 7.4, 0.008), plasterWallMat, 3.2, 1.55, 0.3);
  add(box(6.8, 3.1, 0.24, 0.008), plasterWallMat, 0.0, 1.55, 3.9);

  // Left exterior wall (-X) with recessed daylight window opening (z in [-1.85..0.55], y in [0.82..2.52])
  add(box(0.30, 3.1, 1.50, 0.008), plasterWallMat, -3.2, 1.55, -2.6);
  add(box(0.30, 3.1, 3.45, 0.008), plasterWallMat, -3.2, 1.55, 2.275);
  add(box(0.30, 0.82, 2.45, 0.008), plasterWallMat, -3.2, 0.41, -0.65);
  add(box(0.30, 0.58, 2.45, 0.008), plasterWallMat, -3.2, 2.81, -0.65);

  // Architectural window trim, projecting sill, dark bronze casement sash & mullions
  add(box(0.42, 0.055, 2.58, 0.006), trimWoodMat, -3.14, 0.82, -0.65);
  add(box(0.14, 1.70, 0.06, 0.005), darkSteelMat, -3.2, 1.67, -1.82);
  add(box(0.14, 1.70, 0.06, 0.005), darkSteelMat, -3.2, 1.67, 0.52);
  add(box(0.14, 0.06, 2.40, 0.005), darkSteelMat, -3.2, 2.49, -0.65);
  add(box(0.14, 0.06, 2.40, 0.005), darkSteelMat, -3.2, 0.86, -0.65);
  add(box(0.08, 1.66, 0.055, 0.004), darkSteelMat, -3.2, 1.67, -0.65);
  add(box(0.06, 0.04, 2.34, 0.003), darkSteelMat, -3.2, 1.88, -0.65);

  // Baseboards & ceiling cornice
  add(box(6.4, 0.12, 0.035, 0.004), trimWoodMat, 0.0, 0.06, -3.06);
  add(box(0.035, 0.12, 7.0, 0.004), trimWoodMat, 3.06, 0.06, 0.3);
  add(box(6.4, 0.09, 0.07, 0.006), trimWoodMat, 0.0, 3.05, -3.05);

  // Softly pleated wavy linen drapery curtains flanking window
  const makeCurtainPanel = (zCenter, width = 0.34, height = 2.74) => {
    const segsZ = 28;
    const segsY = 14;
    const positions = [];
    const uvs = [];
    const indices = [];
    for (let iy = 0; iy <= segsY; iy++) {
      const vy = iy / segsY;
      const y = 0.03 + vy * height;
      // Curtain drapes slightly wider toward bottom hem
      const drapeFlare = 1.0 + (1.0 - vy) * 0.18;
      for (let iz = 0; iz <= segsZ; iz++) {
        const vz = iz / segsZ;
        const localZ = (vz - 0.5) * width * drapeFlare;
        const pleat = Math.sin(vz * Math.PI * 6.0) * 0.038 * (0.75 + 0.25 * (1.0 - vy));
        positions.push(-2.96 + pleat, y, zCenter + localZ);
        uvs.push(vz * 1.4, vy * 2.6);
      }
    }
    for (let iy = 0; iy < segsY; iy++) {
      for (let iz = 0; iz < segsZ; iz++) {
        const a = iy * (segsZ + 1) + iz;
        const b = a + 1;
        const c = a + (segsZ + 1);
        const d = c + 1;
        indices.push(a, c, b, b, c, d);
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(positions), 3));
    g.setAttribute("uv", new THREE.BufferAttribute(new Float32Array(uvs), 2));
    g.setIndex(indices);
    g.computeVertexNormals();
    return new THREE.Mesh(g, curtainLinenMat);
  };
  root.add(makeCurtainPanel(-2.06));
  root.add(makeCurtainPanel(0.76));
  add(new THREE.CylinderGeometry(0.014, 0.014, 3.25, 16), darkSteelMat, -2.96, 2.78, -0.65, Math.PI / 2, 0, 0);

  // =========================================================================
  // 2. Woven Wool Rug, Solid Walnut Writing Desk & Desk Chair
  // =========================================================================
  add(box(2.9, 0.016, 2.2, 0.006), rugWoolMat, -0.35, 0.008, -0.45);

  const dx = -0.65, dz = -0.95;
  add(box(1.75, 0.045, 0.86, 0.009), deskWalnutMat, dx, 0.728, dz);
  add(box(1.56, 0.11, 0.74, 0.006), deskWalnutMat, dx, 0.655, dz);
  add(box(0.14, 0.016, 0.025, 0.004), brassMat, dx - 0.36, 0.655, dz + 0.38);
  add(box(0.14, 0.016, 0.025, 0.004), brassMat, dx + 0.36, 0.655, dz + 0.38);
  for (const lx of [-0.76, 0.76]) {
    for (const lz of [-0.34, 0.34]) {
      add(new THREE.CylinderGeometry(0.028, 0.019, 0.71, 18), deskWalnutMat, dx + lx, 0.355, dz + lz);
    }
  }
  add(box(0.56, 0.007, 0.88, 0.003), linenFabricMat, dx + 0.42, 0.754, dz);

  // Mid-century wood & linen desk chair tucked at angle
  const chair = new THREE.Group();
  chair.position.set(dx + 0.05, 0.0, dz + 0.68);
  chair.rotation.y = 0.28;
  const cAdd = (g, m, x, y, z, rx = 0, ry = 0, rz = 0) => {
    const mesh = new THREE.Mesh(g, m);
    mesh.position.set(x, y, z);
    mesh.rotation.set(rx, ry, rz);
    chair.add(mesh);
  };
  cAdd(box(0.48, 0.055, 0.46, 0.014), linenFabricMat, 0, 0.45, 0);
  cAdd(box(0.50, 0.03, 0.48, 0.008), deskWalnutMat, 0, 0.415, 0);
  cAdd(box(0.46, 0.22, 0.045, 0.014), deskWalnutMat, 0, 0.76, 0.21, -0.10, 0, 0);
  for (const lx of [-0.21, 0.21]) {
    cAdd(new THREE.CylinderGeometry(0.02, 0.015, 0.42, 14), deskWalnutMat, lx, 0.21, -0.19);
    cAdd(new THREE.CylinderGeometry(0.02, 0.015, 0.84, 14), deskWalnutMat, lx, 0.42, 0.20, -0.05, 0, 0);
  }
  root.add(chair);

  // =========================================================================
  // 3. Tabletop Hero Props (Glass Tumbler, Brass Lamp + Warm Bulb, Mug, Books, Sketchbook)
  // =========================================================================
  const ty = 0.75;
  add(box(0.44, 0.014, 0.28, 0.005), marbleMat, dx - 0.16, ty + 0.007, dz + 0.08);

  const tumblerGeom = lathe(
    [
      [0.0, 0.0],
      [0.038, 0.0],
      [0.044, 0.115],
      [0.040, 0.115],
      [0.034, 0.014],
      [0.0, 0.014],
    ],
    48
  );
  const tumbler = new THREE.Mesh(tumblerGeom, glassMat);
  tumbler.position.set(dx - 0.25, ty + 0.014, dz + 0.09);
  root.add(tumbler);

  const mugGeom = lathe(
    [
      [0.0, 0.0],
      [0.040, 0.0],
      [0.044, 0.092],
      [0.038, 0.092],
      [0.035, 0.010],
      [0.0, 0.010],
    ],
    40
  );
  const mug = new THREE.Mesh(mugGeom, ceramicMat);
  mug.position.set(dx - 0.06, ty + 0.014, dz + 0.05);
  root.add(mug);
  const handle = new THREE.Mesh(new THREE.TorusGeometry(0.026, 0.006, 12, 24, Math.PI), ceramicMat);
  handle.position.set(dx - 0.018, ty + 0.060, dz + 0.05);
  handle.rotation.z = -Math.PI / 2;
  root.add(handle);

  // Brushed Brass Architect Desk Lamp + seated warm glowing bulb inside shade
  const lx = dx - 0.62, lz = dz - 0.20;
  add(new THREE.CylinderGeometry(0.095, 0.105, 0.028, 36), brassMat, lx, ty + 0.014, lz);
  add(new THREE.CylinderGeometry(0.011, 0.013, 0.36, 20), brassMat, lx, ty + 0.19, lz, 0, 0, -0.22);
  add(new THREE.CylinderGeometry(0.010, 0.011, 0.30, 20), brassMat, lx + 0.11, ty + 0.42, lz + 0.04, 0.18, 0, -0.78);
  const shadeGeom = lathe(
    [
      [0.025, 0.13],
      [0.062, 0.11],
      [0.112, 0.0],
      [0.105, 0.0],
      [0.056, 0.10],
      [0.022, 0.12],
    ],
    40
  );
  const shade = new THREE.Mesh(shadeGeom, brassMat);
  shade.position.set(lx + 0.22, ty + 0.36, lz + 0.08);
  shade.rotation.z = 0.22;
  root.add(shade);
  add(new THREE.SphereGeometry(0.022, 20, 14), lampBulbMat, lx + 0.22, ty + 0.405, lz + 0.08);

  // Stacked hardcover books + open notebook + brass pen + sphere paperweight
  add(box(0.24, 0.032, 0.17, 0.004), bookNavyMat, dx + 0.40, ty + 0.023, dz - 0.16, 0, 0.14, 0);
  add(box(0.23, 0.024, 0.16, 0.002), pagesMat, dx + 0.40, ty + 0.023, dz - 0.16, 0, 0.14, 0);
  add(box(0.21, 0.028, 0.15, 0.004), bookSageMat, dx + 0.41, ty + 0.053, dz - 0.15, 0, -0.18, 0);
  add(new THREE.SphereGeometry(0.042, 36, 24), brassMat, dx + 0.44, ty + 0.109, dz - 0.14);
  // Open cream sketchbook + brass fountain pen
  add(box(0.32, 0.009, 0.22, 0.002), pagesMat, dx + 0.42, ty + 0.012, dz + 0.15, 0, -0.09, 0);
  add(new THREE.CylinderGeometry(0.005, 0.004, 0.15, 12), brassMat, dx + 0.50, ty + 0.021, dz + 0.17, 0, 0.35, Math.PI / 2);

  // =========================================================================
  // 4. Linen Reading Armchair, Rust Cushion & Back-Wall Walnut Credenza + Framed Art
  // =========================================================================
  const arm = new THREE.Group();
  arm.position.set(1.62, 0.0, -0.45);
  arm.rotation.y = -0.62;
  const aAdd = (g, m, x, y, z, rx = 0, ry = 0, rz = 0) => {
    const mesh = new THREE.Mesh(g, m);
    mesh.position.set(x, y, z);
    mesh.rotation.set(rx, ry, rz);
    arm.add(mesh);
  };
  aAdd(box(0.76, 0.18, 0.72, 0.045), linenFabricMat, 0, 0.36, 0);
  aAdd(box(0.76, 0.56, 0.18, 0.045), linenFabricMat, 0, 0.68, -0.29, -0.12, 0, 0);
  aAdd(box(0.14, 0.34, 0.72, 0.035), linenFabricMat, -0.35, 0.50, 0);
  aAdd(box(0.14, 0.34, 0.72, 0.035), linenFabricMat, 0.35, 0.50, 0);
  aAdd(box(0.38, 0.32, 0.12, 0.04), cushionRustMat, -0.06, 0.60, -0.12, -0.22, 0.15, 0.08);
  for (const ax of [-0.30, 0.30]) {
    for (const az of [-0.26, 0.26]) {
      aAdd(new THREE.CylinderGeometry(0.025, 0.018, 0.26, 14), deskWalnutMat, ax, 0.13, az);
    }
  }
  root.add(arm);

  // Back-wall walnut credenza with cabinet door reveal seams + brass pulls
  add(box(2.1, 0.64, 0.44, 0.012), deskWalnutMat, 0.65, 0.48, -2.84);
  for (const doorX of [0.12, 0.65, 1.18]) {
    add(box(0.012, 0.52, 0.016, 0.002), darkSteelMat, doorX - 0.26, 0.48, -2.618);
    add(box(0.09, 0.014, 0.020, 0.003), brassMat, doorX, 0.62, -2.61);
  }
  for (const cx of [-0.30, 1.60]) {
    for (const cz of [-2.98, -2.70]) {
      add(new THREE.CylinderGeometry(0.02, 0.015, 0.16, 14), darkSteelMat, cx, 0.08, cz);
    }
  }
  // Framed minimalist relief print on back wall
  add(box(1.18, 0.86, 0.04, 0.006), deskWalnutMat, 0.65, 1.68, -3.05);
  add(box(1.06, 0.74, 0.025, 0.003), linenFabricMat, 0.65, 1.68, -3.03);
  add(box(0.32, 0.46, 0.012, 0.004), cushionRustMat, 0.86, 1.66, -3.012);
  add(new THREE.TorusGeometry(0.18, 0.018, 16, 40), brassMat, 0.50, 1.68, -3.00);

  // =========================================================================
  // 5. Sunlit Exterior Courtyard Beyond Window (Grounded Architectural Depth)
  // =========================================================================
  add(box(9.5, 0.20, 26.0, 0.01), patioPaverMat, -7.8, -0.10, -4.0);
  // Warm sunlit courtyard garden wall & coping ledge (spans full window sightline with zero gap)
  add(box(0.35, 3.6, 26.0, 0.02), courtyardWallMat, -10.8, 1.80, -4.0);
  add(box(0.46, 0.09, 26.0, 0.015), trimWoodMat, -10.8, 3.64, -4.0);
  // Low stone planter bench along courtyard wall
  add(box(1.1, 0.55, 12.0, 0.02), courtyardWallMat, -10.1, 0.275, -3.5);
  // Cedar courtyard vertical pergola slats (warm depth framing without blocking sun rays)
  for (let pz = -9.0; pz <= 2.4; pz += 0.42) {
    add(box(0.06, 3.4, 0.09, 0.006), deskWalnutMat, -10.52, 1.75, pz);
  }
  // Courtyard evergreen shrubs & a sunlit cypress/conifer peeking above the garden wall
  const shrub1 = terrain.buildProceduralShrub({
    seed: 15101,
    radius: 0.95,
    height: 1.05,
    matFoliage: courtyardFoliageMat,
    lod: "near",
  });
  shrub1.position.set(-9.5, 0.52, -2.4);
  root.add(shrub1);

  const shrub2 = terrain.buildProceduralShrub({
    seed: 15102,
    radius: 0.85,
    height: 0.92,
    matFoliage: courtyardFoliageMat,
    lod: "near",
  });
  shrub2.position.set(-9.4, 0.52, 0.4);
  root.add(shrub2);

  const gardenTree = terrain.buildProceduralConifer({
    seed: 15103,
    height: 5.4,
    baseRadius: 1.45,
    tiers: 7,
    matTrunk: courtyardBarkMat,
    matFoliage: courtyardFoliageMat,
    lod: "near",
  });
  gardenTree.position.set(-11.8, 0.0, -3.6);
  root.add(gardenTree);

  ctx.add(root);
}
