<p align="center">
  <img src="docs/images/chloroform_icon.svg" alt="Chloroform Icon" width="128" height="128" />
</p>

<h1 align="center">Chloroform（氯仿）</h1>

<p align="center">
  <strong>High-Performance Structured Video &amp; Procedural Audio Engine for AI Agents</strong><br/>
  CLI 命令：<code>chl</code>
</p>

<p align="center">
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-2021%20Edition-orange?logo=rust" alt="Rust"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT"></a>
  <a href="#performance-benchmarks"><img src="https://img.shields.io/badge/Render-120--275%20fps-brightgreen" alt="Throughput"></a>
  <a href="#programmatic-audio-generation-system"><img src="https://img.shields.io/badge/Audio-Pure%20Rust%20Procedural%20Synth%20%2B%20BGM-purple" alt="Audio"></a>
</p>

**Chloroform（氯仿，CLI 命令 `chl`）** 是一个专为 **AI Agent（Antigravity / Codex / Claude Code 等）** 打造的**高性能 Rust 声明式视频渲染与程序化音频合成引擎**。

Agent 只需编写一份结构化 YAML/JSON 剧本，即可在数秒内以数倍实时速度渲染出自带 **2008 复古桌面与现代 AI 界面（Gemini / Claude / ChatGPT 2026 + 自研纯 Rust 中文分词搜狗输入法）、复古电视台包装、模拟恐怖规则怪谈、黑底手绘简笔画、外部图片/SVG/视频画中画排布、TTS 自动对轨与纯代码合成配乐/高清晰键鼠拟音** 的高质量 MP4 视频。

---

## Visual Showcase（实测渲染画廊）

> 以下均为 **Chloroform（`chl`）** 引擎真实渲染出的成片与高分辨率静帧抽样：

### 0. 2008 复古桌面 × 现代 AI 多场景组合展示（原创题材：《星港气象站 · 2008 异常回波》）
实机渲染展示 **Windows XP Bliss + 窄屏 Gemini 氪·高（搜狗拼音 3.6/4.0 自研大词库分词 + 鼠标先点后打）**、**macOS Snow Leopard Aqua + Claude Desktop 2026**、**XP 桌面 + ChatGPT 2026 代码沙盒** 以及 **2008 复古多应用桌面生态（QQ / 记事本 / 资源管理器）**：
![Chloroform Original 2008 + AI Multi-Scene Showcase](docs/images/chloroform_screenlife_showcase.png)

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

### 2008 桌面与午夜资料室

**预设**决定外壳或频道默认样式，**示例**是可运行的完整剧本，**素材**是剧本引用的图像，不会因更换频道自动插入。下图均取自本地渲染。

![同帧 XP：上为 Luna，下为 Classic](docs/images/xp_shells.png)

从仓库根目录运行，示例不需要网络、语音服务或外部视频。`browser_open` 的网址是画面文字，不会发出请求。

```bash
chl render examples/xp_showcase.yaml -o out/xp.mp4
chl render examples/chloroform_original_showcase.yaml
chl render examples/analog_gallery.yaml -o out/gallery.mp4
chl inspect out/gallery.mp4 --cols 5 --rows 6 -o out/gallery.png
```

将下段保存为 `desktop.yaml`，运行 `chl render desktop.yaml -o out/desktop.mp4`。用 `xp_classic` 替换 `xp_bliss` 即可切换灰色立体外壳；`dark_monitor` 使用独立暗色系统栏。可选的 `desktop.wallpaper` 相对剧本解析，优先于内置壁纸，不改变外壳。

```yaml
pack: screenlife
meta: {title: 旧相册, year: "2008", clock_start: "19:28"}
video: {width: 1280, height: 720, fps: 15}
desktop:
  os: xp_bliss
  # wallpaper: room.jpg
steps:
  - {action: camera_move, camera: {target: desktop, zoom: 1.0}, duration: 2}
  - {action: toast_popup, sender: 许平, body: 上线了, duration: 2}
  - {action: qq_message, contact: 许平(41526087), sender: 许平, time: "19:28:10", text: 收到了吗？, duration: 2}
  - action: explorer_open
    items: [{name: 北站.jpg}, {name: 留声.wav}, {name: 站台.avi}, {name: 相册.zip}, {name: 清单.txt}, {name: 胶卷.dat}]
    duration: 2
  - {action: focus_window, window: qq, duration: 2}
```

