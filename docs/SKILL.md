---
name: chloroform-engine
description: Author Screenlife, 2008 retro desktop + modern AI UI, Analog Horror, and Retro Local TV videos using Chloroform (氯仿, CLI: chl).
---

# Chloroform（氯仿 · `chl`）Multi-Channel & Screenlife Authoring Guide

**Chloroform（氯仿）** (`chl`) is a deterministic, high-speed Rust video rendering & procedural audio engine CLI built for AI agents (Antigravity, Codex, Claude Code). You can author Screenlife desktop stories (2008 XP / macOS Aqua + Gemini / Claude / ChatGPT 2026 UI), use any of the **8 built-in analog channels**, OR **create brand-new reusable custom templates on the fly** with `chl template create`.

## 8 Built-in Channel Presets (`chl channels --json`)

| `channel` | Aspect / Default | Retro FX | Aesthetic & Best Fit |
| :--- | :--- | :--- | :--- |
| `county_tv` | 4:3 (`960×720`) | `warm_cable_tv` | 1990s Chinese local county TV commercials, folk/food/kids shows (vermilion-red & gold double frame, warm chroma bleed, persistent station bug + top-right disclaimer, `tv_broadcast` lower-thirds) |
| `local_news` | 4:3 (`960×720`) | `warm_cable_tv` | 1990s local evening news broadcast (navy/crimson lower-third news bar, persistent `LIVE` tag + scrolling yellow news hotline ticker) |
| `cable_epg` | 4:3 (`960×720`) | `aged_vcd` | Late-night cable TV program guide & viewer request teletext (`cable_schedule` program rows with mid-clip red anomaly hijack) |
| `vhs_archive` | 4:3 (`960×720`) | `vhs1996` | Classic 1990s VHS safety/training tapes, CCTV surveillance, EAS blue slides |
| `noir_sketch` | 16:9 (`1280×720`) | `noir_film` | Minimalist matte dark-charcoal grain + white hand-drawn chalk SVGs (`sketch_card`), glowing crimson waveform (`waveform_card`), red marquee (`marquee_crawl`), glowing closing question (`ending_credits`) |
| `eas_alert` | 4:3 (`960×720`) | `eas_broadcast` | Midnight emergency broadcast & anomaly weather alert |
| `scp_dossier` | 16:9 (`1280×720`) | `dossier_terminal` | Classified anomaly dossier (`TOP SECRET` red stamp, heavy `[REDACTED]` bars) |
| `retro_os` | 4:3 (`960×720`) | `retro_monitor` | Millennium Win95/98 desktop & cascading error dialogs (`os_dialog`) |

## Creating Brand-New Custom Templates as an Agent

Agents can mint reusable custom templates with custom retro FX, aspect ratio (`4:3`, `16:9`, `9:16`), color palette, frame decoration, persistent TV station bug, disclaimer, and scrolling ticker — zero recompilation needed!

```bash
# Quick CLI creation (saves to ./.vstruc/templates/<id>.yaml, or --global for ~/.vstruc/templates/)
chl template create huixian_food \
  --name "回县好滋味复古频道" \
  --aspect 4:3 \
  --retro-fx warm_cable_tv \
  --bg "#A81C12" --fg "#FFF8E0" --accent "#FFD648" --border "#F2C038" \
  --frame double_gold \
  --station-bug "回县电视台" \
  --disclaimer "本片含惊悚恐怖虚构内容请谨慎观看！" \
  --ticker "欢迎收看《回县好滋味》 · 观众点播热线：0571-8819XXXX……"

# Inspect full custom template schema to write fine-grained custom_fx YAML files
chl template schema
chl template create my_vcd --from ./my_vcd_template.yaml
chl template list --json
```

Available `--retro-fx` presets: `vhs1996`, `warm_cable_tv`, `aged_vcd`, `noir_film`, `eas_broadcast`, `cctv_night`, `dossier_terminal`, `retro_monitor`, `clean`.

## Standard Closed-Loop Agent Workflow

1. **Discover or Create Template**: `chl channels --json` or `chl template create <id> ...`
2. **Generate Visual Assets** into `assets/`:
   - Raster `.png`/`.jpg`/`.webp` (e.g., vintage 1990s local TV folk backgrounds, mascots, flash photos, uncanny swapped variants)
   - Vector `.svg` (TV station logos, folk ornamental borders, chalk sketches, floorplans)
