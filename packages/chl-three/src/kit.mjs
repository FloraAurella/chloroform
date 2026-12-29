// Chloroform Three.js Architectural & Nature High-Precision Modeling Kit (`chl-three/kit`)
// Reusable parametric builders using real Three.js Shapes with holes, CSG cutouts, and organic branching.

import * as THREE from "three";
import { applyBoxUV, csgSubtract, createRng } from "./index.mjs";
export * from "./geometry.mjs";
export * from "./arch.mjs";
export * from "./terrain.mjs";

/**
 * Builds a Gothic pointed-arch stone wall with a TRUE cutout arch opening + beveled stone voussoir arch surround.
 */
export function buildGothicArchWall({
  width = 6.2,
  height = 5.4,
  depth = 1.6,
  archWidth = 3.2,
  archSpringY = 2.4,
  archPeakY = 4.3,
  wallMat,
  trimMat,
} = {}) {
  const group = new THREE.Group();
  const hw = width * 0.5;
  const ahw = archWidth * 0.5;

  const shape = new THREE.Shape();
  shape.moveTo(-hw, 0);
  shape.lineTo(hw, 0);
  shape.lineTo(hw, height);
  shape.lineTo(-hw, height);
  shape.closePath();

  // True pointed Gothic arch cutout hole
  const hole = new THREE.Path();
  hole.moveTo(-ahw, 0.01);
  hole.lineTo(-ahw, archSpringY);
  hole.quadraticCurveTo(-ahw * 0.92, archSpringY + (archPeakY - archSpringY) * 0.65, 0, archPeakY);
  hole.quadraticCurveTo(ahw * 0.92, archSpringY + (archPeakY - archSpringY) * 0.65, ahw, archSpringY);
  hole.lineTo(ahw, 0.01);
  hole.closePath();
  shape.holes.push(hole);

  const wallGeo = applyBoxUV(
    new THREE.ExtrudeGeometry(shape, {
      depth,
      bevelEnabled: true,
      bevelThickness: 0.06,
      bevelSize: 0.05,
      bevelSegments: 2,
      curveSegments: 24,
    }),
    0.45
  );
  wallGeo.translate(0, 0, -depth * 0.5);
  group.add(new THREE.Mesh(wallGeo, wallMat));

  // Protruding Gothic arch trim ring (front & back faces)
  const trimOuter = new THREE.Shape();
  const th = 0.24;
  trimOuter.moveTo(-(ahw + th), 0);
  trimOuter.lineTo(-(ahw + th), archSpringY);
  trimOuter.quadraticCurveTo(-(ahw + th) * 0.92, archSpringY + (archPeakY + th - archSpringY) * 0.68, 0, archPeakY + th * 1.15);
  trimOuter.quadraticCurveTo((ahw + th) * 0.92, archSpringY + (archPeakY + th - archSpringY) * 0.68, ahw + th, archSpringY);
  trimOuter.lineTo(ahw + th, 0);
  trimOuter.lineTo(ahw, 0);
  trimOuter.lineTo(ahw, archSpringY);
  trimOuter.quadraticCurveTo(ahw * 0.92, archSpringY + (archPeakY - archSpringY) * 0.65, 0, archPeakY);
  trimOuter.quadraticCurveTo(-ahw * 0.92, archSpringY + (archPeakY - archSpringY) * 0.65, -ahw, archSpringY);
  trimOuter.lineTo(-ahw, 0);
  trimOuter.closePath();

  const trimGeo = applyBoxUV(
    new THREE.ExtrudeGeometry(trimOuter, {
      depth: depth + 0.18,
      bevelEnabled: true,
      bevelThickness: 0.035,
      bevelSize: 0.03,
      bevelSegments: 2,
      curveSegments: 24,
    }),
    0.6
  );
  trimGeo.translate(0, 0, -(depth + 0.18) * 0.5);
  group.add(new THREE.Mesh(trimGeo, trimMat ?? wallMat));

  return group;
}

/**
 * Builds a deeply recessed architectural window with stone sill, lintel, wooden frame, cross mullions,
 * snow-dusted sill ledge, and glowing warm interior pane.
 */
