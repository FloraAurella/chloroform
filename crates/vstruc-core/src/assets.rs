use anyhow::{bail, Context, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Icon,
    Wallpaper,
    Bgm,
    AiSkin,
    OsTheme,
    AnalogTemplate,
    Prop,
}

impl AssetKind {
    pub const ALL: &'static [AssetKind] = &[
        AssetKind::Icon,
        AssetKind::Wallpaper,
        AssetKind::Bgm,
        AssetKind::AiSkin,
        AssetKind::OsTheme,
        AssetKind::AnalogTemplate,
        AssetKind::Prop,
    ];

    pub fn subdir(self) -> &'static str {
        match self {
            AssetKind::Icon => "icons",
            AssetKind::Wallpaper => "wallpapers",
            AssetKind::Bgm => "bgm",
            AssetKind::AiSkin => "skins",
            AssetKind::OsTheme => "os",
            AssetKind::AnalogTemplate => "templates",
            AssetKind::Prop => "props",
        }
    }

    pub fn allowed_extensions(self) -> &'static [&'static str] {
        match self {
            AssetKind::Icon => &["svg", "png", "webp", "jpg", "jpeg"],
            AssetKind::Wallpaper => &["png", "jpg", "jpeg", "webp", "svg"],
            AssetKind::Bgm => &["wav", "mp3", "flac", "ogg", "m4a", "yaml", "yml", "json"],
            AssetKind::AiSkin | AssetKind::OsTheme | AssetKind::AnalogTemplate => {
                &["yaml", "yml", "json"]
            }
            AssetKind::Prop => &["svg", "png", "jpg", "jpeg", "webp", "mp4", "yaml", "yml"],
        }
    }

    pub fn parse_str(s: &str) -> Result<Self> {
        let norm = s.trim().replace('-', "_").to_ascii_lowercase();
        match norm.as_str() {
            "icon" | "icons" => Ok(AssetKind::Icon),
            "wallpaper" | "wallpapers" => Ok(AssetKind::Wallpaper),
            "bgm" | "music" | "audio" => Ok(AssetKind::Bgm),
            "ai_skin" | "skin" | "skins" => Ok(AssetKind::AiSkin),
            "os_theme" | "os" => Ok(AssetKind::OsTheme),
            "analog_template" | "template" | "templates" => Ok(AssetKind::AnalogTemplate),
            "prop" | "props" => Ok(AssetKind::Prop),
            other => bail!(
                "Unknown asset kind '{other}'. Valid: icon, wallpaper, bgm, ai_skin, os_theme, analog_template, prop"
            ),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AssetScope {
    Project,
    Workspace,
    Global,
    Builtin,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AssetManifestEntry {
    pub id: String,
    pub kind: AssetKind,
    /// Path relative to the asset library root (e.g. `icons/campus_badge.svg`).
    pub file: PathBuf,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct AssetLibraryManifest {
    #[serde(default = "default_lib_version")]
    pub version: u32,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub assets: Vec<AssetManifestEntry>,
}

fn default_lib_version() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedAsset {
    pub id: String,
    pub kind: AssetKind,
    pub scope: AssetScope,
    pub path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
struct LibraryRoot {
    scope: AssetScope,
    dir: PathBuf,
}

/// Layered, same-permission asset library resolver.
///
/// Project-local libraries (`<project>/assets_lib/` or `<project>/.vstruc/assets/`)
/// have the exact same lookup and override privileges as workspace, global, and built-in libraries.
#[derive(Debug, Clone, Default)]
pub struct AssetLibraryResolver {
    roots: Vec<LibraryRoot>,
}

pub fn normalize_asset_id(raw: &str) -> String {
    raw.trim().replace('-', "_").to_ascii_lowercase()
}

impl AssetLibraryResolver {
    pub fn for_project(project_dir: Option<&Path>, explicit_lib: Option<&Path>) -> Self {
        let mut roots = Vec::new();
        let mut seen = HashSet::new();
        let mut push_root = |scope: AssetScope, dir: PathBuf| {
            let key = dir.canonicalize().unwrap_or_else(|_| dir.clone());
            if seen.insert(key) {
                roots.push(LibraryRoot { scope, dir });
            }
        };

        if let Some(exp) = explicit_lib {
            let resolved = if exp.is_absolute() {
                exp.to_path_buf()
            } else if let Some(pd) = project_dir {
                pd.join(exp)
            } else {
                exp.to_path_buf()
            };
            push_root(AssetScope::Project, resolved);
        }

        if let Some(pd) = project_dir {
            push_root(AssetScope::Project, pd.join("assets_lib"));
            push_root(AssetScope::Project, pd.join(".vstruc").join("assets"));
        }

        if let Ok(cwd) = std::env::current_dir() {
            push_root(AssetScope::Workspace, cwd.join(".vstruc").join("assets"));
            push_root(AssetScope::Workspace, cwd.join("assets_lib"));
        }

        if let Ok(home) = std::env::var("HOME") {
            push_root(
                AssetScope::Global,
                PathBuf::from(home).join(".vstruc").join("assets"),
            );
        }

        Self { roots }
    }

    pub fn search_roots(&self) -> Vec<(AssetScope, PathBuf)> {
        self.roots
            .iter()
            .map(|r| (r.scope, r.dir.clone()))
            .collect()
    }

    /// Resolve an asset by logical short ID across Project -> Workspace -> Global roots.
    pub fn resolve(&self, kind: AssetKind, id: &str) -> Option<ResolvedAsset> {
        let target = normalize_asset_id(id);
        if target.is_empty() {
            return None;
        }
        for root in &self.roots {
            if !root.dir.exists() {
                continue;
            }
            // 1. Check explicit `library.yaml` manifest entries first.
            if let Some(found) = lookup_in_manifest(&root.dir, root.scope, kind, &target) {
                return Some(found);
            }
            // 2. Check conventional subdir `<root>/<kind.subdir()>/<id>.<ext>`.
            let sub = root.dir.join(kind.subdir());
            if sub.is_dir() {
                for ext in kind.allowed_extensions() {
                    let direct = sub.join(format!("{target}.{ext}"));
                    if direct.is_file() {
                        return Some(ResolvedAsset {
                            id: target,
                            kind,
                            scope: root.scope,
                            path: Some(direct),
                            description: None,
                            tags: vec![],
                        });
                    }
                }
                // Case/hyphen-insensitive fallback scan inside the subdir.
                if let Ok(entries) = std::fs::read_dir(&sub) {
                    let mut paths: Vec<PathBuf> =
                        entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
                    paths.sort();
                    for path in paths {
                        if !path.is_file() {
                            continue;
                        }
                        let ext_ok = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| {
                                kind.allowed_extensions()
                                    .contains(&e.to_ascii_lowercase().as_str())
                            })
                            .unwrap_or(false);
                        if !ext_ok {
                            continue;
                        }
                        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                            if normalize_asset_id(stem) == target {
                                return Some(ResolvedAsset {
                                    id: target,
                                    kind,
                                    scope: root.scope,
                                    path: Some(path),
                                    description: None,
                                    tags: vec![],
                                });
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// List all discovered filesystem assets across all configured roots (highest scope wins per `(kind, id)`).
    pub fn list(&self, filter_kind: Option<AssetKind>) -> Vec<ResolvedAsset> {
        let mut by_key: BTreeMap<(AssetKind, String), ResolvedAsset> = BTreeMap::new();
        let kinds: Vec<AssetKind> = match filter_kind {
            Some(k) => vec![k],
            None => AssetKind::ALL.to_vec(),
        };

        for root in &self.roots {
            if !root.dir.exists() {
                continue;
            }
            if let Some(manifest) = read_manifest(&root.dir) {
                for entry in manifest.assets {
                    if let Some(fk) = filter_kind {
                        if entry.kind != fk {
                            continue;
                        }
                    }
                    let id = normalize_asset_id(&entry.id);
                    let path = root.dir.join(&entry.file);
                    if path.is_file() {
                        by_key
                            .entry((entry.kind, id.clone()))
                            .or_insert(ResolvedAsset {
                                id,
                                kind: entry.kind,
                                scope: root.scope,
                                path: Some(path),
                                description: entry.description,
                                tags: entry.tags,
                            });
                    }
                }
            }
            for &kind in &kinds {
                let sub = root.dir.join(kind.subdir());
                if !sub.is_dir() {
                    continue;
                }
                if let Ok(entries) = std::fs::read_dir(&sub) {
                    let mut paths: Vec<PathBuf> =
                        entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
                    paths.sort();
                    for path in paths {
                        if !path.is_file() {
                            continue;
                        }
                        let ext_ok = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| {
                                kind.allowed_extensions()
                                    .contains(&e.to_ascii_lowercase().as_str())
                            })
                            .unwrap_or(false);
                        if !ext_ok {
                            continue;
                        }
                        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                            continue;
                        };
                        let id = normalize_asset_id(stem);
                        by_key.entry((kind, id.clone())).or_insert(ResolvedAsset {
                            id,
                            kind,
                            scope: root.scope,
                            path: Some(path),
                            description: None,
                            tags: vec![],
                        });
                    }
                }
            }
        }
        by_key.into_values().collect()
    }
}

fn read_manifest(root: &Path) -> Option<AssetLibraryManifest> {
    let yaml_path = root.join("library.yaml");
    let yml_path = root.join("library.yml");
    let json_path = root.join("library.json");
    if yaml_path.is_file() {
        let raw = std::fs::read_to_string(yaml_path).ok()?;
        return serde_yaml::from_str(&raw).ok();
    }
    if yml_path.is_file() {
        let raw = std::fs::read_to_string(yml_path).ok()?;
        return serde_yaml::from_str(&raw).ok();
    }
    if json_path.is_file() {
        let raw = std::fs::read_to_string(json_path).ok()?;
        return serde_json::from_str(&raw).ok();
    }
    None
}

fn lookup_in_manifest(
    root: &Path,
    scope: AssetScope,
    kind: AssetKind,
    target_id: &str,
) -> Option<ResolvedAsset> {
    let manifest = read_manifest(root)?;
    for entry in manifest.assets {
        if entry.kind == kind && normalize_asset_id(&entry.id) == target_id {
            let full = root.join(&entry.file);
            if full.is_file() {
                return Some(ResolvedAsset {
                    id: target_id.to_string(),
                    kind,
                    scope,
                    path: Some(full),
                    description: entry.description,
                    tags: entry.tags,
                });
            }
        }
    }
    None
}

/// Scaffold a project-local asset library with the exact same permissions as the built-in library.
pub fn init_project_asset_library(project_dir: &Path) -> Result<PathBuf> {
    let lib_root = project_dir.join("assets_lib");
    for kind in AssetKind::ALL {
        std::fs::create_dir_all(lib_root.join(kind.subdir())).with_context(|| {
            format!(
                "Failed creating project asset library subdir {}",
                lib_root.join(kind.subdir()).display()
            )
        })?;
    }
    let manifest_path = lib_root.join("library.yaml");
    if !manifest_path.exists() {
        let starter = r#"# Project-local vstruc Asset Library
# Assets placed in icons/, wallpapers/, bgm/, skins/, templates/, props/
# have the EXACT same lookup permissions as the built-in engine library
# and can override built-in asset IDs by filename or explicit entries below.
version: 1
name: "Project Local Asset Library"
description: "Custom icons, wallpapers, BGM, skins, and templates scoped to this project."
assets: []
"#;
        std::fs::write(&manifest_path, starter)?;
    }
    Ok(lib_root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_asset_library_overrides_lower_scopes_with_same_id() {
        let base = std::env::temp_dir().join(format!("vstruc_asset_lib_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let proj = base.join("my_proj");
        let lib = init_project_asset_library(&proj).unwrap();
        let icon_path = lib.join("icons").join("campus_card.svg");
        std::fs::write(
            &icon_path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" fill="#4285F4"/></svg>"##,
        )
        .unwrap();
        let bgm_path = lib.join("bgm").join("night_rain_piano.wav");
        std::fs::write(&bgm_path, b"RIFF").unwrap();

        let resolver = AssetLibraryResolver::for_project(Some(&proj), None);
        let resolved_icon = resolver.resolve(AssetKind::Icon, "campus_card").unwrap();
        assert_eq!(resolved_icon.scope, AssetScope::Project);
        assert_eq!(resolved_icon.path.as_deref(), Some(icon_path.as_path()));

        let resolved_bgm = resolver
            .resolve(AssetKind::Bgm, "night-rain-piano")
            .unwrap();
        assert_eq!(resolved_bgm.scope, AssetScope::Project);
        assert_eq!(resolved_bgm.path.as_deref(), Some(bgm_path.as_path()));

        let listed = resolver.list(Some(AssetKind::Icon));
        assert!(listed
            .iter()
            .any(|a| a.id == "campus_card" && a.scope == AssetScope::Project));

        let _ = std::fs::remove_dir_all(&base);
    }
}
