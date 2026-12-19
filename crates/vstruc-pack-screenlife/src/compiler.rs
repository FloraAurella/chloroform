use crate::schema::{
    CameraDirective, DesktopOs, Screenlife3dScene, ScreenlifeScript, ScreenlifeStep, ToastApp,
    ToolStatus,
};
use crate::state::{AiEntry, DesktopState, ImeOverlayState, QqEntry, ToastState};
use crate::wallpaper::ensure_procedural_bliss_wallpaper;
use crate::widgets::{build_desktop_layers, FrameOverlay};
use anyhow::Result;
use std::path::PathBuf;
use vstruc_core::{
    AudioBed, AudioClipFx, AudioEvent, AudioMasterConfig, AudioSource, BedKind, Camera2d,
    CameraEase, Clip, CursorStyle, DurationSpec, EffectConfig, ImageFit, Layer, NormRect, Rgba,
    SynthPreset, TextAlign, Timeline, Transition, VideoSpec,
};
use vstruc_render::text::TextCompiler;
use vstruc_sandbox::{render_scene3d_video, Scene3dSpec};

#[derive(Debug, Clone)]
pub struct ScreenlifeCompileContext {
    pub base_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub materialize_3d: bool,
    pub draft_3d: bool,
}

impl Default for ScreenlifeCompileContext {
    fn default() -> Self {
        Self {
            base_dir: PathBuf::from("."),
            cache_dir: PathBuf::from(".vstruc-cache"),
            materialize_3d: false,
            draft_3d: false,
        }
    }
}

