# Chloroform 离线 3D 资产目录（M9）

本目录用于存放本地、离线、许可明确的 3D 模型、PBR 贴图与 HDRI 环境图，由 [`catalog.yaml`](catalog.yaml) 统一声明，并可通过以下命令在渲染前完成预检：

```bash
./target/release/chl render3d inspect-assets assets/catalog.yaml --quality cinema --json
```

## 目录约定

```text
assets/
├── catalog.yaml        # 资产逻辑 ID、许可、物理尺寸、质量档声明
├── materials/          # PBR 贴图组（albedo sRGB + normal linear + ORM R=AO G=Roughness B=Metallic）
├── models/             # 标准 GLB/glTF 资产（米制、+Y 向上）
├── hdri/               # 2:1 Equirectangular Radiance .hdr 环境图
└── gen_starter_assets.mjs  # 离线校准资产确定性生成脚本
```

## 校准资产与实拍扫描资产的区别

随仓库提供的 `calibration_pbr_2k`、`chamfer_pedestal_01` 和 `studio_daylight_2k` 是**离线 CC0 合成校准 fixture**，用于自动化验证：
- 2K 贴图分辨率、色彩空间、方向与像素保真；
- PathTrace 分层纹理页在 `Standard/Cinema/Reference` 下保留 2K hero 精度；
- HDRI/IBL 按质量档分级烘焙；
- 外部资产修改触发 Three.js 缓存精确失效。

它们**不冒充真实摄影测量扫描资产**。将真实 CC0 扫描模型（如 Poly Haven / ambientCG 离线包）放入对应子目录并登记到 `catalog.yaml` 后，即可通过 `ctx.assets.model/material/hdri` 无缝接入生产场景。
