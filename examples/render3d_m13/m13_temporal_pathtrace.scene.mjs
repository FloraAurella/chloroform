/**
 * M13 Independent Acceptance Benchmark — Sunlit Gallery Interior + Exterior Stone Colonnade
 * Pure declarative `chl-three` scene builder (zero engine modifications).
 * Exercises:
 * - Fine wood grain & marble veining (SVGF temporal texture sharpness preservation)
 * - Window aperture + Golden Hour sky (HDRI/sky 2D CDF MIS)
 * - Multi-light track spots + sconces (local irradiance-weighted discrete CDF light IS)
 * - Hero refractive glass carafe + brushed brass sculpture (separate specular temporal alpha floor)
 * - Exterior sunlit stone colonnade (shot-cut hard reset target)
 */
export default async function buildScene(ctx) {
  const { THREE, geo, engineMaterial, placeOnGround } = ctx;

  const box = (w, h, d, r = 0.012) => geo.createRoundedBox(w, h, d, { radius: r, segments: 2 });
  const lathe = (pts, segs = 56) =>
    new THREE.LatheGeometry(
      pts.map(([r, y]) => new THREE.Vector2(r, y)),
      segs
    );

  // Materials
  const oakFloorMat = engineMaterial({
    name: "m13_oak_floor",
    procedural: "dark_walnut_wood",
    surfacePreset: "weathered_wood",
    layers: { wearStrength: 0.18, dirtStrength: 0.12 },
    color: [0.76, 0.62, 0.46],
    roughness: 0.36,
    uvScale: 2.8,
  });

  const plasterWallMat = engineMaterial({
    name: "m13_gallery_plaster",
    procedural: "studio_plaster",
    surfacePreset: "aged_concrete",
    layers: { dirtStrength: 0.18, wallFootHeight: 0.38, wallFootStrength: 0.22 },
    color: [0.85, 0.83, 0.79],
    roughness: 0.84,
    uvScale: 2.2,
  });

  const marbleMat = engineMaterial({
    name: "m13_polished_marble",
    procedural: "polished_marble",
    color: [0.92, 0.90, 0.87],
    roughness: 0.16,
    uvScale: 1.6,
  });

  const travertineMat = engineMaterial({
    name: "m13_travertine_stone",
    procedural: "weathered_concrete",
    surfacePreset: "aged_concrete",
    layers: { wearStrength: 0.22, dirtStrength: 0.28 },
    color: [0.78, 0.74, 0.67],
    roughness: 0.74,
    uvScale: 2.0,
  });

  const brassMat = engineMaterial({
    name: "m13_brushed_brass",
    procedural: "brushed_brass",
    color: [0.94, 0.77, 0.43],
    roughness: 0.15,
    metallic: 0.97,
  });

  const darkBronzeMat = engineMaterial({
    name: "m13_dark_bronze",
    procedural: "brushed_metal",
    color: [0.20, 0.19, 0.18],
    roughness: 0.32,
    metallic: 0.92,
  });

  const glassCarafeMat = engineMaterial({
    name: "m13_crystal_glass",
    shadingModel: "clearcoat_glass",
    surfacePreset: "architectural_glass",
    color: [0.90, 0.97, 0.96],
    roughness: 0.025,
    ior: 1.52,
    transmission: 0.96,
    absorptionDistance: 0.65,
  });

  const terracottaMat = engineMaterial({
    name: "m13_terracotta",
    color: [0.72, 0.36, 0.24],
    roughness: 0.78,
    metallic: 0.0,
  });

  const canvasArtMat = engineMaterial({
    name: "m13_wall_artwork",
    color: [0.24, 0.33, 0.42],
    roughness: 0.68,
    metallic: 0.0,
  });

  const root = new THREE.Group();
  root.name = "m13_sunlit_gallery_world";

  const add = (geom, mat, x, y, z, rx = 0, ry = 0, rz = 0) => {
    const m = new THREE.Mesh(geom, mat);
    m.position.set(x, y, z);
    m.rotation.set(rx, ry, rz);
    root.add(m);
    return m;
  };

  // =========================================================================
  // 1. Interior Gallery Architecture (x in [-4.2..4.2], z in [-4.0..5.2], y in [0..3.6])
  // =========================================================================
  add(box(8.8, 0.16, 9.6, 0.005), oakFloorMat, 0.0, -0.08, 0.6);
  add(box(8.8, 0.18, 9.6, 0.005), plasterWallMat, 0.0, 3.69, 0.6);
  // Back wall & right wall
  add(box(8.8, 3.6, 0.22, 0.008), plasterWallMat, 0.0, 1.8, -4.0);
  add(box(0.22, 3.6, 9.6, 0.008), plasterWallMat, 4.2, 1.8, 0.6);
  // Baseboards
  add(box(8.4, 0.14, 0.04, 0.004), darkBronzeMat, 0.0, 0.07, -3.87);
  add(box(0.04, 0.14, 9.2, 0.004), darkBronzeMat, 4.07, 0.07, 0.6);

  // Left wall with wide sunlit window opening (z in [-2.0..1.4], y in [0.65..3.05])
  add(box(0.28, 3.6, 2.2, 0.008), plasterWallMat, -4.2, 1.8, -3.1);
  add(box(0.28, 3.6, 4.0, 0.008), plasterWallMat, -4.2, 1.8, 3.4);
  add(box(0.28, 0.65, 3.5, 0.008), plasterWallMat, -4.2, 0.325, -0.3);
  add(box(0.28, 0.55, 3.5, 0.008), plasterWallMat, -4.2, 3.325, -0.3);
  // Window dark bronze mullions & sill
  add(box(0.36, 0.06, 3.56, 0.006), travertineMat, -4.2, 0.65, -0.3);
  add(box(0.10, 2.40, 0.06, 0.005), darkBronzeMat, -4.2, 1.85, -1.97);
  add(box(0.10, 2.40, 0.06, 0.005), darkBronzeMat, -4.2, 1.85, -0.3);
  add(box(0.10, 2.40, 0.06, 0.005), darkBronzeMat, -4.2, 1.85, 1.37);
  add(box(0.10, 0.06, 3.40, 0.005), darkBronzeMat, -4.2, 3.02, -0.3);

  // Ceiling lighting track rails + 4 spot cans
  add(box(6.2, 0.04, 0.05, 0.004), darkBronzeMat, 0.0, 3.55, -2.0);
  add(box(6.2, 0.04, 0.05, 0.004), darkBronzeMat, 0.0, 3.55, 0.6);
  for (const sx of [-2.1, 0.0, 2.1]) {
    const can = add(new THREE.CylinderGeometry(0.065, 0.075, 0.18, 24), darkBronzeMat, sx, 3.42, -2.0);
    can.rotation.x = 0.35;
  }

  // Framed artwork + architectural pilasters on back wall
  add(box(0.28, 3.4, 0.24, 0.01), travertineMat, -2.6, 1.7, -3.78);
  add(box(0.28, 3.4, 0.24, 0.01), travertineMat, 2.6, 1.7, -3.78);
  add(box(2.5, 1.55, 0.07, 0.008), darkBronzeMat, 0.0, 1.92, -3.85);
  add(box(2.34, 1.39, 0.05, 0.004), canvasArtMat, 0.0, 1.92, -3.81);
  // Sculpted brass geometric relief inside the wall frame
  add(new THREE.TorusGeometry(0.36, 0.035, 20, 48), brassMat, -0.35, 1.95, -3.75);
  add(box(0.45, 0.72, 0.04, 0.006), travertineMat, 0.42, 1.88, -3.76, 0, 0, 0.12);

  // =========================================================================
  // 2. Gallery Plinths + Hero Materials (Marble, Crystal Glass, Brushed Brass, Terracotta)
  // =========================================================================
  // Center hero marble plinth
  add(box(1.18, 0.92, 0.86, 0.015), marbleMat, -0.15, 0.46, -1.25);
  // Secondary right travertine plinth
  add(box(0.76, 1.12, 0.76, 0.015), travertineMat, 2.15, 0.56, -1.65);

  // Hero Refractive Crystal Glass Carafe on marble plinth
  const carafeGeom = lathe(
    [
      [0.0, 0.0],
      [0.115, 0.0],
      [0.155, 0.08],
      [0.145, 0.20],
      [0.072, 0.34],
      [0.058, 0.43],
      [0.076, 0.49],
      [0.064, 0.49],
      [0.048, 0.42],
      [0.060, 0.33],
      [0.128, 0.19],
      [0.132, 0.09],
      [0.095, 0.02],
      [0.0, 0.02],
    ],
    56
  );
  const carafe = new THREE.Mesh(carafeGeom, glassCarafeMat);
  carafe.position.set(-0.42, 0.92, -1.18);
  root.add(carafe);

  // Spun Brushed Brass Sculpture next to carafe
  const brassSculp = new THREE.Mesh(new THREE.TorusKnotGeometry(0.15, 0.042, 96, 20), brassMat);
  brassSculp.position.set(0.12, 1.14, -1.28);
  brassSculp.rotation.set(0.35, 0.65, 0.15);
  root.add(brassSculp);
  add(new THREE.CylinderGeometry(0.11, 0.13, 0.06, 36), darkBronzeMat, 0.12, 0.95, -1.28);

  // Matte terracotta vessel on right travertine plinth
  const bowlGeom = lathe(
    [
      [0.0, 0.0],
      [0.14, 0.0],
      [0.24, 0.14],
      [0.21, 0.28],
      [0.15, 0.36],
      [0.13, 0.36],
      [0.18, 0.26],
      [0.20, 0.14],
      [0.11, 0.02],
      [0.0, 0.02],
    ],
    48
  );
  const bowl = new THREE.Mesh(bowlGeom, terracottaMat);
  bowl.position.set(2.15, 1.12, -1.65);
  root.add(bowl);

  // Foreground gallery bench (oak + bronze legs) for parallax & disocclusion testing during pan!
  add(box(1.9, 0.08, 0.52, 0.012), oakFloorMat, 0.55, 0.44, 1.25);
  add(box(0.06, 0.42, 0.42, 0.006), darkBronzeMat, -0.22, 0.21, 1.25);
  add(box(0.06, 0.42, 0.42, 0.006), darkBronzeMat, 1.32, 0.21, 1.25);

  // =========================================================================
  // 3. Exterior Sunlit Stone Colonnade (x in [-13.0..-4.4], visible through window & Shot 3 cut)
  // =========================================================================
  add(box(9.2, 0.24, 14.0, 0.01), travertineMat, -8.9, -0.12, 0.2);
  // Colonnade row of stone columns & overhead entablature beam
  for (let i = 0; i < 5; i++) {
    const cz = -4.2 + i * 2.4;
    add(box(0.56, 0.16, 0.56, 0.012), travertineMat, -7.2, 0.08, cz);
    add(new THREE.CylinderGeometry(0.21, 0.24, 3.25, 32), travertineMat, -7.2, 1.78, cz);
    add(box(0.56, 0.16, 0.56, 0.012), travertineMat, -7.2, 3.46, cz);
  }
  add(box(0.74, 0.42, 11.4, 0.015), travertineMat, -7.2, 3.74, 0.6);
  // Low parapet wall & marble sculpture outside
  add(box(0.32, 0.78, 12.0, 0.012), travertineMat, -11.4, 0.39, 0.6);
  add(box(0.92, 0.84, 0.92, 0.015), marbleMat, -9.2, 0.42, -0.6);
  const extSphere = new THREE.Mesh(new THREE.SphereGeometry(0.34, 48, 32), brassMat);
  extSphere.position.set(-9.2, 1.18, -0.6);
  root.add(extSphere);

  placeOnGround(root, 0.0);
  ctx.add(root);
  return root;
}
