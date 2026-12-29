//! `chl render3d` subcommand: inspect native GPU adapter capabilities & benchmark real-world 3D throughput.

use crate::scene_builder::build_three_scene;
use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use serde::Serialize;
use std::path::PathBuf;
use vstruc_core::{Quality3dPreset, Render3dBackendKind};
use vstruc_render3d::{probe_gpu_adapter, Render3dEngine};

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliBackend3d {
    RasterPbr,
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
}

impl From<CliQuality3d> for Quality3dPreset {
    fn from(q: CliQuality3d) -> Self {
        match q {
            CliQuality3d::Preview => Quality3dPreset::Preview,
            CliQuality3d::Standard => Quality3dPreset::Standard,
            CliQuality3d::Cinema => Quality3dPreset::Cinema,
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
    /// M5: Compile a Three.js `.scene.mjs`/`.scene.ts` builder script into cached `.glb` + `.manifest.json`.
    BuildScene {
        /// Path to the Three.js scene builder script (`.scene.mjs` or `.scene.ts`).
        script: PathBuf,
        /// Output directory for compiled `.glb` and `.manifest.json` (default: `<script_dir>/.chl-cache/scenes`).
        #[arg(long)]
        out: Option<PathBuf>,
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
}

#[derive(Serialize)]
struct Render3dInfoReport {
    adapter: vstruc_render3d::GpuAdapterInfo,
    backends: Vec<&'static str>,
    world_presets: Vec<&'static str>,
    procedural_materials: Vec<&'static str>,
    cinema_looks: Vec<&'static str>,
}

pub fn handle_render3d_command(action: Render3dAction) -> Result<()> {
    match action {
        Render3dAction::Info { json } => {
            let adapter = probe_gpu_adapter()?;
            let report = Render3dInfoReport {
                adapter,
                backends: vec!["raster_pbr", "pathtrace"],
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
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Chloroform Native 3D Engine (vstruc-render3d)");
                println!("  GPU Adapter : {} ({})", report.adapter.name, report.adapter.device_type);
                println!("  GPU Backend : {}", report.adapter.backend);
                println!(
                    "  Max Texture : {}x{}",
                    report.adapter.max_texture_dimension_2d,
                    report.adapter.max_texture_dimension_2d
                );
                println!("  Renderers   : {}", report.backends.join(", "));
                println!("  Worlds      : {}", report.world_presets.join(", "));
                println!("  Materials   : {}", report.procedural_materials.join(", "));
                println!("  Mood Looks  : {}", report.cinema_looks.join(", "));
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
                println!("Native 3D Benchmark (`{}` · backend={})", report.preset, report.backend);
                println!("  GPU Adapter : {} ({})", report.adapter.name, report.adapter.backend);
                println!("  Resolution  : {}x{} ({} frames)", report.width, report.height, report.frames);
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
            seed,
            inspect_html,
            force,
            json,
        } => {
            let default_out = script
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .join(".chl-cache/scenes");
            let out_dir = out.unwrap_or(default_out);
            let res = build_three_scene(&script, &out_dir, seed, inspect_html, force)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "Three.js Scene Built ({})",
                    if res.cache_hit {
                        "SHA-256 cache hit".to_string()
                    } else {
                        format!("{} ms", res.elapsed_ms)
                    }
                );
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
                    "  Exports   : {} lights | {} VFX emitters | {} anchors",
                    res.manifest.lights.len(),
                    res.manifest.vfx.len(),
                    res.manifest.anchors.len()
                );
            }
            Ok(())
        }
    }
}
