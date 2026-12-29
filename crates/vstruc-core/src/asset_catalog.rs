//! M9.1 Offline 3D Asset Catalog schema & resolver (`assets/catalog.yaml`).
//! Tracks local, offline, license-explicit models, PBR material sets, HDRIs, decals, and vegetation
//! with deterministic file path resolution and SHA-256 hashing.

use crate::scene3d::AssetQualityTier;
use anyhow::{bail, Context, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Supported 3D asset categories in `assets/catalog.yaml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Asset3dKind {
    Model,
    Material,
    Hdri,
    Decal,
    Vegetation,
}

/// PBR texture map relative file names inside a material entry's `root` directory.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct Asset3dMaterialMaps {
    #[serde(default)]
    pub albedo: Option<PathBuf>,
    #[serde(default)]
    pub normal: Option<PathBuf>,
    #[serde(default)]
    pub orm: Option<PathBuf>,
    #[serde(default)]
    pub emissive: Option<PathBuf>,
    #[serde(default)]
    pub displacement: Option<PathBuf>,
}

/// Single entry inside `assets/catalog.yaml`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Asset3dCatalogEntry {
    pub kind: Asset3dKind,
    /// Relative path to single-file asset (`model`, `hdri`, `decal`, `vegetation`).
    #[serde(default)]
    pub path: Option<PathBuf>,
    /// Root folder for multi-file assets (`material` texture sets).
    #[serde(default)]
    pub root: Option<PathBuf>,
    /// PBR texture map paths relative to `root` (or catalog directory when `root` is omitted).
    #[serde(default)]
    pub maps: Option<Asset3dMaterialMaps>,
    /// License identifier (e.g. `CC0`, `CC-BY-4.0`, `MIT`).
    #[serde(default = "default_unknown")]
    pub license: String,
    /// Optional provenance / origin description (e.g. `local_calibration_fixture`, `polyhaven_offline`).
    #[serde(default)]
    pub source: Option<String>,
    /// Physical modeling units (default `meters`).
    #[serde(default = "default_units")]
    pub units: String,
    /// Up-axis convention (`Y` or `Z`, default `Y`).
    #[serde(default = "default_up_axis")]
    pub up_axis: String,
    /// Uniform scale normalization multiplier (default `1.0`).
    #[serde(default = "default_one")]
    pub scale: f32,
    /// Real-world physical tile span in meters for tiled PBR materials.
    #[serde(default)]
    pub meters_per_tile: Option<f32>,
    /// Fidelity tier (`preview|standard|high|hero|cinema|reference`).
    #[serde(default)]
    pub quality: AssetQualityTier,
    /// Explicitly treat as near-camera hero asset.
    #[serde(default)]
    pub hero: bool,
    /// Optional recorded SHA-256 checksum for integrity verification.
    #[serde(default)]
    pub sha256: Option<String>,
    /// Optional LOD variant relative paths.
    #[serde(default)]
    pub lod: Vec<PathBuf>,
    /// Optional VRAM/file memory budget ceiling in MB.
    #[serde(default)]
    pub memory_budget_mb: Option<f32>,
    /// Optional human-readable notes.
    #[serde(default)]
    pub notes: Option<String>,
}

/// Top-level `assets/catalog.yaml` document.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Asset3dCatalog {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub assets: BTreeMap<String, Asset3dCatalogEntry>,
}

impl Default for Asset3dCatalog {
    fn default() -> Self {
        Self {
            version: 1,
            assets: BTreeMap::new(),
        }
    }
}

impl Asset3dCatalog {
    /// Loads and parses an `assets/catalog.yaml` (or `.json`) file from disk.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            bail!("3D asset catalog not found: {}", path.display());
        }
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("Failed reading 3D asset catalog {}", path.display()))?;
        let catalog: Self = if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            serde_json::from_str(&raw)
                .with_context(|| format!("Invalid JSON in 3D asset catalog {}", path.display()))?
        } else {
            serde_yaml::from_str(&raw)
                .with_context(|| format!("Invalid YAML in 3D asset catalog {}", path.display()))?
        };
        if catalog.version == 0 {
            bail!(
                "Invalid 3D asset catalog {}: `version` must be >= 1",
                path.display()
            );
        }
        Ok(catalog)
    }

    /// Resolves a single-file asset's primary path relative to `catalog_dir`.
    pub fn resolve_primary_path(&self, catalog_dir: &Path, id: &str) -> Result<PathBuf> {
        let entry = self
            .assets
            .get(id)
            .with_context(|| format!("Asset '{id}' not found in 3D asset catalog"))?;
        let rel = entry
            .path
            .as_ref()
            .with_context(|| format!("Asset '{id}' ({:?}) has no `path` field", entry.kind))?;
        Ok(resolve_rel(catalog_dir, rel))
    }

    /// Resolves a PBR material asset's `(albedo, normal, orm, emissive, displacement)` paths.
    pub fn resolve_material_maps(
        &self,
        catalog_dir: &Path,
        id: &str,
    ) -> Result<ResolvedMaterialMapPaths> {
        let entry = self
            .assets
            .get(id)
            .with_context(|| format!("Material asset '{id}' not found in 3D asset catalog"))?;
        let base = match &entry.root {
            Some(r) => resolve_rel(catalog_dir, r),
            None => catalog_dir.to_path_buf(),
        };
        let maps = entry.maps.as_ref().cloned().unwrap_or_default();
        Ok(ResolvedMaterialMapPaths {
            root: base.clone(),
            albedo: maps.albedo.map(|p| resolve_rel(&base, &p)),
            normal: maps.normal.map(|p| resolve_rel(&base, &p)),
            orm: maps.orm.map(|p| resolve_rel(&base, &p)),
            emissive: maps.emissive.map(|p| resolve_rel(&base, &p)),
            displacement: maps.displacement.map(|p| resolve_rel(&base, &p)),
        })
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedMaterialMapPaths {
    pub root: PathBuf,
    pub albedo: Option<PathBuf>,
    pub normal: Option<PathBuf>,
    pub orm: Option<PathBuf>,
    pub emissive: Option<PathBuf>,
    pub displacement: Option<PathBuf>,
}

fn resolve_rel(base: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

/// Computes lowercase hex SHA-256 digest of a file on disk.
pub fn sha256_file_hex(path: &Path) -> Result<String> {
    let bytes =
        std::fs::read(path).with_context(|| format!("Failed reading file {}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(format!("{:x}", hasher.finalize()))
}

fn default_version() -> u32 {
    1
}
fn default_unknown() -> String {
    "unknown".into()
}
fn default_units() -> String {
    "meters".into()
}
fn default_up_axis() -> String {
    "Y".into()
}
fn default_one() -> f32 {
    1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_m9_catalog_yaml_and_resolves_paths() {
        let yaml = r#"
version: 1
assets:
  wet_asphalt_01:
    kind: material
    root: materials/wet_asphalt_01
    license: CC0
    meters_per_tile: 2.5
    quality: hero
    maps:
      albedo: albedo.png
      normal: normal.png
      orm: orm.png
  old_bench_01:
    kind: model
    path: models/old_bench_01.glb
    license: CC0
    units: meters
    up_axis: Y
    scale: 1.0
    quality: high
  overcast_street_01:
    kind: hdri
    path: hdri/overcast_street_01.hdr
    license: CC0
    quality: cinema
"#;
        let cat: Asset3dCatalog = serde_yaml::from_str(yaml).expect("parse catalog");
        assert_eq!(cat.version, 1);
        assert_eq!(cat.assets.len(), 3);
        let maps = cat
            .resolve_material_maps(Path::new("/tmp/assets"), "wet_asphalt_01")
            .expect("resolve maps");
        assert_eq!(
            maps.albedo.unwrap(),
            PathBuf::from("/tmp/assets/materials/wet_asphalt_01/albedo.png")
        );
        assert_eq!(
            cat.resolve_primary_path(Path::new("/tmp/assets"), "old_bench_01")
                .unwrap(),
            PathBuf::from("/tmp/assets/models/old_bench_01.glb")
        );
        assert!(cat.assets["wet_asphalt_01"].quality.is_hero_priority());
    }
}
