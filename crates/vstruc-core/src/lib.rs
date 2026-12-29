pub mod asset_catalog;
pub mod assets;
pub mod ir;
pub mod preset;
pub mod resolver;
pub mod scene3d;
pub mod validator;

pub use asset_catalog::{
    sha256_file_hex, Asset3dCatalog, Asset3dCatalogEntry, Asset3dKind, Asset3dMaterialMaps,
    ResolvedMaterialMapPaths,
};
pub use assets::{
    init_project_asset_library, normalize_asset_id, AssetKind, AssetLibraryManifest,
    AssetLibraryResolver, AssetManifestEntry, AssetScope, ResolvedAsset,
};
pub use ir::*;
pub use preset::{
    discover_installed_presets, export_preset_bundle, import_preset_bundle, validate_preset_id,
    AssetToBundle, BundledAssetRef, ExportPresetResult, ImportPresetResult, InstalledPresetInfo,
    PresetInstallScope, PresetKind, PresetPackageManifest, PRESET_SCHEMA_VERSION,
};
pub use resolver::{
    audit_audio_timeline, resolve_timeline, AudioOverlapIssue, AudioTimelineAudit,
    ResolvedAudioEvent, ResolvedClip, ResolvedTimeline,
};
pub use scene3d::*;
pub use validator::{validate_timeline, Diagnostic, DiagnosticSeverity, ValidationReport};
