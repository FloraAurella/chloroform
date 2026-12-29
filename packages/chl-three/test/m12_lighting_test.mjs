import { describe, expect, test } from "bun:test";
import { createSceneContext, kelvinToRgb, physicalLight } from "../src/index.mjs";

describe("M12 Physical Lighting Helpers", () => {
  test("kelvinToRgb produces warm 2700K, neutral D65 6500K, and cool 10000K linear RGB", () => {
    const warm = kelvinToRgb(2700);
    const neutral = kelvinToRgb(6500);
    const cool = kelvinToRgb(10000);

    expect(warm[0]).toBeGreaterThan(warm[1]);
    expect(warm[1]).toBeGreaterThan(warm[2]);
    expect(Math.abs(neutral[0] - 1.0)).toBeLessThan(0.02);
    expect(Math.abs(neutral[1] - 1.0)).toBeLessThan(0.02);
    expect(Math.abs(neutral[2] - 1.0)).toBeLessThan(0.02);
    expect(cool[2]).toBeGreaterThan(cool[0]);
  });

  test("physicalLight & ctx.addLight normalize camelCase M12 light fields to snake_case", () => {
    const ctx = createSceneContext({ seed: 1201 });
    const l = ctx.addLight({
      type: "point",
      pos: [-1.8, 2.2, 0.0],
      lumens: 800,
      temperatureK: 2700,
      radius: 0.045,
      castShadow: true,
      iesProfile: "wall_washer",
      shadowPriority: 1.5,
    });

    expect(l.lumens).toBe(800);
    expect(l.temperature_k).toBe(2700);
    expect(l.radius).toBe(0.045);
    expect(l.cast_shadow).toBe(true);
    expect(l.ies_profile).toBe("wall_washer");
    expect(l.shadow_priority).toBe(1.5);
    expect(ctx.lights.length).toBe(1);

    const dir = physicalLight({
      type: "directional",
      direction: [-0.5, -0.8, -0.3],
      lux: 45,
      temperatureK: 5600,
      angularDiameterDeg: 0.53,
      castShadow: true,
    });
    expect(dir.lux).toBe(45);
    expect(dir.angular_diameter_deg).toBe(0.53);
    expect(dir.cast_shadow).toBe(true);
  });
});