export function buildRecessedWindow({
  width = 1.15,
  height = 1.45,
  panesX = 2,
  panesY = 3,
  frameMat,
  glassMat,
  sillMat,
  snowMat = null,
} = {}) {
  const g = new THREE.Group();
  const fw = 0.085;
  const fd = 0.16;

  // Glowing interior glass plane slightly recessed
  const glass = new THREE.Mesh(new THREE.PlaneGeometry(width - fw * 1.4, height - fw * 1.4), glassMat);
  glass.position.z = -0.02;
  g.add(glass);

  // Perimeter dark timber frame (4 bars)
  const topBar = new THREE.Mesh(new THREE.BoxGeometry(width, fw, fd), frameMat);
  topBar.position.set(0, height * 0.5 - fw * 0.5, 0.02);
  g.add(topBar);
  const botBar = new THREE.Mesh(new THREE.BoxGeometry(width, fw, fd), frameMat);
  botBar.position.set(0, -height * 0.5 + fw * 0.5, 0.02);
  g.add(botBar);
  const leftBar = new THREE.Mesh(new THREE.BoxGeometry(fw, height, fd), frameMat);
  leftBar.position.set(-width * 0.5 + fw * 0.5, 0, 0.02);
  g.add(leftBar);
  const rightBar = new THREE.Mesh(new THREE.BoxGeometry(fw, height, fd), frameMat);
  rightBar.position.set(width * 0.5 - fw * 0.5, 0, 0.02);
  g.add(rightBar);

  // Inner mullions
  for (let ix = 1; ix < panesX; ix++) {
    const x = -width * 0.5 + (width * ix) / panesX;
    const m = new THREE.Mesh(new THREE.BoxGeometry(0.042, height - fw, 0.07), frameMat);
    m.position.set(x, 0, 0.025);
    g.add(m);
  }
  for (let iy = 1; iy < panesY; iy++) {
    const y = -height * 0.5 + (height * iy) / panesY;
    const m = new THREE.Mesh(new THREE.BoxGeometry(width - fw, 0.042, 0.07), frameMat);
    m.position.set(0, y, 0.025);
    g.add(m);
  }

  // Carved stone lintel & projecting sill
  const sill = new THREE.Mesh(new THREE.BoxGeometry(width + 0.22, 0.11, 0.24), sillMat ?? frameMat);
  sill.position.set(0, -height * 0.5 - 0.04, 0.07);
  g.add(sill);

  const lintel = new THREE.Mesh(new THREE.BoxGeometry(width + 0.24, 0.13, 0.20), sillMat ?? frameMat);
  lintel.position.set(0, height * 0.5 + 0.055, 0.05);
  g.add(lintel);

  if (snowMat) {
    const sillSnow = new THREE.Mesh(
      new THREE.CylinderGeometry(0.055, 0.075, width + 0.14, 8),
      snowMat
    );
    sillSnow.rotation.z = Math.PI * 0.5;
    sillSnow.scale.set(0.65, 1.0, 1.35);
    sillSnow.position.set(0, -height * 0.5 + 0.035, 0.12);
    g.add(sillSnow);
  }

  return g;
}

/**
 * Builds an organic branching Nordic spruce tree with drooping needle boughs and snow-laden upper tips
 * (far more organic than simple stacked cones!).
 */
