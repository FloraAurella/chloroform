# M14 Large-World 10-Second Walkthrough Benchmark

Tests all M14 engine systems in a single 10-second continuous river-valley flythrough:
- **True Hardware GPU Instancing + 16m Spatial Chunks + Frustum / Distance LOD / Screen-Size Culling**: 650+ grounded boulders, dual-LOD pine trees (`[0..28m]` detailed + `[28..95m]` far), and grass tufts collapse into ~4 GPU draw calls.
- **Environmental Micro-Dynamics**: Global wind field (`wind_speed = 5.4 m/s`, `wind_gust = 0.55`) drives coherent tree/grass sway + lockstep swaying shadows; flowing river water (`water_current = [0.25, 1.15]`) and drifting volumetric mist respond continuously.
- **Physical Camera**: 24mm full-frame sensor + deterministic `stabilizer_damping = 0.42` + 180° shutter motion blur (`shutter_angle_deg = 180.0`).

```bash
./target/release/chl render3d diagnose examples/render3d_m14/m14_large_world.yaml \
  --at 0.0,1.0,2.0,3.0,4.0,5.0,6.0,7.0,8.0,9.0,10.0 --aov beauty \
  --width 1280 --height 720 --out /tmp/m14_diag
```
