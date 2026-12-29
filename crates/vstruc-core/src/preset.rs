use crate::assets::{normalize_asset_id, AssetKind};
use anyhow::{bail, ensure, Context, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub const PRESET_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresetKind {
    AnalogChannel,
    ScreenlifeDesktop,
    AudioPack,
    Bundle,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct BundledAssetRef {
    pub id: String,
    pub kind: AssetKind,
    /// Portable POSIX relative path inside the preset bundle (e.g. `assets/icons/my_icon.svg`).
    pub rel_path: String,
    /// Lowercase hex SHA-256 checksum of the bundled file.
    pub sha256: String,
}

/// Self-contained portable preset manifest (`preset.yaml`) supporting import & export.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PresetPackageManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub kind: PresetKind,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Preset configuration payload (e.g. ChannelTemplate, DesktopConfig, or BGM pack config).
    pub payload: serde_json::Value,
    #[serde(default)]
    pub bundled_assets: Vec<BundledAssetRef>,
}

fn default_schema_version() -> u32 {
    PRESET_SCHEMA_VERSION
}
fn default_version() -> String {
    "1.0.0".into()
}

#[derive(Debug, Clone)]
pub struct AssetToBundle {
    pub id: String,
    pub kind: AssetKind,
    pub source_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetInstallScope {
    Project,
    Workspace,
    Global,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPresetInfo {
    pub id: String,
    pub name: String,
    pub kind: PresetKind,
    pub version: String,
    pub description: String,
    pub scope: PresetInstallScope,
    pub manifest_path: PathBuf,
    pub asset_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportPresetResult {
    pub id: String,
    pub output_path: PathBuf,
    pub archive: bool,
    pub bundled_assets: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPresetResult {
    pub id: String,
    pub kind: PresetKind,
    pub scope: PresetInstallScope,
    pub installed_manifest: PathBuf,
    pub installed_assets: Vec<PathBuf>,
    pub registered_template: Option<PathBuf>,
}

pub fn validate_preset_id(id: &str) -> Result<String> {
    let clean = normalize_asset_id(id);
    ensure!(
        !clean.is_empty() && clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "Invalid preset id '{id}': use ASCII letters, digits, underscores, or hyphens"
    );
    Ok(clean)
}

fn sha256_file(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed reading {} for SHA-256", path.display()))?;
    let digest = Sha256::digest(&bytes);
    Ok(format!("{:x}", digest))
}

fn validate_safe_rel_path(rel: &str) -> Result<PathBuf> {
    ensure!(!rel.trim().is_empty(), "Empty relative asset path");
    let p = Path::new(rel);
    ensure!(
        !p.is_absolute(),
        "Absolute path not allowed in preset bundle: {rel}"
    );
    for comp in p.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => bail!("Unsafe path traversal in preset bundle: {rel}"),
        }
    }
    Ok(p.to_path_buf())
}

fn is_archive_path(path: &Path) -> bool {
    let s = path.to_string_lossy().to_ascii_lowercase();
    s.ends_with(".tar.gz") || s.ends_with(".tgz") || s.ends_with(".vspreset")
}

/// Export a modular preset manifest and all referenced asset files into a portable directory
/// or `.vspreset` / `.tar.gz` archive.
pub fn export_preset_bundle(
    mut manifest: PresetPackageManifest,
    assets: &[AssetToBundle],
    dest: &Path,
) -> Result<ExportPresetResult> {
    manifest.id = validate_preset_id(&manifest.id)?;
    manifest.schema_version = PRESET_SCHEMA_VERSION;

    let archive = is_archive_path(dest);
    let staging = if archive {
        let tmp = std::env::temp_dir().join(format!(
            "vstruc_preset_export_{}_{}",
            manifest.id,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp)?;
        tmp
    } else {
        std::fs::create_dir_all(dest)?;
        dest.to_path_buf()
    };

    manifest.bundled_assets.clear();
    let mut used_rels = HashSet::new();
    for item in assets {
        ensure!(
            item.source_path.is_file(),
            "Asset file not found for preset export: {}",
            item.source_path.display()
        );
        let clean_id = normalize_asset_id(&item.id);
        let ext = item
            .source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin")
            .to_ascii_lowercase();
        let rel_str = format!("assets/{}/{}.{}", item.kind.subdir(), clean_id, ext);
        if !used_rels.insert(rel_str.clone()) {
            continue;
        }
        let target = staging.join(&rel_str);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&item.source_path, &target)?;
        let digest = sha256_file(&target)?;
        manifest.bundled_assets.push(BundledAssetRef {
            id: clean_id,
            kind: item.kind,
            rel_path: rel_str,
            sha256: digest,
        });
    }

    let manifest_yaml = serde_yaml::to_string(&manifest)?;
    std::fs::write(staging.join("preset.yaml"), manifest_yaml)?;

    if archive {
        if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let status = Command::new("tar")
            .arg("-czf")
            .arg(dest)
            .arg("-C")
            .arg(&staging)
            .arg(".")
            .status()
            .context("Failed invoking `tar` to create preset archive")?;
        let _ = std::fs::remove_dir_all(&staging);
        ensure!(
            status.success(),
            "tar failed while creating {}",
            dest.display()
        );
    }

    Ok(ExportPresetResult {
        id: manifest.id,
        output_path: dest.to_path_buf(),
        archive,
        bundled_assets: manifest.bundled_assets.len(),
    })
}

/// Safely import a preset directory or `.vspreset`/`.tar.gz` archive into Project/Workspace/Global scope.
pub fn import_preset_bundle(
    src: &Path,
    scope: PresetInstallScope,
    scope_base_dir: &Path,
    overwrite: bool,
) -> Result<ImportPresetResult> {
    ensure!(src.exists(), "Preset bundle not found: {}", src.display());

    let mut temp_extract: Option<PathBuf> = None;
    let bundle_dir = if src.is_dir() {
        src.to_path_buf()
    } else if is_archive_path(src) {
        // Security check: inspect all tar entries before extraction to block path traversal.
        let list_out = Command::new("tar")
            .arg("-tzf")
            .arg(src)
            .output()
            .context("Failed invoking `tar -tzf` to inspect preset archive")?;
        ensure!(
            list_out.status.success(),
            "Invalid or corrupted preset archive: {}",
            src.display()
        );
        let listing = String::from_utf8_lossy(&list_out.stdout);
        for line in listing.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed == "." || trimmed == "./" {
                continue;
            }
            validate_safe_rel_path(trimmed)?;
        }
        let tmp = std::env::temp_dir().join(format!("vstruc_preset_import_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp)?;
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(src)
            .arg("-C")
            .arg(&tmp)
            .status()
            .context("Failed invoking `tar -xzf` to extract preset archive")?;
        ensure!(status.success(), "Failed extracting {}", src.display());
        temp_extract = Some(tmp.clone());
        tmp
    } else {
        bail!(
            "Unsupported preset bundle format '{}': pass a directory or .vspreset/.tar.gz archive",
            src.display()
        );
    };

    let result = (|| -> Result<ImportPresetResult> {
        let manifest_path = bundle_dir.join("preset.yaml");
        ensure!(
            manifest_path.is_file(),
            "Preset bundle missing preset.yaml: {}",
            bundle_dir.display()
        );
        let raw = std::fs::read_to_string(&manifest_path)?;
        let mut manifest: PresetPackageManifest =
            serde_yaml::from_str(&raw).context("Invalid preset.yaml manifest")?;
        ensure!(
            manifest.schema_version == PRESET_SCHEMA_VERSION,
            "Unsupported preset schema_version {}",
            manifest.schema_version
        );
        manifest.id = validate_preset_id(&manifest.id)?;

        // Verify SHA-256 of every bundled asset before copying anything.
        for asset in &manifest.bundled_assets {
            let rel = validate_safe_rel_path(&asset.rel_path)?;
            let src_file = bundle_dir.join(&rel);
            ensure!(
                src_file.is_file(),
                "Bundled asset missing from preset: {}",
                asset.rel_path
            );
            let actual = sha256_file(&src_file)?;
            ensure!(
                actual.eq_ignore_ascii_case(&asset.sha256),
                "Checksum mismatch for bundled asset '{}': expected {}, got {}",
                asset.rel_path,
                asset.sha256,
                actual
            );
        }

        let presets_dir = scope_base_dir.join(".vstruc").join("presets");
        let assets_root = match scope {
            PresetInstallScope::Project => scope_base_dir.join("assets_lib"),
            PresetInstallScope::Workspace | PresetInstallScope::Global => {
                scope_base_dir.join(".vstruc").join("assets")
            }
        };
        std::fs::create_dir_all(&presets_dir)?;
        std::fs::create_dir_all(&assets_root)?;

        let installed_manifest = presets_dir.join(format!("{}.yaml", manifest.id));
        if installed_manifest.exists() && !overwrite {
            bail!(
                "Preset '{}' already exists at {} (pass --overwrite to replace)",
                manifest.id,
                installed_manifest.display()
            );
        }

        let mut installed_assets = Vec::new();
        for asset in &manifest.bundled_assets {
            let rel = validate_safe_rel_path(&asset.rel_path)?;
            let src_file = bundle_dir.join(&rel);
            let ext = src_file
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("bin");
            let dest_dir = assets_root.join(asset.kind.subdir());
            std::fs::create_dir_all(&dest_dir)?;
            let dest_file = dest_dir.join(format!("{}.{}", normalize_asset_id(&asset.id), ext));
            std::fs::copy(&src_file, &dest_file)?;
            installed_assets.push(dest_file);
        }

        std::fs::write(&installed_manifest, serde_yaml::to_string(&manifest)?)?;

        // If this is an AnalogChannel preset, also materialize into templates dir so `channel: <id>` works directly.
        let registered_template = if manifest.kind == PresetKind::AnalogChannel {
            let tmpl_dir = match scope {
                PresetInstallScope::Project => scope_base_dir.join("assets_lib").join("templates"),
                PresetInstallScope::Workspace | PresetInstallScope::Global => {
                    scope_base_dir.join(".vstruc").join("templates")
                }
            };
            std::fs::create_dir_all(&tmpl_dir)?;
            let tmpl_path = tmpl_dir.join(format!("{}.yaml", manifest.id));
            let yaml = serde_yaml::to_string(&manifest.payload)?;
            std::fs::write(&tmpl_path, yaml)?;
            Some(tmpl_path)
        } else {
            None
        };

        Ok(ImportPresetResult {
            id: manifest.id,
            kind: manifest.kind,
            scope,
            installed_manifest,
            installed_assets,
            registered_template,
        })
    })();

    if let Some(tmp) = temp_extract {
        let _ = std::fs::remove_dir_all(tmp);
    }
    result
}

/// Discover all installed modular presets across Project -> Workspace -> Global scopes.
pub fn discover_installed_presets(project_dir: Option<&Path>) -> Vec<InstalledPresetInfo> {
    let mut dirs: Vec<(PresetInstallScope, PathBuf)> = Vec::new();
    if let Some(pd) = project_dir {
        dirs.push((
            PresetInstallScope::Project,
            pd.join(".vstruc").join("presets"),
        ));
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push((
            PresetInstallScope::Workspace,
            cwd.join(".vstruc").join("presets"),
        ));
    }
    if let Ok(home) = std::env::var("HOME") {
        dirs.push((
            PresetInstallScope::Global,
            PathBuf::from(home).join(".vstruc").join("presets"),
        ));
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (scope, dir) in dirs {
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("yaml" | "yml" | "json")
                )
            })
            .collect();
        paths.sort();
        for p in paths {
            let Ok(raw) = std::fs::read_to_string(&p) else {
                continue;
            };
            let Ok(m) = serde_yaml::from_str::<PresetPackageManifest>(&raw) else {
                continue;
            };
            let id = normalize_asset_id(&m.id);
            if seen.insert(id.clone()) {
                out.push(InstalledPresetInfo {
                    id,
                    name: m.name,
                    kind: m.kind,
                    version: m.version,
                    description: m.description,
                    scope,
                    manifest_path: p,
                    asset_count: m.bundled_assets.len(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_export_and_import_roundtrip_with_checksum_verification() {
        let base = std::env::temp_dir().join(format!("vstruc_preset_rt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let src_icon = base.join("badge.svg");
        std::fs::write(&src_icon, b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();

        let manifest = PresetPackageManifest {
            schema_version: PRESET_SCHEMA_VERSION,
            id: "test_screenlife_pack".into(),
            name: "Test Screenlife Pack".into(),
            kind: PresetKind::ScreenlifeDesktop,
            version: "1.0.0".into(),
            description: "Portable test pack".into(),
            tags: vec!["retro".into()],
            payload: serde_json::json!({ "os": "macos_aqua", "ai_skin": "claude" }),
            bundled_assets: vec![],
        };

        let archive_path = base.join("test_pack.vspreset.tar.gz");
        let exported = export_preset_bundle(
            manifest,
            &[AssetToBundle {
                id: "my_badge".into(),
                kind: AssetKind::Icon,
                source_path: src_icon,
            }],
            &archive_path,
        )
        .unwrap();
        assert!(exported.archive);
        assert_eq!(exported.bundled_assets, 1);
        assert!(archive_path.is_file());

        let project_root = base.join("target_project");
        std::fs::create_dir_all(&project_root).unwrap();
        let imported = import_preset_bundle(
            &archive_path,
            PresetInstallScope::Project,
            &project_root,
            false,
        )
        .unwrap();
        assert_eq!(imported.id, "test_screenlife_pack");
        assert_eq!(imported.installed_assets.len(), 1);
        assert!(project_root.join("assets_lib/icons/my_badge.svg").is_file());
        assert!(project_root
            .join(".vstruc/presets/test_screenlife_pack.yaml")
            .is_file());

        let found = discover_installed_presets(Some(&project_root));
        assert!(found.iter().any(|p| p.id == "test_screenlife_pack"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