3. **Author `tape.yaml` / `script.yaml`**:
   - **CRITICAL Screenlife Text-First Rule** (see full spec in [SCREENLIFE_TEXT_FIRST_GUIDE.md](SCREENLIFE_TEXT_FIRST_GUIDE.md)): For **AI Time-Travel / Screenlife (`pack: screenlife`)** videos, **express the story through text and native OS UI — NOT images!**
     - **Allowed images**: ONLY a small number of genuine `.png`/`.jpg` evidence photo files (`viewer_open`) and surveillance/camera feeds (`player_open`, `browser_open.traffic_cam`).
     - **Forbidden image overuse**: NEVER insert full-screen AI movie-illustration `cutaway`s, and NEVER draw tables, ledgers, phone chats, forum snapshots, or tickets as static PNGs. Use the native pure-text primitives instead:
       - `action: text_card` (pure-typography black-screen intertitles, `time_jump: { from, to }`, silence beats)
       - `action: table_open` (native 2008 Excel spreadsheet window with `highlight_rows`, `alert_rows`, `reveal_rows`, `footer_note`)
       - `action: phone_chat` (pure-vector 2008 Mobile QQ / Nokia SMS progressive message screen)
       - Enhanced `notepad_open` (`typewriter`, `highlight_lines`, `alert_lines`, `cursor_line`), `browser_open` (`alert_banner`, `highlight_headlines`, `replies`, `reveal_replies`), `qq_message` (`typing_before_sec`), and **Markdown tables / blockquotes** inside AI replies!
     - `chl validate script.yaml` automatically runs text-first lint checks (`SCREENLIFE_IMAGE_CUTAWAY`, `SCREENLIFE_TEXT_AS_PNG`, `SCREENLIFE_IMAGE_GENERATE_OVERUSE`, `SCREENLIFE_HIGH_IMAGE_RATIO`).
   - **CRITICAL Narration Rule** (see full spec in [NARRATION_GUIDE.md](NARRATION_GUIDE.md)): **NEVER write plot-recap / 营销号解说 narration** (forbidden: *"你放下了手机…话音未落…下一秒屏幕变红…"*). Follow the visuals strictly:
     - **Omit `narration` completely** on WeChat/chat UIs, silent CCTV feeds, 3D outdoor reveals, and lock-screen shots — let diegetic foley (`noir_rain`, notification pings, `heartbeat`, `footsteps`, `door_knock`) and silence carry the dread! Keep ≥ 50% of scenes narration-free in found-footage / chat / noir horror.
     - **Only include `narration`** when it is: (1) **in-world TV/radio/ad speech** (`tv_broadcast`, `eas_alert`), (2) **verbatim reading of on-screen rule/warning text** (`rule_slide`, `hijack`), or (3) **a terse ≤ 12-char diegetic voice message/whisper**. Never summarize what the viewer can already see on screen!
4. **Validate & Fast Preview (Sub-Second Visual + Timing Check)**:
   ```bash
   chl validate script.yaml --json
   # Fast Preview Mode: ZERO MP4 encoding / ZERO audio mixing!
   # Samples key representative frames + exact per-clip timing in ~1s:
   # writes out/<project>/preview/<stem>/{preview_sheet.png, preview.html, frames/*.png}
   chl preview script.yaml --json
   # Optional targeted inspection or human browser view:
   chl preview script.yaml --frames 6 --clips text_card,table,qq_msg
   chl preview script.yaml --at 1.5,8.0,15.2 --web-ui --open
   ```
   Open `preview_sheet.png` (or individual `frames/*.png`) to verify visual layout, CJK readability, and per-clip durations BEFORE spending time rendering video; share or `--open` `preview.html` when the user wants to visually confirm pacing and frames!
5. **Render & Visually Inspect**:
   ```bash
   chl render tape.yaml -o draft.mp4 --draft --benchmark --json
   chl inspect draft.mp4 -o preview.png --cols 4 --rows 3 --json
   ```
   Open `preview.png`, verify motion/audio/overlays/corrupt swaps, then render full quality!

6. **Check final delivery**: `chl render tape.yaml -o film.mp4 --qa --json` verifies the closed file against the actual render (including overrides). Use `chl qa film.mp4 --json` for an existing file without script expectations. Both require FFprobe and FFmpeg. Omit `--json` for a Chinese summary.

   Capture stdout even on nonzero exit. Parse one object: use its `qa` member after render, or the root for standalone QA. Read `status`, not just the exit code:
   - `pass` (0): technical checks passed; keep the visual inspection above.
   - `review` (0): present `issues` with `start_sec`, `end_sec` and `suggestion` for human review. Silence or absent audio can be intentional; do not auto-repair.
   - `fail` (1): block delivery; compare `expected` and `measured` and retain the file for diagnosis.
   - `incomplete` (2): fix input access or tools and retry. Never treat a missing report (e.g. rendering itself failed) as a pass.

