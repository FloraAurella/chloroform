//! High-fidelity HTML/CSS AI UI rendering pipeline backed by a persistent Headless Chrome
//! CDP worker (`render_batch.mjs`) and deterministic SHA-256 disk caching.
//!
//! Renders Gemini 2026, Claude Desktop 2026, and ChatGPT 2026 UI surfaces at 2x Retina DPR
//! from `DesktopState` + live `ImeOverlayState`, returning both the cached PNG path and exact
//! CSS-pixel composer/caret coordinates so Rust can anchor native 2008 Sogou / macOS Pinyin
//! IME popups and cursors with pixel precision.

use crate::schema::{AiEvidenceCard, AiRenderer, AiSkin};
use crate::state::{AiEntry, DesktopState, ImeOverlayState};
use crate::widgets::draft_display;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

thread_local! {
    static ACTIVE_WEB_UI: RefCell<Option<WebUiScopeState>> = const { RefCell::new(None) };
}

struct WebUiScopeState {
    renderer: WebUiRenderer,
    fatal_error: Option<String>,
}

/// RAII guard binding a persistent Headless Chrome `WebUiRenderer` to the current compile thread.
/// Automatically shuts down the Chrome worker when dropped (even on early error return).
pub struct WebUiScope {
    prev: Option<WebUiScopeState>,
}

impl WebUiScope {
    pub fn enter(base_dir: PathBuf, cache_dir: PathBuf, enabled: bool, mode: AiRenderer) -> Self {
        let state = WebUiScopeState {
            renderer: WebUiRenderer::new(base_dir, cache_dir, enabled, mode),
            fatal_error: None,
        };
        let prev = ACTIVE_WEB_UI.with(|slot| slot.borrow_mut().replace(state));
        Self { prev }
    }

    pub fn finish(self) -> Result<()> {
        let fatal = ACTIVE_WEB_UI.with(|slot| {
            slot.borrow_mut()
                .as_mut()
                .and_then(|s| s.fatal_error.take())
        });
        // `self` drops here, cleanly shutting down Chrome and restoring previous slot.
        if let Some(msg) = fatal {
            return Err(anyhow!(msg));
        }
        Ok(())
    }
}

impl Drop for WebUiScope {
    fn drop(&mut self) {
        ACTIVE_WEB_UI.with(|slot| {
            *slot.borrow_mut() = self.prev.take();
        });
    }
}

/// Attempts to render the current AI UI surface via the thread-local Headless Chrome session.
/// Returns `None` when disabled or when `AiRenderer::Auto` gracefully falls back to Rust.
pub fn try_render_ai_surface(
    state: &DesktopState,
    ime: Option<&ImeOverlayState>,
    inner_w_px: f32,
    inner_h_px: f32,
    hide_traffic_lights: bool,
    anim: Option<WebAnimFrame>,
) -> Option<WebUiRenderResult> {
    ACTIVE_WEB_UI.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let scope = borrow.as_mut()?;
        match scope.renderer.render_ai_surface(
            state,
            ime,
            inner_w_px,
            inner_h_px,
            hide_traffic_lights,
            anim,
        ) {
            Ok(res) => res,
            Err(err) => {
                if scope.fatal_error.is_none() {
                    scope.fatal_error = Some(err.to_string());
                }
                None
            }
        }
    })
}

const TEMPLATE_VERSION: &str = "ai_ui_2026_v3";

#[derive(Debug, Clone, Copy)]
pub struct WebAnimFrame {
    pub anim_t: f32,
    pub anim_dur: f32,
    pub stream_progress: Option<f32>,
}

