#!/usr/bin/env bun
// Deterministic offline generator for M9 starter calibration assets in `assets/`.
// Generates:
//   1. assets/materials/calibration_pbr_2k/{albedo.png, normal.png, orm.png} (2048x2048)
//   2. assets/models/chamfer_pedestal_01.glb (beveled exhibition pedestal)
//   3. assets/hdri/studio_daylight_2k.hdr (2048x1024 Radiance RGBE equirectangular HDRI)

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { THREE, applyBoxUV, exportSceneToGlb } from "../packages/chl-three/src/index.mjs";
import { encodeRgbaToPng } from "../packages/chl-three/src/node_shims.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

function clamp(v, lo, hi) {
  return Math.max(lo, Math.min(hi, v));
}

function hash2(x, y) {
  const s = Math.sin(x * 127.1 + y * 311.7) * 43758.5453123;
  return s - Math.floor(s);
}

/** Encodes a float32 RGB image into a valid standard Radiance RGBE `.hdr` buffer. */
function encodeRadianceHdr(width, height, pixelRgbFn) {
  const header = Buffer.from(
    `#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y ${height} +X ${width}\n`,
    "ascii"
  );
  // Standard uncompressed 4-byte RGBE scanlines (100% compatible with Rust `image::codecs::hdr`!)
  const body = Buffer.alloc(width * height * 4);
  let off = 0;
  for (let y = 0; y < height; y++) {
    const v = (y + 0.5) / height;
    for (let x = 0; x < width; x++) {
      const u = (x + 0.5) / width;
      const [r, g, b] = pixelRgbFn(u, v, x, y);
      const maxC = Math.max(r, g, b);
      if (maxC < 1e-32) {
        body[off++] = 0;
        body[off++] = 0;
        body[off++] = 0;
        body[off++] = 0;
      } else {
        const exp = Math.floor(Math.log2(maxC)) + 1;
        const scale = Math.pow(2, -exp) * 256.0;
        body[off++] = clamp(Math.floor(r * scale), 0, 255);
        body[off++] = clamp(Math.floor(g * scale), 0, 255);
        body[off++] = clamp(Math.floor(b * scale), 0, 255);
        body[off++] = clamp(exp + 128, 0, 255);
      }
    }
  }
  return Buffer.concat([header, body]);
}

