use crate::fallback::{render_fallback_mp4, render_fallback_preview_png};
use crate::schema::{
    BlenderInfo, SandboxBackend, SandboxRenderReport, SandboxStatus, Scene3dPreset, Scene3dSpec,
};
use crate::security::{validate_render_limits, validate_sandbox_script};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const EMBEDDED_KITBASH_PY: &str = include_str!("../kitbash/vstruc_3d.py");

/// Discovers a local Blender installation (env override -> PATH -> macOS/Linux/Windows standard paths).
pub fn detect_blender() -> Option<BlenderInfo> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(env_bin) = std::env::var("VSTRUC_BLENDER_BIN") {
        if !env_bin.trim().is_empty() {
            candidates.push(PathBuf::from(env_bin));
        }
    }
    candidates.push(PathBuf::from("blender"));
    if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from(
            "/Applications/Blender.app/Contents/MacOS/Blender",
        ));
    }
    if cfg!(target_os = "linux") {
        candidates.push(PathBuf::from("/usr/bin/blender"));
        candidates.push(PathBuf::from("/snap/bin/blender"));
    }

    for cand in candidates {
        if let Ok(out) = Command::new(&cand).arg("--version").output() {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let version = stdout
                    .lines()
                    .next()
                    .unwrap_or("Blender")
                    .trim()
                    .to_string();
                return Some(BlenderInfo {
                    path: cand,
                    version,
                });
            }
        }
    }
    None
}

/// Reports local 3D sandbox capabilities, active backend, fallback backend, and built-in presets.
pub fn sandbox_status() -> SandboxStatus {
    let blender = detect_blender();
    let active = if blender.is_some() {
        "blender".to_string()
    } else {
        "software3d".to_string()
    };
    let presets = Scene3dPreset::ALL
        .iter()
        .filter_map(|p| serde_json::to_value(p).ok()?.as_str().map(String::from))
        .collect();
    SandboxStatus {
        blender_available: blender.is_some(),
        blender,
        active_default_backend: active,
        fallback_backend: "software3d".to_string(),
        presets,
    }
}

/// Renders a single keyframe PNG preview (typically ~1.5s on Metal EEVEE) for rapid Agent visual QA.
pub fn render_scene3d_preview(
    spec: &Scene3dSpec,
    base_dir: &Path,
    cache_dir: &Path,
    frame: u32,
    out_png: &Path,
) -> Result<SandboxRenderReport> {
    let t0 = Instant::now();
    let total_frames =
        validate_render_limits(spec.width, spec.height, spec.fps, spec.duration_sec)?;
    let clamped_frame = frame.clamp(1, total_frames);

    let (use_blender, blender_info) = resolve_backend(spec.backend)?;
    if use_blender {
        let info = blender_info.expect("blender resolved");
        run_blender_job(
            &info.path,
            spec,
            base_dir,
            cache_dir,
            Some(clamped_frame),
            out_png,
        )?;
        Ok(SandboxRenderReport {
            output_path: out_png.to_path_buf(),
            backend_used: format!("blender ({})", info.version),
            cached: false,
            width: spec.width,
            height: spec.height,
            fps: spec.fps,
            frames: 1,
            elapsed_ms: t0.elapsed().as_millis(),
        })
    } else {
        if spec.script.is_some() {
            bail!("Custom Python 3D scripts require Blender; install Blender or use a built-in `preset` for software3d fallback.");
        }
        render_fallback_preview_png(spec, clamped_frame.saturating_sub(1), total_frames, out_png)?;
        Ok(SandboxRenderReport {
            output_path: out_png.to_path_buf(),
            backend_used: "software3d (fallback)".into(),
            cached: false,
            width: spec.width,
            height: spec.height,
            fps: spec.fps,
            frames: 1,
            elapsed_ms: t0.elapsed().as_millis(),
        })
    }
}

