//! Text-First Authoring Linter for AI Time-Travel & Screenlife Scripts.
//!
//! Policy:
//! - Allow genuine `.png`/`.jpg` evidence files (`viewer_open`, modest count) and surveillance/camera
//!   feeds (`player_open`, `browser_open.traffic_cam`).
//! - Flag over-reliance on full-screen image `cutaway`s, text/UI baked into PNGs (phone chats,
//!   spreadsheets/ledgers, forum snapshots, tickets), and excessive AI image-generation cards,
//!   guiding authors toward native pure-text primitives (`text_card`, `table_open`, `phone_chat`,
//!   `notepad_open`, `browser_open` replies/banners, Markdown tables, and `qq_message` pacing).

use crate::events::{AiEventPayload, AiToolEventKind};
use crate::schema::{AiEvidenceCard, ScreenlifeScript, ScreenlifeStep};
use std::path::Path;
use vstruc_core::{Diagnostic, DiagnosticSeverity};

const TEXT_AS_PNG_KEYWORDS: &[(&str, &str)] = &[
    ("phone", "phone_chat"),
    ("android", "phone_chat"),
    ("nokia", "phone_chat"),
    ("sms", "phone_chat"),
    ("wechat", "phone_chat / chat_app_open"),
    ("qq_", "phone_chat / qq_message"),
    ("chat", "phone_chat / qq_message"),
    ("ledger", "table_open"),
    ("table", "table_open"),
    ("excel", "table_open"),
    ("sheet", "table_open"),
    ("ticket", "text_card / notepad_open"),
    ("taunt", "browser_open (alert_banner + replies)"),
    ("tieba", "browser_open (alert_banner + replies)"),
    ("post", "browser_open (alert_banner + replies)"),
    ("archive", "browser_open / notepad_open"),
    ("doc_", "notepad_open / table_open / browser_open"),
    ("memo", "notepad_open"),
    ("note", "notepad_open"),
    ("screenshot", "native UI step"),
];

fn detect_text_as_png_hint(path: &Path) -> Option<(&'static str, &'static str)> {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    for &(kw, replacement) in TEXT_AS_PNG_KEYWORDS {
        if fname.contains(kw) {
            return Some((kw, replacement));
        }
    }
    None
}

fn is_instant_step(step: &ScreenlifeStep) -> bool {
    match step {
        ScreenlifeStep::OpenWindow { instant, .. }
        | ScreenlifeStep::QqMessage { instant, .. }
        | ScreenlifeStep::UserType { instant, .. }
        | ScreenlifeStep::AiReply { instant, .. }
        | ScreenlifeStep::BrowserOpen { instant, .. }
        | ScreenlifeStep::NotepadOpen { instant, .. }
        | ScreenlifeStep::TableOpen { instant, .. }
        | ScreenlifeStep::CameraMove { instant, .. }
        | ScreenlifeStep::SetAiModel { instant, .. } => *instant,
        _ => false,
    }
}

