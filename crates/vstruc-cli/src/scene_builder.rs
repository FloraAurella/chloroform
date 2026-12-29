//! Milestone 5 & 9: Three.js Scene Builder Runner & Dependency-Aware SHA-256 Cache (`packages/chl-three`).
//! Compiles `.scene.mjs` / `.scene.ts` procedural Three.js scripts into cached `.glb` + `.manifest.json`,
//! tracking external catalog models, PBR textures, and HDRIs for deterministic cache invalidation.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use vstruc_core::{
    sha256_file_hex, Camera3dSpec, Environment3dSpec, Light3dSpec, Object3dSpec, Quality3dPreset,
    SceneVfx3dSpec,
};
use vstruc_pack_cinema3d::{Cinema3dScript, Cinema3dWorld};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedTextureStat {
    pub material: String,
    pub slot: String,
    #[serde(rename = "sourceWidth")]
    pub source_width: u32,
    #[serde(rename = "sourceHeight")]
    pub source_height: u32,
    #[serde(rename = "exportedWidth")]
    pub exported_width: u32,
    #[serde(rename = "exportedHeight")]
    pub exported_height: u32,
    #[serde(rename = "maxTextureSize")]
    pub max_texture_size: u32,
    pub scaled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneBuilderStats {
    pub meshes: usize,
    pub triangles: usize,
    pub materials: usize,
    #[serde(rename = "boundsMin")]
    pub bounds_min: [f32; 3],
    #[serde(rename = "boundsMax")]
    pub bounds_max: [f32; 3],
    #[serde(default)]
    pub textures: Vec<ExportedTextureStat>,
}

/// M9.3: External asset dependency recorded in `.manifest.json` for cache validation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetDependencyRecord {
    pub id: String,
    pub kind: String,
    pub path: PathBuf,
    pub sha256: String,
    #[serde(default)]
    pub source_width: Option<u32>,
    #[serde(default)]
    pub source_height: Option<u32>,
    #[serde(default)]
    pub license: Option<String>,
}

