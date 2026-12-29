mod audio_cmd;
mod inspect;
mod output_paths;
mod preset_cmd;
mod preview;
mod qa;
mod render3d_cmd;
mod sandbox_cmd;
mod scene_builder;

use anyhow::{bail, Context, Result};
use audio_cmd::{handle_audio_command, AudioAction};
use clap::{Parser, Subcommand, ValueEnum};
use output_paths::{
    default_inspect_output, default_qa_report_dir, default_render_output, ensure_parent_dir,
    handle_out_command, OutAction,
};
use preset_cmd::{handle_lib_command, handle_preset_command, LibAction, PresetAction};
use render3d_cmd::{handle_render3d_command, Render3dAction};
use sandbox_cmd::{handle_sandbox_command, SandboxAction};
use schemars::schema_for;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;
use vstruc_audio::{mix_timeline_audio, prepare_timeline_audio};
use vstruc_core::{
    audit_audio_timeline, resolve_timeline, validate_timeline, AudioBed, AudioScoreDocument,
    AudioTimelineAudit, BedKind, Rgba, Timeline,
};
use vstruc_pack_analog::templates::default_template_search_dirs;
use vstruc_pack_analog::{
    compile_analog_script_with_context, discover_all_templates, list_channels, parse_hex_color,
    resolve_template, save_custom_template, AnalogTapeScript, ChannelTemplate, CompileContext,
    DisclaimerOverlay, SlideTheme, StationBugOverlay, TemplatePalette, TickerOverlay,
};
use vstruc_pack_cinema3d::{compile_cinema3d_script, Cinema3dScript};
use vstruc_pack_screenlife::{
    compile_screenlife_script_with_context, ScreenlifeCompileContext, ScreenlifeScript,
};
use vstruc_render::{render_timeline_to_mp4, HwAccelMode, RenderOptions, RenderStats};
use vstruc_sandbox::Scene3dSpec;