const EMBEDDED_TEXT_FILES: &[(&str, &str)] = &[
    (
        "index.html",
        include_str!("../assets/ai_ui_2026/index.html"),
    ),
    (
        "styles.css",
        include_str!("../assets/ai_ui_2026/styles.css"),
    ),
    (
        "gemini.css",
        include_str!("../assets/ai_ui_2026/gemini.css"),
    ),
    (
        "claude.css",
        include_str!("../assets/ai_ui_2026/claude.css"),
    ),
    (
        "chatgpt.css",
        include_str!("../assets/ai_ui_2026/chatgpt.css"),
    ),
    ("icons.js", include_str!("../assets/ai_ui_2026/icons.js")),
    ("scenes.js", include_str!("../assets/ai_ui_2026/scenes.js")),
    ("gemini.js", include_str!("../assets/ai_ui_2026/gemini.js")),
    ("claude.js", include_str!("../assets/ai_ui_2026/claude.js")),
    (
        "chatgpt.js",
        include_str!("../assets/ai_ui_2026/chatgpt.js"),
    ),
    (
        "preview.js",
        include_str!("../assets/ai_ui_2026/preview.js"),
    ),
    (
        "render_batch.mjs",
        include_str!("../assets/ai_ui_2026/render_batch.mjs"),
    ),
];

const EMBEDDED_AVATAR_PNG: &[u8] = include_bytes!("../assets/ai_ui_2026/avatar.png");

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CssBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CssCaret {
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebUiMetrics {
    pub width: f32,
    pub height: f32,
    pub composer: Option<CssBox>,
    pub draft: Option<CssBox>,
    pub caret: Option<CssCaret>,
}

#[derive(Debug, Clone)]
pub struct WebUiRenderResult {
    pub png_path: PathBuf,
    pub metrics: Option<WebUiMetrics>,
}

struct WebUiWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl WebUiWorker {
    fn spawn(ui_dir: &Path) -> Result<Self> {
        let script_path = ui_dir.join("render_batch.mjs");
        let mut child = Command::new("node")
            .arg(&script_path)
            .arg(ui_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .with_context(|| "Failed to spawn node for Headless Chrome AI UI renderer")?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| anyhow!("web_ui worker missing stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("web_ui worker missing stdout"))?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 1,
        })
    }

    fn render(
        &mut self,
        out_png: &Path,
        width: u32,
        height: u32,
        dpr: f32,
        state_json: &Value,
    ) -> Result<Option<WebUiMetrics>> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "id": id,
            "outPng": out_png,
            "width": width,
            "height": height,
            "dpr": dpr,
            "state": state_json,
        });
        serde_json::to_writer(&mut self.stdin, &req)?;
        self.stdin.write_all(b"\n")?;
        self.stdin.flush()?;

        let mut line = String::new();
        let n = self.stdout.read_line(&mut line)?;
        if n == 0 {
            return Err(anyhow!("Headless Chrome AI UI worker exited unexpectedly"));
        }
        let resp: Value = serde_json::from_str(line.trim())
            .with_context(|| format!("Invalid worker response: {}", line.trim()))?;
        if !resp.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            let msg = resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown worker error");
            return Err(anyhow!("Headless Chrome AI UI render failed: {msg}"));
        }
        let metrics = resp
            .get("metrics")
            .and_then(|m| serde_json::from_value::<WebUiMetrics>(m.clone()).ok());
        Ok(metrics)
    }
}