/// Renders (or retrieves from SHA-256 cache) a full animated 3D scene MP4 ready for `Layer::Video`.
pub fn render_scene3d_video(
    spec: &Scene3dSpec,
    base_dir: &Path,
    cache_dir: &Path,
    explicit_output: Option<&Path>,
) -> Result<SandboxRenderReport> {
    let t0 = Instant::now();
    let total_frames =
        validate_render_limits(spec.width, spec.height, spec.fps, spec.duration_sec)?;
    let (use_blender, blender_info) = resolve_backend(spec.backend)?;

    let backend_tag = if use_blender {
        format!("blender:{}", blender_info.as_ref().unwrap().version)
    } else {
        "software3d".to_string()
    };

    // Compute deterministic SHA-256 cache key covering spec + custom script source + kitbash version
    let cache_root = cache_dir.join("sandbox");
    std::fs::create_dir_all(&cache_root)?;
    let key = compute_scene3d_hash(spec, base_dir, &backend_tag)?;
    let cached_mp4 = cache_root.join(format!("{key}.mp4"));

    // Keep the lock inode stable: OS releases the lock even after an interrupted render.
    let lock = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(cache_root.join(format!("{key}.lock")))?;
    fs2::FileExt::lock_exclusive(&lock)?;
    let cached = valid_video(&cached_mp4, spec, total_frames)?;
    if !cached {
        let tmp = tempfile::Builder::new()
            .suffix(".mp4")
            .tempfile_in(&cache_root)?;
        if let Some(info) = blender_info {
            run_blender_job(&info.path, spec, base_dir, cache_dir, None, tmp.path())?;
        } else {
            if spec.script.is_some() {
                bail!("Custom Python 3D scripts require Blender; install Blender or use a built-in preset.");
            }
            render_fallback_mp4(spec, total_frames, tmp.path())?;
        }
        if !valid_video(tmp.path(), spec, total_frames)? {
            bail!(
                "Invalid 3D video from {backend_tag}: {}",
                tmp.path().display()
            );
        }
        tmp.persist(&cached_mp4)?;
    }

    let final_out = if let Some(dst) = explicit_output {
        if let Some(p) = dst.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        if dst != cached_mp4 {
            std::fs::copy(&cached_mp4, dst)?;
        }
        dst.to_path_buf()
    } else {
        cached_mp4
    };

    let abs_final = std::fs::canonicalize(&final_out).unwrap_or(final_out);
    Ok(SandboxRenderReport {
        output_path: abs_final,
        backend_used: backend_tag,
        cached,
        width: spec.width,
        height: spec.height,
        fps: spec.fps,
        frames: total_frames,
        elapsed_ms: t0.elapsed().as_millis(),
    })
}

