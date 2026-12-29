# M8 独立画质基准与诊断工程集 (`examples/render3d_m8/`)

本目录为 Chloroform M8 画质基准与回归套件，完全独立于 `projects/level_c7/`：

1. **`material_chart.yaml` + `material_chart.scene.mjs`**
   - 覆盖平面、球体、倒角盒、圆柱；roughness/metallic 阶梯、clearcoat、glass/transmission；程序材质 vs 外部 2K 校准贴图（通过 `ctx.assets` 接入）；中性 studio HDRI。
   - 含 1 个全景镜头 + 3 个 100% 局部特写镜头（2K 贴图特写、粗糙度/金属度阶梯特写、清漆/玻璃折射特写）。
2. **`single_light_occlusion.yaml`**
   - 单聚光/点光源、不透明隔墙、门洞与墙角、桌面接触物（金属/漫反射/玻璃），用于诊断穿墙漏光与接触阴影。
3. **`daylight_room.yaml`**
   - 带窗洞的日光室内空间、墙体/木地板/家具、金属与玻璃器皿、受控 2K 日光 HDRI、中性曝光与中性后期（无暗雾/浓重 LUT 掩盖问题）。
4. **`rainy_street.yaml`**
   - 紧凑型雨夜街道基准（湿路面、镜面积水、玻璃橱窗、金属灯杆、多局部光源、雨/雾与 4 秒连续运镜），用于连接 M8 诊断与 M12–M14 回归。

## 标准诊断命令

```bash
./target/release/chl render3d diagnose examples/render3d_m8/material_chart.yaml \
  --backend raster_pbr --width 1280 --height 720 --quality standard \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m8-material-chart --json

./target/release/chl render3d diagnose examples/render3d_m8/material_chart.yaml \
  --backend pathtrace --at 1.5,4.5 --width 960 --height 540 --quality standard \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m8-material-chart-pt --json

./target/release/chl render3d diagnose examples/render3d_m8/single_light_occlusion.yaml \
  --backend raster_pbr --width 1280 --height 720 --quality standard \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m8-occlusion --json

./target/release/chl render3d diagnose examples/render3d_m8/daylight_room.yaml \
  --backend raster_pbr --width 1280 --height 720 --quality standard \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m8-daylight --json

./target/release/chl render3d diagnose examples/render3d_m8/rainy_street.yaml \
  --backend raster_pbr --at 0,2.0,4.0 --width 1280 --height 720 --quality standard \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m8-rainy --json
```
