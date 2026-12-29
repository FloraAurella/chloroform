# M10 精细几何与场景搭建 SDK 验收工程 (`examples/render3d_m10/`)

本工程严格遵循路线图 §6.4，在**中性侧光 + 中性 2K HDRI + 关闭 LUT/浓雾/强泛光**的条件下，使用同一套 `chl-three` 通用 SDK 构建全部 4 类验收实体并提供 100% 局部特写机位：

1. **`s02_closeup_door_window`**：实厚开孔墙体 + 踢脚线/檐口 + 多层建筑门窗（外倒角框、内扇框、玻璃压条、实厚玻璃、带滴水沿斜坡窗台、合页与执手）+ 实厚波纹雨棚。
2. **`s03_closeup_curb_manhole`**：带物理伸缩缝、倒角微磨损边缘与排水沟沿的分段路缘石 + 路拱沥青路面 + 铸铁防滑井盖。
3. **`s04_closeup_ac_metal_unit`**：圆角钣金空调外机（顶盖与侧盖物理分缝、同心圆钢丝防护格栅、内凹三叶风扇、铜管阀件、角钢支架、防震橡胶垫与真实六角螺栓）+ 平行传输扫掠排水管。
4. **`s05_closeup_terrain_scatter`**：多尺度起伏地表 + 沿路缘高密度分布的棱角岩石、弯曲杂草丛与卷曲落叶簇（精确贴地、法线贴合、严格防穿插碰撞排除）。

## 诊断命令

```bash
./target/release/chl render3d diagnose examples/render3d_m10/m10_geometry_acceptance.yaml \
  --backend raster_pbr --width 1280 --height 720 --quality standard \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m10-raster

./target/release/chl render3d diagnose examples/render3d_m10/m10_geometry_acceptance.yaml \
  --backend pathtrace --at 4.5,7.5,10.5,13.5 --width 960 --height 540 --quality standard \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m10-pathtrace
```