impl Drop for WebUiWorker {
    fn drop(&mut self) {
        // Ask node worker to gracefully shut down Chrome and delete its temp profile first.
        let _ = self.stdin.write_all(b"{\"cmd\":\"quit\"}\n");
        let _ = self.stdin.flush();
        for _ in 0..25 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Manages persistent Headless Chrome rendering + content-hash caching across a compile pass.
pub struct WebUiRenderer {
    base_dir: PathBuf,
    cache_dir: PathBuf,
    enabled: bool,
    required: bool,
    worker: Option<WebUiWorker>,
    worker_failed: bool,
    assets_ready: bool,
    mem_cache: HashMap<String, WebUiRenderResult>,
}

impl WebUiRenderer {
    pub fn new(base_dir: PathBuf, cache_dir: PathBuf, enabled: bool, mode: AiRenderer) -> Self {
        let abs_base = if base_dir.is_absolute() {
            base_dir
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(&base_dir))
                .unwrap_or(base_dir)
        };
        let abs_cache = if cache_dir.is_absolute() {
            cache_dir
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(&cache_dir))
                .unwrap_or(cache_dir)
        };
        let (eff_enabled, required) = match mode {
            AiRenderer::Rust => (false, false),
            AiRenderer::Web => (enabled, enabled),
            AiRenderer::Auto => (enabled, false),
        };
        Self {
            base_dir: abs_base,
            cache_dir: abs_cache,
            enabled: eff_enabled,
            required,
            worker: None,
            worker_failed: false,
            assets_ready: false,
            mem_cache: HashMap::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.enabled && (!self.worker_failed || self.required)
    }

    fn ui_dir(&self) -> PathBuf {
        self.cache_dir.join("ai_ui_2026")
    }

    fn frames_dir(&self) -> PathBuf {
        self.cache_dir.join("ai_ui_frames")
    }

    fn ensure_assets_materialized(&mut self) -> Result<PathBuf> {
        let dir = self.ui_dir();
        if self.assets_ready {
            return Ok(dir);
        }
        fs::create_dir_all(&dir)?;
        let stamp_path = dir.join(".version");
        let mut hasher = Sha256::new();
        hasher.update(TEMPLATE_VERSION.as_bytes());
        for (name, content) in EMBEDDED_TEXT_FILES {
            hasher.update(name.as_bytes());
            hasher.update(content.as_bytes());
        }
        hasher.update(EMBEDDED_AVATAR_PNG);
        let expected_stamp = format!("{:x}", hasher.finalize());

        let needs_write = fs::read_to_string(&stamp_path)
            .map(|s| s.trim() != expected_stamp)
            .unwrap_or(true);
        if needs_write {
            for (name, content) in EMBEDDED_TEXT_FILES {
                fs::write(dir.join(name), content)?;
            }
            fs::write(dir.join("avatar.png"), EMBEDDED_AVATAR_PNG)?;
            fs::write(&stamp_path, &expected_stamp)?;
        }
        self.assets_ready = true;
        Ok(dir)
    }

    /// Renders (or loads from content-hash cache) the HTML/CSS AI UI surface for the given state.
    /// Returns `Ok(None)` when disabled or gracefully falling back to Rust in `Auto` mode.
    pub fn render_ai_surface(
        &mut self,
        state: &DesktopState,
        ime: Option<&ImeOverlayState>,
        inner_w_px: f32,
        inner_h_px: f32,
        hide_traffic_lights: bool,
        anim: Option<WebAnimFrame>,
    ) -> Result<Option<WebUiRenderResult>> {
        if !self.is_active() {
            return Ok(None);
        }
        // Preserve legacy Gemini agent skin strictly on the legacy Rust renderer.
        if state.config.ai_skin == AiSkin::GeminiLegacy {
            return Ok(None);
        }

        let w = inner_w_px.round().clamp(300.0, 1920.0) as u32;
        let h = inner_h_px.round().clamp(240.0, 1280.0) as u32;
        let dpr = 2.0f32;
        let (state_json, local_files) =
            build_preview_state(state, ime, w, hide_traffic_lights, anim, &self.base_dir);
        let key = compute_cache_key(w, h, dpr, &state_json, &local_files);

        if let Some(cached) = self.mem_cache.get(&key) {
            return Ok(Some(cached.clone()));
        }

        let frames_dir = self.frames_dir();
        let out_png = frames_dir.join(format!("{key}.png"));
        let out_meta = frames_dir.join(format!("{key}.meta.json"));
        if out_png.is_file() && out_meta.is_file() {
            if let Ok(raw) = fs::read_to_string(&out_meta) {
                let metrics = serde_json::from_str::<WebUiMetrics>(&raw).ok();
                let res = WebUiRenderResult {
                    png_path: out_png,
                    metrics,
                };
                self.mem_cache.insert(key, res.clone());
                return Ok(Some(res));
            }
        }

        fs::create_dir_all(&frames_dir)?;
        let ui_dir = self.ensure_assets_materialized()?;

        if self.worker.is_none() {
            match WebUiWorker::spawn(&ui_dir) {
                Ok(worker) => self.worker = Some(worker),
                Err(err) => {
                    self.worker_failed = true;
                    if self.required {
                        return Err(err);
                    }
                    eprintln!(
                        "[vstruc] web AI UI unavailable ({err}); falling back to Rust renderer"
                    );
                    return Ok(None);
                }
            }
        }

        let render_res = self.worker.as_mut().expect("worker initialized").render(
            &out_png,
            w,
            h,
            dpr,
            &state_json,
        );

        match render_res {
            Ok(metrics) => {
                if let Some(ref m) = metrics {
                    let _ = fs::write(&out_meta, serde_json::to_string(m).unwrap_or_default());
                } else {
                    let _ = fs::write(&out_meta, "null");
                }
                let res = WebUiRenderResult {
                    png_path: out_png,
                    metrics,
                };
                self.mem_cache.insert(key, res.clone());
                Ok(Some(res))
            }
            Err(err) => {
                self.worker = None;
                self.worker_failed = true;
                if self.required {
                    return Err(err);
                }
                eprintln!("[vstruc] web AI UI render error ({err}); falling back to Rust renderer");
                Ok(None)
            }
        }
    }
}

fn compute_cache_key(
    w: u32,
    h: u32,
    dpr: f32,
    state_json: &Value,
    local_files: &[PathBuf],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(TEMPLATE_VERSION.as_bytes());
    for (name, content) in EMBEDDED_TEXT_FILES {
        hasher.update(name.as_bytes());
        hasher.update(content.as_bytes());
    }
    hasher.update(format!("{w}x{h}@{dpr:.2}").as_bytes());
    hasher.update(state_json.to_string().as_bytes());
    for p in local_files {
        hasher.update(p.to_string_lossy().as_bytes());
        if let Ok(meta) = fs::metadata(p) {
            hasher.update(meta.len().to_le_bytes());
            if let Ok(mt) = meta.modified() {
                if let Ok(dur) = mt.duration_since(std::time::UNIX_EPOCH) {
                    hasher.update(dur.as_secs().to_le_bytes());
                }
            }
        }
    }
    let hex = format!("{:x}", hasher.finalize());
    hex[..24].to_string()
}

fn resolve_local_image_url(
    path: &Path,
    base_dir: &Path,
    tracked: &mut Vec<PathBuf>,
) -> Option<String> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    };
    let canonical = fs::canonicalize(&abs).unwrap_or(abs);
    if !canonical.is_file() {
        return None;
    }
    tracked.push(canonical.clone());
    let encoded = url_encode_component(&canonical.to_string_lossy());
    Some(format!("/local?p={encoded}"))
}

