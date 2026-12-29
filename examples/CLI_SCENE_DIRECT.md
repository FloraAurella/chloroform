# Direct `.scene.mjs` CLI workflow

A trusted Three.js scene builder can now be used directly by `chl` without writing a YAML/JSON wrapper:

```bash
cargo run -p vstruc-cli -- validate examples/cli_scene_direct.scene.mjs
cargo run -p vstruc-cli -- preview examples/cli_scene_direct.scene.mjs --at 1,3.5 --full-res -o /tmp/scene-preview.png
cargo run -p vstruc-cli -- render3d diagnose examples/cli_scene_direct.scene.mjs --at 1,3.5 --out /tmp/scene-diagnostics
cargo run -p vstruc-cli -- render examples/cli_scene_direct.scene.mjs -o /tmp/scene.mp4
```

`ctx.setFilm(...)` accepts title, width, height, fps, backend, and quality. Register cameras with `ctx.addCamera(name, cameraSpec)` and ordered shots with `ctx.addShot({ id, duration, cameraName })`; a shot can also supply an inline `camera`. If no shots are registered, the CLI uses the `main` camera, or frames the exported GLB bounds automatically. Builders execute JavaScript with the current user's permissions: only run trusted scripts.
