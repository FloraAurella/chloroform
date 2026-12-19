# `vstruc` — High-Performance Structured Video & Procedural Audio Engine for AI Agents

[![Rust](https://img.shields.io/badge/Rust-2021%20Edition-orange?logo=rust)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Throughput](https://img.shields.io/badge/720p30%20Render-196--275%20fps%20(6.6x--9.2x%20RT)-brightgreen)](#performance-benchmarks)
[![Audio](https://img.shields.io/badge/Audio-Pure%20Rust%20Procedural%20Synth%20%2B%20Music-purple)](#programmatic-audio-generation-system)

**`vstruc`** 是一个专为 **AI Agent（Antigravity / Codex / Claude Code 等）** 打造的**高性能纯 Rust 声明式视频渲染与程序化音频合成引擎 CLI**。

无需浏览器（Headless Chrome / Remotion）、无需外部版权音效包，Agent 只需编写一份结构化 YAML/JSON 剧本，即可在数秒内以 **6×–9× 实时速度** 渲染出自带 **复古电视台包装、模拟恐怖规则怪谈、黑底手绘简笔画、外部图片/SVG/视频画中画排布、TTS 自动对轨与纯代码合成配乐/拟音** 的高质量 MP4 视频。

---

## Visual Showcase（实测渲染画廊）

> 以下均为 `vstruc` 引擎真实渲染出的 MP4 通过 `vstruc inspect` 自动抽帧生成的联系表预览：

### 1. 90 年代中式县城电视台 & Agent 自建自定义模板（《回县好滋味 / 回县新闻 / 回县点播台》）
支持暖色有线电视色偏、大红金框民俗画风、常驻左上台标与免责声明、底部滚动热线、新闻下三栏与中途诡异突变；内置 **Karplus-Strong 古筝拨弦配乐 + 90 年代电钢 Muzak + 新闻铜管片头 + 电视关机啸叫**。
![Retro County TV Showcase](docs/images/huixian_tv_preview.png)

### 2. 16:9 极简黑底手绘简笔画规则怪谈（《妈妈留的纸条》）
支持 16:9 细腻暗颗粒画布、矢量白线稿 SVG 自动居中光栅化、发光血红声波动画、血红删除线字幕、红光横滚弹幕与发光红字收尾；内置 **立体声夜雨 + 走音八音盒 + 粉笔书写 + 走廊敲门混响**。
![Noir Sketch Showcase](docs/images/noir_sketch_preview.png)

### 3. 90 年代模拟恐怖录像带 & 外部 AI 生图/SVG 混合接入（《地铁四号线》）
支持外部 AI 生成照片（PNG/JPG/WebP）与矢量线路图 SVG 导入、中途 `corrupt_image` 画面替换、逐字打字机、`[REDACTED]` 黑条涂抹、CCTV 夜间监控时间码与 `dead_air` 绝对死寂。
![Analog Horror VHS Showcase](docs/images/subway_line4_preview.png)

### 4. 外部 MP4 视频导入 & 多路画中画 / 分屏排布（演播室联播 & 监控副机位）
支持将外部 `.mp4` / `.mov` / `.webm` / `.mkv` / `.gif` 视频按归一化坐标 `[x, y, w, h]` 自由布置在新闻画中画、独立展示卡（含中途视频劫持与原声混音）、监控主/副机位及规则怪谈插窗中。
![External Video PIP Showcase](docs/images/video_pip_preview.png)

---

## Core Highlights（核心特性）

- **极致渲染吞吐（Zero-Browser Native Rust）**
  - `tiny-skia` + `cosmic-text`（原生中文字体自动发现与预编译字形）+ `resvg`（1.5× 超采样矢量 SVG）+ `rayon` 多核并行批渲染 + 预计算 CRT LUT + 零拷贝有界管道直推 `ffmpeg`（macOS Apple Silicon 自动启用 `h264_videotoolbox` 硬件编码，自动回退 `libx264`）。
- **8 大内置频道 + Agent 零编译自建模板**
  - 内置：`county_tv`、`local_news`、`cable_epg`、`vhs_archive`、`noir_sketch`、`eas_alert`、`scp_dossier`、`retro_os`。
  - 通过 `vstruc template create <id> ...` 可一键创建并持久化全新复古风格模板（画幅 `4:3`/`16:9`/`9:16`、调色板、边框、台标、免责声明、底部滚动条、自定义后期滤镜）。
- **全形态外部媒体接入**
  - **图片 & 矢量图**：`.png` / `.jpg` / `.webp` / `.svg`，支持 Ken Burns 缓动缩放、黑白/对比度调色、透明度淡入淡出、中途 `corrupt_image` 替换。
  - **外部视频**：`.mp4` / `.mov` / `.webm` / `.mkv` / `.avi` / `.gif`，支持任意画中画 `video_overlays` 坐标排布、`video_card`、`tv_broadcast.background_video`、`cctv_feed.video`、起播裁剪、变速、循环、角标边框与可选原声提取混音。
- **纯代码程序化音频生成系统（`vstruc-audio` + `vstruc audio` CLI）**
  - **25 种内置程序化音效（SFX）**：广播彩条、EAS 双音警报、CRT 关机啸叫、机械换台、座机振铃、短波调频、新闻铜管片头、广告五声片头、双拍心跳、挂钟滴答、走廊三声敲门、粉笔书写、回声脚步、防空警报、拨号调制解调器、Win95 报错和弦、恐怖上升音、空旷水滴、青铜钟鸣、门缝寒风等。
  - **11 种连续生成式环境/BGM 底噪**：暗黑无人机、磁带底噪、60Hz 电流、立体声夜雨、CRT 行频嗡鸣、地铁铁轨轰鸣、走音八音盒摇篮曲、90 年代有线电视五声电钢 Muzak、暗黑氛围铺底、午夜虫鸣、持续心跳。
  - **代码编曲音序器（10 种合成乐器）**：`guzheng_pluck`（Karplus-Strong 物理建模古筝）、`music_box`、`detuned_piano`、`fm_epiano`、`retro_brass`、`dark_pad`、`chiptune_square`、`sub_bass`、`bell`、`lofi_drum`，支持简写音符与和弦（`"C5:0.5"`, `"A3+C4+E4:2.0"`）。
  - **参数化合成器（9 种波形）**：Sine / Triangle / Saw / Square / Pulse / FM / White / Pink / Brown Noise，带频率滑音、ADSR、LFO 与低通滤波。
  - **13 种纯 Rust 实时音频 DSP**：Schroeder 立体声混响、VHS 磁带抖晃（Wow & Flutter）、300–3300Hz 广播滤波、倒放、音高变速、卡顿结巴、Bitcrush/降采样、回声延迟、左右声道空间定位（Pan）及旁白自动闪避（Auto-Ducking）。
- **AI Agent 闭环友好设计**
  - 全链路支持 `--json` 机器可读输出、`vstruc schema` 导出 JSON Schema、`vstruc validate` 静态校验（路径/SVG/视频/文字溢出预警）、`--draft` 亚秒级草稿迭代、`vstruc inspect` 自动抽帧联系表视觉自检，并附带开箱即用的 Agent 操作手册 [docs/SKILL.md](docs/SKILL.md)。

---

## Architecture（引擎架构）

```mermaid
flowchart LR
    A["YAML/JSON Script\n(tape.yaml + assets/*)"] --> B["vstruc-pack-analog\n8 Built-in + Custom Templates"]
    B --> C["vstruc-core\nUniversal Timeline IR + Validator"]
    C --> D["vstruc-audio\n25 SFX + 11 Beds + 10-Inst Sequencer\n+ 13 DSP + Cached TTS + Auto-Duck"]
    D --> E["AutoAudio Frame Resolver\n(Exact Audio-Driven Timing)"]
    C --> E
    E --> F["vstruc-render\nStatic Base Cache + resvg SVG +\nFFmpeg Video PIP + Rayon Parallel FX"]
    F -->|"Bounded Zero-Copy RGBA Pipe"| G["FFmpeg Encoder\n(h264_videotoolbox / libx264 + AAC)"]
    G --> H["Final MP4 + vstruc inspect QA"]
```

### Workspace Crates

| Crate | 职责 |
| :--- | :--- |
| [`crates/vstruc-core`](crates/vstruc-core) | 通用声明式时间轴 IR（`Timeline` / `Layer` / `EffectConfig` / `AudioSource`）、JSON Schema 导出、静态校验器、`AutoAudio` 帧数解析器 |
| [`crates/vstruc-audio`](crates/vstruc-audio) | 纯 Rust 48kHz 立体声程序化音效、11 种环境底噪、10 种乐器音序器、参数化合成器、13 种 DSP、TTS 缓存与自动闪避混音器 |
| [`crates/vstruc-render`](crates/vstruc-render) | `cosmic-text` 排版引擎、`resvg` SVG 光栅化、外部视频预解码器、静态底座缓存 + 动态合成器、无除法融合 VHS/CRT 后期特效、FFmpeg 管道编码器 |
| [`crates/vstruc-pack-analog`](crates/vstruc-pack-analog) | 8 套内置频道模板、自定义模板持久化加载器、17 种高层场景原语编译（含 `tv_broadcast` / `cable_schedule` / `sketch_card` / `waveform_card` / `video_card` 等） |
| [`crates/vstruc-pack-screenlife`](crates/vstruc-pack-screenlife) | 桌面场景、窗口与操作时间轴编译 |
| [`crates/vstruc-sandbox`](crates/vstruc-sandbox) | Blender 与 Software3D 场景预览、视频渲染与缓存 |
| [`crates/vstruc-cli`](crates/vstruc-cli) | 统一命令行入口 `vstruc`（`sandbox` / `channels` / `template` / `audio` / `init` / `schema` / `validate` / `assets` / `render` / `inspect`） |

---

## Performance Benchmarks（实测性能）

测试环境：Apple Silicon (`arm64` macOS)、`ffmpeg` + `h264_videotoolbox`、`--release` 构建：

| 演示项目 | 规格 | 音频合成+混音 | 渲染+编码吞吐 | 总墙钟耗时 |
| :--- | :--- | :---: | :---: | :---: |
| 《妈妈留的纸条》(`noir_sketch` 16:9 + SVG + 完整配乐) | `1280×720 @ 30fps` (50.83s) | **436 ms** | **274.7 fps (9.2× RT)** | **6.13 s** |
| 《回县好滋味》(`huixian_food` 自定义模板 + 古筝配乐 + 广播拟音) | `960×720 @ 30fps` (45.87s) | **527 ms** | **245.6 fps (8.2× RT)** | **6.33 s** |
| 《地铁四号线》(`vhs_archive` + 4 张实拍图 + 3 张 SVG) | `960×720 @ 30fps` (78.03s) | **~320 ms** | **239.0 fps (8.0× RT)** | **~10.2 s** |
| 外部视频多画中画演播室（6 路外部 MP4 同屏解码合成 + VHS/CRT） | `960×720 @ 30fps` (20.30s) | **129 ms** | **196.8 fps (6.6× RT)** | **5.10 s** |

---

## Quick Start（快速开始）

### 1. 环境依赖
- **Rust toolchain**（1.88+）
- **FFmpeg & FFprobe**（`brew install ffmpeg`）
- 可选：`edge-tts`（未安装时 macOS 自动无缝回退本地离线 `say`，Linux/无 TTS 环境支持 `silent` 估算对轨）

### 2. 编译与安装
```bash
git clone https://github.com/FloraAurella/video-struc.git
cd video-struc

# 运行工作区测试
cargo test --workspace --locked

# 编译发布版二进制（位于 ./target/release/vstruc）
cargo build --release

# 可选：安装到全局 PATH，供 Codex / Antigravity 直接调用
cargo install --path crates/vstruc-cli
```

### 3. 渲染内置演示项目
```bash
# 查看所有内置频道与自定义模板
./target/release/vstruc channels

# 1) 复古县城电视台《回县好滋味》（含程序化古筝/Muzak/广播音效）
./target/release/vstruc render projects/huixian_tv/tape.yaml -o out/huixian_tv_audio.mp4 --benchmark

# 2) 16:9 黑底手绘规则怪谈《妈妈留的纸条》（含夜雨/八音盒/敲门混响）
./target/release/vstruc render projects/noir_moms_note/tape.yaml -o out/noir_moms_note_audio.mp4 --benchmark

# 3) 90 年代模拟恐怖录像带《地铁四号线》
./target/release/vstruc render projects/subway_line4/tape.yaml -o out/subway_line4.mp4 --benchmark

# 4) 外部 MP4 视频导入与双路新闻画中画演示（依赖上面生成的 3 个演示 MP4，或替换为你自己的视频路径）
./target/release/vstruc render projects/video_pip_demo/tape.yaml -o out/video_pip_demo.mp4 --benchmark

# 自动生成 4x3 联系表预览图用于视觉 QA
./target/release/vstruc inspect out/huixian_tv_audio.mp4 -o out/preview.png --cols 4 --rows 3 --json
```

---

## CLI Cheat Sheet（常用命令）

### 自定义频道模板（Agent 零编译自建风格）
```bash
vstruc template create campus_radio \
  --name "午夜校园广播台" \
  --aspect 4:3 \
  --retro-fx aged_vcd \
  --bg "#102248" --fg "#F2F4FF" --accent "#FFE066" --border "#8CAEE8" \
  --frame simple \
  --station-bug "三中广播站" \
  --disclaimer "晚间自习提示 · 请勿滞留教学楼" \
  --ticker "【校园通知】22:30 教学楼断电，若听到二楼广播声请立刻离开……"

vstruc template list --json
vstruc init ./my_tape --channel campus_radio
```

### Programmatic Audio Generation System（纯代码音频生成 CLI）
```bash
# 查看 25 种 SFX、11 种底噪、10 种乐器、9 种波形与 13 种 DSP
vstruc audio presets

# 生成单个程序化音效（叠加混响/VHS抖晃/广播滤波/空间声像）
vstruc audio synth --preset door_knock --duration 1.4 -o knock.wav --reverb 0.45 --pan -0.65
vstruc audio synth --preset news_stinger --duration 2.2 -o stinger.wav --wow-flutter 0.2 --broadcast

# 生成连续环境音 / 复古配乐底噪
vstruc audio bed --kind retro_tv_muzak --duration 10.0 -o muzak.wav

# 编译独立多轨程序化配乐脚本（YAML -> 48kHz 立体声 WAV）
vstruc audio compose examples/horror_soundtrack.yaml -o out/composed_horror.wav --json

# 音频响度与削波质检
vstruc audio inspect out/composed_horror.wav --json
```

### 外部视频画中画排布示例（YAML 片段）
```yaml
- id: news_dual_pip
  type: tv_broadcast
  theme: news_studio
  badge: "回县新闻"
  headline: "紧急联播：外部视频信号接入演播室"
  video_overlays:
    - path: assets/street_footage.mp4
      rect: { x: 0.055, y: 0.21, w: 0.42, h: 0.46 }
      fit: cover
      trim_start_sec: 2.0
      speed: 0.9
      border_color: { r: 252, g: 212, b: 74, a: 255 }
      border_width: 3.0
      label: "现场连线 LIVE"
      audio_gain: 0.35
```

---

## Using with AI Agents（接入 AI Agent）

本仓库内置了面向 AI Coding Agent 的完整技能规范文档 **[docs/SKILL.md](docs/SKILL.md)** 与视听导演规范 **[docs/NARRATION_GUIDE.md](docs/NARRATION_GUIDE.md)**（明确约束 Agent **遵循画面驱动、严禁旁白概括情节、善用留白与画内拟音**）。你只需将 `vstruc` 加入 `PATH` 并把这两份文档挂载给 Antigravity / Codex / Claude Code，Agent 即可按以下闭环全自动出片：

1. `vstruc channels --json` 选定频道，或 `vstruc template create` 新建自定义复古频道。
2. 生成或导入外部素材（PNG/JPG/SVG/MP4）至 `assets/`。
3. 编写 `tape.yaml`（含视觉分镜、外部视频画中画坐标、程序化配乐 `soundtracks:` 与场景音效 `audio:`）。
4. `vstruc validate tape.yaml --json` 静态体检 → `vstruc render --draft` 极速出草稿 → `vstruc inspect` 抽帧看图自检 → 全高清极速渲染交付。

---

## License

MIT License — 详见 [LICENSE](LICENSE)。
