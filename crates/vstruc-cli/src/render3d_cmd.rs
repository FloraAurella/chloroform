//! `chl render3d` subcommand:
//! - `info`: inspect native GPU adapter capabilities & built-in 3D presets
//! - `bench`: benchmark native GPU 3D throughput (`raster_pbr` / `pathtrace`)
//! - `build-scene`: M5/M9 compile Three.js `.scene.mjs`/`.scene.ts` into dependency-cached `.glb` + `.manifest.json`
//! - `diagnose`: M8 quality benchmark, resource/texture/IBL/timing reports & first-batch AOV extraction
//! - `inspect-assets`: M9 pre-render offline asset catalog validation (`assets/catalog.yaml`)

use crate::scene_builder::{build_three_scene_with_options, BuildSceneOptions};
use anyhow::{bail, Result};
use clap::{Subcommand, ValueEnum};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use vstruc_core::{resolve_timeline, Layer, Quality3dPreset, Render3dBackendKind};
use vstruc_render::{build_preview_contact_sheet, save_preview_frame_png, PreviewFrame};
use vstruc_render3d::{
    compute_rgba_parity_metric, inspect_asset_catalog, normalize_diagnostic_timestamps,
    parse_aov_list, probe_gpu_adapter, summarize_timings, AovKind, BackendParityMetric,
    FrameDiagnosticRequest, FrameRenderRequest, FrameTimingReport, Render3dEngine,
    SceneResourceReport, TimingSummaryStats,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliBackend3d {
    #[value(name = "raster_pbr", alias = "raster-pbr")]
    RasterPbr,
    #[value(name = "pathtrace", alias = "path_trace", alias = "path-trace")]
    Pathtrace,
}

impl From<CliBackend3d> for Render3dBackendKind {
    fn from(b: CliBackend3d) -> Self {
        match b {
            CliBackend3d::RasterPbr => Render3dBackendKind::RasterPbr,
            CliBackend3d::Pathtrace => Render3dBackendKind::PathTrace,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliQuality3d {
    Preview,
    Standard,
    Cinema,
    Reference,
}

impl From<CliQuality3d> for Quality3dPreset {
    fn from(q: CliQuality3d) -> Self {
        match q {
            CliQuality3d::Preview => Quality3dPreset::Preview,
            CliQuality3d::Standard => Quality3dPreset::Standard,
            CliQuality3d::Cinema => Quality3dPreset::Cinema,
            CliQuality3d::Reference => Quality3dPreset::Reference,
        }
    }
}

impl CliQuality3d {
    fn as_str(self) -> &'static str {
        match self {
            CliQuality3d::Preview => "preview",
            CliQuality3d::Standard => "standard",
            CliQuality3d::Cinema => "cinema",
            CliQuality3d::Reference => "reference",
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum Render3dAction {
    /// Inspect local Metal / Vulkan / DX12 GPU adapter capabilities and available 3D backends.
    Info {
        #[arg(long)]
        json: bool,
    },
    /// Run a native GPU 3D rendering benchmark (`raster_pbr` or `pathtrace`) and report frame time & FPS.
    Bench {
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 720)]
        height: u32,
        #[arg(long, default_value_t = 30)]
        frames: u32,
        #[arg(long, value_enum, default_value_t = CliQuality3d::Standard)]
        quality: CliQuality3d,
        #[arg(long, value_enum, default_value_t = CliBackend3d::RasterPbr)]
        backend: CliBackend3d,
        #[arg(long)]
        json: bool,
    },
    /// M5/M9: Compile a Three.js `.scene.mjs`/`.scene.ts` builder script into dependency-cached `.glb` + `.manifest.json`.
    BuildScene {
        /// Path to the Three.js scene builder script (`.scene.mjs` or `.scene.ts`).
        script: PathBuf,
        /// Output directory for compiled `.glb` and `.manifest.json` (default: `<script_dir>/.chl-cache/scenes`).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Optional path to `assets/catalog.yaml` (auto-discovered when omitted).
        #[arg(long)]
        catalog: Option<PathBuf>,
        /// M9.5 Texture export quality tier (`preview|standard|cinema|reference`).
        #[arg(long, value_enum, default_value_t = CliQuality3d::Standard)]
        texture_quality: CliQuality3d,
        /// Explicit max embedded texture dimension override for GLTFExporter.
        #[arg(long)]
        max_texture_size: Option<u32>,
        /// Deterministic RNG seed passed to the scene builder.
        #[arg(long, default_value_t = 20080512)]
        seed: u64,
        /// Also emit a standalone browser OrbitControls HTML inspector alongside the `.glb`.
        #[arg(long)]
        inspect_html: bool,
        /// Bypass SHA-256 cache and force rebuild.
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// M8: Render full-res neutral/post Beauty + AOVs + resource/texture/IBL/timing JSON reports for a 3D scene.
    Diagnose {
        /// Path to a `kind: cinema3d` YAML/JSON script (or Timeline containing `scene3d` layers).
        script: PathBuf,
        /// Comma-separated timestamps in seconds (e.g. `0,1.0,2.5`). Omit to sample every shot midpoint.
        #[arg(long, value_delimiter = ',')]
        at: Vec<f32>,
        /// Optional backend override (`raster_pbr` | `pathtrace`).
        #[arg(long, value_enum)]
        backend: Option<CliBackend3d>,
        /// Diagnostic render width in pixels (defaults to script width).
        #[arg(long)]
        width: Option<u32>,
        /// Diagnostic render height in pixels (defaults to script height).
        #[arg(long)]
        height: Option<u32>,
        /// Optional quality preset override (`preview|standard|cinema|reference`).
        #[arg(long, value_enum)]
        quality: Option<CliQuality3d>,
        /// Comma-separated AOVs to capture (`beauty,albedo,normal,roughness,depth`).
        #[arg(long, default_value = "beauty,albedo,normal,roughness,depth")]
        aov: String,
        /// Output directory for `report.json`, `resources.json`, `timings.json`, `frames/`, and `preview_sheet.png`.
        #[arg(long)]
        out: PathBuf,
        /// Optional cache directory for Three.js scene builder artifacts.
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        /// M12: Also run high-SPP neutral PathTrace reference and emit `compare_report.json` + side-by-side `compare_sheet.png`.
        #[arg(long)]
        compare_pathtrace: bool,
        /// M12: SPP override for the PathTrace reference pass when `--compare-pathtrace` is enabled.
        #[arg(long, default_value_t = 48)]
        compare_spp: u32,
        #[arg(long)]
        json: bool,
    },
    /// M9.2: Pre-render inspection of an offline 3D asset catalog (`assets/catalog.yaml`).
    InspectAssets {
        /// Path to `assets/catalog.yaml` (or `.json`).
        catalog: PathBuf,
        /// Target quality budget (`preview|standard|cinema|reference`).
        #[arg(long, value_enum, default_value_t = CliQuality3d::Standard)]
        quality: CliQuality3d,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Serialize)]
struct Render3dInfoReport {
    adapter: vstruc_render3d::GpuAdapterInfo,
    backends: Vec<&'static str>,
    quality_presets: Vec<&'static str>,
    world_presets: Vec<&'static str>,
    procedural_materials: Vec<&'static str>,
    cinema_looks: Vec<&'static str>,
    aovs: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
struct DiagnoseFrameRecord {
    index: usize,
    shot_id: String,
    timestamp_sec: f32,
    clip_progress: f32,
    world_time_sec: f32,
    backend: String,
    quality: String,
    width: u32,
    height: u32,
    files: BTreeMap<String, PathBuf>,
    timing: FrameTimingReport,
}

#[derive(Debug, Clone, Serialize)]
struct DiagnoseMasterReport {
    script: PathBuf,
    out_dir: PathBuf,
    adapter: vstruc_render3d::GpuAdapterInfo,
    requested_aovs: Vec<String>,
    width: u32,
    height: u32,
    frame_count: usize,
    resources_json: PathBuf,
    timings_json: PathBuf,
    preview_sheet: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    compare_report_json: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    compare_sheet: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    parity_metrics: Vec<BackendParityMetric>,
    timing_summary: TimingSummaryStats,
    frames: Vec<DiagnoseFrameRecord>,
    warnings: Vec<String>,
}

pub fn handle_render3d_command(action: Render3dAction) -> Result<()> {
    match action {
        Render3dAction::Info { json } => {
            let adapter = probe_gpu_adapter()?;
            let report = Render3dInfoReport {
                adapter,
                backends: vec!["raster_pbr", "pathtrace"],
                quality_presets: vec!["preview", "standard", "cinema", "reference"],
                world_presets: vec!["harbor_island", "rainy_alley_2008", "studio_showcase"],
                procedural_materials: vec![
                    "wet_asphalt",
                    "weathered_concrete",
                    "red_brick",
                    "brushed_metal",
                    "rusted_iron",
                    "wet_wood",
                    "studio_plaster",
                    "polished_marble",
                    "dark_walnut_wood",
                    "terrazzo_stone",
                    "woven_linen",
                    "packed_snow",
                    "ceramic_mosaic_tile",
                    "painted_cast_iron",
                    "corrugated_metal",
                    "granite_paver",
                    "vinyl_grooves",
                    "tactile_fabric",
                    "cracked_plaster",
                    "brushed_brass",
                ],
                cinema_looks: vec![
                    "neutral",
                    "nordic_winter",
                    "kodak_2383",
                    "fuji_eterna",
                    "blade_runner",
                    "wong_kar_wai",
                    "golden_nostalgia",
                    "moonlit_noir",
                    "dreamy_anime",
                    "eerie_liminal",
                ],
                aovs: vec!["beauty", "albedo", "normal", "roughness", "depth"],
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Chloroform Native 3D Engine (vstruc-render3d)");
                println!(
                    "  GPU Adapter : {} ({})",
                    report.adapter.name, report.adapter.device_type
                );
                println!("  GPU Backend : {}", report.adapter.backend);
                println!(
                    "  Max Texture : {}x{}",
                    report.adapter.max_texture_dimension_2d,
                    report.adapter.max_texture_dimension_2d
                );
                println!("  Renderers   : {}", report.backends.join(", "));
                println!("  Quality     : {}", report.quality_presets.join(", "));
                println!("  Worlds      : {}", report.world_presets.join(", "));
                println!("  Materials   : {}", report.procedural_materials.join(", "));
                println!("  Mood Looks  : {}", report.cinema_looks.join(", "));
                println!("  AOVs        : {}", report.aovs.join(", "));
            }
            Ok(())
        }
        Render3dAction::Bench {
            width,
            height,
            frames,
            quality,
            backend,
            json,
        } => {
            let mut engine = Render3dEngine::new()?;
            let report = engine.benchmark_with_backend(
                width,
                height,
                frames,
                quality.into(),
                backend.into(),
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Native 3D Benchmark (`{}` · backend={})",
                    report.preset, report.backend
                );
                println!(
                    "  GPU Adapter : {} ({})",
                    report.adapter.name, report.adapter.backend
                );
                println!(
                    "  Resolution  : {}x{} ({} frames)",
                    report.width, report.height, report.frames
                );
                println!("  Prepare/IBL : {} ms", report.prepare_ms);
                println!(
                    "  Throughput  : {:.2} ms/frame ({:.1} fps | {:.2}x realtime @ 30fps)",
                    report.avg_ms_per_frame,
                    report.effective_fps,
                    report.effective_fps / 30.0
                );
            }
            Ok(())
        }
        Render3dAction::BuildScene {
            script,
            out,
            catalog,
            texture_quality,
            max_texture_size,
            seed,
            inspect_html,
            force,
            json,
        } => {
            let default_out = script
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(".chl-cache/scenes");
            let out_dir = out.unwrap_or(default_out);
            let opts = BuildSceneOptions {
                seed,
                inspect_html,
                force_rebuild: force,
                catalog_path: catalog,
                texture_quality: texture_quality.as_str().to_string(),
                max_texture_size,
            };
            let res = build_three_scene_with_options(&script, &out_dir, &opts)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "Three.js Scene Built ({:?}{})",
                    res.cache_status,
                    if res.cache_hit {
                        "".to_string()
                    } else {
                        format!(", {} ms", res.elapsed_ms)
                    }
                );
                if !res.invalidation_reasons.is_empty() {
                    for r in &res.invalidation_reasons {
                        println!("  Cache Note: {r}");
                    }
                }
                println!("  GLB       : {}", res.glb_path.display());
                println!("  Manifest  : {}", res.manifest_path.display());
                if let Some(hp) = &res.inspect_html_path {
                    println!("  Inspector : {}", hp.display());
                }
                println!(
                    "  Geometry  : {} meshes | {} triangles | {} materials",
                    res.manifest.stats.meshes,
                    res.manifest.stats.triangles,
                    res.manifest.stats.materials
                );
                println!(
                    "  Exports   : {} lights | {} VFX emitters | {} anchors | {} asset deps",
                    res.manifest.lights.len(),
                    res.manifest.vfx.len(),
                    res.manifest.anchors.len(),
                    res.manifest.asset_dependencies.len(),
                );
            }
            Ok(())
        }
        Render3dAction::Diagnose {
            script,
            at,
            backend,
            width,
            height,
            quality,
            aov,
            out,
            cache_dir,
            compare_pathtrace,
            compare_spp,
            json,
        } => handle_diagnose(
            &script,
            &at,
            backend.map(Into::into),
            width,
            height,
            quality.map(Into::into),
            &aov,
            &out,
            cache_dir.as_deref(),
            compare_pathtrace,
            compare_spp,
            json,
        ),
        Render3dAction::InspectAssets {
            catalog,
            quality,
            json,
        } => {
            let report = inspect_asset_catalog(&catalog, quality.into())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "3D Asset Catalog Inspection (`{}` · quality={})",
                    report.catalog_path, report.quality
                );
                println!(
                    "  Summary : {} total | {} ok | {} warning | {} over_budget | {} unsupported | {} missing | {} error",
                    report.summary.total,
                    report.summary.ok,
                    report.summary.warning,
                    report.summary.over_budget,
                    report.summary.unsupported,
                    report.summary.missing,
                    report.summary.error
                );
                for item in &report.items {
                    println!(
                        "  [{:?}] {} ({:?}, quality={}, hero={}, license={})",
                        item.status, item.id, item.kind, item.quality, item.hero, item.license
                    );
                    for msg in &item.messages {
                        println!("      - {msg}");
                    }
                }
            }
            if report.has_failures {
                bail!(
                    "Asset inspection failed: {} error(s), {} missing file(s)",
                    report.summary.error,
                    report.summary.missing
                );
            }
            Ok(())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_diagnose(
    script_path: &Path,
    at_raw: &[f32],
    backend_override: Option<Render3dBackendKind>,
    width_override: Option<u32>,
    height_override: Option<u32>,
    quality_override: Option<Quality3dPreset>,
    aov_csv: &str,
    out_dir: &Path,
    cache_dir_override: Option<&Path>,
    compare_pathtrace: bool,
    compare_spp: u32,
    json: bool,
) -> Result<()> {
    let aovs = parse_aov_list(aov_csv)?;
    let diag_req = FrameDiagnosticRequest::from_aovs(aovs.clone());

    let abs_script = if script_path.is_absolute() {
        script_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(script_path)
    };
    if !abs_script.exists() {
        bail!("3D scene script not found: {}", abs_script.display());
    }
    let base_dir = abs_script.parent().unwrap_or_else(|| Path::new("."));
    let cache_dir = cache_dir_override
        .map(PathBuf::from)
        .unwrap_or_else(|| base_dir.join(".vstruc-cache"));
    let (mut timeline, loaded_base_dir) =
        crate::load_timeline(&abs_script, Some(&cache_dir), false, false, None)?;
    let base_dir = loaded_base_dir.as_path();
    for clip in &mut timeline.clips {
        for layer in &mut clip.layers {
            if let Layer::Scene3d { scene, .. } = layer {
                if let Some(q) = quality_override {
                    scene.quality = q;
                }
                if let Some(backend) = backend_override {
                    scene.backend = backend;
                }
            }
        }
    }

    let resolved = resolve_timeline(timeline, &HashMap::new());
    let render_w = width_override.unwrap_or(resolved.timeline.spec.width);
    let render_h = height_override.unwrap_or(resolved.timeline.spec.height);

    // Build sorted, deduplicated sample timestamps (default: midpoint of every 3D shot)
    let timestamps = if at_raw.is_empty() {
        let mut mids = Vec::new();
        for rc in &resolved.clips {
            let has_3d = rc
                .clip
                .layers
                .iter()
                .any(|l| matches!(l, Layer::Scene3d { .. }));
            if has_3d {
                mids.push(rc.start_sec + rc.duration_sec * 0.5);
            }
        }
        if mids.is_empty() {
            bail!(
                "No Layer::Scene3d found in {} — diagnose requires a 3D scene script",
                abs_script.display()
            );
        }
        normalize_diagnostic_timestamps(&mids)
    } else {
        normalize_diagnostic_timestamps(at_raw)
    };

    let frames_dir = out_dir.join("frames");
    std::fs::create_dir_all(&frames_dir)?;

    let mut engine = Render3dEngine::new()?;
    let scene_stem = abs_script
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("scene")
        .to_string();

    let mut resource_reports: Vec<SceneResourceReport> = Vec::new();
    let mut timing_reports: Vec<FrameTimingReport> = Vec::new();
    let mut frame_records: Vec<DiagnoseFrameRecord> = Vec::new();
    let mut sheet_tiles: Vec<PreviewFrame> = Vec::new();
    let mut compare_tiles: Vec<PreviewFrame> = Vec::new();
    let mut parity_metrics: Vec<BackendParityMetric> = Vec::new();
    let mut all_warnings: Vec<String> = Vec::new();
    let mut cached_clip: Option<(String, vstruc_render3d::PreparedScene)> = None;

    for (sample_idx, &ts) in timestamps.iter().enumerate() {
        // Locate matching clip at timestamp `ts`
        let rc = resolved
            .clips
            .iter()
            .find(|c| ts >= c.start_sec && ts < (c.start_sec + c.duration_sec))
            .or_else(|| resolved.clips.last())
            .ok_or_else(|| anyhow::anyhow!("Timeline contains no clips"))?;

        let mut scene_spec = rc
            .clip
            .layers
            .iter()
            .find_map(|l| match l {
                Layer::Scene3d { scene, .. } => Some(scene.clone()),
                _ => None,
            })
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Clip '{}' at t={ts:.2}s does not contain a Layer::Scene3d",
                    rc.clip.id
                )
            })?;

        if let Some(b) = backend_override {
            scene_spec.backend = b;
        }
        if let Some(q) = quality_override {
            scene_spec.quality = q;
        }

        let local_t = (ts - rc.start_sec).clamp(0.0, rc.duration_sec);
        let progress = if rc.duration_sec > 1e-4 {
            (local_t / rc.duration_sec).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let world_time = scene_spec.time_offset_sec + local_t;

        let clip_changed = cached_clip
            .as_ref()
            .map(|(id, _)| id != &rc.clip.id)
            .unwrap_or(true);
        if clip_changed {
            engine.reset_pathtrace_history();
            let prep = engine.prepare_scene(&scene_spec, base_dir)?;
            let res_rep = prep.resource_report(&scene_stem, Some(rc.clip.id.clone()));
            for w in &res_rep.warnings {
                all_warnings.push(format!("[{}] {w}", rc.clip.id));
            }
            resource_reports.push(res_rep);
            cached_clip = Some((rc.clip.id.clone(), prep));
        }
        let prepared = &cached_clip.as_ref().unwrap().1;

        let diag_out = engine.render_frame_diagnosed(
            &prepared,
            FrameRenderRequest {
                width: render_w,
                height: render_h,
                progress,
                time_sec: world_time,
                quality_override: Some(scene_spec.quality),
            },
            &diag_req,
        )?;

        let ms_tag = (ts * 1000.0).round() as u32;
        let prefix = format!("{sample_idx:02}_{ms_tag:04}");
        let mut files = BTreeMap::new();

        let mut save_and_tile = |key: &str, rgba: Vec<u8>| -> Result<()> {
            let png_path = frames_dir.join(format!("{prefix}_{key}.png"));
            let pf = PreviewFrame {
                clip_idx: sample_idx,
                clip_id: format!("{} · {key}", rc.clip.id),
                global_frame: sample_idx as u32,
                local_frame: 0,
                timestamp_sec: ts,
                clip_start_sec: rc.start_sec,
                clip_end_sec: rc.start_sec + rc.duration_sec,
                clip_duration_sec: rc.duration_sec,
                width: render_w,
                height: render_h,
                rgba,
            };
            save_preview_frame_png(&pf, &png_path)?;
            files.insert(key.to_string(), png_path);
            sheet_tiles.push(pf);
            Ok(())
        };

        let mut primary_neutral_rgba: Option<Vec<u8>> = None;
        if let Some(rgba) = diag_out.beauty_neutral {
            if compare_pathtrace {
                primary_neutral_rgba = Some(rgba.clone());
            }
            save_and_tile("beauty_neutral", rgba)?;
        }
        if let Some(rgba) = diag_out.beauty_post {
            save_and_tile("beauty_post", rgba)?;
        }
        for (kind, rgba) in diag_out.aovs {
            save_and_tile(kind.as_str(), rgba)?;
        }

        // M12 §8.4: Optional neutral RasterPbr vs high-SPP PathTrace physical reference comparison
        if compare_pathtrace {
            let mut raster_neutral = primary_neutral_rgba;
            if scene_spec.backend != Render3dBackendKind::RasterPbr || raster_neutral.is_none() {
                let mut r_spec = scene_spec.clone();
                r_spec.backend = Render3dBackendKind::RasterPbr;
                let r_prep = engine.prepare_scene(&r_spec, base_dir)?;
                let r_out = engine.render_frame_diagnosed(
                    &r_prep,
                    FrameRenderRequest {
                        width: render_w,
                        height: render_h,
                        progress,
                        time_sec: world_time,
                        quality_override: Some(r_spec.quality),
                    },
                    &FrameDiagnosticRequest {
                        aovs: vec![AovKind::Beauty],
                        include_neutral_beauty: true,
                        include_post_beauty: false,
                    },
                )?;
                raster_neutral = r_out.beauty_neutral;
            }
            let mut pt_spec = scene_spec.clone();
            pt_spec.backend = Render3dBackendKind::PathTrace;
            pt_spec.pathtrace.spp = Some(compare_spp.clamp(8, 256));
            let pt_prep = engine.prepare_scene(&pt_spec, base_dir)?;
            let pt_out = engine.render_frame_diagnosed(
                &pt_prep,
                FrameRenderRequest {
                    width: render_w,
                    height: render_h,
                    progress,
                    time_sec: world_time,
                    quality_override: Some(pt_spec.quality),
                },
                &FrameDiagnosticRequest {
                    aovs: vec![AovKind::Beauty],
                    include_neutral_beauty: true,
                    include_post_beauty: false,
                },
            )?;
            if let (Some(r_rgba), Some(pt_rgba)) = (raster_neutral, pt_out.beauty_neutral) {
                let metric = compute_rgba_parity_metric(
                    &rc.clip.id,
                    ts,
                    render_w,
                    render_h,
                    compare_spp.clamp(8, 256),
                    &r_rgba,
                    &pt_rgba,
                );
                let r_png = frames_dir.join(format!("{prefix}_compare_raster.png"));
                let p_png = frames_dir.join(format!("{prefix}_compare_pathtrace.png"));
                let r_pf = PreviewFrame {
                    clip_idx: sample_idx,
                    clip_id: format!("{} · Raster Neutral", rc.clip.id),
                    global_frame: sample_idx as u32,
                    local_frame: 0,
                    timestamp_sec: ts,
                    clip_start_sec: rc.start_sec,
                    clip_end_sec: rc.start_sec + rc.duration_sec,
                    clip_duration_sec: rc.duration_sec,
                    width: render_w,
                    height: render_h,
                    rgba: r_rgba,
                };
                let p_pf = PreviewFrame {
                    clip_idx: sample_idx,
                    clip_id: format!(
                        "{} · PathTrace {}spp (RMSE={:.3})",
                        rc.clip.id, metric.pathtrace_spp, metric.rgb_rmse
                    ),
                    global_frame: sample_idx as u32,
                    local_frame: 1,
                    timestamp_sec: ts,
                    clip_start_sec: rc.start_sec,
                    clip_end_sec: rc.start_sec + rc.duration_sec,
                    clip_duration_sec: rc.duration_sec,
                    width: render_w,
                    height: render_h,
                    rgba: pt_rgba,
                };
                save_preview_frame_png(&r_pf, &r_png)?;
                save_preview_frame_png(&p_pf, &p_png)?;
                files.insert("compare_raster".into(), r_png);
                files.insert("compare_pathtrace".into(), p_png);
                compare_tiles.push(r_pf);
                compare_tiles.push(p_pf);
                parity_metrics.push(metric);
            }
        }

        timing_reports.push(diag_out.timing.clone());
        frame_records.push(DiagnoseFrameRecord {
            index: sample_idx,
            shot_id: rc.clip.id.clone(),
            timestamp_sec: ts,
            clip_progress: progress,
            world_time_sec: world_time,
            backend: match scene_spec.backend {
                Render3dBackendKind::RasterPbr => "raster_pbr".into(),
                Render3dBackendKind::PathTrace => "pathtrace".into(),
            },
            quality: format!("{:?}", scene_spec.quality).to_ascii_lowercase(),
            width: render_w,
            height: render_h,
            files,
            timing: diag_out.timing,
        });
    }

    let resources_json = out_dir.join("resources.json");
    let timings_json = out_dir.join("timings.json");
    let report_json = out_dir.join("report.json");
    let sheet_png = out_dir.join("preview_sheet.png");

    std::fs::write(
        &resources_json,
        serde_json::to_string_pretty(&resource_reports)?,
    )?;
    std::fs::write(
        &timings_json,
        serde_json::to_string_pretty(&timing_reports)?,
    )?;

    let preview_sheet = if !sheet_tiles.is_empty() {
        let cols = (sheet_tiles.len() as u32).clamp(1, 3);
        let tile_w = render_w.min(640);
        build_preview_contact_sheet(
            &sheet_tiles,
            &format!("M8 Diagnose — {scene_stem}"),
            resolved.total_duration_sec,
            resolved.clips.len(),
            cols,
            tile_w,
            None,
            &sheet_png,
        )?;
        Some(sheet_png)
    } else {
        None
    };

    let (compare_report_json, compare_sheet) = if !parity_metrics.is_empty() {
        let cmp_json = out_dir.join("compare_report.json");
        std::fs::write(&cmp_json, serde_json::to_string_pretty(&parity_metrics)?)?;
        let cmp_png = out_dir.join("compare_sheet.png");
        let tile_w = render_w.min(640);
        build_preview_contact_sheet(
            &compare_tiles,
            &format!("M12 Raster vs PathTrace — {scene_stem}"),
            resolved.total_duration_sec,
            resolved.clips.len(),
            2,
            tile_w,
            None,
            &cmp_png,
        )?;
        (Some(cmp_json), Some(cmp_png))
    } else {
        (None, None)
    };

    let timing_summary = summarize_timings(&timing_reports, engine.world_cache_hits());
    let master = DiagnoseMasterReport {
        script: abs_script,
        out_dir: out_dir.to_path_buf(),
        adapter: engine.adapter_info().clone(),
        requested_aovs: aovs.iter().map(|a| a.as_str().to_string()).collect(),
        width: render_w,
        height: render_h,
        frame_count: frame_records.len(),
        resources_json,
        timings_json,
        preview_sheet,
        compare_report_json,
        compare_sheet,
        parity_metrics,
        timing_summary,
        frames: frame_records,
        warnings: all_warnings,
    };
    std::fs::write(&report_json, serde_json::to_string_pretty(&master)?)?;

    if json {
        println!("{}", serde_json::to_string_pretty(&master)?);
    } else {
        println!(
            "M8 3D Diagnostics Complete (`{}` · {}x{} · {} timestamp(s))",
            scene_stem, render_w, render_h, master.frame_count
        );
        println!("  Report    : {}", report_json.display());
        println!("  Resources : {}", master.resources_json.display());
        println!("  Timings   : {}", master.timings_json.display());
        if let Some(sp) = &master.preview_sheet {
            println!("  Sheet     : {}", sp.display());
        }
        println!(
            "  Summary   : mean={:.1}ms p50={:.1}ms p95={:.1}ms cold_prep={:.1}ms peak_rss={:.1}MB cache_hits={} draws={:.1} vis_inst={:.1} culled={:.1}",
            master.timing_summary.frame_mean_ms,
            master.timing_summary.frame_p50_ms,
            master.timing_summary.frame_p95_ms,
            master.timing_summary.cold_prepare_ms,
            master.timing_summary.peak_rss_mb,
            master.timing_summary.world_cache_hits,
            master.timing_summary.avg_draw_calls,
            master.timing_summary.avg_instances_visible,
            master.timing_summary.avg_culled_total,
        );
        for f in &master.frames {
            println!(
                "  [#{:02} {} @ {:.2}s] backend={} quality={} | prep={:.1}ms submit={:.1}ms gpu_wait={:.1}ms sfx={:.1}ms dn={:.1}ms post={:.1}ms rb={:.1}ms total={:.1}ms",
                f.index,
                f.shot_id,
                f.timestamp_sec,
                f.backend,
                f.quality,
                f.timing.prepare_ms,
                f.timing.render_submit_ms,
                f.timing.gpu_wait_ms,
                f.timing.screen_fx_ms,
                f.timing.denoise_ms,
                f.timing.post_ms,
                f.timing.readback_ms,
                f.timing.total_ms,
            );
        }
        if !master.warnings.is_empty() {
            println!("  Warnings  : {}", master.warnings.len());
            for w in &master.warnings {
                println!("    ! {w}");
            }
        }
    }
    Ok(())
}