/// Inspects a parsed `ScreenlifeScript` and returns non-blocking text-first narrative warnings.
pub fn lint_screenlife_script(script: &ScreenlifeScript) -> Vec<Diagnostic> {
    let mut warnings = Vec::new();
    let mut visible_steps = 0usize;
    let mut non_monitor_image_steps = 0usize;
    let mut image_gen_count = 0usize;

    for (idx, step) in script.steps.iter().enumerate() {
        let step_id = format!("s{:02}", idx + 1);
        if !is_instant_step(step) {
            visible_steps += 1;
        }
        match step {
            ScreenlifeStep::Cutaway {
                media: Some(path),
                video: None,
                scene_3d: None,
                ..
            } => {
                non_monitor_image_steps += 1;
                if let Some((kw, repl)) = detect_text_as_png_hint(path) {
                    warnings.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        code: "SCREENLIFE_TEXT_AS_PNG".into(),
                        clip_id: Some(step_id.clone()),
                        message: format!(
                            "cutaway image `{}` looks like text/UI rendered as a static PNG (matched `{kw}`)",
                            path.display()
                        ),
                        hint: Some(format!(
                            "AI穿越/Screenlife 应优先用文字与原生界面表达：建议改用 `{repl}` 替代静态截图 PNG。"
                        )),
                    });
                } else {
                    warnings.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        code: "SCREENLIFE_IMAGE_CUTAWAY".into(),
                        clip_id: Some(step_id),
                        message: format!(
                            "Full-screen image cutaway `{}` interrupts Screenlife text-first immersion",
                            path.display()
                        ),
                        hint: Some(
                            "仅监控画面（player_open / traffic_cam）或少量证物照片（viewer_open）建议使用图片；转场/时间跃迁/留白请改用 `text_card`，手机聊天请改用 `phone_chat`。"
                                .into(),
                        ),
                    });
                }
            }
            ScreenlifeStep::ViewerOpen { image, .. } => {
                non_monitor_image_steps += 1;
                if let Some((kw, repl)) = detect_text_as_png_hint(image) {
                    warnings.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        code: "SCREENLIFE_TEXT_AS_PNG".into(),
                        clip_id: Some(step_id),
                        message: format!(
                            "viewer_open image `{}` appears to bake text/table/UI into a PNG (matched `{kw}`)",
                            image.display()
                        ),
                        hint: Some(format!(
                            "viewer_open 仅建议用于真实证物照片文件；表格/档案/帖文/聊天请直接用原生 `{repl}` 表达。"
                        )),
                    });
                }
            }
            ScreenlifeStep::BrowserOpen {
                post_image: Some(path),
                traffic_cam: None,
                ..
            } => {
                non_monitor_image_steps += 1;
                if let Some((kw, repl)) = detect_text_as_png_hint(path) {
                    warnings.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        code: "SCREENLIFE_TEXT_AS_PNG".into(),
                        clip_id: Some(step_id),
                        message: format!(
                            "browser_open post_image `{}` appears to be text/UI baked into PNG (matched `{kw}`)",
                            path.display()
                        ),
                        hint: Some(format!("建议直接用 `{repl}` 文字呈现，避免死图。")),
                    });
                }
            }
            ScreenlifeStep::AiEvent {
                payload:
                    AiEventPayload::ToolCall {
                        tool: AiToolEventKind::ImageGenerate { .. },
                        ..
                    },
                ..
            } => {
                non_monitor_image_steps += 1;
                image_gen_count += 1;
            }
            ScreenlifeStep::AiReply {
                card:
                    Some(
                        AiEvidenceCard::GeneratedImage { .. }
                        | AiEvidenceCard::SuperResCompare { .. }
                        | AiEvidenceCard::PhotoGrid { .. },
                    ),
                ..
            } => {
                non_monitor_image_steps += 1;
                image_gen_count += 1;
            }
            _ => {}
        }
    }

    if image_gen_count > 1 {
        warnings.push(Diagnostic {
            severity: DiagnosticSeverity::Warning,
            code: "SCREENLIFE_IMAGE_GENERATE_OVERUSE".into(),
            clip_id: None,
            message: format!(
                "Screenlife script uses {image_gen_count} AI image-generation/visual-card steps"
            ),
            hint: Some(
                "AI 穿越类视频建议克制 AI 出图卡片（单章 ≤ 1 次），优先用思考链、Markdown 表格、代码输出与结构化文字表述推进推理。"
                    .into(),
            ),
        });
    }

    if non_monitor_image_steps > 3 && visible_steps > 0 {
        let ratio = (non_monitor_image_steps as f32 / visible_steps as f32) * 100.0;
        if ratio > 20.0 {
            warnings.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                code: "SCREENLIFE_HIGH_IMAGE_RATIO".into(),
                clip_id: None,
                message: format!(
                    "Image-driven steps account for {ratio:.0}% ({non_monitor_image_steps}/{visible_steps}) of visible Screenlife steps"
                ),
                hint: Some(
                    "针对 AI 穿越类视频，除少数证物 .png 照片和监控画面外，请尽量使用 text_card / table_open / phone_chat / notepad_open / browser_open / Markdown 表格等文字本身来叙事。"
                        .into(),
                ),
            });
        }
    }

    warnings
}
