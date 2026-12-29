import { THREE, engineMaterial, physicalCamera } from "../packages/chl-three/src/index.mjs";

export default function buildScene(ctx) {
  ctx.setFilm({
    title: "CLI Direct Scene",
    width: 1280,
    height: 720,
    fps: 30,
    quality: "standard",
  });

  const floor = new THREE.Mesh(
    new THREE.BoxGeometry(12, 0.2, 12),
    engineMaterial({ name: "floor", color: [0.22, 0.25, 0.29], roughness: 0.82 })
  );
  floor.position.y = -0.1;
  ctx.add(floor);

  const hero = new THREE.Mesh(
    new THREE.SphereGeometry(1.1, 96, 64),
    engineMaterial({
      name: "hero",
      color: [0.58, 0.19, 0.075],
      roughness: 0.28,
      metallic: 0.08,
      clearcoat: 0.22,
    })
  );
  hero.position.set(0, 1.1, 0);
  ctx.add(hero);

  ctx.addLight({ type: "directional", direction: [-0.4, -1, -0.3], color: [1, 0.88, 0.72], intensity: 2.4 });
  ctx.addLight({ type: "point", pos: [2.2, 3.1, 2.6], color: [0.45, 0.66, 1], lumens: 900, radius: 0.08 });

  ctx.addCamera("main", physicalCamera({
    focalLengthMm: 42,
    pos: [3.7, 3.0, 7.6],
    target: [0, 1.0, 0],
    apertureFstop: 4.0,
    focusDistance: 8.0,
  }));
  ctx.addCamera("detail", physicalCamera({
    focalLengthMm: 70,
    pos: [1.4, 2.0, 3.0],
    target: [0, 1.1, 0],
    apertureFstop: 2.8,
    focusDistance: 3.4,
  }));
  ctx.addShot({ id: "wide", duration: 3.0, cameraName: "main" });
  ctx.addShot({ id: "detail", duration: 2.0, cameraName: "detail" });
}
