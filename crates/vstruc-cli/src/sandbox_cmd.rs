use anyhow::{Context, Result};
use clap::{Subcommand, ValueEnum};
use std::path::{Path, PathBuf};
use vstruc_sandbox::{
    render_scene3d_preview, render_scene3d_video, sandbox_status, SandboxBackend, Scene3dPreset,
    Scene3dSpec,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum CliSandboxBackend {
    Auto,
    Blender,
    Software3d,
}

impl From<CliSandboxBackend> for SandboxBackend {
    fn from(v: CliSandboxBackend) -> Self {
        match v {
            CliSandboxBackend::Auto => SandboxBackend::Auto,
            CliSandboxBackend::Blender => SandboxBackend::Blender,
            CliSandboxBackend::Software3d => SandboxBackend::Software3d,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum SandboxAction {
    /// Check local 3D sandbox backend status (Blender Metal/EEVEE availability & fallback).
    Status {
        #[arg(long)]
        json: bool,
    },
    /// List all built-in 3D PBR scene presets and `vstruc_3d` sandbox modeling APIs.
    Presets {
        #[arg(long)]
        json: bool,
    },
    /// Render a single 3D keyframe PNG preview (~1.5s) for rapid AI agent visual QA.
    Preview {
        /// Optional Scene3dSpec YAML/JSON or sandboxed Python script (.py). Omit to use `--preset`.
        input: Option<PathBuf>,
        /// Built-in 3D preset (rainy_courtyard | dark_corridor | bedroom_window | subway_platform).
        #[arg(long)]
        preset: Option<String>,
        /// Output preview PNG path.
        #[arg(short, long)]
        output: PathBuf,
        /// Frame number to preview (1-based).
        #[arg(long, default_value_t = 90)]
        frame: u32,
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 720)]
        height: u32,
        #[arg(long, default_value_t = 30)]
        fps: u32,
        #[arg(long, default_value_t = 5.0)]
        duration: f32,
        #[arg(long, default_value_t = 16)]
        samples: u32,
        #[arg(long, value_enum, default_value_t = CliSandboxBackend::Auto)]
        backend: CliSandboxBackend,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Render a full animated 3D scene MP4 (cached via SHA-256) ready to import into `vstruc`.
    Render {
        /// Optional Scene3dSpec YAML/JSON or sandboxed Python script (.py). Omit to use `--preset`.
        input: Option<PathBuf>,
        /// Built-in 3D preset (rainy_courtyard | dark_corridor | bedroom_window | subway_platform).
        #[arg(long)]
        preset: Option<String>,
        /// Output MP4 path.
        #[arg(short, long)]
        output: PathBuf,
        /// Fast draft resolution (640x360 @ 15fps, 8 samples).
        #[arg(long)]
        draft: bool,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long)]
        fps: Option<u32>,
        #[arg(long)]
        duration: Option<f32>,
        #[arg(long)]
        samples: Option<u32>,
        #[arg(long, value_enum, default_value_t = CliSandboxBackend::Auto)]
        backend: CliSandboxBackend,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
}

pub fn handle_sandbox_command(action: SandboxAction) -> Result<()> {
    match action {
        SandboxAction::Status { json } => {
            let st = sandbox_status();
            if json {
                println!("{}", serde_json::to_string_pretty(&st)?);
            } else {
                println!("3D Modeling Sandbox Status:");
                println!("  Active backend  : {}", st.active_default_backend);
                println!("  Fallback backend: {}", st.fallback_backend);
                if let Some(b) = &st.blender {
                    println!("  Blender binary  : {} ({})", b.path.display(), b.version);
                } else {
                    println!("  Blender binary  : not installed (auto-fallback to software3d active)");
                }
                println!("  Built-in presets: {}", st.presets.join(", "));
            }
            Ok(())
        }
        SandboxAction::Presets { json } => {
            let payload = serde_json::json!({
                "presets": [
                    { "id": "rainy_courtyard", "desc": "6th-floor bedroom curtains parting -> wet asphalt courtyard + blood-red volumetric streetlamp + red raincoat figure" },
                    { "id": "dark_corridor", "desc": "Flickering fluorescent Chinese residential unit corridor + red entrance backlight + approaching dark figure" },
                    { "id": "bedroom_window", "desc": "Dark bedroom window frame looking out into stormy midnight residential courtyard" },
                    { "id": "subway_platform", "desc": "Empty underground subway platform with wet tiles, safety line, tracks & distant figure" }
                ],
                "vstruc_3d_python_api": [
                    "setup_scene(width, height, fps, frames, samples, fog_density, ambient_color)",
                    "add_wet_asphalt(size, z)",
                    "add_apartment_block(name, center_xy, width, depth, floors, cols, facing_angle, seed, crimson_window)",
                    "add_volumetric_streetlamp(pos, height, color_start, color_end, frames, flicker)",
                    "add_humanoid_figure(name, pos, coat_color, walk_to, tilt_head_frame, frames)",
                    "add_curtain_window(cam_pos, open_curtains, frames)",
                    "add_rain_system(center, span, count, frames, seed)",
                    "import_glb(path, location, rotation, scale)",
                    "set_camera_track(keyframes, lens, shake, dof_distance)"
                ]
            });
            if json {
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                println!("Built-in 3D PBR Scene Presets:");
                for p in payload["presets"].as_array().unwrap() {
                    println!("  - {:<16} {}", p["id"].as_str().unwrap(), p["desc"].as_str().unwrap());
                }
                println!("\nSandboxed `vstruc_3d` Python Modeling API:");
                for fn_sig in payload["vstruc_3d_python_api"].as_array().unwrap() {
                    println!("  - {}", fn_sig.as_str().unwrap());
                }
            }
            Ok(())
        }
        SandboxAction::Preview {
            input,
            preset,
            output,
            frame,
            width,
            height,
            fps,
            duration,
            samples,
            backend,
            cache_dir,
            json,
        } => {
            let (mut spec, base_dir) = load_scene3d_spec(input.as_deref(), preset.as_deref())?;
            spec.width = width;
            spec.height = height;
            spec.fps = fps;
            spec.duration_sec = duration;
            spec.samples = samples;
            spec.backend = backend.into();
            let cache = cache_dir.unwrap_or_else(|| base_dir.join(".vstruc-cache"));
            let rep = render_scene3d_preview(&spec, &base_dir, &cache, frame, &output)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Rendered 3D preview frame {} -> {} ({}x{}, {} in {} ms)",
                    frame,
                    rep.output_path.display(),
                    rep.width,
                    rep.height,
                    rep.backend_used,
                    rep.elapsed_ms
                );
            }
            Ok(())
        }
        SandboxAction::Render {
            input,
            preset,
            output,
            draft,
            width,
            height,
            fps,
            duration,
            samples,
            backend,
            cache_dir,
            json,
        } => {
            let (mut spec, base_dir) = load_scene3d_spec(input.as_deref(), preset.as_deref())?;
            if draft {
                spec.width = width.unwrap_or(640);
                spec.height = height.unwrap_or(360);
                spec.fps = fps.unwrap_or(15);
                spec.samples = samples.unwrap_or(8);
            } else {
                if let Some(w) = width {
                    spec.width = w;
                }
                if let Some(h) = height {
                    spec.height = h;
                }
                if let Some(f) = fps {
                    spec.fps = f;
                }
                if let Some(s) = samples {
                    spec.samples = s;
                }
            }
            if let Some(d) = duration {
                spec.duration_sec = d;
            }
            spec.backend = backend.into();
            let cache = cache_dir.unwrap_or_else(|| base_dir.join(".vstruc-cache"));
            let rep = render_scene3d_video(&spec, &base_dir, &cache, Some(&output))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!(
                    "Rendered 3D video -> {} ({}x{} @ {}fps, {} frames, {}, cached={}, {} ms)",
                    rep.output_path.display(),
                    rep.width,
                    rep.height,
                    rep.fps,
                    rep.frames,
                    rep.backend_used,
                    rep.cached,
                    rep.elapsed_ms
                );
            }
            Ok(())
        }
    }
}