fn url_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn parse_model_and_effort(skin: AiSkin, raw: &str) -> (String, &'static str) {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let effort = if lower.ends_with(" high") || trimmed.ends_with(" 高") || trimmed.ends_with("·高")
    {
        "high"
    } else if lower.ends_with(" medium") || trimmed.ends_with(" 中") || trimmed.ends_with("·中")
    {
        "medium"
    } else if lower.ends_with(" low") || trimmed.ends_with(" 低") || trimmed.ends_with("·低") {
        "low"
    } else {
        match skin {
            AiSkin::Gemini | AiSkin::GeminiLight => "low",
            _ => "high",
        }
    };
    let clean = trimmed
        .trim_end_matches(" High")
        .trim_end_matches(" high")
        .trim_end_matches(" Medium")
        .trim_end_matches(" medium")
        .trim_end_matches(" Low")
        .trim_end_matches(" low")
        .trim_end_matches("·高")
        .trim_end_matches(" 高")
        .trim_end_matches("·中")
        .trim_end_matches(" 中")
        .trim_end_matches("·低")
        .trim_end_matches(" 低")
        .trim()
        .to_string();
    let model = if clean.is_empty() {
        match skin {
            AiSkin::Claude | AiSkin::ClaudeDark => "Opus 5.6".into(),
            AiSkin::ChatGpt | AiSkin::ChatGptDark => "ChatGPT".into(),
            _ => "Gemini".into(),
        }
    } else {
        clean
    };
    (model, effort)
}