资源管理器优先显示 `items[].path` 指向的本地缩略图；没有缩略图时按 `is_video` 与文件扩展名选择图标。`focus_window` 同步改变窗口层级、标题栏和任务按钮，不重排按钮。更多操作见 [XP 展示剧本](examples/xp_showcase.yaml)。

![三十镜 Analog 画廊](docs/images/analog_gallery.png)

| Analog 频道预设 | 可复用素材及项目插图 |
| --- | --- |
| `county_tv`、`local_news`、`cable_epg` | [播出包装](examples/assets/broadcast)：署名条、时段表、台标底板；[回县台](projects/huixian_tv/assets)：舞台、台标与兔子双态 |
| `vhs_archive`、`camcorder_dv` | [录像](examples/assets/recording)：磁带计数器、DV 电池取景框 |
| `eas_alert`、`retro_os` | [告警](examples/assets/alerts)：警示纹告警牌、系统警告图标 |
| `scp_dossier`、`clinical_reel`、`peephole_cam` | [档案](examples/assets/archive)：索引签、刻度尺、红外观察框 |
| `uncanny_archive`、`midnight_signal` | [观测样本](projects/analog_horror_suite/assets)：月面与卧室平面图的正常、异常态 |
| `noir_sketch` | [妈妈留的纸条](projects/noir_moms_note/assets)：行李箱、冰箱纸条、手写背景、猫眼及门链、座机、镜子、窗帘双态 |

[离线画廊](examples/analog_gallery.yaml) 用同一个 `vhs_archive` 频道和 `style: clean` 展示 30 张素材，便于比较原图。替换其中一个场景即可演示双态切换，路径相对于 `examples/`。

```yaml
  - type: image_card
    id: mirror_check
    image: ../projects/noir_moms_note/assets/bathroom_mirror_normal.svg
    corrupt_image: ../projects/noir_moms_note/assets/bathroom_mirror_corrupt.svg
    corrupt_at: 0.65
    fit: contain
    duration_sec: 4
```

**3D 场景图鉴（独立于桌面和频道）**：`rainy_courtyard` 雨夜小区、`dark_corridor` 单元走廊、`bedroom_window` 卧室窗景、`subway_platform` 深夜站台。

## Core Highlights（核心特性）

- **极致渲染吞吐（Zero-Browser Native Rust）**
  - `tiny-skia` + `cosmic-text`（原生中文字体自动发现与预编译字形）+ `resvg`（1.5× 超采样矢量 SVG）+ `rayon` 多核并行批渲染 + 预计算 CRT LUT + 零拷贝有界管道直推 `ffmpeg`（macOS Apple Silicon 自动启用 `h264_videotoolbox` 硬件编码，自动回退 `libx264`）。
- **13 大内置频道 + Agent 零编译自建模板**
  - 内置：`county_tv`、`local_news`、`cable_epg`、`vhs_archive`、`noir_sketch`、`eas_alert`、`scp_dossier`、`retro_os`、`camcorder_dv`、`uncanny_archive`、`midnight_signal`、`clinical_reel`、`peephole_cam`。
  - 通过 `chl template create <id> ...` 可一键创建并持久化全新复古风格模板（画幅 `4:3`/`16:9`/`9:16`、调色板、边框、台标、免责声明、底部滚动条、自定义后期滤镜）。
- **全形态外部媒体接入**
  - **图片 & 矢量图**：`.png` / `.jpg` / `.webp` / `.svg`，支持 Ken Burns 缓动缩放、黑白/对比度调色、透明度淡入淡出、中途 `corrupt_image` 替换。
  - **外部视频**：`.mp4` / `.mov` / `.webm` / `.mkv` / `.avi` / `.gif`，支持任意画中画 `video_overlays` 坐标排布、`video_card`、`tv_broadcast.background_video`、`cctv_feed.video`、起播裁剪、变速、循环、角标边框与可选原声提取混音。