pub fn compile_screenlife_script_with_context(
    script: &ScreenlifeScript,
    ctx: &ScreenlifeCompileContext,
) -> Result<Timeline> {
    let mut state = DesktopState::new(script.desktop.clone(), script.meta.clock_start.clone());
    if script.desktop.wallpaper.is_none() && script.desktop.os == DesktopOs::XpBliss {
        if let Ok(wp) = ensure_procedural_bliss_wallpaper(&ctx.cache_dir) {
            state.resolved_wallpaper = Some(wp);
        }
    }
    let mut tc = TextCompiler::new(script.video.fonts_dir.as_deref());
    let mut clips: Vec<Clip> = Vec::with_capacity(script.steps.len() * 2);

    for (idx, step) in script.steps.iter().enumerate() {
        let step_tag = format!("s{:02}", idx + 1);
        state.clear_animations();

        match step {
            ScreenlifeStep::OpenWindow {
                window,
                rect,
                title,
                greeting,
                subtitle,
                voiceover,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                match window.as_str() {
                    "ai" => {
                        state.ai.open = true;
                        if let Some(r) = rect {
                            state.ai.rect = *r;
                        }
                        if let Some(g) = greeting {
                            state.ai.greeting = g.clone();
                        }
                    }
                    "qq" => {
                        state.qq.open = true;
                        if let Some(r) = rect {
                            state.qq.rect = *r;
                        }
                        if let Some(t) = title {
                            state.qq.contact = t.clone();
                        }
                    }
                    "explorer" => {
                        state.explorer.open = true;
                        if let Some(r) = rect {
                            state.explorer.rect = *r;
                        }
                        if let Some(t) = title {
                            state.explorer.title = t.clone();
                        }
                    }
                    "browser" => {
                        state.browser.open = true;
                        if let Some(r) = rect {
                            state.browser.rect = *r;
                        }
                        if let Some(t) = title {
                            state.browser.page_title = t.clone();
                        }
                    }
                    "terminal" => {
                        state.terminal.open = true;
                        if let Some(r) = rect {
                            state.terminal.rect = *r;
                        }
                        if let Some(t) = title {
                            state.terminal.title = t.clone();
                        }
                    }
                    _ => {}
                }
                state.focus(window);
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);

                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let mut audio_events = vec![sfx_event(0.05, 0.28, SynthPreset::MouseClick, 0.14)];
                let dur = attach_voiceover(
                    voiceover.as_deref(),
                    &script.voice,
                    *duration,
                    &mut audio_events,
                );
                clips.push(make_clip(
                    format!("{step_tag}_open_{window}"),
                    dur,
                    layers,
                    audio_events,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::CloseWindow {
                window,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.close(window);
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: None,
                        active_cam,
                    },
                );
                clips.push(make_clip(
                    format!("{step_tag}_close_{window}"),
                    DurationSpec::Fixed {
                        seconds: duration.max(0.4),
                    },
                    layers,
                    vec![sfx_event(0.04, 0.30, SynthPreset::MouseClick, 0.14)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::FocusWindow {
                window,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.focus(window);
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: None,
                        active_cam,
                    },
                );
                clips.push(make_clip(
                    format!("{step_tag}_focus_{window}"),
                    DurationSpec::Fixed {
                        seconds: duration.max(0.4),
                    },
                    layers,
                    vec![sfx_event(0.04, 0.28, SynthPreset::MouseClick, 0.14)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::ToastPopup {
                app,
                title,
                sender,
                body,
                cursor_click,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.toast = Some(ToastState {
                    app: *app,
                    title: title.clone(),
                    sender: sender.clone(),
                    body: body.clone(),
                    animate_in: true,
                });
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);

                let tr = DesktopState::toast_rect();
                let target_x = tr.x + tr.w * 0.52;
                let target_y = tr.y + tr.h * 0.62;
                let cursor_move = if *cursor_click {
                    let prev = (state.cursor_x, state.cursor_y);
                    state.cursor_x = target_x;
                    state.cursor_y = target_y;
                    Some((prev.0, prev.1, target_x, target_y, Some(0.76)))
                } else {
                    None
                };

                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let ping_preset = match app {
                    ToastApp::Qq => SynthPreset::ImOnlineCough,
                    ToastApp::Fetion => SynthPreset::XpNotify,
                    ToastApp::System => SynthPreset::XpNotify,
                };
                let mut audio = vec![sfx_event(0.08, 0.56, ping_preset, 0.36)];
                if *cursor_click {
                    audio.push(sfx_event(
                        (duration * 0.76).max(0.2),
                        0.42,
                        SynthPreset::MouseClick,
                        0.14,
                    ));
                }
                clips.push(make_clip(
                    format!("{step_tag}_toast"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    audio,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
                if *cursor_click {
                    state.toast = None;
                }
            }

            ScreenlifeStep::QqMessage {
                contact,
                signature,
                sender,
                is_self,
                time,
                text,
                system_notice,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.qq.open = true;
                if let Some(ct) = contact {
                    state.qq.contact = ct.clone();
                }
                if let Some(sig) = signature {
                    state.qq.signature = sig.clone();
                }
                state.toast = None;
                state.focus("qq");
                state.qq.entries.push(QqEntry::Message {
                    sender: sender.clone(),
                    is_self: *is_self,
                    time: time.clone(),
                    text: text.clone(),
                    system_notice: system_notice.clone(),
                });

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let sfx = if *is_self {
                    sfx_event(0.05, 0.34, SynthPreset::MouseClick, 0.14)
                } else {
                    sfx_event(0.06, 0.54, SynthPreset::ImMessagePing, 0.38)
                };
                clips.push(make_clip(
                    format!("{step_tag}_qq_msg"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    vec![sfx],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::QqFileTransfer {
                contact,
                sender,
                is_self,
                time,
                filename,
                size_label,
                progress_start,
                progress_end,
                status_text,
                status_error,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.qq.open = true;
                if let Some(ct) = contact {
                    state.qq.contact = ct.clone();
                }
                state.focus("qq");
                state.qq.entries.push(QqEntry::FileTransfer {
                    sender: sender.clone(),
                    is_self: *is_self,
                    time: time.clone(),
                    filename: filename.clone(),
                    size_label: size_label.clone(),
                    progress_start: *progress_start,
                    progress_end: *progress_end,
                    status_text: status_text.clone(),
                    status_error: *status_error,
                    animate: true,
                });

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let mut audio = vec![sfx_event(0.08, 0.45, SynthPreset::ImMessagePing, 0.36)];
                if *status_error {
                    audio.push(sfx_event(
                        (duration * 0.66).max(0.4),
                        0.42,
                        SynthPreset::XpError,
                        0.40,
                    ));
                }
                clips.push(make_clip(
                    format!("{step_tag}_qq_file"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.5),
                    },
                    layers,
                    audio,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::UserType {
                target,
                text,
                ime_pinyin,
                ime_choices,
                hesitate_delete,
                send,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if target == "ai" {
                    state.ai.open = true;
                } else if target == "qq" {
                    state.qq.open = true;
                }
                state.focus(target);
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);

                // Optional dramatic "hesitate -> pause -> backspace erase" micro-beat!
                if let Some(draft) = hesitate_delete {
                    if !draft.trim().is_empty() {
                        let d_type = (draft.chars().count() as f32 * 0.13).clamp(1.0, 2.0);
                        let layers_draft = build_desktop_layers(
                            &state,
                            &mut tc,
                            &FrameOverlay {
                                ime: Some(ImeOverlayState {
                                    target: target.clone(),
                                    typed_text: draft.clone(),
                                    animate_typewriter: true,
                                    pinyin: None,
                                    choices: vec![],
                                    ime_vis_start: 1.0,
                                    ime_vis_end: 1.0,
                                }),
                                cursor_move: None,
                                cursor_style: CursorStyle::IBeam,
                                subtitle: None,
                                active_cam,
                            },
                        );
                        clips.push(make_clip(
                            format!("{step_tag}_hesitate_type"),
                            DurationSpec::Fixed { seconds: d_type },
                            layers_draft,
                            vec![sfx_event(
                                0.08,
                                0.48,
                                SynthPreset::KeyboardTyping,
                                (d_type * 0.78).max(0.5),
                            )],
                            Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                        ));

                        // Silent hesitation beat + rapid backspace
                        let layers_erase = build_desktop_layers(
                            &state,
                            &mut tc,
                            &FrameOverlay {
                                ime: Some(ImeOverlayState {
                                    target: target.clone(),
                                    typed_text: draft
                                        .chars()
                                        .take(draft.chars().count() / 2)
                                        .collect(),
                                    animate_typewriter: false,
                                    pinyin: None,
                                    choices: vec![],
                                    ime_vis_start: 1.0,
                                    ime_vis_end: 1.0,
                                }),
                                cursor_move: None,
                                cursor_style: CursorStyle::IBeam,
                                subtitle: None,
                                active_cam,
                            },
                        );
                        clips.push(make_clip(
                            format!("{step_tag}_hesitate_erase"),
                            DurationSpec::Fixed { seconds: 0.62 },
                            layers_erase,
                            vec![sfx_event(0.10, 0.50, SynthPreset::KeyboardBackspace, 0.46)],
                            Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                        ));
                    }
                }

                // Main typing clip (with optional Pinyin IME candidate box!)
                let main_dur = duration
                    .unwrap_or_else(|| (text.chars().count() as f32 * 0.11 + 0.85).clamp(1.6, 3.6));
                let layers_type = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: Some(ImeOverlayState {
                            target: target.clone(),
                            typed_text: text.clone(),
                            animate_typewriter: true,
                            pinyin: ime_pinyin.clone(),
                            choices: ime_choices.clone(),
                            ime_vis_start: 0.48,
                            ime_vis_end: 0.90,
                        }),
                        cursor_move: None,
                        cursor_style: CursorStyle::IBeam,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let mut type_audio = vec![sfx_event(
                    0.08,
                    0.50,
                    SynthPreset::KeyboardTyping,
                    (main_dur * 0.74).max(0.5),
                )];
                if *send {
                    type_audio.push(sfx_event(
                        (main_dur * 0.90).max(0.3),
                        0.45,
                        SynthPreset::MouseClick,
                        0.12,
                    ));
                }
                clips.push(make_clip(
                    format!("{step_tag}_type"),
                    DurationSpec::Fixed { seconds: main_dur },
                    layers_type,
                    type_audio,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));

                // Commit sent message into the chat stream
                if *send {
                    if target == "ai" {
                        let show_ts =
                            state.last_ai_stamp_clock.as_deref() != Some(state.clock.as_str());
                        let timestamp = if show_ts {
                            state.last_ai_stamp_clock = Some(state.clock.clone());
                            Some(format!("今天 {}", state.clock))
                        } else {
                            None
                        };
                        state.ai.entries.push(AiEntry::UserMessage {
                            text: text.clone(),
                            timestamp,
                        });
                    } else if target == "qq" {
                        state.qq.entries.push(QqEntry::Message {
                            sender: state.config.user_name.clone(),
                            is_self: true,
                            time: format!("{}:08", state.clock),
                            text: text.clone(),
                            system_notice: None,
                        });
                    }
                    let layers_sent = build_desktop_layers(
                        &state,
                        &mut tc,
                        &FrameOverlay {
                            ime: None,
                            cursor_move: None,
                            cursor_style: CursorStyle::Arrow,
                            subtitle: None,
                            active_cam,
                        },
                    );
                    clips.push(make_clip(
                        format!("{step_tag}_sent"),
                        DurationSpec::Fixed { seconds: 0.55 },
                        layers_sent,
                        vec![],
                        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                    ));
                }
            }

            ScreenlifeStep::AiThink {
                seconds,
                tools,
                subtitle,
                clock,
                camera,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.ai.open = true;
                state.focus("ai");
                state.ai.entries.push(AiEntry::AssistantThink {
                    seconds: *seconds,
                    tools: tools.clone(),
                    active: true,
                });

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let has_alert = tools.iter().any(|t| t.status == ToolStatus::Alert);
                let dur = seconds.clamp(1.2, 4.0);
                let mut audio = vec![sfx_event(
                    (dur * 0.55).max(0.3),
                    0.36,
                    if has_alert {
                        SynthPreset::XpError
                    } else {
                        SynthPreset::AiThinkPulse
                    },
                    0.45,
                )];
                if tools.len() >= 2 {
                    audio.push(sfx_event(
                        (dur * 0.80).max(0.5),
                        0.30,
                        SynthPreset::AiThinkPulse,
                        0.35,
                    ));
                }
                clips.push(make_clip(
                    format!("{step_tag}_ai_think"),
                    DurationSpec::Fixed { seconds: dur },
                    layers,
                    audio,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::AiReply {
                text,
                segments,
                card,
                subtitle,
                voiceover,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.ai.open = true;
                state.focus("ai");
                let resolved_segments: Vec<String> = if !segments.is_empty() {
                    segments
                        .iter()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                } else {
                    let parts: Vec<String> = text
                        .split("\n\n")
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if parts.is_empty() {
                        vec![text.clone()]
                    } else {
                        parts
                    }
                };
                let char_count: usize = resolved_segments.iter().map(|s| s.chars().count()).sum();
                state.ai.entries.push(AiEntry::AssistantReply {
                    segments: resolved_segments,
                    card: card.clone(),
                    animate_stream: true,
                });

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let default_dur = duration.unwrap_or_else(|| {
                    let base = (char_count as f32 * 0.085 + 1.4).clamp(2.4, 5.4);
                    if card.is_some() {
                        base + 1.0
                    } else {
                        base
                    }
                });
                let mut audio = vec![sfx_event(0.05, 0.28, SynthPreset::AiThinkPulse, 0.32)];
                let dur_spec =
                    attach_voiceover(voiceover.as_deref(), &script.voice, default_dur, &mut audio);
                clips.push(make_clip(
                    format!("{step_tag}_ai_reply"),
                    dur_spec,
                    layers,
                    audio,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::ExplorerOpen {
                title,
                address,
                items,
                preview_image,
                preview_video,
                scene_3d,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.explorer.open = true;
                if let Some(r) = rect {
                    state.explorer.rect = *r;
                }
                state.explorer.title = title.clone();
                state.explorer.address = address.clone();
                state.explorer.items = items.clone();
                state.explorer.preview_image = preview_image.clone();
                state.explorer.preview_video = resolve_optional_3d(
                    preview_video.as_ref(),
                    scene_3d.as_ref(),
                    ctx,
                    script.meta.seed ^ (idx as u64 + 101),
                )?;
                state.focus("explorer");

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                clips.push(make_clip(
                    format!("{step_tag}_explorer"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    vec![sfx_event(0.05, 0.36, SynthPreset::MouseClick, 0.14)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::BrowserOpen {
                url,
                page_title,
                site_header,
                nav_tabs,
                section_title,
                headlines,
                post_title,
                post_meta,
                post_body,
                post_image,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.browser.open = true;
                if let Some(r) = rect {
                    state.browser.rect = *r;
                }
                state.browser.url = url.clone();
                state.browser.page_title = page_title.clone();
                state.browser.site_header = site_header.clone();
                if !nav_tabs.is_empty() {
                    state.browser.nav_tabs = nav_tabs.clone();
                }
                state.browser.section_title = section_title.clone();
                state.browser.headlines = headlines.clone();
                state.browser.post_title = post_title.clone();
                state.browser.post_meta = post_meta.clone();
                state.browser.post_body = post_body.clone();
                state.browser.post_image = post_image.clone();
                state.focus("browser");

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                clips.push(make_clip(
                    format!("{step_tag}_browser"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.5),
                    },
                    layers,
                    vec![sfx_event(0.05, 0.34, SynthPreset::MouseClick, 0.14)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::TerminalAlert {
                title,
                command,
                logs,
                alert_title,
                alert_body,
                alert_detail,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.terminal.open = true;
                if let Some(r) = rect {
                    state.terminal.rect = *r;
                }
                state.terminal.title = title.clone();
                state.terminal.command = command.clone();
                state.terminal.logs = logs.clone();
                state.terminal.alert_title = alert_title.clone();
                state.terminal.alert_body = alert_body.clone();
                state.terminal.alert_detail = alert_detail.clone();
                state.focus("terminal");

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let mut audio = vec![sfx_event(0.05, 0.58, SynthPreset::XpError, 0.45)];
                if alert_title.is_some() {
                    audio.push(sfx_event(0.08, 0.42, SynthPreset::SubBassHit, 0.90));
                }
                clips.push(make_clip(
                    format!("{step_tag}_terminal"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.6),
                    },
                    layers,
                    audio,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::Cutaway {
                media,
                video,
                scene_3d,
                caption,
                voiceover,
                vhs_look,
                duration,
            } => {
                let mut layers = vec![Layer::SolidRect {
                    rect: NormRect::FULL,
                    color: Rgba::rgb(8, 10, 12),
                    border_color: None,
                    border_width: 0.0,
                }];
                let resolved_vid = resolve_optional_3d(
                    video.as_ref(),
                    scene_3d.as_ref(),
                    ctx,
                    script.meta.seed ^ (idx as u64 + 777),
                )?;
                if let Some(vp) = resolved_vid {
                    layers.push(Layer::Video {
                        path: vp,
                        rect: NormRect::FULL,
                        fit: ImageFit::Cover,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.08,
                        zoom_start: 1.0,
                        zoom_end: 1.05,
                        trim_start_sec: 0.0,
                        speed: 1.0,
                        loop_video: true,
                        border_color: None,
                        border_width: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                } else if let Some(img) = media {
                    layers.push(Layer::Image {
                        path: img.clone(),
                        rect: NormRect::FULL,
                        fit: ImageFit::Cover,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.08,
                        zoom_start: 1.0,
                        zoom_end: 1.06,
                        visible_start: 0.0,
                        visible_end: 1.0,
                        clip_rect: None,
                    });
                }
                if let Some(cap) = caption {
                    layers.push(Layer::RoundedRect {
                        rect: NormRect::new(0.14, 0.875, 0.72, 0.068),
                        radius_px: 8.0,
                        color: Rgba::new(0, 0, 0, 175),
                        gradient_end_color: None,
                        border_color: None,
                        border_width: 0.0,
                        shadow_color: None,
                        shadow_blur_px: 0.0,
                        shadow_offset_y: 0.0,
                        clip_rect: None,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                    });
                    layers.push(Layer::TextBox {
                        text: cap.clone(),
                        rect: NormRect::new(0.16, 0.888, 0.68, 0.056),
                        font_size: 22.0,
                        line_height: 1.35,
                        color: Rgba::rgb(248, 248, 246),
                        font_family: Some("sans".into()),
                        bold: false,
                        align: TextAlign::Center,
                        typewriter: None,
                        redact_words: vec![],
                        corrupt: None,
                        glow_color: None,
                        glow_radius: 0,
                        shadow_color: Some(Rgba::new(0, 0, 0, 210)),
                        strikethrough: None,
                        visible_start: 0.0,
                        visible_end: 1.0,
                        clip_rect: None,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        highlight_bg: None,
                    });
                }
                let mut audio = vec![sfx_event(0.02, 0.36, SynthPreset::SubBassHit, 0.70)];
                let dur =
                    attach_voiceover(voiceover.as_deref(), &script.voice, *duration, &mut audio);
                let clip_fx = if *vhs_look {
                    vec![
                        EffectConfig::Vhs {
                            chroma_bleed: 3,
                            rgb_shift: 2,
                            grain: 0.14,
                            tracking_noise: 0.18,
                            dropouts: 0.08,
                        },
                        EffectConfig::Crt {
                            scanlines: 0.16,
                            vignette: 0.32,
                            curvature: 0.0,
                            flicker: 0.015,
                        },
                    ]
                } else {
                    vec![]
                };
                clips.push(Clip {
                    id: format!("{step_tag}_cutaway"),
                    duration: dur,
                    layers,
                    clip_fx,
                    audio_events: audio,
                    mute_beds: false,
                    transition_in: Some(Transition::BlackDip),
                    camera: None,
                });
            }

            ScreenlifeStep::CameraMove {
                camera,
                subtitle,
                voiceover,
                clock,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                let prev = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let next = state.resolve_camera(camera);
                state.cam_cx = next.0;
                state.cam_cy = next.1;
                state.cam_zoom = next.2;

                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: None,
                        cursor_style: CursorStyle::Arrow,
                        subtitle: None,
                        active_cam: next,
                    },
                );
                clips.push(make_clip(
                    format!("{step_tag}_cam_pan"),
                    DurationSpec::Fixed {
                        seconds: camera.pan_sec.unwrap_or(0.75).clamp(0.35, 2.0),
                    },
                    layers,
                    vec![],
                    Some(Camera2d {
                        start_cx: prev.0,
                        start_cy: prev.1,
                        start_zoom: prev.2,
                        end_cx: next.0,
                        end_cy: next.1,
                        end_zoom: next.2,
                        ease: CameraEase::EaseInOutCubic,
                    }),
                ));

                if subtitle.is_some() || voiceover.is_some() || *duration > 0.25 {
                    let hold_layers = build_desktop_layers(
                        &state,
                        &mut tc,
                        &FrameOverlay {
                            ime: None,
                            cursor_move: None,
                            cursor_style: CursorStyle::Arrow,
                            subtitle: subtitle.clone(),
                            active_cam: next,
                        },
                    );
                    let mut audio = Vec::new();
                    let dur = attach_voiceover(
                        voiceover.as_deref(),
                        &script.voice,
                        duration.max(0.6),
                        &mut audio,
                    );
                    clips.push(make_clip(
                        format!("{step_tag}_cam_hold"),
                        dur,
                        hold_layers,
                        audio,
                        Some(Camera2d::hold(next.0, next.1, next.2)),
                    ));
                }
            }
        }
    }

    let audio_beds = script.beds.clone().unwrap_or_else(|| {
        vec![
            AudioBed {
                kind: BedKind::PcCaseHum,
                gain: 0.08,
            },
            AudioBed {
                kind: BedKind::NightSuspensePad,
                gain: 0.11,
            },
        ]
    });

    Ok(Timeline {
        spec: VideoSpec {
            width: script.video.width,
            height: script.video.height,
            fps: script.video.fps,
            background: Rgba::rgb(20, 46, 98),
            seed: script.meta.seed,
            fonts_dir: script.video.fonts_dir.clone(),
        },
        clips,
        global_fx: vec![],
        audio_beds,
        audio_tracks: script.soundtracks.clone(),
        audio_master: AudioMasterConfig {
            sample_rate: 48_000,
            broadcast_glue: false,
            master_gain: 0.92,
        },
    })
}

fn emit_camera_transition(
    state: &mut DesktopState,
    tc: &mut TextCompiler,
    camera: Option<&CameraDirective>,
    step_tag: &str,
    clips: &mut Vec<Clip>,
) {
    let Some(dir) = camera else { return };
    let prev = (state.cam_cx, state.cam_cy, state.cam_zoom);
    let next = state.resolve_camera(dir);
    let changed = (prev.0 - next.0).abs() > 0.015
        || (prev.1 - next.1).abs() > 0.015
        || (prev.2 - next.2).abs() > 0.04;
    state.cam_cx = next.0;
    state.cam_cy = next.1;
    state.cam_zoom = next.2;

    if !changed {
        return;
    }
    let pan_sec = dir.pan_sec.unwrap_or(0.62).clamp(0.30, 1.80);
    let layers = build_desktop_layers(
        state,
        tc,
        &FrameOverlay {
            ime: None,
            cursor_move: None,
            cursor_style: CursorStyle::Arrow,
            subtitle: None,
            active_cam: prev,
        },
    );
    clips.push(make_clip(
        format!("{step_tag}_pan"),
        DurationSpec::Fixed { seconds: pan_sec },
        layers,
        vec![],
        Some(Camera2d {
            start_cx: prev.0,
            start_cy: prev.1,
            start_zoom: prev.2,
            end_cx: next.0,
            end_cy: next.1,
            end_zoom: next.2,
            ease: CameraEase::EaseInOutCubic,
        }),
    ));
}

fn resolve_optional_3d(
    explicit_video: Option<&PathBuf>,
    scene_3d: Option<&Screenlife3dScene>,
    ctx: &ScreenlifeCompileContext,
    seed: u64,
) -> Result<Option<PathBuf>> {
    if let Some(vp) = explicit_video {
        return Ok(Some(vp.clone()));
    }
    if let Some(s3d) = scene_3d {
        if ctx.materialize_3d {
            let mut spec = Scene3dSpec {
                preset: Some(s3d.preset),
                backend: s3d.backend,
                duration_sec: s3d.duration_sec,
                seed,
                ..Scene3dSpec::default()
            };
            if ctx.draft_3d {
                spec.width = 640;
                spec.height = 360;
                spec.fps = 15;
                spec.samples = 6;
            }
            let res = render_scene3d_video(&spec, &ctx.base_dir, &ctx.cache_dir, None)?;
            return Ok(Some(res.output_path));
        }
    }
    Ok(None)
}

fn attach_voiceover(
    voiceover: Option<&str>,
    voice: &crate::schema::ScreenlifeVoiceConfig,
    fallback_sec: f32,
    audio_events: &mut Vec<AudioEvent>,
) -> DurationSpec {
    if let Some(vo) = voiceover {
        if !vo.trim().is_empty() {
            audio_events.push(AudioEvent {
                offset_sec: 0.16,
                gain: 0.96,
                source: AudioSource::Tts {
                    text: vo.to_string(),
                    voice: voice.voice.clone(),
                    rate: voice.rate.clone(),
                    provider: Some(voice.provider.clone()),
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: Some(false),
            });
            return DurationSpec::AutoAudio {
                pad_before: 0.16,
                pad_after: 0.45,
                min_sec: fallback_sec.max(1.6),
            };
        }
    }
    DurationSpec::Fixed {
        seconds: fallback_sec.max(0.4),
    }
}

fn sfx_event(offset_sec: f32, gain: f32, preset: SynthPreset, duration_sec: f32) -> AudioEvent {
    AudioEvent {
        offset_sec,
        gain,
        source: AudioSource::Synth {
            preset,
            duration_sec,
        },
        fx: AudioClipFx::default(),
        allow_tail_bleed: false,
        duck_under_speech: None,
    }
}

fn make_clip(
    id: String,
    duration: DurationSpec,
    layers: Vec<Layer>,
    audio_events: Vec<AudioEvent>,
    camera: Option<Camera2d>,
) -> Clip {
    Clip {
        id,
        duration,
        layers,
        clip_fx: vec![],
        audio_events,
        mute_beds: false,
        transition_in: None,
        camera,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::*;
    use std::collections::HashMap;
    use vstruc_core::{audit_audio_timeline, resolve_timeline, validate_timeline};

    #[test]
    fn compiles_full_screenlife_script_with_zero_errors_and_zero_overlaps() {
        let script = ScreenlifeScript {
            pack: "screenlife".into(),
            meta: ScreenlifeMeta {
                title: "测试案件".into(),
                year: "2008".into(),
                clock_start: "19:28".into(),
                seed: 2008,
            },
            video: ScreenlifeVideoConfig::default(),
            desktop: DesktopConfig::default(),
            voice: ScreenlifeVoiceConfig::default(),
            beds: None,
            soundtracks: vec![],
            steps: vec![
                ScreenlifeStep::OpenWindow {
                    window: "ai".into(),
                    rect: None,
                    title: None,
                    greeting: Some("晚上好，许寻".into()),
                    subtitle: Some("三天后，我哥会去自首。".into()),
                    voiceover: None,
                    clock: None,
                    camera: None,
                    duration: 2.0,
                },
                ScreenlifeStep::ToastPopup {
                    app: ToastApp::Qq,
                    title: "QQ 提示".into(),
                    sender: "许平".into(),
                    body: "上线了".into(),
                    cursor_click: true,
                    subtitle: None,
                    clock: Some("19:30".into()),
                    camera: Some(CameraDirective {
                        target: "toast".into(),
                        focus: CameraFocusAnchor::Center,
                        zoom: Some(2.0),
                        cx: None,
                        cy: None,
                        pan_sec: Some(0.5),
                    }),
                    duration: 2.0,
                },
                ScreenlifeStep::QqMessage {
                    contact: Some("许平(41526087)".into()),
                    signature: Some("一中化学实验室".into()),
                    sender: "许平".into(),
                    is_self: false,
                    time: "19:30:12".into(),
                    text: "内存卡放房东那了。".into(),
                    system_notice: None,
                    subtitle: None,
                    clock: None,
                    camera: Some(CameraDirective {
                        target: "qq".into(),
                        focus: CameraFocusAnchor::Center,
                        zoom: Some(1.75),
                        cx: None,
                        cy: None,
                        pan_sec: Some(0.6),
                    }),
                    duration: 2.2,
                },
                ScreenlifeStep::UserType {
                    target: "ai".into(),
                    text: "帮我查省城急诊单。".into(),
                    ime_pinyin: Some("sheng'che".into()),
                    ime_choices: vec!["1.省城".into(), "2.省".into(), "3.生".into()],
                    hesitate_delete: Some("我哥真的".into()),
                    send: true,
                    subtitle: None,
                    clock: None,
                    camera: Some(CameraDirective {
                        target: "ai".into(),
                        focus: CameraFocusAnchor::Input,
                        zoom: Some(1.95),
                        cx: None,
                        cy: None,
                        pan_sec: Some(0.6),
                    }),
                    duration: Some(2.4),
                },
                ScreenlifeStep::AiThink {
                    seconds: 2.0,
                    tools: vec![AiToolCall {
                        label: "展开 MOV_0891 频谱与声波图".into(),
                        detail: None,
                        status: ToolStatus::Done,
                    }],
                    subtitle: None,
                    clock: None,
                    camera: Some(CameraDirective {
                        target: "ai".into(),
                        focus: CameraFocusAnchor::Bottom,
                        zoom: Some(1.9),
                        cx: None,
                        cy: None,
                        pan_sec: Some(0.5),
                    }),
                },
                ScreenlifeStep::AiReply {
                    text: "机位没动，但声轨里先后录到了火车鸣笛和厂区集合号，间隔 3.5 秒。\n\n这说明拍摄者当时正站在废化肥厂南侧围墙外。".into(),
                    segments: vec![],
                    card: Some(AiEvidenceCard::Waveform {
                        title: "MOV_0891.avi · 原视频自带的声音".into(),
                        markers: vec![
                            WaveformMarker {
                                label: "火车鸣笛".into(),
                                at: 0.28,
                                span: 0.20,
                            },
                            WaveformMarker {
                                label: "集合号".into(),
                                at: 0.80,
                                span: 0.16,
                            },
                        ],
                        span_label: Some("3.5 秒".into()),
                    }),
                    subtitle: None,
                    voiceover: None,
                    clock: None,
                    camera: None,
                    duration: Some(3.0),
                },
                ScreenlifeStep::TerminalAlert {
                    title: "Gemini Agent - 安全沙盒分析结果".into(),
                    command: "gemini-sandbox --analyze 40万转账回单.jpg.exe".into(),
                    logs: vec!["17.986 10.0.2.15:1043 -> 221.228.x.x:8000 PSH".into()],
                    alert_title: Some("灰鸽子远控木马 · 已隔离".into()),
                    alert_body: Some("点开它，他就能开你的摄像头、翻你的硬盘。".into()),
                    alert_detail: Some("沙盒进程已阻断".into()),
                    rect: None,
                    subtitle: None,
                    clock: None,
                    camera: Some(CameraDirective {
                        target: "terminal".into(),
                        focus: CameraFocusAnchor::Center,
                        zoom: Some(1.65),
                        cx: None,
                        cy: None,
                        pan_sec: Some(0.5),
                    }),
                    duration: 2.4,
                },
            ],
        };

        let tl =
            compile_screenlife_script_with_context(&script, &ScreenlifeCompileContext::default())
                .expect("screenlife compile");
        let report = validate_timeline(&tl, None);
        assert!(report.ok, "Validation failed: {:?}", report.errors);
        let resolved = resolve_timeline(tl, &HashMap::new());
        let audit = audit_audio_timeline(&resolved);
        assert_eq!(audit.tts_overlaps, 0);
        assert!(resolved.clips.len() >= 10);
    }
}