#[derive(Parser, Debug)]
#[command(
    name = "chl",
    version,
    about = "Chloroform (氯仿) — High-performance multi-channel structured video & procedural audio engine CLI for AI agents"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// List all available channels (8 built-in channels + agent-created custom templates).
    Channels {
        #[arg(long)]
        json: bool,
    },
    /// Create, inspect, list, or export schema for custom reusable retro/horror templates.
    Template {
        #[command(subcommand)]
        action: TemplateAction,
    },
    /// Export, import, and list portable modular preset packages (.vspreset / directory).
    Preset {
        #[command(subcommand)]
        action: PresetAction,
    },
    /// Initialize and list same-permission project/workspace/global asset libraries.
    Lib {
        #[command(subcommand)]
        action: LibAction,
    },
    /// Programmatic procedural audio generation (25 SFX presets, 11 generative beds, multi-track music & DSP).
    Audio {
        #[command(subcommand)]
        action: AudioAction,
    },
    /// Native Rust + wgpu real-world 3D rendering engine diagnostics & GPU benchmarks.
    Render3d {
        #[command(subcommand)]
        action: Render3dAction,
    },
    /// Built-in 3D modeling & PBR scene sandbox (Blender EEVEE Metal GPU + automatic Software3d fallback).
    Sandbox {
        #[command(subcommand)]
        action: SandboxAction,
    },
    /// Initialize a starter project directory for any built-in or custom channel template.
    Init {
        /// Target directory to initialize.
        dir: PathBuf,
        /// Channel/template id (e.g. county_tv, local_news, cable_epg, noir_sketch, vhs_archive, or any custom template).
        #[arg(long, default_value = "vhs_archive")]
        channel: String,
    },
    /// Emit machine-readable JSON Schema for AI agents.
    Schema {
        #[arg(long, value_enum, default_value_t = SchemaTarget::Analog)]
        target: SchemaTarget,
    },
    /// Validate a YAML/JSON video script or execute a trusted `.scene.mjs`/`.scene.ts` builder.
    Validate {
        script: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Fast preview mode: render key representative frames + exact per-clip timing in ~1s (no MP4 encoding).
    Preview {
        script: PathBuf,
        /// Optional output contact-sheet PNG path. Omit to auto-save under `out/<project>/preview/<stem>/`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional project folder name when auto-organizing preview output.
        #[arg(long)]
        project: Option<String>,
        /// Number of representative keyframes to sample (default: 9 for a crisp 3x3 grid).
        #[arg(long, default_value_t = 9)]
        frames: usize,
        /// Grid column count for the contact sheet (auto-chosen when omitted).
        #[arg(long)]
        cols: Option<u32>,
        /// Preview render width in pixels (default: 960; ignored when --full-res is set).
        #[arg(long)]
        width: Option<u32>,
        /// Render preview keyframes at native full script resolution instead of fast 960px.
        #[arg(long)]
        full_res: bool,
        /// Relative position inside each sampled clip [0.0..1.0] (default: 0.90 so typewriter/reveals are complete).
        #[arg(long, default_value_t = 0.90)]
        pos: f32,
        /// Preview only specific clip IDs or substrings (comma-separated, e.g. `s01_text_card,table,qq_msg`).
        #[arg(long, value_delimiter = ',')]
        clips: Vec<String>,
        /// Sample exact timestamps in seconds (comma-separated, e.g. `1.5,8.0,15.2`).
        #[arg(long, value_delimiter = ',')]
        at: Vec<f32>,
        /// Enable Headless Chrome Web AI UI rendering during preview (off by default for sub-second speed).
        #[arg(long)]
        web_ui: bool,
        /// Synthesize/probe TTS audio for exact narration durations (default estimates TTS length in 0ms).
        #[arg(long)]
        probe_audio: bool,
        /// Skip generating the interactive `preview.html` storyboard page.
        #[arg(long)]
        no_html: bool,
        /// Open the generated preview storyboard/sheet immediately in the default browser/viewer.
        #[arg(long)]
        open: bool,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Prepare and cache TTS/audio assets and print resolved clip durations.
    Assets {
        script: PathBuf,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Check an existing film without modifying it.
    Qa {
        #[command(flatten)]
        export: qa::Export,
        video: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Inspect or organize per-project output directories under `out/`.
    Out {
        #[command(subcommand)]
        action: OutAction,
    },
    /// Compile, synthesize audio, and render a script to MP4 at high speed.
    Render {
        script: PathBuf,
        /// Optional output MP4 path. Omit to auto-organize into `out/<project>/(renders|drafts)/<stem>.mp4`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional project folder name used when auto-organizing output directories.
        #[arg(long)]
        project: Option<String>,
        /// Save QA report & metadata automatically into `out/<project>/qa/<stem>/`.
        #[arg(long)]
        save_qa: bool,
        /// Fast low-res draft mode (preserves 4:3 or 16:9 @ 15fps) for sub-second AI iteration.
        #[arg(long)]
        draft: bool,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long)]
        fps: Option<u32>,
        #[arg(long, value_enum, default_value_t = CliHwAccel::Auto)]
        hwaccel: CliHwAccel,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        /// Print detailed stage-by-stage timing & throughput breakdown.
        #[arg(long)]
        benchmark: bool,
        /// Verify the finished film against this render's resolved specification.
        #[arg(long)]
        qa: bool,
        #[command(flatten)]
        preview: Preview,
        #[command(flatten)]
        export: qa::Export,
        #[arg(long)]
        json: bool,
    },
    /// Probe an MP4 and generate a tiled contact-sheet PNG for visual QA.
    Inspect {
        video: PathBuf,
        /// Optional output PNG path. Omit to auto-save into `out/<project>/inspect/<stem>_sheet.png`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional project folder name used when auto-organizing inspect output.
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value_t = 4)]
        cols: u32,
        #[arg(long, default_value_t = 3)]
        rows: u32,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum TemplateAction {
    /// Create and save a brand-new reusable channel template with custom retro styles & TV overlays.
    Create {
        /// Unique template ID (e.g. huixian_food, campus_radio, vcd_karaoke).
        id: String,
        /// Optional YAML/JSON ChannelTemplate file to import directly.
        #[arg(long)]
        from: Option<PathBuf>,
        /// Human-readable display name.
        #[arg(long)]
        name: Option<String>,
        /// Short template description.
        #[arg(long)]
        description: Option<String>,
        /// Base template to inherit defaults from (default: county_tv).
        #[arg(long, default_value = "county_tv")]
        base: String,
        /// Aspect ratio shorthand: "4:3" (960x720), "16:9" (1280x720), or "9:16" (720x1280).
        #[arg(long)]
        aspect: Option<String>,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        /// Retro post-process style: vhs1996 | warm_cable_tv | aged_vcd | noir_film | eas_broadcast | cctv_night | dossier_terminal | retro_monitor | camcorder_nightshot | uncanny_monochrome | midnight_broadcast | film16mm_clinical | peephole_ir | clean.
        #[arg(long)]
        retro_fx: Option<String>,
        /// Frame decoration: none | simple | double_gold | news_bar.
        #[arg(long)]
        frame: Option<String>,
        /// Hex background color (e.g. "#A81C12").
        #[arg(long)]
        bg: Option<String>,
        /// Hex foreground text color (e.g. "#FFF8E0").
        #[arg(long)]
        fg: Option<String>,
        /// Hex accent color (e.g. "#FFD648").
        #[arg(long)]
        accent: Option<String>,
        /// Hex border color (e.g. "#F2C038").
        #[arg(long)]
        border: Option<String>,
        /// Persistent top-left TV station bug text (e.g. "回县电视台").
        #[arg(long)]
        station_bug: Option<String>,
        /// Optional persistent top-left TV station logo SVG/PNG path.
        #[arg(long)]
        station_logo: Option<PathBuf>,
        /// Persistent top-right warning / channel tag (e.g. "本片含惊悚恐怖虚构内容请谨慎观看！").
        #[arg(long)]
        disclaimer: Option<String>,
        /// Persistent bottom scrolling cable TV hotline/news ticker text.
        #[arg(long)]
        ticker: Option<String>,
        /// Save globally under ~/.vstruc/templates instead of workspace ./.vstruc/templates.
        #[arg(long)]
        global: bool,
        #[arg(long)]
        json: bool,
    },
    /// List all discovered templates (both built-in and custom).
    List {
        #[arg(long)]
        json: bool,
    },
    /// Print full definition of a built-in or custom template.
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Emit JSON Schema for `ChannelTemplate` YAML files.
    Schema,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
enum SchemaTarget {
    Analog,
    Screenlife,
    Cinema3d,
    Ir,
    Template,
    AudioScore,
    Scene3d,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
enum CliHwAccel {
    Auto,
    Videotoolbox,
    Cpu,
}

impl From<CliHwAccel> for HwAccelMode {
    fn from(value: CliHwAccel) -> Self {
        match value {
            CliHwAccel::Auto => HwAccelMode::Auto,
            CliHwAccel::Videotoolbox => HwAccelMode::VideoToolbox,
            CliHwAccel::Cpu => HwAccelMode::Cpu,
        }
    }
}

#[derive(Serialize)]
struct RenderJsonReport {
    output: PathBuf,
    total_wall_ms: u128,
    audio_prepare_ms: u128,
    audio_mix_ms: u128,
    audio_audit: AudioTimelineAudit,
    render: RenderStats,
    #[serde(skip_serializing_if = "Option::is_none")]
    qa: Option<qa::Report>,
}

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Channels { json } => cmd_channels(json),
        Commands::Template { action } => cmd_template(action),
        Commands::Preset { action } => handle_preset_command(action),
        Commands::Lib { action } => handle_lib_command(action),
        Commands::Audio { action } => handle_audio_command(action),
        Commands::Render3d { action } => handle_render3d_command(action),
        Commands::Sandbox { action } => handle_sandbox_command(action),
        Commands::Init { dir, channel } => cmd_init(&dir, &channel),
        Commands::Schema { target } => cmd_schema(target),
        Commands::Validate { script, json } => cmd_validate(&script, json),
        Commands::Preview {
            script,
            output,
            project,
            frames,
            cols,
            width,
            full_res,
            pos,
            clips,
            at,
            web_ui,
            probe_audio,
            no_html,
            open,
            cache_dir,
            json,
        } => cmd_preview(
            preview::FastPreviewOptions {
                script,
                output,
                project,
                frames,
                cols,
                width,
                full_res,
                pos,
                clips,
                at,
                web_ui,
                probe_audio,
                no_html,
                open,
                json,
            },
            cache_dir.as_deref(),
        ),
        Commands::Assets {
            script,
            cache_dir,
            json,
        } => cmd_assets(&script, cache_dir.as_deref(), json),
        Commands::Qa {
            video,
            json,
            export,
        } => {
            let mut report = qa::check(&video, None);
            export.save(&mut report, &video);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                report.print();
            }
            return Ok(report.exit());
        }
        Commands::Out { action } => handle_out_command(action),
        Commands::Render {
            script,
            output,
            project,
            save_qa,
            draft,
            width,
            height,
            fps,
            hwaccel,
            cache_dir,
            benchmark,
            qa,
            preview,
            mut export,
            json,
        } => {
            let resolved_output = output.unwrap_or_else(|| {
                default_render_output(Path::new("out"), &script, project.as_deref(), draft)
            });
            ensure_parent_dir(&resolved_output)?;
            if save_qa && export.report_dir.is_none() {
                let qa_dir =
                    default_qa_report_dir(Path::new("out"), &script, project.as_deref(), draft);
                std::fs::create_dir_all(&qa_dir)?;
                export.report_dir = Some(qa_dir);
            }
            return cmd_render(
                &script,
                &resolved_output,
                draft,
                width,
                height,
                fps,
                hwaccel.into(),
                cache_dir.as_deref(),
                benchmark,
                qa || save_qa,
                preview,
                export,
                json,
            );
        }
        Commands::Inspect {
            video,
            output,
            project,
            cols,
            rows,
            json,
        } => {
            let resolved_output =
                output.unwrap_or_else(|| default_inspect_output(&video, project.as_deref()));
            ensure_parent_dir(&resolved_output)?;
            let report = inspect::inspect_video(&video, &resolved_output, cols, rows)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Inspected {} ({}x{}, {:.2}s, {}, audio: {:?}) -> contact sheet {}",
                    report.video_path.display(),
                    report.width,
                    report.height,
                    report.duration_sec,
                    report.video_codec,
                    report.audio_codec,
                    report.preview_image.display()
                );
            }
            Ok(())
        }
    }?;
    Ok(ExitCode::SUCCESS)
}

