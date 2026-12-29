# M13 Acceptance Benchmark — High-Quality PathTrace & Continuous Rendering

Independent 3-shot `PathTraceBackend` benchmark (declarative `chl-three` scene + Cinema3D YAML, zero engine modifications):

1. **`s01_interior_pan_temporal` (0.0s–4.0s)**: Sunlit architectural gallery interior with smooth camera pan at 8 SPP (`temporal_denoise: true`, `adaptive_sampling: true`). Tests SVGF temporal noise/flicker reduction, fine oak wood & marble texture preservation, refractive glass & brushed brass sharpness, 6-light local irradiance-weighted IS, and Golden Hour HDRI/sky 2D CDF MIS through a window aperture.
2. **`s02_dynamic_moving_object` (4.0s–8.0s)**: Same shared gallery world with a keyframed moving lacquer-and-brass sculpture crossing the sunlit floor. Tests permanent static BVH + O(N) bottom-up dynamic BVH refit (`bvh_refit_count = 1`, `bvh_rebuild_count = 0`), dynamic-object motion vectors, and ghost-free shadow/object reprojection.
3. **`s03_exterior_colonnade_cut` (8.0s–11.0s)**: Instant hard cut to the exterior sunlit stone colonnade terrace. Verifies automatic shot-cut temporal history reset with zero cross-shot ghosting.

## Quick Verification

```bash
./target/release/chl render3d diagnose examples/render3d_m13/m13_temporal_pathtrace.yaml \
  --at 0.0,0.033,0.067,0.1,0.133,0.167,0.2,4.0,4.033,4.067,4.1,8.0,8.033 \
  --aov beauty --width 1280 --height 720 --out /tmp/m13_diag
```
