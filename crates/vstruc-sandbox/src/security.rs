use anyhow::{bail, Result};

/// Static security policy validator for agent-authored Python 3D sandbox scripts.
/// Prevents arbitrary shell execution, network I/O, dynamic code execution, and path traversal.
pub fn validate_sandbox_script(source: &str) -> Result<()> {
    let forbidden_patterns: &[(&str, &str)] = &[
        (
            "subprocess",
            "shell/process spawning is prohibited inside 3D sandbox",
        ),
        ("os.system", "os.system is prohibited inside 3D sandbox"),
        ("os.popen", "os.popen is prohibited inside 3D sandbox"),
        ("os.exec", "os.exec* is prohibited inside 3D sandbox"),
        ("os.spawn", "os.spawn* is prohibited inside 3D sandbox"),
        (
            "os.remove",
            "filesystem deletion is prohibited inside 3D sandbox",
        ),
        (
            "os.unlink",
            "filesystem deletion is prohibited inside 3D sandbox",
        ),
        (
            "os.rmdir",
            "filesystem deletion is prohibited inside 3D sandbox",
        ),
        (
            "shutil",
            "shutil filesystem mutations are prohibited inside 3D sandbox",
        ),
        ("socket", "network access is prohibited inside 3D sandbox"),
        ("urllib", "network access is prohibited inside 3D sandbox"),
        (
            "http.client",
            "network access is prohibited inside 3D sandbox",
        ),
        ("requests", "network access is prohibited inside 3D sandbox"),
        ("ftplib", "network access is prohibited inside 3D sandbox"),
        (
            "ctypes",
            "native FFI (ctypes) is prohibited inside 3D sandbox",
        ),
        (
            "importlib",
            "dynamic imports are prohibited inside 3D sandbox",
        ),
        (
            "__import__",
            "dynamic __import__ is prohibited inside 3D sandbox",
        ),
        ("eval(", "eval() is prohibited inside 3D sandbox"),
        ("exec(", "exec() is prohibited inside 3D sandbox"),
        ("compile(", "compile() is prohibited inside 3D sandbox"),
        (
            "pathlib",
            "direct pathlib filesystem access is prohibited; use vstruc_3d helpers",
        ),
        (
            "open(",
            "direct file open() is prohibited; use vstruc_3d.import_glb()",
        ),
    ];

    for (line_no, raw_line) in source.lines().enumerate() {
        let code_part = raw_line.split('#').next().unwrap_or("");
        for &(pat, reason) in forbidden_patterns {
            if code_part.contains(pat) {
                bail!(
                    "Sandbox security violation on line {}: forbidden token '{}' ({})",
                    line_no + 1,
                    pat,
                    reason
                );
            }
        }
    }

    Ok(())
}

/// Validates resolution, frame count, and duration limits to prevent resource exhaustion.
pub fn validate_render_limits(width: u32, height: u32, fps: u32, duration_sec: f32) -> Result<u32> {
    if width < 64 || height < 64 || width > 1920 || height > 1080 {
        bail!(
            "Sandbox resolution {}x{} out of safe bounds [64x64 .. 1920x1080]",
            width,
            height
        );
    }
    if fps == 0 || fps > 60 {
        bail!("Sandbox fps {} out of safe bounds [1..60]", fps);
    }
    if !duration_sec.is_finite() || duration_sec <= 0.0 || duration_sec > 30.0 {
        bail!(
            "Sandbox duration {:.2}s out of safe bounds (0.0 .. 30.0s)",
            duration_sec
        );
    }
    let frames = ((duration_sec * fps as f32).round() as u32).max(1);
    if frames > 900 {
        bail!(
            "Sandbox frame count {} exceeds safe limit (900 frames)",
            frames
        );
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_dangerous_python_calls_in_sandbox() {
        assert!(validate_sandbox_script("import subprocess\nsubprocess.run(['ls'])").is_err());
        assert!(validate_sandbox_script("import os\nos.system('rm -rf /')").is_err());
        assert!(validate_sandbox_script("import urllib.request").is_err());
        assert!(validate_sandbox_script("eval('1+1')").is_err());
        assert!(validate_sandbox_script("open('/etc/passwd').read()").is_err());
    }

    #[test]
    fn allows_clean_3d_scene_script() {
        let safe = r#"
import bpy
import math
import vstruc_3d as v3d

# Comments mentioning subprocess or open( are ignored
def build(cfg):
    v3d.add_wet_asphalt(size=60.0)
    v3d.add_volumetric_streetlamp((0.8, 16.0, 0.0), height=6.5)
"#;
        assert!(validate_sandbox_script(safe).is_ok());
    }
}
