// M8 Benchmark 1: Material Calibration Chart (`examples/render3d_m8/material_chart.scene.mjs`)
// Covers: plane, sphere, beveled box, cylinder; roughness & metallic ramps; clearcoat;
// dielectric glass/transmission; procedural PBR vs external 2K catalog PBR (`ctx.assets`);
// neutral studio HDRI via `ctx.assets.hdri("studio_daylight_2k")`.

export default function buildScene(ctx) {
  const { THREE, engineMaterial, applyBoxUV } = ctx;

  // Bind M9 offline catalog assets (2K hero PBR, beveled pedestal GLB, 2K daylight studio HDRI)
  ctx.assets.hdri("studio_daylight_2k");
  ctx.assets.model("chamfer_pedestal_01", {
    position: [-2.8, 0.0, -0.4],
    rotation: [0, 18, 0],
    scale: 1.0,
  });

  // Neutral matte studio floor & sweep backdrop
  const floorMat = engineMaterial({
    name: "studio_floor_neutral",
    color: [0.36, 0.36, 0.37],
    roughness: 0.78,
    metallic: 0.0,
  });
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(24, 24), floorMat);
  floor.rotation.x = -Math.PI / 2;
  ctx.add(floor);

  const backWall = new THREE.Mesh(new THREE.PlaneGeometry(24, 10), floorMat);
  backWall.position.set(0, 5, -4.5);
  ctx.add(backWall);

  // 1. External 2K Hero Calibration PBR Panel vs Procedural PBR Panel (side-by-side comparison)
  const hero2kMat = ctx.assets.material("calibration_pbr_2k", {
    quality: "hero",
    hero: true,
    uvScale: 1.0,
  });
  const externalPlane = new THREE.Mesh(new THREE.PlaneGeometry(2.2, 2.2), hero2kMat);
  externalPlane.position.set(-1.35, 1.35, -2.8);
  ctx.add(externalPlane);

  // Also apply 2K Hero PBR onto a beveled box sitting on the chamfer pedestal
  const bevelShape = new THREE.Shape();
  const s = 0.32;
  bevelShape.moveTo(-s, -s);
  bevelShape.lineTo(s, -s);
  bevelShape.lineTo(s, s);
  bevelShape.lineTo(-s, s);
  bevelShape.closePath();
  const bevelGeom = new THREE.ExtrudeGeometry(bevelShape, {
    depth: 0.64,
    bevelEnabled: true,
    bevelSegments: 4,
    bevelSize: 0.04,
    bevelThickness: 0.04,
  });
  bevelGeom.center();
  applyBoxUV(bevelGeom, 1.2);
  const heroCube = new THREE.Mesh(bevelGeom, hero2kMat);
  heroCube.position.set(-2.8, 1.36, -0.4);
  heroCube.rotation.y = 0.38;
  ctx.add(heroCube);

  const procMat = engineMaterial({
    name: "procedural_red_brick_ref",
    procedural: "red_brick",
    color: [0.92, 0.90, 0.88],
    uvScale: 1.5,
  });
  const procPlane = new THREE.Mesh(new THREE.PlaneGeometry(2.2, 2.2), procMat);
  procPlane.position.set(1.35, 1.35, -2.8);
  ctx.add(procPlane);

  // 2. Roughness Ramp (5 dielectric spheres: 0.08 -> 0.92)
  const roughSteps = [0.08, 0.28, 0.50, 0.72, 0.92];
  roughSteps.forEach((r, idx) => {
    const mat = engineMaterial({
      name: `dielectric_rough_${idx}`,
      color: [0.58, 0.20, 0.16],
      roughness: r,
      metallic: 0.0,
    });
    const sphere = new THREE.Mesh(new THREE.SphereGeometry(0.32, 48, 32), mat);
    sphere.position.set(-1.6 + idx * 0.8, 0.32, 0.15);
    ctx.add(sphere);
  });

  // 3. Metallic Ramp (5 brushed-to-mirror metal cylinders: metallic 0.0 -> 1.0)
  const metalSteps = [
    { m: 0.0, r: 0.25, c: [0.76, 0.62, 0.32] },
    { m: 0.25, r: 0.22, c: [0.78, 0.64, 0.34] },
    { m: 0.55, r: 0.18, c: [0.82, 0.66, 0.35] },
    { m: 0.85, r: 0.15, c: [0.86, 0.70, 0.38] },
    { m: 1.0, r: 0.12, c: [0.90, 0.74, 0.42] },
  ];
  metalSteps.forEach((cfg, idx) => {
    const mat = engineMaterial({
      name: `metal_ramp_${idx}`,
      color: cfg.c,
      roughness: cfg.r,
      metallic: cfg.m,
    });
    const cyl = new THREE.Mesh(new THREE.CylinderGeometry(0.24, 0.24, 0.68, 48), mat);
    cyl.position.set(-1.6 + idx * 0.8, 0.34, -1.05);
    ctx.add(cyl);
  });

  // 4. Clearcoat + Dielectric Glass / Transmission Hero Cluster (right side)
  const clearcoatMat = engineMaterial({
    name: "clearcoat_cobalt_lacquer",
    color: [0.06, 0.14, 0.36],
    roughness: 0.42,
    metallic: 0.05,
    clearcoat: 1.0,
    clearcoatRoughness: 0.04,
  });
  const ccSphere = new THREE.Mesh(new THREE.SphereGeometry(0.36, 48, 32), clearcoatMat);
  ccSphere.position.set(2.55, 0.36, 0.10);
  ctx.add(ccSphere);

  const crystalGlassMat = engineMaterial({
    name: "clear_crystal_glass",
    shadingModel: "clearcoat_glass",
    color: [0.94, 0.98, 1.0],
    roughness: 0.04,
    metallic: 0.0,
    ior: 1.52,
    transmission: 0.96,
    absorptionDistance: 0.5,
  });
  const glassSphere = new THREE.Mesh(new THREE.SphereGeometry(0.38, 48, 32), crystalGlassMat);
  glassSphere.position.set(2.55, 0.38, -0.95);
  ctx.add(glassSphere);

  const emeraldGlassMat = engineMaterial({
    name: "emerald_tinted_glass",
    shadingModel: "clearcoat_glass",
    color: [0.22, 0.82, 0.62],
    roughness: 0.08,
    metallic: 0.0,
    ior: 1.54,
    transmission: 0.92,
    absorptionDistance: 0.24,
  });
  const glassCyl = new THREE.Mesh(new THREE.CylinderGeometry(0.26, 0.28, 0.78, 48), emeraldGlassMat);
  glassCyl.position.set(3.45, 0.39, -0.45);
  ctx.add(glassCyl);

  // Neutral studio key + soft fill lights
  ctx.addLight({
    type: "directional",
    direction: [-0.48, -0.78, -0.40],
    color: [1.0, 0.97, 0.92],
    intensity: 2.8,
    cast_shadow: true,
  });
  ctx.addLight({
    type: "area_rect",
    pos: [3.6, 3.2, 2.8],
    target: [0.0, 0.7, -0.6],
    width: 2.6,
    height: 1.8,
    color: [0.96, 0.98, 1.0],
    intensity: 14.0,
    visible: false,
  });
  ctx.addLight({
    type: "point",
    pos: [-3.8, 2.4, 2.2],
    color: [0.85, 0.92, 1.0],
    intensity: 16.0,
    range: 14.0,
  });
}