## Programmatic Audio Generation System (`chl audio` + Inline YAML)

Chloroform includes a 100% code-driven, zero-sample pure-Rust procedural audio engine (`vstruc-audio`) — agents can synthesize diverse foley, retro TV fanfares, generative ambient beds, custom parametric synths, and multi-instrument musical scores directly inside `tape.yaml` OR as standalone `.wav` files!

### 1. Discover & Synthesize Standalone Audio via CLI
```bash
# List all 25 SFX presets, 11 generative beds, 10 instruments, 9 tone waveforms & 13 DSP FX
chl audio presets --json

# Synthesize any SFX preset with custom DSP chain (reverb, VHS wow/flutter, pitch, pan, reverse)
chl audio synth --preset door_knock --duration 1.2 -o knock.wav --reverb 0.45 --pan -0.6
chl audio synth --preset news_stinger --duration 2.4 -o stinger.wav --wow-flutter 0.2 --broadcast

# Synthesize a continuous generative bed (rain, retro TV muzak, music box lullaby, subway, crickets...)
chl audio bed --kind retro_tv_muzak --duration 12.0 -o muzak.wav

# Render a standalone multi-track procedural score YAML (chl schema --target audio-score)
chl audio compose score.yaml -o bgm.wav --json

# Audio QA: check duration, peak/RMS dBFS, clipping, and silence
chl audio inspect bgm.wav --json
```

### 2. Built-in Procedural Library
- **25 SFX Presets (`kind: synth`)**:
  - *TV / Broadcast / Telecom*: `calibration_tone`, `eas_attention`, `tv_sign_off`, `channel_switch`, `dial_tone`, `phone_ring`, `radio_tuning`, `news_stinger`, `commercial_chime`
  - *Horror / Noir / Foley*: `slide_click`, `static_burst`, `sub_bass_hit`, `tape_screech`, `heartbeat`, `clock_tick`, `door_knock`, `chalk_write`, `footsteps`, `distant_siren`, `glitch_modem`, `error_beep`, `horror_riser`, `water_drip`, `bell_toll`, `whistle_wind`
- **11 Continuous Beds (`beds:`)**:
  `analog_drone`, `tape_hiss`, `mains_hum60_hz`, `noir_rain`, `crt_whine`, `subway_rumble`, `music_box_lullaby`, `retro_tv_muzak`, `dark_ambient_pad`, `night_crickets`, `heartbeat_pulse`
- **10 Musical Sequencer Instruments (`kind: music`)**:
  `music_box`, `detuned_piano`, `fm_epiano`, `retro_brass`, `dark_pad`, `chiptune_square`, `sub_bass`, `bell`, `guzheng_pluck` (Karplus-Strong physical modeling!), `lofi_drum`
- **9 Parametric Synth Waveforms (`kind: tone`)**:
  `sine`, `triangle`, `saw`, `square`, `pulse`, `fm`, `white_noise`, `pink_noise`, `brown_noise` (with `freq_hz -> freq_end_hz` glide, ADSR, LFO, lowpass filter)
- **13 Audio DSP Effects (`fx:`)**:
  `broadcast_filter`, `stutter_end`, `pitch_scale`, `reverb`, `wow_flutter`, `bitcrush_bits`, `downsample_hz`, `echo_delay_sec`, `echo_feedback`, `reverse`, `pan`, `fade_in_sec`, `fade_out_sec`

### 3. Inline Programmatic Audio in `tape.yaml`
- **Top-level `soundtracks:`**: Timeline-spanning procedural BGM/music tracks with automatic speech ducking (`duck_under_speech: true`) and `dead_air` muting (`mute_on_dead_air: true`). Set `repeat: 0` on a `music` score to auto-loop seamlessly for the whole video!
- **Per-scene `audio:`**: Every scene accepts an `audio: [...]` array of `AudioEvent`s (`synth`, `tone`, `music`, or `file`) with `offset_sec`, `gain`, and full `fx:` chain!

```yaml
soundtracks:
  - id: guzheng_bgm
    start_sec: 1.8
    gain: 0.24
    duck_under_speech: true
    source:
      kind: music
      bpm: 104
      instrument: guzheng_pluck
      notes: ["E4:1", "G4:0.5", "A4:0.5", "B4:1", "A4:0.5", "G4:0.5", "E4:2"]
      detune_cents: -14
      wow_flutter: 0.28
      reverb: 0.34
      repeat: 0   # auto-loops to end of video
```

## Importing & Arranging External Videos in Frame (`Layer::Video`, `video_card`, `video_overlays`)

