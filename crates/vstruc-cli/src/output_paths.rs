use anyhow::{Context, Result};
use clap::Subcommand;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

#[derive(Subcommand, Debug)]
pub enum OutAction {
    /// List project output folders and loose files under `out/`.
    List {
        #[arg(long, default_value = "out")]
        root: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Organize loose files and legacy verification folders under `out/` into per-project folders.
    Organize {
        #[arg(long, default_value = "out")]
        root: PathBuf,
        /// Actually move files (omit to preview dry-run plan without modifying disk).
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        json: bool,
    },
}

/// Sanitize a project or stem name into a safe single-segment directory/file slug.
pub fn slugify(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !ch.is_control() && !ch.is_whitespace() && ch != '/' && ch != '\\' && ch != '.' {
            out.push(ch);
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '_' || c == '-').to_string();
    if trimmed.is_empty() {
        "untitled".into()
    } else {
        trimmed
    }
}

/// Infer the logical project folder name from a script path or explicit `--project`.
pub fn infer_project_name(script: &Path, explicit: Option<&str>) -> String {
    if let Some(name) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return slugify(name);
    }
    let comps: Vec<String> = script
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => s.to_str().map(|s| s.to_string()),
            _ => None,
        })
        .collect();
    for pair in comps.windows(2) {
        if pair[0].eq_ignore_ascii_case("projects") {
            return slugify(&pair[1]);
        }
    }
    let stem = script
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    if matches!(
        stem.to_ascii_lowercase().as_str(),
        "script" | "tape" | "main" | "index"
    ) {
        if let Some(parent) = script
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .filter(|s| !matches!(s.to_ascii_lowercase().as_str(), "examples" | "projects"))
        {
            return slugify(parent);
        }
    }
    slugify(stem)
}

/// Default per-project render output path: `out/<project>/(renders|drafts)/<stem>[_draft].mp4`.
pub fn default_render_output(
    out_root: &Path,
    script: &Path,
    explicit_project: Option<&str>,
    draft: bool,
) -> PathBuf {
    let project = infer_project_name(script, explicit_project);
    let stem = slugify(
        script
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&project),
    );
    let bucket = if draft { "drafts" } else { "renders" };
    let file_name = if draft && !stem.ends_with("_draft") {
        format!("{stem}_draft.mp4")
    } else {
        format!("{stem}.mp4")
    };
    out_root.join(project).join(bucket).join(file_name)
}

/// Default per-project inspect contact-sheet path.
pub fn default_inspect_output(video: &Path, explicit_project: Option<&str>) -> PathBuf {
    let stem = slugify(
        video
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("preview"),
    );
    if let Some(proj) = explicit_project.map(str::trim).filter(|s| !s.is_empty()) {
        return PathBuf::from("out")
            .join(slugify(proj))
            .join("inspect")
            .join(format!("{stem}_sheet.png"));
    }
    // If video lives inside `<...>/<project>/(renders|drafts)/<file>`, put sheet in sibling `inspect/`.
    if let Some(parent) = video.parent() {
        if let Some(bucket) = parent.file_name().and_then(|s| s.to_str()) {
            if matches!(bucket, "renders" | "drafts") {
                if let Some(project_dir) = parent.parent() {
                    return project_dir
                        .join("inspect")
                        .join(format!("{stem}_sheet.png"));
                }
            }
        }
        if !parent.as_os_str().is_empty() {
            return parent.join(format!("{stem}_sheet.png"));
        }
    }
    PathBuf::from("out")
        .join(&stem)
        .join("inspect")
        .join(format!("{stem}_sheet.png"))
}

/// Default per-project fast-preview directory: `out/<project>/preview/<stem>/`.
pub fn default_preview_dir(
    out_root: &Path,
    script: &Path,
    explicit_project: Option<&str>,
) -> PathBuf {
    let project = infer_project_name(script, explicit_project);
    let stem = slugify(
        script
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&project),
    );
    out_root.join(project).join("preview").join(stem)
}

/// Default per-project QA report directory: `out/<project>/qa/<stem>`.
pub fn default_qa_report_dir(
    out_root: &Path,
    script: &Path,
    explicit_project: Option<&str>,
    draft: bool,
) -> PathBuf {
    let project = infer_project_name(script, explicit_project);
    let stem = slugify(
        script
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&project),
    );
    let leaf = if draft && !stem.ends_with("_draft") {
        format!("{stem}_draft")
    } else {
        stem
    };
    out_root.join(project).join("qa").join(leaf)
}

/// Default per-project audio output path: `out/<project>/audio/<stem>.wav`.
pub fn default_audio_output(
    out_root: &Path,
    explicit_project: Option<&str>,
    stem: &str,
) -> PathBuf {
    let project = explicit_project
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(slugify)
        .unwrap_or_else(|| "audio_lab".into());
    let clean_stem = slugify(stem);
    out_root
        .join(project)
        .join("audio")
        .join(format!("{clean_stem}.wav"))
}