fn is_md_pipe_sep(line: &str) -> bool {
    let t = line.trim().trim_matches('|');
    let parts: Vec<&str> = t.split('|').map(str::trim).collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c == '-' || c == ':'))
}

fn split_md_pipe_row(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if !t.contains('|') {
        return None;
    }
    let cells: Vec<String> = t
        .trim_matches('|')
        .split('|')
        .map(|s| s.trim().to_string())
        .collect();
    (cells.len() >= 2).then_some(cells)
}

/// Converts a markdown string into structured `preview_2026` blocks (headings, lists, tables, quotes, code, paragraphs).
fn markdown_to_blocks(md: &str) -> Vec<Value> {
    let mut blocks = Vec::new();
    let mut lines = md.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim();
            let lang = if lang.is_empty() { "text" } else { lang };
            let mut code_lines = Vec::new();
            for next in lines.by_ref() {
                if next.trim().starts_with("```") {
                    break;
                }
                code_lines.push(next);
            }
            blocks.push(json!({
                "type": "code",
                "language": lang,
                "text": code_lines.join("\n"),
            }));
            continue;
        }
        // Markdown pipe table
        if trimmed.contains('|') && lines.peek().is_some_and(|nxt| is_md_pipe_sep(nxt)) {
            if let Some(headers) = split_md_pipe_row(trimmed) {
                lines.next(); // consume separator row
                let mut rows = Vec::new();
                while let Some(nxt) = lines.peek() {
                    let nt = nxt.trim();
                    if nt.is_empty() {
                        break;
                    }
                    if let Some(cells) = split_md_pipe_row(nt) {
                        rows.push(cells);
                        lines.next();
                    } else {
                        break;
                    }
                }
                blocks.push(json!({
                    "type": "table",
                    "headers": headers,
                    "rows": rows,
                }));
                continue;
            }
        }
        if let Some(q) = trimmed.strip_prefix("> ") {
            let mut q_lines = vec![q.trim().to_string()];
            while let Some(nxt) = lines.peek() {
                if let Some(more) = nxt.trim().strip_prefix("> ") {
                    q_lines.push(more.trim().to_string());
                    lines.next();
                } else {
                    break;
                }
            }
            blocks.push(json!({ "type": "quote", "text": q_lines.join("\n") }));
            continue;
        }
        if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            blocks.push(json!({ "type": "heading", "text": h.trim() }));
            continue;
        }
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            let mut items = vec![trimmed[2..].trim().to_string()];
            while let Some(next) = lines.peek() {
                let nt = next.trim();
                if nt.starts_with("- ") || nt.starts_with("* ") {
                    items.push(nt[2..].trim().to_string());
                    lines.next();
                } else {
                    break;
                }
            }
            blocks.push(json!({ "type": "ul", "items": items }));
            continue;
        }
        let mut para = vec![trimmed.to_string()];
        while let Some(next) = lines.peek() {
            let nt = next.trim();
            if nt.is_empty()
                || nt.starts_with('#')
                || nt.starts_with("- ")
                || nt.starts_with("* ")
                || nt.starts_with("> ")
                || nt.starts_with("```")
                || nt.contains('|')
            {
                break;
            }
            para.push(nt.to_string());
            lines.next();
        }
        blocks.push(json!({ "type": "p", "text": para.join("\n") }));
    }
    blocks
}