Agents can import external `.mp4` / `.mov` / `.webm` / `.mkv` / `.avi` / `.gif` clips (e.g. Veo / Gemini Omni / Runway generated footage, real-world clips, or prior renders) and arrange them anywhere on the canvas with zero-lock parallel compositing, automatic VHS/CRT post-FX integration, optional trim/speed/looping, and optional embedded audio mixing!

- **Full-Screen / Framed Video Showcase (`type: video_card`)**: Supports primary `video`, mid-clip `corrupt_video` swap, custom `rect`, `trim_start_sec`, `speed`, `loop_video`, `grayscale`/`contrast`, `heading`/`caption`, `video_audio_gain`, AND additional `video_overlays`.
- **Picture-in-Picture / Multi-Video Layout (`video_overlays: [...]`)**: Attach to `tv_broadcast`, `rule_slide`, `title_card`, `image_card`, `video_card`, or `cctv_feed` to place 1 or more external videos at exact normalized `[x, y, w, h]` rects with optional crisp `border_color`, `border_width`, corner `label` (e.g. `"现场连线"`, `"CAM-02"`), and `audio_gain`!
- **Live Broadcast & CCTV Feeds**: `tv_broadcast` supports `background_video` / `corrupt_background_video`, and `cctv_feed` supports `video` / `corrupt_video` directly under the REC/timecode HUD!

```yaml
- id: news_live_pip
  type: tv_broadcast
  theme: news_studio
  badge: "回县新闻"
  headline: "紧急插播：四号线站台夜间画面异常"
  subline: "现场监控信号持续波动，请勿靠近站台黄线"
  video_overlays:
    - path: assets/platform_clip.mp4
      rect: { x: 0.50, y: 0.16, w: 0.44, h: 0.48 }
      fit: cover
      trim_start_sec: 1.0
      speed: 0.85
      border_color: { r: 252, g: 212, b: 74, a: 255 }
      border_width: 3.0
      label: "现场连线 LIVE"
      audio_gain: 0.35
```

## Built-in 3D Modeling & PBR Scene Sandbox (`chl sandbox` + `type: scene3d`)

Chloroform embeds a safe, deterministic 3D modeling & rendering sandbox with automatic dual-backend selection:
- **Primary backend (`blender`)**: Headless Blender 4.2/5.2 EEVEE (Metal/GPU PBR) with wet asphalt reflections, volumetric fog/lights, animated curtains, articulated figures, and `.glb`/`.gltf` model import — cached via SHA-256 so repeated renders take **0 ms**.
- **Automatic fallback (`software3d`)**: Built-in zero-dependency pure-Rust 3D perspective renderer activated automatically when Blender is not installed.

```bash
# Check backend status & list built-in 3D presets + vstruc_3d Python API
chl sandbox status --json
chl sandbox presets --json

# Rapid single-frame PNG preview (~1.5s) for Agent visual QA before full animation render
chl sandbox preview --preset rainy_courtyard --frame 110 -o preview_3d.png
chl sandbox render --preset dark_corridor --duration 5.0 -o corridor.mp4 --json

# Or run a sandboxed custom Python 3D modeling script using `vstruc_3d` PBR helpers
chl sandbox preview my_scene.py --frame 60 -o custom_preview.png
```

In `tape.yaml`, embed 3D scenes directly with `type: scene3d` (optional `camera_label` automatically composites the live CCTV `REC ●` timecode HUD on top!):
```yaml
- id: outdoor_3d_reveal
  type: scene3d
  preset: rainy_courtyard
  duration_sec: 6.0
  # 省略 narration！让观众沉浸在推开窗帘、暴雨和红灯逼近的压迫感中
  caption: "02:17 · 窗外"
  sub_bass_hit: true
  audio:
    - offset_sec: 0.1
      gain: 0.42
      source: { kind: synth, preset: whistle_wind, duration_sec: 5.6 }
      fx: { reverb: 0.35 }
    - offset_sec: 2.0
      gain: 0.32
      source: { kind: synth, preset: distant_siren, duration_sec: 3.4 }
      fx: { pan: -0.45, reverb: 0.50 }
```

> **Audio Anti-Overlap Guarantee**: `duration_sec` alongside `narration` acts as a minimum floor (`min_sec`) so TTS never truncates or overlaps across cuts; all clip SFX/reverb tails fade smoothly within clip boundaries by default (`allow_tail_bleed: false`), and `chl assets --json` reports exact `audio_audit` metrics (`tts_overlaps`, `clamped_clip_events`).


