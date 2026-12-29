use crate::schema::{AiEvidenceCard, AiToolCall, ToolStatus};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Controls automatic dictionary-driven IME popup behavior for typing events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImeMode {
    /// Automatically trigger IME popup whenever the typed text contains Chinese characters.
    #[default]
    Auto,
    /// Always use dictionary-driven IME expansion.
    Always,
    /// Disable floating IME candidate popup (raw direct insertion).
    Off,
}

/// Strongly-typed AI response event payloads that deterministically drive UI state,
/// preventing model hallucinations from producing broken or missing cards.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AiEventPayload {
    /// AI text reply event (streams rich Markdown paragraphs & bottom action bar).
    TextReply {
        text: String,
        #[serde(default)]
        segments: Vec<String>,
        #[serde(default)]
        proactive_badge: Option<String>,
    },
    /// AI tool-call event with deterministic running -> done card transitions.
    ToolCall {
        tool: AiToolEventKind,
        #[serde(default)]
        think_sec: Option<f32>,
        #[serde(default)]
        thoughts: Vec<String>,
        #[serde(default)]
        summary: Option<String>,
        /// Optional follow-up text displayed after the tool finishes.
        #[serde(default)]
        reply_text: Option<String>,
    },
    /// Standalone deep-thinking reasoning stream event.
    DeepThink {
        thoughts: Vec<String>,
        #[serde(default)]
        summary: Option<String>,
        #[serde(default)]
        seconds: Option<f32>,
    },
}

/// Typed tool-call categories inside `AiEventPayload::ToolCall`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AiToolEventKind {
    /// Image generation event: shimmer progress -> generated image preview card.
    ImageGenerate {
        prompt: String,
        result_image: PathBuf,
        #[serde(default)]
        model_label: Option<String>,
        #[serde(default)]
        aspect_label: Option<String>,
    },
    /// Speech / audio generation event: synthesis progress -> audio waveform player card.
    SpeechGenerate {
        script_text: String,
        #[serde(default)]
        voice_label: Option<String>,
        #[serde(default)]
        duration_label: Option<String>,
        #[serde(default)]
        audio_file: Option<PathBuf>,
    },
    /// Live web search event: search indicator -> source pill results card.
    WebSearch {
        query: String,
        #[serde(default)]
        sources: Vec<String>,
    },
    /// Code / sandbox execution event: running -> syntax-tinted code & output card.
    CodeRun {
        #[serde(default = "default_code_lang")]
        language: String,
        code: String,
        #[serde(default)]
        output_lines: Vec<String>,
        #[serde(default)]
        alert: bool,
    },
    /// File / media analysis event: inspection -> optional structured evidence card.
    FileAnalyze {
        filename: String,
        #[serde(default)]
        detail: Option<String>,
        #[serde(default)]
        card: Option<AiEvidenceCard>,
    },
}

fn default_code_lang() -> String {
    "python".into()
}

impl AiToolEventKind {
    /// Deterministic thinking-phase tool card label & detail so the model never has to guess.
    pub fn to_running_tool_call(&self) -> AiToolCall {
        match self {
            AiToolEventKind::ImageGenerate {
                prompt,
                model_label,
                ..
            } => AiToolCall {
                label: format!(
                    "正在生成图像 · {}",
                    model_label.as_deref().unwrap_or("Imagen / Nano Banana")
                ),
                detail: Some(truncate_detail(prompt, 36)),
                status: ToolStatus::Done,
            },
            AiToolEventKind::SpeechGenerate {
                script_text,
                voice_label,
                ..
            } => AiToolCall {
                label: format!(
                    "正在合成语音 · {}",
                    voice_label.as_deref().unwrap_or("Neural TTS")
                ),
                detail: Some(truncate_detail(script_text, 36)),
                status: ToolStatus::Done,
            },
            AiToolEventKind::WebSearch { query, .. } => AiToolCall {
                label: "正在联网检索".into(),
                detail: Some(truncate_detail(query, 40)),
                status: ToolStatus::Done,
            },
            AiToolEventKind::CodeRun {
                language, alert, ..
            } => AiToolCall {
                label: format!("正在执行 {language} 代码沙盒"),
                detail: Some("隔离环境运行中…".into()),
                status: if *alert {
                    ToolStatus::Alert
                } else {
                    ToolStatus::Done
                },
            },
            AiToolEventKind::FileAnalyze {
                filename, detail, ..
            } => AiToolCall {
                label: format!("分析文件 · {filename}"),
                detail: detail.clone(),
                status: ToolStatus::Done,
            },
        }
    }