fn cmd_channels(json: bool) -> Result<()> {
    let channels = list_channels();
    if json {
        println!("{}", serde_json::to_string_pretty(&channels)?);
    } else {
        println!(
            "Available vstruc channels & templates ({}):",
            channels.len()
        );
        for ch in channels {
            let tag = if ch.is_custom {
                "[custom]"
            } else {
                "[built-in]"
            };
            println!(
                "  - {:<14} {:<10} [{} {} | {}] {}",
                ch.id, tag, ch.aspect_ratio, ch.default_resolution, ch.visual_style, ch.name
            );
            println!("    Scenes: {}", ch.recommended_scenes.join(", "));
        }
    }
    Ok(())
}

fn cmd_template(action: TemplateAction) -> Result<()> {
    match action {
        TemplateAction::List { json } => cmd_channels(json),
        TemplateAction::Schema => {
            println!(
                "{}",
                serde_json::to_string_pretty(&schema_for!(ChannelTemplate))?
            );
            Ok(())
        }
        TemplateAction::Show { id, json } => {
            let dirs = default_template_search_dirs(None);
            let tmpl = resolve_template(&id, &dirs)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&tmpl)?);
            } else {
                println!("{}", serde_yaml::to_string(&tmpl)?);
            }
            Ok(())
        }
        TemplateAction::Create {
            id,
            from,
            name,
            description,
            base,
            aspect,
            width,
            height,
            retro_fx,
            frame,
            bg,
            fg,
            accent,
            border,
            station_bug,
            station_logo,
            disclaimer,
            ticker,
            global,
            json,
        } => {
            let dirs = default_template_search_dirs(None);
            let mut tmpl = if let Some(from_path) = from {
                let raw = std::fs::read_to_string(&from_path)
                    .with_context(|| format!("Failed reading {}", from_path.display()))?;
                let mut t: ChannelTemplate = if from_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("json"))
                    .unwrap_or(false)
                {
                    serde_json::from_str(&raw)?
                } else {
                    serde_yaml::from_str(&raw)?
                };
                t.id = id.clone();
                t
            } else {
                let mut inherited = resolve_template(&base, &dirs)?;
                inherited.id = id.clone();
                inherited.default_theme = SlideTheme::TemplateCustom;
                inherited.is_custom = true;
                inherited.source_path = None;
                inherited
            };

            if let Some(n) = name {
                tmpl.name = n;
            }
            if let Some(d) = description {
                tmpl.description = d;
            }
            if let Some(asp) = aspect {
                match asp.trim() {
                    "4:3" => {
                        tmpl.width = 960;
                        tmpl.height = 720;
                    }
                    "16:9" => {
                        tmpl.width = 1280;
                        tmpl.height = 720;
                    }
                    "9:16" => {
                        tmpl.width = 720;
                        tmpl.height = 1280;
                    }
                    other => bail!("Unsupported --aspect '{other}'. Use 4:3, 16:9, or 9:16."),
                }
            }
            if let Some(w) = width {
                tmpl.width = w;
            }
            if let Some(h) = height {
                tmpl.height = h;
            }
            if let Some(fx_str) = retro_fx {
                let normalized = fx_str.trim().replace('-', "_").to_ascii_lowercase();
                tmpl.retro_fx = serde_json::from_value(serde_json::Value::String(normalized))
                    .with_context(|| {
                        format!(
                            "Invalid --retro-fx '{fx_str}'. Valid: vhs1996, warm_cable_tv, aged_vcd, noir_film, eas_broadcast, cctv_night, dossier_terminal, retro_monitor, camcorder_nightshot, uncanny_monochrome, midnight_broadcast, film16mm_clinical, peephole_ir, clean"
                        )
                    })?;
            }
            if let Some(fr_str) = frame {
                let normalized = fr_str.trim().replace('-', "_").to_ascii_lowercase();
                tmpl.frame_style = serde_json::from_value(serde_json::Value::String(normalized))
                    .with_context(|| {
                        format!("Invalid --frame '{fr_str}'. Valid: none, simple, double_gold, news_bar")
                    })?;
            }

            let mut palette_changed = false;
            let mut pal: TemplatePalette = tmpl.palette.clone();
            if let Some(h) = bg {
                pal.bg = parse_hex_color(&h)?;
                palette_changed = true;
            }
            if let Some(h) = fg {
                pal.fg = parse_hex_color(&h)?;
                palette_changed = true;
            }
            if let Some(h) = accent {
                pal.accent = parse_hex_color(&h)?;
                palette_changed = true;
            }
            if let Some(h) = border {
                pal.border = parse_hex_color(&h)?;
                palette_changed = true;
            }
            tmpl.palette = pal;
            if palette_changed {
                tmpl.default_theme = SlideTheme::TemplateCustom;
            }

            if station_bug.is_some() || station_logo.is_some() {
                let mut bug = tmpl.station_bug.unwrap_or(StationBugOverlay {
                    text: tmpl.name.clone(),
                    logo: None,
                    color: Rgba::rgb(255, 252, 242),
                    shadow_color: Rgba::new(0, 0, 0, 245),
                });
                if let Some(sb) = station_bug {
                    bug.text = sb;
                }
                if let Some(sl) = station_logo {
                    bug.logo = Some(sl);
                }
                tmpl.station_bug = Some(bug);
            }
            if let Some(disc) = disclaimer {
                tmpl.disclaimer_tag = if disc.trim().is_empty() {
                    None
                } else {
                    Some(DisclaimerOverlay {
                        text: disc,
                        color: Rgba::rgb(255, 244, 212),
                        shadow_color: Rgba::new(0, 0, 0, 240),
                    })
                };
            }
            if let Some(tk) = ticker {
                tmpl.bottom_ticker = if tk.trim().is_empty() {
                    None
                } else {
                    Some(TickerOverlay {
                        text: tk,
                        bg_color: Rgba::new(14, 34, 96, 228),
                        text_color: Rgba::rgb(255, 236, 122),
                        speed_px_per_sec: 120.0,
                    })
                };
            }
            if tmpl.audio_beds.is_empty() {
                tmpl.audio_beds = vec![
                    AudioBed {
                        kind: BedKind::TapeHiss,
                        gain: 0.07,
                    },
                    AudioBed {
                        kind: BedKind::MainsHum60Hz,
                        gain: 0.05,
                    },
                    AudioBed {
                        kind: BedKind::AnalogDrone,
                        gain: 0.10,
                    },
                ];
            }

            let target_dir = if global {
                let home = std::env::var("HOME").context("HOME env var not set")?;
                PathBuf::from(home).join(".vstruc").join("templates")
            } else {
                std::env::current_dir()?.join(".vstruc").join("templates")
            };

            let saved_path = save_custom_template(&tmpl, &target_dir)?;
            if json {
                #[derive(Serialize)]
                struct CreatedOut<'a> {
                    saved_path: PathBuf,
                    template: &'a ChannelTemplate,
                }
                println!(
                    "{}",
                    serde_json::to_string_pretty(&CreatedOut {
                        saved_path,
                        template: &tmpl,
                    })?
                );
            } else {
                println!(
                    "Created custom template '{}' ({}x{}, {:?}) -> {}",
                    tmpl.id,
                    tmpl.width,
                    tmpl.height,
                    tmpl.retro_fx,
                    saved_path.display()
                );
                println!("Use it in any tape.yaml with `channel: {}` or scaffold via `vstruc init ./my_show --channel {}`.", tmpl.id, tmpl.id);
            }
            Ok(())
        }
    }
}

