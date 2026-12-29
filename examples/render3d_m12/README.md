# M12 Independent Acceptance Benchmark — Physical Lighting & Spatial Occlusion

Independent 4-shot benchmark verifying all M12 (§8.1–8.5) acceptance criteria under **neutral AgX** (no LUTs, no cinematic filters):

1. `s01_point_occlusion_closed`: Single physical `Point` light (`lumens: 1500, temperature_k: 2700, radius: 0.045, cast_shadow: true`) in the left chamber with the doorway sealed — verifies zero wall leak into the right chamber, tabletop contact grounding, brass goblet reflection, and 3D Snell glass refraction.
2. `s02_point_door_open`: Identical setup with the door swung open `78°` — verifies natural light spill through the doorway into the right chamber.
3. `s03_multi_light_ies_budget`: 11 physical lights (1 Directional + 5 IES Spots + 3 shadow-casting Points + 2 AreaRect softboxes) — verifies budget-driven shadow slot selection, IES wall-washer scallops, and structured reporting in `resources.json`.
4. `s04_csm_camera_pan_stability`: Exterior sunlit colonnade & thin pergola slats with a panning/rotating camera — verifies world-origin-locked 3-cascade CSM stability without shadow swimming.

## Run Diagnostics & Raster-vs-PathTrace Comparison

```bash
./target/release/chl render3d diagnose examples/render3d_m12/m12_physical_lighting.yaml \
  --compare-pathtrace --compare-spp 48 \
  --out /tmp/m12_diag
```