async function generateCalibrationPbr2k() {
  const dir = path.join(__dirname, "materials", "calibration_pbr_2k");
  fs.mkdirSync(dir, { recursive: true });

  const W = 2048;
  const H = 2048;
  const albedo = new Uint8Array(W * H * 4);
  const normal = new Uint8Array(W * H * 4);
  const orm = new Uint8Array(W * H * 4);
  const heights = new Float32Array(W * H);

  // Pass 1: Synthesize height field + albedo + ORM
  for (let y = 0; y < H; y++) {
    const v = y / (H - 1);
    const tileY = (v * 8) % 1;
    for (let x = 0; x < W; x++) {
      const u = x / (W - 1);
      const tileX = (u * 8) % 1;
      const idx = y * W + x;
      const o = idx * 4;

      // Beveled architectural tile border + subtle surface micro-grain
      const edgeDist = Math.min(tileX, 1 - tileX, tileY, 1 - tileY);
      const grout = edgeDist < 0.025 ? 1.0 : 0.0;
      const bevel = clamp((edgeDist - 0.025) / 0.045, 0, 1);
      const grain = (hash2((x >> 2), (y >> 2)) - 0.5) * 0.07 + (hash2(x, y) - 0.5) * 0.03;

      // Brass metallic inlay band across horizontal center-band
      const isBrass = Math.abs(v - 0.5) < 0.045 && grout < 0.5;
      // Distinct corner orientation quadrants for instant UV/flip verification
      const topLeft = u < 0.18 && v < 0.18;
      const topRight = u > 0.82 && v < 0.18;
      const botLeft = u < 0.18 && v > 0.82;
      const fineStripes = ((x >> 3) + (y >> 3)) % 2 === 0;

      let r = 0.68, g = 0.65, b = 0.60;
      let ao = 0.96;
      let rough = 0.52;
      let metal = 0.0;

      if (grout > 0.5) {
        r = 0.16; g = 0.15; b = 0.14;
        ao = 0.35;
        rough = 0.92;
        heights[idx] = 0.0;
      } else if (isBrass) {
        const brush = (hash2(x >> 4, y) - 0.5) * 0.08;
        r = 0.86 + brush; g = 0.67 + brush * 0.8; b = 0.28 + brush * 0.4;
        ao = 0.98;
        rough = 0.22 + Math.abs(brush) * 0.6;
        metal = 0.96;
        heights[idx] = 0.95 + brush * 0.25;
      } else {
        if (topLeft) {
          r = 0.78; g = 0.22; b = 0.18; rough = 0.34;
        } else if (topRight) {
          r = 0.16; g = 0.58; b = 0.66; rough = 0.28;
        } else if (botLeft) {
          r = 0.24; g = 0.30; b = 0.42; rough = 0.72;
        } else {
          const checker = ((Math.floor(u * 8) + Math.floor(v * 8)) % 2 === 0) ? 0.06 : -0.05;
          r = 0.62 + checker + grain;
          g = 0.60 + checker + grain;
          b = 0.57 + checker + grain;
          rough = clamp(0.32 + (u * 0.48) + grain * 1.2, 0.12, 0.90);
          if (fineStripes && u > 0.35 && u < 0.65 && v > 0.18 && v < 0.34) {
            r *= 0.82; g *= 0.82; b *= 0.84;
          }
        }
        ao = 0.72 + 0.28 * bevel;
        heights[idx] = 0.25 + 0.72 * bevel + grain * 0.4;
      }

      albedo[o] = clamp(Math.round(r * 255), 0, 255);
      albedo[o + 1] = clamp(Math.round(g * 255), 0, 255);
      albedo[o + 2] = clamp(Math.round(b * 255), 0, 255);
      albedo[o + 3] = 255;

      orm[o] = clamp(Math.round(ao * 255), 0, 255);
      orm[o + 1] = clamp(Math.round(rough * 255), 0, 255);
      orm[o + 2] = clamp(Math.round(metal * 255), 0, 255);
      orm[o + 3] = 255;
    }
  }

  // Pass 2: Central-difference tangent-space normal map from height field
  const strength = 3.2;
  for (let y = 0; y < H; y++) {
    const ym = (y - 1 + H) % H;
    const yp = (y + 1) % H;
    for (let x = 0; x < W; x++) {
      const xm = (x - 1 + W) % W;
      const xp = (x + 1) % W;
      const dx = (heights[y * W + xp] - heights[y * W + xm]) * strength;
      const dy = (heights[yp * W + x] - heights[ym * W + x]) * strength;
      let nx = -dx;
      let ny = -dy;
      let nz = 1.0;
      const inv = 1.0 / Math.hypot(nx, ny, nz);
      nx *= inv; ny *= inv; nz *= inv;
      const o = (y * W + x) * 4;
      normal[o] = clamp(Math.round((nx * 0.5 + 0.5) * 255), 0, 255);
      normal[o + 1] = clamp(Math.round((ny * 0.5 + 0.5) * 255), 0, 255);
      normal[o + 2] = clamp(Math.round((nz * 0.5 + 0.5) * 255), 0, 255);
      normal[o + 3] = 255;
    }
  }

  fs.writeFileSync(path.join(dir, "albedo.png"), encodeRgbaToPng(albedo, W, H, false));
  fs.writeFileSync(path.join(dir, "normal.png"), encodeRgbaToPng(normal, W, H, false));
  fs.writeFileSync(path.join(dir, "orm.png"), encodeRgbaToPng(orm, W, H, false));
  console.log("Generated 2048x2048 calibration_pbr_2k/{albedo,normal,orm}.png");
}