- **纯代码程序化音频生成系统（`vstruc-audio` + `chl audio` CLI）**
  - **25 种内置程序化音效（SFX）**：广播彩条、EAS 双音警报、CRT 关机啸叫、机械换台、座机振铃、短波调频、新闻铜管片头、广告五声片头、双拍心跳、挂钟滴答、走廊三声敲门、粉笔书写、回声脚步、防空警报、拨号调制解调器、Win95 报错和弦、恐怖上升音、空旷水滴、青铜钟鸣、门缝寒风等。
  - **11 种连续生成式环境/BGM 底噪**：暗黑无人机、磁带底噪、60Hz 电流、立体声夜雨、CRT 行频嗡鸣、地铁铁轨轰鸣、走音八音盒摇篮曲、90 年代有线电视五声电钢 Muzak、暗黑氛围铺底、午夜虫鸣、持续心跳。
  - **代码编曲音序器（10 种合成乐器）**：`guzheng_pluck`（Karplus-Strong 物理建模古筝）、`music_box`、`detuned_piano`、`fm_epiano`、`retro_brass`、`dark_pad`、`chiptune_square`、`sub_bass`、`bell`、`lofi_drum`，支持简写音符与和弦（`"C5:0.5"`, `"A3+C4+E4:2.0"`）。
  - **参数化合成器（9 种波形）**：Sine / Triangle / Saw / Square / Pulse / FM / White / Pink / Brown Noise，带频率滑音、ADSR、LFO 与低通滤波。
  - **13 种纯 Rust 实时音频 DSP**：Schroeder 立体声混响、VHS 磁带抖晃（Wow & Flutter）、300–3300Hz 广播滤波、倒放、音高变速、卡顿结巴、Bitcrush/降采样、回声延迟、左右声道空间定位（Pan）及旁白自动闪避（Auto-Ducking）。
- **AI Agent 闭环友好设计**
  - 全链路支持 `--json` 机器可读输出、`chl schema` 导出 JSON Schema、`chl validate` 静态校验（路径/SVG/视频/文字溢出预警）、`--draft` 亚秒级草稿迭代、`chl inspect` 自动抽帧联系表视觉自检，并附带开箱即用的 Agent 操作手册 [docs/SKILL.md](docs/SKILL.md)。

---

## Architecture（引擎架构）

```mermaid
flowchart LR
    A["YAML/JSON Script\n(tape.yaml + assets/*)"] --> B["vstruc-pack-analog\n13 Built-in + Custom Templates"]
    B --> C["vstruc-core\nUniversal Timeline IR + Validator"]
    C --> D["vstruc-audio\n25 SFX + 11 Beds + 10-Inst Sequencer\n+ 13 DSP + Cached TTS + Auto-Duck"]
    D --> E["AutoAudio Frame Resolver\n(Exact Audio-Driven Timing)"]
    C --> E
    E --> F["vstruc-render\nStatic Base Cache + resvg SVG +\nFFmpeg Video PIP + Rayon Parallel FX"]
    F -->|"Bounded Zero-Copy RGBA Pipe"| G["FFmpeg Encoder\n(h264_videotoolbox / libx264 + AAC)"]
    G --> H["Final MP4 + chl inspect QA"]
```

### Workspace Crates

