// M9.5 Automated Node Shim + GLTFExporter Pixel Fidelity & Orientation Test
// Verifies:
//   1. `exportSceneToGlb(scene, { textureQuality: "cinema" })` preserves full 2048x2048 DataTexture without truncation.
//   2. `exportSceneToGlb(scene, { textureQuality: "preview" })` cleanly downscales 2048x2048 -> 1024x1024 via real bilinear `drawImage()`.
//   3. Pixel orientation (top-left, top-right, bottom-left, bottom-right) and sampled RGBA values match exactly after GLB round-trip!

import assert from "node:assert/strict";
import { THREE, makeDataTexture, exportSceneToGlb } from "../src/index.mjs";
import { inflateSync } from "../src/node_shims.mjs";

function extractFirstPngFromGlb(glb) {
  const view = new DataView(glb.buffer, glb.byteOffset, glb.byteLength);
  assert.equal(view.getUint32(0, true), 0x46546c67, "GLB magic header");
  const jsonLen = view.getUint32(12, true);
  const jsonBytes = glb.subarray(20, 20 + jsonLen);
  const gltf = JSON.parse(new TextDecoder().decode(jsonBytes));
  const binOff = 20 + jsonLen;
  const binChunkStart = binOff + 8;

  assert.ok(gltf.images && gltf.images.length >= 1, "GLB must contain embedded image");
  const img = gltf.images[0];
  const bv = gltf.bufferViews[img.bufferView];
  const off = binChunkStart + (bv.byteOffset || 0);
  return glb.subarray(off, off + bv.byteLength);
}

function decodeUnfilteredRgbaPng(png) {
  assert.equal(png[0], 0x89);
  assert.equal(png[1], 0x50);
  const dv = new DataView(png.buffer, png.byteOffset, png.byteLength);
  const width = dv.getUint32(16, false);
  const height = dv.getUint32(20, false);
  let pos = 8;
  const idatParts = [];
  while (pos < png.length) {
    const len = dv.getUint32(pos, false);
    const type = String.fromCharCode(png[pos + 4], png[pos + 5], png[pos + 6], png[pos + 7]);
    if (type === "IDAT") {
      idatParts.push(png.subarray(pos + 8, pos + 8 + len));
    }
    pos += 12 + len;
    if (type === "IEND") break;
  }
  const totalLen = idatParts.reduce((s, p) => s + p.length, 0);
  const comp = new Uint8Array(totalLen);
  let cur = 0;
  for (const p of idatParts) {
    comp.set(p, cur);
    cur += p.length;
  }
  const raw = inflateSync(comp);
  const stride = width * 4;
  const rgba = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (1 + stride)];
    assert.equal(filter, 0, "expected filter 0 from ShimOffscreenCanvas PNG encoder");
    rgba.set(raw.subarray(y * (1 + stride) + 1, (y + 1) * (1 + stride)), y * stride);
  }
  return { width, height, rgba };
}

function samplePx(img, u, v) {
  const x = Math.min(img.width - 1, Math.max(0, Math.floor(u * img.width)));
  const y = Math.min(img.height - 1, Math.max(0, Math.floor(v * img.height)));
  const i = (y * img.width + x) * 4;
  return [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2], img.rgba[i + 3]];
}

// Build a 2048x2048 asymmetric quadrant chart
const W = 2048;
const H = 2048;
const tex = makeDataTexture(W, H, (_x, _y, u, v) => {
  if (u < 0.5 && v < 0.5) return [220, 30, 30, 255];   // Top-Left: Red
  if (u >= 0.5 && v < 0.5) return [30, 210, 40, 255];  // Top-Right: Green
  if (u < 0.5 && v >= 0.5) return [30, 50, 220, 255];  // Bottom-Left: Blue
  return [235, 190, 40, 255];                          // Bottom-Right: Gold
});

const scene = new THREE.Scene();
const mat = new THREE.MeshStandardMaterial({ name: "quadrant_2k", map: tex });
scene.add(new THREE.Mesh(new THREE.PlaneGeometry(2, 2), mat));

// 1. Cinema quality -> must preserve exact 2048x2048 resolution and exact colors/orientation!
const cinemaRes = await exportSceneToGlb(scene, { textureQuality: "cinema" });
assert.equal(cinemaRes.exportOptions.maxTextureSize, 4096);
const cinemaPng = extractFirstPngFromGlb(cinemaRes.glb);
const cinemaImg = decodeUnfilteredRgbaPng(cinemaPng);
assert.equal(cinemaImg.width, 2048, "cinema export must preserve 2048 width");
assert.equal(cinemaImg.height, 2048, "cinema export must preserve 2048 height");
assert.deepEqual(samplePx(cinemaImg, 0.25, 0.25), [220, 30, 30, 255], "cinema TL red");
assert.deepEqual(samplePx(cinemaImg, 0.75, 0.25), [30, 210, 40, 255], "cinema TR green");
assert.deepEqual(samplePx(cinemaImg, 0.25, 0.75), [30, 50, 220, 255], "cinema BL blue");
assert.deepEqual(samplePx(cinemaImg, 0.75, 0.75), [235, 190, 40, 255], "cinema BR gold");

// 2. Preview quality -> must downscale 2048 -> 1024 with real bilinear pixels (NOT blank black!)
const previewRes = await exportSceneToGlb(scene, { textureQuality: "preview" });
assert.equal(previewRes.exportOptions.maxTextureSize, 1024);
assert.equal(previewRes.stats.textures[0].scaled, true);
assert.equal(previewRes.stats.textures[0].exportedWidth, 1024);
const previewPng = extractFirstPngFromGlb(previewRes.glb);
const previewImg = decodeUnfilteredRgbaPng(previewPng);
assert.equal(previewImg.width, 1024, "preview export must scale to 1024 width");
assert.equal(previewImg.height, 1024, "preview export must scale to 1024 height");
assert.deepEqual(samplePx(previewImg, 0.25, 0.25), [220, 30, 30, 255], "preview TL red");
assert.deepEqual(samplePx(previewImg, 0.75, 0.25), [30, 210, 40, 255], "preview TR green");
assert.deepEqual(samplePx(previewImg, 0.25, 0.75), [30, 50, 220, 255], "preview BL blue");
assert.deepEqual(samplePx(previewImg, 0.75, 0.75), [235, 190, 40, 255], "preview BR gold");

console.log("PASS: M9.5 Node Shim + GLTFExporter 2048px cinema & 1024px preview pixel-fidelity round-trip verified!");
