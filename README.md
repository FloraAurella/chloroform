<p align="center">
  <img src="docs/images/chloroform_icon.svg" alt="Chloroform Icon" width="132" height="132" />
</p>

<h1 align="center">Chloroform（氯仿）</h1>

<p align="center">
  <strong>High-Performance Declarative Video Rendering &amp; Procedural Audio Engine for AI Agents</strong><br/>
  Standalone CLI: <code>chl</code> &nbsp;·&nbsp; Version <code>v0.2.5</code>
</p>

<p align="center">
  <a href="https://github.com/FloraAurella/chloroform/releases"><img src="https://img.shields.io/badge/Release-v0.2.5-3bd8cb.svg" alt="Release v0.2.5"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-2021%20Edition-orange?logo=rust" alt="Rust"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MITNC--1.1-red.svg" alt="License: MITNC-1.1"></a>
  <a href="#performance-benchmarks"><img src="https://img.shields.io/badge/Throughput-120--275%20fps-brightgreen" alt="Throughput"></a>
  <a href="#programmatic-audio-generation-system"><img src="https://img.shields.io/badge/Audio-Pure%20Rust%20Synth%20%2B%2016%20BGM-purple" alt="Audio"></a>
</p>

**Chloroform（氯仿，命令行工具 `chl`）** 是一个专为 **AI Agent（Antigravity / Codex / Claude Code 等）** 与独立创作者打造的**高性能 Rust 声明式视频渲染与程序化音频合成引擎**。

无需手工剪辑、无需外部版权音效包，只需编写一份结构化 YAML / JSON 剧本，即可在数秒内以数倍实时速度输出带有 **2008 复古桌面与 2026 现代 AI 界面（Gemini / Claude / ChatGPT）、自研纯 Rust 中文分词搜狗拼音输入法、鼠标先点后打因果动效、高清晰度键鼠拟音、16 首纯音乐 BGM 曲库、90 年代复古电视台包装、模拟恐怖规则怪谈、黑底手绘简笔画、外部视频多画中画与 3D 沙盒** 的 1080p 高质量 MP4 成片。

> 注：项目名 **Chloroform（氯仿）** 仅为独立品牌代号，与化学/医疗领域无关。

---

## Visual Showcase（实测渲染画廊）

> 以下均为 **`chl` 引擎实机渲染** 产出的 1080p 原片抽帧与联系表：

### 1. 2008 复古桌面 × 现代 AI 多场景实机渲染（原创题材：《星港气象站 · 2008 异常回波》）
同引擎渲染 **Windows XP Bliss + 窄屏 Gemini 氪·高（搜狗 2008 自研大词库分词 + 鼠标先点后打）**、**macOS Snow Leopard Aqua + Claude Desktop 2026**、**XP Bliss + ChatGPT 2026 Python 沙盒** 与 **2008 复古多应用联动桌面（资源管理器 / 记事本 / QQ 2008）**：
![Chloroform Original 2008 + AI Multi-Scene Showcase](docs/images/chloroform_screenlife_showcase.png)

### 2. 90 年代中式县城电视台 & Agent 自建自定义模板（《回县好滋味 / 回县新闻 / 回县点播台》）
暖色有线电视色偏、大红金框民俗画风、常驻左上台标与免责声明、底部滚动热线、新闻下三栏与中途诡异突变；内置 **Karplus-Strong 古筝拨弦配乐 + 90 年代电钢 Muzak + 新闻铜管片头 + 电视关机啸叫**。
![Retro County TV Showcase](docs/images/huixian_tv_preview.png)

### 3. 16:9 极简黑底手绘简笔画规则怪谈（《妈妈留的纸条》）
细腻暗颗粒画布、矢量白线稿 SVG 自动居中光栅化、发光血红声波动画、血红删除线字幕、红光横滚弹幕与发光红字收尾；内置 **立体声夜雨 + 走音八音盒 + 粉笔书写 + 走廊敲门混响**。
![Noir Sketch Showcase](docs/images/noir_sketch_preview.png)