| Crate | 职责 |
| :--- | :--- |
| [`crates/vstruc-core`](crates/vstruc-core) | 通用声明式时间轴 IR（`Timeline` / `Layer` / `EffectConfig` / `AudioSource`）、JSON Schema 导出、静态校验器、`AutoAudio` 帧数解析器 |
| [`crates/vstruc-audio`](crates/vstruc-audio) | 纯 Rust 48kHz 立体声程序化音效、11 种环境底噪、10 种乐器音序器、参数化合成器、13 种 DSP、TTS 缓存与自动闪避混音器 |
| [`crates/vstruc-render`](crates/vstruc-render) | `cosmic-text` 排版引擎、`resvg` SVG 光栅化、外部视频预解码器、静态底座缓存 + 动态合成器、无除法融合 VHS/CRT 后期特效、FFmpeg 管道编码器 |
| [`crates/vstruc-pack-analog`](crates/vstruc-pack-analog) | 13 套内置频道模板、自定义模板持久化加载器、17 种高层场景原语编译（含 `tv_broadcast` / `cable_schedule` / `sketch_card` / `waveform_card` / `video_card` 等） |
| [`crates/vstruc-pack-screenlife`](crates/vstruc-pack-screenlife) | 桌面场景、窗口与操作时间轴编译 |
| [`crates/vstruc-sandbox`](crates/vstruc-sandbox) | Blender 与 Software3D 场景预览、视频渲染与缓存 |
| [`crates/vstruc-cli`](crates/vstruc-cli) | Chloroform 统一命令行入口 `chl`（`sandbox` / `channels` / `template` / `preset` / `lib` / `audio` / `init` / `schema` / `validate` / `assets` / `render` / `inspect` / `qa` / `out`） |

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

### 2. 下载即用 / 编译安装

**方式 A：直接下载预编译 CLI（免装 Rust，下载解压即用）**
- 推送 `v*` 标签后，GitHub Releases 自动产出 macOS (`arm64` / `x86_64`)、Linux (`x86_64`)、Windows (`x86_64`) 单文件独立包（内嵌全部中文词库、XP 2008 矢量素材与 2026 AI UI 模板，无外部动态库依赖）。
- 本地一键打包当前平台的独立分发包（产出至 `dist/chl` 与 `dist/chl-v0.2.0-<target>.tar.gz`）：
```bash
./scripts/package_release.sh
# 解压后直接放到 PATH（如 ~/.local/bin 或 /usr/local/bin）即可全局运行：
tar -xzf dist/chl-v0.2.0-*.tar.gz
./chl-v0.2.0-*/chl --version
```

**方式 B：从源码编译安装**
```bash
git clone https://github.com/FloraAurella/video-struc.git
cd video-struc

# 运行工作区测试
cargo test --workspace --locked

# 编译发布版二进制（位于 ./target/release/chl）
cargo build --release

# 可选：安装到全局 PATH，供 Codex / Antigravity 直接调用
cargo install --path crates/vstruc-cli
```

### 3. 渲染内置演示项目
```bash
# 查看所有内置频道与自定义模板
./target/release/chl channels

# 1) 2008 复古桌面 + 现代 AI 原创多场景演示
./target/release/chl render examples/chloroform_original_showcase.yaml --benchmark

# 2) 复古县城电视台《回县好滋味》（含程序化古筝/Muzak/广播音效）
./target/release/chl render projects/huixian_tv/tape.yaml -o out/huixian_tv_audio.mp4 --benchmark

# 3) 16:9 黑底手绘规则怪谈《妈妈留的纸条》（含夜雨/八音盒/敲门混响）
./target/release/chl render projects/noir_moms_note/tape.yaml -o out/noir_moms_note_audio.mp4 --benchmark

# 4) 90 年代模拟恐怖录像带《地铁四号线》
./target/release/chl render projects/subway_line4/tape.yaml -o out/subway_line4.mp4 --benchmark

# 自动生成 4x3 联系表预览图用于视觉 QA
./target/release/chl inspect out/huixian_tv_audio.mp4 -o out/preview.png --cols 4 --rows 3 --json
```

---

## CLI Cheat Sheet（常用命令）

### 按需自动验片

```bash
chl qa out/film.mp4                        # 已有成片，中文摘要
chl qa out/film.mp4 --json
chl render tape.yaml -o out/film.mp4 --qa --json
```

需要 PATH 中的 FFprobe 和 FFmpeg（支持 `-fps_mode`）。不带 `--qa` 不增加检查，也不改变原渲染报告。带 `--qa` 在编码关闭后对照实际尺寸、帧率、帧数、时长及应有的混音轨，包括草稿和命令行覆盖值；不重新编译剧本或合成语音。独立检查没有剧本预期，不能判断是否漏镜头。检查只读，不修片、不删除失败成片，也不检查画面审美或文字溢出。

