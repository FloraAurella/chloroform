# M15 Acceptance Scene B — Rainy Night City (`rainy_night_city`)

Engine-frozen production acceptance scene per [`ROADMAP_3D_PHOTOREALISM_M8_M15.md`](../../../ROADMAP_3D_PHOTOREALISM_M8_M15.md) §11.

## Scene Design
- **Subject**: wet nocturnal commercial avenue crossing beneath a concrete highway overpass, completely independent of `projects/level_c7/`.
- **Lighting & Atmosphere**: overcast night sky (`night_overcast`, `ibl_intensity: 0.22`), 3 overhead sodium cobra-head spotlights with `ies_profile: street_cobra` (`2400–2500K`, `1024²` local shadow atlas), 4 colored neon storefront point spills (cyan, magenta, amber), volumetric rain haze (`volumetric_intensity: 0.48`), animated raindrop streaks, and `wet_asphalt` puddles (`rain_ripples: 0.58`).
- **Dynamic Objects & Instancing**: two opposing keyframed commuter sedans (clearcoat paint + refractive glass cabins + slender emissive LED headlight/taillight bars) and hardware-instanced roadside steel bollards via `ctx.addObject({ instances: ... })`.
- **Camera**: 30mm full-frame (`sensor_height_mm: 24.0`), `stabilizer_damping: 0.40`, `handheld_shake: 0.10`, `shutter_angle_deg: 180.0`, 10-second street tracking shot moving under the overpass.
- **Engine Freeze Guarantee**: zero modifications to `crates/` or `packages/chl-three/src/`.

## Reproducing the Acceptance Package
```bash
# Reference frames (Neutral/Post Beauty + 5 AOVs + PathTrace 48spp compare)
./target/release/chl render3d diagnose examples/render3d_m15/rainy_night_city/rainy_night_city.yaml \
  --out out/roadmap_acceptance/rainy_night_city/reference-frames \
  --at 0,5,9.5 --aov beauty,albedo,normal,roughness,depth \
  --compare-pathtrace --compare-spp 48

# 10s sequential walkthrough preview + timings/resources
./target/release/chl render3d diagnose examples/render3d_m15/rainy_night_city/rainy_night_city.yaml \
  --out out/roadmap_acceptance/rainy_night_city/preview \
  --at 0,0.7,1.4,2.1,2.8,3.5,4.2,5.0,5.7,6.4,7.1,7.8,8.5,9.2,9.9 --aov beauty

# Final 10s 1280x720@30fps MP4
./target/release/chl render examples/render3d_m15/rainy_night_city/rainy_night_city.yaml \
  -o out/roadmap_acceptance/rainy_night_city/final-video/rainy_night_city.mp4
```
