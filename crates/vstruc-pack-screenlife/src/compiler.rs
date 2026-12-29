use crate::events::{AiEventPayload, AiToolEventKind, ImeMode};
use crate::ime_dict::{build_auto_ime_ops, contains_hanzi};
use crate::schema::{
    CameraDirective, DesktopOs, InputEditOp, InputEditOpKind, Screenlife3dScene, ScreenlifeScript,
    ScreenlifeStep, SogouPhrase, ToastApp, ToolStatus,
};
use crate::state::{
    AiDraft, AiEntry, DesktopState, ImeOverlayState, InputFrame, InputTrack, QqEntry, ToastState,
    AI_DRAFT_MAX_BYTES, IME_MAX_BYTES,
};
use crate::wallpaper::{
    ensure_macos_aqua_wave_wallpaper, ensure_macos_aurora_wallpaper,
    ensure_procedural_bliss_wallpaper,
};
use crate::widgets::{build_desktop_layers, build_input_layers, FrameOverlay};
use anyhow::{ensure, Context, Result};
use std::path::PathBuf;
use unicode_segmentation::UnicodeSegmentation;
use vstruc_core::{
    AssetKind, AssetLibraryResolver, AudioBed, AudioClipFx, AudioEvent, AudioMasterConfig,
    AudioSource, BedKind, Camera2d, CameraEase, Clip, CursorStyle, DurationSpec, EffectConfig,
    ImageFit, Layer, NormRect, Rgba, SynthPreset, TextAlign, Timeline, Transition, VideoSpec,
};
use vstruc_render::text::TextCompiler;
use vstruc_sandbox::{render_scene3d_video, Scene3dSpec};

#[derive(Debug, Clone)]
pub struct ScreenlifeCompileContext {
    pub base_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub materialize_3d: bool,
    pub draft_3d: bool,
    /// Enable high-fidelity Headless Chrome HTML/CSS rendering for AI UI windows (when `ai_renderer != rust`).
    pub materialize_web_ui: bool,
}

impl Default for ScreenlifeCompileContext {
    fn default() -> Self {
        Self {
            base_dir: PathBuf::from("."),
            cache_dir: PathBuf::from(".vstruc-cache"),
            materialize_3d: false,
            draft_3d: false,
            materialize_web_ui: false,
        }
    }
}