| JSON `status` | 退出码 | 处理 |
|---|---:|---|
| `pass` 通过 | 0 | 未发现技术问题 |
| `review` 需复核 | 0 | 试听静音或疑似削波；独立验片缺少音轨时确认创作意图 |
| `fail` 不通过 | 1 | 损坏、解码失败、无有效画面、明显音画时长差或渲染规格不符，暂停交付 |
| `incomplete` 未完成 | 2 | 输入不可读或工具异常，修复环境后重查 |

`--json` 的标准输出只有一个对象，独立验片直接读取报告，渲染时读取 `qa` 字段。报告含 `version`、`measured`、`expected`（独立时为 null）和 `issues`（代码、级别、起止秒数、说明与建议）。未知或不适用的时间为 null。`total_wall_ms` 不计验片。

完整解码首条非封面视频和首条音轨，按声道流式分析，不落地 WAV。音画容差为一帧加 2048 个采样及 1 ms 舍入余量；缺少流时长时尝试用帧数/帧率或解码样本数估算。所有声道幅度低于 0.001 持续至少 5 秒或整轨无声会提示；同一声道连续至少 3 个样本幅度达到 0.999 时报告最长疑似削波段。时间从对应流起点计，刻意静音不判失败。

### 自定义频道模板（Agent 零编译自建风格）
```bash
chl template create campus_radio \
  --name "午夜校园广播台" \
  --aspect 4:3 \
  --retro-fx aged_vcd \
  --bg "#102248" --fg "#F2F4FF" --accent "#FFE066" --border "#8CAEE8" \
  --frame simple \
  --station-bug "三中广播站" \
  --disclaimer "晚间自习提示 · 请勿滞留教学楼" \
  --ticker "【校园通知】22:30 教学楼断电，若听到二楼广播声请立刻离开……"

chl template list --json
chl init ./my_tape --channel campus_radio
```

### Programmatic Audio Generation System（纯代码音频生成 CLI）
```bash
# 查看 25 种 SFX、11 种底噪、10 种乐器、9 种波形与 13 种 DSP
chl audio presets

# 生成单个程序化音效（叠加混响/VHS抖晃/广播滤波/空间声像）
chl audio synth --preset door_knock --duration 1.4 -o knock.wav --reverb 0.45 --pan -0.65
chl audio synth --preset news_stinger --duration 2.2 -o stinger.wav --wow-flutter 0.2 --broadcast

# 生成连续环境音 / 复古配乐底噪
chl audio bed --kind retro_tv_muzak --duration 10.0 -o muzak.wav

# 编译独立多轨程序化配乐脚本（YAML -> 48kHz 立体声 WAV）
chl audio compose examples/horror_soundtrack.yaml -o out/composed_horror.wav --json

# 音频响度与削波质检
chl audio inspect out/composed_horror.wav --json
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

本仓库内置了面向 AI Coding Agent 的完整技能规范文档 **[docs/SKILL.md](docs/SKILL.md)** 与视听导演规范 **[docs/NARRATION_GUIDE.md](docs/NARRATION_GUIDE.md)**（明确约束 Agent **遵循画面驱动、严禁旁白概括情节、善用留白与画内拟音**）。你只需将 `chl` 加入 `PATH` 并把这两份文档挂载给 Antigravity / Codex / Claude Code，Agent 即可按以下闭环全自动出片：

1. `chl channels --json` / `chl preset list` 选定频道与预设，或用 `chl preset export/import` 跨项目迁移模块化预设包。
2. `chl lib init ./projects/<name>` 创建同权项目素材库（图标/壁纸/纯音乐/模板与内置库同权覆盖），按需在剧本中选用 `desktop.icons` 与 `desktop.dock_apps`。
3. 编写 `script.yaml` / `tape.yaml`（Screenlife 推荐使用 `macos_aqua` / `xp_bliss`、`claude` / `chat_gpt` / `gemini` 官方皮肤、自动查词表打字事件 `typing`、强类型 AI 工具事件 `ai_event` 与 `bgm:` 纯音乐曲库）。
4. `chl validate script.yaml --json` 静态体检 → `chl render script.yaml --draft`（自动落盘 `out/<project>/drafts/`）→ `chl inspect`（自动落盘 `out/<project>/inspect/`）视觉自检 → `chl render script.yaml --qa --save-qa` 全高清交付至 `out/<project>/renders/`。

### Chloroform 常用新命令速查
```bash
# 分项目输出管理与整理
chl render examples/v25_showcase.yaml --qa --json         # 省略 -o 自动落盘 out/v25_showcase/renders/
chl inspect out/v25_showcase/renders/v25_showcase.mp4     # 省略 -o 自动落盘 out/v25_showcase/inspect/
chl out list
chl out organize --apply

