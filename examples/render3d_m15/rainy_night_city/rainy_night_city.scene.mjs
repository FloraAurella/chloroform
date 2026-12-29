/**
 * M15 Production Acceptance — Scene B: Rainy Night City (`rainy_night_city`)
 * Upgraded with:
 * - Zero-polka-dot wet basalt asphalt with organic world-space puddles & rain ripples
 * - Detailed multi-part commuter sedans (grounded rubber tires, alloy rims, sloped windshields,
 *   roof pillars, grilles, separate twin headlights/taillights, mirrors & license plates) exported via `addInstancedMesh` + keyframes
 * - Closed urban skyline & far intersection gantry at z = -44..-62 (no empty grey horizon void!)
 * - Clean crosswalk/centerline spacing, recessed shop interiors & curb storm-drain grates
 */
export default async function buildScene(ctx) {
  const { THREE, geo, engineMaterial } = ctx;

  const box = (w, h, d, r = 0.014) => geo.createRoundedBox(w, h, d, { radius: r, segments: 2 });

  // Materials
  const wetAsphaltMat = engineMaterial({
    name: "m15b_wet_asphalt",
    procedural: "wet_asphalt",
    surfacePreset: "wet_asphalt_road",
    layers: { wetness: 0.92, puddleStrength: 0.88, puddleLevel: 0.50, porosity: 0.72 },
    color: [0.36, 0.37, 0.40],
    roughness: 0.24,
    uvScale: 2.0,
  });

  const sidewalkConcreteMat = engineMaterial({
    name: "m15b_wet_sidewalk",
    procedural: "granite_paver",
    surfacePreset: "aged_concrete",
    layers: { wetness: 0.75, puddleStrength: 0.42, dirtStrength: 0.38 },
    color: [0.46, 0.47, 0.49],
    roughness: 0.44,
    uvScale: 2.6,
  });

  const overpassConcreteMat = engineMaterial({
    name: "m15b_overpass_concrete",
    procedural: "weathered_concrete",
    surfacePreset: "aged_concrete",
    layers: { wearStrength: 0.24, dirtStrength: 0.44, wallFootHeight: 1.2, wallFootStrength: 0.40 },
    color: [0.42, 0.43, 0.45],
    roughness: 0.82,
    uvScale: 1.6,
  });

  const brickMat = engineMaterial({
    name: "m15b_city_brick",
    procedural: "red_brick",
    surfacePreset: "aged_concrete",
    layers: { wearStrength: 0.22, dirtStrength: 0.38, wetness: 0.35 },
    color: [0.58, 0.42, 0.36],
    roughness: 0.74,
    uvScale: 2.2,
  });

  const darkMetalMat = engineMaterial({
    name: "m15b_dark_metal",
    procedural: "brushed_metal",
    surfacePreset: "painted_rusted_metal",
    layers: { wearStrength: 0.22, wetness: 0.45 },
    color: [0.16, 0.18, 0.21],
    roughness: 0.32,
    metallic: 0.88,
  });

  const shutterMetalMat = engineMaterial({
    name: "m15b_shutter_steel",
    procedural: "corrugated_metal",
    color: [0.34, 0.36, 0.39],
    roughness: 0.46,
    metallic: 0.76,
    uvScale: 1.8,
  });

  const glassShopMat = engineMaterial({
    name: "m15b_shop_glass",
    shadingModel: "clearcoat_glass",
    surfacePreset: "architectural_glass",
    color: [0.82, 0.90, 0.96],
    roughness: 0.04,
    ior: 1.52,
    transmission: 0.92,
    absorptionDistance: 1.2,
  });

  const neonCyanMat = engineMaterial({
    name: "m15b_neon_cyan",
    color: [0.18, 0.92, 1.0],
    emissive: [0.18, 0.92, 1.0],
    emissiveStrength: 9.5,
    roughness: 0.2,
  });
  const neonAmberMat = engineMaterial({
    name: "m15b_neon_amber",
    color: [1.0, 0.52, 0.16],
    emissive: [1.0, 0.52, 0.16],
    emissiveStrength: 8.5,
    roughness: 0.2,
  });
  const neonMagentaMat = engineMaterial({
    name: "m15b_neon_magenta",
    color: [1.0, 0.18, 0.52],
    emissive: [1.0, 0.18, 0.52],
    emissiveStrength: 8.0,
    roughness: 0.2,
  });
  const signalGreenMat = engineMaterial({
    name: "m15b_signal_green",
    color: [0.15, 1.0, 0.48],
    emissive: [0.15, 1.0, 0.48],
    emissiveStrength: 10.0,
    roughness: 0.15,
  });
  const warmShopBackMat = engineMaterial({
    name: "m15b_warm_interior",
    color: [1.0, 0.78, 0.48],
    emissive: [1.0, 0.72, 0.40],
    emissiveStrength: 2.4,
    roughness: 0.6,
  });
  const farWindowLitMat = engineMaterial({
    name: "m15b_far_office_lit",
    color: [0.95, 0.84, 0.64],
    emissive: [0.95, 0.80, 0.56],
    emissiveStrength: 1.8,
    roughness: 0.5,
  });
  const stripeWhiteMat = engineMaterial({
    name: "m15b_road_paint",
    color: [0.78, 0.76, 0.70],
    roughness: 0.48,
  });
  const farTowerMat = engineMaterial({
    name: "m15b_far_skyline",
    procedural: "weathered_concrete",
    color: [0.14, 0.16, 0.20],
    roughness: 0.82,
    uvScale: 1.2,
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
  // 1. Wet Asphalt Roadway (z in [-58..24]) + Sidewalks + Clean Crosswalk + Storm Grates
  // =========================================================================
  add(box(12.0, 0.20, 86.0, 0.006), wetAsphaltMat, 0.0, -0.10, -17.0);
  add(box(5.4, 0.20, 86.0, 0.015), sidewalkConcreteMat, -7.8, 0.08, -17.0);
  add(box(5.4, 0.20, 86.0, 0.015), sidewalkConcreteMat, 7.8, 0.08, -17.0);
  // Dashed road centerline (cleanly stops outside the crosswalk at z = -2.5!)
  for (let z = -42; z <= 18; z += 4.2) {
    if (Math.abs(z + 2.5) < 2.4) continue;
    add(box(0.14, 0.010, 2.0, 0.002), stripeWhiteMat, 0.0, 0.004, z);
  }
  for (let i = -4; i <= 4; i++) {
    add(box(0.46, 0.010, 2.4, 0.002), stripeWhiteMat, i * 0.95, 0.004, -2.5);
  }
  // Curb storm drain grates
  for (const gz of [5.0, -7.5, -21.0]) {
    for (const side of [-1, 1]) {
      add(box(0.42, 0.014, 0.72, 0.003), darkMetalMat, side * 4.82, 0.005, gz);
    }
  }

  // =========================================================================
  // 2. Elevated Concrete Highway Overpass Crossing at z = -12.0
  // =========================================================================
  add(box(28.0, 1.35, 7.6, 0.04), overpassConcreteMat, 0.0, 6.2, -12.0);
  add(box(28.0, 0.85, 0.35, 0.02), overpassConcreteMat, 0.0, 7.25, -8.35);
  add(box(28.0, 0.85, 0.35, 0.02), overpassConcreteMat, 0.0, 7.25, -15.65);
  for (const px of [-6.4, 6.4]) {
    add(box(1.35, 5.8, 1.35, 0.05), overpassConcreteMat, px, 2.9, -10.0);
    add(box(1.35, 5.8, 1.35, 0.05), overpassConcreteMat, px, 2.9, -14.0);
    add(box(1.65, 0.55, 5.6, 0.04), overpassConcreteMat, px, 5.55, -12.0);
  }

  // =========================================================================
  // 3. Multi-Material Commercial Facades + Recessed Shop Interior Silhouette Depth
  // =========================================================================
  const buildBlock = (side, zCenter, bHeight, facadeMat, neonMat, litShop) => {
    const xFace = side * 9.6;
    const inward = -side;
    add(box(3.8, bHeight, 8.2, 0.03), facadeMat, xFace + side * 1.9, bHeight * 0.5, zCenter);
    add(box(1.35, 0.14, 7.8, 0.015), darkMetalMat, xFace + inward * 0.65, 3.18, zCenter);
    if (litShop) {
      add(box(0.18, 2.55, 5.6, 0.01), warmShopBackMat, xFace + side * 0.48, 1.55, zCenter);
      // Interior dark counter & shelf silhouettes visible through storefront glass
      add(box(0.32, 0.92, 4.8, 0.01), darkMetalMat, xFace + side * 0.24, 0.66, zCenter);
      add(box(0.14, 0.06, 4.6, 0.005), darkMetalMat, xFace + side * 0.36, 1.75, zCenter);
      add(box(0.06, 2.65, 5.8, 0.005), glassShopMat, xFace + inward * 0.05, 1.55, zCenter);
      for (const mz of [-2.85, -0.95, 0.95, 2.85]) {
        add(box(0.12, 2.7, 0.08, 0.005), darkMetalMat, xFace + inward * 0.08, 1.55, zCenter + mz);
      }
    } else {
      add(box(0.14, 2.65, 5.4, 0.01), shutterMetalMat, xFace + inward * 0.04, 1.52, zCenter);
    }
    // Projecting vertical neon sign box with mounting brackets
    add(box(0.85, 0.06, 0.06, 0.005), darkMetalMat, xFace + inward * 0.44, 5.45, zCenter + 1.8);
    add(box(0.85, 0.06, 0.06, 0.005), darkMetalMat, xFace + inward * 0.44, 4.05, zCenter + 1.8);
    add(box(0.24, 2.4, 0.85, 0.015), darkMetalMat, xFace + inward * 0.92, 4.75, zCenter + 1.8);
    add(box(0.28, 2.1, 0.68, 0.01), neonMat, xFace + inward * 0.92, 4.75, zCenter + 1.8);
    add(box(0.14, 0.22, 4.6, 0.01), neonMat, xFace + inward * 0.18, 3.44, zCenter);
    for (const wz of [-2.2, 0.0, 2.2]) {
      add(box(0.12, 1.5, 1.15, 0.01), darkMetalMat, xFace + inward * 0.02, 5.6, zCenter + wz);
      add(box(0.05, 1.38, 1.02, 0.004), glassShopMat, xFace + inward * 0.06, 5.6, zCenter + wz);
    }
  };

  buildBlock(-1, 2.5, 10.5, brickMat, neonCyanMat, true);
  buildBlock(-1, -6.0, 9.2, overpassConcreteMat, neonAmberMat, true);
  buildBlock(-1, -20.5, 11.5, brickMat, neonMagentaMat, false);
  buildBlock(-1, -30.0, 12.8, overpassConcreteMat, neonCyanMat, true);

  buildBlock(1, 3.0, 9.8, overpassConcreteMat, neonAmberMat, true);
  buildBlock(1, -5.5, 11.0, brickMat, neonMagentaMat, true);
  buildBlock(1, -20.0, 10.0, overpassConcreteMat, neonCyanMat, false);
  buildBlock(1, -29.5, 13.5, brickMat, neonAmberMat, true);

  // =========================================================================
  // 4. Far Urban Horizon Closure (Cross-Street Skyline + Traffic Gantry at z = -38..-58)
  // =========================================================================
  // Overhead intersection traffic signal gantry at z = -35.5
  add(new THREE.CylinderGeometry(0.11, 0.13, 6.4, 14), darkMetalMat, -5.6, 3.2, -35.5);
  add(new THREE.CylinderGeometry(0.11, 0.13, 6.4, 14), darkMetalMat, 5.6, 3.2, -35.5);
  add(box(11.6, 0.18, 0.18, 0.02), darkMetalMat, 0.0, 6.2, -35.5);
  for (const sx of [-2.2, 2.2]) {
    add(box(0.42, 0.92, 0.28, 0.02), darkMetalMat, sx, 5.72, -35.5);
    add(box(0.20, 0.20, 0.06, 0.01), signalGreenMat, sx, 5.44, -35.34);
  }
  // Distant closing avenue buildings & high-rise towers so the street never terminates in empty void!
  const farTowers = [
    { x: -11.0, z: -48.0, w: 9.5, h: 24.0, d: 8.0, sign: neonCyanMat },
    { x: -1.8, z: -53.5, w: 11.0, h: 30.0, d: 8.5, sign: neonMagentaMat },
    { x: 9.2, z: -49.5, w: 10.5, h: 22.0, d: 8.0, sign: neonAmberMat },
    { x: 18.0, z: -44.0, w: 9.0, h: 18.0, d: 8.0, sign: null },
    { x: -19.0, z: -44.0, w: 9.0, h: 19.0, d: 8.0, sign: null },
  ];
  for (const t of farTowers) {
    add(box(t.w, t.h, t.d, 0.05), farTowerMat, t.x, t.h * 0.5, t.z);
    // Warm lit office window bands facing down the avenue
    for (let fy = 4.5; fy < t.h - 2.5; fy += 3.2) {
      for (let fx = -t.w * 0.34; fx <= t.w * 0.34; fx += 2.2) {
        if (Math.sin(t.x * 1.7 + fy * 3.1 + fx * 2.3) > 0.12) {
          add(box(1.15, 1.35, 0.10, 0.01), farWindowLitMat, t.x + fx, fy, t.z + t.d * 0.5 + 0.02);
        }
      }
    }
    if (t.sign) {
      add(box(3.4, 0.85, 0.14, 0.02), t.sign, t.x, 7.8, t.z + t.d * 0.5 + 0.12);
    }
  }

  // =========================================================================
  // 5. Cobra-Head Streetlight Poles + Hardware-Instanced Sidewalk Bollards
  // =========================================================================
  const lampZ = [6.0, -4.0, -18.5, -31.0];
  for (const lz of lampZ) {
    for (const side of [-1, 1]) {
      const lx = side * 5.45;
      add(new THREE.CylinderGeometry(0.075, 0.105, 5.8, 16), darkMetalMat, lx, 2.9, lz);
      add(box(1.55, 0.08, 0.08, 0.01), darkMetalMat, lx - side * 0.72, 5.72, lz);
      add(box(0.45, 0.10, 0.22, 0.015), darkMetalMat, lx - side * 1.35, 5.68, lz);
      add(box(0.32, 0.04, 0.16, 0.005), neonAmberMat, lx - side * 1.35, 5.62, lz);
    }
  }

  const bollards = [];
  for (const side of [-1, 1]) {
    for (let z = -34; z <= 14; z += 2.6) {
      if (Math.abs(z + 2.5) < 2.0) continue;
      bollards.push({ pos: [side * 5.35, 0.52, z], rot_deg: [0, 0, 0], scale: [1, 1, 1] });
    }
  }
  ctx.addObject({
    type: "primitive",
    kind: "cylinder",
    scale: [0.11, 0.76, 0.11],
    instances: bollards,
    cast_shadow: true,
    max_distance_m: 48.0,
    min_screen_px: 3.0,
    material: {
      procedural: "brushed_metal",
      base_color: [0.24, 0.26, 0.29, 1.0],
      roughness: 0.30,
      metallic: 0.90,
    },
  });

  // =========================================================================
  // 6. Detailed Multi-Part Commuter Sedans (Grounded Tires, Rims, Sloped Glass, Twin Lamps)
  // =========================================================================
  const tireMat = engineMaterial({
    name: "m15b_car_tire",
    color: [0.05, 0.055, 0.06],
    roughness: 0.86,
    metallic: 0.0,
  });
  const rimMat = engineMaterial({
    name: "m15b_car_rim",
    procedural: "brushed_metal",
    color: [0.76, 0.78, 0.82],
    roughness: 0.20,
    metallic: 0.94,
  });
  const carTrimMat = engineMaterial({
    name: "m15b_car_trim",
    color: [0.06, 0.065, 0.075],
    roughness: 0.42,
    metallic: 0.35,
  });
  const carGlassMat = engineMaterial({
    name: "m15b_car_glass",
    shadingModel: "clearcoat_glass",
    color: [0.12, 0.16, 0.20],
    roughness: 0.05,
    ior: 1.52,
    transmission: 0.68,
  });
  const headlightMat = engineMaterial({
    name: "m15b_headlight",
    color: [1.0, 0.95, 0.84],
    emissive: [1.0, 0.94, 0.80],
    emissiveStrength: 15.0,
    roughness: 0.10,
  });
  const taillightMat = engineMaterial({
    name: "m15b_taillight",
    color: [1.0, 0.06, 0.04],
    emissive: [1.0, 0.06, 0.04],
    emissiveStrength: 13.0,
    roughness: 0.12,
  });
  const plateMat = engineMaterial({
    name: "m15b_license_plate",
    color: [0.85, 0.86, 0.88],
    emissive: [0.35, 0.38, 0.42],
    emissiveStrength: 0.45,
    roughness: 0.35,
  });

  // Builds a complete multi-part sedan facing -Z in local space with tire bottoms resting cleanly at y = 0.0!
  const buildDetailedSedan = (name, paintColor) => {
    const paintMat = engineMaterial({
      name: `m15b_paint_${name}`,
      color: paintColor,
      roughness: 0.16,
      metallic: 0.78,
      clearcoat: 1.0,
      clearcoatRoughness: 0.04,
    });
    const car = new THREE.Group();
    car.name = name;
    const cAdd = (g, m, x, y, z, rx = 0, ry = 0, rz = 0) => {
      const mesh = new THREE.Mesh(g, m);
      mesh.position.set(x, y, z);
      mesh.rotation.set(rx, ry, rz);
      car.add(mesh);
    };

    // Sculpted lower chassis + front bumper + rear bumper + side skirts (ground clearance 0.22m)
    cAdd(box(1.82, 0.48, 4.32, 0.10), paintMat, 0, 0.56, 0);
    // Tapered front hood (-Z) and rear deck (+Z)
    cAdd(box(1.74, 0.22, 1.35, 0.08), paintMat, 0, 0.79, -1.42, 0.06, 0, 0);
    cAdd(box(1.74, 0.24, 1.02, 0.07), paintMat, 0, 0.82, 1.56, -0.04, 0, 0);
    // Lower dark diffuser / bumper sills & wheel-well shadow liners
    cAdd(box(1.76, 0.16, 4.36, 0.04), carTrimMat, 0, 0.30, 0);
    cAdd(box(1.62, 0.12, 3.60, 0.02), carTrimMat, 0, 0.24, 0);

    // Cabin greenhouse: metallic roof + A/B/C pillars + sloped front & rear glass
    cAdd(box(1.42, 0.07, 1.62, 0.03), paintMat, 0, 1.36, 0.06);
    cAdd(box(1.44, 0.46, 1.72, 0.06), carGlassMat, 0, 1.08, 0.06);
    // Sloped front windshield (-Z) & sloped rear window (+Z)
    cAdd(box(1.42, 0.58, 0.06, 0.02), carGlassMat, 0, 1.07, -0.94, -0.58, 0, 0);
    cAdd(box(1.42, 0.56, 0.06, 0.02), carGlassMat, 0, 1.09, 1.06, 0.56, 0, 0);
    // Side pillars & side mirrors
    for (const sx of [-0.71, 0.71]) {
      cAdd(box(0.06, 0.56, 0.07, 0.015), paintMat, sx, 1.07, -0.92, -0.58, 0, 0);
      cAdd(box(0.06, 0.48, 0.08, 0.015), carTrimMat, sx, 1.08, 0.04);
      cAdd(box(0.06, 0.54, 0.09, 0.015), paintMat, sx, 1.09, 1.03, 0.56, 0, 0);
      cAdd(box(0.18, 0.09, 0.12, 0.025), paintMat, sx + Math.sign(sx) * 0.22, 0.90, -0.68);
    }

    // 4 Grounded Rubber Tires (radius 0.34m -> axle at y = 0.34m so bottom touches y = 0.0!) + Alloy Rims
    const wheelPositions = [
      [-0.86, 0.34, -1.34],
      [0.86, 0.34, -1.34],
      [-0.86, 0.34, 1.32],
      [0.86, 0.34, 1.32],
    ];
    for (const [wx, wy, wz] of wheelPositions) {
      cAdd(new THREE.CylinderGeometry(0.34, 0.34, 0.24, 24), tireMat, wx, wy, wz, 0, 0, Math.PI / 2);
      cAdd(new THREE.CylinderGeometry(0.21, 0.21, 0.255, 18), rimMat, wx, wy, wz, 0, 0, Math.PI / 2);
      cAdd(new THREE.CylinderGeometry(0.07, 0.07, 0.265, 12), carTrimMat, wx, wy, wz, 0, 0, Math.PI / 2);
    }

    // Front grille (-Z) + twin separate headlights with dark bezels + front plate
    cAdd(box(0.84, 0.20, 0.06, 0.015), carTrimMat, 0, 0.56, -2.16);
    for (const lx of [-0.62, 0.62]) {
      cAdd(box(0.40, 0.16, 0.06, 0.02), carTrimMat, lx, 0.64, -2.15);
      cAdd(box(0.34, 0.11, 0.04, 0.01), headlightMat, lx, 0.64, -2.18);
    }
    cAdd(box(0.42, 0.11, 0.03, 0.005), plateMat, 0, 0.38, -2.18);

    // Rear fascia (+Z) + twin separate LED taillights + center dark trim + rear plate
    cAdd(box(1.56, 0.17, 0.05, 0.015), carTrimMat, 0, 0.68, 2.16);
    for (const lx of [-0.58, 0.58]) {
      cAdd(box(0.42, 0.12, 0.04, 0.01), taillightMat, lx, 0.68, 2.19);
    }
    cAdd(box(0.42, 0.11, 0.03, 0.005), plateMat, 0, 0.45, 2.18);

    return car;
  };

  // Sedan 1: Dark navy metallic receding down right lane (facing -Z)
  const sedan1 = buildDetailedSedan("sedan_navy_receding", [0.08, 0.11, 0.16]);
  ctx.addInstancedMesh(sedan1, {
    name: "sedan_receding",
    pos: [2.2, 0.0, 4.5],
    rot_deg: [0, 0, 0],
    keyframes: [
      { at: 0.0, pos: [2.2, 0.0, 4.5] },
      { at: 1.0, pos: [2.2, 0.0, -26.0] },
    ],
  });

  // Sedan 2: Metallic silver approaching in left lane (rotated 180 deg to face +Z toward camera!)
  const sedan2 = buildDetailedSedan("sedan_silver_approaching", [0.56, 0.58, 0.62]);
  ctx.addInstancedMesh(sedan2, {
    name: "sedan_approaching",
    pos: [-2.2, 0.0, -24.0],
    rot_deg: [0, 180, 0],
    keyframes: [
      { at: 0.0, pos: [-2.2, 0.0, -24.0] },
      { at: 1.0, pos: [-2.2, 0.0, 8.0] },
    ],
  });

  ctx.add(root);
}