pub fn compile_screenlife_script_with_context(
    script: &ScreenlifeScript,
    ctx: &ScreenlifeCompileContext,
) -> Result<Timeline> {
    let web_ui_scope = crate::web_ui::WebUiScope::enter(
        ctx.base_dir.clone(),
        ctx.cache_dir.clone(),
        ctx.materialize_web_ui,
        script.desktop.ai_renderer,
    );
    let mut state = DesktopState::new(script.desktop.clone(), script.meta.clock_start.clone());
    state.asset_resolver = AssetLibraryResolver::for_project(
        Some(&ctx.base_dir),
        script.desktop.asset_library.as_deref(),
    );
    let qc = script.desktop.xp_assets.is_some();
    ensure!(
        !qc || !matches!(
            script.desktop.os,
            DesktopOs::DarkMonitor | DesktopOs::MacOsAqua
        ),
        "desktop.xp_assets: qingchuan_2008 requires xp_bliss or xp_classic"
    );
    // Resolve wallpaper: explicit path -> built-in wallpaper id -> project assets_lib/wallpapers/ -> OS default
    if let Some(wp_ref) = &script.desktop.wallpaper {
        let wp_str = wp_ref.to_string_lossy();
        let norm = wp_str.trim().to_ascii_lowercase();
        if norm == "aurora" || norm == "macos_aurora" {
            state.resolved_wallpaper = ensure_macos_aurora_wallpaper(&ctx.cache_dir).ok();
            state.config.wallpaper = None;
        } else if norm == "aqua_wave" || norm == "macos_aqua_wave" {
            state.resolved_wallpaper = ensure_macos_aqua_wave_wallpaper(&ctx.cache_dir).ok();
            state.config.wallpaper = None;
        } else if !ctx.base_dir.join(wp_ref).is_file() && !wp_ref.is_absolute() {
            if let Some(found) = state
                .asset_resolver
                .resolve(AssetKind::Wallpaper, &wp_str)
                .and_then(|a| a.path)
            {
                state.resolved_wallpaper = Some(found);
                state.config.wallpaper = None;
            }
        }
    } else if qc {
        state.resolved_wallpaper = Some(crate::wallpaper::qingchuan(&ctx.cache_dir)?);
    } else if script.desktop.os == DesktopOs::MacOsAqua {
        if let Ok(wp) = ensure_macos_aurora_wallpaper(&ctx.cache_dir) {
            state.resolved_wallpaper = Some(wp);
        }
    } else if script.desktop.os == DesktopOs::XpBliss {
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
            ScreenlifeStep::XpShell {
                prop,
                camera,
                duration,
            } => {
                ensure!(qc, "xp_shell requires desktop.xp_assets: qingchuan_2008");
                let start = (state.cursor_x, state.cursor_y);
                let ((pre_x, pre_y), pre_style) = crate::xp::preview_cursor(&state, prop)?;
                // 1. Pre-click cursor movement & click on the BEFORE state (true OS causality: click first, popup after!)
                let click_dur = match prop {
                    crate::XpProp::StartMenu { .. } => 0.40,
                    crate::XpProp::Select { .. } => 0.36,
                    crate::XpProp::ContextMenu { .. } => 0.28,
                    crate::XpProp::Properties { .. } => 0.26,
                    crate::XpProp::Dismiss => 0.24,
                };
                let pre_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let moved_before_click = (start.0 - pre_x).hypot(start.1 - pre_y) > 0.004;
                let needs_click = !matches!(prop, crate::XpProp::Dismiss)
                    || matches!(state.shell.overlay, Some(crate::XpProp::Properties { .. }));
                if needs_click {
                    let pre_layers = build_desktop_layers(
                        &state,
                        &mut tc,
                        &FrameOverlay {
                            ime: None,
                            cursor_move: Some((start.0, start.1, pre_x, pre_y, Some(0.76))),
                            cursor_style: pre_style,
                            subtitle: None,
                            active_cam: pre_cam,
                        },
                    );
                    clips.push(make_clip(
                        format!("{step_tag}_click"),
                        DurationSpec::Fixed { seconds: click_dur },
                        pre_layers,
                        vec![sfx_event(
                            click_dur * 0.76,
                            0.62,
                            SynthPreset::MouseClick,
                            0.12,
                        )],
                        Some(Camera2d::hold(pre_cam.0, pre_cam.1, pre_cam.2)),
                    ));
                    state.cursor_x = pre_x;
                    state.cursor_y = pre_y;
                } else if moved_before_click {
                    state.cursor_x = pre_x;
                    state.cursor_y = pre_y;
                }

                // 2. Apply state change (menu/selection/dialog appears right after the click)
                let (post_x, post_y) = crate::xp::apply(&mut state, prop)?;
                // 3. Smooth camera pan if requested (without teleporting cursor to post target early)
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);

                // 4. Move cursor smoothly to highlighted item / dialog OK button (no phantom extra click)
                let after_start = (state.cursor_x, state.cursor_y);
                let has_follow_move =
                    (after_start.0 - post_x).hypot(after_start.1 - post_y) > 0.004;
                state.cursor_x = post_x;
                state.cursor_y = post_y;
                let hold_sec = if needs_click {
                    (duration - click_dur).max(0.25)
                } else {
                    duration.max(0.25)
                };
                let layers = build_desktop_layers(
                    &state,
                    &mut tc,
                    &FrameOverlay {
                        ime: None,
                        cursor_move: has_follow_move.then_some((
                            after_start.0,
                            after_start.1,
                            post_x,
                            post_y,
                            None,
                        )),
                        cursor_style: CursorStyle::Arrow,
                        subtitle: None,
                        active_cam,
                    },
                );
                clips.push(make_clip(
                    format!("{step_tag}_shell"),
                    DurationSpec::Fixed { seconds: hold_sec },
                    layers,
                    vec![],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }
            ScreenlifeStep::OpenWindow {
                window,
                rect,
                title,
                greeting,
                subtitle,
                voiceover,
                audio_file,
                audio_broadcast,
                instant,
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
                    "notepad" => {
                        state.notepad.open = true;
                        if let Some(r) = rect {
                            state.notepad.rect = *r;
                        }
                        if let Some(t) = title {
                            state.notepad.title = t.clone();
                        }
                    }
                    "player" => {
                        state.player.open = true;
                        if let Some(r) = rect {
                            state.player.rect = *r;
                        }
                        if let Some(t) = title {
                            state.player.title = t.clone();
                        }
                    }
                    _ => {}
                }
                state.focus(window);
                if *instant {
                    if let Some(cam) = camera {
                        let next = state.resolve_camera(cam);
                        state.cam_cx = next.0;
                        state.cam_cy = next.1;
                        state.cam_zoom = next.2;
                    }
                    continue;
                }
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
                let mut audio_events = vec![sfx_event(0.05, 0.52, SynthPreset::MouseClick, 0.12)];
                let dur = attach_voiceover_or_file(
                    voiceover.as_deref(),
                    audio_file.as_deref(),
                    *audio_broadcast,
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
                    vec![sfx_event(0.04, 0.54, SynthPreset::MouseClick, 0.12)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::FocusWindow {
                window,
                click_taskbar,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                let clicked_tb = if qc && *click_taskbar {
                    emit_taskbar_click(&mut state, &mut tc, window, &step_tag, &mut clips)
                } else {
                    false
                };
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
                let audio = if clicked_tb {
                    vec![]
                } else {
                    vec![sfx_event(0.04, 0.52, SynthPreset::MouseClick, 0.12)]
                };
                clips.push(make_clip(
                    format!("{step_tag}_focus_{window}"),
                    DurationSpec::Fixed {
                        seconds: duration.max(0.4),
                    },
                    layers,
                    audio,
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
                if qc && *app == ToastApp::Qq {
                    ensure!(
                        !state.qq.open,
                        "{step_tag} toast_popup(app: qq) cannot fire while QQ window is already open; use qq_message(background: true) to flash the taskbar tab orange or qq_nudge instead"
                    );
                }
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
                let (target_x, target_y, cursor_style) =
                    if qc && *cursor_click && *app == ToastApp::Qq {
                        // Aim classic XP Hand cursor cleanly onto the "查看消息" link on the 2008 QQ popup
                        (tr.x + tr.w * 0.84, tr.y + tr.h * 0.87, CursorStyle::Hand)
                    } else {
                        (tr.x + tr.w * 0.52, tr.y + tr.h * 0.62, CursorStyle::Arrow)
                    };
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
                        cursor_style,
                        subtitle: subtitle.clone(),
                        active_cam,
                    },
                );
                let ping_preset = match app {
                    ToastApp::Qq => SynthPreset::ImOnlineCough,
                    ToastApp::Fetion => SynthPreset::XpNotify,
                    ToastApp::System => {
                        if qc {
                            SynthPreset::XpBalloon
                        } else {
                            SynthPreset::XpNotify
                        }
                    }
                    ToastApp::Usb => SynthPreset::UsbConnect,
                };
                let mut audio = vec![sfx_event(0.08, 0.56, ping_preset, 0.42)];
                if *cursor_click {
                    audio.push(sfx_event(
                        (duration * 0.76).max(0.2),
                        0.64,
                        SynthPreset::MouseClick,
                        0.12,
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
                if *cursor_click || (qc && matches!(app, ToastApp::System | ToastApp::Usb)) {
                    state.toast = None;
                    if *cursor_click {
                        state.shell = Default::default();
                    }
                }
            }

            ScreenlifeStep::QqMessage {
                contact,
                signature,
                sender,
                is_self,
                background,
                time,
                text,
                typing_before_sec,
                system_notice,
                subtitle,
                instant,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if *background {
                    ensure!(
                        state.qq.open,
                        "{step_tag} qq_message(background: true) requires QQ to already be open"
                    );
                } else {
                    state.qq.open = true;
                }
                if let Some(ct) = contact {
                    state.qq.contact = ct.clone();
                }
                if let Some(sig) = signature {
                    state.qq.signature = sig.clone();
                }
                if *background {
                    if state.z_order.last().map(String::as_str) != Some("qq") {
                        state.flashing_window = Some("qq".into());
                    }
                } else {
                    state.toast = None;
                    state.focus("qq");
                }
                if !*instant {
                    emit_camera_transition(
                        &mut state,
                        &mut tc,
                        camera.as_ref(),
                        &step_tag,
                        &mut clips,
                    );
                    if let Some(wait_sec) = typing_before_sec.filter(|s| *s > 0.15) {
                        state.qq.typing_indicator = Some(format!("{sender} 正在输入..."));
                        let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                        let wait_layers = build_desktop_layers(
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
                            format!("{step_tag}_qq_typing"),
                            DurationSpec::Fixed { seconds: wait_sec },
                            wait_layers,
                            vec![],
                            Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                        ));
                        state.qq.typing_indicator = None;
                    }
                }
                state.qq.typing_indicator = None;
                state.qq.entries.push(QqEntry::Message {
                    sender: sender.clone(),
                    is_self: *is_self,
                    time: time.clone(),
                    text: text.clone(),
                    system_notice: system_notice.clone(),
                });
                if *instant {
                    continue;
                }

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
                let sfx = if text.trim().is_empty() && system_notice.is_some() {
                    sfx_event(0.05, 0.40, SynthPreset::XpError, 0.30)
                } else if *is_self {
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
                if qc {
                    ensure!(
                        (0.0..=1.0).contains(progress_start)
                            && (*progress_start..=1.0).contains(progress_end),
                        "QQ requires 0 <= progress_start <= progress_end <= 1"
                    );
                    emit_camera_transition(
                        &mut state,
                        &mut tc,
                        camera.as_ref(),
                        &step_tag,
                        &mut clips,
                    );
                }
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
                if !qc {
                    emit_camera_transition(
                        &mut state,
                        &mut tc,
                        camera.as_ref(),
                        &step_tag,
                        &mut clips,
                    );
                }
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
                ime,
                ime_pinyin,
                ime_choices,
                hesitate_delete,
                send,
                attachments,
                instant,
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
                if *instant {
                    if *send {
                        if target == "ai" {
                            state.push_ai_user_message_with_attachments(
                                text.clone(),
                                attachments.clone(),
                            );
                        } else if target == "qq" {
                            state.qq.entries.push(QqEntry::Message {
                                sender: state.config.user_name.clone(),
                                is_self: true,
                                time: format!("{}:08", state.clock),
                                text: text.clone(),
                                system_notice: None,
                            });
                        }
                    }
                    continue;
                }
                // Deterministic auto-IME:
                // - Causal mode (Qingchuan XP, QQ, unified AI header, or explicit `ime: always`)
                //   expands via built-in Pinyin dictionary so EVERY Chinese phrase pops up IME.
                // - Legacy UserType mode preserves exact legacy clip structure while auto-filling
                //   dictionary Pinyin/candidates whenever `ime_pinyin` was omitted!
                let auto_dict_ime =
                    *ime != ImeMode::Off && (*ime == ImeMode::Always || contains_hanzi(text));
                let use_causal_ime =
                    *ime == ImeMode::Always || qc || target == "qq" || state.config.ai_header_model;
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);

                if use_causal_ime {
                    emit_composer_click(
                        &mut state,
                        &mut tc,
                        target,
                        qc,
                        subtitle.as_deref(),
                        &step_tag,
                        &mut clips,
                    );
                    if target == "ai" && !attachments.is_empty() {
                        state
                            .ai_draft
                            .get_or_insert_with(AiDraft::default)
                            .set_pending_attachments(attachments.clone());
                    }
                    let fps = script.video.fps;
                    let (ops, total_dur) = if auto_dict_ime {
                        build_auto_ime_ops(
                            text,
                            ime_pinyin.as_deref(),
                            ime_choices,
                            hesitate_delete.as_deref(),
                            None,
                            *send,
                            *duration,
                        )
                    } else {
                        build_causal_user_type_ops(
                            text,
                            ime_pinyin.as_deref(),
                            ime_choices,
                            hesitate_delete.as_deref(),
                            *send,
                            *duration,
                        )
                    };
                    let edit_context = || format!("{step_tag} user_type at {fps} FPS");
                    let plan =
                        InputEditPlan::new(&ops, total_dur, fps).with_context(edit_context)?;
                    emit_input_edit(
                        &mut state,
                        &mut tc,
                        &mut clips,
                        &step_tag,
                        target,
                        subtitle.as_deref(),
                        plan,
                    )
                    .with_context(edit_context)?;
                    continue;
                }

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

                // Main typing clip (auto-populates Pinyin IME from built-in dictionary if omitted!)
                let (resolved_py, resolved_choices) = if ime_pinyin.is_none() && auto_dict_ime {
                    crate::ime_dict::segment_text_for_ime(text)
                        .into_iter()
                        .find_map(|seg| match seg {
                            crate::ime_dict::ImeSegment::Chinese {
                                pinyin, candidates, ..
                            } => Some((
                                Some(pinyin),
                                candidates
                                    .into_iter()
                                    .enumerate()
                                    .map(|(i, c)| format!("{}.{}", i + 1, c))
                                    .collect(),
                            )),
                            _ => None,
                        })
                        .unwrap_or_else(|| (ime_pinyin.clone(), ime_choices.clone()))
                } else {
                    (ime_pinyin.clone(), ime_choices.clone())
                };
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
                            pinyin: resolved_py,
                            choices: resolved_choices,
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
                        state.push_ai_user_message_with_attachments(
                            text.clone(),
                            attachments.clone(),
                        );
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

            ScreenlifeStep::Typing {
                target,
                text,
                ime,
                hesitate_delete,
                typo_word,
                send,
                attachments,
                instant,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                ensure!(
                    target == "ai" || target == "qq",
                    "{step_tag} typing event only supports target `ai` or `qq`, got `{target}`"
                );
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if target == "ai" {
                    state.ai.open = true;
                } else {
                    state.qq.open = true;
                }
                state.focus(target);
                if *instant {
                    if *send {
                        if target == "ai" {
                            state.push_ai_user_message_with_attachments(
                                text.clone(),
                                attachments.clone(),
                            );
                        } else {
                            state.qq.entries.push(QqEntry::Message {
                                sender: state.config.user_name.clone(),
                                is_self: true,
                                time: format!("{}:08", state.clock),
                                text: text.clone(),
                                system_notice: None,
                            });
                        }
                    }
                    continue;
                }
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                emit_composer_click(
                    &mut state,
                    &mut tc,
                    target,
                    qc,
                    subtitle.as_deref(),
                    &step_tag,
                    &mut clips,
                );
                if target == "ai" && !attachments.is_empty() {
                    state
                        .ai_draft
                        .get_or_insert_with(AiDraft::default)
                        .set_pending_attachments(attachments.clone());
                }
                let fps = script.video.fps;
                let (ops, total_dur) = if *ime == ImeMode::Off {
                    build_causal_user_type_ops(
                        text,
                        None,
                        &[],
                        hesitate_delete.as_deref(),
                        *send,
                        *duration,
                    )
                } else {
                    build_auto_ime_ops(
                        text,
                        None,
                        &[],
                        hesitate_delete.as_deref(),
                        typo_word.as_deref(),
                        *send,
                        *duration,
                    )
                };
                let edit_context = || format!("{step_tag} typing event at {fps} FPS");
                let plan = InputEditPlan::new(&ops, total_dur, fps).with_context(edit_context)?;
                emit_input_edit(
                    &mut state,
                    &mut tc,
                    &mut clips,
                    &step_tag,
                    target,
                    subtitle.as_deref(),
                    plan,
                )
                .with_context(edit_context)?;
            }

            ScreenlifeStep::AiEvent {
                payload,
                processing_status,
                subtitle,
                voiceover,
                audio_file,
                audio_broadcast,
                instant,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.ai.open = true;
                state.focus("ai");
                if let Some(ps) = processing_status {
                    state.ai.processing_status = if ps.trim().is_empty() {
                        None
                    } else {
                        Some(ps.clone())
                    };
                }

                match payload {
                    AiEventPayload::DeepThink {
                        thoughts,
                        summary,
                        seconds,
                    } => {
                        let sec = seconds.unwrap_or(2.2).clamp(1.0, 9.0);
                        if *instant {
                            state.ai.entries.push(AiEntry::AssistantThink {
                                seconds: sec,
                                thoughts: thoughts.clone(),
                                summary: summary.clone(),
                                tools: vec![],
                                active: false,
                            });
                            continue;
                        }
                        emit_camera_transition(
                            &mut state,
                            &mut tc,
                            camera.as_ref(),
                            &step_tag,
                            &mut clips,
                        );
                        state.ai.entries.push(AiEntry::AssistantThink {
                            seconds: sec,
                            thoughts: thoughts.clone(),
                            summary: summary.clone(),
                            tools: vec![],
                            active: true,
                        });
                        state.ai.anim_phase =
                            Some(crate::state::AiAnimPhase::Thinking { duration_sec: sec });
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
                        state.ai.anim_phase = None;
                        clips.push(make_clip(
                            format!("{step_tag}_ai_event_think"),
                            DurationSpec::Fixed { seconds: sec },
                            layers,
                            vec![sfx_event(0.12, 0.26, SynthPreset::AiThinkPulse, 0.28)],
                            Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                        ));
                    }
                    AiEventPayload::TextReply {
                        text,
                        segments,
                        proactive_badge,
                    } => {
                        for entry in &mut state.ai.entries {
                            if let AiEntry::AssistantThink { active, .. } = entry {
                                *active = false;
                            }
                        }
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
                        if *instant {
                            state.ai.entries.push(AiEntry::AssistantReply {
                                segments: resolved_segments,
                                card: None,
                                proactive_badge: proactive_badge.clone(),
                                animate_stream: false,
                            });
                            continue;
                        }
                        let char_count: usize =
                            resolved_segments.iter().map(|s| s.chars().count()).sum();
                        emit_camera_transition(
                            &mut state,
                            &mut tc,
                            camera.as_ref(),
                            &step_tag,
                            &mut clips,
                        );
                        state.ai.entries.push(AiEntry::AssistantReply {
                            segments: resolved_segments,
                            card: None,
                            proactive_badge: proactive_badge.clone(),
                            animate_stream: true,
                        });
                        let fallback_dur = duration
                            .unwrap_or_else(|| (char_count as f32 * 0.048 + 1.3).clamp(2.2, 6.5));
                        state.ai.anim_phase = Some(crate::state::AiAnimPhase::StreamingReply {
                            duration_sec: fallback_dur,
                        });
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
                        state.ai.anim_phase = None;
                        let mut audio =
                            vec![sfx_event(0.08, 0.24, SynthPreset::AiThinkPulse, 0.26)];
                        let dur = attach_voiceover_or_file(
                            voiceover.as_deref(),
                            audio_file.as_deref(),
                            *audio_broadcast,
                            &script.voice,
                            fallback_dur,
                            &mut audio,
                        );
                        clips.push(make_clip(
                            format!("{step_tag}_ai_event_reply"),
                            dur,
                            layers,
                            audio,
                            Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                        ));
                    }
                    AiEventPayload::ToolCall {
                        tool,
                        think_sec,
                        thoughts,
                        summary,
                        reply_text,
                    } => {
                        let tool_card = tool.to_running_tool_call();
                        let is_alert = tool_card.status == ToolStatus::Alert;
                        let run_sec = think_sec.unwrap_or(2.0).clamp(0.9, 6.0);
                        let summary_text =
                            summary.clone().unwrap_or_else(|| tool.default_summary());
                        let evidence = tool.to_evidence_card();
                        let reply = reply_text
                            .clone()
                            .unwrap_or_else(|| tool.default_reply_text());
                        let speech_audio = match tool {
                            AiToolEventKind::SpeechGenerate { audio_file: af, .. } => af.as_deref(),
                            _ => None,
                        };

                        if *instant {
                            state.ai.entries.push(AiEntry::AssistantThink {
                                seconds: run_sec,
                                thoughts: thoughts.clone(),
                                summary: Some(summary_text),
                                tools: vec![tool_card],
                                active: false,
                            });
                            state.ai.entries.push(AiEntry::AssistantReply {
                                segments: vec![reply],
                                card: evidence,
                                proactive_badge: None,
                                animate_stream: false,
                            });
                            continue;
                        }

                        emit_camera_transition(
                            &mut state,
                            &mut tc,
                            camera.as_ref(),
                            &step_tag,
                            &mut clips,
                        );
                        let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);

                        // Beat 1: Deterministic running tool card + animated Gemini particle thinking wave
                        state.ai.entries.push(AiEntry::AssistantThink {
                            seconds: run_sec,
                            thoughts: thoughts.clone(),
                            summary: Some(summary_text),
                            tools: vec![tool_card],
                            active: true,
                        });
                        state.ai.anim_phase = Some(crate::state::AiAnimPhase::Thinking {
                            duration_sec: run_sec,
                        });
                        let layers_run = build_desktop_layers(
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
                        state.ai.anim_phase = None;
                        let run_audio = vec![
                            sfx_event(0.10, 0.25, SynthPreset::AiThinkPulse, 0.26),
                            sfx_event(
                                (run_sec * 0.72).max(0.4),
                                if is_alert { 0.42 } else { 0.28 },
                                if is_alert {
                                    SynthPreset::XpError
                                } else {
                                    SynthPreset::AiThinkPulse
                                },
                                0.34,
                            ),
                        ];
                        clips.push(make_clip(
                            format!("{step_tag}_ai_tool_run"),
                            DurationSpec::Fixed { seconds: run_sec },
                            layers_run,
                            run_audio,
                            Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                        ));

                        // Beat 2: Collapse thinking + reveal deterministic tool output card + reply
                        for entry in &mut state.ai.entries {
                            if let AiEntry::AssistantThink { active, .. } = entry {
                                *active = false;
                            }
                        }
                        let segments: Vec<String> = reply
                            .split("\n\n")
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        let char_count: usize = segments.iter().map(|s| s.chars().count()).sum();
                        state.ai.entries.push(AiEntry::AssistantReply {
                            segments: if segments.is_empty() {
                                vec![reply]
                            } else {
                                segments
                            },
                            card: evidence,
                            proactive_badge: None,
                            animate_stream: true,
                        });
                        let reply_dur = duration
                            .unwrap_or_else(|| (char_count as f32 * 0.045 + 2.2).clamp(2.6, 6.0));
                        state.ai.anim_phase = Some(crate::state::AiAnimPhase::StreamingReply {
                            duration_sec: reply_dur,
                        });
                        let layers_done = build_desktop_layers(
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
                        state.ai.anim_phase = None;
                        let mut done_audio =
                            vec![sfx_event(0.06, 0.24, SynthPreset::AiThinkPulse, 0.24)];
                        let effective_audio = audio_file.as_deref().or(speech_audio);
                        let dur = attach_voiceover_or_file(
                            voiceover.as_deref(),
                            effective_audio,
                            *audio_broadcast,
                            &script.voice,
                            reply_dur,
                            &mut done_audio,
                        );
                        clips.push(make_clip(
                            format!("{step_tag}_ai_tool_done"),
                            dur,
                            layers_done,
                            done_audio,
                            Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                        ));
                    }
                }
            }

            ScreenlifeStep::InputEdit {
                target,
                clock,
                subtitle,
                camera,
                duration,
                ops,
            } => {
                ensure!(
                    target == "ai" || target == "qq",
                    "{step_tag} input_edit only supports target `ai` or `qq`, got `{target}`"
                );
                let fps = script.video.fps;
                let edit_context = || format!("{step_tag} input_edit at {fps} FPS");
                let plan = InputEditPlan::new(ops, *duration, fps).with_context(edit_context)?;
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if target == "ai" {
                    state.ai.open = true;
                } else {
                    state.qq.open = true;
                }
                state.focus(target);
                // Show the already-held draft while the camera travels. No new key is
                // applied until frame zero of the edit after the pan.
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let composer_pt = composer_cursor_point(&state, target, qc);
                state.cursor_x = composer_pt.0;
                state.cursor_y = composer_pt.1;
                emit_input_edit(
                    &mut state,
                    &mut tc,
                    &mut clips,
                    &step_tag,
                    target,
                    subtitle.as_deref(),
                    plan,
                )
                .with_context(edit_context)?;
            }

            ScreenlifeStep::AiThink {
                seconds,
                thoughts,
                summary,
                processing_status,
                tools,
                instant,
                subtitle,
                clock,
                camera,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.ai.open = true;
                state.focus("ai");
                if let Some(ps) = processing_status {
                    state.ai.processing_status = if ps.trim().is_empty() {
                        None
                    } else {
                        Some(ps.clone())
                    };
                }
                if *instant {
                    state.ai.entries.push(AiEntry::AssistantThink {
                        seconds: *seconds,
                        thoughts: thoughts.clone(),
                        summary: summary.clone(),
                        tools: tools.clone(),
                        active: false,
                    });
                    continue;
                }

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                state.ai.entries.push(AiEntry::AssistantThink {
                    seconds: *seconds,
                    thoughts: thoughts.clone(),
                    summary: summary.clone(),
                    tools: tools.clone(),
                    active: true,
                });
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
                let dur = seconds.clamp(1.0, 9.0);
                let mut audio = vec![sfx_event(0.12, 0.26, SynthPreset::AiThinkPulse, 0.28)];
                let tool_count = tools.len().max(1);
                for ti in 0..tool_count.min(4) {
                    let frac = ((ti as f32 + 0.65) / tool_count as f32).clamp(0.25, 0.90);
                    let is_tool_alert =
                        tools.get(ti).is_some_and(|t| t.status == ToolStatus::Alert);
                    audio.push(sfx_event(
                        (dur * frac).max(0.35),
                        if is_tool_alert { 0.42 } else { 0.30 },
                        if is_tool_alert || (has_alert && ti + 1 == tool_count) {
                            SynthPreset::XpError
                        } else {
                            SynthPreset::AiThinkPulse
                        },
                        0.38,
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
                proactive_badge,
                processing_status,
                subtitle,
                voiceover,
                audio_file,
                audio_broadcast,
                instant,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.ai.open = true;
                state.focus("ai");
                if let Some(ps) = processing_status {
                    state.ai.processing_status = if ps.trim().is_empty() {
                        None
                    } else {
                        Some(ps.clone())
                    };
                }
                // Collapse any prior active thinking block once the reply begins
                for entry in &mut state.ai.entries {
                    if let AiEntry::AssistantThink { active, .. } = entry {
                        *active = false;
                    }
                }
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
                let seg_count = resolved_segments.len().max(1);
                if *instant {
                    state.ai.entries.push(AiEntry::AssistantReply {
                        segments: resolved_segments,
                        card: card.clone(),
                        proactive_badge: proactive_badge.clone(),
                        animate_stream: false,
                    });
                    continue;
                }

                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                let default_dur = duration.unwrap_or_else(|| {
                    let base = (char_count as f32 * 0.085 + 1.4).clamp(2.4, 5.4);
                    if card.is_some() {
                        base + 1.0
                    } else {
                        base
                    }
                });

                // Phase 1: Fast, realistic 2026 LLM streaming (~60 chars/sec, capped at ~2.4s),
                // decoupled from reading hold duration so text NEVER crawls slowly!
                let has_spoken = voiceover.as_deref().is_some_and(|v| !v.trim().is_empty())
                    || audio_file.is_some();
                let stream_dur = ((char_count as f32 / 60.0)
                    + (seg_count.saturating_sub(1) as f32 * 0.16))
                    .clamp(0.55, 2.40)
                    .min((default_dur - 0.8).max(0.55));
                let hold_dur = (default_dur - stream_dur).max(0.8);

                state.ai.entries.push(AiEntry::AssistantReply {
                    segments: resolved_segments,
                    card: card.clone(),
                    proactive_badge: proactive_badge.clone(),
                    animate_stream: true,
                });

                if !has_spoken && default_dur >= 1.8 {
                    let stream_layers = build_desktop_layers(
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
                        format!("{step_tag}_ai_stream"),
                        DurationSpec::Fixed {
                            seconds: stream_dur,
                        },
                        stream_layers,
                        vec![sfx_event(0.04, 0.24, SynthPreset::AiThinkPulse, 0.26)],
                        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                    ));

                    // Phase 2: Crisp, rock-solid static hold for comfortable reading
                    if let Some(AiEntry::AssistantReply { animate_stream, .. }) =
                        state.ai.entries.last_mut()
                    {
                        *animate_stream = false;
                    }
                    let hold_layers = build_desktop_layers(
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
                        format!("{step_tag}_ai_reply"),
                        DurationSpec::Fixed { seconds: hold_dur },
                        hold_layers,
                        vec![],
                        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                    ));
                } else {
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
                    let mut audio = vec![sfx_event(0.05, 0.28, SynthPreset::AiThinkPulse, 0.32)];
                    let dur_spec = attach_voiceover_or_file(
                        voiceover.as_deref(),
                        audio_file.as_deref(),
                        *audio_broadcast,
                        &script.voice,
                        default_dur,
                        &mut audio,
                    );
                    clips.push(make_clip(
                        format!("{step_tag}_ai_reply"),
                        dur_spec,
                        layers,
                        audio,
                        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                    ));
                }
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
                if qc {
                    emit_start_menu_confirm_click(&state, &mut tc, &step_tag, &mut clips);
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
                // Authentic 2008 brief Wait (arrow + hourglass) beat when opening a dense folder (> 4 items)
                if qc && preview_image.is_none() && preview_video.is_none() && items.len() >= 5 {
                    let wait_layers = build_desktop_layers(
                        &state,
                        &mut tc,
                        &FrameOverlay {
                            ime: None,
                            cursor_move: None,
                            cursor_style: CursorStyle::Wait,
                            subtitle: subtitle.clone(),
                            active_cam,
                        },
                    );
                    clips.push(make_clip(
                        format!("{step_tag}_wait"),
                        DurationSpec::Fixed { seconds: 0.24 },
                        wait_layers,
                        vec![
                            sfx_event(0.02, 0.34, SynthPreset::XpNavigate, 0.16),
                            sfx_event(0.04, 0.22, SynthPreset::HddSeek, 0.22),
                        ],
                        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                    ));
                }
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
                let nav_audio =
                    if qc && preview_image.is_none() && preview_video.is_none() && items.len() >= 5
                    {
                        vec![]
                    } else {
                        vec![sfx_event(
                            0.05,
                            0.36,
                            if qc {
                                SynthPreset::XpNavigate
                            } else {
                                SynthPreset::MouseClick
                            },
                            0.16,
                        )]
                    };
                clips.push(make_clip(
                    format!("{step_tag}_explorer"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    nav_audio,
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
                highlight_headlines,
                alert_banner,
                post_title,
                post_meta,
                post_body,
                replies,
                reveal_replies,
                post_image,
                traffic_cam,
                rect,
                subtitle,
                voiceover,
                audio_file,
                audio_broadcast,
                instant,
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
                state.browser.highlight_headlines = highlight_headlines.clone();
                state.browser.alert_banner = alert_banner.clone();
                state.browser.post_title = post_title.clone();
                state.browser.post_meta = post_meta.clone();
                state.browser.post_body = post_body.clone();
                state.browser.replies = replies.clone();
                state.browser.reveal_replies = *reveal_replies;
                state.browser.post_image = post_image.clone();
                state.browser.traffic_cam = traffic_cam.clone();
                state.focus("browser");
                if *instant {
                    continue;
                }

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
                let mut audio = vec![sfx_event(0.05, 0.56, SynthPreset::MouseClick, 0.12)];
                let dur = attach_voiceover_or_file(
                    voiceover.as_deref(),
                    audio_file.as_deref(),
                    *audio_broadcast,
                    &script.voice,
                    duration.max(1.5),
                    &mut audio,
                );
                clips.push(make_clip(
                    format!("{step_tag}_browser"),
                    dur,
                    layers,
                    audio,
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
                audio_file,
                audio_broadcast,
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
                        reading_role: Some(vstruc_core::ReadingRole::Subtitle),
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
                let dur = attach_voiceover_or_file(
                    voiceover.as_deref(),
                    audio_file.as_deref(),
                    *audio_broadcast,
                    &script.voice,
                    *duration,
                    &mut audio,
                );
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

            ScreenlifeStep::SogouType {
                target,
                phrases,
                punct,
                send,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                ensure!(
                    target == "ai" || target == "qq",
                    "{step_tag} sogou_type only supports target `ai` or `qq`, got `{target}`"
                );
                ensure!(
                    !phrases.is_empty(),
                    "{step_tag} sogou_type requires at least one phrase"
                );
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if target == "ai" {
                    state.ai.open = true;
                } else {
                    state.qq.open = true;
                }
                state.focus(target);
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                emit_composer_click(
                    &mut state,
                    &mut tc,
                    target,
                    qc,
                    subtitle.as_deref(),
                    &step_tag,
                    &mut clips,
                );
                let fps = script.video.fps;
                let (ops, total_dur) =
                    expand_sogou_phrases(phrases, punct.as_deref(), *send, *duration);
                let edit_context = || format!("{step_tag} sogou_type at {fps} FPS");
                let plan = InputEditPlan::new(&ops, total_dur, fps).with_context(edit_context)?;
                emit_input_edit(
                    &mut state,
                    &mut tc,
                    &mut clips,
                    &step_tag,
                    target,
                    subtitle.as_deref(),
                    plan,
                )
                .with_context(edit_context)?;
            }

            ScreenlifeStep::QqNudge {
                contact,
                sender,
                time,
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
                state.toast = None;
                state.focus("qq");
                state.qq.entries.push(QqEntry::Message {
                    sender: sender.clone(),
                    is_self: false,
                    time: time.clone(),
                    text: format!("（{} 给您发送了一个窗口抖动。）", sender),
                    system_notice: None,
                });
                emit_camera_transition(&mut state, &mut tc, camera.as_ref(), &step_tag, &mut clips);
                let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
                // Rapid 6-beat classic 2008 QQ window shake!
                let shakes: [(f32, f32); 6] = [
                    (10., -4.),
                    (-10., 5.),
                    (9., 4.),
                    (-9., -4.),
                    (6., -2.),
                    (0., 0.),
                ];
                let mut shake_sec = 0.0f32;
                for (si, &(dx, dy)) in shakes.iter().enumerate() {
                    state.qq_shake_px = (dx, dy);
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
                    let audio = if si == 0 {
                        vec![sfx_event(0.0, 0.56, SynthPreset::QqNudge, 0.42)]
                    } else {
                        vec![]
                    };
                    clips.push(make_clip(
                        format!("{step_tag}_nudge_{si}"),
                        DurationSpec::Frames { frames: 2 },
                        layers,
                        audio,
                        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                    ));
                    shake_sec += 2.0 / script.video.fps.max(1) as f32;
                }
                state.qq_shake_px = (0.0, 0.0);
                let rest_dur = (duration - shake_sec).max(0.45);
                let hold_layers = build_desktop_layers(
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
                    format!("{step_tag}_nudge_hold"),
                    DurationSpec::Fixed { seconds: rest_dur },
                    hold_layers,
                    vec![],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::NotepadOpen {
                title,
                from_file,
                lines,
                highlight_line,
                highlight_lines,
                alert_lines,
                typewriter,
                cursor_line,
                instant,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if !*instant {
                    if let Some(fname) = from_file.as_deref() {
                        emit_file_double_click(&mut state, &mut tc, fname, &step_tag, &mut clips)?;
                    }
                }
                state.notepad.open = true;
                if let Some(r) = rect {
                    state.notepad.rect = *r;
                }
                state.notepad.title = title.clone();
                state.notepad.lines = lines.clone();
                state.notepad.highlight_line = *highlight_line;
                state.notepad.highlight_lines = highlight_lines.clone();
                state.notepad.alert_lines = alert_lines.clone();
                state.notepad.typewriter = *typewriter;
                state.notepad.cursor_line = *cursor_line;
                state.focus("notepad");
                if *instant {
                    state.notepad.typewriter = false;
                    continue;
                }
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
                let dur = duration.max(1.2);
                let mut audio = vec![sfx_event(0.04, 0.34, SynthPreset::XpNavigate, 0.16)];
                if *typewriter && !lines.is_empty() {
                    let clicks = (lines.len() * 3).clamp(4, 18);
                    for k in 0..clicks {
                        let t = 0.12 + (k as f32 / clicks as f32) * (dur * 0.72);
                        audio.push(sfx_event(t, 0.24, SynthPreset::KeyboardKeyTap, 0.045));
                    }
                }
                clips.push(make_clip(
                    format!("{step_tag}_notepad"),
                    DurationSpec::Fixed { seconds: dur },
                    layers,
                    audio,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::ViewerOpen {
                title,
                from_file,
                image,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if let Some(fname) = from_file.as_deref() {
                    emit_file_double_click(&mut state, &mut tc, fname, &step_tag, &mut clips)?;
                }
                state.viewer.open = true;
                if let Some(r) = rect {
                    state.viewer.rect = *r;
                }
                state.viewer.title = title.clone();
                state.viewer.image = Some(image.clone());
                state.focus("viewer");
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
                    format!("{step_tag}_viewer"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    vec![sfx_event(0.04, 0.34, SynthPreset::XpNavigate, 0.16)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::PlayerOpen {
                title,
                from_file,
                media,
                video,
                timecode,
                progress,
                playing,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if let Some(fname) = from_file.as_deref() {
                    emit_file_double_click(&mut state, &mut tc, fname, &step_tag, &mut clips)?;
                }
                state.player.open = true;
                if let Some(r) = rect {
                    state.player.rect = *r;
                }
                state.player.title = title.clone();
                state.player.media = media.clone();
                state.player.video = video.clone();
                state.player.timecode = timecode.clone();
                state.player.progress = *progress;
                state.player.playing = *playing;
                state.focus("player");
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
                    format!("{step_tag}_player"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.4),
                    },
                    layers,
                    vec![
                        sfx_event(0.04, 0.34, SynthPreset::MouseClick, 0.14),
                        sfx_event(0.08, 0.24, SynthPreset::HddSeek, 0.26),
                    ],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::CameraMove {
                camera,
                subtitle,
                voiceover,
                audio_file,
                audio_broadcast,
                instant,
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
                if *instant {
                    continue;
                }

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
                        keyframes: vec![],
                        start_cx: prev.0,
                        start_cy: prev.1,
                        start_zoom: prev.2,
                        end_cx: next.0,
                        end_cy: next.1,
                        end_zoom: next.2,
                        ease: CameraEase::EaseInOutCubic,
                    }),
                ));

                if subtitle.is_some()
                    || voiceover.is_some()
                    || audio_file.is_some()
                    || *duration > 0.25
                {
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
                    let dur = attach_voiceover_or_file(
                        voiceover.as_deref(),
                        audio_file.as_deref(),
                        *audio_broadcast,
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

            ScreenlifeStep::MailOpen {
                title,
                inbox,
                selected_index,
                from,
                subject,
                date,
                body,
                attachment,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.mail.open = true;
                if let Some(r) = rect {
                    state.mail.rect = *r;
                }
                state.mail.title = title.clone();
                if !inbox.is_empty() {
                    state.mail.inbox = inbox.clone();
                }
                state.mail.selected_index = *selected_index;
                state.mail.from = from.clone();
                state.mail.subject = subject.clone();
                state.mail.date = date.clone();
                state.mail.body = body.clone();
                state.mail.attachment = attachment.clone();
                state.focus("mail");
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
                    format!("{step_tag}_mail"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    vec![sfx_event(0.05, 0.30, SynthPreset::MouseClick, 0.14)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::MusicPlayerOpen {
                title,
                track_title,
                artist,
                timecode,
                progress,
                lyric_line,
                playing,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.music_player.open = true;
                if let Some(r) = rect {
                    state.music_player.rect = *r;
                }
                state.music_player.title = title.clone();
                state.music_player.track_title = track_title.clone();
                state.music_player.artist = artist.clone();
                state.music_player.timecode = timecode.clone();
                state.music_player.progress = *progress;
                state.music_player.lyric_line = lyric_line.clone();
                state.music_player.playing = *playing;
                state.focus("music_player");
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
                    format!("{step_tag}_music"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    vec![sfx_event(0.05, 0.28, SynthPreset::MouseClick, 0.14)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::NotesOpen {
                title,
                date_label,
                lines,
                highlight_line,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.notes.open = true;
                if let Some(r) = rect {
                    state.notes.rect = *r;
                }
                state.notes.title = title.clone();
                state.notes.date_label = date_label.clone();
                state.notes.lines = lines.clone();
                state.notes.highlight_line = *highlight_line;
                state.focus("notes");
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
                    format!("{step_tag}_notes"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    vec![sfx_event(0.05, 0.28, SynthPreset::MouseClick, 0.14)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::ChatAppOpen {
                style,
                contact,
                messages,
                rect,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.chat_app.open = true;
                if let Some(r) = rect {
                    state.chat_app.rect = *r;
                }
                state.chat_app.style = style.clone();
                state.chat_app.contact = contact.clone();
                state.chat_app.messages = messages.clone();
                state.focus("chat_app");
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
                    format!("{step_tag}_chat_app"),
                    DurationSpec::Fixed {
                        seconds: duration.max(1.2),
                    },
                    layers,
                    vec![sfx_event(0.06, 0.34, SynthPreset::ImMessagePing, 0.28)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::SetAiModel {
                model,
                processing_status,
                instant,
                subtitle,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                state.config.ai_model = model.clone();
                if let Some(ps) = processing_status {
                    state.ai.processing_status = if ps.is_empty() {
                        None
                    } else {
                        Some(ps.clone())
                    };
                }
                if *instant {
                    continue;
                }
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
                    format!("{step_tag}_set_ai_model"),
                    DurationSpec::Fixed {
                        seconds: duration.max(0.5),
                    },
                    layers,
                    vec![sfx_event(0.04, 0.22, SynthPreset::SlideClick, 0.12)],
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::TextCard {
                kicker,
                headline,
                subline,
                time_jump,
                theme,
                typewriter,
                silence,
                accent_red,
                clock,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                let layers = crate::extra_apps::build_text_card_layers(
                    kicker.as_deref(),
                    headline,
                    subline.as_deref(),
                    time_jump.as_ref(),
                    *theme,
                    *typewriter,
                    *accent_red,
                    &mut tc,
                );
                let dur = duration.max(1.4);
                let mut audio = Vec::new();
                if !*silence {
                    if time_jump.is_some() {
                        audio.push(sfx_event(0.04, 0.34, SynthPreset::SubBassHit, 0.55));
                        audio.push(sfx_event(0.24, 0.26, SynthPreset::ClockTick, 0.16));
                    } else {
                        audio.push(sfx_event(0.04, 0.22, SynthPreset::ClockTick, 0.14));
                    }
                    if *typewriter {
                        let taps = headline.chars().count().clamp(4, 16);
                        for k in 0..taps {
                            let t = 0.16 + (k as f32 / taps as f32) * (dur * 0.52);
                            audio.push(sfx_event(t, 0.18, SynthPreset::KeyboardKeyTap, 0.04));
                        }
                    }
                }
                clips.push(Clip {
                    id: format!("{step_tag}_text_card"),
                    duration: DurationSpec::Fixed { seconds: dur },
                    layers,
                    clip_fx: vec![],
                    audio_events: audio,
                    mute_beds: *silence,
                    transition_in: Some(Transition::BlackDip),
                    camera: None,
                });
            }

            ScreenlifeStep::TableOpen {
                title,
                from_file,
                sheet_name,
                columns,
                col_widths,
                rows,
                highlight_rows,
                alert_rows,
                reveal_rows,
                footer_note,
                rect,
                subtitle,
                instant,
                clock,
                camera,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                if !*instant {
                    if let Some(fname) = from_file.as_deref() {
                        emit_file_double_click(&mut state, &mut tc, fname, &step_tag, &mut clips)?;
                    }
                }
                state.table.open = true;
                if let Some(r) = rect {
                    state.table.rect = *r;
                }
                state.table.title = title.clone();
                state.table.sheet_name = sheet_name.clone();
                state.table.columns = columns.clone();
                state.table.col_widths = col_widths.clone();
                state.table.rows = rows.clone();
                state.table.highlight_rows = highlight_rows.clone();
                state.table.alert_rows = alert_rows.clone();
                state.table.reveal_rows = *reveal_rows;
                state.table.footer_note = footer_note.clone();
                state.focus("table");
                if *instant {
                    state.table.reveal_rows = false;
                    continue;
                }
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
                let dur = duration.max(1.5);
                let mut audio = vec![sfx_event(0.04, 0.34, SynthPreset::XpNavigate, 0.16)];
                if *reveal_rows && !rows.is_empty() {
                    let n = rows.len().min(10);
                    for ri in 0..n {
                        let t = (0.08 + (ri as f32 / n as f32) * 0.68) * dur;
                        let preset = if alert_rows.contains(&ri) {
                            SynthPreset::ErrorBeep
                        } else {
                            SynthPreset::SlideClick
                        };
                        audio.push(sfx_event(t, 0.26, preset, 0.12));
                    }
                }
                clips.push(make_clip(
                    format!("{step_tag}_table"),
                    DurationSpec::Fixed { seconds: dur },
                    layers,
                    audio,
                    Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
                ));
            }

            ScreenlifeStep::PhoneChat {
                style,
                carrier,
                time,
                contact,
                status_line,
                messages,
                reveal_messages,
                caption,
                clock,
                duration,
            } => {
                if let Some(c) = clock {
                    state.clock = c.clone();
                }
                let layers = crate::extra_apps::build_phone_chat_layers(
                    *style,
                    carrier,
                    time,
                    contact,
                    status_line.as_deref(),
                    messages,
                    *reveal_messages,
                    caption.as_deref(),
                    &mut tc,
                );
                let dur = duration.max(1.8);
                let mut audio = Vec::new();
                if *reveal_messages && !messages.is_empty() {
                    let n = messages.len().max(1);
                    for (mi, msg) in messages.iter().enumerate() {
                        let t =
                            ((0.06 + (mi as f32 / n as f32) * 0.70) * dur).clamp(0.05, dur - 0.15);
                        let preset = if msg.is_self {
                            SynthPreset::KeyboardKeyTap
                        } else {
                            SynthPreset::ImMessagePing
                        };
                        audio.push(sfx_event(t, 0.42, preset, 0.28));
                    }
                } else {
                    audio.push(sfx_event(0.08, 0.44, SynthPreset::ImMessagePing, 0.30));
                }
                clips.push(Clip {
                    id: format!("{step_tag}_phone_chat"),
                    duration: DurationSpec::Fixed { seconds: dur },
                    layers,
                    clip_fx: vec![],
                    audio_events: audio,
                    mute_beds: false,
                    transition_in: Some(Transition::BlackDip),
                    camera: None,
                });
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

    let global_fx = if script.desktop.monitor_look {
        vec![EffectConfig::Crt {
            scanlines: 0.035,
            vignette: 0.14,
            curvature: 0.0,
            flicker: 0.004,
        }]
    } else {
        vec![]
    };

    let mut audio_tracks = script.soundtracks.clone();
    if let Some(bgm) = &script.bgm {
        audio_tracks.push(bgm.into_timeline_track());
    }

    web_ui_scope.finish()?;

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
        global_fx,
        audio_beds,
        audio_tracks,
        audio_master: AudioMasterConfig {
            sample_rate: 48_000,
            broadcast_glue: false,
            master_gain: 0.92,
        },
    })
}

const MAX_INPUT_KEYS: usize = 1024;
const MAX_INPUT_SECONDS: f32 = 600.0;
const INPUT_TAP_SEC: f32 = 0.065;

/// Built-in Mandarin single-syllable homophone candidates so intermediate Sogou Pinyin
/// frames always display 5 authentic, distinct candidates just like real 2008 Sogou Pinyin.
fn pinyin_homophones(syl: &str) -> &'static [&'static str] {
    match syl.to_ascii_lowercase().as_str() {
        "zui" => &["最", "嘴", "罪", "醉", "咀", "蕞"],
        "hou" => &["后", "候", "厚", "猴", "喉", "吼"],
        "yi" => &["一", "以", "已", "意", "医", "衣"],
        "zhang" => &["张", "长", "章", "涨", "掌", "账"],
        "shi" => &["是", "时", "事", "市", "实", "十"],
        "bei" => &["北", "被", "背", "杯", "备", "倍"],
        "zhan" => &["站", "战", "展", "占", "沾", "盏"],
        "zhao" => &["找", "照", "招", "着", "朝", "赵"],
        "ma" => &["吗", "妈", "马", "嘛", "码", "骂"],
        "wo" => &["我", "握", "窝", "卧", "沃", "喔"],
        "ni" => &["你", "呢", "泥", "拟", "逆", "尼"],
        "ta" => &["他", "她", "它", "踏", "塔", "塌"],
        "de" => &["的", "得", "地", "德", "底", "登"],
        "bu" => &["不", "部", "步", "布", "补", "捕"],
        "ge" => &["个", "哥", "歌", "各", "格", "隔"],
        "kan" => &["看", "砍", "刊", "勘", "堪", "坎"],
        "shuo" => &["说", "硕", "烁", "朔", "数", "税"],
        "lai" => &["来", "赖", "莱", "睐", "籁", "徕"],
        "qu" => &["去", "区", "取", "曲", "趣", "驱"],
        "ren" => &["人", "认", "任", "忍", "仁", "刃"],
        "zhe" => &["这", "着", "者", "折", "遮", "哲"],
        "na" => &["那", "拿", "哪", "纳", "呐", "娜"],
        "you" => &["有", "又", "由", "友", "右", "游"],
        "mei" => &["没", "每", "美", "煤", "妹", "眉"],
        "zai" => &["在", "再", "载", "灾", "仔", "宰"],
        "le" => &["了", "乐", "勒", "肋", "叻", "嘞"],
        "di" => &["底", "地", "第", "低", "弟", "敌"],
        "pian" => &["片", "偏", "篇", "骗", "便", "翩"],
        "deng" => &["等", "灯", "登", "瞪", "凳", "邓"],
        "sheng" => &["省", "生", "声", "胜", "升", "剩"],
        "cheng" => &["城", "成", "程", "称", "承", "乘"],
        "huo" => &["火", "活", "或", "货", "伙", "获"],
        "che" => &["车", "撤", "彻", "扯", "澈", "掣"],
        "wan" => &["晚", "万", "完", "玩", "弯", "碗"],
        "ye" => &["夜", "也", "页", "业", "叶", "爷"],
        "shen" => &["什", "深", "身", "神", "审", "甚"],
        "me" => &["么", "没", "美", "每", "煤", "妹"],
        "wei" => &["为", "位", "未", "围", "微", "尾"],
        "dao" => &["到", "道", "倒", "刀", "导", "岛"],
        _ => &["的", "一", "是", "在", "了", "不"],
    }
}

/// Pads `choices` up to 5 distinct candidates in authentic Sogou order:
/// shorter prefixes of `text_chars` (e.g. `最后` -> `最`), then homophones of `first_syl`.
fn fill_sogou_candidates(
    choices: &mut Vec<String>,
    text_chars: &[char],
    max_prefix_len: usize,
    first_syl: &str,
) {
    // 1. Add shorter word/character prefixes of the target phrase (real Sogou ranks 2-char then 1-char after 3-char)
    for len in (1..max_prefix_len).rev() {
        if choices.len() >= 5 {
            break;
        }
        let sub: String = text_chars.iter().take(len).collect();
        if !sub.is_empty() && !choices.contains(&sub) {
            choices.push(sub);
        }
    }
    // 2. Fill remaining slots with authentic single-character homophones of the leading syllable
    for &ch in pinyin_homophones(first_syl) {
        if choices.len() >= 5 {
            break;
        }
        if !choices.iter().any(|existing| existing == ch) {
            choices.push(ch.to_owned());
        }
    }
    choices.truncate(5);
}

/// Expands declarative `SogouPhrase` items into progressive syllable `ime_type` ops with
/// dynamically evolving intermediate candidates (always 5 distinct candidates), optional
/// typo+backspace correction, Space commits, optional Chinese punctuation, and Enter send.
fn expand_sogou_phrases(
    phrases: &[SogouPhrase],
    punct: Option<&str>,
    send: bool,
    explicit_duration: Option<f32>,
) -> (Vec<InputEditOp>, f32) {
    let mut ops = Vec::new();
    let mut t = 0.14f32;
    let letter_step = 0.082f32;

    for phrase in phrases {
        let syllables: Vec<&str> = phrase.py.split('\'').filter(|s| !s.is_empty()).collect();
        let first_syl = syllables.first().copied().unwrap_or("");
        let text_chars: Vec<char> = phrase.text.chars().collect();
        let mut final_choices = Vec::with_capacity(5);
        final_choices.push(phrase.text.clone());
        for alt in &phrase.alts {
            let clean = clean_ime_choice(alt);
            if !clean.is_empty() && !final_choices.contains(&clean) {
                final_choices.push(clean);
            }
        }
        fill_sogou_candidates(&mut final_choices, &text_chars, text_chars.len(), first_syl);

        let n_syl = syllables.len();
        for (si, syl) in syllables.iter().enumerate() {
            let is_last = si + 1 == n_syl;
            let prefix_str = if si == 0 { "" } else { "'" };

            if is_last {
                if let Some(bad) = phrase.typo.as_deref().filter(|b| !b.is_empty()) {
                    // Type syllable up to penultimate char + wrong letter -> pause -> backspace -> right final char!
                    let mut chars: Vec<char> = syl.chars().collect();
                    let right_last = chars.pop().map(|c| c.to_string()).unwrap_or_default();
                    let stem: String = chars.into_iter().collect();
                    let typo_py = format!("{prefix_str}{stem}{bad}");
                    let typo_n = stem.chars().count() + bad.chars().count();
                    let mut typo_choices: Vec<String> =
                        final_choices.iter().skip(1).cloned().collect();
                    fill_sogou_candidates(
                        &mut typo_choices,
                        &text_chars,
                        text_chars.len().min(2),
                        first_syl,
                    );
                    ops.push(InputEditOp {
                        at: t,
                        kind: InputEditOpKind::ImeType {
                            pinyin: typo_py,
                            choices: typo_choices,
                            interval: letter_step,
                        },
                    });
                    t += typo_n as f32 * letter_step + 0.18;
                    ops.push(InputEditOp {
                        at: t,
                        kind: InputEditOpKind::Backspace {
                            count: bad.graphemes(true).count().max(1),
                            interval: 0.075,
                        },
                    });
                    t += 0.16;
                    if !right_last.is_empty() {
                        ops.push(InputEditOp {
                            at: t,
                            kind: InputEditOpKind::ImeType {
                                pinyin: right_last,
                                choices: final_choices.clone(),
                                interval: letter_step,
                            },
                        });
                        t += letter_step + 0.18;
                    }
                } else {
                    let py = format!("{prefix_str}{syl}");
                    let cnt = syl.chars().count().max(1);
                    ops.push(InputEditOp {
                        at: t,
                        kind: InputEditOpKind::ImeType {
                            pinyin: py,
                            choices: final_choices.clone(),
                            interval: letter_step,
                        },
                    });
                    t += cnt as f32 * letter_step + 0.16;
                }
            } else {
                // Intermediate syllable: always show 5 realistic candidates (matching prefix + shorter prefixes + homophones)
                let take_n = (si + 1).min(text_chars.len().max(1));
                let mut mid_choices = Vec::with_capacity(5);
                let head: String = text_chars.iter().take(take_n).collect();
                if !head.is_empty() {
                    mid_choices.push(head);
                }
                for alt in &phrase.alts {
                    let alt_head: String = clean_ime_choice(alt).chars().take(take_n).collect();
                    if !alt_head.is_empty() && !mid_choices.contains(&alt_head) {
                        mid_choices.push(alt_head);
                    }
                }
                fill_sogou_candidates(&mut mid_choices, &text_chars, take_n, first_syl);
                let py = format!("{prefix_str}{syl}");
                let cnt = syl.chars().count().max(1);
                ops.push(InputEditOp {
                    at: t,
                    kind: InputEditOpKind::ImeType {
                        pinyin: py,
                        choices: mid_choices,
                        interval: letter_step,
                    },
                });
                t += cnt as f32 * letter_step + 0.06;
            }
        }
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::ImeCommit { choice: 1 },
        });
        t += 0.18;
    }

    if let Some(p) = punct.filter(|p| !p.is_empty()) {
        let cnt = p.graphemes(true).count().max(1);
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::Insert {
                text: p.to_owned(),
                interval: 0.09,
            },
        });
        t += cnt as f32 * 0.09 + 0.18;
    }
    if send {
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::Send,
        });
        t += 0.52;
    } else {
        t += 0.25;
    }
    let min_dur = (t + 0.08).max(0.8);
    let total_dur = explicit_duration.map_or(min_dur, |d| d.max(min_dur));
    (ops, total_dur)
}

fn composer_cursor_point(state: &DesktopState, target: &str, qc: bool) -> (f32, f32) {
    if target == "qq" {
        let r = if qc {
            crate::xp::qq_input_rect(state)
        } else {
            let q = state.qq.rect;
            NormRect::new(q.x + 0.012, q.y + q.h - 0.165, q.w - 0.024, 0.105)
        };
        (r.x + r.w * 0.38, r.y + r.h * 0.42)
    } else {
        crate::ai_skins::ai_composer_click_point(state)
    }
}

/// Strips optional leading `"1."` / `"2. "` numbering from user_type IME choices so `AiDraft`
/// renders clean `1.词  2.词` labels without duplicating numbers.
fn clean_ime_choice(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix(|c: char| c.is_ascii_digit()) {
        if let Some(word) = rest.strip_prefix('.').or_else(|| rest.strip_prefix('、')) {
            let word = word.trim();
            if !word.is_empty() {
                return word.to_owned();
            }
        }
    }
    trimmed.to_owned()
}

/// Converts high-level `UserType` into a strictly causal, frame-synchronized sequence of
/// `InputEditOp`s: optional hesitate+backspace -> prefix chars -> Sogou pinyin keystrokes ->
/// space commit -> suffix chars -> Enter send.
fn build_causal_user_type_ops(
    text: &str,
    ime_pinyin: Option<&str>,
    ime_choices: &[String],
    hesitate_delete: Option<&str>,
    send: bool,
    explicit_duration: Option<f32>,
) -> (Vec<InputEditOp>, f32) {
    let mut ops = Vec::new();
    let mut t = 0.10f32;
    let total_graphemes = text.graphemes(true).count();
    let key_step = if total_graphemes > 28 {
        0.068f32
    } else {
        0.082f32
    };
    let py_step = 0.075f32;

    if let Some(draft) = hesitate_delete.filter(|d| !d.trim().is_empty()) {
        let n = draft.graphemes(true).count();
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::Insert {
                text: draft.to_owned(),
                interval: key_step,
            },
        });
        t += n as f32 * key_step + 0.24;
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::Backspace {
                count: n,
                interval: 0.062,
            },
        });
        t += n as f32 * 0.062 + 0.18;
    }

    let cleaned: Vec<String> = ime_choices
        .iter()
        .map(|c| clean_ime_choice(c))
        .filter(|c| !c.is_empty())
        .take(9)
        .collect();
    let matched_ime = ime_pinyin.filter(|p| !p.trim().is_empty()).and_then(|py| {
        cleaned.iter().enumerate().find_map(|(idx, word)| {
            text.find(word.as_str())
                .map(|pos| (py, idx + 1, pos, word.len()))
        })
    });
    if let Some((py, choice_idx, pos, word_len)) = matched_ime {
        let (prefix, suffix) = (&text[..pos], &text[pos + word_len..]);
        if !prefix.is_empty() {
            let n = prefix.graphemes(true).count();
            ops.push(InputEditOp {
                at: t,
                kind: InputEditOpKind::Insert {
                    text: prefix.to_owned(),
                    interval: key_step,
                },
            });
            t += n as f32 * key_step + 0.10;
        }
        let py_n = py.graphemes(true).filter(|g| *g != "'").count().max(1);
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::ImeType {
                pinyin: py.to_owned(),
                choices: cleaned,
                interval: py_step,
            },
        });
        t += py_n as f32 * py_step + 0.20;
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::ImeCommit { choice: choice_idx },
        });
        t += 0.14;
        if !suffix.is_empty() {
            let n = suffix.graphemes(true).count();
            ops.push(InputEditOp {
                at: t,
                kind: InputEditOpKind::Insert {
                    text: suffix.to_owned(),
                    interval: key_step,
                },
            });
            t += n as f32 * key_step + 0.12;
        }
    } else if !text.is_empty() {
        let n = text.graphemes(true).count();
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::Insert {
                text: text.to_owned(),
                interval: key_step,
            },
        });
        t += n as f32 * key_step + 0.14;
    }

    if send {
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::Send,
        });
        t += 0.48;
    } else {
        t += 0.28;
    }
    let min_dur = (t + 0.08).max(0.8);
    let total_dur = explicit_duration.map_or(min_dur, |d| d.max(min_dur));
    (ops, total_dur)
}

struct InputEditPlan<'a> {
    frame_count: u32,
    fps: f32,
    keys: Vec<InputKey<'a>>,
}

struct InputKey<'a> {
    at: f32,
    op_number: usize,
    kind: InputKeyKind<'a>,
}

#[derive(Clone, Copy)]
enum InputKeyKind<'a> {
    Insert(&'a str),
    Backspace,
    ImeKey(&'a str, Option<&'a [String]>),
    ImeCommit(usize),
    Send,
}

impl<'a> InputEditPlan<'a> {
    fn new(ops: &'a [InputEditOp], duration: f32, fps: u32) -> Result<Self> {
        ensure!(
            (1..=120).contains(&fps),
            "FPS must be in 1..=120, got {fps}"
        );
        ensure!(
            duration.is_finite() && duration > 0.0 && duration <= MAX_INPUT_SECONDS,
            "duration must be finite and in (0, {MAX_INPUT_SECONDS}] seconds, got {duration}"
        );
        ensure!(
            ops.len() <= MAX_INPUT_KEYS,
            "at most {MAX_INPUT_KEYS} ops per input_edit"
        );
        let fps = fps as f32;
        // Match the resolver's Fixed duration quantization once, before cutting
        // at send frames. Rounding separate Fixed clips can shift every later shot.
        let frame_count = ((duration * fps).round() as u32).max(1);
        let mut keys = Vec::new();
        for (index, op) in ops.iter().enumerate() {
            let op_number = index + 1;
            ensure!(
                op.at.is_finite() && op.at >= 0.0 && op.at < duration,
                "op {op_number}: at must be in [0, {duration}) seconds, got {}",
                op.at
            );
            let interval = match op.kind {
                InputEditOpKind::Insert { interval, .. }
                | InputEditOpKind::Backspace { interval, .. }
                | InputEditOpKind::ImeType { interval, .. } => {
                    ensure!(
                        interval.is_finite() && interval > 0.0,
                        "op {op_number}: interval must be finite and positive, got {interval}"
                    );
                    interval
                }
                _ => 0.0,
            };
            let mut add = |index: usize, kind: InputKeyKind<'a>| -> Result<()> {
                ensure!(
                    keys.len() < MAX_INPUT_KEYS,
                    "op {op_number}: at most {MAX_INPUT_KEYS} keys per input_edit"
                );
                let at = op.at + index as f32 * interval;
                ensure!(
                    at < duration,
                    "op {op_number}: key {} at {at:.3}s falls outside the {duration}s edit",
                    index + 1
                );
                keys.push(InputKey {
                    at,
                    op_number,
                    kind,
                });
                Ok(())
            };
            match &op.kind {
                InputEditOpKind::Insert { text, .. } => {
                    ensure!(!text.is_empty() && text.len() <= AI_DRAFT_MAX_BYTES
                        && text.chars().all(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n')),
                        "op {op_number}: insert needs nonempty text (at most {AI_DRAFT_MAX_BYTES} bytes, no controls except tabs or newlines)");
                    for (index, grapheme) in text.graphemes(true).enumerate() {
                        add(index, InputKeyKind::Insert(grapheme))?;
                    }
                }
                InputEditOpKind::Backspace { count, .. } => {
                    ensure!(
                        (1..=MAX_INPUT_KEYS).contains(count),
                        "op {op_number}: backspace count must be in 1..={MAX_INPUT_KEYS}"
                    );
                    for index in 0..*count {
                        add(index, InputKeyKind::Backspace)?;
                    }
                }
                InputEditOpKind::ImeType {
                    pinyin, choices, ..
                } => {
                    ensure!(!pinyin.trim().is_empty() && pinyin.len() <= IME_MAX_BYTES
                        && pinyin.chars().all(|c| !c.is_control()),
                        "op {op_number}: ime_type needs nonblank pinyin (at most {IME_MAX_BYTES} bytes, no controls)");
                    ensure!(choices.len() <= 9 && choices.iter().all(|c| {
                        !c.trim().is_empty() && c.len() <= 128 && !c.chars().any(char::is_control)
                    }), "op {op_number}: expected at most nine nonblank IME choices of at most 128 bytes each");
                    // Merge Sogou auto-inserted syllable apostrophes "'" onto the following letter
                    // so the separator appears automatically without an extra fake keystroke or sound.
                    let mut tokens: Vec<&'a str> = Vec::new();
                    let mut iter = pinyin.grapheme_indices(true).peekable();
                    while let Some((start, g)) = iter.next() {
                        if g == "'" {
                            if let Some(&(next_start, next_g)) = iter.peek() {
                                iter.next();
                                tokens.push(&pinyin[start..next_start + next_g.len()]);
                                continue;
                            }
                        }
                        tokens.push(g);
                    }
                    for (index, key) in tokens.into_iter().enumerate() {
                        add(
                            index,
                            InputKeyKind::ImeKey(key, (index == 0).then_some(choices)),
                        )?;
                    }
                }
                InputEditOpKind::ImeCommit { choice } => add(0, InputKeyKind::ImeCommit(*choice))?,
                InputEditOpKind::Send => add(0, InputKeyKind::Send)?,
            }
        }
        // Stable order uses the YAML order as the tie-breaker and also supports
        // explicitly authored operations between the keys of a multi-key op.
        keys.sort_by(|a, b| a.at.total_cmp(&b.at));
        Ok(Self {
            frame_count,
            fps,
            keys,
        })
    }
}

struct InputSegment {
    snapshots: Vec<(u32, ImeOverlayState)>,
    audio: Vec<AudioEvent>,
}

impl InputSegment {
    fn new(start: u32, ime: ImeOverlayState) -> Self {
        Self {
            snapshots: vec![(start, ime)],
            audio: Vec::new(),
        }
    }

    fn start(&self) -> u32 {
        self.snapshots[0].0
    }

    fn snapshot(&mut self, frame: u32, ime: ImeOverlayState) {
        // A key at the start of a segment replaces the never-shown initial state.
        let (last, previous) = self
            .snapshots
            .last_mut()
            .expect("input segment has an initial snapshot");
        if *last == frame {
            *previous = ime;
        } else {
            self.snapshots.push((frame, ime));
        }
    }

    fn into_clip(
        self,
        id: String,
        end: u32,
        state: &DesktopState,
        tc: &mut TextCompiler,
        overlay: &FrameOverlay,
    ) -> Clip {
        let start = self.start();
        let frame_count = end - start;
        let layers = if self.snapshots.len() == 1 {
            build_desktop_layers(state, tc, overlay)
        } else {
            let mut frames = Vec::with_capacity(self.snapshots.len());
            let mut snapshots = self.snapshots.into_iter().peekable();
            let progress = |frame: u32| (frame - start) as f32 / frame_count as f32;
            while let Some((mut frame, ime)) = snapshots.next() {
                let last = snapshots.peek().map_or(end, |(next, _)| *next) - 1;
                // The renderer treats visibility within 0.001 of the full range
                // as static. Split a nearly-full snapshot in two so it is still
                // gated exactly when a long hold contains a short-lived edit.
                if progress(frame) <= 0.001 && progress(last) >= 0.999 {
                    let mid = frame + (last - frame) / 2;
                    frames.push(InputFrame {
                        start: progress(frame),
                        end: progress(mid),
                        ime: ime.clone(),
                    });
                    frame = mid + 1;
                }
                // Both endpoints are inclusive and sampled at f/N.
                frames.push(InputFrame {
                    start: progress(frame),
                    end: progress(last),
                    ime,
                });
            }
            build_input_layers(state, tc, overlay, &InputTrack { frames })
        };
        let (cx, cy, zoom) = overlay.active_cam;
        make_clip(
            id,
            DurationSpec::Frames {
                frames: frame_count,
            },
            layers,
            self.audio,
            Some(Camera2d::hold(cx, cy, zoom)),
        )
    }
}

fn draft_slot<'a>(state: &'a mut DesktopState, target: &str) -> &'a mut Option<AiDraft> {
    if target == "qq" {
        &mut state.qq_draft
    } else {
        &mut state.ai_draft
    }
}

fn finish_target_edit(state: &mut DesktopState, target: &str) {
    if target == "qq" {
        state.finish_qq_edit();
    } else {
        state.finish_ai_edit();
    }
}

fn send_target_draft(state: &mut DesktopState, target: &str) {
    if target == "qq" {
        state.send_qq_draft();
    } else {
        state.send_ai_draft();
    }
}

fn emit_input_edit(
    state: &mut DesktopState,
    tc: &mut TextCompiler,
    clips: &mut Vec<Clip>,
    step_tag: &str,
    target: &str,
    subtitle: Option<&str>,
    plan: InputEditPlan<'_>,
) -> Result<()> {
    let overlay = FrameOverlay {
        ime: None,
        cursor_move: None,
        cursor_style: CursorStyle::IBeam,
        subtitle: subtitle.map(str::to_owned),
        active_cam: (state.cam_cx, state.cam_cy, state.cam_zoom),
    };
    let initial = draft_slot(state, target)
        .get_or_insert_with(AiDraft::default)
        .overlay_for(target);
    let mut segment = InputSegment::new(0, initial);
    let mut next_frame = 0;
    let mut part = 0;
    for key in plan.keys {
        let send = matches!(key.kind, InputKeyKind::Send);
        if send
            && !draft_slot(state, target)
                .as_ref()
                .is_some_and(AiDraft::can_send)
        {
            // Empty Send has no effect, including no frame reservation.
            continue;
        }
        let nearest = ((key.at * plan.fps).round() as u32).min(plan.frame_count - 1);
        let frame = nearest.max(next_frame);
        ensure!(
            frame < plan.frame_count,
            "op {}: no free frame for key at {:.3}s in this {}-frame edit; spread the keys out, lengthen duration or use a higher FPS",
            key.op_number,
            key.at,
            plan.frame_count
        );
        next_frame = frame + 1;
        // Send returns to the idle composer on this frame. If the same step
        // contains another edit later, keep the intervening idle frames intact.
        if send || draft_slot(state, target).is_none() {
            if frame > segment.start() {
                let id = format!("{step_tag}_input_{part}");
                clips.push(segment.into_clip(id, frame, state, tc, &overlay));
                part += 1;
            }
            segment = InputSegment::new(frame, AiDraft::default().overlay_for(target));
        }
        let (gain, preset) = if send {
            send_target_draft(state, target);
            finish_target_edit(state, target);
            (0.76, SynthPreset::KeyboardEnter)
        } else {
            let draft = draft_slot(state, target).get_or_insert_with(AiDraft::default);
            let (changed, preset) = apply_edit_key(draft, key.kind)
                .with_context(|| format!("op {} at {:.3}s", key.op_number, key.at))?;
            if changed {
                segment.snapshot(frame, draft.overlay_for(target));
            }
            let gain = match preset {
                SynthPreset::KeyboardSpace => 0.72,
                SynthPreset::KeyboardBackspace => 0.68,
                _ => 0.66,
            };
            (gain, preset)
        };
        let offset_sec = (frame - segment.start()) as f32 / plan.fps;
        segment
            .audio
            .push(sfx_event(offset_sec, gain, preset, INPUT_TAP_SEC));
    }
    let id = format!("{step_tag}_input_{part}");
    clips.push(segment.into_clip(id, plan.frame_count, state, tc, &overlay));
    finish_target_edit(state, target);
    Ok(())
}

fn apply_edit_key(draft: &mut AiDraft, kind: InputKeyKind<'_>) -> Result<(bool, SynthPreset)> {
    match kind {
        InputKeyKind::Insert(text) => {
            draft.insert(text)?;
            Ok((true, SynthPreset::KeyboardKeyTap))
        }
        InputKeyKind::Backspace => Ok((draft.backspace(), SynthPreset::KeyboardBackspace)),
        InputKeyKind::ImeKey(key, choices) => {
            draft.ime_key(key, choices)?;
            Ok((true, SynthPreset::KeyboardKeyTap))
        }
        InputKeyKind::ImeCommit(choice) => {
            draft.ime_commit(choice)?;
            Ok((true, SynthPreset::KeyboardSpace))
        }
        InputKeyKind::Send => unreachable!("send changes the chat history and starts a segment"),
    }
}

/// Moves the mouse cursor along a natural human arc into the exact target composer input box,
/// transitions Arrow -> I-Beam as it enters the text field, and clicks with a crisp microswitch
/// click BEFORE any keystroke can appear (true OS causality).
fn emit_composer_click(
    state: &mut DesktopState,
    tc: &mut TextCompiler,
    target: &str,
    qc: bool,
    subtitle: Option<&str>,
    step_tag: &str,
    clips: &mut Vec<Clip>,
) {
    let (tx, ty) = composer_cursor_point(state, target, qc);
    let start = (state.cursor_x, state.cursor_y);
    let dist = (tx - start.0).hypot(ty - start.1);
    let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);

    let (dur, click_at) = if dist > 0.025 {
        ((0.36 + dist * 0.52).clamp(0.40, 0.58), 0.74f32)
    } else {
        (0.24f32, 0.46f32)
    };

    let mut layers = build_desktop_layers(
        state,
        tc,
        &FrameOverlay {
            ime: None,
            cursor_move: Some((start.0, start.1, tx, ty, Some(click_at))),
            cursor_style: CursorStyle::IBeam,
            subtitle: subtitle.map(str::to_owned),
            active_cam,
        },
    );

    // When gliding in from outside the input box, show Arrow across the desktop/chrome and
    // seamlessly morph into I-Beam right as the cursor enters the composer capsule.
    if dist > 0.025 {
        if let Some(pos) = layers
            .iter()
            .rposition(|l| matches!(l, Layer::Cursor { .. }))
        {
            if let Layer::Cursor {
                start_x,
                start_y,
                end_x,
                end_y,
                move_start,
                move_end,
                size_px,
                ..
            } = layers[pos]
            {
                let split = 0.50f32;
                let arrow_layer = Layer::Cursor {
                    style: CursorStyle::Arrow,
                    start_x,
                    start_y,
                    end_x,
                    end_y,
                    move_start,
                    move_end,
                    click_at: None,
                    size_px,
                    visible_start: 0.0,
                    visible_end: split,
                };
                let ibeam_layer = Layer::Cursor {
                    style: CursorStyle::IBeam,
                    start_x,
                    start_y,
                    end_x,
                    end_y,
                    move_start,
                    move_end,
                    click_at: Some(click_at),
                    size_px,
                    visible_start: split + 0.0001,
                    visible_end: 1.0,
                };
                layers.splice(pos..=pos, [arrow_layer, ibeam_layer]);
            }
        }
    }

    clips.push(make_clip(
        format!("{step_tag}_composer_click"),
        DurationSpec::Fixed { seconds: dur },
        layers,
        vec![sfx_event(
            dur * click_at,
            0.64,
            SynthPreset::MouseClick,
            0.12,
        )],
        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
    ));
    state.cursor_x = tx;
    state.cursor_y = ty;
}

/// Emits a snappy confirmation click on the currently highlighted Start Menu item right
/// before opening the corresponding folder/window.
fn emit_start_menu_confirm_click(
    state: &DesktopState,
    tc: &mut TextCompiler,
    step_tag: &str,
    clips: &mut Vec<Clip>,
) {
    if !matches!(
        state.shell.overlay,
        Some(crate::XpProp::StartMenu { highlight: Some(_) })
    ) {
        return;
    }
    let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
    let dur = 0.22f32;
    let layers = build_desktop_layers(
        state,
        tc,
        &FrameOverlay {
            ime: None,
            cursor_move: Some((
                state.cursor_x,
                state.cursor_y,
                state.cursor_x,
                state.cursor_y,
                Some(0.42),
            )),
            cursor_style: CursorStyle::Arrow,
            subtitle: None,
            active_cam,
        },
    );
    clips.push(make_clip(
        format!("{step_tag}_menu_click"),
        DurationSpec::Fixed { seconds: dur },
        layers,
        vec![sfx_event(dur * 0.42, 0.62, SynthPreset::MouseClick, 0.12)],
        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
    ));
}

/// Moves cursor along a natural arc to `win_id`'s taskbar button and clicks it before focusing.
fn emit_taskbar_click(
    state: &mut DesktopState,
    tc: &mut TextCompiler,
    win_id: &str,
    step_tag: &str,
    clips: &mut Vec<Clip>,
) -> bool {
    let Some((tx, ty)) = crate::xp::taskbar_tab_center(state, win_id) else {
        return false;
    };
    let start = (state.cursor_x, state.cursor_y);
    let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
    let dur = 0.44f32;
    let layers = build_desktop_layers(
        state,
        tc,
        &FrameOverlay {
            ime: None,
            cursor_move: Some((start.0, start.1, tx, ty, Some(0.76))),
            cursor_style: CursorStyle::Arrow,
            subtitle: None,
            active_cam,
        },
    );
    clips.push(make_clip(
        format!("{step_tag}_tb_click"),
        DurationSpec::Fixed { seconds: dur },
        layers,
        vec![sfx_event(dur * 0.76, 0.62, SynthPreset::MouseClick, 0.12)],
        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
    ));
    state.cursor_x = tx;
    state.cursor_y = ty;
    true
}

/// Moves cursor to a named file inside the currently focused Explorer folder and double-clicks it
/// before launching the corresponding app (Notepad / Picture Viewer / Storm Player).
fn emit_file_double_click(
    state: &mut DesktopState,
    tc: &mut TextCompiler,
    file_name: &str,
    step_tag: &str,
    clips: &mut Vec<Clip>,
) -> Result<()> {
    let (tx, ty) = crate::xp::explorer_file_center(state, file_name).with_context(|| {
        format!("{step_tag} from_file `{file_name}` not found in currently open Explorer folder")
    })?;
    let start = (state.cursor_x, state.cursor_y);
    let active_cam = (state.cam_cx, state.cam_cy, state.cam_zoom);
    let dur = 0.48f32;
    let layers = build_desktop_layers(
        state,
        tc,
        &FrameOverlay {
            ime: None,
            cursor_move: Some((start.0, start.1, tx, ty, Some(0.74))),
            cursor_style: CursorStyle::Arrow,
            subtitle: None,
            active_cam,
        },
    );
    clips.push(make_clip(
        format!("{step_tag}_dblclick"),
        DurationSpec::Fixed { seconds: dur },
        layers,
        vec![
            sfx_event(dur * 0.64, 0.62, SynthPreset::MouseClick, 0.10),
            sfx_event(dur * 0.80, 0.65, SynthPreset::MouseClick, 0.10),
        ],
        Some(Camera2d::hold(active_cam.0, active_cam.1, active_cam.2)),
    ));
    state.cursor_x = tx;
    state.cursor_y = ty;
    Ok(())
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
            keyframes: vec![],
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

fn attach_voiceover_or_file(
    voiceover: Option<&str>,
    audio_file: Option<&std::path::Path>,
    broadcast_filter: bool,
    voice: &crate::schema::ScreenlifeVoiceConfig,
    fallback_sec: f32,
    audio_events: &mut Vec<AudioEvent>,
) -> DurationSpec {
    if let Some(path) = audio_file {
        let mut fx = AudioClipFx::default();
        fx.broadcast_filter = broadcast_filter;
        audio_events.push(AudioEvent {
            offset_sec: 0.14,
            gain: 0.98,
            source: AudioSource::File {
                path: path.to_path_buf(),
                trim_start_sec: 0.0,
                max_duration_sec: None,
                optional_stream: false,
            },
            fx,
            allow_tail_bleed: false,
            duck_under_speech: Some(false),
        });
        return DurationSpec::AutoAudio {
            pad_before: 0.14,
            pad_after: 0.42,
            min_sec: fallback_sec.max(1.5),
        };
    }
    attach_voiceover(voiceover, voice, fallback_sec, audio_events)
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
    use vstruc_core::{
        audit_audio_timeline, resolve_timeline, validate_timeline, ResolvedClip, ResolvedTimeline,
    };

    fn compile_input_fixture(yaml: &str, fps: u32) -> Result<ResolvedTimeline> {
        let mut script: ScreenlifeScript = serde_yaml::from_str(&format!(
            "meta: {{title: Input regression}}\ndesktop: {{os: xp_classic}}\nsteps:\n{yaml}"
        ))?;
        script.video.fps = fps;
        let timeline = compile_screenlife_script_with_context(&script, &Default::default())?;
        let report = validate_timeline(&timeline, None);
        assert!(report.ok, "{:?}", report.errors);
        Ok(resolve_timeline(timeline, &HashMap::new()))
    }

    fn fixture_clip<'a>(timeline: &'a ResolvedTimeline, id: &str) -> &'a ResolvedClip {
        timeline
            .clips
            .iter()
            .find(|c| c.clip.id == id)
            .unwrap_or_else(|| panic!("missing clip {id}"))
    }

    // Sample the actual IR windows with the compositor's inclusive progress formula.
    fn visible_text(clip: &ResolvedClip, frame: u32, expected: &str) -> usize {
        assert!(frame < clip.frame_count);
        let progress = frame as f32 / clip.frame_count as f32;
        clip.clip
            .layers
            .iter()
            .filter(|layer| match layer {
                Layer::TextBox {
                    text,
                    visible_start,
                    visible_end,
                    ..
                } => {
                    (*visible_start..=*visible_end).contains(&progress)
                        && text.strip_suffix('▏').unwrap_or(text) == expected
                }
                _ => false,
            })
            .count()
    }

    fn scheduled_input_audio(
        timeline: &ResolvedTimeline,
        step_tag: &str,
    ) -> Vec<(u32, SynthPreset)> {
        let fps = timeline.timeline.spec.fps as f32;
        timeline
            .audio_events
            .iter()
            .filter(|event| {
                event.clip_id.starts_with(step_tag) && event.clip_id.contains("_input_")
            })
            .map(|event| {
                let frame = (event.start_sec * fps).round();
                assert!((event.start_sec - frame / fps).abs() < 1e-5);
                assert!(
                    event.start_sec >= event.clip_start_sec && event.start_sec < event.clip_end_sec
                );
                let AudioSource::Synth {
                    preset,
                    duration_sec,
                } = event.event.source
                else {
                    panic!("expected input tap foley");
                };
                assert_eq!(duration_sec, INPUT_TAP_SEC);
                (frame as u32, preset)
            })
            .collect()
    }

    #[test]
    fn input_edit_carries_draft_and_preedit_across_shots_and_sends_once_on_its_key_frame() {
        const STEPS: &str = r#"
  - action: input_edit
    duration: 0.53
    ops:
      - {at: 0.00, op: send}
      - {at: 0.10, op: insert, text: '甲é👩‍💻', interval: 0.10}
      - {at: 0.40, op: ime_type, pinyin: q, choices: ['去']}
  - action: focus_window
    window: ai
    duration: 0.73
  - action: input_edit
    camera: {target: ai, focus: input, pan_sec: 0.54}
    duration: 2.77
    ops:
      - {at: 0.20, op: backspace, count: 3}
      - {at: 0.50, op: ime_type, pinyin: deng, choices: ['灯', '等', '登']}
      - {at: 0.95, op: backspace, count: 1}
      - {at: 1.06, op: ime_type, pinyin: g, choices: ['灯', '等', '登']}
      - {at: 1.20, op: ime_commit, choice: 2}
      - {at: 1.42, op: insert, text: '。'}
      - {at: 1.70, op: send}
      - {at: 2.30, op: send}
  - action: focus_window
    window: ai
    duration: 0.47
"#;
        for fps in [15, 30] {
            let timeline = compile_input_fixture(STEPS, fps).unwrap();
            let frame = |s: f32| (s * fps as f32).round() as u32;
            let first = fixture_clip(&timeline, "s01_input_0");
            let hold = fixture_clip(&timeline, "s02_focus_ai");
            let pan = fixture_clip(&timeline, "s03_pan");
            let edit = fixture_clip(&timeline, "s03_input_0");
            let sent = fixture_clip(&timeline, "s03_input_1");
            let next = fixture_clip(&timeline, "s04_focus_ai");
            assert_eq!(
                timeline.clips.len(),
                6,
                "individual keys must not create full desktop clips"
            );
            assert_eq!(first.frame_count, frame(0.53));
            assert_eq!(hold.start_frame, first.end_frame);
            assert_eq!(pan.start_frame, frame(0.53) + frame(0.73));
            assert_eq!(edit.start_frame, pan.start_frame + frame(0.54));
            assert_eq!(sent.start_frame, edit.start_frame + frame(1.70));
            assert_eq!(next.start_frame, edit.start_frame + frame(2.77));
            assert_eq!(timeline.total_frames, next.start_frame + frame(0.47));

            assert_eq!(visible_text(first, frame(0.1) - 1, ""), 1);
            assert_eq!(visible_text(first, frame(0.1), "甲"), 1);
            assert_eq!(visible_text(first, frame(0.2), "甲é"), 1);
            assert_eq!(visible_text(first, frame(0.3), "甲é👩‍💻"), 1);
            for c in [hold, pan] {
                assert_eq!(visible_text(c, 0, "甲é👩‍💻q"), 1);
                assert_eq!(visible_text(c, c.frame_count - 1, "甲é👩‍💻q"), 1);
            }
            assert!(pan.clip.audio_events.is_empty());

            let edit_moments = [
                (0.20, "甲é👩‍💻", SynthPreset::KeyboardBackspace),
                (0.30, "甲é", SynthPreset::KeyboardBackspace),
                (0.40, "甲", SynthPreset::KeyboardBackspace),
                (0.50, "甲d", SynthPreset::KeyboardKeyTap),
                (0.60, "甲de", SynthPreset::KeyboardKeyTap),
                (0.70, "甲den", SynthPreset::KeyboardKeyTap),
                (0.80, "甲deng", SynthPreset::KeyboardKeyTap),
                (0.95, "甲den", SynthPreset::KeyboardBackspace),
                (1.06, "甲deng", SynthPreset::KeyboardKeyTap),
                (1.20, "甲等", SynthPreset::KeyboardSpace),
                (1.42, "甲等。", SynthPreset::KeyboardKeyTap),
            ];
            let mut previous = "甲é👩‍💻q";
            for (at, current, _) in edit_moments {
                let f = frame(at);
                assert_eq!(
                    visible_text(edit, f - 1, previous),
                    1,
                    "{fps} FPS before {at}s"
                );
                assert_eq!(
                    visible_text(edit, f, previous),
                    0,
                    "{fps} FPS at {at}s: stale draft"
                );
                assert_eq!(
                    visible_text(edit, f, current),
                    1,
                    "{fps} FPS at {at}s: missing {current}"
                );
                previous = current;
            }
            for expected in ["2.", "等", "3.", "登"] {
                assert_eq!(visible_text(edit, frame(0.80), expected), 1);
                assert_eq!(visible_text(edit, frame(1.20), expected), 0);
            }
            assert_eq!(
                visible_text(edit, frame(1.20), "今天 19:28"),
                0,
                "commit is not send"
            );
            assert_eq!(visible_text(edit, edit.frame_count - 1, "甲等。"), 1);
            assert_eq!(visible_text(sent, 0, ""), 0);
            assert_eq!(
                visible_text(sent, 0, "问问 Gemini"),
                1,
                "send returns to the idle capsule on the send frame"
            );
            for (clip, f) in [(sent, 0), (sent, sent.frame_count - 1), (next, 0)] {
                assert_eq!(visible_text(clip, f, "甲等。"), 1, "exactly one message");
                assert_eq!(visible_text(clip, f, "今天 19:28"), 1);
            }
            assert_eq!(
                scheduled_input_audio(&timeline, "s01"),
                [0.10, 0.20, 0.30, 0.40].map(|at| (frame(at), SynthPreset::KeyboardKeyTap))
            );
            let expected: Vec<_> = edit_moments
                .into_iter()
                .map(|(at, _, preset)| (edit.start_frame + frame(at), preset))
                .chain([(sent.start_frame, SynthPreset::KeyboardEnter)])
                .collect();
            assert_eq!(scheduled_input_audio(&timeline, "s03"), expected);
            assert_eq!(audit_audio_timeline(&timeline).clamped_clip_events, 0);
        }
    }

    #[test]
    fn input_edit_holds_the_idle_capsule_until_the_next_key() {
        let timeline = compile_input_fixture(
            r#"
  - action: input_edit
    duration: 1.0
    ops:
      - {at: 0.10, op: insert, text: '甲'}
      - {at: 0.30, op: send}
      - {at: 0.50, op: insert, text: '乙'}
      - {at: 0.80, op: send}
"#,
            30,
        )
        .unwrap();
        let hold = fixture_clip(&timeline, "s01_input_1");
        assert_eq!((hold.start_frame, hold.end_frame), (9, 15));
        assert_eq!(visible_text(hold, 0, "问问 Gemini"), 1);
        assert_eq!(visible_text(hold, 5, "问问 Gemini"), 1);
        let edit = fixture_clip(&timeline, "s01_input_2");
        assert_eq!(visible_text(edit, 0, "乙"), 1);
        assert_eq!(visible_text(edit, 0, "问问 Gemini"), 0);
        let sent = fixture_clip(&timeline, "s01_input_3");
        assert_eq!(sent.start_frame, 24);
        assert_eq!(visible_text(sent, 0, "问问 Gemini"), 1);
        assert_eq!(visible_text(sent, 0, "甲"), 1);
        assert_eq!(visible_text(sent, 0, "乙"), 1);
    }

    #[test]
    fn input_edit_collision_shifts_later_keys_and_errors_if_they_do_not_fit() {
        let steps = r#"
  - action: input_edit
    duration: 0.18
    ops:
      - {at: 0.01, op: insert, text: '乙丙', interval: 0.001}
      - {at: 0.02, op: send}
      - {at: 0.02, op: send}
  - {action: input_edit, duration: 0.12, ops: []}
"#;
        for (fps, edit_frames, wait_frames) in [(15, 3, 2), (30, 5, 4)] {
            let timeline = compile_input_fixture(steps, fps).unwrap();
            let edit = fixture_clip(&timeline, "s01_input_0");
            let sent = fixture_clip(&timeline, "s01_input_1");
            let wait = fixture_clip(&timeline, "s02_input_0");
            assert_eq!(visible_text(edit, 0, "乙"), 1);
            assert_eq!(visible_text(edit, 1, "乙丙"), 1);
            assert_eq!(sent.start_frame, 2);
            assert_eq!(visible_text(sent, 0, "乙丙"), 1);
            assert_eq!(wait.start_frame, edit_frames);
            assert_eq!(wait.frame_count, wait_frames);
            assert!(wait.clip.audio_events.is_empty());
            assert_eq!(
                scheduled_input_audio(&timeline, "s01"),
                [
                    (0, SynthPreset::KeyboardKeyTap),
                    (1, SynthPreset::KeyboardKeyTap),
                    (2, SynthPreset::KeyboardEnter),
                ]
            );
        }
        let crowded = steps.replace("0.18", "0.13");
        let error = compile_input_fixture(&crowded, 15).err().unwrap();
        let detail = format!("{error:#}");
        assert!(
            detail.contains("s01 input_edit at 15 FPS") && detail.contains("op 2: no free frame"),
            "{detail}"
        );
        assert!(compile_input_fixture(&crowded, 30).is_ok());
    }

    #[test]
    fn input_edit_keeps_nearly_full_snapshot_timed_on_the_last_frame() {
        let timeline = compile_input_fixture(
            r#"
  - action: input_edit
    duration: 90
    ops:
      - {at: 0, op: insert, text: 甲}
      - {at: 89.98, op: insert, text: 乙}
"#,
            30,
        )
        .unwrap();
        let clip = fixture_clip(&timeline, "s01_input_0");
        let last = clip.frame_count - 1;
        assert_eq!(last, 2699);
        assert_eq!(visible_text(clip, last - 1, "甲"), 1);
        assert_eq!(visible_text(clip, last, "甲"), 0);
        assert_eq!(visible_text(clip, last, "甲乙"), 1);
        for layer in &clip.clip.layers {
            if let Layer::TextBox {
                text,
                visible_start,
                visible_end,
                ..
            } = layer
            {
                if text.strip_suffix('▏').unwrap_or(text) == "甲" {
                    assert!(
                        *visible_start > 0.001 || *visible_end < 0.999,
                        "a gated draft must not enter the compositor's static base"
                    );
                }
            }
        }
    }

    #[test]
    fn input_edit_can_hold_preedit_and_send_on_frame_zero_after_commit() {
        let timeline = compile_input_fixture(
            r#"
  - action: input_edit
    duration: 0.2
    ops:
      - {at: 0, op: ime_type, pinyin: d, choices: [灯]}
      - {at: 0.1, op: send}
  - {action: input_edit, duration: 0.2, ops: []}
  - {action: input_edit, duration: 0.2, ops: [{at: 0, op: ime_commit, choice: 1}]}
  - {action: input_edit, duration: 0.2, ops: [{at: 0, op: send}]}
"#,
            15,
        )
        .unwrap();
        assert_eq!(
            timeline.clips.len(),
            4,
            "empty send and a send at frame zero must not add clips"
        );
        let preedit = fixture_clip(&timeline, "s01_input_0");
        let hold = fixture_clip(&timeline, "s02_input_0");
        let commit = fixture_clip(&timeline, "s03_input_0");
        let send = fixture_clip(&timeline, "s04_input_0");
        assert_eq!(
            scheduled_input_audio(&timeline, "s01"),
            [(0, SynthPreset::KeyboardKeyTap)]
        );
        assert!(hold.clip.audio_events.is_empty());
        assert_eq!(visible_text(preedit, preedit.frame_count - 1, "1.灯"), 1);
        assert_eq!(visible_text(hold, 0, "1.灯"), 1);
        assert_eq!(visible_text(commit, 0, "灯"), 1);
        assert_eq!(visible_text(commit, 0, "今天 19:28"), 0);
        assert_eq!(visible_text(send, 0, ""), 0);
        assert_eq!(visible_text(send, 0, "问问 Gemini"), 1);
        assert_eq!(visible_text(send, 0, "灯"), 1);
        assert_eq!(visible_text(send, 0, "今天 19:28"), 1);
        assert_eq!(
            scheduled_input_audio(&timeline, "s04"),
            [(send.start_frame, SynthPreset::KeyboardEnter)]
        );
    }

    #[test]
    fn input_edit_rejects_invalid_target_timing_and_candidate_index() {
        for (step, expected) in [
            ("{action: input_edit, target: terminal, duration: 1, ops: []}", "only supports target `ai` or `qq`"),
            ("{action: input_edit, duration: .nan, ops: []}", "duration must be finite"),
            ("{action: input_edit, duration: 1, ops: [{at: 1, op: send}]}", "at must be in"),
            ("{action: input_edit, duration: 1, ops: [{at: 0.9, op: insert, text: abc}]}", "falls outside"),
            ("{action: input_edit, duration: 1, ops: [{at: 0, op: backspace, count: 2, interval: 0}]}", "interval must be"),
            ("{action: input_edit, duration: 1, ops: [{at: 0, op: backspace, count: 1025}]}", "backspace count must be"),
            ("{action: input_edit, duration: 1, ops: [{at: 0, op: ime_commit, choice: 1}]}", "requires a nonempty preedit"),
            ("{action: input_edit, duration: 1, ops: [{at: 0, op: ime_type, pinyin: d, choices: [灯]}, {at: 0.2, op: ime_commit, choice: 0}]}", "choice 0 is out of range"),
        ] {
            let error = compile_input_fixture(&format!("  - {step}\n"), 30).err().unwrap();
            let detail = format!("{error:#}");
            assert!(detail.contains(expected), "expected {expected:?}, got {detail}");
        }
    }

    #[test]
    fn legacy_user_type_keeps_its_independent_fixed_shots_and_typewriter() {
        let steps = r#"
  - action: user_type
    hesitate_delete: 初稿
    text: 定稿。
    ime_pinyin: ding
    ime_choices: ['1.定', '2.订']
    duration: 1.5
  - {action: focus_window, window: ai, duration: 0.8}
"#;
        for (fps, expected_frames) in [(15, [15, 9, 23, 8, 12]), (30, [30, 19, 45, 17, 24])] {
            let timeline = compile_input_fixture(steps, fps).unwrap();
            assert_eq!(
                timeline
                    .clips
                    .iter()
                    .map(|c| (c.clip.id.as_str(), c.frame_count))
                    .collect::<Vec<_>>(),
                [
                    "s01_hesitate_type",
                    "s01_hesitate_erase",
                    "s01_type",
                    "s01_sent",
                    "s02_focus_ai"
                ]
                .into_iter()
                .zip(expected_frames)
                .collect::<Vec<_>>()
            );
            let typing = fixture_clip(&timeline, "s01_type");
            assert!(matches!(
                typing.clip.duration,
                DurationSpec::Fixed { seconds: 1.5 }
            ));
            assert!(typing.clip.layers.iter().any(|layer| matches!(layer,
                Layer::TextBox { text, typewriter: Some(_), .. } if text == "定稿。")));
            assert!(matches!(typing.clip.audio_events[0].source,
                AudioSource::Synth { preset: SynthPreset::KeyboardTyping, duration_sec } if duration_sec > 1.0));
            assert_eq!(
                visible_text(fixture_clip(&timeline, "s01_sent"), 0, "定稿。"),
                1
            );
            assert_eq!(
                visible_text(fixture_clip(&timeline, "s02_focus_ai"), 0, "定稿。"),
                1
            );
        }
    }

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
            desktop: DesktopConfig { os: DesktopOs::XpClassic, ..DesktopConfig::default() },
            voice: ScreenlifeVoiceConfig::default(),
            beds: None,
            bgm: None,
            soundtracks: vec![],
            steps: vec![
                ScreenlifeStep::OpenWindow {
                    window: "ai".into(),
                    rect: None,
                    title: None,
                    greeting: Some("晚上好，许寻".into()),
                    subtitle: Some("三天后，我哥会去自首。".into()),
                    voiceover: None,
                    audio_file: None,
                    audio_broadcast: false,
                    instant: false,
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
                    background: false,
                    time: "19:30:12".into(),
                    text: "内存卡放房东那了。".into(),
                    typing_before_sec: None,
                    system_notice: None,
                    subtitle: None,
                    instant: false,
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
                    ime: ImeMode::Auto,
                    ime_pinyin: Some("sheng'che".into()),
                    ime_choices: vec!["1.省城".into(), "2.省".into(), "3.生".into()],
                    hesitate_delete: Some("我哥真的".into()),
                    send: true,
                    attachments: vec![],
                    instant: false,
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
                    thoughts: vec![],
                    summary: None,
                    processing_status: None,
                    tools: vec![AiToolCall {
                        label: "展开 MOV_0891 频谱与声波图".into(),
                        detail: None,
                        status: ToolStatus::Done,
                    }],
                    instant: false,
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
                    proactive_badge: None,
                    processing_status: None,
                    subtitle: None,
                    voiceover: None,
                    audio_file: None,
                    audio_broadcast: false,
                    instant: false,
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

    #[test]
    fn xp_shell_clicks_before_opening_menu_and_toast_uses_hand_cursor() {
        let yaml = r#"
pack: screenlife
meta: {title: causality_test, year: '2008', clock_start: '19:28', seed: 7}
video: {width: 1280, height: 720, fps: 30}
desktop:
  os: xp_bliss
  xp_assets: qingchuan_2008
steps:
  - {action: xp_shell, show: start_menu, highlight: 我的文档, duration: 1.5}
  - {action: toast_popup, app: qq, title: QQ 消息, sender: 许平, body: 胶卷洗好了, cursor_click: true, duration: 1.8}
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let tl = compile_screenlife_script_with_context(&script, &Default::default()).unwrap();
        let click_clip = tl
            .clips
            .iter()
            .find(|c| c.id == "s01_click")
            .expect("pre-click clip");
        let shell_clip = tl
            .clips
            .iter()
            .find(|c| c.id == "s01_shell")
            .expect("post-click clip");
        // Start menu must NOT appear before the Start button click!
        assert!(!click_clip
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text.contains("关闭计算机"))));
        assert!(click_clip.audio_events.iter().any(|e| matches!(
            e.source,
            AudioSource::Synth {
                preset: SynthPreset::MouseClick,
                ..
            }
        )));
        // Start menu MUST appear right after the click, with "所有程序(P)" and "注销(L)"
        assert!(shell_clip
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text.contains("关闭计算机"))));
        assert!(shell_clip
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text.contains("所有程序"))));
        assert!(shell_clip
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text.contains("注销"))));
        // Toast click in Qingchuan XP uses CursorStyle::Hand
        let toast_clip = tl
            .clips
            .iter()
            .find(|c| c.id == "s02_toast")
            .expect("toast clip");
        assert!(toast_clip.layers.iter().any(|l| matches!(
            l,
            Layer::Cursor {
                style: CursorStyle::Hand,
                ..
            }
        )));
    }

    #[test]
    fn qq_input_edit_uses_sogou_ime_above_taskbar_with_ibeam_and_synced_key_audio() {
        let yaml = r#"
pack: screenlife
meta: {title: qq_sogou_test, year: '2008', clock_start: '19:28', seed: 9}
video: {width: 1280, height: 720, fps: 30}
desktop:
  os: xp_bliss
  xp_assets: qingchuan_2008
steps:
  - {action: open_window, window: qq, title: '许平(41526087)', rect: {x: 0.14, y: 0.05, w: 0.46, h: 0.85}, duration: 0.5}
  - action: input_edit
    target: qq
    camera: {target: qq, focus: input, zoom: 1.8, pan_sec: 0.4}
    duration: 2.2
    ops:
      - {at: 0.10, op: ime_type, pinyin: beizha, choices: ['北站', '备战', '背站'], interval: 0.08}
      - {at: 0.65, op: backspace, count: 1}
      - {at: 0.78, op: ime_type, pinyin: an, choices: ['北站', '备战', '背站'], interval: 0.08}
      - {at: 1.05, op: ime_commit, choice: 1}
      - {at: 1.30, op: insert, text: '？'}
      - {at: 1.60, op: send}
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let tl = compile_screenlife_script_with_context(&script, &Default::default()).unwrap();
        let resolved = resolve_timeline(tl, &HashMap::new());
        let edit_clip = fixture_clip(&resolved, "s02_input_0");
        let sent_clip = fixture_clip(&resolved, "s02_input_1");

        // Cursor during QQ typing must be IBeam inside the QQ window
        let cursor = edit_clip
            .clip
            .layers
            .iter()
            .find_map(|l| match l {
                Layer::Cursor {
                    style,
                    start_x,
                    start_y,
                    ..
                } => Some((*style, *start_x, *start_y)),
                _ => None,
            })
            .expect("cursor layer");
        assert_eq!(cursor.0, CursorStyle::IBeam);
        assert!((0.14..=0.60).contains(&cursor.1) && (0.70..=0.90).contains(&cursor.2));

        // Sogou IME candidate text must appear strictly above the XP taskbar (y + h <= 0.94)
        let ime_box = edit_clip
            .clip
            .layers
            .iter()
            .find_map(|l| match l {
                Layer::TextBox { text, rect, .. } if text == "1.北站" => Some(*rect),
                _ => None,
            })
            .expect("Sogou #1 candidate");
        assert!(
            ime_box.y + ime_box.h <= 0.94,
            "Sogou IME overlapped taskbar: {ime_box:?}"
        );

        // Audio events match exact keystroke presets & frames with zero clamped clip events
        let audio = scheduled_input_audio(&resolved, "s02");
        assert!(audio.iter().any(|&(_, p)| p == SynthPreset::KeyboardKeyTap));
        assert!(audio
            .iter()
            .any(|&(_, p)| p == SynthPreset::KeyboardBackspace));
        assert!(audio.iter().any(|&(_, p)| p == SynthPreset::KeyboardSpace));
        assert_eq!(audio.last().unwrap().1, SynthPreset::KeyboardEnter);
        assert_eq!(audit_audio_timeline(&resolved).clamped_clip_events, 0);

        // Sent message appears cleanly in QQ chat stream on sent_clip
        assert_eq!(visible_text(sent_clip, 0, "北站？"), 1);
    }

    #[test]
    fn sogou_type_sugar_and_2008_retro_apps_compile_with_synced_foley() {
        let yaml = r#"
pack: screenlife
meta: {title: retro_2008_suite, year: '2008', clock_start: '19:28', seed: 2008}
video: {width: 1280, height: 720, fps: 30}
desktop:
  os: xp_bliss
  xp_assets: qingchuan_2008
  monitor_look: true
steps:
  - {action: toast_popup, app: usb, title: 发现新硬件, body: '可移动磁盘 (F:) 已准备就绪。', cursor_click: false, duration: 1.5}
  - {action: open_window, window: qq, title: '许平(41526087)', duration: 0.5}
  - {action: notepad_open, title: '冲印记录.txt - 记事本', lines: ['2008-08-08 北站 17号卷', '异常底片：006'], highlight_line: 1, duration: 1.4}
  - {action: qq_message, sender: 许平, background: true, time: '19:28:09', text: '快看窗口！', duration: 1.6}
  - {action: focus_window, window: qq, click_taskbar: true, duration: 0.5}
  - {action: qq_nudge, sender: 许平, time: '19:28:10', duration: 1.2}
  - action: sogou_type
    target: qq
    phrases:
      - {py: "zui'hou'yi'zhang", text: "最后一张", alts: ["最后一场", "最后一章"]}
      - {py: "bei'zhan", text: "北站", typo: "o", alts: ["备战", "背站"]}
    punct: "？"
    send: true
  - {action: player_open, title: '站台录像.avi - 暴风影音', timecode: '00:14 / 01:08', progress: 0.35, duration: 1.5}
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let tl = compile_screenlife_script_with_context(&script, &Default::default()).unwrap();
        // Monitor look enabled -> subtle CRT global_fx present
        assert!(!tl.global_fx.is_empty());
        // USB balloon uses UsbConnect chime
        let usb = tl.clips.iter().find(|c| c.id == "s01_toast").unwrap();
        assert!(usb.audio_events.iter().any(|e| matches!(
            e.source,
            AudioSource::Synth {
                preset: SynthPreset::UsbConnect,
                ..
            }
        )));
        // Notepad opens with XpNavigate and lines
        let np = tl.clips.iter().find(|c| c.id == "s03_notepad").unwrap();
        assert!(np
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text.contains("异常底片"))));
        // Background QQ message while Notepad is focused triggers orange flashing taskbar tab (NO Toast!)
        let qq_bg = tl.clips.iter().find(|c| c.id == "s04_qq_msg").unwrap();
        assert!(qq_bg
            .layers
            .iter()
            .any(|l| matches!(l, Layer::SvgInline { svg, .. } if svg.contains("#ef8218"))));
        // Taskbar click brings QQ to foreground and clears orange flash
        let tb_click = tl
            .clips
            .iter()
            .find(|c| c.id == "s05_tb_click")
            .expect("taskbar click clip");
        assert!(tb_click.audio_events.iter().any(|e| matches!(
            e.source,
            AudioSource::Synth {
                preset: SynthPreset::MouseClick,
                ..
            }
        )));
        let qq_focus = tl.clips.iter().find(|c| c.id == "s05_focus_qq").unwrap();
        assert!(!qq_focus
            .layers
            .iter()
            .any(|l| matches!(l, Layer::SvgInline { svg, .. } if svg.contains("#ef8218"))));
        // QqNudge emits 6 shake clips + QqNudge audio
        let nudge0 = tl.clips.iter().find(|c| c.id == "s06_nudge_0").unwrap();
        assert!(nudge0.audio_events.iter().any(|e| matches!(
            e.source,
            AudioSource::Synth {
                preset: SynthPreset::QqNudge,
                ..
            }
        )));
        // SogouType sugar produces key taps, backspace (typo), space commits, and enter send!
        let resolved = resolve_timeline(tl, &HashMap::new());
        let audio = scheduled_input_audio(&resolved, "s07");
        assert!(audio.iter().any(|&(_, p)| p == SynthPreset::KeyboardKeyTap));
        assert!(audio
            .iter()
            .any(|&(_, p)| p == SynthPreset::KeyboardBackspace));
        assert!(audio.iter().any(|&(_, p)| p == SynthPreset::KeyboardSpace));
        assert_eq!(audio.last().unwrap().1, SynthPreset::KeyboardEnter);
        let sent = fixture_clip(&resolved, "s07_input_1");
        assert_eq!(visible_text(sent, 0, "最后一张北站？"), 1);
        // Every intermediate Sogou syllable op must populate 5 distinct candidates (never just 1!)
        let (expanded_ops, _) = expand_sogou_phrases(
            &[SogouPhrase {
                py: "zui'hou'yi'zhang".into(),
                text: "最后一张".into(),
                alts: vec![
                    "最后一场".into(),
                    "最后一章".into(),
                    "最后一战".into(),
                    "最后一站".into(),
                ],
                typo: None,
            }],
            None,
            true,
            None,
        );
        for op in &expanded_ops {
            if let InputEditOpKind::ImeType {
                pinyin, choices, ..
            } = &op.kind
            {
                assert_eq!(
                    choices.len(),
                    5,
                    "Sogou syllable {pinyin:?} must have 5 candidates, got {choices:?}"
                );
            }
        }
        // Storm Player opens with timecode
        let pl = fixture_clip(&resolved, "s08_player");
        assert!(pl
            .clip
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text == "00:14 / 01:08")));
    }

    #[test]
    fn os_causality_guardrails_reject_qq_toast_when_open_and_verify_double_click_viewer() {
        // 1. Guardrail: popping a QQ bottom-right Toast when QQ is already open MUST fail clearly
        let bad_yaml = r#"
pack: screenlife
meta: {title: bad_toast, year: '2008', clock_start: '19:28', seed: 1}
desktop: {os: xp_bliss, xp_assets: qingchuan_2008}
steps:
  - {action: open_window, window: qq, title: '许平', duration: 0.5}
  - {action: toast_popup, app: qq, sender: 许平, body: 重复弹窗, duration: 1.5}
"#;
        let bad: ScreenlifeScript = serde_yaml::from_str(bad_yaml).unwrap();
        let err = compile_screenlife_script_with_context(&bad, &Default::default()).unwrap_err();
        assert!(
            err.to_string()
                .contains("cannot fire while QQ window is already open"),
            "{err}"
        );

        // 2. Double-clicking a file opens independent Viewer window while keeping Explorer on taskbar
        let good_yaml = r#"
pack: screenlife
meta: {title: viewer_flow, year: '2008', clock_start: '19:28', seed: 2}
desktop: {os: xp_bliss, xp_assets: qingchuan_2008}
steps:
  - action: explorer_open
    title: 北站最后一天
    items: [{name: 最后一张底片.jpg}]
    duration: 1.0
  - action: viewer_open
    title: 最后一张底片.jpg
    from_file: 最后一张底片.jpg
    image: frame_3.svg
    duration: 1.5
"#;
        let good: ScreenlifeScript = serde_yaml::from_str(good_yaml).unwrap();
        let tl = compile_screenlife_script_with_context(&good, &Default::default()).unwrap();
        let dbl = tl
            .clips
            .iter()
            .find(|c| c.id == "s02_dblclick")
            .expect("double-click clip");
        assert_eq!(
            dbl.audio_events.len(),
            2,
            "double-click must emit two MouseClick events"
        );
        let viewer = tl
            .clips
            .iter()
            .find(|c| c.id == "s02_viewer")
            .expect("viewer clip");
        assert!(viewer.layers.iter().any(|l| matches!(l, Layer::TextBox { text, .. } if text.contains("Windows 图片和传真查看器"))));
        // Underlying Explorer folder tab remains open on the taskbar!
        assert!(viewer
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text == "北站最后一天")));
    }

    #[test]
    fn ai_header_model_uses_causal_ime_with_attachments_and_two_phase_reply_stream() {
        let yaml = r#"
pack: screenlife
meta: {title: causal_gemini, year: '2008', clock_start: '21:19', seed: 7}
desktop:
  os: xp_bliss
  ai_name: Gemini
  ai_model: 氪 高
  ai_header_model: true
steps:
  - action: user_type
    target: ai
    text: 帮我核一下这份扫描件
    ime_pinyin: he'yi'xia
    ime_choices: ['1.核一下', '2.合一下']
    attachments:
      - label: 营业执照_副本扫描.png
        sublabel: 扫描件 · 1.2 MB
    duration: 3.5
  - action: ai_reply
    text: 第一段回复先快速输出。
    segments:
      - 第一段回复先快速输出。
      - 第二段回复紧接着快速流式出来。
    duration: 4.5
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let tl = compile_screenlife_script_with_context(&script, &Default::default()).unwrap();
        let input0 = tl
            .clips
            .iter()
            .find(|c| c.id == "s01_input_0")
            .expect("causal pre-send input_0 clip");
        // Must NOT use legacy linear typewriter
        assert!(!input0.layers.iter().any(|l| matches!(
            l,
            Layer::TextBox {
                typewriter: Some(_),
                ..
            }
        )));
        // Must show Sogou pinyin preedit keystroke progression
        assert!(input0
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text == "he'yi'xia")));
        let input1 = tl
            .clips
            .iter()
            .find(|c| c.id == "s01_input_1")
            .expect("causal post-send input_1 clip");
        // Sent bubble must preserve both text and attachment chip
        assert!(input1
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text == "帮我核一下这份扫描件")));
        assert!(input1
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text == "营业执照_副本扫描.png")));
        // AiReply must split into fast streaming clip + static reading hold clip
        let stream_clip = tl
            .clips
            .iter()
            .find(|c| c.id == "s02_ai_stream")
            .expect("two-phase ai_stream clip");
        let hold_clip = tl
            .clips
            .iter()
            .find(|c| c.id == "s02_ai_reply")
            .expect("two-phase ai_reply hold clip");
        assert!(stream_clip.layers.iter().any(|l| matches!(
            l,
            Layer::TextBox {
                typewriter: Some(_),
                ..
            }
        )));
        assert!(!hold_clip.layers.iter().any(|l| matches!(
            l,
            Layer::TextBox {
                typewriter: Some(_),
                ..
            }
        )));
    }

    #[test]
    fn typing_moves_cursor_and_clicks_composer_before_first_keystroke() {
        let yaml = r#"
pack: screenlife
meta: {title: click_before_type, year: '2008', clock_start: '21:18', seed: 42}
video: {width: 1920, height: 1080, fps: 30}
desktop:
  os: xp_bliss
  xp_assets: qingchuan_2008
  ai_skin: gemini
  ai_chrome: frameless
  ai_name: Gemini
  ai_model: 氪 高
steps:
  - action: open_window
    window: ai
    rect: {x: 0.295, y: 0.04, w: 0.41, h: 0.86}
    greeting: 有什么可以帮你的？
    duration: 1.0
  - action: typing
    target: ai
    text: 你好世界
    camera: {target: ai, focus: input, zoom: 1.52, pan_sec: 0.45}
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let tl = compile_screenlife_script_with_context(&script, &Default::default()).unwrap();
        let ids: Vec<&str> = tl.clips.iter().map(|c| c.id.as_str()).collect();
        let pan_idx = ids
            .iter()
            .position(|&id| id == "s02_pan")
            .expect("pan clip");
        let click_idx = ids
            .iter()
            .position(|&id| id == "s02_composer_click")
            .expect("composer click clip before typing");
        let input_idx = ids
            .iter()
            .position(|&id| id == "s02_input_0")
            .expect("typing input clip");
        assert!(
            pan_idx < click_idx && click_idx < input_idx,
            "clip order: {ids:?}"
        );

        let click_clip = &tl.clips[click_idx];
        assert!(
            click_clip.audio_events.iter().any(|e| matches!(
                e.source,
                AudioSource::Synth {
                    preset: SynthPreset::MouseClick,
                    ..
                }
            )),
            "composer click clip must play a MouseClick SFX"
        );
        // Must transition Arrow -> IBeam and click at target composer coordinates
        let mut saw_arrow = false;
        let mut click_target = None;
        for l in &click_clip.layers {
            if let Layer::Cursor {
                style,
                start_x,
                end_x,
                end_y,
                click_at,
                ..
            } = l
            {
                if *style == CursorStyle::Arrow {
                    saw_arrow = true;
                    assert!(
                        (*start_x - *end_x).abs() > 0.05,
                        "cursor should glide from desktop"
                    );
                }
                if *style == CursorStyle::IBeam && click_at.is_some() {
                    click_target = Some((*end_x, *end_y));
                }
            }
        }
        assert!(
            saw_arrow,
            "expected Arrow glide phase before entering composer"
        );
        let (tx, ty) = click_target.expect("expected IBeam click inside composer");
        // Input clip must keep resting IBeam at the exact clicked composer coordinates
        let input_cursor = tl.clips[input_idx]
            .layers
            .iter()
            .find_map(|l| match l {
                Layer::Cursor {
                    style,
                    start_x,
                    start_y,
                    ..
                } => Some((*style, *start_x, *start_y)),
                _ => None,
            })
            .expect("input cursor");
        assert_eq!(input_cursor.0, CursorStyle::IBeam);
        assert!((input_cursor.1 - tx).abs() < 1e-4 && (input_cursor.2 - ty).abs() < 1e-4);
    }

    #[test]
    fn set_ai_model_switches_neon_to_helium_mid_chapter() {
        let yaml = r#"
pack: screenlife
meta: {title: 静默路由测试, year: '2008', clock_start: '02:14', seed: 20081115}
video: {width: 1920, height: 1080, fps: 30}
desktop:
  os: xp_bliss
  xp_assets: qingchuan_2008
  ai_skin: gemini
  ai_chrome: frameless
  ai_name: Gemini
  ai_model: 氖 高
steps:
  - action: open_window
    window: ai
    rect: {x: 0.295, y: 0.04, w: 0.41, h: 0.86}
    greeting: 有什么可以帮你的？
    duration: 1.0
  - action: set_ai_model
    model: 氦 中
    clock: '02:15'
    duration: 1.0
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let tl = compile_screenlife_script_with_context(&script, &Default::default()).unwrap();
        assert!(tl.clips.iter().any(|c| c.id == "s02_set_ai_model"));
        let mut st = DesktopState::new(script.desktop.clone(), "02:14".into());
        st.config.ai_model = "氦 中".into();
        let (val, _) = crate::web_ui::build_preview_state(
            &st,
            None,
            520,
            true,
            None,
            std::path::Path::new("."),
        );
        assert_eq!(val["model"], "氦");
        assert_eq!(val["effort"], "medium");
    }

    #[test]
    fn qq_typing_never_leaks_ime_or_draft_into_open_ai_window() {
        let yaml = r#"
pack: screenlife
meta: {title: qq_ai_isolation, year: '2008', clock_start: '21:12', seed: 42}
video: {width: 1280, height: 720, fps: 15}
desktop:
  os: xp_bliss
  xp_assets: qingchuan_2008
  ai_skin: gemini
  ai_renderer: rust
  ai_name: Gemini
  ai_model: 氖 高
steps:
  - action: open_window
    window: ai
    rect: {x: 0.03, y: 0.04, w: 0.42, h: 0.86}
    instant: true
  - action: open_window
    window: qq
    title: 可宝(39482107)
    rect: {x: 0.48, y: 0.05, w: 0.48, h: 0.85}
    instant: true
  - action: typing
    target: qq
    text: 别去城北
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let tl = compile_screenlife_script_with_context(&script, &Default::default()).unwrap();
        let input_clip = tl
            .clips
            .iter()
            .find(|c| c.id.contains("s03_input_0"))
            .expect("qq input clip");
        // No IME candidate or QQ draft text should appear inside the left AI window (x < 0.45)
        for layer in &input_clip.layers {
            if let Layer::TextBox { text, rect, .. } = layer {
                if text.contains("别去") || text.contains("bie") || text.starts_with("1.") {
                    assert!(
                        rect.x >= 0.45,
                        "QQ input/IME layer `{text}` leaked into left AI window at x={}",
                        rect.x
                    );
                }
            }
        }
    }

    #[test]
    fn hesitate_delete_uses_pinyin_ime_candidates() {
        let (ops, dur) = crate::ime_dict::build_auto_ime_ops(
            "没事了",
            None,
            &[],
            Some("别去了"),
            None,
            true,
            None,
        );
        assert!(dur > 1.2);
        // First backspace deletes the hesitate_delete draft; there must be ImeType ops BEFORE it!
        let first_bs = ops
            .iter()
            .position(|o| matches!(o.kind, InputEditOpKind::Backspace { .. }))
            .expect("hesitate_delete backspace");
        let ime_before_bs = ops[..first_bs]
            .iter()
            .filter(|o| matches!(o.kind, InputEditOpKind::ImeType { .. }))
            .count();
        assert!(
            ime_before_bs >= 3,
            "hesitate_delete Chinese draft must emit Pinyin IME ops before backspace, got {ime_before_bs}"
        );
    }

    #[test]
    fn text_first_primitives_compile_without_any_images() {
        let yaml = r#"
pack: screenlife
meta: {title: 纯文字穿越验证, year: '2008', clock_start: '21:10', seed: 20081112}
video: {width: 1280, height: 720, fps: 15}
desktop:
  os: xp_bliss
  xp_assets: qingchuan_2008
  ai_skin: gemini
  ai_renderer: rust
  ai_name: Gemini
  ai_model: 氖 高
steps:
  - action: text_card
    kicker: "CLOCK ROLLBACK"
    time_jump: { from: "2026-11-15 23:48", to: "2008-11-12 21:10" }
    headline: "距离失联还有 72 小时。"
    subline: "这一次，只用文字改写结局。"
    theme: dark
    duration: 2.5
  - action: notepad_open
    title: "案卷备忘.txt - 记事本"
    lines:
      - "1. 2008-10-19 市三中女生失联"
      - "2. 2008-11-15 19:30 冷库清仓窗口"
    highlight_lines: [0]
    alert_lines: [1]
    typewriter: true
    duration: 2.2
  - action: table_open
    title: "冷链夜间用电审计.xls - Microsoft Excel"
    sheet_name: "异常用电"
    columns: ["日期", "地点", "夜间用电", "异常比对"]
    rows:
      - ["10-19", "旧冷库3号间", "+412 kWh", "市三中失联"]
      - ["11-15", "旧冷库3号间", "满载发车", "高危清仓窗"]
    highlight_rows: [0]
    alert_rows: [1]
    reveal_rows: true
    footer_note: "锁定目标：北郊工业一路 18 号 3 号冷间"
    duration: 2.8
  - action: browser_open
    url: "http://tieba.baidu.com/f?kz=498210774"
    page_title: "江城吧_百度贴吧"
    site_header: "百度贴吧 · 江城吧"
    alert_banner: "原帖已于 2008-11-12 09:34 被异常删除（本地快照）"
    post_title: "【急寻】高三学生失联求线索"
    post_meta: "发帖人：家长 | 2008-11-12 09:14"
    post_body: "昨晚放学未归，书包里发现无商标蓝白胶囊。"
    replies:
      - { floor: "2楼", author: "匿名 218.76.x.x", meta: "09:20", body: "少往城北乱跑，已举报删帖。", alert: true }
    reveal_replies: true
    duration: 2.5
  - action: qq_message
    contact: "可宝(39482107)"
    sender: "可宝"
    time: "19:22:48"
    typing_before_sec: 1.2
    text: "哥，卷帘门拉下来了——"
    system_notice: "对方连接突然中断"
    duration: 2.4
  - action: ai_event
    event: text_reply
    text: |
      ### 交叉核验结果
      | 节点 | 时间 | 结论 |
      | --- | --- | --- |
      | 药盒批号 | 11-12 | HK-0811-B7 |
      | 异常冷间 | 11-15 | COLD-03 |
      > 所有线索指向同一时间窗口。
    duration: 2.6
  - action: phone_chat
    style: mobile_qq_2008
    time: "02:18"
    contact: "Gemini (88402026)"
    status_line: "K407 次列车 · EDGE"
    messages:
      - { sender: "Gemini", time: "02:16", alert: true, text: "已切至 氦·中 将来人引向城东。" }
      - { sender: "林屿", time: "02:18", is_self: true, text: "盯死冷库，我天亮到站。" }
    caption: "02:18 · 夜车上的老手机"
    duration: 3.0
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let lints = crate::lint_screenlife_script(&script);
        assert!(
            lints.is_empty(),
            "pure text-first script should emit 0 image lint warnings, got: {lints:?}"
        );
        let tl = compile_screenlife_script_with_context(&script, &Default::default()).unwrap();
        assert!(tl.clips.iter().any(|c| c.id.contains("text_card")));
        assert!(tl.clips.iter().any(|c| c.id.contains("notepad")));
        assert!(tl.clips.iter().any(|c| c.id.contains("table")));
        assert!(tl.clips.iter().any(|c| c.id.contains("browser")));
        assert!(tl.clips.iter().any(|c| c.id.contains("qq_typing")));
        assert!(tl.clips.iter().any(|c| c.id.contains("qq_msg")));
        assert!(tl.clips.iter().any(|c| c.id.contains("phone_chat")));
        // Verify Markdown table parsing in both Rust markdown & web_ui blocks
        let md_blocks = crate::markdown::parse_markdown_blocks(
            "| 节点 | 时间 |\n| --- | --- |\n| 冷间 | 19:30 |",
        );
        assert!(matches!(
            md_blocks.first(),
            Some(crate::markdown::MdBlock::Table { headers, rows })
                if headers.len() == 2 && rows.len() == 1
        ));
    }

    #[test]
    fn screenlife_linter_flags_image_overuse_but_allows_monitor_and_evidence() {
        let yaml = r#"
pack: screenlife
meta: {title: linter_check, year: '2008', clock_start: '21:10', seed: 1}
video: {width: 1280, height: 720, fps: 15}
steps:
  - action: player_open
    title: "CAM-DOOR 走廊监控"
    media: "assets/cam_door.png"
    duration: 2.0
  - action: viewer_open
    title: "药盒照片.jpg"
    image: "assets/pillbox_evidence.jpg"
    duration: 2.0
  - action: cutaway
    media: "assets/cut_01_rain_alley.png"
    duration: 2.0
  - action: cutaway
    media: "assets/phone_android_qq_01.png"
    duration: 2.0
  - action: viewer_open
    title: "暗账表.png"
    image: "assets/doc_ledger_coldchain.png"
    duration: 2.0
"#;
        let script: ScreenlifeScript = serde_yaml::from_str(yaml).unwrap();
        let lints = crate::lint_screenlife_script(&script);
        let codes: Vec<&str> = lints.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains(&"SCREENLIFE_IMAGE_CUTAWAY"), "{codes:?}");
        assert!(codes.contains(&"SCREENLIFE_TEXT_AS_PNG"), "{codes:?}");
        assert!(codes.contains(&"SCREENLIFE_HIGH_IMAGE_RATIO"), "{codes:?}");
        // Monitor (s01) and clean evidence photo (s02) must NOT be flagged individually
        assert!(
            !lints.iter().any(|d| d.clip_id.as_deref() == Some("s01")),
            "player_open monitor must be whitelisted: {lints:?}"
        );
        assert!(
            !lints.iter().any(|d| d.clip_id.as_deref() == Some("s02")),
            "evidence photo viewer_open must be whitelisted: {lints:?}"
        );
    }
}