fn valid_video(path: &Path, spec: &Scene3dSpec, frames: u32) -> Result<bool> {
    if !path.is_file() {
        return Ok(false);
    }
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=width,height,duration,nb_read_frames",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .context("Failed executing ffprobe for 3D cache")?;
    if !probe.status.success() || !probe.stderr.is_empty() {
        return Ok(false);
    }
    let json: serde_json::Value = serde_json::from_slice(&probe.stdout)?;
    let v = &json["streams"][0];
    Ok(v["width"] == spec.width
        && v["height"] == spec.height
        && v["nb_read_frames"]
            .as_str()
            .and_then(|s| s.parse::<u32>().ok())
            == Some(frames)
        && v["duration"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .is_some_and(|d| (d * spec.fps as f64 - frames as f64).abs() < 0.5))
}

fn resolve_backend(requested: SandboxBackend) -> Result<(bool, Option<BlenderInfo>)> {
    match requested {
        SandboxBackend::Software3d => Ok((false, None)),
        SandboxBackend::Blender => {
            if let Some(info) = detect_blender() {
                Ok((true, Some(info)))
            } else {
                bail!("Blender backend explicitly requested, but Blender was not found on PATH or /Applications/Blender.app. Use --backend auto or software3d.");
            }
        }
        SandboxBackend::Auto => {
            if let Some(info) = detect_blender() {
                Ok((true, Some(info)))
            } else {
                Ok((false, None))
            }
        }
    }
}

fn run_blender_job(
    blender_bin: &Path,
    spec: &Scene3dSpec,
    base_dir: &Path,
    cache_dir: &Path,
    preview_frame: Option<u32>,
    output_path: &Path,
) -> Result<()> {
    let jobs = cache_dir.join("sandbox/work");
    std::fs::create_dir_all(&jobs)?;
    let job = tempfile::tempdir_in(jobs)?;
    let work_dir = job.path().canonicalize()?;

    // Write embedded kitbash library into isolated work dir
    let kitbash_path = work_dir.join("vstruc_3d.py");
    std::fs::write(&kitbash_path, EMBEDDED_KITBASH_PY)?;

    let abs_script = if let Some(script_rel) = &spec.script {
        let p = if script_rel.is_absolute() {
            script_rel.clone()
        } else {
            base_dir.join(script_rel)
        };
        if !p.exists() {
            bail!("Custom 3D sandbox script not found: {}", p.display());
        }
        let src = std::fs::read_to_string(&p)
            .with_context(|| format!("Failed reading 3D script {}", p.display()))?;
        validate_sandbox_script(&src)?;
        Some(std::fs::canonicalize(&p).unwrap_or(p))
    } else {
        None
    };

    let abs_glb = if let Some(glb_rel) = &spec.glb_model {
        let p = if glb_rel.is_absolute() {
            glb_rel.clone()
        } else {
            base_dir.join(glb_rel)
        };
        if !p.exists() {
            bail!("External 3D GLB/GLTF model not found: {}", p.display());
        }
        Some(std::fs::canonicalize(&p).unwrap_or(p))
    } else {
        None
    };

    let abs_out = if output_path.is_absolute() {
        output_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(output_path)
    };
    if let Some(parent) = abs_out.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let preset_str = serde_json::to_value(spec.preset.unwrap_or(Scene3dPreset::RainyCourtyard))?
        .as_str()
        .unwrap_or("rainy_courtyard")
        .to_string();

    let frames_dir = work_dir.join(format!("frames_{}", std::process::id()));
    if preview_frame.is_none() {
        let _ = std::fs::remove_dir_all(&frames_dir);
        std::fs::create_dir_all(&frames_dir)?;
    }

    let cfg_json = serde_json::json!({
        "preset": preset_str,
        "custom_script": abs_script.as_ref().map(|p| p.to_string_lossy().to_string()),
        "width": spec.width,
        "height": spec.height,
        "fps": spec.fps,
        "duration_sec": spec.duration_sec,
        "seed": spec.seed,
        "samples": spec.samples,
        "fog_density": spec.fog_density,
        "rain_intensity": spec.rain_intensity,
        "lamp_color_start": spec.lamp_color_start,
        "lamp_color_end": spec.lamp_color_end,
        "curtain_open": spec.curtain_open,
        "figure_animate": spec.figure_animate,
        "camera_shake": spec.camera_shake,
        "glb_model": abs_glb.as_ref().map(|p| p.to_string_lossy().to_string()),
        "preview_frame": preview_frame,
        "frames_dir": frames_dir.to_string_lossy().to_string(),
        "output_path": abs_out.to_string_lossy().to_string(),
    });

    let cfg_path = work_dir.join("job_cfg.json");
    std::fs::write(&cfg_path, serde_json::to_string_pretty(&cfg_json)?)?;

    let mut child = Command::new(blender_bin)
        .current_dir(&work_dir)
        .args([
            "--background",
            "--factory-startup",
            "--python-exit-code",
            "1",
            "--python",
        ])
        .arg(&kitbash_path)
        .arg("--")
        .arg(&cfg_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| {
            format!(
                "Failed spawning Blender sandbox at {}",
                blender_bin.display()
            )
        })?;

    // Wait with hard timeout guard
    let timeout = Duration::from_secs(spec.timeout_sec.clamp(10, 600));
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let output = child.wait_with_output()?;
            if !status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stdout = String::from_utf8_lossy(&output.stdout);
                let tail_err: String = stderr
                    .lines()
                    .rev()
                    .take(12)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n");
                let tail_out: String = stdout
                    .lines()
                    .rev()
                    .take(12)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n");
                bail!(
                    "Blender 3D sandbox exited with {}:\nSTDERR:\n{}\nSTDOUT:\n{}",
                    status,
                    tail_err,
                    tail_out
                );
            }
            break;
        }
        if started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Blender 3D sandbox timed out after {}s", timeout.as_secs());
        }
        std::thread::sleep(Duration::from_millis(80));
    }

    if preview_frame.is_none() {
        let pattern = frames_dir.join("frame_%04d.jpg");
        let status = Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-framerate",
                &spec.fps.max(1).to_string(),
                "-start_number",
                "1",
                "-i",
            ])
            .arg(&pattern)
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ])
            .arg(&abs_out)
            .status()
            .context("Failed executing ffmpeg to encode Blender 3D frame sequence")?;
        let _ = std::fs::remove_dir_all(&frames_dir);
        if !status.success() {
            bail!(
                "FFmpeg failed encoding Blender 3D frames into {}",
                abs_out.display()
            );
        }
    }

    if !abs_out.exists() {
        bail!(
            "Blender 3D sandbox completed but output file was not created: {}",
            abs_out.display()
        );
    }
    Ok(())
}

