# M15 Cross-Scene Acceptance — Scene C: `natural_outdoors`

Independent Handover AI production acceptance scene (§11.2C & §11.3 of `ROADMAP_3D_PHOTOREALISM_M8_M15.md`), built strictly against the frozen Chloroform engine and public `chl-three` SDK without modifying any file under `crates/` or `packages/`.

## Scene Overview — Highland Mist Valley

A 10-second continuous overcast outdoor walkthrough (`1280×720 @ 30fps`, `backend: raster_pbr`, `quality: standard`, full `pathtrace` material/asset parity) gliding upstream along a winding alpine river valley:

- **Multi-Scale Sculpted Terrain**: `116m × 116m` (`128×128`) custom heightfield with riverbed trough, gently sloping mossy/meadow banks, flanking rocky valley ridges, and a curving distant forested mountain backdrop. Paired with a `1024×1024` world-aligned `DataTexture` (damp peat soil, deep moss, highland grass, heather ochre, wet river cobbles, and rocky scree) plus `shading_model: terrain_triplanar`.
- **Flowing Alpine Stream**: `ocean_water` shading driven by `water_current: [0.18, 1.35]` and a custom `512×512` depth/shoreline-foam `DataTexture` for clean reflections in both `raster_pbr` and `pathtrace`.
- **Exposed Rocks & Landmarks**: Curated faceted river boulders (`terrain.buildProceduralRock`), scattered bank outcrops (`terrain.scatterOnSurface`), `210+` hardware-instanced wide-area boulders, a fallen mossy driftwood log (`geo.createCurveExtrusion`), and a stacked highland dry-stone trail cairn — all grounded below surface height with pairwise collision exclusion (zero floating or interpenetration).
- **Wind-Swaying Vegetation & Wide-Area Poisson Scatter**:
  - `270+` hardware GPU-instanced conifers split across two subtle boreal needle tones with dual-band Distance LOD (`LOD0 [0..58m]` 7-tier overhanging boughs, `LOD1 [58..150m]` streamlined silhouette) and coherent `wind_sway` anchored at `y <= 0`.
  - `140+` hardware-instanced alpine juniper shrubs (`LOD0 [0..44m]` / `LOD1 [44..100m]`) with `wind_sway`.
  - `380+` slender hardware-instanced streamside reed stalks clustered strictly along the damp river margin (`min_screen_px: 3.5`) with responsive `wind_sway`.
  - `130` foreground curved sedge/grass clumps (`terrain.buildProceduralFoliageClump`) along the near banks.
- **Overcast Natural Daylight**: `sky: rainy_overcast` (`ibl_intensity: 0.72`) with a soft high-cloud directional sun break (`lux: 44.0`, `temperature_k: 6200`, `angular_diameter_deg: 3.8`), restrained atmospheric depth (`fog_density: 0.0038`, `volumetric_intensity: 0.05`), and neutral AgX tone mapping (`look: neutral`).
- **Continuous 10s Camera Walkthrough**: Physical 30mm cinema lens (`sensor_height_mm: 24.0`, `stabilizer_damping: 0.48`, `shutter_angle_deg: 180.0`) following the river curve with build-time terrain clearance checks and camera-corridor scatter exclusion guaranteeing zero clipping across `t = 0.0..10.0s`.

## Usage

```bash
# Diagnostic check (builds cleanly from scratch and renders 5 timestamps across the 10s walkthrough)
./target/release/chl render3d diagnose \
  examples/render3d_m15/natural_outdoors/natural_outdoors.yaml \
  --at 0.0,2.5,5.0,7.5,10.0 \
  --aov beauty \
  --width 1280 --height 720 \
  --out /tmp/m15_scene_c_check

# Optional PathTrace reference parity frame
./target/release/chl render3d diagnose \
  examples/render3d_m15/natural_outdoors/natural_outdoors.yaml \
  --at 2.5 --backend pathtrace --quality standard \
  --aov beauty --width 1280 --height 720 \
  --out /tmp/m15_scene_c_pt
```

## Files

- `natural_outdoors.yaml` — Declarative `cinema3d` shot, overcast environment, wind/water micro-dynamics, physical camera, and neutral AgX post settings.
- `natural_outdoors.scene.mjs` — Procedural world builder using `chl-three` (`createHeightField`, `buildProceduralRock`, `buildProceduralFoliageClump`, `createCurveExtrusion`, `makeDataTexture`, `scatterOnSurface`, `generateInstanceTransforms`, `windSway`, `ctx.addObject`).
- `README.md` — Scene documentation and verification commands.