pub fn ensure_parent_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed creating output directory {}", parent.display()))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
struct ProjectBucketSummary {
    project: String,
    renders: usize,
    drafts: usize,
    inspect: usize,
    qa: usize,
    audio: usize,
    other: usize,
}

#[derive(Debug, Clone, Serialize)]
struct OutListReport {
    root: PathBuf,
    projects: Vec<ProjectBucketSummary>,
    loose_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrganizeMove {
    pub from: PathBuf,
    pub to: PathBuf,
    pub category: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrganizeReport {
    pub root: PathBuf,
    pub applied: bool,
    pub moves: Vec<OrganizeMove>,
}

fn count_files_recursive(dir: &Path) -> usize {
    if !dir.exists() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0usize;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total += count_files_recursive(&p);
        } else if p.is_file() {
            total += 1;
        }
    }
    total
}

fn classify_legacy_entry(root: &Path, name: &str, is_dir: bool) -> Option<(PathBuf, &'static str)> {
    if name.starts_with('.') || name == "_archive" {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    if is_dir {
        // Keep well-known structured project folders in place if they match projects/<name>
        // or already have structured buckets; archive temporary scratch/verification dirs.
        let is_legacy_temp = lower.contains('-')
            || lower.contains('.')
            || matches!(lower.as_str(), "audit-01" | "xp-studio");
        if is_legacy_temp {
            return Some((root.join("_archive").join(name), "archive_dir"));
        }
        return None;
    }

    let path = Path::new(name);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .to_ascii_lowercase();

    if ext == "wav" || ext == "mp3" || ext == "flac" || ext == "ogg" {
        return Some((root.join("audio_lab").join("audio").join(name), "audio"));
    }
    if ext == "png" || ext == "jpg" || ext == "webp" {
        return Some((root.join("_archive").join("inspect").join(name), "inspect"));
    }

    // Group known project renders & drafts cleanly into `out/<project>/(renders|drafts)/`.
    let is_draft = stem.contains("draft");
    let bucket = if is_draft { "drafts" } else { "renders" };

    let project = if stem.starts_with("olympic_night_2008") {
        "olympic_night_2008"
    } else if stem.starts_with("memory_bread_analysis") {
        "memory_bread_analysis"
    } else if stem.starts_with("memory_bread") {
        "memory_bread"
    } else if stem.starts_with("huixian_tv") {
        "huixian_tv"
    } else if stem.starts_with("noir_moms_note") {
        "noir_moms_note"
    } else if stem.starts_with("subway_line4") {
        "subway_line4"
    } else if stem.starts_with("video_pip_demo") {
        "video_pip_demo"
    } else if stem.starts_with("wechat_midnight_rules") {
        "wechat_midnight_rules"
    } else if stem.starts_with("screenlife_2008_case") {
        "screenlife_2008_case"
    } else if stem.starts_with("style_") || stem.starts_with("analog_") {
        "analog_horror_suite"
    } else if stem.starts_with("xp_") {
        "xp_showcase"
    } else if stem.starts_with("smoke_") || stem.starts_with("demo_") {
        "_archive"
    } else {
        "_archive"
    };

    if project == "_archive" {
        Some((
            root.join("_archive").join(bucket).join(name),
            "archive_file",
        ))
    } else {
        Some((root.join(project).join(bucket).join(name), bucket))
    }
}

pub fn plan_organize_out(root: &Path) -> Result<Vec<OrganizeMove>> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut entries: Vec<_> = std::fs::read_dir(root)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());

    let mut moves = Vec::new();
    for entry in entries {
        let from = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let is_dir = from.is_dir();
        if let Some((to, category)) = classify_legacy_entry(root, &name, is_dir) {
            if from != to {
                moves.push(OrganizeMove {
                    from,
                    to,
                    category: category.to_string(),
                });
            }
        }
    }
    Ok(moves)
}

