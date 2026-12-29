import { describe, expect, test } from "bun:test";
import {
  createHeightField,
  createSceneContext,
  generateInstanceTransforms,
  physicalCamera,
  windSway,
} from "../src/index.mjs";

describe("M14 Large-World Instancing & Micro-Dynamics Helpers", () => {
  test("generateInstanceTransforms produces deterministic grounded Poisson transforms respecting exclusion zones", () => {
    const hf = createHeightField({
      width: 40,
      depth: 40,
      segsX: 24,
      segsZ: 24,
      seed: 1401,
      macroAmp: 1.4,
    });
    const a = generateInstanceTransforms({
      count: 80,
      bounds: { minX: -16, maxX: 16, minZ: -16, maxZ: 16 },
      minSpacing: 1.4,
      seed: 9914,
      surface: hf,
      excludeZones: [{ x: 0, z: 0, r: 4.0 }],
      alignToNormal: true,
    });
    const b = generateInstanceTransforms({
      count: 80,
      bounds: { minX: -16, maxX: 16, minZ: -16, maxZ: 16 },
      minSpacing: 1.4,
      seed: 9914,
      surface: hf,
      excludeZones: [{ x: 0, z: 0, r: 4.0 }],
      alignToNormal: true,
    });

    expect(a.length).toBeGreaterThan(30);
    expect(a).toEqual(b);
    for (const inst of a) {
      const distCenter = Math.hypot(inst.pos[0], inst.pos[2]);
      expect(distCenter).toBeGreaterThanOrEqual(3.95);
      const expectedY = hf.sampleHeight(inst.pos[0], inst.pos[2]) - 0.03 * inst.scale[0];
      expect(Math.abs(inst.pos[1] - expectedY)).toBeLessThan(0.02);
    }
  });

  test("windSway, physicalCamera, and ctx.addObject normalize snake_case M14 specs", () => {
    const ws = windSway({ amplitudeM: 0.14, frequencyHz: 1.5, stiffness: 0.85, heightExponent: 1.4 });
    expect(ws).toEqual({
      amplitude_m: 0.14,
      frequency_hz: 1.5,
      stiffness: 0.85,
      height_exponent: 1.4,
    });

    const cam = physicalCamera({
      focalLengthMm: 40,
      sensorHeightMm: 18.66,
      shutterAngleDeg: 180,
      stabilizerDamping: 0.4,
    });
    expect(cam.focal_length_mm).toBe(40);
    expect(cam.sensor_height_mm).toBe(18.66);
    expect(cam.shutter_angle_deg).toBe(180);
    expect(cam.stabilizer_damping).toBe(0.4);

    const ctx = createSceneContext({ seed: 14 });
    ctx.addObject({ type: "primitive", kind: "box", instances: [{ pos: [1, 0, 2] }] });
    expect(ctx.externalObjects.length).toBe(1);
  });
});