# 模块化预设导入导出 & 同权项目素材库
chl preset export county_tv -o out/county_tv.vspreset.tar.gz
chl preset import out/county_tv.vspreset.tar.gz --project projects/my_film
chl lib init projects/my_film
chl lib list --project projects/my_film --json

# 双轨纯音乐背景曲库（16 首内置多轨纯音乐 + 外部 mp3/wav 热插拔）
chl audio bgm list
chl audio bgm preview cold_case_piano --duration 12 --project v25_showcase
chl audio bgm add my_piano.mp3 --name campus_theme --project projects/my_film
```

---

## License

MIT License — 详见 [LICENSE](LICENSE)。


### 镜头验片与局部迭代

```sh
chl render examples/film_qa.yaml -o film.mp4 --hwaccel cpu --qa --report-dir review-01 --screenshots --stable-seed --frame-cache --json
chl render examples/film_qa.yaml -o shot.mp4 --clip warning --qa
chl render examples/film_qa.yaml -o section.mp4 --range 0.5:1.25 --qa
chl qa film.mp4 --report-dir media-01 --screenshots
```

`--report-dir` 隐含验片，必须是新目录。离线打开 index.html，随附 report.json；`--screenshots` 为前 12 个问题抓取证据帧及可用的相邻帧，文字问题按检测帧定位并附局部放大。可按严重度、镜头筛选并跳转到本地视频。截图可能含敏感内容，默认关闭。独立 qa 不推断脚本信息。导出或抓图失败为 incomplete。

`render --qa` 在当前分辨率复用字形排版，检查 TextBox 溢出、视口裁切及四边 5% 安全区。bounds 为归一化左上右下；层号从 0 开始。IR `reading_role: subtitle | bubble` 启用阅读提示，部分内置字幕及 AI 对话自动标记。按完整显示且未裁切的帧累计，每秒 6 个非空字符（ASCII 半个），最少 0.6 秒。逐镜头估算，不合并重复聊天历史，不检测遮挡、特效后变形或跑马灯。桌面边缘控件可触发 review，不视为硬失败。

`--clip` 用 shots 中的唯一 ID；互斥选项 `--range 起秒:止秒` 取最近帧，左闭右开。保留源帧动画及完整混音后截取音频；仍需准备全片素材、场景和混音。报告使用预览本地时间，源偏移见 render.source_start_frame。

通用 IR `camera.keyframes` 至少两点，at 严增，at/cx/cy 在 0–1，zoom 在 1–6；端点外保持，目标点 ease 覆盖镜头默认值。无关键帧沿用旧镜头。`--stable-seed` 用 spec.seed、镜头 ID 和局部帧驱动画面随机效果，需保持 ID 稳定，不改变外部素材生成或音频。

`--frame-cache` 在缓存目录 frames-v1 下保存带 SHA-256 校验的原始 RGBA 帧，仅复用无动态层的已编译画面（可含镜头和后期特效）。程序、基础像素、画幅、种子、特效、时序、镜头或草稿模式变化会失效。损坏时重绘；JSON 看 cache_hits/misses/bypassed/write_errors（均带 cache_ 前缀）。仍重新编码；无自动清理，每帧约宽×高×4 字节，可在停止渲染后删除 frames-v1。默认关闭。