### 4. 90 年代模拟恐怖录像带 & 外部视频多画中画演播室
支持外部图片/SVG/MP4 导入、中途 `corrupt_image` / `corrupt_video` 画面替换、逐字打字机、`[REDACTED]` 黑条涂抹、CCTV 夜间监控时间码与多路画中画排布。
![Analog Horror VHS Showcase](docs/images/subway_line4_preview.png)
![External Video PIP Showcase](docs/images/video_pip_preview.png)

### 5. 2008 XP 双外壳对比 & 三十镜 Analog 离线画廊
![同帧 XP：上为 Luna，下为 Classic](docs/images/xp_shells.png)
![三十镜 Analog 画廊](docs/images/analog_gallery.png)

---

## Quick Start（下载即用 / 源码编译）

### 方式 A：直接下载预编译 CLI（免装 Rust，下载解压即用）

前往 **[GitHub Releases](https://github.com/FloraAurella/chloroform/releases/latest)** 下载对应平台的单文件独立包（内嵌全部 12,067 字 + 89,649 词中文词库、2008 XP 矢量资产与 2026 AI UI 模板，**零第三方动态库依赖**）：

| 平台 | 压缩包 | 架构 |
| :--- | :--- | :--- |
| **macOS Apple Silicon** | `chl-v0.2.5-aarch64-apple-darwin.tar.gz` | M1 / M2 / M3 / M4 (`arm64`) |
| **macOS Intel** | `chl-v0.2.5-x86_64-apple-darwin.tar.gz` | Intel (`x86_64`) |
| **Linux** | `chl-v0.2.5-x86_64-unknown-linux-gnu.tar.gz` | `x86_64` |
| **Windows** | `chl-v0.2.5-x86_64-pc-windows-msvc.zip` | `x86_64` (`chl.exe`) |

**macOS / Linux 一键解压运行示例**：
```bash
# 1. 下载并解压（以 macOS Apple Silicon 为例）
curl -fLO https://github.com/FloraAurella/chloroform/releases/download/v0.2.5/chl-v0.2.5-aarch64-apple-darwin.tar.gz
tar -xzf chl-v0.2.5-aarch64-apple-darwin.tar.gz
cd chl-v0.2.5-aarch64-apple-darwin

# 2. 若 macOS 提示“无法验证开发者”，解除下载隔离属性即可：
xattr -dr com.apple.quarantine ./chl

# 3. 验证版本并试跑内置原创示例（自动渲染 1080p MP4）
./chl --version
./chl render examples/chloroform_original_showcase.yaml -o showcase.mp4

# 4. 可选：放入全局 PATH，随时随地直接敲 chl
mkdir -p ~/.local/bin && cp ./chl ~/.local/bin/chl
```

#### 运行时环境要求
| 依赖 | 是否必需 | 用途与回退机制 |
| :--- | :---: | :--- |
| **`ffmpeg` & `ffprobe`** | **必需** | MP4 硬件/软件编码（macOS 自动 `h264_videotoolbox`）、外部视频解码与 `--qa` 验片（macOS: `brew install ffmpeg`；Ubuntu: `sudo apt install ffmpeg`） |
| **Chrome / Chromium + Node.js** | 可选 | 仅在开启 `ai_renderer: web` 渲染 2026 像素级浏览器 AI 界面时需要；默认 `ai_renderer: auto` 在无浏览器环境下自动无缝回退纯 Rust 原生渲染 |
| **`edge-tts`** | 可选 | 旁白语音合成；macOS 未安装时自动回退离线 `say`，无 TTS 环境支持估算对轨 |
| **Blender 4.2+** | 可选 | 3D 沙盒高精度 EEVEE Metal/GPU 渲染；未安装时自动回退内置纯 Rust Software3D 引擎 |

---

### 方式 B：从源码编译或本地打包分发版

```bash
git clone https://github.com/FloraAurella/chloroform.git
cd chloroform

# 运行全部 workspace 单元测试
cargo test --workspace --locked

# 编译发布版二进制（位于 ./target/release/chl）
cargo build --release

# 本地一键打包当前平台的下载即用压缩包与 SHA256SUMS.txt（输出至 dist/）
./scripts/package_release.sh

# 可选：安装到 ~/.cargo/bin
cargo install --path crates/vstruc-cli
```

---

## Core Highlights（v0.2.5 核心特性）

- **原生 wgpu 写实 3D 渲染与 GPU 路径追踪引擎（`vstruc-render3d` + `chl-three` SDK，M1–M15 全量落地）**
  - **双后端统一管线**：支持实时硬件光栅 PBR（`raster_pbr`：4 级 CSM 太阳阴影、Spot/AreaRect/6 面 Point Cubemap 阴影、GTAO、SSR、SSGI、屏幕空间接触阴影、体积雾、物理玻璃折射/湿玻璃雨滴、景深与 AgX/电影 LUT 调色）与 **WGSL Compute GPU 路径追踪**（`pathtrace`：BVH + 分级 4K 纹理图集 + 时域重投影累积 + 方差引导 A-Trous 降噪 + 诊断 AOV 对比 `chl render3d diagnose`）。
  - **20+ 程序化 PBR 材质与多层表面风化**：支持三平面世界空间风化、湿沥青水洼、无缝胡桃木家具（`walnut_furniture`）、编织亚麻、清漆/绒毛/薄膜干涉与地形三平面岩石/草坡/水岸混合。
  - **大场景硬件实例化与 Three.js 无头建模 SDK（`packages/chl-three`）**：支持直接通过 `chl validate / preview / render` 运行 `.scene.mjs` 剧本，内置 `ctx.addInstancedMesh` 子 GLB 实例化导出、距离/屏幕像素 LOD、视锥剔除、风摆动效及程序化针叶树/灌木/芦苇/岩石/建筑几何库。
  - **三大写实验收场景**：内置日光室内（`daylight_interior`）、雨夜城市（`rainy_night_city`）与自然山谷（`natural_outdoors`）完整 `.scene.mjs` + YAML 示例。

- **Screenlife 2008 复古桌面 × 2026 现代 AI 界面管线**
  - **多操作系统外壳**：`xp_bliss`（Luna 经典蓝）、`xp_classic`（经典灰立体）、`dark_monitor`、**`macos_aqua`**（Snow Leopard 菜单栏 + 红黄绿交通灯 + 3D 玻璃 Dock + Aurora 壁纸）。
  - **2026 AI 皮肤 & 高保真 Web 渲染器**：支持 `gemini` / `gemini_light` / `chat_gpt` / `chat_gpt_dark` / `claude` / `claude_dark`，内置零依赖 Headless Chrome CDP 持久化渲染进程 + SHA-256 磁盘缓存 + 精确 DOM 光标/输入框坐标测量，还原 Gemini 4 点粒子加载、单行扫光思考切换、滚动多工具步骤与羽化流式回答。
  - **真实 OS 因果交互**：推镜头不瞬移指针，鼠标先沿自然弧线移入实测输入框区域、切换垂直居中 `IBeam` 点击聚焦并触发清晰微动音，之后才开始打字。
- **自研纯 Rust 中文分词与 2008 搜狗输入法引擎**
  - **零第三方 NLP 依赖**：内嵌 MIT 开源大词表精炼构建的 **12,067 字（GB2312 一/二级分级频序）+ 89,649 词 + 1,661 组多音字修正**。
  - **DAG + Viterbi 分词 + 全局最优 DP 语义打字分块**：按词义与句法边界将长句自动切分为 3–7 字自然连贯打字块（拒绝机械两字一断和孤字残尾），逐键实时联动 2008 搜狗拼音 3.6/4.0 蓝白候选框。
- **高清晰度程序化音频引擎（`vstruc-audio` + `chl audio`）**
  - **高清清脆键鼠拟音**：重制键盘触击瞬态 + ABS 键帽共振 + 轻快回弹，以及欧姆龙鼠标微动按下/松手双段清脆点击声（频谱质心 ~6 kHz，彻底告别发闷低频）。
  - **16 首内置纯音乐 BGM 曲库 + 外部音轨热插拔**：通过 `bgm: { track: "cold_case_piano", gain: 0.20 }` 一键挂载，自动无缝交叉淡入循环与旁白闪避。
  - **25 种程序化 SFX + 11 种生成式底噪 + 10 种合成乐器音序器 + 9 种参数波形 + 13 种实时 DSP**。
- **模块化预设、同权项目素材库与分项目输出隔离**
  - `chl preset export / import` 支持带 SHA-256 校验的 `.vspreset.tar.gz` 跨项目预设包；
  - `chl lib init` 创建与内置引擎库完全同权的本地 `assets_lib/` 素材覆盖库；
  - 省略 `-o` 自动按项目隔离输出到 `out/<project>/{renders,drafts,inspect,qa,audio}/`。
- **13 大 Analog 复古/怪谈频道 + 外部视频多画中画 + 内置 3D 沙盒 + 自动验片 QA**
  - 支持 `county_tv`、`local_news`、`cable_epg`、`vhs_archive`、`noir_sketch`、`eas_alert`、`scp_dossier`、`retro_os`、`camcorder_dv`、`uncanny_archive`、`midnight_signal`、`clinical_reel`、`peephole_cam` 及 Agent 零编译自建模板 `chl template create`。
  - 全链路 `--qa` / `--report-dir` / `--screenshots` 自动验片（音画同步、静音/削波检测、排版溢出与安全区检查）。

---

## Architecture（引擎架构）

```mermaid
flowchart LR
    A["YAML/JSON Script\n(script.yaml / tape.yaml + assets/*)"] --> B["vstruc-pack-screenlife & vstruc-pack-analog\n2008 XP / macOS Aqua / 2026 AI Web UI /\nPure-Rust Chinese Tokenizer / 13 Analog Channels"]
    B --> C["vstruc-core\nUniversal Timeline IR + Preset & Asset Library + Validator"]
    C --> D["vstruc-audio\nCrisp Key/Mouse Foley + 25 SFX + 16 BGM + 11 Beds\n+ 10-Inst Sequencer + 13 DSP + Cached TTS"]
    D --> E["AutoAudio Frame Resolver\n(Exact Audio-Driven Timing)"]
    C --> E
    E --> F["vstruc-render\nStatic Base Cache + resvg SVG +\nFFmpeg Video PIP + Rayon Parallel FX"]
    F -->|"Bounded Zero-Copy RGBA Pipe"| G["FFmpeg Encoder\n(h264_videotoolbox / libx264 + AAC)"]
    G --> H["Final MP4 + chl qa / chl inspect"]
```

### Workspace Crates

| Crate | 职责 |
| :--- | :--- |
| [`crates/vstruc-core`](crates/vstruc-core) | 通用声明式时间轴 IR、JSON Schema 导出、静态校验器、`AutoAudio` 帧数解析器、模块化预设包与同权素材库 |
| [`crates/vstruc-audio`](crates/vstruc-audio) | 纯 Rust 48kHz 立体声程序化音效、高清键鼠微动合成、16 首纯音乐 BGM 曲库、11 种环境底噪、10 种乐器音序器、13 种 DSP 与自动闪避混音器 |
| [`crates/vstruc-render`](crates/vstruc-render) | `cosmic-text` 排版、`resvg` SVG 光栅化、外部视频预解码、静态底座缓存 + 动态合成、居中热点鼠标渲染、VHS/CRT 后期特效与 FFmpeg 管道编码 |
| [`crates/vstruc-pack-screenlife`](crates/vstruc-pack-screenlife) | 2008 XP / macOS Aqua 桌面生态、2026 AI Web UI CDP 管线、自研纯 Rust Viterbi 中文分词与搜狗 IME、鼠标先点后打因果编排 |
| [`crates/vstruc-pack-analog`](crates/vstruc-pack-analog) | 13 套内置模拟恐怖/复古频道模板、自定义模板持久化加载器与 17 种高层场景原语 |
| [`crates/vstruc-render3d`](crates/vstruc-render3d) | 原生 `wgpu` PBR 3D 渲染引擎与 WGSL GPU 路径追踪器（M1–M15：物理光照/多阴影、多层材质与风化、体积雾、SSGI/SSR/GTAO、时域降噪、GPU 实例化/LOD 与 AOV 诊断） |
| [`crates/vstruc-pack-cinema3d`](crates/vstruc-pack-cinema3d) | 3D 电影级分镜编排与声明式 `cinema3d` 场景打包适配层 |
| [`crates/vstruc-sandbox`](crates/vstruc-sandbox) | Blender EEVEE 与纯 Rust Software3D 场景预览、视频渲染与 SHA-256 缓存 |
| [`crates/vstruc-cli`](crates/vstruc-cli) | Chloroform 统一命令行入口 `chl`（`render` / `inspect` / `qa` / `out` / `audio` / `preset` / `lib` / `channels` / `template` / `sandbox` / `init` / `schema` / `validate` / `assets`） |

---

## Performance Benchmarks（实测性能）

测试环境：Apple Silicon (`arm64` macOS)、`ffmpeg` + `h264_videotoolbox`、`--release` 构建：

| 演示项目 | 规格 | 渲染+编码吞吐 |
| :--- | :--- | :---: |
| 《星港气象站 · 2008 异常回波》（XP + 2026 Gemini Web UI + 搜狗分词） | `1920×1080 @ 30fps` (16.77s) | **128.0 fps (4.3× RT)** |
| 《妈妈留的纸条》（`noir_sketch` 16:9 + SVG + 完整配乐） | `1280×720 @ 30fps` (50.83s) | **274.7 fps (9.2× RT)** |
| 《回县好滋味》（`huixian_food` 自定义模板 + 古筝配乐 + 广播拟音） | `960×720 @ 30fps` (45.87s) | **245.6 fps (8.2× RT)** |
| 《地铁四号线》（`vhs_archive` + 4 张实拍图 + 3 张 SVG） | `960×720 @ 30fps` (78.03s) | **239.0 fps (8.0× RT)** |
| 外部视频多画中画演播室（6 路外部 MP4 同屏解码合成 + VHS/CRT） | `960×720 @ 30fps` (20.30s) | **196.8 fps (6.6× RT)** |

---

## CLI Cheat Sheet（常用命令）

### 1. 快速预览、Screenlife / Analog 渲染与自动验片
```bash
# 快速预览模式（免 MP4 编码与混音，约 1 秒直出带时间戳的联系表 PNG + 交互式 preview.html 分镜页 + 完整分镜时长）
chl preview examples/text_first_timetravel_showcase.yaml
chl preview examples/text_first_timetravel_showcase.yaml --json                 # AI Agent 闭环调参
chl preview examples/text_first_timetravel_showcase.yaml --frames 6 --open      # 用户一键打开浏览器确认效果与时长
chl preview examples/text_first_timetravel_showcase.yaml --clips table,phone_chat
chl preview examples/text_first_timetravel_showcase.yaml --at 1.5,12.0,28.5 --web-ui

# 渲染原创 2008 + Gemini 展示剧本（省略 -o 自动归档至 out/<project>/renders/）
chl render examples/chloroform_original_showcase.yaml --qa --json

# 极速草稿预览 & 自动抽帧联系表
chl render examples/xp_showcase.yaml --draft
chl inspect out/xp_showcase/drafts/xp_showcase_draft.mp4 --cols 4 --rows 3

# 局部镜头/区间快速迭代 + 离线 HTML 验片报告
chl render examples/film_qa.yaml -o film.mp4 --qa --report-dir review-01 --screenshots --stable-seed --frame-cache --json
chl render examples/film_qa.yaml -o shot.mp4 --clip warning --qa
chl render examples/film_qa.yaml -o section.mp4 --range 0.5:1.25 --qa
chl qa out/film.mp4 --json

# 分项目输出管理
chl out list
chl out organize --apply
```

### 2. 模块化预设包、自定义频道 & 同权项目素材库
```bash
chl channels --json
chl preset export county_tv -o out/county_tv.vspreset.tar.gz
chl preset import out/county_tv.vspreset.tar.gz --project projects/my_film
chl lib init projects/my_film
chl lib list --project projects/my_film --json

chl template create campus_radio \
  --name "午夜校园广播台" \
  --aspect 4:3 \
  --retro-fx aged_vcd \
  --bg "#102248" --fg "#F2F4FF" --accent "#FFE066" --border "#8CAEE8" \
  --frame simple \
  --station-bug "三中广播站" \
  --ticker "【校园通知】22:30 教学楼断电，若听到二楼广播声请立刻离开……"
```

### 3. Programmatic Audio Generation System（程序化音效与 BGM 曲库）
```bash
# 查看 25 种 SFX、11 种底噪、10 种乐器、9 种波形与 13 种 DSP
chl audio presets

# 16 首内置纯音乐 BGM 曲库试听与外部音轨热插拔
chl audio bgm list
chl audio bgm preview cold_case_piano --duration 12 --project demo
chl audio bgm add my_piano.mp3 --name campus_theme --project projects/my_film

# 合成单条程序化音效（叠加混响/VHS抖晃/广播滤波/空间声像）
chl audio synth --preset mouse_click --duration 0.12 -o click.wav
chl audio synth --preset door_knock --duration 1.4 -o knock.wav --reverb 0.45 --pan -0.65
chl audio compose examples/horror_soundtrack.yaml -o out/composed_horror.wav --json
chl audio inspect out/composed_horror.wav --json
```

---

## Using with AI Agents（接入 AI Agent）

本仓库内置面向 AI Coding Agent 的完整技能规范 **[docs/SKILL.md](docs/SKILL.md)**、视听导演规范 **[docs/NARRATION_GUIDE.md](docs/NARRATION_GUIDE.md)**（约束 Agent 遵循画面驱动、严禁旁白概括情节）以及 **[docs/SCREENLIFE_TEXT_FIRST_GUIDE.md](docs/SCREENLIFE_TEXT_FIRST_GUIDE.md)**（约束 AI 穿越类 Screenlife 视频坚持文字与原生 UI 表达，除证物照片与监控画面外严禁滥用图片，并由 `chl validate` 自动体检）。将 `chl` 加入 `PATH` 并挂载这些文档后，Agent 即可按以下闭环全自动出片：

1. `chl channels --json` / `chl preset list` 选定频道与预设，或 `chl lib init ./projects/<name>` 建立同权素材库；
2. 编写 `script.yaml` / `tape.yaml`（Screenlife 推荐使用 `macos_aqua` / `xp_bliss`、`gemini` / `claude_dark` / `chat_gpt_dark`、自动分词打字事件 `typing`、强类型 `ai_event` 与 `bgm:` 曲库）；
3. `chl validate script.yaml --json` 静态体检 → `chl render script.yaml --draft` 极速草稿 → `chl inspect` 抽帧看图自检 → `chl render script.yaml --qa --save-qa` 全高清交付。

---

## License

本项目采用 **[MIT + No Capture License (`MITNC-1.1`)](LICENSE)**（`SPDX-License-Identifier: LicenseRef-MITNC-1.1`，Source-Available）：

- **对所有个人、独立创作者、研究机构、开源社区及正常商业公司**：享有与标准 MIT 同等的全部权限——可免费使用、修改、分发、二次开发、商业变现及发布渲染产出的视频/音频作品。
- **No Capture 条款**：针对抓取公开知识训练通用大模型、却反过来对公众实施不对等研究封锁或仅向特权 VIP 开放前沿模型的 AI 实验室保留全部权利（含 EU 2019/790 Art. 4(3) 文本与数据挖掘保留）；详细条款见 [LICENSE](LICENSE)。
- **上游第三方词库致谢**：内置中文拼音与分词词表基于 MIT 协议的开源数据集构建，完整声明与来源见 [crates/vstruc-pack-screenlife/assets/ime/NOTICE.txt](crates/vstruc-pack-screenlife/assets/ime/NOTICE.txt)。
