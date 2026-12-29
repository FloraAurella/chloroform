use anyhow::{Context, Result};
use clap::Subcommand;
use serde::Serialize;
use std::path::{Path, PathBuf};
use vstruc_core::{
    discover_installed_presets, export_preset_bundle, import_preset_bundle,
    init_project_asset_library, AssetKind, AssetLibraryResolver, AssetToBundle, PresetInstallScope,
    PresetKind, PresetPackageManifest, PRESET_SCHEMA_VERSION,
};
use vstruc_pack_analog::resolve_template;
use vstruc_pack_analog::templates::default_template_search_dirs;

#[derive(Subcommand, Debug)]
pub enum PresetAction {
    /// List installed modular presets across project, workspace, and global scopes.
    List {
        #[arg(long)]
        project: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Export an analog channel template, screenlife desktop config, or custom YAML preset with its assets.
    Export {
        /// Preset ID (e.g. a built-in/custom channel id or name for exported preset).
        id: String,
        /// Output directory or `.vspreset` / `.tar.gz` archive path.
        #[arg(short, long)]
        output: PathBuf,
        /// Optional preset kind: analog_channel | screenlife_desktop | audio_pack | bundle.
        #[arg(long, default_value = "analog_channel")]
        kind: String,
        /// Optional YAML/JSON file containing custom payload (required for non-channel kinds unless already installed).
        #[arg(long)]
        from: Option<PathBuf>,
        /// Optional project directory to resolve referenced assets and templates from.
        #[arg(long)]
        project: Option<PathBuf>,
        /// Optional extra asset files to bundle in `kind:id=path` format (repeatable).
        #[arg(long = "asset")]
        extra_assets: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Import a modular preset directory or `.vspreset`/`.tar.gz` archive.
    Import {
        /// Source preset directory or `.vspreset` / `.tar.gz` archive.
        bundle: PathBuf,
        /// Install into a specific project directory (registers assets into `<project>/assets_lib/`).
        #[arg(long)]
        project: Option<PathBuf>,
        /// Install globally under `~/.vstruc/`.
        #[arg(long)]
        global: bool,
        /// Overwrite existing preset with the same ID.
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum LibAction {
    /// Initialize a project-local asset library (`<project>/assets_lib/`) with full built-in-equivalent permissions.
    Init {
        /// Target project directory.
        project_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// List all discovered assets across project, workspace, and global libraries.
    List {
        #[arg(long)]
        project: Option<PathBuf>,
        /// Optional filter: icon | wallpaper | bgm | ai_skin | os_theme | analog_template | prop
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

fn parse_preset_kind(raw: &str) -> Result<PresetKind> {
    match raw.trim().replace('-', "_").to_ascii_lowercase().as_str() {
        "analog" | "analog_channel" | "channel" => Ok(PresetKind::AnalogChannel),
        "screenlife" | "screenlife_desktop" | "desktop" => Ok(PresetKind::ScreenlifeDesktop),
        "audio" | "audio_pack" | "bgm" => Ok(PresetKind::AudioPack),
        "bundle" => Ok(PresetKind::Bundle),
        other => anyhow::bail!(
            "Unknown preset kind '{other}'. Valid: analog_channel, screenlife_desktop, audio_pack, bundle"
        ),
    }
}

fn parse_extra_asset_spec(spec: &str, base_dir: &Path) -> Result<AssetToBundle> {
    let (lhs, rhs) = spec
        .split_once('=')
        .with_context(|| format!("Invalid --asset '{spec}'. Expected `kind:id=path`"))?;
    let (kind_str, id_str) = lhs
        .split_once(':')
        .with_context(|| format!("Invalid --asset '{spec}'. Expected `kind:id=path`"))?;
    let kind = AssetKind::parse_str(kind_str)?;
    let p = PathBuf::from(rhs.trim());
    let source_path = if p.is_absolute() { p } else { base_dir.join(p) };
    Ok(AssetToBundle {
        id: id_str.trim().to_string(),
        kind,
        source_path,
    })
}

pub fn handle_preset_command(action: PresetAction) -> Result<()> {
    match action {
        PresetAction::List { project, json } => {
            let list = discover_installed_presets(project.as_deref());
            if json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else if list.is_empty() {
                println!("No custom modular presets installed yet. Export one with `vstruc preset export <id> -o <bundle.vspreset.tar.gz>`.");
            } else {
                println!("Installed modular presets ({}):", list.len());
                for p in list {
                    println!(
                        "  - {:<20} [{:?} | {:?}] v{} ({} assets) {}",
                        p.id, p.kind, p.scope, p.version, p.asset_count, p.name
                    );
                }
            }
            Ok(())
        }
        PresetAction::Export {
            id,
            output,
            kind,
            from,
            project,
            extra_assets,
            json,
        } => {
            let parsed_kind = parse_preset_kind(&kind)?;
            let base_dir = project
                .clone()
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
            let mut assets = Vec::new();
            for spec in &extra_assets {
                assets.push(parse_extra_asset_spec(spec, &base_dir)?);
            }

            let manifest = if let Some(from_path) = from {
                let raw = std::fs::read_to_string(&from_path)
                    .with_context(|| format!("Failed reading {}", from_path.display()))?;
                let payload: serde_json::Value = if from_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("json"))
                    .unwrap_or(false)
                {
                    serde_json::from_str(&raw)?
                } else {
                    let y: serde_yaml::Value = serde_yaml::from_str(&raw)?;
                    serde_json::to_value(y)?
                };
                PresetPackageManifest {
                    schema_version: PRESET_SCHEMA_VERSION,
                    id: id.clone(),
                    name: id.clone(),
                    kind: parsed_kind,
                    version: "1.0.0".into(),
                    description: format!("Exported from {}", from_path.display()),
                    tags: vec![],
                    payload,
                    bundled_assets: vec![],
                }
            } else if parsed_kind == PresetKind::AnalogChannel {
                let dirs = default_template_search_dirs(project.as_deref());
                let tmpl = resolve_template(&id, &dirs)?;
                if let Some(logo) = tmpl.station_bug.as_ref().and_then(|b| b.logo.as_ref()) {
                    let resolved = if logo.is_absolute() {
                        logo.clone()
                    } else {
                        base_dir.join(logo)
                    };
                    if resolved.is_file() {
                        assets.push(AssetToBundle {
                            id: format!("{}_logo", tmpl.id),
                            kind: AssetKind::Prop,
                            source_path: resolved,
                        });
                    }
                }
                PresetPackageManifest {
                    schema_version: PRESET_SCHEMA_VERSION,
                    id: tmpl.id.clone(),
                    name: tmpl.name.clone(),
                    kind: PresetKind::AnalogChannel,
                    version: "1.0.0".into(),
                    description: tmpl.description.clone(),
                    tags: vec![],
                    payload: serde_json::to_value(&tmpl)?,
                    bundled_assets: vec![],
                }
            } else {
                // Try finding an already-installed modular preset with this ID
                let installed = discover_installed_presets(project.as_deref());
                let found = installed
                    .into_iter()
                    .find(|p| p.id.eq_ignore_ascii_case(&id))
                    .with_context(|| {
                        format!("Preset '{id}' not found; pass `--from <yaml>` to export from a config file")
                    })?;
                let raw = std::fs::read_to_string(&found.manifest_path)?;
                serde_yaml::from_str(&raw)?
            };

            let res = export_preset_bundle(manifest, &assets, &output)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "Exported preset '{}' ({} bundled asset(s)) -> {}",
                    res.id,
                    res.bundled_assets,
                    res.output_path.display()
                );
            }
            Ok(())
        }
        PresetAction::Import {
            bundle,
            project,
            global,
            overwrite,
            json,
        } => {
            let (scope, base) = if let Some(pd) = project {
                (PresetInstallScope::Project, pd)
            } else if global {
                let home = std::env::var("HOME").context("HOME env var not set")?;
                (PresetInstallScope::Global, PathBuf::from(home))
            } else {
                (PresetInstallScope::Workspace, std::env::current_dir()?)
            };
            let res = import_preset_bundle(&bundle, scope, &base, overwrite)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "Imported preset '{}' ({:?}) into {:?} -> {} ({} asset(s) installed)",
                    res.id,
                    res.kind,
                    res.scope,
                    res.installed_manifest.display(),
                    res.installed_assets.len()
                );
            }
            Ok(())
        }
    }
}

pub fn handle_lib_command(action: LibAction) -> Result<()> {
    match action {
        LibAction::Init { project_dir, json } => {
            let lib_root = init_project_asset_library(&project_dir)?;
            if json {
                #[derive(Serialize)]
                struct InitOut {
                    library_root: PathBuf,
                    manifest: PathBuf,
                }
                println!(
                    "{}",
                    serde_json::to_string_pretty(&InitOut {
                        manifest: lib_root.join("library.yaml"),
                        library_root: lib_root,
                    })?
                );
            } else {
                println!(
                    "Initialized same-permission project asset library at {}",
                    lib_root.display()
                );
                println!("Drop custom SVGs/PNGs/MP3s/WAVs/YAML into icons/, wallpapers/, bgm/, skins/, templates/, or props/.");
            }
            Ok(())
        }
        LibAction::List {
            project,
            kind,
            json,
        } => {
            let parsed_kind = kind.as_deref().map(AssetKind::parse_str).transpose()?;
            let resolver = AssetLibraryResolver::for_project(project.as_deref(), None);
            let assets = resolver.list(parsed_kind);
            if json {
                println!("{}", serde_json::to_string_pretty(&assets)?);
            } else if assets.is_empty() {
                println!("No custom filesystem assets discovered. Run `vstruc lib init <project_dir>` to create a project-local asset library.");
            } else {
                println!("Discovered custom assets ({}):", assets.len());
                for a in assets {
                    println!(
                        "  - [{:?}] {:?} {:<22} -> {}",
                        a.scope,
                        a.kind,
                        a.id,
                        a.path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| "<builtin>".into())
                    );
                }
            }
            Ok(())
        }
    }
}
