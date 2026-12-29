#!/usr/bin/env bun
// Chloroform Three.js Scene Builder CLI Runner
// Executes a user `.scene.mjs` / `.scene.ts` script and outputs `.glb` + `.manifest.json` + optional `--inspect-html`.

import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { createSceneContext, exportSceneToGlb, exportInstancedPrototypes } from "../src/index.mjs";

function parseArgs(argv) {
  const opts = {
    input: null,
    outGlb: null,
    outManifest: null,
    inspectHtml: null,
    catalog: null,
    textureQuality: "standard",
    maxTextureSize: null,
    seed: 20080512,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--out-glb") opts.outGlb = argv[++i];
    else if (a === "--out-manifest") opts.outManifest = argv[++i];
    else if (a === "--inspect-html") opts.inspectHtml = argv[++i];
    else if (a === "--catalog") opts.catalog = argv[++i];
    else if (a === "--texture-quality") opts.textureQuality = argv[++i] || "standard";
    else if (a === "--max-texture-size") opts.maxTextureSize = Number(argv[++i]) || null;
    else if (a === "--seed") opts.seed = Number(argv[++i]) || 20080512;
    else if (!a.startsWith("-") && !opts.input) opts.input = a;
  }
  return opts;
}

function buildInspectHtml(glbFileName, title) {
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Chloroform 3D Inspector — ${title}</title>
<style>
  html, body { margin: 0; height: 100%; overflow: hidden; background: #0b101a; color: #e2e8f0; font-family: system-ui, sans-serif; }
  #hud { position: fixed; top: 14px; left: 16px; background: rgba(11,16,26,0.75); backdrop-filter: blur(8px); padding: 10px 14px; border-radius: 10px; border: 1px solid rgba(255,255,255,0.12); font-size: 13px; }
</style>
</head>
<body>
<div id="hud"><strong>${title}</strong><br/>Drag to orbit · Scroll to zoom · Right-drag to pan</div>
<script type="importmap">
{
  "imports": {
    "three": "https://cdn.jsdelivr.net/npm/three@0.174.0/build/three.module.js",
    "three/addons/": "https://cdn.jsdelivr.net/npm/three@0.174.0/examples/jsm/"
  }
}
</script>
<script type="module">
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
const renderer = new THREE.WebGLRenderer({ antialias: true });
renderer.setSize(innerWidth, innerHeight);
renderer.toneMapping = THREE.ACESFilmicToneMapping;
document.body.appendChild(renderer.domElement);
const scene = new THREE.Scene();
scene.background = new THREE.Color(0x0d1526);
const camera = new THREE.PerspectiveCamera(45, innerWidth / innerHeight, 0.1, 400);
camera.position.set(16, 12, 26);
const controls = new OrbitControls(camera, renderer.domElement);
controls.target.set(0, 4, 0);
controls.enableDamping = true;
scene.add(new THREE.HemisphereLight(0x88a8ff, 0x222836, 1.1));
const dir = new THREE.DirectionalLight(0xfff1d6, 2.2);
dir.position.set(18, 28, 16);
scene.add(dir);
new GLTFLoader().load('./${glbFileName}', (gltf) => {
  scene.add(gltf.scene);
  const box = new THREE.Box3().setFromObject(gltf.scene);
  const c = box.getCenter(new THREE.Vector3());
  const sz = box.getSize(new THREE.Vector3()).length();
  controls.target.copy(c);
  camera.position.copy(c).add(new THREE.Vector3(sz * 0.55, sz * 0.35, sz * 0.72));
  controls.update();
});
addEventListener('resize', () => {
  camera.aspect = innerWidth / innerHeight;
  camera.updateProjectionMatrix();
  renderer.setSize(innerWidth, innerHeight);
});
(function loop() { requestAnimationFrame(loop); controls.update(); renderer.render(scene, camera); })();
</script>
</body>
</html>`;
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (!opts.input) {
    console.error("Usage: build-scene.mjs <script.scene.mjs|ts> --out-glb <path> [--out-manifest <path>] [--inspect-html <path>]");
    process.exit(2);
  }
  const t0 = performance.now();
  const absInput = path.resolve(opts.input);
  const stem = path.basename(absInput).replace(/\.scene\.(mjs|js|ts)$/, "").replace(/\.(mjs|js|ts)$/, "");
  const outGlb = path.resolve(opts.outGlb || path.join(path.dirname(absInput), `${stem}.glb`));
  const outManifest = path.resolve(opts.outManifest || outGlb.replace(/\.glb$/i, ".manifest.json"));

  fs.mkdirSync(path.dirname(outGlb), { recursive: true });
  fs.mkdirSync(path.dirname(outManifest), { recursive: true });

  const mod = await import(pathToFileURL(absInput).href);
  const builderFn = mod.buildScene || mod.default;
  if (typeof builderFn !== "function") {
    throw new Error(`Scene builder '${absInput}' must export a default function or named 'buildScene(ctx)'`);
  }

  const ctx = createSceneContext({
    seed: opts.seed,
    catalogPath: opts.catalog,
    baseDir: path.dirname(absInput),
    textureQuality: opts.textureQuality,
    maxTextureSize: opts.maxTextureSize,
  });
  await builderFn(ctx);

  const { glb, stats, exportOptions } = await exportSceneToGlb(ctx.scene, {
    textureQuality: opts.textureQuality,
    maxTextureSize: opts.maxTextureSize,
    budget: ctx.budget,
  });
  fs.writeFileSync(outGlb, glb);

  const instancedExports = await exportInstancedPrototypes(ctx, outGlb, {
    textureQuality: opts.textureQuality,
    maxTextureSize: opts.maxTextureSize,
  });

  const manifest = {
    version: 2,
    source: absInput,
    glb: outGlb,
    stats,
    instanced_prototypes: instancedExports,
    export_options: exportOptions,
    asset_dependencies: ctx.assetDependencies,
    objects: ctx.externalObjects,
    environment_hdri: ctx.environmentHdri,
    lights: ctx.lights,
    vfx: ctx.vfx,
    cameras: ctx.cameras,
    film: { ...ctx.film, shots: ctx.shots },
    anchors: ctx.anchors,
  };
  fs.writeFileSync(outManifest, JSON.stringify(manifest, null, 2));

  if (opts.inspectHtml) {
    const htmlPath = path.resolve(opts.inspectHtml);
    fs.mkdirSync(path.dirname(htmlPath), { recursive: true });
    const relGlb = path.relative(path.dirname(htmlPath), outGlb);
    fs.writeFileSync(htmlPath, buildInspectHtml(relGlb, stem));
  }

  const elapsedMs = Math.round(performance.now() - t0);
  console.log(JSON.stringify({
    ok: true,
    glb: outGlb,
    manifest: outManifest,
    inspect_html: opts.inspectHtml ? path.resolve(opts.inspectHtml) : null,
    elapsed_ms: elapsedMs,
    bytes: glb.byteLength,
    stats,
  }));
}

main().catch((err) => {
  console.error(err?.stack || String(err));
  process.exit(1);
});