### 局部迭代与交付
先 `chl render SCRIPT --qa --json`（省略 `-o` 自动归档到 `out/<project>/(renders|drafts)/`，`inspect` 自动落盘到 `out/<project>/inspect/`），读 qa.shots 与 issues 的 shot/layer/bounds，再用 `--clip ID` 或 `--range 0.5:1.25` 定位；预览时间从零开始，最终重新验全片。`--report-dir NEW_DIR --screenshots` 或 `--save-qa` 生成离线报告及可选敏感截图，交付时保留整个目录。通用 IR 示例见 examples/film_qa.yaml。持续迭代可始终传 `--stable-seed --frame-cache`，保持镜头 ID 不变；按 render.cache_hits、cache_misses、cache_bypassed 核实复用，不推断加速比例。独立 qa 不包含排版审查。

## Chloroform v0.2 Highlights (Modular Presets, Same-Permission Project Library, Deterministic Events, macOS Aqua & BGM)

1. **Per-Project Output Isolation (`chl out`)**:
   - Omit `-o` on `chl render`, `chl inspect`, and `chl audio` to automatically organize files under `out/<project>/{renders,drafts,inspect,qa,audio}/` (override folder name with `--project <name>`).
   - Run `chl out list` or `chl out organize --apply` to inspect and keep `out/` clean.
2. **Modular Presets & Same-Permission Project Asset Library (`chl preset` / `chl lib`)**:
   - Export/import self-contained `.vspreset.tar.gz` preset packages with SHA-256 asset verification:
     `chl preset export <id> -o my_pack.vspreset.tar.gz` / `chl preset import my_pack.vspreset.tar.gz --project ./projects/my_film`
   - Create a project-local asset library via `chl lib init ./projects/my_film`. Assets dropped into `<project>/assets_lib/{icons,wallpapers,bgm,skins,templates,props}/` have the **exact same lookup & override permissions** as the built-in engine library!
3. **Deterministic Screenlife Events, Pure-Rust Chinese Tokenizer & Auto-Dictionary IME (Zero Hallucination)**:
   - Prefer `action: typing` (or `action: user_type` with default `ime: auto`) — the built-in 12,067-char / 89,649-word lexicon + pure-Rust DAG+Viterbi tokenizer and DP semantic burst grouper automatically drive realistic multi-character Sogou 2008 (XP) or native macOS Pinyin IME without manual `ime_pinyin`, moving the cursor into the measured composer box and clicking before the first keystroke with crisp keyboard/mouse foley.
   - Prefer `action: ai_event` with strongly-typed `event: text_reply | tool_call | deep_think` (`tool.kind: web_search | code_run | file_analyze | speech_generate | image_generate`) so AI responses & tool cards render deterministically with full Markdown formatting (`###`, `**bold**`, lists, **Markdown tables**, **blockquotes**, code blocks) and authentic Gemini/Claude/ChatGPT 2026 motion (`ai_renderer: web | auto | rust`).
   - **Pure-Text Screenlife Primitives**: Use `action: text_card` (time-jump/chapter cards), `action: table_open` (native Excel ledger/audit tables), `action: phone_chat` (2008 Mobile QQ / Nokia SMS), `notepad_open` (`typewriter` + `alert_lines`), `browser_open` (`alert_banner` + `replies`), and `qq_message` (`typing_before_sec`) so AI time-travel stories stay 100% text-driven without image spam.
4. **Expanded OS, Official Web AI Skins, Software & Selective Opt-in Assets**:
   - OS themes: `xp_bliss`, `xp_classic`, `dark_monitor`, **`macos_aqua`** (Snow Leopard menu bar, traffic lights, 3D glass Dock, Aurora/Aqua Wave wallpapers).
   - Official Web AI skins: `gemini`, `gemini_light`, `chat_gpt`, `chat_gpt_dark`, `claude`, `claude_dark` (plus `ai_chrome: auto | browser_tab | standalone | frameless`).
   - New software actions: `mail_open`, `music_player_open`, `notes_open`, `chat_app_open`.
   - Selectively pick only needed `desktop.icons` (strings or `{ name, icon }`) and `desktop.dock_apps` per project.
5. **Dual-Track Pure-Instrumental BGM Library (`chl audio bgm`)**:
   - Use top-level `bgm: { track: "cold_case_piano", gain: 0.22 }` in any Screenlife or Analog script!
   - Choose from 16 built-in multi-track instrumental presets (`chl audio bgm list --json`) OR drop external `.mp3`/`.wav`/`.flac` files into `assets_lib/bgm/` (`chl audio bgm add track.mp3 --project ...`) with automatic crossfade looping and speech ducking.

