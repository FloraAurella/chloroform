import { describe, test } from "node:test";
import assert from "node:assert/strict";
import { createSceneContext, physicalCamera } from "../src/index.mjs";

describe("Direct CLI film authoring API", () => {
  test("stores film settings, named cameras, and ordered shots", () => {
    const ctx = createSceneContext();
    ctx.setFilm({ title: "Test", width: 1920, height: 1080, fps: 24, backend: "raster_pbr" });
    ctx.addCamera("main", physicalCamera({ pos: [0, 2, 5], target: [0, 1, 0] }));
    ctx.addShot({ id: "wide", duration: 3, cameraName: "main" });
    ctx.addShot({ id: "detail", duration: 2, camera: physicalCamera({ pos: [1, 1, 2] }) });
    assert.equal(ctx.film.width, 1920);
    assert.equal(ctx.cameras.main.pos[2], 5);
    assert.deepEqual(ctx.shots.map((shot) => shot.id), ["wide", "detail"]);
    assert.equal(ctx.shots[1].duration, 2);
  });

  test("rejects invalid shot ids", () => {
    const ctx = createSceneContext();
    assert.throws(() => ctx.addShot({ id: "" }), /non-empty string id/);
  });
});
