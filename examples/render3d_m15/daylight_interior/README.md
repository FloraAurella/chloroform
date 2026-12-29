# M15 Acceptance Scene A — Daylight Interior (`daylight_interior`)

Engine-frozen production acceptance scene per [`ROADMAP_3D_PHOTOREALISM_M8_M15.md`](../../../ROADMAP_3D_PHOTOREALISM_M8_M15.md) §11.

## Scene Design
- **Subject**: sunlit wooden architectural study with floor-to-ceiling mullioned window wall, warm golden-hour sunlight shaft, sky-portal rectangular area fill, and a 2700K architect desk lamp.
- **Materials**: procedural dark walnut oak plank floor (`dark_walnut_wood`), warm matte lime plaster (`studio_plaster`), honed travertine marble tray (`polished_marble`), brushed brass architect lamp (`brushed_metal`), glazed ceramic coffee mug (`ceramic_glaze`), refractive clear water tumbler (`clearcoat_glass`, `ior: 1.52`, `transmission: 0.94`), woven linen armchair (`fabric_linen` / sheen), leather-bound hardcover books, and framed wall artworks.
- **Camera**: 35mm full-frame (`sensor_height_mm: 24.0`), `stabilizer_damping: 0.45`, `shutter_angle_deg: 180.0`, slow 10-second push-in from establishing room view toward hero tabletop props.
- **Engine Freeze Guarantee**: zero modifications to `crates/` or `packages/chl-three/src/`.

## Reproducing the Acceptance Package
```bash
# Reference frames (Neutral/Post Beauty + 5 AOVs + PathTrace 48spp compare)
./target/release/chl render3d diagnose examples/render3d_m15/daylight_interior/daylight_interior.yaml \
  --out out/roadmap_acceptance/daylight_interior/reference-frames \
  --at 0,5,9.5 --aov beauty,albedo,normal,roughness,depth \
  --compare-pathtrace --compare-spp 48

# 10s sequential walkthrough preview + timings/resources
./target/release/chl render3d diagnose examples/render3d_m15/daylight_interior/daylight_interior.yaml \
  --out out/roadmap_acceptance/daylight_interior/preview \
  --at 0,0.7,1.4,2.1,2.8,3.5,4.2,5.0,5.7,6.4,7.1,7.8,8.5,9.2,9.9

# Final 10s 1280x720@30fps MP4
./target/release/chl render examples/render3d_m15/daylight_interior/daylight_interior.yaml \
  -o out/roadmap_acceptance/daylight_interior/final-video/daylight_interior.mp4
```