fn cmd_init(dir: &Path, channel: &str) -> Result<()> {
    if matches!(channel, "screenlife" | "xp_ai_gemini" | "xp_ai_chatgpt") {
        std::fs::create_dir_all(dir)?;
        let (skin, ai_name, model) = if channel == "xp_ai_chatgpt" {
            ("chat_gpt", "ChatGPT", "GPT-6.3 Astra")
        } else {
            ("gemini", "Gemini", "Gemini 3.5 Pro")
        };
        let starter = format!(
            r#"pack: screenlife
meta:
  title: "2008年雨夜线索"
  year: "2008"
  clock_start: "19:28"
  seed: 20080808

desktop:
  os: xp_bliss
  ai_skin: {skin}
  ai_name: "{ai_name}"
  ai_model: "{model}"
  user_name: "陈默"

steps:
  - action: open_window
    window: ai
    greeting: "陈默，晚上好！"
    subtitle: "三天后，他会去自首。可起火那会儿，人在一百公里外。"
    duration: 2.6

  - action: toast_popup
    app: qq
    title: "QQ 提示"
    sender: "老陈"
    body: "上线了"
    cursor_click: true
    clock: "19:30"
    camera: {{ target: "toast", zoom: 2.05 }}
    duration: 2.2

  - action: qq_message
    contact: "老陈(41526087)"
    signature: "一中化学实验室"
    sender: "老陈"
    time: "19:30:12"
    text: "内存卡放房东那了，别让别人先拿到。"
    camera: {{ target: "qq", focus: "center", zoom: 1.75 }}
    duration: 2.8

  - action: user_type
    target: ai
    hesitate_delete: "他是不是真去过"
    text: "帮我查昨晚省城急诊单上的名字。"
    ime_pinyin: "sheng'che"
    ime_choices: ["1.省城", "2.省", "3.生", "4.声"]
    camera: {{ target: "ai", focus: "input", zoom: 1.95 }}

  - action: ai_think
    seconds: 2.2
    tools:
      - label: "展开录音文件频谱与声波图"
        status: done
    camera: {{ target: "ai", focus: "bottom", zoom: 1.90 }}

  - action: ai_reply
    text: |
      声轨里同时出现了火车鸣笛和集合号，间隔正好 3.5 秒。

      ◦ 火车鸣笛：21:14 经过城东铁路涵洞
      ◦ 集合号：城北废化肥厂南侧围墙外广播

      要我把今晚所有时间点排成交叉时间线吗？
    card:
      kind: waveform
      title: "MOV_0891.avi · 原视频自带的声音"
      markers:
        - {{ label: "火车鸣笛", at: 0.28, span: 0.20 }}
        - {{ label: "集合号", at: 0.80, span: 0.16 }}
      span_label: "3.5 秒"
    camera: {{ target: "ai", focus: "bottom", zoom: 1.95 }}
    duration: 3.4
"#
        );
        let out = dir.join("script.yaml");
        std::fs::write(&out, starter)?;
        println!(
            "Initialized Screenlife ('{channel}') starter project at {}",
            out.display()
        );
        return Ok(());
    }

    let dirs = default_template_search_dirs(Some(dir));
    let tmpl = resolve_template(channel, &dirs)?;
    std::fs::create_dir_all(dir)?;

    let starter = match tmpl.id.as_str() {
        "noir_sketch" => r#"pack: analog-horror
channel: noir_sketch
meta:
  title: "客厅留下的纸条"
  organization: "规则怪谈"
  year: "2026"
  tape_id: "NOTE #01"
  date_label: "12/??"
  seed: 20261213

voice:
  provider: auto
  rate: "-10%"
  broadcast_filter: false

scenes:
  - id: cover
    type: title_card
    heading: "客厅留下的纸条"
    subheading: "规 则 怪 谈"
    duration_sec: 3.2

  - id: rule_18
    type: waveform_card
    section_label: "规则 18"
    caption: "不要尝试自杀"
    strike_caption: true
    sub_bass_hit: true
    narration: "规则十八，不要尝试离开这里。"

  - id: chapter_mid
    type: chapter_card
    title: "在饭碗底下发现的纸条"
    subtitle: "（字迹异常潦草，勉强能看清部分）"
    watermark_text: "逃"
    narration: "在饭碗底下发现的纸条，字迹异常潦草。"

  - id: crawl
    type: marquee_crawl
    text: "……别……回……头……快……跑……不要开门……"
    speed_px_per_sec: 195
    duration_sec: 4.0

  - id: outro
    type: ending_credits
    headline: "你，遵守了几条？"
    credits: "由 vstruc noir_sketch 频道生成"
    duration_sec: 4.5
"#
        .to_string(),
        "county_tv" => r#"pack: analog-horror
channel: county_tv
meta:
  title: "回县好滋味"
  organization: "回县电视台"
  year: "1997"
  tape_id: "CH-02"
  date_label: "1997/01/28"
  seed: 19970128

tv_overlay:
  station_name: "回县电视台"
  disclaimer: "本片含惊悚恐怖虚构内容请谨慎观看！"

scenes:
  - id: bars
    type: color_bars
    duration_sec: 1.8
    tone: calibration

  - id: commercial_intro
    type: tv_broadcast
    badge: "回县好滋味"
    headline: "迎春特辑：老街肉丸汤 鲜香每一天！"
    subline: "地址：回县老菜场东口 · 每日凌晨两点开灶"
    corrupt_at: 0.62
    corrupt_headline: "千万不要问老板，肉是从哪儿来的。"
    sub_bass_hit: true
    narration: "欢迎收看回县好滋味！老街肉丸汤，每天凌晨准时开灶，欢迎各位街坊前来品尝。"

  - id: ending
    type: dead_air
    whisper_text: "附注：回县老菜场已于一九九五年拆除。\n如果你在电视上看见了广告地址，请立刻关机。"
    reveal_at: 0.30
    duration_sec: 4.5
"#
        .to_string(),
        "local_news" => r#"pack: analog-horror
channel: local_news
meta:
  title: "回县晚间新闻"
  organization: "回县电视台新闻部"
  year: "1998"
  tape_id: "NEWS #11"
  date_label: "1998/10/14"
  seed: 19981014

tv_overlay:
  station_name: "回县电视台"
  disclaimer: "晚间直播 LIVE"

scenes:
  - id: bars
    type: color_bars
    duration_sec: 1.8
    tone: eas

  - id: news_lead
    type: tv_broadcast
    badge: "回县新闻"
    headline: "惠溪安置房一区近期夜间停电通告"
    subline: "请居民在晚间十点后关闭门窗，勿在楼道逗留"
    corrupt_at: 0.60
    corrupt_headline: "【信号中断：不要看楼道里的那个人】"
    narration: "各位观众晚上好，欢迎收看回县晚间新闻。今晚十点起安置房一区将实施临时供电检修。"

  - id: ending
    type: dead_air
    whisper_text: "本台今晚并未安排新闻直播。"
    reveal_at: 0.35
    duration_sec: 4.0
"#
        .to_string(),
        "cable_epg" => r#"pack: analog-horror
channel: cable_epg
meta:
  title: "回县有线点播台"
  organization: "回县广播电视局"
  year: "1999"
  tape_id: "CH-14"
  date_label: "1999/06/04"
  seed: 19990604

scenes:
  - id: bars
    type: color_bars
    duration_sec: 1.6
    tone: calibration

  - id: epg_guide
    type: cable_schedule
    channel_header: "回县有线点播台  ·  午夜节目单"
    clock_label: "00:42"
    rows:
      - time: "00:15"
        title: "《迎春布艺》夜间导购（重播）"
        tag: "正常"
      - time: "00:30"
        title: "《回县二中》校友风采录"
        tag: "正常"
      - time: "00:45"
        title: "【04号点播】观众自送录像带"
        tag: "即将播出"
        highlight: true
      - time: "01:00"
        title: "全频道检修彩条"
        tag: "停播"
    corrupt_row_index: 2
    corrupt_at: 0.58
    corrupt_row_text: "【04号点播】不要换台，我正在看着你的客厅"
    hotline_footer: "点播热线：168-99404（请勿在凌晨重复拨打）"
    narration: "欢迎收看回县有线点播台，稍后零点四十五分将为您播放观众点播节目。"
"#
        .to_string(),
        _ => format!(
            r#"pack: analog-horror
channel: {id}
meta:
  title: "{name}"
  organization: "{org}"
  year: "1998"
  tape_id: "ARCHIVE #01"
  date_label: "1998/11/04"
  seed: 19981104

scenes:
  - id: intro
    type: title_card
    heading: "{name}"
    subheading: "由自定义模板 {id} 驱动"
    warning_footer: "本片含惊悚恐怖虚构内容请谨慎观看！"
    narration: "欢迎收看{name}，请认真遵守以下注意事项。"

  - id: seg_1
    type: tv_broadcast
    badge: "{org}"
    headline: "请留意画面中的异常细节"
    subline: "支持接入任意外部 PNG / JPG / SVG 素材"
    corrupt_at: 0.62
    corrupt_headline: "它已经发现你在看这段录像了。"
    narration: "如果画面开始出现异常色偏或杂音，请立刻停止观看。"

  - id: ending
    type: dead_air
    whisper_text: "如果你看到了异常红字，请立刻关闭屏幕。"
    reveal_at: 0.35
    duration_sec: 4.0
"#,
            id = tmpl.id,
            name = tmpl.name,
            org = tmpl
                .station_bug
                .as_ref()
                .map(|b| b.text.as_str())
                .unwrap_or(&tmpl.name)
        ),
    };

    let out = dir.join("tape.yaml");
    std::fs::write(&out, starter)?;
    println!(
        "Initialized '{}' starter project at {}",
        tmpl.id,
        out.display()
    );
    Ok(())
}

