// M10 General Composable Architectural & Urban Industrial Components (`chl-three/arch`)
// Scene-agnostic, physical-scale (meters), real solid thickness, beveled edges, weighted normals,
// and explicit `near | mid | far` LOD governance.

import * as THREE from "three";
import {
  applyBoxUVLocal,
  applyShading,
  createCurveExtrusion,
  createFastener,
  createRoundedBox,
  createRoundedFrame,
  displaceGeometry,
  mergeGeometries,
  normalizeLod,
  solidifySurface,
  subdivideGeometry,
} from "./geometry.mjs";

function seededNoise3(x, y, z, seed = 101) {
  const s = Math.sin(x * 12.9898 + y * 78.233 + z * 37.719 + seed * 1.37) * 43758.5453;
  return s - Math.floor(s);
}

function smoothNoise3(x, y, z, seed = 101) {
  const ix = Math.floor(x), iy = Math.floor(y), iz = Math.floor(z);
  const fx = x - ix, fy = y - iy, fz = z - iz;
  const ux = fx * fx * (3 - 2 * fx);
  const uy = fy * fy * (3 - 2 * fy);
  const uz = fz * fz * (3 - 2 * fz);
  const lerp = (a, b, t) => a + (b - a) * t;
  const n000 = seededNoise3(ix, iy, iz, seed);
  const n100 = seededNoise3(ix + 1, iy, iz, seed);
  const n010 = seededNoise3(ix, iy + 1, iz, seed);
  const n110 = seededNoise3(ix + 1, iy + 1, iz, seed);
  const n001 = seededNoise3(ix, iy, iz + 1, seed);
  const n101 = seededNoise3(ix + 1, iy, iz + 1, seed);
  const n011 = seededNoise3(ix, iy + 1, iz + 1, seed);
  const n111 = seededNoise3(ix + 1, iy + 1, iz + 1, seed);
  return lerp(
    lerp(lerp(n000, n100, ux), lerp(n010, n110, ux), uy),
    lerp(lerp(n001, n101, ux), lerp(n011, n111, ux), uy),
    uz
  );
}

/**
 * Builds a real solid-thickness wall centered on X/Z with base at y=0, supporting arbitrary
 * rectangular or arched openings, beveled reveals, integrated baseboard/plinth, and top cornice/coping.
 */