fn load_scene3d_spec(input: Option<&Path>, preset: Option<&str>) -> Result<(Scene3dSpec, PathBuf)> {
    let parsed_preset = if let Some(p) = preset {
        Some(
            serde_json::from_value::<Scene3dPreset>(serde_json::Value::String(
                p.trim().to_ascii_lowercase().replace('-', "_"),
            ))
            .with_context(|| format!("Unknown 3D preset '{p}'. Run `vstruc sandbox presets`."))?,
        )
    } else {
        None
    };

    if let Some(path) = input {
        let base_dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "py" {
            let mut spec = Scene3dSpec::default();
            spec.preset = None;
            spec.script = Some(path.to_path_buf());
            return Ok((spec, base_dir));
        }
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("Failed reading 3D scene spec {}", path.display()))?;
        let mut spec: Scene3dSpec = if ext == "json" {
            serde_json::from_str(&raw)?
        } else {
            serde_yaml::from_str(&raw)?
        };
        if let Some(pr) = parsed_preset {
            spec.preset = Some(pr);
        }
        Ok((spec, base_dir))
    } else {
        let mut spec = Scene3dSpec::default();
        if let Some(pr) = parsed_preset {
            spec.preset = Some(pr);
        }
        Ok((spec, PathBuf::from(".")))
    }
}