fn cmd_schema(target: SchemaTarget) -> Result<()> {
    let json = match target {
        SchemaTarget::Analog => serde_json::to_string_pretty(&schema_for!(AnalogTapeScript))?,
        SchemaTarget::Screenlife => serde_json::to_string_pretty(&schema_for!(ScreenlifeScript))?,
        SchemaTarget::Cinema3d => serde_json::to_string_pretty(&schema_for!(Cinema3dScript))?,
        SchemaTarget::Ir => serde_json::to_string_pretty(&schema_for!(Timeline))?,
        SchemaTarget::Template => serde_json::to_string_pretty(&schema_for!(ChannelTemplate))?,
        SchemaTarget::AudioScore => serde_json::to_string_pretty(&schema_for!(AudioScoreDocument))?,
        SchemaTarget::Scene3d => serde_json::to_string_pretty(&schema_for!(Scene3dSpec))?,
    };
    println!("{json}");
    Ok(())
}

fn extract_screenlife_lints(script: &Path) -> Vec<vstruc_core::Diagnostic> {
    let Ok(raw) = std::fs::read_to_string(script) else {
        return Vec::new();
    };
    let parsed_val: Option<serde_json::Value> = if script
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    {
        serde_json::from_str(&raw).ok()
    } else {
        serde_yaml::from_str::<serde_yaml::Value>(&raw)
            .ok()
            .and_then(|yv| serde_json::to_value(yv).ok())
    };
    if let Some(val) = parsed_val {
        let is_sl = val.get("pack").and_then(|v| v.as_str()) == Some("screenlife")
            || (val.get("steps").is_some() && val.get("scenes").is_none());
        if is_sl {
            if let Ok(sl) = serde_json::from_value::<ScreenlifeScript>(val) {
                return vstruc_pack_screenlife::lint_screenlife_script(&sl);
            }
        }
    }
    Vec::new()
}