async function generateChamferPedestalGlb() {
  const dir = path.join(__dirname, "models");
  fs.mkdirSync(dir, { recursive: true });

  const scene = new THREE.Scene();
  const stoneMat = new THREE.MeshStandardMaterial({
    name: "pedestal_honed_stone",
    color: new THREE.Color(0xd2cfc8),
    roughness: 0.42,
    metalness: 0.04,
  });
  const trimMat = new THREE.MeshStandardMaterial({
    name: "pedestal_brass_trim",
    color: new THREE.Color(0xcfa358),
    roughness: 0.24,
    metalness: 0.92,
  });

  // Stepped chamfered plinth (profile via ExtrudeGeometry with real bevels)
  const makeBeveledBlock = (w, h, d, bevel, mat, yCenter) => {
    const shape = new THREE.Shape();
    const hw = w * 0.5 - bevel;
    const hd = d * 0.5 - bevel;
    shape.moveTo(-hw, -hd);
    shape.lineTo(hw, -hd);
    shape.lineTo(hw, hd);
    shape.lineTo(-hw, hd);
    shape.closePath();
    const geom = new THREE.ExtrudeGeometry(shape, {
      depth: Math.max(0.02, h - bevel * 2),
      bevelEnabled: true,
      bevelSegments: 4,
      steps: 1,
      bevelSize: bevel,
      bevelThickness: bevel,
    });
    geom.rotateX(-Math.PI / 2);
    geom.center();
    applyBoxUV(geom, 1.0);
    const mesh = new THREE.Mesh(geom, mat);
    mesh.position.y = yCenter;
    return mesh;
  };

  scene.add(makeBeveledBlock(1.16, 0.14, 1.16, 0.025, stoneMat, 0.07));
  scene.add(makeBeveledBlock(0.96, 0.72, 0.96, 0.03, stoneMat, 0.50));
  scene.add(makeBeveledBlock(1.02, 0.04, 1.02, 0.01, trimMat, 0.87));
  scene.add(makeBeveledBlock(1.10, 0.10, 1.10, 0.022, stoneMat, 0.94));

  const { glb, stats } = await exportSceneToGlb(scene, { textureQuality: "standard" });
  const outPath = path.join(dir, "chamfer_pedestal_01.glb");
  fs.writeFileSync(outPath, glb);
  console.log(`Generated ${outPath} (${stats.meshes} meshes, ${stats.triangles} tris)`);
}

function generateStudioDaylightHdri() {
  const dir = path.join(__dirname, "hdri");
  fs.mkdirSync(dir, { recursive: true });
  const W = 2048;
  const H = 1024;
  // Direction helpers for standard equirectangular mapping
  const sunDir = [0.55, 0.58, 0.60];
  const sLen = Math.hypot(...sunDir);
  sunDir[0] /= sLen; sunDir[1] /= sLen; sunDir[2] /= sLen;

  const fillDir = [-0.72, 0.44, -0.53];
  const fLen = Math.hypot(...fillDir);
  fillDir[0] /= fLen; fillDir[1] /= fLen; fillDir[2] /= fLen;

  const hdr = encodeRadianceHdr(W, H, (u, v) => {
    const phi = (u - 0.5) * Math.PI * 2.0;
    const theta = v * Math.PI;
    const sinT = Math.sin(theta);
    const dx = sinT * Math.cos(phi);
    const dy = Math.cos(theta);
    const dz = sinT * Math.sin(phi);

    // Physical daylight sky + warm horizon + studio ground bounce
    let r, g, b;
    if (dy >= 0) {
      const zenith = Math.pow(dy, 0.55);
      r = 0.72 * (1 - zenith) + 0.24 * zenith;
      g = 0.80 * (1 - zenith) + 0.44 * zenith;
      b = 0.92 * (1 - zenith) + 0.88 * zenith;
    } else {
      const gnd = Math.pow(-dy, 0.5);
      r = 0.34 * (1 - gnd) + 0.14 * gnd;
      g = 0.33 * (1 - gnd) + 0.13 * gnd;
      b = 0.31 * (1 - gnd) + 0.12 * gnd;
    }

    // High-dynamic-range sun/key softbox (peaks ~32.0 linear for crisp specular reflections!)
    const dotSun = Math.max(0, dx * sunDir[0] + dy * sunDir[1] + dz * sunDir[2]);
    const sunDisk = Math.pow(dotSun, 240) * 34.0 + Math.pow(dotSun, 18) * 2.2;
    r += sunDisk * 1.08;
    g += sunDisk * 0.96;
    b += sunDisk * 0.80;

    // Cool sky fill softbox
    const dotFill = Math.max(0, dx * fillDir[0] + dy * fillDir[1] + dz * fillDir[2]);
    const fillBox = Math.pow(dotFill, 24) * 3.8;
    r += fillBox * 0.72;
    g += fillBox * 0.86;
    b += fillBox * 1.12;

    // Overhead studio skylight strip
    const topStrip = Math.pow(Math.max(0, dy), 16) * 2.4;
    r += topStrip * 0.96;
    g += topStrip * 0.98;
    b += topStrip * 1.02;

    return [r, g, b];
  });

  const outPath = path.join(dir, "studio_daylight_2k.hdr");
  fs.writeFileSync(outPath, hdr);
  console.log(`Generated ${outPath} (${W}x${H}, ${(hdr.length / 1024 / 1024).toFixed(2)} MB)`);
}

await generateCalibrationPbr2k();
await generateChamferPedestalGlb();
generateStudioDaylightHdri();