fn compute_scene3d_hash(spec: &Scene3dSpec, base_dir: &Path, backend_tag: &str) -> Result<String> {
    let mut hasher = Sha256::new();
    hasher.update(backend_tag.as_bytes());
    hasher.update(b"|kitbash-v1|");
    hasher.update(EMBEDDED_KITBASH_PY.as_bytes());
    hasher.update(b"|");
    hasher.update(serde_json::to_vec(spec)?);
    if let Some(script_rel) = &spec.script {
        let p = if script_rel.is_absolute() {
            script_rel.clone()
        } else {
            base_dir.join(script_rel)
        };
        if p.exists() {
            hasher.update(std::fs::read(&p)?);
        }
    }
    if let Some(glb_rel) = &spec.glb_model {
        let p = if glb_rel.is_absolute() {
            glb_rel.clone()
        } else {
            base_dir.join(glb_rel)
        };
        if let Ok(meta) = std::fs::metadata(&p) {
            hasher.update(meta.len().to_le_bytes());
        }
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software3d_fallback_renders_preview_png_cleanly() {
        let spec = Scene3dSpec {
            preset: Some(Scene3dPreset::RainyCourtyard),
            backend: SandboxBackend::Software3d,
            width: 320,
            height: 180,
            fps: 15,
            duration_sec: 1.0,
            ..Default::default()
        };
        let tmp_dir = std::env::temp_dir().join("vstruc_sandbox_test");
        let out_png = tmp_dir.join("preview.png");
        let report = render_scene3d_preview(&spec, Path::new("."), &tmp_dir, 8, &out_png).unwrap();
        assert!(out_png.exists());
        assert_eq!(report.width, 320);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}

#[test]
fn corrupt_cache_is_rebuilt_once_under_contention() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let spec = Scene3dSpec {
        preset: Some(Scene3dPreset::RainyCourtyard),
        backend: SandboxBackend::Software3d,
        width: 160,
        height: 90,
        fps: 8,
        duration_sec: 0.5,
        ..Default::default()
    };
    let render = || render_scene3d_video(&spec, root, root, None).unwrap();
    let initial = render();
    assert!(!initial.cached);
    std::fs::write(&initial.output_path, vec![1; 4096]).unwrap();
    let orphan = initial.output_path.with_extension("interrupted.mp4");
    std::fs::write(&orphan, b"partial").unwrap();
    std::thread::scope(|scope| {
        let other = scope.spawn(render);
        let current = render();
        assert_ne!(other.join().unwrap().cached, current.cached);
    });
    assert!(render().cached);
    assert_eq!(std::fs::read(orphan).unwrap(), b"partial");
}