fn cmd_preview(opts: preview::FastPreviewOptions, cache_dir: Option<&Path>) -> Result<()> {
    let (timeline, base_dir) = load_timeline(&opts.script, cache_dir, opts.web_ui, true, None)?;
    let cache = resolve_cache_dir(cache_dir, &base_dir);
    let lint_warnings = extract_screenlife_lints(&opts.script);
    let report = preview::run_fast_preview(timeline, &base_dir, &cache, lint_warnings, &opts)?;
    if opts.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        preview::print_human_report(&report);
    }
    Ok(())
}

fn cmd_validate(script: &Path, json: bool) -> Result<()> {
    let (timeline, base_dir) = load_timeline(script, None, false, false, None)?;
    let mut report = validate_timeline(&timeline, Some(&base_dir));
    report.warnings.extend(extract_screenlife_lints(script));
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Validation: {} (clips: {}, errors: {}, warnings: {})",
            if report.ok { "OK" } else { "FAILED" },
            report.clip_count,
            report.errors.len(),
            report.warnings.len()
        );
        for d in &report.errors {
            eprintln!("  [ERROR] {} ({:?}): {}", d.code, d.clip_id, d.message);
            if let Some(h) = &d.hint {
                eprintln!("          hint: {h}");
            }
        }
        for d in &report.warnings {
            eprintln!("  [WARN]  {} ({:?}): {}", d.code, d.clip_id, d.message);
            if let Some(h) = &d.hint {
                eprintln!("          hint: {h}");
            }
        }
    }
    if !report.ok {
        bail!("Validation failed with {} error(s)", report.errors.len());
    }
    Ok(())
}

