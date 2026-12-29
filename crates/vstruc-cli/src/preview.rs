//! Fast Preview Mode (`chl preview <script>`):
//! Renders a handful of key representative frames + exact per-clip timing breakdown in ~1 second
//! WITHOUT encoding an MP4 or mixing audio, producing:
//!   1. A labeled high-contrast contact-sheet PNG (`preview_sheet.png`) for instant AI/human check;
//!   2. Individual keyframe PNGs (`frames/01_<clip_id>.png`...) for detailed inspection;
//!   3. A self-contained offline interactive `preview.html` storyboard with proportional timeline
//!      bar and click-to-zoom lightbox so human users can visually confirm pacing & framing;
//!   4. Structured `--json` report (with full clip timings + Screenlife text-first lint warnings).

use crate::output_paths::{default_preview_dir, slugify};
use anyhow::{bail, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use vstruc_core::resolver::{AudioEventKey, ProbedAudio};
use vstruc_core::{resolve_timeline, AudioSource, Diagnostic, ResolvedTimeline, Timeline};
use vstruc_render::{
    build_preview_contact_sheet, render_preview_frames, save_preview_frame_png,
    PreviewSampleRequest,
};

#[derive(Debug, Clone)]
pub struct FastPreviewOptions {
    pub script: PathBuf,
    pub output: Option<PathBuf>,
    pub project: Option<String>,
    pub frames: usize,
    pub cols: Option<u32>,
    pub width: Option<u32>,
    pub full_res: bool,
    pub pos: f32,
    pub clips: Vec<String>,
    pub at: Vec<f32>,
    pub web_ui: bool,
    pub probe_audio: bool,
    pub no_html: bool,
    pub open: bool,
    pub json: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewClipTiming {
    pub index: usize,
    pub clip_id: String,
    pub start_sec: f32,
    pub end_sec: f32,
    pub duration_sec: f32,
    pub sampled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewSampleInfo {
    pub index: usize,
    pub clip_idx: usize,
    pub clip_id: String,
    pub timestamp_sec: f32,
    pub clip_start_sec: f32,
    pub clip_end_sec: f32,
    pub clip_duration_sec: f32,
    pub frame_png: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FastPreviewReport {
    pub script: PathBuf,
    pub title: String,
    pub timing_mode: String,
    pub preview_sheet: PathBuf,
    pub sheet_width: u32,
    pub sheet_height: u32,
    pub preview_html: Option<PathBuf>,
    pub preview_dir: PathBuf,
    pub source_width: u32,
    pub source_height: u32,
    pub preview_width: u32,
    pub preview_height: u32,
    pub fps: u32,
    pub total_duration_sec: f32,
    pub total_clips: usize,
    pub sampled_count: usize,
    pub wall_ms: u128,
    pub render_ms: u128,
    pub samples: Vec<PreviewSampleInfo>,
    pub clips: Vec<PreviewClipTiming>,
    pub lint_warnings: Vec<Diagnostic>,
}

/// Fast pure-Rust duration estimator for TTS events when `--probe-audio` is off (0 ms).
pub fn estimate_audio_durations(
    timeline: &Timeline,
) -> (HashMap<AudioEventKey, ProbedAudio>, bool) {
    let mut map = HashMap::new();
    let mut used_estimate = false;
    for clip in &timeline.clips {
        for (idx, ev) in clip.audio_events.iter().enumerate() {
            if let AudioSource::Tts { text, rate, .. } = &ev.source {
                used_estimate = true;
                let cjk_chars = text
                    .chars()
                    .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_punctuation())
                    .count();
                let words = text.split_whitespace().count();
                let is_mostly_cjk = text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
                let base_sec = if is_mostly_cjk {
                    (cjk_chars as f32 / 4.2).max(0.8)
                } else {
                    (words.max(1) as f32 / 2.6).max(0.8)
                };
                // Apply optional rate adjustment (e.g. "+10%" or "-12%")
                let rate_factor = parse_rate_factor(rate.as_deref());
                map.insert(
                    (clip.id.clone(), idx),
                    ProbedAudio {
                        duration_sec: (base_sec / rate_factor).max(0.6),
                        wav_path: None,
                    },
                );
            }
        }
    }
    (map, used_estimate)
}

fn parse_rate_factor(rate: Option<&str>) -> f32 {
    let Some(r) = rate.map(str::trim) else {
        return 1.0;
    };
    if let Some(pct) = r.strip_suffix('%') {
        if let Ok(v) = pct.parse::<f32>() {
            return (1.0 + v / 100.0).clamp(0.5, 2.0);
        }
    }
    1.0
}

fn is_micro_transition_clip(clip_id: &str, duration_sec: f32) -> bool {
    let lower = clip_id.to_ascii_lowercase();
    if lower.ends_with("_pan") || lower.contains("_composer_click") {
        return true;
    }
    if duration_sec <= 0.65
        && (lower.ends_with("_click")
            || lower.contains("_nudge_")
            || lower.contains("_open_")
            || lower.contains("_close_")
            || lower.ends_with("_input_1"))
    {
        return true;
    }
    false
}

/// Selects representative frames across the timeline according to `--at`, `--clips`, or smart auto sampling.
pub fn select_preview_samples(
    resolved: &ResolvedTimeline,
    frames: usize,
    pos: f32,
    clip_filters: &[String],
    at_secs: &[f32],
) -> Vec<PreviewSampleRequest> {
    if resolved.clips.is_empty() || resolved.total_frames == 0 {
        return Vec::new();
    }
    let fps = resolved.timeline.spec.fps.max(1) as f32;
    let clamped_pos = pos.clamp(0.0, 0.99);

    // Mode 1: Exact timestamps (`--at 1.5,8.0,15.2`)
    if !at_secs.is_empty() {
        let mut out = Vec::with_capacity(at_secs.len());
        for &sec in at_secs {
            let target_frame =
                ((sec.max(0.0) * fps).round() as u32).min(resolved.total_frames.saturating_sub(1));
            let clip_idx = resolved
                .clips
                .iter()
                .position(|c| target_frame >= c.start_frame && target_frame < c.end_frame)
                .unwrap_or(resolved.clips.len() - 1);
            let rc = &resolved.clips[clip_idx];
            let local_frame = target_frame
                .saturating_sub(rc.start_frame)
                .min(rc.frame_count.saturating_sub(1));
            out.push(PreviewSampleRequest {
                clip_idx,
                local_frame,
                global_frame: rc.start_frame + local_frame,
            });
        }
        return out;
    }

    // Mode 2: Explicit clip IDs / substrings (`--clips s01_text_card,table`)
    if !clip_filters.is_empty() {
        let mut matched: Vec<usize> = Vec::new();
        for filt in clip_filters {
            let f_low = filt.trim().to_ascii_lowercase();
            if f_low.is_empty() {
                continue;
            }
            for (ci, rc) in resolved.clips.iter().enumerate() {
                if rc.clip.id.to_ascii_lowercase().contains(&f_low) && !matched.contains(&ci) {
                    matched.push(ci);
                }
            }
        }
        return matched
            .into_iter()
            .map(|clip_idx| sample_clip_at(&resolved.clips[clip_idx], clip_idx, clamped_pos))
            .collect();
    }

    // Mode 3: Smart representative sampling across substantive clips
    let substantive: Vec<usize> = resolved
        .clips
        .iter()
        .enumerate()
        .filter(|(_, rc)| !is_micro_transition_clip(&rc.clip.id, rc.duration_sec))
        .map(|(i, _)| i)
        .collect();
    let pool: Vec<usize> = if substantive.is_empty() {
        (0..resolved.clips.len()).collect()
    } else {
        substantive
    };

    let target_n = frames.max(1).min(pool.len());
    let chosen: Vec<usize> = if target_n >= pool.len() {
        pool
    } else if target_n == 1 {
        vec![pool[pool.len() / 2]]
    } else {
        (0..target_n)
            .map(|k| {
                let idx = (k * (pool.len() - 1) + (target_n - 1) / 2) / (target_n - 1);
                pool[idx.min(pool.len() - 1)]
            })
            .collect()
    };

    chosen
        .into_iter()
        .map(|clip_idx| sample_clip_at(&resolved.clips[clip_idx], clip_idx, clamped_pos))
        .collect()
}

fn sample_clip_at(
    rc: &vstruc_core::ResolvedClip,
    clip_idx: usize,
    pos: f32,
) -> PreviewSampleRequest {
    let last = rc.frame_count.saturating_sub(1);
    let local_frame = ((last as f32 * pos).round() as u32).min(last);
    PreviewSampleRequest {
        clip_idx,
        local_frame,
        global_frame: rc.start_frame + local_frame,
    }
}

fn fmt_mmss(sec: f32) -> String {
    let s = sec.max(0.0);
    let mins = (s / 60.0).floor() as u32;
    let rem = s - mins as f32 * 60.0;
    format!("{mins:02}:{rem:04.1}")
}

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn write_preview_html(
    html_path: &Path,
    report: &FastPreviewReport,
    frame_rel_paths: &[String],
    sheet_rel: &str,
) -> Result<()> {
    let mut timeline_bars = String::new();
    let total = report.total_duration_sec.max(0.1);
    for c in &report.clips {
        let pct = ((c.duration_sec / total) * 100.0).max(0.4);
        let cls = if c.sampled { "bar sampled" } else { "bar" };
        let jump_attr = if c.sampled {
            format!(r#" data-clip="{}""#, esc_html(&c.clip_id))
        } else {
            String::new()
        };
        timeline_bars.push_str(&format!(
            r#"<div class="{cls}" style="width:{pct:.3}%"{jump_attr} title="{} · {} → {} ({:.2}s)"></div>"#,
            esc_html(&c.clip_id),
            fmt_mmss(c.start_sec),
            fmt_mmss(c.end_sec),
            c.duration_sec
        ));
    }

    let mut cards_html = String::new();
    for (i, s) in report.samples.iter().enumerate() {
        let img_src = frame_rel_paths
            .get(i)
            .map(String::as_str)
            .unwrap_or(sheet_rel);
        cards_html.push_str(&format!(
            r#"<article class="card" id="clip-{clip_slug}" data-idx="{i}">
  <div class="thumb" onclick="openLightbox({i})">
    <img src="{src}" alt="{clip}" loading="lazy">
    <span class="badge">#{num:02}</span>
    <span class="time-pill">{ts}</span>
  </div>
  <div class="meta">
    <div class="clip-id">{clip}</div>
    <div class="span">{s0} → {s1} <b>({dur:.2}s)</b></div>
  </div>
</article>
"#,
            clip_slug = esc_html(&slugify(&s.clip_id)),
            src = esc_html(img_src),
            clip = esc_html(&s.clip_id),
            num = i + 1,
            ts = fmt_mmss(s.timestamp_sec),
            s0 = fmt_mmss(s.clip_start_sec),
            s1 = fmt_mmss(s.clip_end_sec),
            dur = s.clip_duration_sec,
        ));
    }

    let mut table_rows = String::new();
    for c in &report.clips {
        let tag = if c.sampled {
            r#"<span class="tag on">已抽帧</span>"#
        } else {
            r#"<span class="tag">略过</span>"#
        };
        table_rows.push_str(&format!(
            "<tr><td>{:02}</td><td><code>{}</code></td><td>{}</td><td>{}</td><td><b>{:.2}s</b></td><td>{}</td></tr>\n",
            c.index + 1,
            esc_html(&c.clip_id),
            fmt_mmss(c.start_sec),
            fmt_mmss(c.end_sec),
            c.duration_sec,
            tag
        ));
    }

    let lint_html = if report.lint_warnings.is_empty() {
        r#"<div class="lint ok">✓ 文字优先体检通过：0 条图片过载警告</div>"#.to_string()
    } else {
        let mut items = String::new();
        for w in &report.lint_warnings {
            let hint = w
                .hint
                .as_deref()
                .map(|h| format!("<div class=\"hint\">{}</div>", esc_html(h)))
                .unwrap_or_default();
            items.push_str(&format!(
                "<li><b>{}</b> ({}): {}{}</li>",
                esc_html(&w.code),
                esc_html(w.clip_id.as_deref().unwrap_or("global")),
                esc_html(&w.message),
                hint
            ));
        }
        format!(
            r#"<div class="lint warn"><b>⚠ 发现 {} 条创作提示：</b><ul>{items}</ul></div>"#,
            report.lint_warnings.len()
        )
    };

    let lb_data: Vec<serde_json::Value> = report
        .samples
        .iter()
        .enumerate()
        .map(|(i, s)| {
            serde_json::json!({
                "src": frame_rel_paths.get(i).map(String::as_str).unwrap_or(sheet_rel),
                "title": format!("#{:02}  {}  ·  {} ({:.2}s)", i + 1, s.clip_id, fmt_mmss(s.timestamp_sec), s.clip_duration_sec),
                "span": format!("{} → {}", fmt_mmss(s.clip_start_sec), fmt_mmss(s.clip_end_sec)),
            })
        })
        .collect();

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>快速预览 · {title}</title>
<style>
:root {{ --bg:#0b0e14; --panel:#131823; --card:#171d2a; --line:#273044; --ink:#e8eef8; --muted:#95a2b8; --accent:#6ca8ff; --ok:#3dd68c; --warn:#f59e0b; }}
* {{ box-sizing:border-box; margin:0; padding:0 }}
body {{ background:var(--bg); color:var(--ink); font-family:-apple-system,BlinkMacSystemFont,'PingFang SC','Segoe UI',sans-serif; padding:24px 28px 64px; line-height:1.5 }}
header {{ display:flex; flex-wrap:wrap; justify-content:space-between; align-items:flex-end; gap:14px; padding-bottom:16px; border-bottom:1px solid var(--line); margin-bottom:18px }}
h1 {{ font-size:20px; font-weight:650; letter-spacing:.2px }}
.sub {{ color:var(--muted); font-size:13px; margin-top:4px }}
.stats {{ display:flex; flex-wrap:wrap; gap:10px }}
.stat {{ background:var(--panel); border:1px solid var(--line); border-radius:10px; padding:8px 13px; font-size:12.5px }}
.stat b {{ color:var(--accent); font-family:ui-monospace,Menlo,monospace }}
.lint {{ border-radius:10px; padding:11px 14px; margin-bottom:18px; font-size:13px }}
.lint.ok {{ background:rgba(61,214,140,.08); border:1px solid rgba(61,214,140,.32); color:#a7f3d0 }}
.lint.warn {{ background:rgba(245,158,11,.09); border:1px solid rgba(245,158,11,.36); color:#fde68a }}
.lint ul {{ margin:6px 0 0 18px }}
.lint .hint {{ color:var(--muted); font-size:12px; margin-top:2px }}
.tl-wrap {{ background:var(--panel); border:1px solid var(--line); border-radius:12px; padding:12px 14px; margin-bottom:22px }}
.tl-head {{ display:flex; justify-content:space-between; font-size:12.5px; color:var(--muted); margin-bottom:8px }}
.tl-bar {{ display:flex; height:18px; border-radius:6px; overflow:hidden; background:#0a0c10; gap:1px }}
.bar {{ background:#283246; height:100%; transition:filter .15s }}
.bar.sampled {{ background:var(--accent); cursor:pointer }}
.bar.sampled:hover {{ filter:brightness(1.22) }}
.grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(340px,1fr)); gap:16px; margin-bottom:28px }}
.card {{ background:var(--card); border:1px solid var(--line); border-radius:12px; overflow:hidden; transition:border-color .15s,transform .15s }}
.card:hover {{ border-color:var(--accent); transform:translateY(-2px) }}
.thumb {{ position:relative; cursor:zoom-in; background:#090b0f; aspect-ratio:{src_w}/{src_h}; overflow:hidden }}
.thumb img {{ width:100%; height:100%; object-fit:contain; display:block }}
.badge,.time-pill {{ position:absolute; top:8px; padding:2px 8px; border-radius:99px; font:600 11.5px/1.5 ui-monospace,Menlo,monospace; background:rgba(10,12,18,.82); border:1px solid rgba(255,255,255,.14) }}
.badge {{ left:8px; color:#fff }}
.time-pill {{ right:8px; color:#93c5fd }}
.meta {{ display:flex; justify-content:space-between; align-items:center; padding:10px 12px; gap:8px; font-size:12.5px }}
.clip-id {{ font-family:ui-monospace,Menlo,monospace; font-weight:600; color:#e2e8f0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap }}
.span {{ color:var(--muted); font-family:ui-monospace,Menlo,monospace; font-size:11.5px; white-space:nowrap }}
.span b {{ color:#e2e8f0 }}
details {{ background:var(--panel); border:1px solid var(--line); border-radius:12px; padding:12px 16px }}
summary {{ cursor:pointer; font-weight:600; font-size:14px }}
table {{ width:100%; border-collapse:collapse; margin-top:12px; font-size:12.5px }}
th,td {{ text-align:left; padding:7px 10px; border-bottom:1px solid var(--line) }}
th {{ color:var(--muted); font-weight:600 }}
code {{ font-family:ui-monospace,Menlo,monospace; color:#cbd5e1 }}
.tag {{ display:inline-block; padding:1px 7px; border-radius:99px; font-size:11px; background:#232b3b; color:var(--muted) }}
.tag.on {{ background:rgba(108,168,255,.16); color:#93c5fd }}
.lb {{ position:fixed; inset:0; background:rgba(6,8,12,.92); display:none; flex-direction:column; align-items:center; justify-content:center; z-index:99; padding:24px }}
.lb.open {{ display:flex }}
.lb img {{ max-width:92vw; max-height:80vh; border-radius:10px; border:1px solid #334155 }}
.lb-bar {{ display:flex; align-items:center; gap:16px; margin-top:14px; font-size:13.5px; color:#e2e8f0; font-family:ui-monospace,Menlo,monospace }}
.lb button {{ background:#1e293b; color:#fff; border:1px solid #334155; border-radius:8px; padding:6px 12px; cursor:pointer }}
</style>
</head>
<body>
<header>
  <div>
    <h1>快速预览 · {title}</h1>
    <div class="sub">脚本：{script} · 计时模式：{timing_mode} · 耗时 {wall_ms} ms（跳过 MP4 编码与混音）</div>
  </div>
  <div class="stats">
    <div class="stat">总时长 <b>{total_mmss}</b> ({total_sec:.1}s)</div>
    <div class="stat">镜头数 <b>{clips}</b></div>
    <div class="stat">已抽帧 <b>{sampled}</b> 张</div>
    <div class="stat">画幅 <b>{src_w}×{src_h}</b> @ {fps}fps</div>
  </div>
</header>
{lint_html}
<section class="tl-wrap">
  <div class="tl-head"><span>时间轴分布（蓝段为已抽帧关键镜头，点击跳转）</span><span>00:00.0 ──▶ {total_mmss}</span></div>
  <div class="tl-bar">{timeline_bars}</div>
</section>
<section class="grid">{cards_html}</section>
<details open>
  <summary>完整分镜时间表（共 {clips} 个片段 · 总计 {total_sec:.2}s）</summary>
  <table>
    <thead><tr><th>#</th><th>Clip ID</th><th>起始</th><th>结束</th><th>时长</th><th>状态</th></tr></thead>
    <tbody>{table_rows}</tbody>
  </table>
</details>
<div class="lb" id="lb" onclick="if(event.target===this)closeLightbox()">
  <img id="lb-img" src="" alt="">
  <div class="lb-bar">
    <button onclick="stepLb(-1)">← 上一张</button>
    <span id="lb-cap"></span>
    <button onclick="stepLb(1)">下一张 →</button>
    <button onclick="closeLightbox()">关闭 (Esc)</button>
  </div>
</div>
<script>
const FRAMES = {lb_json};
let cur = 0;
function openLightbox(i) {{
  cur = (i + FRAMES.length) % FRAMES.length;
  document.getElementById('lb-img').src = FRAMES[cur].src;
  document.getElementById('lb-cap').textContent = FRAMES[cur].title + '  [' + FRAMES[cur].span + ']';
  document.getElementById('lb').classList.add('open');
}}
function closeLightbox() {{ document.getElementById('lb').classList.remove('open'); }}
function stepLb(d) {{ openLightbox(cur + d); }}
document.addEventListener('keydown', e => {{
  if (!document.getElementById('lb').classList.contains('open')) return;
  if (e.key === 'Escape') closeLightbox();
  if (e.key === 'ArrowLeft') stepLb(-1);
  if (e.key === 'ArrowRight') stepLb(1);
}});
document.querySelectorAll('.bar.sampled').forEach(el => {{
  el.addEventListener('click', () => {{
    const id = el.getAttribute('data-clip');
    const card = Array.from(document.querySelectorAll('.card')).find(c => c.querySelector('.clip-id').textContent === id);
    if (card) card.scrollIntoView({{ behavior: 'smooth', block: 'center' }});
  }});
}});
</script>
</body>
</html>
"#,
        title = esc_html(&report.title),
        script = esc_html(&report.script.display().to_string()),
        timing_mode = esc_html(&report.timing_mode),
        wall_ms = report.wall_ms,
        total_mmss = fmt_mmss(report.total_duration_sec),
        total_sec = report.total_duration_sec,
        clips = report.total_clips,
        sampled = report.sampled_count,
        src_w = report.source_width,
        src_h = report.source_height,
        fps = report.fps,
        lint_html = lint_html,
        timeline_bars = timeline_bars,
        cards_html = cards_html,
        table_rows = table_rows,
        lb_json = serde_json::to_string(&lb_data)?,
    );
    std::fs::write(html_path, html)?;
    Ok(())
}

pub fn run_fast_preview(
    mut timeline: Timeline,
    base_dir: &Path,
    cache_dir: &Path,
    lint_warnings: Vec<Diagnostic>,
    opts: &FastPreviewOptions,
) -> Result<FastPreviewReport> {
    let t0 = Instant::now();
    let source_width = timeline.spec.width;
    let source_height = timeline.spec.height;
    let fps = timeline.spec.fps.max(1);
    let title = opts
        .script
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("preview")
        .to_string();

    // Scale down preview canvas cleanly for blazing-fast rendering unless `--full-res` is set
    if !opts.full_res {
        let target_w = opts.width.unwrap_or(960).min(source_width).max(320);
        let scale = target_w as f64 / source_width.max(1) as f64;
        let target_h = ((source_height as f64 * scale).round() as u32).max(180);
        timeline.spec.width = target_w - (target_w % 2);
        timeline.spec.height = target_h - (target_h % 2);
    }

    // Resolve exact (or instant estimated) durations without slow audio mixing
    let (probed, timing_mode) = if opts.probe_audio {
        let (p, _) = vstruc_audio::prepare_timeline_audio(&mut timeline, base_dir, cache_dir)?;
        (p, "exact_audio".to_string())
    } else {
        let (est, used_est) = estimate_audio_durations(&timeline);
        let mode = if used_est {
            "estimated_tts".to_string()
        } else {
            "exact".to_string()
        };
        (est, mode)
    };

    let resolved = resolve_timeline(timeline, &probed);
    if resolved.clips.is_empty() {
        bail!("Script compiled to 0 clips; nothing to preview");
    }

    let requests = select_preview_samples(&resolved, opts.frames, opts.pos, &opts.clips, &opts.at);
    if requests.is_empty() {
        bail!("No clips matched preview selection (check --clips or --at)");
    }

    let t_render = Instant::now();
    let rendered = render_preview_frames(&resolved, base_dir, &requests, !opts.full_res)?;
    let render_ms = t_render.elapsed().as_millis();

    let (preview_dir, sheet_path) = if let Some(out) = &opts.output {
        let dir = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        (dir, out.clone())
    } else {
        let dir = default_preview_dir(Path::new("out"), &opts.script, opts.project.as_deref());
        let sheet = dir.join("preview_sheet.png");
        (dir, sheet)
    };
    std::fs::create_dir_all(&preview_dir)?;

    let cols = opts.cols.unwrap_or_else(|| match rendered.len() {
        1 => 1,
        2 | 4 => 2,
        3 | 5 | 6 | 7 | 8 | 9 => 3,
        _ => 4,
    });
    let tile_w = if cols <= 2 {
        640
    } else if cols == 3 {
        540
    } else {
        440
    };

    let (sheet_width, sheet_height) = build_preview_contact_sheet(
        &rendered,
        &title,
        resolved.total_duration_sec,
        resolved.clips.len(),
        cols,
        tile_w,
        resolved.timeline.spec.fonts_dir.as_deref(),
        &sheet_path,
    )?;

    // Save individual preview frames into `<preview_dir>/frames/` for HTML viewer & deep AI inspection
    let frames_dir = preview_dir.join("frames");
    let mut frame_rel_paths = Vec::with_capacity(rendered.len());
    let mut samples = Vec::with_capacity(rendered.len());
    let mut sampled_clip_indices = std::collections::HashSet::new();

    for (i, f) in rendered.iter().enumerate() {
        sampled_clip_indices.insert(f.clip_idx);
        let fname = format!("{:02}_{}.png", i + 1, slugify(&f.clip_id));
        let fpath = frames_dir.join(&fname);
        save_preview_frame_png(f, &fpath)?;
        frame_rel_paths.push(format!("frames/{fname}"));
        samples.push(PreviewSampleInfo {
            index: i + 1,
            clip_idx: f.clip_idx,
            clip_id: f.clip_id.clone(),
            timestamp_sec: (f.timestamp_sec * 100.0).round() / 100.0,
            clip_start_sec: (f.clip_start_sec * 100.0).round() / 100.0,
            clip_end_sec: (f.clip_end_sec * 100.0).round() / 100.0,
            clip_duration_sec: (f.clip_duration_sec * 100.0).round() / 100.0,
            frame_png: Some(fpath),
        });
    }

    let clips: Vec<PreviewClipTiming> = resolved
        .clips
        .iter()
        .enumerate()
        .map(|(i, rc)| PreviewClipTiming {
            index: i,
            clip_id: rc.clip.id.clone(),
            start_sec: (rc.start_sec * 100.0).round() / 100.0,
            end_sec: ((rc.start_sec + rc.duration_sec) * 100.0).round() / 100.0,
            duration_sec: (rc.duration_sec * 100.0).round() / 100.0,
            sampled: sampled_clip_indices.contains(&i),
        })
        .collect();

    let preview_html = if opts.no_html {
        None
    } else {
        Some(preview_dir.join("preview.html"))
    };

    let report = FastPreviewReport {
        script: opts.script.clone(),
        title,
        timing_mode,
        preview_sheet: sheet_path.clone(),
        sheet_width,
        sheet_height,
        preview_html: preview_html.clone(),
        preview_dir: preview_dir.clone(),
        source_width,
        source_height,
        preview_width: resolved.timeline.spec.width,
        preview_height: resolved.timeline.spec.height,
        fps,
        total_duration_sec: (resolved.total_duration_sec * 100.0).round() / 100.0,
        total_clips: resolved.clips.len(),
        sampled_count: samples.len(),
        wall_ms: t0.elapsed().as_millis(),
        render_ms,
        samples,
        clips,
        lint_warnings,
    };

    if let Some(html_path) = &preview_html {
        let sheet_rel = sheet_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("preview_sheet.png");
        write_preview_html(html_path, &report, &frame_rel_paths, sheet_rel)?;
    }

    if opts.open {
        let target = preview_html.as_deref().unwrap_or(sheet_path.as_path());
        #[cfg(target_os = "macos")]
        let _ = Command::new("open").arg(target).spawn();
        #[cfg(target_os = "linux")]
        let _ = Command::new("xdg-open").arg(target).spawn();
        #[cfg(target_os = "windows")]
        let _ = Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(target)
            .spawn();
    }

    Ok(report)
}

pub fn print_human_report(r: &FastPreviewReport) {
    println!(
        "Fast Preview -> {} ({}x{}, {}ms total / {}ms render)",
        r.preview_sheet.display(),
        r.sheet_width,
        r.sheet_height,
        r.wall_ms,
        r.render_ms
    );
    if let Some(html) = &r.preview_html {
        println!("  Storyboard : {}", html.display());
    }
    println!(
        "  Timeline   : {} ({:.2}s) | {} clips | {}x{} @ {}fps | timing={}",
        fmt_mmss(r.total_duration_sec),
        r.total_duration_sec,
        r.total_clips,
        r.source_width,
        r.source_height,
        r.fps,
        r.timing_mode
    );
    println!("  Keyframes  :");
    for s in &r.samples {
        println!(
            "    #{:02}  {:<26}  @ {}  [{} -> {}, {:.2}s]",
            s.index,
            s.clip_id,
            fmt_mmss(s.timestamp_sec),
            fmt_mmss(s.clip_start_sec),
            fmt_mmss(s.clip_end_sec),
            s.clip_duration_sec
        );
    }
    if !r.lint_warnings.is_empty() {
        println!("  Lint Warnings ({}):", r.lint_warnings.len());
        for w in &r.lint_warnings {
            println!("    [WARN] {} ({:?}): {}", w.code, w.clip_id, w.message);
            if let Some(h) = &w.hint {
                println!("           hint: {h}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vstruc_core::{AudioEvent, Clip, DurationSpec, VideoSpec};

    fn dummy_timeline() -> Timeline {
        Timeline {
            spec: VideoSpec {
                width: 1280,
                height: 720,
                fps: 30,
                ..Default::default()
            },
            global_fx: vec![],
            audio_beds: vec![],
            audio_tracks: vec![],
            audio_master: Default::default(),
            clips: vec![
                Clip {
                    id: "s01_text_card".into(),
                    duration: DurationSpec::Fixed { seconds: 4.0 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: false,
                    transition_in: None,
                    camera: None,
                },
                Clip {
                    id: "s02_pan".into(),
                    duration: DurationSpec::Fixed { seconds: 0.4 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: false,
                    transition_in: None,
                    camera: None,
                },
                Clip {
                    id: "s02_table".into(),
                    duration: DurationSpec::Fixed { seconds: 6.0 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: false,
                    transition_in: None,
                    camera: None,
                },
                Clip {
                    id: "s03_phone_chat".into(),
                    duration: DurationSpec::AutoAudio {
                        pad_before: 0.2,
                        pad_after: 0.3,
                        min_sec: 2.0,
                    },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![AudioEvent {
                        offset_sec: 0.0,
                        gain: 1.0,
                        duck_under_speech: Some(false),
                        allow_tail_bleed: false,
                        source: AudioSource::Tts {
                            text: "这是一段用于估算时长的中文测试台词，大约有二十多个字。".into(),
                            voice: None,
                            rate: None,
                            provider: Default::default(),
                        },
                        fx: Default::default(),
                    }],
                    mute_beds: false,
                    transition_in: None,
                    camera: None,
                },
            ],
        }
    }

    #[test]
    fn smart_sampler_skips_micro_pans_and_supports_clips_and_at() {
        let tl = dummy_timeline();
        let (est, used_est) = estimate_audio_durations(&tl);
        assert!(used_est);
        let resolved = resolve_timeline(tl, &est);
        assert!(resolved.total_duration_sec > 15.0);

        // Smart sampling skips `s02_pan` and returns the 3 substantive clips
        let auto = select_preview_samples(&resolved, 9, 0.78, &[], &[]);
        assert_eq!(auto.len(), 3);
        let ids: Vec<&str> = auto
            .iter()
            .map(|r| resolved.clips[r.clip_idx].clip.id.as_str())
            .collect();
        assert_eq!(ids, vec!["s01_text_card", "s02_table", "s03_phone_chat"]);

        // Substring clip filter works
        let by_clip = select_preview_samples(&resolved, 9, 0.5, &["table".into()], &[]);
        assert_eq!(by_clip.len(), 1);
        assert_eq!(resolved.clips[by_clip[0].clip_idx].clip.id, "s02_table");

        // Exact timestamp sampling works
        let by_at = select_preview_samples(&resolved, 9, 0.5, &[], &[0.5, 5.0]);
        assert_eq!(by_at.len(), 2);
        assert_eq!(resolved.clips[by_at[0].clip_idx].clip.id, "s01_text_card");
        assert_eq!(resolved.clips[by_at[1].clip_idx].clip.id, "s02_table");
    }
}