/// M9.5: Recorded GLTFExporter quality options for reproducibility & cache keying.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneExportOptions {
    #[serde(rename = "textureQuality", alias = "texture_quality")]
    pub texture_quality: String,
    #[serde(rename = "maxTextureSize", alias = "max_texture_size")]
    pub max_texture_size: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildCacheStatus {
    Hit,
    RebuiltMissing,
    RebuiltForced,
    RebuiltStale,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneBuilderManifest {
    pub version: u32,
    pub source: PathBuf,
    pub glb: PathBuf,
    pub stats: SceneBuilderStats,
    #[serde(default)]
    pub export_options: Option<SceneExportOptions>,
    #[serde(default)]
    pub asset_dependencies: Vec<AssetDependencyRecord>,
    #[serde(default)]
    pub objects: Vec<Object3dSpec>,
    #[serde(default)]
    pub environment_hdri: Option<PathBuf>,
    #[serde(default)]
    pub lights: Vec<Light3dSpec>,
    #[serde(default)]
    pub vfx: Vec<SceneVfx3dSpec>,
    #[serde(default)]
    pub anchors: BTreeMap<String, [f32; 3]>,
    #[serde(default)]
    pub cameras: BTreeMap<String, Camera3dSpec>,
    #[serde(default)]
    pub film: Option<SceneBuilderFilm>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SceneBuilderFilm {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub backend: Option<vstruc_core::Render3dBackendKind>,
    #[serde(default)]
    pub quality: Option<Quality3dPreset>,
    #[serde(default)]
    pub shots: Vec<SceneBuilderShot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneBuilderShot {
    pub id: String,
    #[serde(default = "default_shot_duration")]
    pub duration: f32,
    #[serde(default)]
    pub camera: Option<Camera3dSpec>,
    #[serde(default, alias = "cameraName")]
    pub camera_name: Option<String>,
    #[serde(flatten)]
    pub options: BTreeMap<String, serde_json::Value>,
}

fn default_shot_duration() -> f32 {
    4.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSceneResult {
    pub glb_path: PathBuf,
    pub manifest_path: PathBuf,
    pub inspect_html_path: Option<PathBuf>,
    pub cache_hit: bool,
    pub cache_status: BuildCacheStatus,
    pub invalidation_reasons: Vec<String>,
    pub elapsed_ms: u64,
    pub manifest: SceneBuilderManifest,
}

#[derive(Debug, Clone)]
pub struct BuildSceneOptions {
    pub seed: u64,
    pub inspect_html: bool,
    pub force_rebuild: bool,
    pub catalog_path: Option<PathBuf>,
    pub texture_quality: String,
    pub max_texture_size: Option<u32>,
}

impl Default for BuildSceneOptions {
    fn default() -> Self {
        Self {
            seed: 20080512,
            inspect_html: false,
            force_rebuild: false,
            catalog_path: None,
            texture_quality: "standard".into(),
            max_texture_size: None,
        }
    }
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

fn discover_default_catalog(hint_dir: &Path) -> Option<PathBuf> {
    let mut cur = Some(hint_dir);
    while let Some(dir) = cur {
        let c = dir.join("assets/catalog.yaml");
        if c.exists() {
            return Some(c);
        }
        cur = dir.parent();
    }
    if let Ok(cwd) = std::env::current_dir() {
        let c = cwd.join("assets/catalog.yaml");
        if c.exists() {
            return Some(c);
        }
    }
    None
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

fn compute_builder_hash(
    script_path: &Path,
    sdk_root: &Path,
    opts: &BuildSceneOptions,
    resolved_catalog: Option<&Path>,
) -> Result<String> {
    let mut hasher = Sha256::new();
    hasher.update(opts.seed.to_le_bytes());
    hasher.update(opts.texture_quality.as_bytes());
    if let Some(mx) = opts.max_texture_size {
        hasher.update(mx.to_le_bytes());
    }
    let script_bytes = std::fs::read(script_path).with_context(|| {
        format!(
            "Failed reading scene builder script {}",
            script_path.display()
        )
    })?;
    hasher.update(&script_bytes);

    if let Some(cat_p) = resolved_catalog {
        if let Ok(cat_bytes) = std::fs::read(cat_p) {
            hasher.update(b"catalog:");
            hasher.update(&cat_bytes);
        }
    }

    // Include SDK core files so SDK improvements automatically invalidate stale cached GLBs
    for rel in [
        "src/index.mjs",
        "src/kit.mjs",
        "src/geometry.mjs",
        "src/arch.mjs",
        "src/terrain.mjs",
        "src/catalog.mjs",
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

/// Validates every recorded external asset dependency in a cached manifest against disk SHA-256.
fn check_manifest_dependencies(manifest: &SceneBuilderManifest) -> Vec<String> {
    let mut reasons = Vec::new();
    for dep in &manifest.asset_dependencies {
        if !dep.path.exists() {
            reasons.push(format!(
                "asset dependency '{}' ({}) is missing at {}",
                dep.id,
                dep.kind,
                dep.path.display()
            ));
            continue;
        }
        match sha256_file_hex(&dep.path) {
            Ok(actual) => {
                if !actual.eq_ignore_ascii_case(&dep.sha256) {
                    reasons.push(format!(
                        "asset dependency '{}' ({}) changed: {} (sha256 {} -> {})",
                        dep.id,
                        dep.kind,
                        dep.path.display(),
                        &dep.sha256[..dep.sha256.len().min(12)],
                        &actual[..actual.len().min(12)],
                    ));
                }
            }
            Err(e) => {
                reasons.push(format!(
                    "failed hashing asset dependency '{}' at {}: {e}",
                    dep.id,
                    dep.path.display()
                ));
            }
        }
    }
    reasons
}

/// Builds (or retrieves from SHA-256 cache) a Three.js `.scene.mjs`/`.scene.ts` into `.glb` + `.manifest.json`.
#[allow(dead_code)]
pub fn build_three_scene(
    script_path: &Path,
    out_dir: &Path,
    seed: u64,
    inspect_html: bool,
    force_rebuild: bool,
) -> Result<BuildSceneResult> {
    build_three_scene_with_options(
        script_path,
        out_dir,
        &BuildSceneOptions {
            seed,
            inspect_html,
            force_rebuild,
            ..Default::default()
        },
    )
}

/// M9.3/M9.5: Extended scene builder with catalog path, texture quality tier, and dependency invalidation reporting.
pub fn build_three_scene_with_options(
    script_path: &Path,
    out_dir: &Path,
    opts: &BuildSceneOptions,
) -> Result<BuildSceneResult> {
    let abs_script = if script_path.is_absolute() {
        script_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(script_path)
    };
    if !abs_script.exists() {
        bail!(
            "Three.js scene builder script not found: {}",
            abs_script.display()
        );
    }

    let hint_dir = abs_script.parent().unwrap_or(Path::new("."));
    let sdk_root = find_chl_three_root(hint_dir)?;
    let resolved_catalog = opts
        .catalog_path
        .clone()
        .or_else(|| discover_default_catalog(hint_dir));
    let hash12 = compute_builder_hash(&abs_script, &sdk_root, opts, resolved_catalog.as_deref())?;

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
    let html_path = if opts.inspect_html {
        Some(abs_out_dir.join(format!("{stem}-{hash12}.inspect.html")))
    } else {
        None
    };

    let mut invalidation_reasons = Vec::new();
    let cache_status: BuildCacheStatus;

    let html_ready = html_path.as_ref().is_none_or(|p| p.exists());
    if opts.force_rebuild {
        cache_status = BuildCacheStatus::RebuiltForced;
        invalidation_reasons.push("forced rebuild (--force)".into());
    } else if glb_path.exists() && manifest_path.exists() && html_ready {
        let raw = std::fs::read_to_string(&manifest_path)?;
        let manifest: SceneBuilderManifest = serde_json::from_str(&raw)?;
        let dep_issues = check_manifest_dependencies(&manifest);
        if dep_issues.is_empty() {
            return Ok(BuildSceneResult {
                glb_path,
                manifest_path,
                inspect_html_path: html_path,
                cache_hit: true,
                cache_status: BuildCacheStatus::Hit,
                invalidation_reasons: Vec::new(),
                elapsed_ms: 0,
                manifest,
            });
        } else {
            cache_status = BuildCacheStatus::RebuiltStale;
            invalidation_reasons = dep_issues;
        }
    } else {
        cache_status = BuildCacheStatus::RebuiltMissing;
        invalidation_reasons.push("no matching cached GLB/manifest for current hash".into());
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
        .arg(opts.seed.to_string())
        .arg("--texture-quality")
        .arg(&opts.texture_quality);
    if let Some(mx) = opts.max_texture_size {
        cmd.arg("--max-texture-size").arg(mx.to_string());
    }
    if let Some(cat) = &resolved_catalog {
        cmd.arg("--catalog").arg(cat);
    }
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
        cache_status,
        invalidation_reasons,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        manifest,
    })
}

fn quality_to_texture_tier(q: Quality3dPreset) -> &'static str {
    match q {
        Quality3dPreset::Preview => "preview",
        Quality3dPreset::Standard => "standard",
        Quality3dPreset::Cinema => "cinema",
        Quality3dPreset::Reference => "reference",
    }
}

/// Resolves all `worlds.<id>.builder` entries in a `Cinema3dScript` before timeline compilation,
/// compiling Three.js scenes to cached `.glb` and merging manifest objects, HDRI, lights & VFX cleanly.
pub fn resolve_cinema3d_builders(
    script: &mut Cinema3dScript,
    base_dir: &Path,
    cache_dir: &Path,
) -> Result<()> {
    let scenes_cache = cache_dir.join("scenes");
    let tex_quality = quality_to_texture_tier(script.quality).to_string();
    let script_catalog = script.asset_catalog.as_ref().map(|p| {
        if p.is_absolute() {
            p.clone()
        } else {
            base_dir.join(p)
        }
    });

    for (world_id, world) in script.worlds.iter_mut() {
        let Some(builder_rel) = world.builder.clone() else {
            continue;
        };
        let resolved_builder = if builder_rel.is_absolute() {
            builder_rel
        } else {
            base_dir.join(&builder_rel)
        };
        let opts = BuildSceneOptions {
            seed: script.seed,
            inspect_html: false,
            force_rebuild: false,
            catalog_path: script_catalog.clone(),
            texture_quality: tex_quality.clone(),
            max_texture_size: None,
        };
        let built = build_three_scene_with_options(&resolved_builder, &scenes_cache, &opts)
            .with_context(|| {
                format!(
                    "Failed building Three.js world '{}' from {}",
                    world_id,
                    resolved_builder.display()
                )
            })?;

        mount_build_result(world, built);
    }
    Ok(())
}

pub fn compile_scene_builder(script_path: &Path, cache_dir: &Path) -> Result<Cinema3dScript> {
    let abs_script = if script_path.is_absolute() {
        script_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(script_path)
    };
    let opts = BuildSceneOptions::default();
    let built = build_three_scene_with_options(&abs_script, &cache_dir.join("scenes"), &opts)
        .with_context(|| format!("Failed building scene script {}", abs_script.display()))?;
    let manifest = built.manifest.clone();
    let film = manifest.film.clone().unwrap_or_default();
    let mut world = Cinema3dWorld::default();
    mount_build_result(&mut world, built);

    let shots = if film.shots.is_empty() {
        let camera = manifest.cameras.get("main").cloned().or_else(|| {
            built_camera_from_bounds(
                &manifest.stats.bounds_min,
                &manifest.stats.bounds_max,
                film.width.unwrap_or(1280),
                film.height.unwrap_or(720),
            )
        }).ok_or_else(|| anyhow::anyhow!(
            "Scene {} has no 'main' camera and no usable GLB bounds for automatic framing; register a camera with ctx.addCamera('main', ...)",
            abs_script.display()))?;
        vec![serde_json::json!({"id":"shot_01", "duration":4.0, "camera":camera})]
    } else {
        let mut ids = std::collections::BTreeSet::new();
        film.shots.iter().map(|shot| {
            anyhow::ensure!(ids.insert(shot.id.clone()), "Scene {} has duplicate shot id '{}'", abs_script.display(), shot.id);
            anyhow::ensure!(shot.duration.is_finite() && shot.duration > 0.0,
                "Scene {} shot '{}' has invalid duration {}", abs_script.display(), shot.id, shot.duration);
            let camera = if let Some(camera) = &shot.camera {
                camera.clone()
            } else if let Some(name) = &shot.camera_name {
                manifest.cameras.get(name).cloned().with_context(|| format!(
                    "Scene {} shot '{}' references missing camera '{}'", abs_script.display(), shot.id, name))?
            } else {
                manifest.cameras.get("main").cloned().ok_or_else(|| anyhow::anyhow!(
                    "Scene {} shot '{}' needs camera or camera_name (or register a 'main' camera)", abs_script.display(), shot.id))?
            };
            let mut value = serde_json::json!({"id":shot.id, "duration":shot.duration, "camera":camera});
            if let Some(map) = value.as_object_mut() {
                map.extend(shot.options.clone());
            }
            Ok(value)
        }).collect::<Result<Vec<_>>>()?
    };
    let value = serde_json::json!({
        "kind":"cinema3d",
        "title":film.title.unwrap_or_else(|| abs_script.file_stem().and_then(|s| s.to_str()).unwrap_or("3D Scene").to_string()),
        "width":film.width.unwrap_or(1280),
        "height":film.height.unwrap_or(720),
        "fps":film.fps.unwrap_or(30),
        "backend":film.backend.unwrap_or_default(),
        "quality":film.quality.unwrap_or_default(),
        "worlds":{"scene":{"objects":world.objects,"environment":world.environment,"lights":world.lights,"vfx":world.vfx}},
        "shots":shots.into_iter().map(|mut shot| { shot["world"] = serde_json::json!("scene"); shot }).collect::<Vec<_>>()
    });
    let script: Cinema3dScript = serde_json::from_value(value)
        .context("Failed converting scene builder manifest into Cinema3D script")?;
    if script.shots.is_empty() {
        anyhow::bail!("Scene {} produced no shots", abs_script.display());
    }
    Ok(script)
}

fn built_camera_from_bounds(
    min: &[f32; 3],
    max: &[f32; 3],
    width: u32,
    height: u32,
) -> Option<Camera3dSpec> {
    if !min.iter().chain(max.iter()).all(|v| v.is_finite()) {
        return None;
    }
    let center = [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ];
    let radius = (0..3)
        .map(|i| (max[i] - min[i]).abs())
        .fold(0.0_f32, f32::max)
        * 0.5;
    if radius < 0.01 {
        return None;
    }
    let fov = 50.0_f32.to_radians();
    let aspect = width.max(1) as f32 / height.max(1) as f32;
    let distance = radius / (fov * 0.5).tan() * (1.0 + 1.0 / aspect.max(0.1)) * 0.65;
    let mut camera = Camera3dSpec::default();
    camera.pos = [
        center[0] + distance * 0.75,
        center[1] + radius * 0.55,
        center[2] + distance,
    ];
    camera.target = center;
    Some(camera)
}

fn mount_build_result(world: &mut Cinema3dWorld, built: BuildSceneResult) {
    let gltf_obj = Object3dSpec::Gltf {
        path: built.glb_path,
        pos: [0.0, 0.0, 0.0],
        rot_deg: [0.0, 0.0, 0.0],
        scale: [1.0, 1.0, 1.0],
        keyframes: Vec::new(),
        instances: Vec::new(),
        animation: None,
        blendshapes: Vec::new(),
        material_overrides: BTreeMap::new(),
        cast_shadow: true,
        world_opts: Default::default(),
    };
    let mut mounted = Vec::with_capacity(1 + built.manifest.objects.len() + world.objects.len());
    mounted.push(gltf_obj);
    mounted.extend(built.manifest.objects);
    mounted.extend(world.objects.drain(..));
    world.objects = mounted;

    if let Some(hdr_path) = built.manifest.environment_hdri {
        let hdr_path = if hdr_path.is_absolute() {
            hdr_path
        } else {
            built
                .manifest
                .source
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(hdr_path)
        };
        let env = world
            .environment
            .get_or_insert_with(Environment3dSpec::default);
        if env.hdri_path.is_none() {
            env.hdri_path = Some(hdr_path);
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_camera_frames_valid_bounds_and_rejects_degenerate_bounds() {
        let camera = built_camera_from_bounds(&[-2.0, -1.0, -4.0], &[2.0, 3.0, 4.0], 1280, 720)
            .expect("valid bounds should produce a camera");
        assert_eq!(camera.target, [0.0, 1.0, 0.0]);
        assert!(camera.pos[2] > camera.target[2]);
        assert!(built_camera_from_bounds(&[0.0; 3], &[0.0; 3], 1280, 720).is_none());
    }

    #[test]
    fn scene_manifest_accepts_optional_film_metadata() {
        let old = serde_json::json!({
            "version": 2, "source": "scene.mjs", "glb": "scene.glb",
            "stats": {"meshes":1,"triangles":12,"materials":1,"boundsMin":[-1,-1,-1],"boundsMax":[1,1,1]}
        });
        let manifest: SceneBuilderManifest = serde_json::from_value(old).unwrap();
        assert!(manifest.film.is_none());
        assert!(manifest.cameras.is_empty());

        let new = serde_json::json!({
            "version": 2, "source": "scene.mjs", "glb": "scene.glb",
            "stats": {"meshes":1,"triangles":12,"materials":1,"boundsMin":[-1,-1,-1],"boundsMax":[1,1,1]},
            "cameras": {"main": {"pos":[0,2,5],"target":[0,1,0]}},
            "film": {"width":1920,"height":1080,"fps":24,"shots":[{"id":"wide","cameraName":"main"}]}
        });
        let manifest: SceneBuilderManifest = serde_json::from_value(new).unwrap();
        let film = manifest.film.unwrap();
        assert_eq!(film.width, Some(1920));
        assert_eq!(film.shots[0].camera_name.as_deref(), Some("main"));
    }

    #[test]
    fn m9_external_asset_modification_invalidates_scene_builder_cache() {
        let tmp = std::env::temp_dir().join("vstruc_m9_cache_invalidation_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("materials/test_mat")).unwrap();
        let out_dir = tmp.join("cache");

        // Write a tiny valid 1x1 PNG (standard RGBA PNG)
        let png_a: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99,
            0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let tex_path = tmp.join("materials/test_mat/albedo.png");
        std::fs::write(&tex_path, png_a).unwrap();

        let catalog_path = tmp.join("catalog.yaml");
        std::fs::write(
            &catalog_path,
            "version: 1\nassets:\n  test_mat:\n    kind: material\n    root: materials/test_mat\n    license: CC0\n    quality: hero\n    maps:\n      albedo: albedo.png\n",
        )
        .unwrap();

        let script_path = tmp.join("dep_test.scene.mjs");
        std::fs::write(
            &script_path,
            "export default function buildScene(ctx) {\n  const m = ctx.assets.material('test_mat');\n  ctx.add(new ctx.THREE.Mesh(new ctx.THREE.BoxGeometry(1,1,1), m));\n}\n",
        )
        .unwrap();

        let opts = BuildSceneOptions {
            seed: 42,
            inspect_html: false,
            force_rebuild: false,
            catalog_path: Some(catalog_path.clone()),
            texture_quality: "standard".into(),
            max_texture_size: None,
        };

        // 1. Cold build
        let r1 = build_three_scene_with_options(&script_path, &out_dir, &opts).expect("cold build");
        assert_eq!(r1.cache_status, BuildCacheStatus::RebuiltMissing);
        assert_eq!(r1.manifest.asset_dependencies.len(), 1);

        // 2. Warm cache hit
        let r2 = build_three_scene_with_options(&script_path, &out_dir, &opts).expect("warm hit");
        assert_eq!(r2.cache_status, BuildCacheStatus::Hit);
        assert!(r2.cache_hit);

        // 3. Modify external texture bytes on disk -> must detect stale dependency & rebuild!
        let mut png_b = png_a.to_vec();
        png_b.push(0x00); // benign trailing byte changes SHA-256 without altering catalog.yaml
        std::fs::write(&tex_path, &png_b).unwrap();

        let r3 = build_three_scene_with_options(&script_path, &out_dir, &opts)
            .expect("stale dependency rebuild");
        assert_eq!(r3.cache_status, BuildCacheStatus::RebuiltStale);
        assert!(!r3.cache_hit);
        assert!(
            r3.invalidation_reasons
                .iter()
                .any(|s| s.contains("test_mat:albedo") && s.contains("changed")),
            "expected invalidation reason naming changed texture, got {:?}",
            r3.invalidation_reasons
        );

        // 4. Forced rebuild reports RebuiltForced
        let mut forced_opts = opts.clone();
        forced_opts.force_rebuild = true;
        let r4 =
            build_three_scene_with_options(&script_path, &out_dir, &forced_opts).expect("forced");
        assert_eq!(r4.cache_status, BuildCacheStatus::RebuiltForced);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
