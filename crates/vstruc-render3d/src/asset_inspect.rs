//! M9.2 Pre-Render Offline Asset Inspection (`chl render3d inspect-assets <catalog.yaml>`).
//! Validates local models (GLB/glTF), PBR texture sets (albedo/normal/ORM), and Radiance `.hdr`
//! environment maps before rendering begins — failing fast on missing/corrupt/invalid assets.

use crate::gltf_loader::load_gltf_asset;
use crate::ibl::IblQualityConfig;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use vstruc_core::{
    sha256_file_hex, Asset3dCatalog, Asset3dCatalogEntry, Asset3dKind, Quality3dPreset,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetInspectStatus {
    Ok,
    Warning,
    Error,
    Missing,
    OverBudget,
    Unsupported,
}

impl AssetInspectStatus {
    pub fn severity_rank(self) -> u8 {
        match self {
            AssetInspectStatus::Ok => 0,
            AssetInspectStatus::Warning => 1,
            AssetInspectStatus::OverBudget => 2,
            AssetInspectStatus::Unsupported => 3,
            AssetInspectStatus::Missing => 4,
            AssetInspectStatus::Error => 5,
        }
    }

    pub fn merge(self, other: Self) -> Self {
        if other.severity_rank() > self.severity_rank() {
            other
        } else {
            self
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetInspectItemReport {
    pub id: String,
    pub kind: Asset3dKind,
    pub status: AssetInspectStatus,
    pub license: String,
    pub quality: String,
    pub hero: bool,
    pub resolved_paths: Vec<String>,
    pub sha256: BTreeMap<String, String>,
    pub messages: Vec<String>,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetInspectSummary {
    pub total: usize,
    pub ok: usize,
    pub warning: usize,
    pub error: usize,
    pub missing: usize,
    pub over_budget: usize,
    pub unsupported: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetInspectReport {
    pub catalog_path: String,
    pub version: u32,
    pub quality: String,
    pub has_failures: bool,
    pub summary: AssetInspectSummary,
    pub items: Vec<AssetInspectItemReport>,
}

fn max_texture_dim_for_quality(quality: Quality3dPreset) -> u32 {
    match quality {
        Quality3dPreset::Preview => 1024,
        Quality3dPreset::Standard => 2048,
        Quality3dPreset::Cinema | Quality3dPreset::Reference => 4096,
    }
}

/// Inspects every asset listed in `catalog_path` against the given `quality` budget.
pub fn inspect_asset_catalog(
    catalog_path: &Path,
    quality: Quality3dPreset,
) -> Result<AssetInspectReport> {
    let catalog = Asset3dCatalog::load(catalog_path)?;
    let catalog_dir = catalog_path.parent().unwrap_or_else(|| Path::new("."));

    let mut items = Vec::with_capacity(catalog.assets.len());
    let mut summary = AssetInspectSummary::default();

    for (id, entry) in &catalog.assets {
        let item = match entry.kind {
            Asset3dKind::Model | Asset3dKind::Vegetation => {
                inspect_model_entry(&catalog, catalog_dir, id, entry, quality)
            }
            Asset3dKind::Material | Asset3dKind::Decal => {
                inspect_material_entry(&catalog, catalog_dir, id, entry, quality)
            }
            Asset3dKind::Hdri => inspect_hdri_entry(&catalog, catalog_dir, id, entry, quality),
        };
        summary.total += 1;
        match item.status {
            AssetInspectStatus::Ok => summary.ok += 1,
            AssetInspectStatus::Warning => summary.warning += 1,
            AssetInspectStatus::Error => summary.error += 1,
            AssetInspectStatus::Missing => summary.missing += 1,
            AssetInspectStatus::OverBudget => summary.over_budget += 1,
            AssetInspectStatus::Unsupported => summary.unsupported += 1,
        }
        items.push(item);
    }

    let has_failures = summary.error > 0 || summary.missing > 0;
    Ok(AssetInspectReport {
        catalog_path: catalog_path.display().to_string(),
        version: catalog.version,
        quality: format!("{:?}", quality).to_ascii_lowercase(),
        has_failures,
        summary,
        items,
    })
}

fn inspect_model_entry(
    catalog: &Asset3dCatalog,
    catalog_dir: &Path,
    id: &str,
    entry: &Asset3dCatalogEntry,
    quality: Quality3dPreset,
) -> AssetInspectItemReport {
    let mut status = AssetInspectStatus::Ok;
    let mut messages = Vec::new();
    let mut sha_map = BTreeMap::new();
    let mut paths = Vec::new();

    let resolved = match catalog.resolve_primary_path(catalog_dir, id) {
        Ok(p) => p,
        Err(e) => {
            return AssetInspectItemReport {
                id: id.into(),
                kind: entry.kind,
                status: AssetInspectStatus::Error,
                license: entry.license.clone(),
                quality: format!("{:?}", entry.quality).to_ascii_lowercase(),
                hero: entry.hero || entry.quality.is_hero_priority(),
                resolved_paths: paths,
                sha256: sha_map,
                messages: vec![e.to_string()],
                details: serde_json::json!({}),
            };
        }
    };
    paths.push(resolved.display().to_string());

    if !resolved.exists() {
        return AssetInspectItemReport {
            id: id.into(),
            kind: entry.kind,
            status: AssetInspectStatus::Missing,
            license: entry.license.clone(),
            quality: format!("{:?}", entry.quality).to_ascii_lowercase(),
            hero: entry.hero || entry.quality.is_hero_priority(),
            resolved_paths: paths,
            sha256: sha_map,
            messages: vec![format!("Model file missing: {}", resolved.display())],
            details: serde_json::json!({}),
        };
    }

    if let Ok(digest) = sha256_file_hex(&resolved) {
        if let Some(expected) = &entry.sha256 {
            if !expected.eq_ignore_ascii_case(&digest) {
                status = status.merge(AssetInspectStatus::Error);
                messages.push(format!(
                    "SHA-256 mismatch: expected {expected}, actual {digest}"
                ));
            }
        }
        sha_map.insert("model".into(), digest);
    }

    let file_bytes = std::fs::metadata(&resolved).map(|m| m.len()).unwrap_or(0);
    let max_dim = max_texture_dim_for_quality(quality);

    // Inspect raw glTF document for unsupported alpha modes / extensions
    if let Ok((doc, _, _)) = gltf::import(&resolved) {
        for mat in doc.materials() {
            if mat.alpha_mode() == gltf::material::AlphaMode::Blend && mat.transmission().is_none()
            {
                status = status.merge(AssetInspectStatus::Unsupported);
                messages.push(format!(
                    "Material '{}' uses alphaMode=BLEND without KHR_materials_transmission (opaque/cutout or glass transmission recommended)",
                    mat.name().unwrap_or("unnamed")
                ));
            }
        }
        for ext in doc.extensions_required() {
            if !matches!(
                ext,
                "KHR_materials_emissive_strength"
                    | "KHR_materials_ior"
                    | "KHR_materials_transmission"
                    | "KHR_materials_volume"
                    | "KHR_texture_transform"
            ) {
                status = status.merge(AssetInspectStatus::Unsupported);
                messages.push(format!("Required glTF extension '{ext}' is not supported"));
            }
        }
    }

    let details = match load_gltf_asset(&resolved) {
        Ok(asset) => {
            let tri_count: usize = asset
                .primitives
                .iter()
                .map(|p| p.mesh.indices.len() / 3)
                .sum();
            let mut bmin = [f32::INFINITY; 3];
            let mut bmax = [f32::NEG_INFINITY; 3];
            for p in &asset.primitives {
                for axis in 0..3 {
                    bmin[axis] = bmin[axis].min(p.mesh.aabb_min[axis]);
                    bmax[axis] = bmax[axis].max(p.mesh.aabb_max[axis]);
                }
            }
            if !bmin[0].is_finite() {
                bmin = [0.0; 3];
                bmax = [0.0; 3];
            }

            let mut embedded_textures = Vec::new();
            for m in &asset.materials {
                for (slot, tex) in [
                    ("albedo", &m.albedo_tex),
                    ("normal", &m.normal_tex),
                    ("orm", &m.orm_tex),
                ] {
                    if tex.width > 1 || tex.height > 1 {
                        if tex.width > max_dim || tex.height > max_dim {
                            status = status.merge(AssetInspectStatus::OverBudget);
                            messages.push(format!(
                                "Material '{}' [{slot}] is {}x{}, exceeding {:?} budget {}px",
                                m.name, tex.width, tex.height, quality, max_dim
                            ));
                        }
                        embedded_textures.push(serde_json::json!({
                            "material": m.name,
                            "slot": slot,
                            "width": tex.width,
                            "height": tex.height,
                            "srgb": tex.srgb,
                        }));
                    }
                }
            }

            if let Some(budget_mb) = entry.memory_budget_mb {
                let file_mb = file_bytes as f32 / (1024.0 * 1024.0);
                if file_mb > budget_mb {
                    status = status.merge(AssetInspectStatus::OverBudget);
                    messages.push(format!(
                        "Model file size {:.2} MB exceeds memory_budget_mb {:.2} MB",
                        file_mb, budget_mb
                    ));
                }
            }

            serde_json::json!({
                "file_bytes": file_bytes,
                "nodes": asset.nodes.len(),
                "primitives": asset.primitives.len(),
                "triangles": tri_count,
                "materials": asset.materials.len().saturating_sub(1),
                "animations": asset.animations.len(),
                "skins": asset.skins.len(),
                "bounds_min": bmin,
                "bounds_max": bmax,
                "units": entry.units,
                "up_axis": entry.up_axis,
                "scale": entry.scale,
                "embedded_textures": embedded_textures,
            })
        }
        Err(e) => {
            status = status.merge(AssetInspectStatus::Error);
            messages.push(format!("Failed decoding GLB/glTF: {e:#}"));
            serde_json::json!({ "file_bytes": file_bytes })
        }
    };

    AssetInspectItemReport {
        id: id.into(),
        kind: entry.kind,
        status,
        license: entry.license.clone(),
        quality: format!("{:?}", entry.quality).to_ascii_lowercase(),
        hero: entry.hero || entry.quality.is_hero_priority(),
        resolved_paths: paths,
        sha256: sha_map,
        messages,
        details,
    }
}

fn inspect_material_entry(
    catalog: &Asset3dCatalog,
    catalog_dir: &Path,
    id: &str,
    entry: &Asset3dCatalogEntry,
    quality: Quality3dPreset,
) -> AssetInspectItemReport {
    let mut status = AssetInspectStatus::Ok;
    let mut messages = Vec::new();
    let mut sha_map = BTreeMap::new();
    let mut paths = Vec::new();
    let max_dim = max_texture_dim_for_quality(quality);

    let resolved = match catalog.resolve_material_maps(catalog_dir, id) {
        Ok(m) => m,
        Err(e) => {
            return AssetInspectItemReport {
                id: id.into(),
                kind: entry.kind,
                status: AssetInspectStatus::Error,
                license: entry.license.clone(),
                quality: format!("{:?}", entry.quality).to_ascii_lowercase(),
                hero: entry.hero || entry.quality.is_hero_priority(),
                resolved_paths: paths,
                sha256: sha_map,
                messages: vec![e.to_string()],
                details: serde_json::json!({}),
            };
        }
    };

    let mut maps_detail = serde_json::Map::new();
    let mut total_runtime_bytes: u64 = 0;

    let slots: [(&str, Option<&Path>, bool, &str); 5] = [
        ("albedo", resolved.albedo.as_deref(), true, "srgb"),
        ("normal", resolved.normal.as_deref(), false, "linear"),
        ("orm", resolved.orm.as_deref(), false, "linear"),
        ("emissive", resolved.emissive.as_deref(), true, "srgb"),
        (
            "displacement",
            resolved.displacement.as_deref(),
            false,
            "linear",
        ),
    ];

    for (slot_name, path_opt, _srgb, cs_label) in slots {
        let Some(p) = path_opt else {
            continue;
        };
        paths.push(p.display().to_string());
        if !p.exists() {
            status = status.merge(AssetInspectStatus::Missing);
            messages.push(format!("Missing {slot_name} texture: {}", p.display()));
            maps_detail.insert(
                slot_name.into(),
                serde_json::json!({ "path": p.display().to_string(), "status": "missing" }),
            );
            continue;
        }
        if let Ok(digest) = sha256_file_hex(p) {
            sha_map.insert(slot_name.into(), digest);
        }
        let file_bytes = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        match image::open(p) {
            Ok(dyn_img) => {
                let rgba = dyn_img.to_rgba8();
                let (w, h) = rgba.dimensions();
                total_runtime_bytes += (w as u64) * (h as u64) * 4;

                if w > max_dim || h > max_dim {
                    status = status.merge(AssetInspectStatus::OverBudget);
                    messages.push(format!(
                        "{slot_name} texture {}x{} exceeds {:?} budget {}px",
                        w, h, quality, max_dim
                    ));
                }

                // Channel semantics diagnostics
                let mut channel_note = String::new();
                if slot_name == "normal" {
                    let (mean_z, var_xy) = analyze_normal_map(&rgba);
                    if mean_z < 0.52 {
                        status = status.merge(AssetInspectStatus::Warning);
                        messages.push(format!(
                            "normal map has low/inverted Z mean ({mean_z:.2}); expected tangent-space blue-dominant normal map"
                        ));
                    } else if var_xy < 1e-5 {
                        status = status.merge(AssetInspectStatus::Warning);
                        messages
                            .push("normal map appears completely flat (zero XY variation)".into());
                    }
                    channel_note = format!("mean_z={mean_z:.3}, xy_var={var_xy:.5}");
                } else if slot_name == "orm" {
                    let (mean_r, mean_g, mean_b) = analyze_orm_map(&rgba);
                    if mean_r < 0.05 {
                        status = status.merge(AssetInspectStatus::Warning);
                        messages.push(format!(
                            "ORM red channel (AO) average is {mean_r:.3} (nearly black); verify R=AO, G=roughness, B=metallic"
                        ));
                    }
                    if mean_g < 0.01 {
                        status = status.merge(AssetInspectStatus::Warning);
                        messages
                            .push("ORM green channel (roughness) is near zero everywhere".into());
                    }
                    channel_note =
                        format!("mean_ao(R)={mean_r:.3}, mean_rough(G)={mean_g:.3}, mean_metal(B)={mean_b:.3}");
                } else if slot_name == "displacement" {
                    status = status.merge(AssetInspectStatus::Warning);
                    messages.push(
                        "Independent displacement map detected; M9 validates & tracks it, geometric displacement is planned for M10/M11".into(),
                    );
                }

                maps_detail.insert(
                    slot_name.into(),
                    serde_json::json!({
                        "path": p.display().to_string(),
                        "width": w,
                        "height": h,
                        "file_bytes": file_bytes,
                        "runtime_bytes": (w as u64) * (h as u64) * 4,
                        "color_space": cs_label,
                        "channel_check": channel_note,
                    }),
                );
            }
            Err(e) => {
                status = status.merge(AssetInspectStatus::Error);
                messages.push(format!(
                    "Failed decoding {slot_name} image {}: {e}",
                    p.display()
                ));
                maps_detail.insert(
                    slot_name.into(),
                    serde_json::json!({ "path": p.display().to_string(), "error": e.to_string() }),
                );
            }
        }
    }

    if maps_detail.is_empty() {
        status = status.merge(AssetInspectStatus::Error);
        messages.push("Material entry declares no texture maps under `maps:`".into());
    }

    if let Some(budget_mb) = entry.memory_budget_mb {
        let rt_mb = total_runtime_bytes as f32 / (1024.0 * 1024.0);
        if rt_mb > budget_mb {
            status = status.merge(AssetInspectStatus::OverBudget);
            messages.push(format!(
                "Material decoded RGBA memory {:.2} MB exceeds memory_budget_mb {:.2} MB",
                rt_mb, budget_mb
            ));
        }
    }

    AssetInspectItemReport {
        id: id.into(),
        kind: entry.kind,
        status,
        license: entry.license.clone(),
        quality: format!("{:?}", entry.quality).to_ascii_lowercase(),
        hero: entry.hero || entry.quality.is_hero_priority(),
        resolved_paths: paths,
        sha256: sha_map,
        messages,
        details: serde_json::json!({
            "meters_per_tile": entry.meters_per_tile,
            "total_runtime_bytes": total_runtime_bytes,
            "maps": maps_detail,
        }),
    }
}

fn inspect_hdri_entry(
    catalog: &Asset3dCatalog,
    catalog_dir: &Path,
    id: &str,
    entry: &Asset3dCatalogEntry,
    quality: Quality3dPreset,
) -> AssetInspectItemReport {
    let mut status = AssetInspectStatus::Ok;
    let mut messages = Vec::new();
    let mut sha_map = BTreeMap::new();
    let mut paths = Vec::new();

    let resolved = match catalog.resolve_primary_path(catalog_dir, id) {
        Ok(p) => p,
        Err(e) => {
            return AssetInspectItemReport {
                id: id.into(),
                kind: entry.kind,
                status: AssetInspectStatus::Error,
                license: entry.license.clone(),
                quality: format!("{:?}", entry.quality).to_ascii_lowercase(),
                hero: entry.hero || entry.quality.is_hero_priority(),
                resolved_paths: paths,
                sha256: sha_map,
                messages: vec![e.to_string()],
                details: serde_json::json!({}),
            };
        }
    };
    paths.push(resolved.display().to_string());

    if !resolved.exists() {
        return AssetInspectItemReport {
            id: id.into(),
            kind: entry.kind,
            status: AssetInspectStatus::Missing,
            license: entry.license.clone(),
            quality: format!("{:?}", entry.quality).to_ascii_lowercase(),
            hero: entry.hero || entry.quality.is_hero_priority(),
            resolved_paths: paths,
            sha256: sha_map,
            messages: vec![format!("HDRI file missing: {}", resolved.display())],
            details: serde_json::json!({}),
        };
    }

    if let Ok(digest) = sha256_file_hex(&resolved) {
        if let Some(expected) = &entry.sha256 {
            if !expected.eq_ignore_ascii_case(&digest) {
                status = status.merge(AssetInspectStatus::Error);
                messages.push(format!(
                    "SHA-256 mismatch: expected {expected}, actual {digest}"
                ));
            }
        }
        sha_map.insert("hdri".into(), digest);
    }

    let file_bytes = std::fs::metadata(&resolved).map(|m| m.len()).unwrap_or(0);
    let ibl_cfg = IblQualityConfig::from_preset(quality);
    // Estimate RGBA16F cubemap VRAM (env + irr + prefilter mip chain)
    let env_vram = (ibl_cfg.env_size as u64) * (ibl_cfg.env_size as u64) * 6 * 8;
    let irr_vram = (ibl_cfg.irr_size as u64) * (ibl_cfg.irr_size as u64) * 6 * 8;
    let pref_vram =
        ((ibl_cfg.prefilter_size as u64) * (ibl_cfg.prefilter_size as u64) * 6 * 8 * 4) / 3;
    let est_ibl_vram_mb = (env_vram + irr_vram + pref_vram) as f64 / (1024.0 * 1024.0);

    let details = match image::open(&resolved) {
        Ok(img) => {
            let rgb32 = img.into_rgb32f();
            let (w, h) = rgb32.dimensions();
            let aspect = w as f32 / h.max(1) as f32;
            let is_equirect = (aspect - 2.0).abs() <= 0.15;
            if !is_equirect {
                status = status.merge(AssetInspectStatus::Warning);
                messages.push(format!(
                    "HDRI aspect ratio is {aspect:.2}:1 ({w}x{h}); expected 2:1 equirectangular lat-long"
                ));
            }

            let mut min_l = f32::INFINITY;
            let mut max_l = 0.0f32;
            let mut sum_l = 0.0f64;
            let mut count = 0u64;
            let stride = ((w * h) / 4096).max(1) as usize;
            for (idx, px) in rgb32.pixels().enumerate() {
                if idx % stride != 0 {
                    continue;
                }
                let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
                if l.is_finite() && l >= 0.0 {
                    if l > 1e-6 {
                        min_l = min_l.min(l);
                    }
                    max_l = max_l.max(l);
                    sum_l += l as f64;
                    count += 1;
                }
            }
            let mean_l = if count > 0 { sum_l / count as f64 } else { 0.0 };
            let ev_range = if min_l.is_finite() && max_l > min_l {
                (max_l / min_l).log2()
            } else {
                0.0
            };

            serde_json::json!({
                "file_bytes": file_bytes,
                "width": w,
                "height": h,
                "aspect_ratio": (aspect * 100.0).round() / 100.0,
                "is_equirectangular": is_equirect,
                "min_luminance": if min_l.is_finite() { min_l } else { 0.0 },
                "max_luminance": max_l,
                "mean_luminance": mean_l,
                "dynamic_range_ev": (ev_range * 100.0).round() / 100.0,
                "projected_ibl": {
                    "env_size": ibl_cfg.env_size,
                    "irradiance_size": ibl_cfg.irr_size,
                    "prefilter_size": ibl_cfg.prefilter_size,
                    "prefilter_mips": ibl_cfg.prefilter_mips,
                    "estimated_vram_mb": (est_ibl_vram_mb * 100.0).round() / 100.0,
                }
            })
        }
        Err(e) => {
            status = status.merge(AssetInspectStatus::Error);
            messages.push(format!("Failed decoding HDRI {}: {e}", resolved.display()));
            serde_json::json!({ "file_bytes": file_bytes })
        }
    };

    AssetInspectItemReport {
        id: id.into(),
        kind: entry.kind,
        status,
        license: entry.license.clone(),
        quality: format!("{:?}", entry.quality).to_ascii_lowercase(),
        hero: entry.hero || entry.quality.is_hero_priority(),
        resolved_paths: paths,
        sha256: sha_map,
        messages,
        details,
    }
}

fn analyze_normal_map(rgba: &image::RgbaImage) -> (f32, f32) {
    let total = (rgba.width() * rgba.height()).max(1) as usize;
    let step = (total / 4096).max(1);
    let raw = rgba.as_raw();
    let mut sum_z = 0.0f64;
    let mut sum_xy2 = 0.0f64;
    let mut n = 0u64;
    let mut i = 0usize;
    while i < total {
        let o = i * 4;
        let nx = raw[o] as f64 / 255.0 * 2.0 - 1.0;
        let ny = raw[o + 1] as f64 / 255.0 * 2.0 - 1.0;
        let nz = raw[o + 2] as f64 / 255.0;
        sum_z += nz;
        sum_xy2 += nx * nx + ny * ny;
        n += 1;
        i += step;
    }
    let cnt = n.max(1) as f64;
    ((sum_z / cnt) as f32, (sum_xy2 / cnt) as f32)
}

fn analyze_orm_map(rgba: &image::RgbaImage) -> (f32, f32, f32) {
    let total = (rgba.width() * rgba.height()).max(1) as usize;
    let step = (total / 4096).max(1);
    let raw = rgba.as_raw();
    let mut sr = 0.0f64;
    let mut sg = 0.0f64;
    let mut sb = 0.0f64;
    let mut n = 0u64;
    let mut i = 0usize;
    while i < total {
        let o = i * 4;
        sr += raw[o] as f64 / 255.0;
        sg += raw[o + 1] as f64 / 255.0;
        sb += raw[o + 2] as f64 / 255.0;
        n += 1;
        i += step;
    }
    let cnt = n.max(1) as f64;
    ((sr / cnt) as f32, (sg / cnt) as f32, (sb / cnt) as f32)
}