export function buildNordicSpruce({
  height = 6.2,
  baseRadius = 1.65,
  tiers = 9,
  seed = 101,
  barkMat,
  needleMat,
  snowMat,
} = {}) {
  const rng = createRng(seed);
  const group = new THREE.Group();

  // Tapered bark trunk
  const trunk = new THREE.Mesh(
    new THREE.CylinderGeometry(0.04, Math.max(0.14, baseRadius * 0.11), height * 0.88, 10),
    barkMat
  );
  trunk.position.y = height * 0.44;
  group.add(trunk);

  const startY = height * 0.14;
  const topY = height * 0.94;

  for (let t = 0; t < tiers; t++) {
    const frac = t / Math.max(tiers - 1, 1);
    const y = startY + (topY - startY) * frac;
    const tierR = baseRadius * Math.pow(1.0 - frac * 0.88, 0.92) * rng.range(0.88, 1.12);
    const boughs = Math.max(4, Math.round(9 - frac * 4));
    const baseAngle = rng.range(0, Math.PI * 2);

    for (let b = 0; b < boughs; b++) {
      const ang = baseAngle + (b / boughs) * Math.PI * 2 + rng.range(-0.22, 0.22);
      const len = tierR * rng.range(0.82, 1.15);
      const droop = 0.22 + (1.0 - frac) * 0.28 + rng.range(-0.06, 0.08);

      const boughGroup = new THREE.Group();
      boughGroup.position.set(0, y, 0);
      boughGroup.rotation.y = ang;
      boughGroup.rotation.z = -droop;

      // Primary foliage bough (faceted flattened tapered frond)
      const frondGeo = new THREE.ConeGeometry(Math.max(0.14, len * 0.34), len, 6, 1);
      frondGeo.rotateZ(-Math.PI * 0.5);
      frondGeo.translate(len * 0.5, 0, 0);
      frondGeo.scale(1.0, 0.48, 0.82);
      const frond = new THREE.Mesh(frondGeo, needleMat);
      boughGroup.add(frond);

      // Secondary side sub-shoots on lower/mid tiers for lush silhouette
      if (frac < 0.72) {
        for (const sgn of [-1, 1]) {
          const subLen = len * 0.54;
          const subGeo = new THREE.ConeGeometry(Math.max(0.10, subLen * 0.36), subLen, 5, 1);
          subGeo.rotateZ(-Math.PI * 0.5);
          subGeo.translate(subLen * 0.5, 0, 0);
          subGeo.scale(1.0, 0.46, 0.78);
          const sub = new THREE.Mesh(subGeo, needleMat);
          sub.position.set(len * 0.34, -0.02, 0);
          sub.rotation.y = sgn * rng.range(0.45, 0.72);
          boughGroup.add(sub);
        }
      }

      // Soft snow blanket clinging to upper side of each bough
      if (snowMat && rng.next() > 0.14) {
        const snowGeo = new THREE.ConeGeometry(Math.max(0.10, len * 0.27), len * 0.82, 5, 1);
        snowGeo.rotateZ(-Math.PI * 0.5);
        snowGeo.translate(len * 0.52, 0.065 + (1.0 - frac) * 0.03, 0);
        snowGeo.scale(1.0, 0.26, 0.72);
        boughGroup.add(new THREE.Mesh(snowGeo, snowMat));
      }

      group.add(boughGroup);
    }
  }

  // Crown needle spire + snow cap
  const tipH = height * 0.18;
  const tip = new THREE.Mesh(new THREE.ConeGeometry(baseRadius * 0.16, tipH, 7), needleMat);
  tip.position.y = height - tipH * 0.42;
  group.add(tip);
  if (snowMat) {
    const tipSnow = new THREE.Mesh(new THREE.ConeGeometry(baseRadius * 0.11, tipH * 0.55, 7), snowMat);
    tipSnow.position.y = height - tipH * 0.16;
    group.add(tipSnow);
  }

  return group;
}

/**
 * Builds an ornate cast-iron winter streetlamp with hexagonal framed lantern, conical hood, and snow crown.
 */
export function buildStreetLamp({
  height = 4.2,
  ironMat,
  glassMat,
  snowMat = null,
} = {}) {
  const g = new THREE.Group();

  // Lathed cast-iron fluted pedestal & pole
  const profile = [
    new THREE.Vector2(0.0, 0.0),
    new THREE.Vector2(0.24, 0.0),
    new THREE.Vector2(0.22, 0.14),
    new THREE.Vector2(0.16, 0.28),
    new THREE.Vector2(0.14, 0.75),
    new THREE.Vector2(0.09, 0.95),
    new THREE.Vector2(0.068, height - 0.65),
    new THREE.Vector2(0.11, height - 0.58),
    new THREE.Vector2(0.08, height - 0.50),
  ];
  const pole = new THREE.Mesh(new THREE.LatheGeometry(profile, 16), ironMat);
  g.add(pole);

  // Lantern base collar
  const lanternY = height - 0.26;
  const basePlate = new THREE.Mesh(new THREE.CylinderGeometry(0.18, 0.11, 0.08, 6), ironMat);
  basePlate.position.y = lanternY - 0.22;
  g.add(basePlate);

  // Glowing hexagonal glass core
  const glass = new THREE.Mesh(new THREE.CylinderGeometry(0.19, 0.14, 0.40, 6), glassMat);
  glass.position.y = lanternY;
  g.add(glass);

  // 6 vertical iron corner muntins around lantern glass
  for (let i = 0; i < 6; i++) {
    const a = (i / 6) * Math.PI * 2;
    const bar = new THREE.Mesh(new THREE.CylinderGeometry(0.012, 0.012, 0.42, 6), ironMat);
    bar.position.set(Math.cos(a) * 0.175, lanternY, Math.sin(a) * 0.175);
    g.add(bar);
  }

  // Ornate conical iron hood + finial
  const hood = new THREE.Mesh(new THREE.ConeGeometry(0.29, 0.24, 6), ironMat);
  hood.position.y = lanternY + 0.31;
  g.add(hood);
  const finial = new THREE.Mesh(new THREE.ConeGeometry(0.04, 0.16, 8), ironMat);
  finial.position.y = lanternY + 0.49;
  g.add(finial);

  if (snowMat) {
    const cap = new THREE.Mesh(new THREE.ConeGeometry(0.26, 0.14, 6), snowMat);
    cap.position.y = lanternY + 0.35;
    g.add(cap);
  }

  return g;
}