fn cmd_assets(script: &Path, cache_dir: Option<&Path>, json: bool) -> Result<()> {
    let (mut timeline, base_dir) = load_timeline(script, cache_dir, false, false, None)?;
    let cache = resolve_cache_dir(cache_dir, &base_dir);
    let (probed, report) = prepare_timeline_audio(&mut timeline, &base_dir, &cache)?;
    let resolved = resolve_timeline(timeline, &probed);
    let audit = audit_audio_timeline(&resolved);

    if json {
        #[derive(Serialize)]
        struct Out<'a> {
            total_frames: u32,
            total_duration_sec: f32,
            audio_audit: &'a AudioTimelineAudit,
            audio: &'a vstruc_audio::PreparedAudioReport,
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&Out {
                total_frames: resolved.total_frames,
                total_duration_sec: resolved.total_duration_sec,
                audio_audit: &audit,
                audio: &report,
            })?
        );
    } else {
        println!(
            "Prepared {} audio asset(s) in {} | Total duration: {:.2}s ({} frames) | TTS overlaps: {}, clamped clip SFX: {}",
            report.assets.len(),
            report.cache_dir.display(),
            resolved.total_duration_sec,
            resolved.total_frames,
            audit.tts_overlaps,
            audit.clamped_clip_events
        );
        for a in &report.assets {
            println!(
                "  - {}[{}]: {:.2}s via {} (cached={})",
                a.clip_id, a.event_index, a.duration_sec, a.provider_used, a.cached
            );
        }
        for issue in &audit.issues {
            println!(
                "  [AUDIT] {} ({}): {}",
                issue.kind, issue.clip_id, issue.detail
            );
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_render(
    script: &Path,
    output: &Path,
    draft: bool,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<u32>,
    hwaccel: HwAccelMode,
    cache_dir: Option<&Path>,
    benchmark: bool,
    qa: bool,
    preview: Preview,
    export: qa::Export,
    json: bool,
) -> Result<ExitCode> {
    let t_total = Instant::now();
    let render_fps = fps.or(draft.then_some(15));
    let (mut timeline, base_dir) = load_timeline(script, cache_dir, true, draft, render_fps)?;

    if draft {
        let is_wide = timeline.spec.width * 10 > timeline.spec.height * 15;
        let is_tall = timeline.spec.height > timeline.spec.width;
        timeline.spec.width = width.unwrap_or(if is_wide {
            640
        } else if is_tall {
            360
        } else {
            480
        });
        timeline.spec.height = height.unwrap_or(if is_tall { 640 } else { 360 });
    } else {
        if let Some(w) = width {
            timeline.spec.width = w;
        }
        if let Some(h) = height {
            timeline.spec.height = h;
        }
    }

    let report = validate_timeline(&timeline, Some(&base_dir));
    if !report.ok {
        for e in &report.errors {
            eprintln!("[ERROR] {} ({:?}): {}", e.code, e.clip_id, e.message);
        }
        bail!(
            "Aborting render due to {} validation error(s)",
            report.errors.len()
        );
    }

    let cache = resolve_cache_dir(cache_dir, &base_dir);
    let t_audio_prep = Instant::now();
    let (probed, _audio_report) = prepare_timeline_audio(&mut timeline, &base_dir, &cache)?;
    let audio_prepare_ms = t_audio_prep.elapsed().as_millis();

    let resolved = resolve_timeline(timeline, &probed);
    let audio_audit = audit_audio_timeline(&resolved);

    let range = preview.resolve(&resolved)?;
    let t_mix = Instant::now();
    let master_wav = cache.join("master_mix.wav");
    mix_timeline_audio(&resolved, &master_wav)?;
    let audio_mix_ms = t_mix.elapsed().as_millis();

    let opts = RenderOptions {
        hwaccel,
        draft_mode: draft,
        batch_size: None,
        range: Some(range),
        frame_cache: preview.frame_cache.then(|| cache.join("frames-v1")),
        stable_seed: preview.stable_seed,
    };
    let stats = render_timeline_to_mp4(&resolved, &base_dir, Some(&master_wav), output, &opts)?;
    let total_wall_ms = t_total.elapsed().as_millis();
    // The encoder always receives master_wav, including for deliberate silence.
    let verification = (qa || export.report_dir.is_some()).then(|| {
        let mut report = qa::check(output, Some(qa::Expected::from(&stats)));
        report.layout(&resolved, range);
        export.save(&mut report, output);
        report
    });
    let exit = verification
        .as_ref()
        .map_or(ExitCode::SUCCESS, qa::Report::exit);

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&RenderJsonReport {
                output: output.to_path_buf(),
                total_wall_ms,
                audio_prepare_ms,
                audio_mix_ms,
                audio_audit,
                render: stats,
                qa: verification,
            })?
        );
    } else {
        if benchmark {
            println!("Rendered -> {}", output.display());
            println!(
                "  Spec     : {}x{} @ {}fps ({} frames, {:.2}s)",
                stats.width, stats.height, stats.fps, stats.total_frames, stats.duration_sec
            );
            println!("  Encoder  : {}", stats.encoder);
            println!("  AudioPrep: {} ms", audio_prepare_ms);
            println!(
                "  AudioMix : {} ms (tts_overlaps={}, clamped_clip_sfx={})",
                audio_mix_ms, audio_audit.tts_overlaps, audio_audit.clamped_clip_events
            );
            println!("  Compile  : {} ms", stats.compile_ms);
            println!(
                "  Render+Enc: {} ms ({:.1} fps | {:.1}x realtime)",
                stats.render_and_encode_ms, stats.effective_fps, stats.realtime_multiplier
            );
            println!("  WallTotal: {} ms", total_wall_ms);
        } else {
            println!(
                "Rendered {} ({}x{} @ {}fps, {:.2}s) in {:.2}s ({:.1} fps via {})",
                output.display(),
                stats.width,
                stats.height,
                stats.fps,
                stats.duration_sec,
                total_wall_ms as f64 / 1000.0,
                stats.effective_fps,
                stats.encoder
            );
        }

        if let Some(report) = verification {
            report.print();
        }
    }
    Ok(exit)
}

