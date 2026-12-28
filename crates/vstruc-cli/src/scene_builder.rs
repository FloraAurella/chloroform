//! Milestone 5: Three.js Scene Builder Runner & SHA-256 Cache (`packages/chl-three`).
//! Compiles `.scene.mjs` / `.scene.ts` procedural Three.js scripts into cached `.glb` + `.manifest.json`.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use vstruc_core::{Light3dSpec, Object3dSpec, SceneVfx3dSpec};
use vstruc_pack_cinema3d::Cinema3dScript;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneBuilderStats {
    pub meshes: usize,
    pub triangles: usize,
    pub materials: usize,
    #[serde(rename = "boundsMin")]
    pub bounds_min: [f32; 3],
    #[serde(rename = "boundsMax")]
    pub bounds_max: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneBuilderManifest {
    pub version: u32,
    pub source: PathBuf,
    pub glb: PathBuf,
    pub stats: SceneBuilderStats,
    #[serde(default)]
    pub lights: Vec<Light3dSpec>,
    #[serde(default)]
    pub vfx: Vec<SceneVfx3dSpec>,
    #[serde(default)]
    pub anchors: BTreeMap<String, [f32; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSceneResult {
    pub glb_path: PathBuf,
    pub manifest_path: PathBuf,
    pub inspect_html_path: Option<PathBuf>,
    pub cache_hit: bool,
    pub elapsed_ms: u64,
    pub manifest: SceneBuilderManifest,
}

fn find_chl_three_root(hint_dir: &Path) -> Result<PathBuf> {
    if let Ok(env_dir) = std::env::var("CHL_THREE_DIR") {
        let p = PathBuf::from(env_dir);
        if p.join("bin/build-scene.mjs").exists() {
            return Ok(p);
        }
    }
    let mut roots: Vec<PathBuf> = vec![hint_dir.to_path_buf()];
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            roots.push(p.to_path_buf());
        }
    }
    for start in roots {
        let mut cur = Some(start.as_path());
        while let Some(dir) = cur {
            let candidate = dir.join("packages/chl-three");
            if candidate.join("bin/build-scene.mjs").exists() {
                return Ok(candidate);
            }
            cur = dir.parent();
        }
    }
    bail!(
        "Could not locate `packages/chl-three/bin/build-scene.mjs`. Run from the Chloroform workspace or set CHL_THREE_DIR."
    )
}

fn find_js_runtime() -> Result<String> {
    for bin in ["bun", "node"] {
        if let Ok(status) = Command::new(bin).arg("--version").output() {
            if status.status.success() {
                return Ok(bin.to_string());
            }
        }
    }
    bail!("Three.js scene builder requires `bun` or `node` installed on PATH.")
}

fn compute_builder_hash(script_path: &Path, sdk_root: &Path, seed: u64) -> Result<String> {
    let mut hasher = Sha256::new();
    hasher.update(seed.to_le_bytes());
    let script_bytes = std::fs::read(script_path)
        .with_context(|| format!("Failed reading scene builder script {}", script_path.display()))?;
    hasher.update(&script_bytes);

    // Include SDK core files so SDK improvements automatically invalidate stale cached GLBs
    for rel in [
        "src/index.mjs",
        "src/kit.mjs",
        "src/node_shims.mjs",
        "bin/build-scene.mjs",
    ] {
        let p = sdk_root.join(rel);
        if let Ok(bytes) = std::fs::read(&p) {
            hasher.update(rel.as_bytes());
            hasher.update(&bytes);
        }
    }
    let digest = hasher.finalize();
    Ok(format!("{:x}", digest)[..12].to_string())
}

/// Builds (or retrieves from SHA-256 cache) a Three.js `.scene.mjs`/`.scene.ts` into `.glb` + `.manifest.json`.
pub fn build_three_scene(
    script_path: &Path,
    out_dir: &Path,
    seed: u64,
    inspect_html: bool,
    force_rebuild: bool,
) -> Result<BuildSceneResult> {
    let abs_script = if script_path.is_absolute() {
        script_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(script_path)
    };
    if !abs_script.exists() {
        bail!("Three.js scene builder script not found: {}", abs_script.display());
    }

    let hint_dir = abs_script.parent().unwrap_or(Path::new("."));
    let sdk_root = find_chl_three_root(hint_dir)?;
    let hash12 = compute_builder_hash(&abs_script, &sdk_root, seed)?;

    let stem = abs_script
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("scene")
        .trim_end_matches(".mjs")
        .trim_end_matches(".ts")
        .trim_end_matches(".js")
        .trim_end_matches(".scene");

    std::fs::create_dir_all(out_dir)
        .with_context(|| format!("Failed creating scene cache dir {}", out_dir.display()))?;
    let abs_out_dir = std::fs::canonicalize(out_dir).unwrap_or_else(|_| {
        if out_dir.is_absolute() {
            out_dir.to_path_buf()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(out_dir)
        }
    });
    let glb_path = abs_out_dir.join(format!("{stem}-{hash12}.glb"));
    let manifest_path = abs_out_dir.join(format!("{stem}-{hash12}.manifest.json"));
    let html_path = if inspect_html {
        Some(abs_out_dir.join(format!("{stem}-{hash12}.inspect.html")))
    } else {
        None
    };

    let html_ready = html_path.as_ref().is_none_or(|p| p.exists());
    if !force_rebuild && glb_path.exists() && manifest_path.exists() && html_ready {
        let raw = std::fs::read_to_string(&manifest_path)?;
        let manifest: SceneBuilderManifest = serde_json::from_str(&raw)?;
        return Ok(BuildSceneResult {
            glb_path,
            manifest_path,
            inspect_html_path: html_path,
            cache_hit: true,
            elapsed_ms: 0,
            manifest,
        });
    }

    let runtime = find_js_runtime()?;
    let runner = sdk_root.join("bin/build-scene.mjs");
    let t0 = std::time::Instant::now();

    let mut cmd = Command::new(&runtime);
    cmd.arg(&runner)
        .arg(&abs_script)
        .arg("--out-glb")
        .arg(&glb_path)
        .arg("--out-manifest")
        .arg(&manifest_path)
        .arg("--seed")
        .arg(seed.to_string());
    if let Some(hp) = &html_path {
        cmd.arg("--inspect-html").arg(hp);
    }
    // Ensure `packages/chl-three/node_modules` resolves seamlessly regardless of script location
    let node_path = sdk_root.join("node_modules");
    cmd.env("NODE_PATH", &node_path);

    let output = cmd
        .output()
        .with_context(|| format!("Failed launching `{runtime}` to build Three.js scene"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        bail!(
            "Three.js scene builder failed for {}:\n{}\n{}",
            abs_script.display(),
            stderr.trim(),
            stdout.trim()
        );
    }

    let raw = std::fs::read_to_string(&manifest_path)
        .with_context(|| format!("Missing manifest after build: {}", manifest_path.display()))?;
    let manifest: SceneBuilderManifest = serde_json::from_str(&raw)?;

    Ok(BuildSceneResult {
        glb_path,
        manifest_path,
        inspect_html_path: html_path,
        cache_hit: false,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        manifest,
    })
}

/// Resolves all `worlds.<id>.builder` entries in a `Cinema3dScript` before timeline compilation,
/// compiling Three.js scenes to cached `.glb` and merging manifest lights & VFX cleanly.
pub fn resolve_cinema3d_builders(
    script: &mut Cinema3dScript,
    base_dir: &Path,
    cache_dir: &Path,
) -> Result<()> {
    let scenes_cache = cache_dir.join("scenes");
    for (world_id, world) in script.worlds.iter_mut() {
        let Some(builder_rel) = world.builder.clone() else {
            continue;
        };
        let resolved_builder = if builder_rel.is_absolute() {
            builder_rel
        } else {
            base_dir.join(&builder_rel)
        };
        let built = build_three_scene(&resolved_builder, &scenes_cache, script.seed, false, false)
            .with_context(|| {
                format!(
                    "Failed building Three.js world '{}' from {}",
                    world_id,
                    resolved_builder.display()
                )
            })?;

        // Prepend compiled .glb geometry into world.objects
        let gltf_obj = Object3dSpec::Gltf {
            path: built.glb_path.clone(),
            pos: [0.0, 0.0, 0.0],
            rot_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            keyframes: Vec::new(),
            animation: None,
            blendshapes: Vec::new(),
            material_overrides: BTreeMap::new(),
            cast_shadow: true,
        };
        world.objects.insert(0, gltf_obj);

        // Merge manifest lights & VFX before YAML-declared lights/VFX so both compose cleanly
        if !built.manifest.lights.is_empty() {
            let mut merged_lights = built.manifest.lights;
            merged_lights.extend(world.lights.drain(..));
            world.lights = merged_lights;
        }
        if !built.manifest.vfx.is_empty() {
            let mut merged_vfx = built.manifest.vfx;
            merged_vfx.extend(world.vfx.drain(..));
            world.vfx = merged_vfx;
        }
    }
    Ok(())
}
