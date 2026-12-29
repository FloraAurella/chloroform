import { describe, test, expect } from "bun:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  createSceneContext,
  exportInstancedPrototypes,
  terrain,
  windSway,
} from "../src/index.mjs";

describe("M15+ Custom Mesh GPU Instancing & Organic Botanical Generators", () => {
  test("buildProceduralConifer creates asymmetric 2-mesh trunk+foliage prototype with finite bounds", () => {
    const tree = terrain.buildProceduralConifer({
      seed: 15301,
      height: 6.4,
      baseRadius: 1.9,
      tiers: 8,
      lod: "near",
    });
    expect(tree.children.length).toBe(2);
    const trunk = tree.getObjectByName("trunk");
    const foliage = tree.getObjectByName("foliage");
    expect(trunk?.isMesh).toBe(true);
    expect(foliage?.isMesh).toBe(true);
    expect(foliage.geometry.attributes.position.count).toBeGreaterThan(300);

    const pos = foliage.geometry.attributes.position;
    for (let i = 0; i < pos.count; i++) {
      expect(Number.isFinite(pos.getX(i))).toBe(true);
      expect(Number.isFinite(pos.getY(i))).toBe(true);
      expect(Number.isFinite(pos.getZ(i))).toBe(true);
    }

    const farTree = terrain.buildProceduralConifer({ seed: 15301, lod: "far" });
    const farVerts = farTree.getObjectByName("foliage").geometry.attributes.position.count;
    expect(farVerts).toBeLessThan(pos.count);
  });

  test("buildProceduralShrub & buildProceduralReedCluster produce valid organic geometry", () => {
    const shrub = terrain.buildProceduralShrub({ seed: 15401, radius: 0.7, height: 0.65 });
    expect(shrub.isMesh).toBe(true);
    expect(shrub.geometry.attributes.position.count).toBeGreaterThan(100);

    const reed = terrain.buildProceduralReedCluster({ seed: 15501, blades: 12, height: 0.75 });
    expect(reed.isMesh).toBe(true);
    expect(reed.geometry.attributes.position.count).toBe(12 * 4 * 6);
  });

  test("ctx.addInstancedMesh exports cached sub-GLBs and wires hardware-instanced gltf specs", async () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "chl_inst_proto_"));
    try {
      const ctx = createSceneContext({ seed: 15999, baseDir: tmpDir });
      const conifer = terrain.buildProceduralConifer({ seed: 15999, lod: "near" });
      const spec = ctx.addInstancedMesh(conifer, {
        name: "spruce_lod0",
        instances: [
          { pos: [0, 0, 0], rot_deg: [0, 15, 0], scale: [1, 1, 1] },
          { pos: [4, 0, -3], rot_deg: [0, 120, 0], scale: [1.1, 1.1, 1.1] },
        ],
        windSway: windSway({ amplitudeM: 0.14, frequencyHz: 0.75 }),
        minDistanceM: 0.0,
        maxDistanceM: 60.0,
      });

      expect(ctx.externalObjects.length).toBe(1);
      expect(spec.type).toBe("gltf");
      expect(spec.instances.length).toBe(2);
      expect(spec.wind_sway.amplitude_m).toBeCloseTo(0.14, 4);

      const mainGlb = path.join(tmpDir, "test_world.glb");
      const exported = await exportInstancedPrototypes(ctx, mainGlb);
      expect(exported.length).toBe(1);
      expect(fs.existsSync(spec.path)).toBe(true);
      expect(exported[0].bytes).toBeGreaterThan(256);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });
});