    /// Deterministic completed evidence card displayed in the AI reply stream.
    pub fn to_evidence_card(&self) -> Option<AiEvidenceCard> {
        match self {
            AiToolEventKind::ImageGenerate {
                prompt,
                result_image,
                model_label,
                aspect_label,
            } => Some(AiEvidenceCard::GeneratedImage {
                prompt: prompt.clone(),
                image: result_image.clone(),
                model_label: model_label.clone().unwrap_or_else(|| "Nano Banana".into()),
                aspect_label: aspect_label.clone().unwrap_or_else(|| "16:9".into()),
            }),
            AiToolEventKind::SpeechGenerate {
                script_text,
                voice_label,
                duration_label,
                ..
            } => Some(AiEvidenceCard::GeneratedAudio {
                title: "已生成语音".into(),
                voice_label: voice_label
                    .clone()
                    .unwrap_or_else(|| "Fola · 中文女声".into()),
                duration_label: duration_label.clone().unwrap_or_else(|| "0:06".into()),
                script_preview: truncate_detail(script_text, 44),
            }),
            AiToolEventKind::WebSearch { query, sources } => {
                Some(AiEvidenceCard::WebSearchResults {
                    query: query.clone(),
                    sources: sources.clone(),
                })
            }
            AiToolEventKind::CodeRun {
                language,
                code,
                output_lines,
                alert,
            } => Some(AiEvidenceCard::CodeExecution {
                language: language.clone(),
                code: code.clone(),
                output_lines: output_lines.clone(),
                alert: *alert,
            }),
            AiToolEventKind::FileAnalyze {
                filename,
                detail,
                card,
            } => card.clone().or_else(|| {
                Some(AiEvidenceCard::FileChip {
                    filename: filename.clone(),
                    meta: detail.clone().unwrap_or_else(|| "已完成结构化解析".into()),
                })
            }),
        }
    }

    pub fn default_summary(&self) -> String {
        match self {
            AiToolEventKind::ImageGenerate { .. } => "已生成图像".into(),
            AiToolEventKind::SpeechGenerate { .. } => "已合成语音".into(),
            AiToolEventKind::WebSearch { sources, .. } => {
                format!("已检索 {} 个来源", sources.len().max(1))
            }
            AiToolEventKind::CodeRun { language, .. } => format!("已完成 {language} 代码执行"),
            AiToolEventKind::FileAnalyze { filename, .. } => format!("已解析 {filename}"),
        }
    }

    pub fn default_reply_text(&self) -> String {
        match self {
            AiToolEventKind::ImageGenerate { .. } => "已根据你的描述生成图像。".into(),
            AiToolEventKind::SpeechGenerate { .. } => "语音已合成完成，可直接点击试听。".into(),
            AiToolEventKind::WebSearch { query, .. } => {
                format!("已为你检索「{query}」的相关结果：")
            }
            AiToolEventKind::CodeRun { .. } => "代码已在沙盒中执行完毕，输出如下：".into(),
            AiToolEventKind::FileAnalyze { filename, .. } => {
                format!("已完成 `{filename}` 的分析：")
            }
        }
    }
}

fn truncate_detail(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim().replace('\n', " ");
    let mut out = String::new();
    for (idx, ch) in trimmed.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::{
        compile_screenlife_script_with_context, ScreenlifeCompileContext, ScreenlifeScript,
    };
    use vstruc_core::Layer;

    #[test]
    fn deterministic_typing_and_ai_tool_events_compile_with_auto_ime() {
        let yaml = r#"
pack: screenlife
meta: { title: "Event Test", year: "2008", clock_start: "20:10" }
video: { width: 1280, height: 720, fps: 15 }
desktop:
  os: xp_bliss
steps:
  - action: typing
    target: ai
    text: "帮我生成一张夜景图片"
  - action: ai_event
    event: tool_call
    tool:
      kind: image_generate
      prompt: "雨夜老街便利店霓虹倒影"
      result_image: "night.png"
    reply_text: "已为你生成雨夜老街画面。"
  - action: ai_event
    event: tool_call
    tool:
      kind: speech_generate
      script_text: "晚上十点后请勿停留在走廊。"
      voice_label: "Fola · 中文女声"
      duration_label: "0:04"
  - action: ai_event
    event: tool_call
    tool:
      kind: web_search
      query: "2008 江城北站夜间班次"
      sources: ["江城晚报档案", "铁路时刻表2008"]
  - action: ai_event
    event: text_reply
    text: "全部线索已核验完成。"
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let tl =
            compile_screenlife_script_with_context(&script, &ScreenlifeCompileContext::default())
                .unwrap();

        // Typing event MUST automatically produce floating IME candidate text (`1.帮我`) without LLM pinyin!
        let has_auto_ime_candidate = tl.clips.iter().any(|c| {
            c.layers.iter().any(|l| match l {
                Layer::TextBox { text, .. } => text.contains("1.帮我") || text.contains("1.生成"),
                _ => false,
            })
        });
        assert!(
            has_auto_ime_candidate,
            "typing event must automatically trigger IME candidate bar from built-in dictionary"
        );

        // Tool call events MUST emit running + done clips and dedicated cards
        assert!(tl.clips.iter().any(|c| c.id.contains("ai_tool_run")));
        assert!(tl.clips.iter().any(|c| c.id.contains("ai_tool_done")));
        let has_speech_card = tl.clips.iter().any(|c| {
            c.layers.iter().any(|l| match l {
                Layer::TextBox { text, .. } => text.contains("已生成语音"),
                _ => false,
            })
        });
        assert!(has_speech_card);
    }
}