pub(crate) fn load_timeline(
    script_path: &Path,
    cache_dir: Option<&Path>,
    materialize_3d: bool,
    draft_3d: bool,
    output_fps: Option<u32>,
) -> Result<(Timeline, PathBuf)> {
    if let Some(fps) = output_fps {
        anyhow::ensure!(
            (1..=120).contains(&fps),
            "Output FPS must be in 1..=120, got {fps}"
        );
    }
    let base_dir = script_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    let is_builder = script_path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".scene.mjs") || n.ends_with(".scene.ts"));
    let mut timeline = if is_builder {
        let cache = resolve_cache_dir(cache_dir, &base_dir);
        let mut c3d = scene_builder::compile_scene_builder(script_path, &cache)?;
        if let Some(fps) = output_fps {
            c3d.fps = fps;
        }
        compile_cinema3d_script(&c3d)?
    } else {
        let raw = std::fs::read_to_string(script_path)
            .with_context(|| format!("Failed reading script {}", script_path.display()))?;
        let is_json = script_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        let val: serde_json::Value = if is_json {
            serde_json::from_str(&raw).context("Invalid JSON script")?
        } else {
            let yaml_val: serde_yaml::Value =
                serde_yaml::from_str(&raw).context("Invalid YAML script")?;
            serde_json::to_value(yaml_val)?
        };

        let pack_name = val.get("pack").and_then(|v| v.as_str()).unwrap_or("");
        let kind_name = val.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        if kind_name == "cinema3d"
            || pack_name == "cinema3d"
            || (val.get("shots").is_some()
                && val.get("clips").is_none()
                && val.get("scenes").is_none())
        {
            let mut c3d: Cinema3dScript =
                serde_json::from_value(val).context("Failed parsing Cinema3d native 3D script")?;
            let cache = resolve_cache_dir(cache_dir, &base_dir);
            scene_builder::resolve_cinema3d_builders(&mut c3d, &base_dir, &cache)?;
            compile_cinema3d_script(&c3d)?
        } else if pack_name == "screenlife"
            || (val.get("steps").is_some() && val.get("scenes").is_none())
        {
            let mut sl: ScreenlifeScript =
                serde_json::from_value(val).context("Failed parsing Screenlife desktop script")?;
            if let Some(fps) = output_fps {
                sl.video.fps = fps;
            }
            let cache = resolve_cache_dir(cache_dir, &base_dir);
            let ctx = ScreenlifeCompileContext {
                base_dir: base_dir.clone(),
                cache_dir: cache,
                materialize_3d,
                draft_3d,
                materialize_web_ui: materialize_3d,
            };
            compile_screenlife_script_with_context(&sl, &ctx)?
        } else if val.get("scenes").is_some() || val.get("pack").is_some() {
            let analog: AnalogTapeScript =
                serde_json::from_value(val).context("Failed parsing Analog Horror script")?;
            let search_dirs = default_template_search_dirs(Some(&base_dir));
            let _ = discover_all_templates(&search_dirs);
            let cache = resolve_cache_dir(cache_dir, &base_dir);
            let ctx = CompileContext {
                base_dir: base_dir.clone(),
                cache_dir: cache,
                materialize_3d,
                draft_3d,
            };
            compile_analog_script_with_context(&analog, &search_dirs, &ctx)?
        } else {
            serde_json::from_value(val).context("Failed parsing universal Timeline IR")?
        }
    };
    if let Some(fps) = output_fps {
        timeline.spec.fps = fps;
    }
    Ok((timeline, base_dir))
}

fn resolve_cache_dir(explicit: Option<&Path>, base_dir: &Path) -> PathBuf {
    match explicit {
        Some(p) => p.to_path_buf(),
        None => base_dir.join(".vstruc-cache"),
    }
}

#[derive(Debug, clap::Args)]
struct Preview {
    /// Derive visual randomness from clip ID and local frame instead of absolute time.
    #[arg(long)]
    stable_seed: bool,
    /// Reuse checksum-verified eligible picture frames under the cache directory.
    #[arg(long)]
    frame_cache: bool,
    /// Render just this resolved clip id.
    #[arg(long, alias = "shot", conflicts_with = "range")]
    clip: Option<String>,
    /// Half-open source seconds START:END, rounded to frame boundaries.
    #[arg(long)]
    range: Option<String>,
}
impl Preview {
    fn resolve(&self, r: &vstruc_core::ResolvedTimeline) -> Result<(u32, u32)> {
        if let Some(id) = &self.clip {
            let mut clips = r.clips.iter().filter(|c| c.clip.id == *id);
            let c = clips
                .next()
                .with_context(|| format!("unknown clip: {id}"))?;
            anyhow::ensure!(clips.next().is_none(), "ambiguous clip id");
            return Ok((c.start_frame, c.end_frame));
        }
        let Some(raw) = &self.range else {
            return Ok((0, r.total_frames));
        };
        let (a, b) = raw.split_once(':').context("expected START:END")?;
        let (a, b) = (a.parse::<f64>()?, b.parse::<f64>()?);
        let fps = r.timeline.spec.fps as f64;
        anyhow::ensure!(
            a >= 0. && a < b && b <= r.total_frames as f64 / fps + 1e-8,
            "range outside timeline"
        );
        let (a, b) = ((a * fps).round() as u32, (b * fps).round() as u32);
        anyhow::ensure!(a < b, "empty frame range");
        Ok((a, b))
    }
}