pub fn handle_out_command(action: OutAction) -> Result<()> {
    match action {
        OutAction::List { root, json } => {
            let mut projects = Vec::new();
            let mut loose_files = Vec::new();
            if root.exists() {
                let mut entries: Vec<_> =
                    std::fs::read_dir(&root)?.filter_map(|e| e.ok()).collect();
                entries.sort_by_key(|e| e.file_name());
                for entry in entries {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        continue;
                    }
                    let path = entry.path();
                    if path.is_dir() {
                        let renders = count_files_recursive(&path.join("renders"));
                        let drafts = count_files_recursive(&path.join("drafts"));
                        let inspect = count_files_recursive(&path.join("inspect"));
                        let qa = count_files_recursive(&path.join("qa"));
                        let audio = count_files_recursive(&path.join("audio"));
                        let total = count_files_recursive(&path);
                        let other = total.saturating_sub(renders + drafts + inspect + qa + audio);
                        projects.push(ProjectBucketSummary {
                            project: name,
                            renders,
                            drafts,
                            inspect,
                            qa,
                            audio,
                            other,
                        });
                    } else {
                        loose_files.push(name);
                    }
                }
            }
            let report = OutListReport {
                root,
                projects,
                loose_files,
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Output root: {}", report.root.display());
                println!("Project folders ({}):", report.projects.len());
                for p in &report.projects {
                    println!(
                        "  - {:<24} renders={} drafts={} inspect={} qa={} audio={} other={}",
                        p.project, p.renders, p.drafts, p.inspect, p.qa, p.audio, p.other
                    );
                }
                if !report.loose_files.is_empty() {
                    println!(
                        "Loose files in root ({}): {} (run `vstruc out organize --apply` to clean up)",
                        report.loose_files.len(),
                        report.loose_files.join(", ")
                    );
                }
            }
            Ok(())
        }
        OutAction::Organize { root, apply, json } => {
            let moves = plan_organize_out(&root)?;
            if apply {
                for m in &moves {
                    ensure_parent_dir(&m.to)?;
                    if m.to.exists() {
                        continue;
                    }
                    std::fs::rename(&m.from, &m.to).with_context(|| {
                        format!("Failed moving {} -> {}", m.from.display(), m.to.display())
                    })?;
                }
            }
            let report = OrganizeReport {
                root,
                applied: apply,
                moves,
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if report.moves.is_empty() {
                println!("{} is already cleanly organized.", report.root.display());
            } else {
                let verb = if apply { "Moved" } else { "Would move" };
                let mut by_cat: BTreeMap<&str, usize> = BTreeMap::new();
                for m in &report.moves {
                    *by_cat.entry(m.category.as_str()).or_default() += 1;
                    println!(
                        "  [{:<12}] {} -> {}",
                        m.category,
                        m.from.display(),
                        m.to.display()
                    );
                }
                println!(
                    "\n{verb} {} item(s) ({:?}).{}",
                    report.moves.len(),
                    by_cat,
                    if apply {
                        ""
                    } else {
                        " Re-run with `--apply` to execute."
                    }
                );
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_project_name_from_projects_path_and_fallback() {
        assert_eq!(
            infer_project_name(Path::new("projects/olympic_night_2008/ch01.yaml"), None),
            "olympic_night_2008"
        );
        assert_eq!(
            infer_project_name(Path::new("examples/xp_showcase.yaml"), None),
            "xp_showcase"
        );
        assert_eq!(
            infer_project_name(Path::new("custom_dir/script.yaml"), None),
            "custom_dir"
        );
        assert_eq!(
            infer_project_name(Path::new("examples/xp_showcase.yaml"), Some("My Film 01")),
            "my_film_01"
        );
    }

    #[test]
    fn builds_clean_per_project_paths() {
        let render = default_render_output(
            Path::new("out"),
            Path::new("projects/huixian_tv/tape.yaml"),
            None,
            false,
        );
        assert_eq!(render, PathBuf::from("out/huixian_tv/renders/tape.mp4"));

        let draft = default_render_output(
            Path::new("out"),
            Path::new("projects/huixian_tv/tape.yaml"),
            None,
            true,
        );
        assert_eq!(draft, PathBuf::from("out/huixian_tv/drafts/tape_draft.mp4"));

        let sheet = default_inspect_output(&render, None);
        assert_eq!(
            sheet,
            PathBuf::from("out/huixian_tv/inspect/tape_sheet.png")
        );

        let qa = default_qa_report_dir(
            Path::new("out"),
            Path::new("projects/huixian_tv/tape.yaml"),
            None,
            false,
        );
        assert_eq!(qa, PathBuf::from("out/huixian_tv/qa/tape"));
    }

    #[test]
    fn organizes_loose_files_non_destructively() {
        let tmp = std::env::temp_dir().join(format!("vstruc_out_org_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("xp-temp-123")).unwrap();
        std::fs::write(tmp.join("huixian_tv.mp4"), b"mp4").unwrap();
        std::fs::write(tmp.join("memory_bread_full_draft.mp4"), b"draft").unwrap();
        std::fs::write(tmp.join("sfx_news_stinger.wav"), b"wav").unwrap();

        let moves = plan_organize_out(&tmp).unwrap();
        assert_eq!(moves.len(), 4);
        assert!(moves
            .iter()
            .any(|m| m.to == tmp.join("huixian_tv/renders/huixian_tv.mp4")));
        assert!(moves
            .iter()
            .any(|m| m.to == tmp.join("memory_bread/drafts/memory_bread_full_draft.mp4")));
        assert!(moves
            .iter()
            .any(|m| m.to == tmp.join("audio_lab/audio/sfx_news_stinger.wav")));
        assert!(moves
            .iter()
            .any(|m| m.to == tmp.join("_archive/xp-temp-123")));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