export function buildThickWallWithOpenings({
  width = 5.0,
  height = 3.2,
  thickness = 0.24,
  openings = [], // [{ x, y, w, h, archHeight?: number }] (y = bottom of opening)
  bevel = 0.008,
  baseboard = { height: 0.14, depth: 0.024 },
  cornice = { height: 0.12, overhang: 0.07 },
  uvPerMeter = 0.5,
  wallMat,
  trimMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const group = new THREE.Group();
  group.name = "thick_wall";

  const bev = Math.min(bevel, thickness * 0.2);
  const hw = width * 0.5;
  const shape = new THREE.Shape();
  shape.moveTo(-hw, 0);
  shape.lineTo(hw, 0);
  shape.lineTo(hw, height);
  shape.lineTo(-hw, height);
  shape.closePath();

  // Cut exact openings (doors/windows/arches) directly through solid wall mass
  for (const op of openings) {
    const ox0 = op.x - op.w * 0.5;
    const ox1 = op.x + op.w * 0.5;
    const oy0 = Math.max(0.002, op.y ?? 0);
    const oy1 = Math.min(height - 0.02, oy0 + op.h);
    const hole = new THREE.Path();
    if (op.archHeight && op.archHeight > 0.01) {
      const springY = Math.max(oy0 + 0.05, oy1 - op.archHeight);
      hole.moveTo(ox0, oy0);
      hole.lineTo(ox0, springY);
      hole.quadraticCurveTo(ox0, oy1, op.x, oy1);
      hole.quadraticCurveTo(ox1, oy1, ox1, springY);
      hole.lineTo(ox1, oy0);
      hole.closePath();
    } else {
      hole.moveTo(ox0, oy0);
      hole.lineTo(ox0, oy1);
      hole.lineTo(ox1, oy1);
      hole.lineTo(ox1, oy0);
      hole.closePath();
    }
    shape.holes.push(hole);
  }

  const coreT = Math.max(0.02, thickness - bev * 2);
  let wallGeo = new THREE.ExtrudeGeometry(shape, {
    depth: coreT,
    bevelEnabled: bev > 0.0005,
    bevelThickness: bev,
    bevelSize: bev,
    bevelSegments: effLod === "far" ? 1 : 2,
    curveSegments: effLod === "far" ? 8 : 16,
  });
  wallGeo.translate(0, 0, -coreT * 0.5);
  wallGeo = applyShading(wallGeo, "weighted", { creaseAngleDeg: 42, areaPower: 2.2 });
  applyBoxUVLocal(wallGeo, uvPerMeter);
  group.add(new THREE.Mesh(wallGeo, wallMat));

  // Integrated baseboard / plinth (automatically split around floor-reaching door openings!)
  if (baseboard && baseboard.height > 0.005) {
    const bh = baseboard.height;
    const bd = baseboard.depth ?? 0.024;
    const doorGaps = openings
      .filter((o) => (o.y ?? 0) < bh)
      .map((o) => [o.x - o.w * 0.5 - 0.02, o.x + o.w * 0.5 + 0.02])
      .sort((a, b) => a[0] - b[0]);

    const spans = [];
    let cursor = -hw;
    for (const [g0, g1] of doorGaps) {
      if (g0 > cursor + 0.02) spans.push([cursor, Math.min(hw, g0)]);
      cursor = Math.max(cursor, g1);
    }
    if (cursor < hw - 0.02) spans.push([cursor, hw]);

    for (const [x0, x1] of spans) {
      const spanW = x1 - x0;
      const g = createRoundedBox(spanW, bh, thickness + bd * 2, {
        radius: Math.min(0.008, bd * 0.45),
        segments: effLod === "far" ? 1 : 2,
        uvPerMeter: 0.8,
        lod: effLod,
      });
      const m = new THREE.Mesh(g, trimMat ?? wallMat);
      m.position.set((x0 + x1) * 0.5, bh * 0.5, 0);
      group.add(m);
    }
  }

  // Top projecting architectural cornice / stone coping with drip edge bevel
  if (cornice && cornice.height > 0.005) {
    const ch = cornice.height;
    const ov = cornice.overhang ?? 0.06;
    const capGeo = createRoundedBox(width + ov * 2, ch, thickness + ov * 2, {
      radius: Math.min(0.014, ch * 0.25),
      segments: effLod === "far" ? 1 : 3,
      uvPerMeter: 0.8,
      lod: effLod,
    });
    const cap = new THREE.Mesh(capGeo, trimMat ?? wallMat);
    cap.position.set(0, height + ch * 0.5 - 0.005, 0);
    group.add(cap);

    // Underside cornice shadow molding
    if (effLod !== "far") {
      const subGeo = createRoundedBox(width + ov * 1.1, ch * 0.42, thickness + ov * 1.1, {
        radius: 0.006,
        chamfer: true,
        uvPerMeter: 0.8,
        lod: effLod,
      });
      const sub = new THREE.Mesh(subGeo, trimMat ?? wallMat);
      sub.position.set(0, height - ch * 0.22, 0);
      group.add(sub);
    }
  }

  return group;
}

/**
 * Builds a high-precision multi-layer architectural window:
 * outer beveled frame + inner sash + angled glass glazing beads + true solid-thickness glass
 * + sloped projecting sill with underside drip edge groove + lintel + lever latch.
 */
export function buildArchitecturalWindow({
  width = 1.24,
  height = 1.48,
  wallThickness = 0.24,
  panesX = 2,
  panesY = 2,
  frameWidth = 0.072,
  sashWidth = 0.044,
  glassThickness = 0.014,
  frameMat,
  beadMat = null,
  glassMat,
  sillMat = null,
  hardwareMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "architectural_window";

  const frameDepth = Math.min(wallThickness * 0.65, 0.14);

  // 1. Outer hollow beveled frame (zero overlapping BoxGeometry corners!)
  const outerFrame = new THREE.Mesh(
    createRoundedFrame({
      width,
      height,
      depth: frameDepth,
      border: frameWidth,
      bevel: 0.007,
      uvPerMeter: 1.2,
      lod: effLod,
    }),
    frameMat
  );
  g.add(outerFrame);

  // 2. Inner recessed sash frame
  const innerW = width - frameWidth * 1.85;
  const innerH = height - frameWidth * 1.85;
  const sashDepth = frameDepth * 0.56;
  const sashFrame = new THREE.Mesh(
    createRoundedFrame({
      width: innerW,
      height: innerH,
      depth: sashDepth,
      border: sashWidth,
      bevel: 0.005,
      uvPerMeter: 1.4,
      lod: effLod,
    }),
    frameMat
  );
  sashFrame.position.z = -0.012;
  g.add(sashFrame);

  // 3. Mullions (beveled bars)
  const glassW = Math.max(0.08, innerW - sashWidth * 1.8);
  const glassH = Math.max(0.08, innerH - sashWidth * 1.8);
  for (let ix = 1; ix < panesX; ix++) {
    const x = -glassW * 0.5 + (glassW * ix) / panesX;
    const mull = new THREE.Mesh(
      createRoundedBox(0.032, glassH + 0.02, sashDepth * 0.72, {
        radius: 0.004,
        segments: effLod === "far" ? 1 : 2,
        lod: effLod,
      }),
      frameMat
    );
    mull.position.set(x, 0, -0.012);
    g.add(mull);
  }
  for (let iy = 1; iy < panesY; iy++) {
    const y = -glassH * 0.5 + (glassH * iy) / panesY;
    const transom = new THREE.Mesh(
      createRoundedBox(glassW + 0.02, 0.032, sashDepth * 0.72, {
        radius: 0.004,
        segments: effLod === "far" ? 1 : 2,
        lod: effLod,
      }),
      frameMat
    );
    transom.position.set(0, y, -0.012);
    g.add(transom);
  }

  // 4. Glazing beads (玻璃压条) around each pane perimeter (near/mid LOD)
  if (effLod !== "far") {
    const paneW = glassW / panesX;
    const paneH = glassH / panesY;
    const beadM = beadMat ?? frameMat;
    for (let ix = 0; ix < panesX; ix++) {
      for (let iy = 0; iy < panesY; iy++) {
        const cx = -glassW * 0.5 + paneW * (ix + 0.5);
        const cy = -glassH * 0.5 + paneH * (iy + 0.5);
        const beadGeo = createRoundedFrame({
          width: paneW - 0.018,
          height: paneH - 0.018,
          depth: glassThickness + 0.016,
          border: 0.014,
          bevel: 0.003,
          uvPerMeter: 2.0,
          lod: effLod,
        });
        const bead = new THREE.Mesh(beadGeo, beadM);
        bead.position.set(cx, cy, -0.012);
        g.add(bead);
      }
    }
  }

  // 5. True solid-thickness glass pane (NEVER a 0-thickness plane!)
  const glassMesh = new THREE.Mesh(
    createRoundedBox(glassW, glassH, glassThickness, {
      radius: 0.002,
      chamfer: true,
      uvPerMeter: 1.0,
      lod: "far",
    }),
    glassMat
  );
  glassMesh.position.z = -0.012;
  g.add(glassMesh);

  // 6. Sloped projecting window sill with real underside drip groove (窗台和滴水沿)
  const sillW = width + 0.16;
  const sillDepth = wallThickness * 0.55 + 0.11;
  const sillProfile = new THREE.Shape();
  // Cross section in (z_outward, y_up) plane, extruded along X
  sillProfile.moveTo(-wallThickness * 0.35, -0.06);
  sillProfile.lineTo(sillDepth - 0.045, -0.06);
  // Real undercut drip groove (滴水槽)
  sillProfile.lineTo(sillDepth - 0.045, -0.046);
  sillProfile.lineTo(sillDepth - 0.025, -0.046);
  sillProfile.lineTo(sillDepth - 0.025, -0.064);
  sillProfile.lineTo(sillDepth, -0.064);
  sillProfile.lineTo(sillDepth, -0.018);
  // Sloped rain-shedding top deck
  sillProfile.lineTo(-wallThickness * 0.35, 0.004);
  sillProfile.closePath();

  let sillGeo = new THREE.ExtrudeGeometry(sillProfile, {
    depth: sillW - 0.016,
    bevelEnabled: true,
    bevelThickness: 0.008,
    bevelSize: 0.006,
    bevelSegments: effLod === "far" ? 1 : 2,
  });
  sillGeo.rotateY(-Math.PI * 0.5);
  // Seat sloped sill flush under the bottom of the outer window frame (zero gap!)
  sillGeo.translate(sillW * 0.5 - 0.008, -height * 0.5 + 0.008, 0.02);
  sillGeo = applyShading(sillGeo, "weighted", { creaseAngleDeg: 40, areaPower: 2.0 });
  applyBoxUVLocal(sillGeo, 0.9);
  g.add(new THREE.Mesh(sillGeo, sillMat ?? frameMat));

  // 7. Projecting stone/concrete lintel above window
  const lintel = new THREE.Mesh(
    createRoundedBox(width + 0.18, 0.10, wallThickness * 0.55 + 0.06, {
      radius: 0.01,
      segments: effLod === "far" ? 1 : 2,
      uvPerMeter: 0.9,
      lod: effLod,
    }),
    sillMat ?? frameMat
  );
  lintel.position.set(0, height * 0.5 + 0.045, 0.02);
  g.add(lintel);

  // 8. Window sash latch handle (near/mid LOD)
  if (effLod !== "far") {
    const hMat = hardwareMat ?? frameMat;
    const plate = new THREE.Mesh(
      createRoundedBox(0.022, 0.075, 0.010, { radius: 0.003, lod: effLod }),
      hMat
    );
    plate.position.set(0.016, -0.05, sashDepth * 0.5 - 0.006);
    g.add(plate);
    const lever = new THREE.Mesh(
      createRoundedBox(0.016, 0.09, 0.014, { radius: 0.005, lod: effLod }),
      hMat
    );
    lever.position.set(0.016, -0.085, sashDepth * 0.5 + 0.014);
    g.add(lever);
  }

  return g;
}

/**
 * Builds a real-thickness architectural door with beveled jamb frame, recessed multi-panel door leaf,
 * optional transom glass window, barrel hinges, lockplate, lever handle, and threshold strip.
 * Bottom rests at y = 0.
 */
export function buildArchitecturalDoor({
  width = 0.98,
  height = 2.16,
  wallThickness = 0.24,
  frameWidth = 0.075,
  leafThickness = 0.048,
  withGlassUpper = true,
  frameMat,
  doorMat,
  hardwareMat = null,
  glassMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "architectural_door";

  const frameDepth = wallThickness + 0.03;
  // 3-sided door casing (left jamb, right jamb, header) with beveled edges
  const jambL = new THREE.Mesh(
    createRoundedBox(frameWidth, height, frameDepth, { radius: 0.007, lod: effLod }),
    frameMat
  );
  jambL.position.set(-width * 0.5 + frameWidth * 0.5, height * 0.5, 0);
  g.add(jambL);

  const jambR = new THREE.Mesh(
    createRoundedBox(frameWidth, height, frameDepth, { radius: 0.007, lod: effLod }),
    frameMat
  );
  jambR.position.set(width * 0.5 - frameWidth * 0.5, height * 0.5, 0);
  g.add(jambR);

  const header = new THREE.Mesh(
    createRoundedBox(width + 0.06, frameWidth * 1.1, frameDepth + 0.01, { radius: 0.008, lod: effLod }),
    frameMat
  );
  header.position.set(0, height - frameWidth * 0.5, 0);
  g.add(header);

  // Metal threshold wear strip at bottom
  const thresh = new THREE.Mesh(
    createRoundedBox(width - frameWidth * 1.6, 0.018, frameDepth * 0.85, {
      radius: 0.004,
      lod: effLod,
    }),
    hardwareMat ?? frameMat
  );
  thresh.position.set(0, 0.009, 0);
  g.add(thresh);

  // Door leaf dimensions (with crisp 4mm reveal gap inside jamb!)
  const leafW = width - frameWidth * 2 - 0.008;
  const leafH = height - frameWidth - 0.022;
  const leafY = 0.018 + leafH * 0.5;
  const leafZ = -0.02;

  if (withGlassUpper && glassMat) {
    // Upper glazing cutout door leaf using createRoundedFrame + lower solid kick panel
    const lowerH = leafH * 0.44;
    const upperH = leafH - lowerH;

    const lowerBlock = new THREE.Mesh(
      createRoundedBox(leafW, lowerH, leafThickness, { radius: 0.006, lod: effLod }),
      doorMat
    );
    lowerBlock.position.set(0, 0.018 + lowerH * 0.5, leafZ);
    g.add(lowerBlock);

    // Recessed decorative lower molding frame
    const mold = new THREE.Mesh(
      createRoundedFrame({
        width: leafW - 0.16,
        height: lowerH - 0.18,
        depth: leafThickness + 0.016,
        border: 0.045,
        bevel: 0.006,
        lod: effLod,
      }),
      doorMat
    );
    mold.position.set(0, 0.018 + lowerH * 0.5, leafZ);
    g.add(mold);

    const upperFrame = new THREE.Mesh(
      createRoundedFrame({
        width: leafW,
        height: upperH,
        depth: leafThickness,
        border: 0.10,
        bevel: 0.006,
        lod: effLod,
      }),
      doorMat
    );
    upperFrame.position.set(0, 0.018 + lowerH + upperH * 0.5, leafZ);
    g.add(upperFrame);

    // Solid glass pane inside upper window
    const pane = new THREE.Mesh(
      createRoundedBox(leafW - 0.18, upperH - 0.18, 0.012, { radius: 0.002, chamfer: true, lod: "far" }),
      glassMat
    );
    pane.position.set(0, 0.018 + lowerH + upperH * 0.5, leafZ);
    g.add(pane);
  } else {
    const leaf = new THREE.Mesh(
      createRoundedBox(leafW, leafH, leafThickness, { radius: 0.006, lod: effLod }),
      doorMat
    );
    leaf.position.set(0, leafY, leafZ);
    g.add(leaf);
  }

  // Hardware: escutcheon lockplate, curved lever handle, keyhole, 3 barrel hinges
  const hMat = hardwareMat ?? frameMat;
  if (effLod !== "far") {
    const handleX = leafW * 0.5 - 0.085;
    const handleY = 1.02;
    for (const sgn of [-1, 1]) {
      const zFace = leafZ + sgn * (leafThickness * 0.5);
      const esc = new THREE.Mesh(
        createRoundedBox(0.042, 0.18, 0.009, { radius: 0.004, lod: effLod }),
        hMat
      );
      esc.position.set(handleX, handleY, zFace + sgn * 0.004);
      g.add(esc);

      const neck = new THREE.Mesh(new THREE.CylinderGeometry(0.011, 0.011, 0.042, 12), hMat);
      neck.rotation.x = Math.PI * 0.5;
      neck.position.set(handleX, handleY + 0.025, zFace + sgn * 0.024);
      g.add(neck);

      const grip = new THREE.Mesh(
        createRoundedBox(0.115, 0.020, 0.016, { radius: 0.007, lod: effLod }),
        hMat
      );
      grip.position.set(handleX - 0.046, handleY + 0.025, zFace + sgn * 0.046);
      g.add(grip);
    }

    // 3 barrel hinges along left jamb
    for (const hy of [0.32, 1.08, 1.82]) {
      const hinge = new THREE.Mesh(new THREE.CylinderGeometry(0.009, 0.009, 0.085, 10), hMat);
      hinge.position.set(-leafW * 0.5 - 0.004, hy, leafZ + leafThickness * 0.5 + 0.004);
      g.add(hinge);
    }
  }

  return g;
}

/**
 * Builds chamfered architectural stairs with bullnose treads, stringers, posts, and continuous swept handrail.
 */
export function buildStairsAndRailing({
  steps = 5,
  width = 1.25,
  riser = 0.165,
  tread = 0.29,
  nosing = 0.024,
  hasRailing = true,
  stepMat,
  railMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "stairs_and_railing";

  for (let i = 0; i < steps; i++) {
    const yTop = (i + 1) * riser;
    const zFront = -i * tread;
    // Riser slab
    const rMesh = new THREE.Mesh(
      createRoundedBox(width, riser, tread, { radius: 0.006, lod: effLod }),
      stepMat
    );
    rMesh.position.set(0, yTop - riser * 0.5, zFront - tread * 0.5);
    g.add(rMesh);

    // Projecting bullnose tread cap
    const cap = new THREE.Mesh(
      createRoundedBox(width + 0.02, 0.036, tread + nosing, {
        radius: 0.012,
        segments: effLod === "far" ? 1 : 3,
        lod: effLod,
      }),
      stepMat
    );
    cap.position.set(0, yTop - 0.018, zFront - tread * 0.5 + nosing * 0.5);
    g.add(cap);
  }

  if (hasRailing) {
    const rM = railMat ?? stepMat;
    const railH = 0.92;
    const railProfile = [];
    const rSides = effLod === "far" ? 6 : 12;
    for (let k = 0; k < rSides; k++) {
      const a = (k / rSides) * Math.PI * 2;
      railProfile.push([Math.cos(a) * 0.022, Math.sin(a) * 0.022]);
    }
    for (const side of [-1, 1]) {
      const rx = side * (width * 0.5 - 0.04);
      const pts = [
        [rx, railH + riser * 0.5, 0.08],
        [rx, railH + steps * riser * 0.5, -steps * tread * 0.5],
        [rx, railH + steps * riser, -steps * tread - 0.08],
      ];
      const railGeo = createCurveExtrusion(railProfile, pts, {
        tubularSegments: 16,
        lod: effLod,
      });
      g.add(new THREE.Mesh(railGeo, rM));

      // Vertical balusters anchored onto each step
      const stepStride = effLod === "far" ? 2 : 1;
      for (let i = 0; i < steps; i += stepStride) {
        const yBase = (i + 1) * riser;
        const zPos = -i * tread - tread * 0.5;
        const post = new THREE.Mesh(
          new THREE.CylinderGeometry(0.014, 0.014, railH, effLod === "far" ? 6 : 10),
          rM
        );
        post.position.set(rx, yBase + railH * 0.5, zPos);
        g.add(post);
      }
    }
  }
  return g;
}

/**
 * Builds a real-thickness corrugated metal or solid awning canopy with beveled perimeter frame,
 * wall brackets, and hex mounting bolts.
 */
export function buildCanopy({
  width = 2.4,
  depth = 1.05,
  slopeDeg = 12,
  corrugated = true,
  brackets = 3,
  roofMat,
  frameMat,
  hardwareMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "canopy";
  const slopeRad = (slopeDeg * Math.PI) / 180;

  const roofGroup = new THREE.Group();
  roofGroup.rotation.x = slopeRad;

  if (corrugated && effLod !== "far") {
    const segX = effLod === "near" ? 48 : 24;
    const sheet = new THREE.PlaneGeometry(width - 0.06, depth - 0.06, segX, 4);
    sheet.rotateX(-Math.PI * 0.5);
    const pos = sheet.attributes.position;
    for (let i = 0; i < pos.count; i++) {
      const x = pos.getX(i);
      pos.setY(i, Math.sin(x * 26.0) * 0.012);
    }
    const solidSheet = solidifySurface(sheet, { thickness: 0.008, uvPerMeter: 1.5 });
    const mesh = new THREE.Mesh(solidSheet, roofMat);
    mesh.position.set(0, 0.01, depth * 0.5);
    roofGroup.add(mesh);
  } else {
    const plate = new THREE.Mesh(
      createRoundedBox(width - 0.04, 0.018, depth - 0.04, { radius: 0.005, lod: effLod }),
      roofMat
    );
    plate.position.set(0, 0.01, depth * 0.5);
    roofGroup.add(plate);
  }

  // Beveled perimeter fascia drip frame
  const fascia = new THREE.Mesh(
    createRoundedFrame({
      width,
      height: depth,
      depth: 0.055,
      border: 0.042,
      bevel: 0.006,
      lod: effLod,
    }),
    frameMat
  );
  fascia.rotation.x = Math.PI * 0.5;
  fascia.position.set(0, 0.0, depth * 0.5);
  roofGroup.add(fascia);
  g.add(roofGroup);

  // Wall-mounted steel triangular brackets + bolts
  const boltGeo = createFastener({ kind: "hex_bolt", radius: 0.009, height: 0.007, lod: effLod });
  for (let i = 0; i < brackets; i++) {
    const frac = brackets === 1 ? 0.5 : i / (brackets - 1);
    const bx = -width * 0.42 + frac * width * 0.84;
    const plate = new THREE.Mesh(
      createRoundedBox(0.055, 0.34, 0.014, { radius: 0.003, lod: effLod }),
      frameMat
    );
    plate.position.set(bx, -0.17, 0.007);
    g.add(plate);

    const strutLen = Math.hypot(depth * 0.72, 0.28);
    const strut = new THREE.Mesh(
      createRoundedBox(0.032, 0.032, strutLen, { radius: 0.004, lod: effLod }),
      frameMat
    );
    strut.position.set(bx, -0.19, depth * 0.36);
    strut.rotation.x = -Math.atan2(0.18, depth * 0.72);
    g.add(strut);

    if (boltGeo) {
      for (const by of [-0.06, -0.28]) {
        const b = new THREE.Mesh(boltGeo, hardwareMat ?? frameMat);
        b.rotation.x = Math.PI * 0.5;
        b.position.set(bx, by, 0.014);
        g.add(b);
      }
    }
  }

  return g;
}

/**
 * Builds a swept architectural downspout drainpipe with flanged collars and wall clamps.
 */
export function buildDrainpipeAndCables({
  pathPoints,
  radius = 0.042,
  clampIndices = [],
  pipeMat,
  clampMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "drainpipe";

  const sides = effLod === "far" ? 8 : 16;
  const ring = [];
  for (let i = 0; i < sides; i++) {
    const a = (i / sides) * Math.PI * 2;
    ring.push([Math.cos(a) * radius, Math.sin(a) * radius]);
  }
  const pipeGeo = createCurveExtrusion(ring, pathPoints, {
    tubularSegments: 28,
    capEnds: true,
    lod: effLod,
  });
  g.add(new THREE.Mesh(pipeGeo, pipeMat));

  // Wall clamp rings with mounting tabs
  const boltGeo = createFastener({ kind: "hex_bolt", radius: 0.006, height: 0.005, lod: effLod });
  const cMat = clampMat ?? pipeMat;
  for (const idx of clampIndices) {
    const p = pathPoints[idx];
    if (!p) continue;
    const collar = new THREE.Mesh(
      new THREE.CylinderGeometry(radius + 0.008, radius + 0.008, 0.036, sides),
      cMat
    );
    collar.position.set(p[0], p[1], p[2]);
    g.add(collar);
    if (boltGeo) {
      for (const sgn of [-1, 1]) {
        const b = new THREE.Mesh(boltGeo, cMat);
        b.rotation.x = Math.PI * 0.5;
        b.position.set(p[0] + sgn * (radius + 0.018), p[1], p[2] - 0.01);
        g.add(b);
      }
    }
  }
  return g;
}

/**
 * Builds a physical catenary cable sagging smoothly between `start` and `end`.
 */
export function buildCatenaryCable({
  start = [-2, 3, 0],
  end = [2, 3, 0],
  sag = 0.42,
  radius = 0.010,
  mat,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const segs = effLod === "far" ? 8 : 18;
  const pts = [];
  for (let i = 0; i <= segs; i++) {
    const t = i / segs;
    const sagOffset = 4.0 * t * (1.0 - t) * sag;
    pts.push([
      start[0] + (end[0] - start[0]) * t,
      start[1] + (end[1] - start[1]) * t - sagOffset,
      start[2] + (end[2] - start[2]) * t,
    ]);
  }
  const sides = effLod === "far" ? 5 : 8;
  const ring = [];
  for (let i = 0; i < sides; i++) {
    const a = (i / sides) * Math.PI * 2;
    ring.push([Math.cos(a) * radius, Math.sin(a) * radius]);
  }
  const geo = createCurveExtrusion(ring, pts, { tubularSegments: segs, capEnds: true, lod: effLod });
  return new THREE.Mesh(geo, mat);
}

/**
 * Builds a high-precision metallic AC outdoor condenser unit:
 * rounded sheet-metal housing, physical top/side panel seam gaps, concentric circular protective fan grille,
 * recessed dark shroud & 3-blade twisted impeller, copper service valves, L-brackets, rubber pads, and hex bolts!
 * Centered on X, back flush near z = -depth*0.5, bottom of cabinet at y = 0.
 */
export function buildAcOutdoorUnit({
  width = 0.84,
  height = 0.60,
  depth = 0.34,
  bodyMat,
  darkMat,
  grilleMat = null,
  copperMat = null,
  bracketMat = null,
  boltMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "ac_outdoor_unit";

  const gMat = grilleMat ?? darkMat;
  const bMat = bracketMat ?? darkMat;
  const fMat = boltMat ?? bMat;

  // 1. Main rounded sheet-metal chassis (with recessed physical seam gap under top lid!)
  const mainH = height - 0.042;
  const mainBody = new THREE.Mesh(
    createRoundedBox(width, mainH, depth, {
      radius: 0.018,
      segments: effLod === "far" ? 1 : 3,
      uvPerMeter: 1.5,
      lod: effLod,
    }),
    bodyMat
  );
  mainBody.position.set(0, mainH * 0.5, 0);
  g.add(mainBody);

  // Dark inner seam strip so the 5mm panel gap reads as a real physical recess under side light
  const seamStrip = new THREE.Mesh(
    createRoundedBox(width - 0.014, 0.012, depth - 0.014, { radius: 0.002, chamfer: true, lod: "far" }),
    darkMat
  );
  seamStrip.position.set(0, mainH + 0.004, 0);
  g.add(seamStrip);

  // Overhanging rounded sheet-metal top lid
  const topLid = new THREE.Mesh(
    createRoundedBox(width + 0.012, 0.036, depth + 0.012, {
      radius: 0.012,
      segments: effLod === "far" ? 1 : 3,
      uvPerMeter: 1.5,
      lod: effLod,
    }),
    bodyMat
  );
  topLid.position.set(0, mainH + 0.024, 0);
  g.add(topLid);

  // Right-side raised service panel with chamfered edges + seam gap
  const svcPanel = new THREE.Mesh(
    createRoundedBox(width * 0.25, mainH * 0.86, 0.014, {
      radius: 0.005,
      segments: effLod === "far" ? 1 : 2,
      lod: effLod,
    }),
    bodyMat
  );
  svcPanel.position.set(width * 0.34, mainH * 0.5, depth * 0.5 + 0.003);
  g.add(svcPanel);

  // 2. Recessed circular fan cavity + 3-blade twisted fan rotor + concentric safety grille
  const fanX = -width * 0.14;
  const fanY = mainH * 0.52;
  const fanR = Math.min(width, mainH) * 0.40;
  const zFront = depth * 0.5;

  // Beveled shroud collar ring
  const shroudOuter = new THREE.Mesh(
    new THREE.TorusGeometry(fanR, 0.016, effLod === "far" ? 6 : 12, effLod === "far" ? 16 : 32),
    bodyMat
  );
  shroudOuter.position.set(fanX, fanY, zFront + 0.004);
  g.add(shroudOuter);

  // Dark recessed fan chamber backing
  const cavity = new THREE.Mesh(
    new THREE.CylinderGeometry(fanR - 0.008, fanR - 0.008, 0.012, effLod === "far" ? 16 : 28),
    darkMat
  );
  cavity.rotation.x = Math.PI * 0.5;
  cavity.position.set(fanX, fanY, zFront - 0.002);
  g.add(cavity);

  // Fan hub + 3 pitched impeller blades
  if (effLod !== "far") {
    const hub = new THREE.Mesh(new THREE.CylinderGeometry(0.048, 0.052, 0.022, 16), darkMat);
    hub.rotation.x = Math.PI * 0.5;
    hub.position.set(fanX, fanY, zFront + 0.008);
    g.add(hub);

    for (let b = 0; b < 3; b++) {
      const ang = (b / 3) * Math.PI * 2 + 0.35;
      const bladeGroup = new THREE.Group();
      bladeGroup.position.set(fanX, fanY, zFront + 0.007);
      bladeGroup.rotation.z = ang;
      const blade = new THREE.Mesh(
        createRoundedBox(fanR * 0.72, 0.095, 0.008, { radius: 0.003, lod: "mid" }),
        darkMat
      );
      blade.position.set(fanR * 0.44, 0, 0);
      blade.rotation.x = 0.42;
      bladeGroup.add(blade);
      g.add(bladeGroup);
    }

    // Concentric wire safety grille rings + 4 radial support spokes
    const ringCount = effLod === "near" ? 5 : 3;
    for (let ri = 1; ri <= ringCount; ri++) {
      const r = (fanR * 0.94 * ri) / ringCount;
      const wire = new THREE.Mesh(
        new THREE.TorusGeometry(r, 0.0035, 6, effLod === "near" ? 28 : 16),
        gMat
      );
      wire.position.set(fanX, fanY, zFront + 0.019);
      g.add(wire);
    }
    for (let si = 0; si < 4; si++) {
      const a = (si / 4) * Math.PI;
      const spoke = new THREE.Mesh(
        new THREE.CylinderGeometry(0.0035, 0.0035, fanR * 1.92, 6),
        gMat
      );
      spoke.position.set(fanX, fanY, zFront + 0.019);
      spoke.rotation.z = a + Math.PI * 0.25;
      g.add(spoke);
    }
  }

  // 3. Side service valve cover + dual bent copper refrigerant pipes
  const valveCover = new THREE.Mesh(
    createRoundedBox(0.07, 0.22, 0.14, { radius: 0.01, lod: effLod }),
    bodyMat
  );
  valveCover.position.set(width * 0.5 + 0.025, 0.18, -0.02);
  g.add(valveCover);

  if (effLod !== "far") {
    const cMat = copperMat ?? bMat;
    const pipeRing = [];
    for (let k = 0; k < 10; k++) {
      const a = (k / 10) * Math.PI * 2;
      pipeRing.push([Math.cos(a) * 0.012, Math.sin(a) * 0.012]);
    }
    for (const pz of [-0.04, 0.015]) {
      const pGeo = createCurveExtrusion(
        pipeRing,
        [
          [width * 0.5 + 0.02, 0.12, pz],
          [width * 0.5 + 0.09, 0.10, pz],
          [width * 0.5 + 0.11, 0.02, pz - 0.10],
          [width * 0.5 + 0.06, -0.08, -depth * 0.5 - 0.06],
        ],
        { tubularSegments: 14, lod: effLod }
      );
      g.add(new THREE.Mesh(pGeo, cMat));
    }
  }

  // 4. Heavy steel L-brackets + rubber anti-vibration pads + real hex bolts!
  const boltGeo = createFastener({ kind: "hex_bolt", radius: 0.0085, height: 0.007, lod: effLod });
  for (const bx of [-width * 0.34, width * 0.34]) {
    // Rubber isolation feet under chassis
    for (const fz of [-depth * 0.34, depth * 0.34]) {
      const pad = new THREE.Mesh(
        createRoundedBox(0.06, 0.022, 0.06, { radius: 0.004, lod: effLod }),
        darkMat
      );
      pad.position.set(bx, -0.011, fz);
      g.add(pad);
    }

    // Horizontal L-bracket arm
    const hArm = new THREE.Mesh(
      createRoundedBox(0.048, 0.036, depth + 0.10, { radius: 0.004, lod: effLod }),
      bMat
    );
    hArm.position.set(bx, -0.040, -0.02);
    g.add(hArm);

    // Vertical wall plate arm
    const vArm = new THREE.Mesh(
      createRoundedBox(0.052, 0.44, 0.034, { radius: 0.004, lod: effLod }),
      bMat
    );
    vArm.position.set(bx, -0.22, -depth * 0.5 - 0.055);
    g.add(vArm);

    // Diagonal steel gusset brace
    const brace = new THREE.Mesh(
      createRoundedBox(0.030, 0.028, 0.38, { radius: 0.003, lod: effLod }),
      bMat
    );
    brace.position.set(bx, -0.19, -0.05);
    brace.rotation.x = 0.72;
    g.add(brace);

    if (boltGeo) {
      // Bolts clamping unit feet to L-bracket + wall anchor bolts
      for (const fz of [-depth * 0.34, depth * 0.34]) {
        const bFoot = new THREE.Mesh(boltGeo, fMat);
        bFoot.position.set(bx, 0.002, fz);
        g.add(bFoot);
      }
      for (const wy of [-0.08, -0.34]) {
        const bWall = new THREE.Mesh(boltGeo, fMat);
        bWall.rotation.x = Math.PI * 0.5;
        bWall.position.set(bx, wy, -depth * 0.5 - 0.038);
        g.add(bWall);
      }
    }
  }

  // Front service-panel corner screws (near LOD)
  if (boltGeo && effLod === "near") {
    const screwGeo = createFastener({ kind: "phillips_screw", radius: 0.0055, height: 0.004, withWasher: false, lod: effLod });
    for (const sx of [width * 0.24, width * 0.44]) {
      for (const sy of [0.08, mainH - 0.08]) {
        const sc = new THREE.Mesh(screwGeo, fMat);
        sc.rotation.x = Math.PI * 0.5;
        sc.position.set(sx, sy, depth * 0.5 + 0.010);
        g.add(sc);
      }
    }
  }

  return g;
}

/**
 * Builds a segmented weathered granite/concrete curbstone run along `points` (`[[x,y,z], ...]`),
 * with physical expansion joints (`jointGap`), beveled edges, subtle per-block weathering tilt,
 * and near-LOD-only top-edge chipping/wear displacement.
 */
export function buildCurbSegmentRun({
  points = [[-3, 0, 0], [3, 0, 0]],
  curbWidth = 0.18,
  curbHeight = 0.16,
  segmentLength = 0.90,
  jointGap = 0.014,
  wearAmp = 0.009,
  seed = 101,
  stoneMat,
  gutterMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "curb_segment_run";

  const pts = points.map((p) => (p.isVector3 ? p.clone() : new THREE.Vector3(p[0], p[1], p[2])));
  const curve = new THREE.CatmullRomCurve3(pts, false, "centripetal", 0.35);
  const totalLen = curve.getLength();
  const count = Math.max(1, Math.round(totalLen / (segmentLength + jointGap)));
  const pitch = totalLen / count;
  const blockLen = Math.max(0.15, pitch - jointGap);

  for (let i = 0; i < count; i++) {
    const tMid = (i + 0.5) / count;
    const pos = curve.getPointAt(Math.min(1, Math.max(0, tMid)));
    const tan = curve.getTangentAt(Math.min(1, Math.max(0, tMid))).normalize();
    const yaw = Math.atan2(tan.x, tan.z);

    // Individual weathered beveled stone block
    let blockGeo = createRoundedBox(curbWidth, curbHeight, blockLen, {
      radius: 0.022,
      segments: effLod === "far" ? 1 : 3,
      uvPerMeter: 1.1,
      lod: effLod,
    });

    // Near-LOD edge wear / micro-chipping along upper traffic-facing curb edge
    if (effLod === "near" && wearAmp > 0.0005) {
      blockGeo = subdivideGeometry(blockGeo, { levels: 1, lod: "near" });
      const blockSeed = seed + i * 31;
      blockGeo = displaceGeometry(
        blockGeo,
        (x, y, z) => {
          const n1 = smoothNoise3(x * 14.0, y * 14.0, z * 9.0, blockSeed) - 0.5;
          const n2 = smoothNoise3(x * 32.0, y * 28.0, z * 24.0, blockSeed + 7) - 0.5;
          // Occasional chipped notch along the exposed upper edge
          const chip = Math.max(0, smoothNoise3(z * 5.2, 0.3, x * 6.0, blockSeed + 19) - 0.68) * -2.8;
          return (n1 * 0.7 + n2 * 0.35 + chip);
        },
        {
          amplitude: wearAmp,
          lod: "near",
          // Mask displacement primarily onto the exposed upper half & road-facing edge
          maskFn: (_x, y) => Math.max(0.15, (y + curbHeight * 0.5) / curbHeight),
          shading: "weighted",
        }
      );
      applyBoxUVLocal(blockGeo, 1.1);
    }

    const mesh = new THREE.Mesh(blockGeo, stoneMat);
    // Subtle authentic settling variation (sub-millimeter height & 0.4 deg tilt)
    const settleY = (seededNoise3(i, 1, 2, seed) - 0.5) * 0.004;
    const tiltZ = (seededNoise3(i, 3, 4, seed) - 0.5) * 0.012;
    mesh.position.set(pos.x, pos.y + curbHeight * 0.5 + settleY, pos.z);
    mesh.rotation.set(0, yaw, tiltZ);
    g.add(mesh);

    // Optional concrete drainage gutter apron along road side
    if (gutterMat) {
      const apron = new THREE.Mesh(
        createRoundedBox(0.32, 0.028, blockLen + jointGap * 0.4, {
          radius: 0.005,
          chamfer: true,
          lod: "mid",
        }),
        gutterMat
      );
      const sideX = Math.cos(yaw) * (curbWidth * 0.5 + 0.16);
      const sideZ = -Math.sin(yaw) * (curbWidth * 0.5 + 0.16);
      apron.position.set(pos.x + sideX, pos.y + 0.012, pos.z + sideZ);
      apron.rotation.y = yaw;
      g.add(apron);
    }
  }

  return g;
}

/**
 * Builds a heavy recessed cast-iron utility manhole cover with collar ring, anti-slip tread ribs, and lugs.
 */
export function buildManholeCover({
  radius = 0.36,
  frameMat,
  lidMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "manhole_cover";
  const segs = effLod === "far" ? 16 : 32;

  // Outer cast-iron frame ring
  const outer = new THREE.Mesh(new THREE.TorusGeometry(radius, 0.032, 8, segs), frameMat);
  outer.rotation.x = Math.PI * 0.5;
  outer.position.y = 0.008;
  g.add(outer);

  // Recessed lid plate
  const lid = new THREE.Mesh(
    new THREE.CylinderGeometry(radius - 0.018, radius - 0.014, 0.022, segs),
    lidMat ?? frameMat
  );
  lid.position.y = 0.011;
  g.add(lid);

  // Concentric anti-slip ribs & cross bars (near/mid LOD)
  if (effLod !== "far") {
    for (const frac of [0.38, 0.68]) {
      const rib = new THREE.Mesh(new THREE.TorusGeometry(radius * frac, 0.006, 6, segs), lidMat ?? frameMat);
      rib.rotation.x = Math.PI * 0.5;
      rib.position.y = 0.022;
      g.add(rib);
    }
    for (let i = 0; i < 6; i++) {
      const a = (i / 6) * Math.PI;
      const bar = new THREE.Mesh(
        createRoundedBox(radius * 1.65, 0.009, 0.014, { radius: 0.002, chamfer: true, lod: "far" }),
        lidMat ?? frameMat
      );
      bar.position.y = 0.022;
      bar.rotation.y = a;
      g.add(bar);
    }
  }
  return g;
}

/**
 * Builds a galvanized street sign with capped pole, U-clamps, bolts, and rounded aluminum sign panel.
 */
export function buildStreetSign({
  height = 2.55,
  panelWidth = 0.56,
  panelHeight = 0.42,
  poleMat,
  signMat,
  clampMat = null,
  lod = "near",
} = {}) {
  const effLod = normalizeLod(lod);
  const g = new THREE.Group();
  g.name = "street_sign";

  const pole = new THREE.Mesh(
    new THREE.CylinderGeometry(0.030, 0.034, height, effLod === "far" ? 8 : 16),
    poleMat
  );
  pole.position.y = height * 0.5;
  g.add(pole);

  const cap = new THREE.Mesh(
    new THREE.SphereGeometry(0.032, 10, 6, 0, Math.PI * 2, 0, Math.PI * 0.5),
    poleMat
  );
  cap.position.y = height;
  g.add(cap);

  const panelY = height - panelHeight * 0.5 - 0.12;
  const panel = new THREE.Mesh(
    createRoundedBox(panelWidth, panelHeight, 0.012, {
      radius: 0.005,
      segments: effLod === "far" ? 1 : 2,
      lod: effLod,
    }),
    signMat
  );
  panel.position.set(0, panelY, 0.042);
  g.add(panel);

  if (effLod !== "far") {
    const cMat = clampMat ?? poleMat;
    const boltGeo = createFastener({ kind: "hex_bolt", radius: 0.006, height: 0.006, lod: effLod });
    for (const cy of [panelY - panelHeight * 0.3, panelY + panelHeight * 0.3]) {
      const clamp = new THREE.Mesh(new THREE.CylinderGeometry(0.036, 0.036, 0.024, 12), cMat);
      clamp.position.set(0, cy, 0);
      g.add(clamp);
      if (boltGeo) {
        const b = new THREE.Mesh(boltGeo, cMat);
        b.rotation.x = Math.PI * 0.5;
        b.position.set(0, cy, 0.048);
        g.add(b);
      }
    }
  }
  return g;
}
