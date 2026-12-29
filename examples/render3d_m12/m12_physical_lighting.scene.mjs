/**
 * M12 Independent Acceptance Benchmark — Physical Lighting, Spatial Occlusion & Shadow Stability.
 * Pure declarative scene builder (zero engine modifications).
 */
export default async function buildScene(ctx) {
  const { THREE, geo, arch, engineMaterial, placeOnGround } = ctx;

  const box = (w, h, d, r = 0.012) => geo.createRoundedBox(w, h, d, { radius: r, segments: 2 });
  const lathe = (pts, segs = 56) =>
    new THREE.LatheGeometry(
      pts.map(([r, y]) => new THREE.Vector2(r, y)),
      segs
    );

  // Materials (M11 layered surfaces under neutral studio/daylight calibration)
  const floorMat = engineMaterial({
    name: "m12_floor_concrete",
    procedural: "weathered_concrete",
    surfacePreset: "aged_concrete",
    color: [0.64, 0.63, 0.61],
    roughness: 0.76,
    uvScale: 2.5,
  });

  const plasterMat = engineMaterial({
    name: "m12_plaster_wall",
    procedural: "studio_plaster",
    surfacePreset: "aged_concrete",
    layers: { dirtStrength: 0.25, wallFootHeight: 0.45, wallFootStrength: 0.28 },
    color: [0.82, 0.80, 0.77],
    roughness: 0.86,
    uvScale: 2.0,
  });

  const brickMat = engineMaterial({
    name: "m12_divider_brick",
    procedural: "red_brick",
    surfacePreset: "aged_concrete",
    layers: { wearStrength: 0.22, dirtStrength: 0.35 },
    color: [0.78, 0.72, 0.66],
    roughness: 0.82,
    uvScale: 1.8,
  });

  const walnutMat = engineMaterial({
    name: "m12_walnut_table",
    procedural: "dark_walnut_wood",
    surfacePreset: "weathered_wood",
    layers: { wearStrength: 0.25, dirtStrength: 0.15 },
    color: [0.78, 0.64, 0.50],
    roughness: 0.42,
    uvScale: 1.5,
  });

  const darkSteelMat = engineMaterial({
    name: "m12_dark_steel",
    procedural: "brushed_metal",
    color: [0.22, 0.23, 0.25],
    roughness: 0.36,
    metallic: 0.90,
  });

  const brassCupMat = engineMaterial({
    name: "m12_brass_cup",
    procedural: "brushed_brass",
    color: [0.94, 0.76, 0.42],
    roughness: 0.14,
    metallic: 0.98,
  });

  const chromeSphereMat = engineMaterial({
    name: "m12_chrome_sphere",
    color: [0.92, 0.94, 0.96],
    roughness: 0.08,
    metallic: 0.98,
  });

  const ceramicMat = engineMaterial({
    name: "m12_ceramic_mug",
    color: [0.86, 0.83, 0.78],
    roughness: 0.78,
    metallic: 0.0,
  });

  const glassCarafeMat = engineMaterial({
    name: "m12_glass_carafe",
    shadingModel: "clearcoat_glass",
    surfacePreset: "architectural_glass",
    color: [0.88, 0.97, 0.96],
    roughness: 0.03,
    ior: 1.52,
    transmission: 0.96,
    absorptionDistance: 0.28,
  });

  const checkerMat = engineMaterial({
    name: "m12_refraction_target",
    color: [0.88, 0.26, 0.22],
    roughness: 0.68,
  });

  const checkerMatB = engineMaterial({
    name: "m12_refraction_target_b",
    color: [0.16, 0.48, 0.86],
    roughness: 0.68,
  });

  // =========================================================================
  // 1. Dual-Chamber Architectural Interior (z in [-3.5..3.5], x in [-4.5..4.5])
  // =========================================================================
  const floor = new THREE.Mesh(box(12.0, 0.12, 9.0, 0.01), floorMat);
  floor.position.set(0, -0.06, 0.5);
  ctx.add(floor);

  const ceiling = new THREE.Mesh(box(9.2, 0.14, 7.2, 0.01), plasterMat);
  ceiling.position.set(0, 3.27, -0.1);
  ctx.add(ceiling);

  const backWall = new THREE.Mesh(box(9.2, 3.2, 0.24, 0.01), plasterMat);
  backWall.position.set(0, 1.6, -3.5);
  ctx.add(backWall);

  const leftWall = new THREE.Mesh(box(0.24, 3.2, 7.2, 0.01), plasterMat);
  leftWall.position.set(-4.5, 1.6, -0.1);
  ctx.add(leftWall);

  const rightWall = new THREE.Mesh(box(0.24, 3.2, 7.2, 0.01), plasterMat);
  rightWall.position.set(4.5, 1.6, -0.1);
  ctx.add(rightWall);

  // Central dividing wall at x = 0 with real doorway opening (z in [-1.67..-0.52], y in [0..2.18])
  const divWall = arch.buildThickWallWithOpenings({
    width: 7.0,
    height: 3.2,
    thickness: 0.22,
    wallMat: brickMat,
    openings: [{ x: 1.0, y: 0.0, w: 1.15, h: 2.18 }],
  });
  // Rotate wall so its width axis runs along Z: local +X -> world -Z
  divWall.rotation.y = Math.PI * 0.5;
  divWall.position.set(0.0, 0.0, -0.1);
  ctx.add(divWall);

  // =========================================================================
  // 2. Left Chamber Tabletop + Contacting Props (Ceramic, Brass Cup, Glass Carafe)
  // =========================================================================
  const tableTop = new THREE.Mesh(box(1.75, 0.07, 1.05, 0.012), walnutMat);
  tableTop.position.set(-2.05, 0.765, -0.55);
  ctx.add(tableTop);

  for (const [lx, lz] of [
    [-2.82, -0.96],
    [-1.28, -0.96],
    [-2.82, -0.14],
    [-1.28, -0.14],
  ]) {
    const leg = new THREE.Mesh(box(0.06, 0.73, 0.06, 0.008), darkSteelMat);
    leg.position.set(lx, 0.365, lz);
    ctx.add(leg);
  }

  // Resting matte ceramic mug (left on table)
  const mug = new THREE.Mesh(
    lathe(
      [
        [0.0, 0.0],
        [0.075, 0.0],
        [0.082, 0.03],
        [0.085, 0.16],
        [0.082, 0.18],
        [0.072, 0.18],
        [0.068, 0.02],
        [0.0, 0.02],
      ],
      48
    ),
    ceramicMat
  );
  mug.position.set(-2.52, 0.80, -0.48);
  placeOnGround(mug, 0.80);
  ctx.add(mug);

  // Resting high-reflection brushed brass goblet/cup (center of table — reflects room!)
  const brassCup = new THREE.Mesh(
    lathe(
      [
        [0.0, 0.0],
        [0.095, 0.0],
        [0.090, 0.02],
        [0.038, 0.05],
        [0.042, 0.11],
        [0.125, 0.20],
        [0.135, 0.30],
        [0.128, 0.32],
        [0.118, 0.31],
        [0.105, 0.20],
        [0.0, 0.14],
      ],
      56
    ),
    brassCupMat
  );
  brassCup.position.set(-2.05, 0.80, -0.42);
  placeOnGround(brassCup, 0.80);
  ctx.add(brassCup);

  // Resting clear refractive glass carafe (right on table) + dual-color backdrop stripes behind it
  const glassCarafe = new THREE.Mesh(
    lathe(
      [
        [0.0, 0.0],
        [0.095, 0.0],
        [0.120, 0.08],
        [0.115, 0.18],
        [0.062, 0.28],
        [0.068, 0.35],
        [0.078, 0.38],
        [0.068, 0.38],
        [0.052, 0.28],
        [0.096, 0.16],
        [0.082, 0.02],
        [0.0, 0.02],
      ],
      56
    ),
    glassCarafeMat
  );
  glassCarafe.position.set(-1.56, 0.80, -0.46);
  placeOnGround(glassCarafe, 0.80);
  ctx.add(glassCarafe);

  // High-contrast vertical color stripes behind glass carafe to verify Snell refraction bending clearly!
  for (let i = 0; i < 4; i++) {
    const stripe = new THREE.Mesh(
      box(0.14, 0.52, 0.03, 0.004),
      i % 2 === 0 ? checkerMat : checkerMatB
    );
    stripe.position.set(-1.77 + i * 0.145, 1.06, -0.96);
    ctx.add(stripe);
  }

  // Pendant fixture cord above the 1500 lm warm point bulb
  const cord = new THREE.Mesh(new THREE.CylinderGeometry(0.008, 0.008, 0.82, 12), darkSteelMat);
  cord.position.set(-1.95, 2.80, -0.55);
  ctx.add(cord);

  // =========================================================================
  // 3. Right Chamber Occlusion & Door-Open Test Pedestal
  // =========================================================================
  const plinth = new THREE.Mesh(box(0.95, 0.86, 0.95, 0.015), plasterMat);
  plinth.position.set(1.75, 0.43, -0.55);
  ctx.add(plinth);

  const testSphere = new THREE.Mesh(new THREE.SphereGeometry(0.24, 48, 32), chromeSphereMat);
  testSphere.position.set(1.75, 1.10, -0.55);
  ctx.add(testSphere);

  // =========================================================================
  // 4. Exterior Colonnade & Pergola Slats (x in [14..32], for Shot 4 CSM Stability)
  // =========================================================================
  const plaza = new THREE.Mesh(box(24.0, 0.16, 18.0, 0.01), floorMat);
  plaza.position.set(22.0, -0.08, 0.0);
  ctx.add(plaza);

  for (let i = 0; i < 6; i++) {
    const col = new THREE.Mesh(box(0.42, 3.6, 0.42, 0.02), plasterMat);
    col.position.set(17.5 + i * 2.2, 1.8, -2.0);
    ctx.add(col);
  }
  const beam = new THREE.Mesh(box(13.0, 0.34, 0.56, 0.02), plasterMat);
  beam.position.set(23.0, 3.72, -2.0);
  ctx.add(beam);
  // Thin pergola slats casting crisp parallel sun shadows across the plaza floor (strict CSM shimmer test!)
  for (let i = 0; i < 16; i++) {
    const slat = new THREE.Mesh(box(0.08, 0.14, 3.2, 0.006), walnutMat);
    slat.position.set(17.4 + i * 0.72, 3.92, -0.8);
    ctx.add(slat);
  }
  // Foreground stone bench + brass sphere in colonnade
  const bench = new THREE.Mesh(box(2.4, 0.46, 0.65, 0.018), plasterMat);
  bench.position.set(22.0, 0.23, 1.4);
  ctx.add(bench);
  const plazaBrass = new THREE.Mesh(new THREE.SphereGeometry(0.22, 48, 32), brassCupMat);
  plazaBrass.position.set(22.0, 0.68, 1.4);
  ctx.add(plazaBrass);
}