fn evidence_card_to_block(
    card: &AiEvidenceCard,
    skin: AiSkin,
    base_dir: &Path,
    tracked: &mut Vec<PathBuf>,
) -> Value {
    match card {
        AiEvidenceCard::GeneratedImage {
            prompt,
            image,
            model_label,
            aspect_label,
        } => {
            let src = resolve_local_image_url(image, base_dir, tracked);
            json!({
                "type": "image_result",
                "src": src,
                "alt": prompt,
                "prompt": prompt,
                "modelLabel": model_label,
                "aspectLabel": aspect_label,
            })
        }
        AiEvidenceCard::GeneratedAudio {
            title,
            voice_label,
            duration_label,
            script_preview,
        } => json!({
            "type": "audio_player",
            "title": title,
            "voiceLabel": voice_label,
            "current": "0:00",
            "duration": duration_label,
            "progress": 0.14,
            "scriptPreview": script_preview,
        }),
        AiEvidenceCard::WebSearchResults { query, sources } => json!({
            "type": "web_search",
            "query": query,
            "sources": sources,
        }),
        AiEvidenceCard::CodeExecution {
            language,
            code,
            output_lines,
            ..
        } => json!({
            "type": "code",
            "language": language,
            "text": code,
            "outputLines": output_lines,
        }),
        AiEvidenceCard::FileChip { filename, meta } => json!({
            "type": "file_chip",
            "filename": filename,
            "meta": meta,
        }),
        AiEvidenceCard::AlertBanner { title, body, .. } => json!({
            "type": "alert_banner",
            "title": title,
            "body": body,
        }),
        AiEvidenceCard::SuperResCompare {
            title,
            after_image,
            engine_label,
            findings,
            ..
        } => {
            let src = resolve_local_image_url(after_image, base_dir, tracked);
            json!({
                "type": "image_result",
                "src": src,
                "alt": title,
                "prompt": findings.join(" · "),
                "modelLabel": engine_label,
                "aspectLabel": "Super-Res",
            })
        }
        AiEvidenceCard::Timeline { title, entries } => {
            let items: Vec<String> = entries
                .iter()
                .map(|e| format!("**{}** — {}", e.time_label, e.lines.join(" ")))
                .collect();
            if matches!(skin, AiSkin::Claude | AiSkin::ClaudeDark) {
                json!({
                    "type": "artifact",
                    "title": title.as_deref().unwrap_or("时间线核验"),
                    "open": true,
                    "text": items.join("\n"),
                })
            } else {
                json!({ "type": "ul", "items": items })
            }
        }
        AiEvidenceCard::ChecklistStatus { title, items, .. } => {
            let rows: Vec<String> = items
                .iter()
                .map(|i| match i.time.as_deref() {
                    Some(t) if !t.is_empty() => format!("**[{t}]** {}", i.label),
                    _ => i.label.clone(),
                })
                .collect();
            json!({
                "type": "doc_card",
                "title": title,
                "lines": rows,
                "loading": false,
            })
        }
        AiEvidenceCard::Waveform {
            title, span_label, ..
        } => json!({
            "type": "audio_player",
            "title": title,
            "voiceLabel": "音频声纹分析",
            "duration": span_label.as_deref().unwrap_or("0:12"),
            "progress": 0.42,
        }),
        AiEvidenceCard::PhotoGrid { title, images } => {
            let first_src = images
                .first()
                .and_then(|img| resolve_local_image_url(&img.path, base_dir, tracked));
            json!({
                "type": "image_result",
                "src": first_src,
                "alt": title,
                "prompt": title,
                "modelLabel": "图库核验",
                "aspectLabel": format!("{} 张", images.len()),
            })
        }
        AiEvidenceCard::RouteMap {
            title,
            subtitle,
            footer,
            ..
        } => {
            let body = [
                subtitle.as_deref().unwrap_or(""),
                footer.as_deref().unwrap_or(""),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
            json!({
                "type": "alert_banner",
                "title": title,
                "body": body,
            })
        }
    }
}

/// Maps `DesktopState` + optional active `ImeOverlayState` to a `preview_2026` renderState JSON payload.
pub fn build_preview_state(
    state: &DesktopState,
    ime: Option<&ImeOverlayState>,
    inner_w_px: u32,
    hide_traffic_lights: bool,
    anim: Option<WebAnimFrame>,
    base_dir: &Path,
) -> (Value, Vec<PathBuf>) {
    let mut tracked_files = Vec::new();
    let skin = state.config.ai_skin;
    let app = match skin {
        AiSkin::Claude | AiSkin::ClaudeDark => "claude",
        AiSkin::ChatGpt | AiSkin::ChatGptDark => "chatgpt",
        AiSkin::Gemini | AiSkin::GeminiLight | AiSkin::GeminiLegacy => "gemini",
    };
    let theme = match skin {
        AiSkin::ChatGpt => "light",
        _ => "dark",
    };
    let show_sidebar = (inner_w_px >= 540 && state.config.ai_sidebar_expanded)
        || (inner_w_px >= 760 && !state.config.ai_header_model);
    let narrow = !show_sidebar;
    let (model, effort) = parse_model_and_effort(skin, &state.config.ai_model);

    let draft = ime.map(|i| draft_display(i, false)).unwrap_or_default();
    let show_caret = ime.is_some();
    let is_welcome = state.ai.entries.is_empty();

    let mut messages: Vec<Value> = Vec::new();
    let mut has_active_think = false;
    let mut has_tool_card = false;

    for entry in &state.ai.entries {
        match entry {
            AiEntry::UserMessage { text, .. } => {
                messages.push(json!({
                    "role": "user",
                    "content": text,
                }));
            }
            AiEntry::AssistantThink {
                seconds,
                thoughts,
                summary,
                tools,
                active,
            } => {
                if *active {
                    has_active_think = true;
                }
                if !tools.is_empty() {
                    has_tool_card = true;
                }
                let title = summary
                    .clone()
                    .unwrap_or_else(|| format!("Thinking · {seconds:.1}s"));
                let block = if app == "gemini" {
                    let mut items: Vec<Value> = thoughts
                        .iter()
                        .map(|t| json!({ "kind": "thought", "text": t }))
                        .collect();
                    let mut is_rolling_tool = false;
                    for tool in tools {
                        let lbl = tool.label.as_str();
                        let icon_kind = if lbl.contains("检索") || lbl.contains("搜索") {
                            "search"
                        } else if lbl.contains("代码")
                            || lbl.contains("沙盒")
                            || lbl.contains("Python")
                        {
                            is_rolling_tool = true;
                            "terminal"
                        } else if lbl.contains("图像")
                            || lbl.contains("Banana")
                            || lbl.contains("Imagen")
                        {
                            is_rolling_tool = true;
                            "banana"
                        } else {
                            "wrench"
                        };
                        let detail = tool
                            .detail
                            .as_deref()
                            .map(|d| format!(" · {d}"))
                            .unwrap_or_default();
                        items.push(json!({
                            "kind": icon_kind,
                            "text": format!("{}{detail}", tool.label),
                            "active": *active,
                        }));
                    }
                    json!({
                        "type": "tool_steps",
                        "running": *active,
                        "animated": *active && anim.is_some(),
                        "rolling": is_rolling_tool || tools.len() >= 2,
                        "open": *active,
                        "summary": if *active {
                            state.ai.processing_status.as_deref().unwrap_or("正在深入思考...")
                        } else {
                            title.as_str()
                        },
                        "items": items,
                    })
                } else {
                    let mut text_lines = thoughts.clone();
                    for tool in tools {
                        if let Some(d) = &tool.detail {
                            text_lines.push(format!("{} — {}", tool.label, d));
                        } else {
                            text_lines.push(tool.label.clone());
                        }
                    }
                    json!({
                        "type": "thinking",
                        "title": title,
                        "open": true,
                        "text": text_lines.join("\n"),
                    })
                };
                messages.push(json!({
                    "role": "assistant",
                    "streaming": *active,
                    "answerNow": *active,
                    "blocks": [block],
                }));
            }
            AiEntry::AssistantReply { segments, card, .. } => {
                let mut blocks = Vec::new();
                if let Some(c) = card {
                    has_tool_card = true;
                    blocks.push(evidence_card_to_block(
                        c,
                        skin,
                        base_dir,
                        &mut tracked_files,
                    ));
                }
                let joined = segments.join("\n\n");
                blocks.extend(markdown_to_blocks(&joined));
                if blocks.is_empty() {
                    blocks.push(json!({ "type": "p", "text": "" }));
                }
                // Merge into immediately preceding completed thinking turn when appropriate for cohesive bubbles
                let merge_prev = messages.last().is_some_and(|m| {
                    m.get("role").and_then(|v| v.as_str()) == Some("assistant")
                        && !m
                            .get("streaming")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false)
                });
                if merge_prev {
                    if let Some(last) = messages.last_mut() {
                        if let Some(arr) = last.get_mut("blocks").and_then(|v| v.as_array_mut()) {
                            arr.extend(blocks);
                            continue;
                        }
                    }
                }
                messages.push(json!({
                    "role": "assistant",
                    "blocks": blocks,
                }));
            }
        }
    }

    let view = if is_welcome { "welcome" } else { "chat" };
    let sub = if has_active_think {
        "thinking"
    } else if has_tool_card {
        "done"
    } else {
        "deep"
    };
    let account = if app == "chatgpt" {
        if show_sidebar || !is_welcome {
            "member"
        } else {
            "guest"
        }
    } else {
        "member"
    };

    let mut payload = json!({
        "app": app,
        "view": view,
        "sub": sub,
        "theme": theme,
        "narrow": narrow,
        "account": account,
        "user": state.config.user_name,
        "model": model,
        "effort": effort,
        "clean": true,
        "scroll": "bottom",
        "draft": draft,
        "showCaret": show_caret,
        "hideTrafficLights": hide_traffic_lights,
    });

    if let Some(af) = anim {
        payload["animT"] = json!((af.anim_t * 1000.0).round() / 1000.0);
        payload["animDur"] = json!((af.anim_dur * 1000.0).round() / 1000.0);
        if let Some(sp) = af.stream_progress {
            payload["streamProgress"] = json!((sp * 1000.0).round() / 1000.0);
        }
    }

    if !is_welcome {
        payload["messages"] = Value::Array(messages);
    } else if !state.ai.greeting.trim().is_empty() {
        payload["welcomeTitle"] = json!(state.ai.greeting);
        payload["welcomeSuggestions"] = json!([]);
    }

    (payload, tracked_files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::DesktopConfig;

    #[test]
    fn preview_state_maps_gemini_claude_chatgpt_and_tool_cards() {
        let mut cfg = DesktopConfig::default();
        cfg.ai_skin = AiSkin::Claude;
        cfg.ai_model = "Claude Opus 5.6 High".into();
        cfg.ai_sidebar_expanded = true;
        let mut st = DesktopState::new(cfg, "21:18".into());
        st.ai.entries.push(AiEntry::UserMessage {
            text: "帮我查一下时间".into(),
            timestamp: None,
            attachments: vec![],
        });
        st.ai.entries.push(AiEntry::AssistantReply {
            segments: vec!["### 结论\n- 晚了 **4 分钟**".into()],
            card: Some(AiEvidenceCard::WebSearchResults {
                query: "北站时刻表".into(),
                sources: vec!["铁路档案".into()],
            }),
            proactive_badge: None,
            animate_stream: false,
        });

        let (val, _) = build_preview_state(&st, None, 740, false, None, Path::new("."));
        assert_eq!(val["app"], "claude");
        assert_eq!(val["view"], "chat");
        assert_eq!(val["narrow"], false);
        assert_eq!(val["model"], "Claude Opus 5.6");
        assert_eq!(val["effort"], "high");
        assert_eq!(val["messages"].as_array().unwrap().len(), 2);
    }
}