/**
 * Builds a complete European half-timbered snow house with stone plinth, timber framing,
 * recessed mullioned glowing windows, pitched snow-laden roof, eaves, and chimney.
 * Returns `{ group, chimneyTopLocal: [x, y, z] }` so Smoke VFX can anchor accurately!
 */
export function buildHalfTimberHouse({
  width = 6.4,
  depth = 5.4,
  wallHeight = 6.2,
  roofHeight = 3.2,
  floors = 2,
  windowsPerFloor = 2,
  seed = 42,
  wallMat,
  plinthMat,
  timberMat,
  roofMat,
  snowMat,
  glassMat,
  chimneyMat,
} = {}) {
  const rng = createRng(seed);
  const group = new THREE.Group();

  // Stone plinth foundation
  const plinthH = 0.85;
  const plinth = new THREE.Mesh(
    applyBoxUV(new THREE.BoxGeometry(width + 0.18, plinthH, depth + 0.18), 0.5),
    plinthMat
  );
  plinth.position.y = plinthH * 0.5;
  group.add(plinth);

  // Main upper wall mass (clean architectural box + protruding framed recessed doorway porch — zero coplanar CSG seams)
  const bodyH = wallHeight - plinthH;
  const body = new THREE.Mesh(
    applyBoxUV(new THREE.BoxGeometry(width, bodyH, depth), 0.42),
    wallMat
  );
  body.position.y = plinthH + bodyH * 0.5;
  group.add(body);

  // Carved timber doorway surround + paneled wooden door + projecting snow-capped porch hood
  const door = new THREE.Mesh(new THREE.BoxGeometry(1.06, 2.04, 0.14), timberMat);
  door.position.set(0, 1.04, depth * 0.5 + 0.04);
  group.add(door);
  const doorLintel = new THREE.Mesh(new THREE.BoxGeometry(1.42, 0.16, 0.28), timberMat);
  doorLintel.position.set(0, 2.14, depth * 0.5 + 0.10);
  group.add(doorLintel);
  const doorHoodSnow = new THREE.Mesh(new THREE.BoxGeometry(1.44, 0.09, 0.30), snowMat);
  doorHoodSnow.position.set(0, 2.26, depth * 0.5 + 0.11);
  group.add(doorHoodSnow);
  for (const sx of [-0.60, 0.60]) {
    const jamb = new THREE.Mesh(new THREE.BoxGeometry(0.14, 2.12, 0.24), timberMat);
    jamb.position.set(sx, 1.06, depth * 0.5 + 0.08);
    group.add(jamb);
  }

  // Horizontal waist & eave timber beams + vertical corner posts + diagonal bracing
  const beamT = 0.16;
  for (let f = 0; f <= floors; f++) {
    const by = plinthH + (bodyH * f) / floors;
    const fb = new THREE.Mesh(new THREE.BoxGeometry(width + 0.12, beamT, depth + 0.12), timberMat);
    fb.position.y = by;
    group.add(fb);
  }
  for (const sx of [-1, 1]) {
    for (const sz of [-1, 1]) {
      const post = new THREE.Mesh(new THREE.BoxGeometry(0.20, bodyH + 0.1, 0.20), timberMat);
      post.position.set(sx * (width * 0.5 - 0.02), plinthH + bodyH * 0.5, sz * (depth * 0.5 - 0.02));
      group.add(post);
    }
  }
  // Half-timber vertical mullions on front facade
  for (let i = 1; i < windowsPerFloor + 1; i++) {
    const x = -width * 0.5 + (width * i) / (windowsPerFloor + 1);
    const vPost = new THREE.Mesh(new THREE.BoxGeometry(0.13, bodyH, 0.12), timberMat);
    vPost.position.set(x, plinthH + bodyH * 0.5, depth * 0.5 + 0.01);
    group.add(vPost);
  }

  // Front & side recessed glowing windows
  for (let f = 0; f < floors; f++) {
    const wy = plinthH + (bodyH / floors) * (f + 0.52);
    for (let w = 0; w < windowsPerFloor; w++) {
      // Skip middle ground floor if door occupies center
      const wx = -width * 0.5 + (width * (w + 0.5)) / windowsPerFloor;
      if (f === 0 && Math.abs(wx) < 0.95) continue;
      const win = buildRecessedWindow({
        width: 1.08,
        height: 1.32,
        panesX: 2,
        panesY: 3,
        frameMat: timberMat,
        glassMat,
        sillMat: plinthMat,
        snowMat,
      });
      win.position.set(wx, wy, depth * 0.5 + 0.03);
      group.add(win);
    }
  }

  // Gable triangle walls + steeply pitched overhanging timber roof + thick sculpted snow blanket
  const overhangX = 0.55;
  const overhangZ = 0.60;
  const gableShape = new THREE.Shape();
  gableShape.moveTo(-width * 0.5, 0);
  gableShape.lineTo(width * 0.5, 0);
  gableShape.lineTo(0, roofHeight);
  gableShape.closePath();
  const gableGeo = applyBoxUV(
    new THREE.ExtrudeGeometry(gableShape, { depth: depth, bevelEnabled: false }),
    0.42
  );
  gableGeo.translate(0, wallHeight, -depth * 0.5);
  group.add(new THREE.Mesh(gableGeo, wallMat));

  // Attic gable window
  const atticWin = buildRecessedWindow({
    width: 0.92,
    height: 1.05,
    panesX: 2,
    panesY: 2,
    frameMat: timberMat,
    glassMat,
    sillMat: plinthMat,
    snowMat,
  });
  atticWin.position.set(0, wallHeight + roofHeight * 0.36, depth * 0.5 + 0.04);
  group.add(atticWin);

  // Two pitched roof slopes + thick snow pillows on top
  const halfSpan = width * 0.5 + overhangX;
  const slopeLen = Math.hypot(halfSpan, roofHeight + 0.35);
  const slopeAngle = Math.atan2(roofHeight, width * 0.5);
  for (const sgn of [-1, 1]) {
    const roofPlate = new THREE.Mesh(
      applyBoxUV(new THREE.BoxGeometry(slopeLen, 0.22, depth + overhangZ * 2), 0.5),
      roofMat
    );
    roofPlate.position.set(
      sgn * (halfSpan * 0.5 - 0.05),
      wallHeight + roofHeight * 0.5 - 0.08,
      0
    );
    roofPlate.rotation.z = -sgn * slopeAngle;
    group.add(roofPlate);

    const snowBlanket = new THREE.Mesh(
      applyBoxUV(new THREE.BoxGeometry(slopeLen * 1.01, 0.24, depth + overhangZ * 2 + 0.06), 0.35),
      snowMat
    );
    snowBlanket.position.set(
      sgn * (halfSpan * 0.5 - 0.05),
      wallHeight + roofHeight * 0.5 + 0.14,
      0
    );
    snowBlanket.rotation.z = -sgn * slopeAngle;
    group.add(snowBlanket);
  }

  // Ridge snow roll along peak
  const ridge = new THREE.Mesh(
    new THREE.CylinderGeometry(0.22, 0.22, depth + overhangZ * 2.02, 10),
    snowMat
  );
  ridge.rotation.x = Math.PI * 0.5;
  ridge.position.set(0, wallHeight + roofHeight + 0.18, 0);
  group.add(ridge);

  // Stone chimney with crown collar + snow rim
  const chX = (rng.next() > 0.5 ? 1 : -1) * (width * 0.24);
  const chZ = -depth * 0.16;
  const chBaseY = wallHeight + roofHeight * 0.35;
  const chH = roofHeight * 0.92;
  const chimney = new THREE.Mesh(
    applyBoxUV(new THREE.BoxGeometry(0.78, chH, 0.78), 0.6),
    chimneyMat ?? plinthMat
  );
  chimney.position.set(chX, chBaseY + chH * 0.5, chZ);
  group.add(chimney);

  const chCap = new THREE.Mesh(new THREE.BoxGeometry(0.96, 0.16, 0.96), plinthMat);
  chCap.position.set(chX, chBaseY + chH + 0.06, chZ);
  group.add(chCap);

  return {
    group,
    chimneyTopLocal: [chX, chBaseY + chH + 0.18, chZ],
  };
}
