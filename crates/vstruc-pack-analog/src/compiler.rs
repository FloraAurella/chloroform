use crate::schema::{
    AnalogScene, AnalogStylePreset, AnalogTapeScript, BarsTone, ForegroundPlacement,
    IllustrationPlacement, SlideTheme, VideoPlacement,
};
use crate::templates::{
    default_template_search_dirs, resolve_template, ChannelTemplate, DisclaimerOverlay, FrameStyle,
    StationBugOverlay, TickerOverlay,
};
use anyhow::{bail, Result};
use std::path::PathBuf;
use vstruc_core::*;
use vstruc_sandbox::{render_scene3d_video, validate_sandbox_script, Scene3dPreset, Scene3dSpec};

#[derive(Debug, Clone)]
pub struct CompileContext {
    pub base_dir: PathBuf,
    pub cache_dir: PathBuf,
    /// If false (e.g. `vstruc validate`), validates 3D scripts without invoking Blender render.
    pub materialize_3d: bool,
    /// If true, uses fast draft resolution & lower samples for 3D sandbox rendering.
    pub draft_3d: bool,
}

impl Default for CompileContext {
    fn default() -> Self {
        Self {
            base_dir: PathBuf::from("."),
            cache_dir: PathBuf::from(".vstruc-cache"),
            materialize_3d: false,
            draft_3d: false,
        }
    }
}

/// Compiles a script using default template search paths (CWD `.vstruc/templates` + `~/.vstruc/templates` + built-ins).
pub fn compile_analog_script(script: &AnalogTapeScript) -> Result<Timeline> {
    let dirs = default_template_search_dirs(None);
    compile_analog_script_with_search_dirs(script, &dirs)
}

/// Compiles a multi-channel script into universal Timeline IR, resolving built-in OR agent-created custom templates.
pub fn compile_analog_script_with_search_dirs(
    script: &AnalogTapeScript,
    search_dirs: &[PathBuf],
) -> Result<Timeline> {
    compile_analog_script_with_context(script, search_dirs, &CompileContext::default())
}

/// Compiles a multi-channel script with full sandbox & cache context (materializing `scene_3d` scenes into cached MP4s).
pub fn compile_analog_script_with_context(
    script: &AnalogTapeScript,
    search_dirs: &[PathBuf],
    ctx: &CompileContext,
) -> Result<Timeline> {
    let tmpl = resolve_template(&script.channel, search_dirs)?;

    let spec = VideoSpec {
        width: script.video.width.unwrap_or(tmpl.width),
        height: script.video.height.unwrap_or(tmpl.height),
        fps: if script.video.fps == 0 {
            tmpl.fps.max(1)
        } else {
            script.video.fps
        },
        background: tmpl.palette.bg,
        seed: script.meta.seed,
        fonts_dir: script.video.fonts_dir.clone(),
    };

    let global_fx = if let Some(explicit_style) = script.style {
        build_style_fx(explicit_style)
    } else if !tmpl.custom_fx.is_empty() {
        tmpl.custom_fx.clone()
    } else {
        build_style_fx(tmpl.retro_fx)
    };

    let audio_beds = script
        .beds
        .clone()
        .unwrap_or_else(|| tmpl.audio_beds.clone());

    let overlays = resolve_tv_overlays(&tmpl, script);

    let mut clips = Vec::with_capacity(script.scenes.len());
    for scene in &script.scenes {
        let mut clip = compile_scene(scene, script, &tmpl, &spec, ctx)?;
        if !matches!(
            scene,
            AnalogScene::VideoCard { .. } | AnalogScene::Scene3d { .. }
        ) {
            let max_sec = match clip.duration {
                DurationSpec::Fixed { seconds } => Some(seconds),
                _ => None,
            };
            append_video_overlays(
                &mut clip.layers,
                &mut clip.audio_events,
                scene.video_overlays(),
                max_sec,
            );
        }
        clip.audio_events
            .extend(scene.extra_audio().iter().cloned());
        let suppress_overlay = matches!(
            scene,
            AnalogScene::ColorBars { .. }
                | AnalogScene::Subliminal { .. }
                | AnalogScene::DeadAir { .. }
                | AnalogScene::EndingCredits { .. }
                | AnalogScene::UncannyPortrait { .. }
                | AnalogScene::CamcorderPov { .. }
                | AnalogScene::ClinicalTest { .. }
        );
        if !suppress_overlay {
            append_persistent_tv_overlays(&mut clip.layers, &overlays);
        }
        clips.push(clip);
    }

    let mut audio_tracks = script.soundtracks.clone();
    if let Some(bgm) = &script.bgm {
        audio_tracks.push(bgm.into_timeline_track());
    }

    Ok(Timeline {
        spec,
        clips,
        global_fx,
        audio_beds,
        audio_tracks,
        audio_master: AudioMasterConfig::default(),
    })
}

struct EffectiveTvOverlays {
    station_bug: Option<StationBugOverlay>,
    disclaimer_tag: Option<DisclaimerOverlay>,
    bottom_ticker: Option<TickerOverlay>,
}

fn resolve_tv_overlays(tmpl: &ChannelTemplate, script: &AnalogTapeScript) -> EffectiveTvOverlays {
    if let Some(ov) = &script.tv_overlay {
        if ov.hide_overlays {
            return EffectiveTvOverlays {
                station_bug: None,
                disclaimer_tag: None,
                bottom_ticker: None,
            };
        }
        let mut bug = tmpl.station_bug.clone();
        if ov.station_name.is_some() || ov.station_logo.is_some() {
            let mut b = bug.unwrap_or(StationBugOverlay {
                text: script.meta.organization.clone(),
                logo: None,
                color: Rgba::rgb(255, 252, 242),
                shadow_color: Rgba::new(0, 0, 0, 245),
            });
            if let Some(name) = &ov.station_name {
                b.text = name.clone();
            }
            if let Some(logo) = &ov.station_logo {
                b.logo = Some(logo.clone());
            }
            bug = Some(b);
        }

        let disclaimer = match &ov.disclaimer {
            Some(text) if !text.trim().is_empty() => Some(DisclaimerOverlay {
                text: text.clone(),
                color: tmpl
                    .disclaimer_tag
                    .as_ref()
                    .map(|d| d.color)
                    .unwrap_or(Rgba::rgb(255, 244, 212)),
                shadow_color: Rgba::new(0, 0, 0, 240),
            }),
            _ => tmpl.disclaimer_tag.clone(),
        };

        let ticker = match &ov.ticker {
            Some(text) if !text.trim().is_empty() => Some(TickerOverlay {
                text: text.clone(),
                bg_color: tmpl
                    .bottom_ticker
                    .as_ref()
                    .map(|t| t.bg_color)
                    .unwrap_or(Rgba::new(14, 34, 96, 225)),
                text_color: tmpl
                    .bottom_ticker
                    .as_ref()
                    .map(|t| t.text_color)
                    .unwrap_or(Rgba::rgb(255, 236, 122)),
                speed_px_per_sec: tmpl
                    .bottom_ticker
                    .as_ref()
                    .map(|t| t.speed_px_per_sec)
                    .unwrap_or(122.0),
            }),
            _ => tmpl.bottom_ticker.clone(),
        };

        EffectiveTvOverlays {
            station_bug: bug,
            disclaimer_tag: disclaimer,
            bottom_ticker: ticker,
        }
    } else {
        EffectiveTvOverlays {
            station_bug: tmpl.station_bug.clone(),
            disclaimer_tag: tmpl.disclaimer_tag.clone(),
            bottom_ticker: tmpl.bottom_ticker.clone(),
        }
    }
}

fn append_video_overlays(
    layers: &mut Vec<Layer>,
    audio_events: &mut Vec<AudioEvent>,
    overlays: &[VideoPlacement],
    max_duration_sec: Option<f32>,
) {
    for ov in overlays {
        layers.push(Layer::Video {
            path: ov.path.clone(),
            rect: ov.rect,
            fit: ov.fit,
            opacity: ov.opacity,
            opacity_end: ov.opacity_end,
            grayscale: ov.grayscale,
            contrast: ov.contrast,
            zoom_start: ov.zoom_start,
            zoom_end: ov.zoom_end,
            trim_start_sec: ov.trim_start_sec,
            speed: ov.speed,
            loop_video: ov.loop_video,
            border_color: ov.border_color,
            border_width: ov.border_width,
            visible_start: ov.visible_start,
            visible_end: ov.visible_end,
        });
        if let Some(label) = &ov.label {
            if !label.trim().is_empty() {
                let lw = (ov.rect.w * 0.58).clamp(0.10, ov.rect.w.max(0.10));
                let lh = 0.044f32.min(ov.rect.h * 0.35).max(0.03);
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(ov.rect.x + 0.006, ov.rect.y + 0.008, lw, lh),
                    color: Rgba::new(8, 12, 22, 205),
                    border_color: ov.border_color,
                    border_width: 1.0,
                });
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: label.clone(),
                    rect: NormRect::new(ov.rect.x + 0.012, ov.rect.y + 0.013, lw - 0.012, lh),
                    font_size: 16.0,
                    line_height: 1.15,
                    color: Rgba::WHITE,
                    font_family: Some("monospace".into()),
                    bold: true,
                    align: TextAlign::Left,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: Some(Rgba::new(0, 0, 0, 220)),
                    strikethrough: None,
                    visible_start: ov.visible_start,
                    visible_end: ov.visible_end,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
            }
        }
        if let Some(gain) = ov.audio_gain {
            if gain > 0.001 {
                audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain,
                    source: AudioSource::File {
                        path: ov.path.clone(),
                        trim_start_sec: ov.trim_start_sec,
                        max_duration_sec,
                        optional_stream: true,
                    },
                    fx: AudioClipFx {
                        broadcast_filter: ov.audio_broadcast_filter,
                        ..Default::default()
                    },
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }
        }
    }
}

fn append_persistent_tv_overlays(layers: &mut Vec<Layer>, overlays: &EffectiveTvOverlays) {
    if let Some(bug) = &overlays.station_bug {
        let has_logo = bug.logo.is_some();
        if let Some(logo_path) = &bug.logo {
            layers.push(Layer::Image {
                path: logo_path.clone(),
                rect: NormRect::new(0.032, 0.025, 0.12, 0.115),
                fit: ImageFit::Contain,
                opacity: 0.94,
                opacity_end: None,
                grayscale: false,
                contrast: 1.05,
                zoom_start: 1.0,
                zoom_end: 1.0,
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
            });
        }
        if !bug.text.trim().is_empty() {
            let ty = if has_logo { 0.142 } else { 0.036 };
            layers.push(Layer::TextBox {
                reading_role: None,
                text: bug.text.clone(),
                rect: NormRect::new(0.028, ty, 0.34, 0.065),
                font_size: 24.0,
                line_height: 1.2,
                color: bug.color,
                font_family: Some("serif".into()),
                bold: true,
                align: TextAlign::Left,
                typewriter: None,
                redact_words: vec![],
                corrupt: None,
                glow_color: None,
                glow_radius: 0,
                shadow_color: Some(bug.shadow_color),
                strikethrough: None,
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });
        }
    }

    if let Some(disc) = &overlays.disclaimer_tag {
        layers.push(Layer::TextBox {
            reading_role: None,
            text: disc.text.clone(),
            rect: NormRect::new(0.36, 0.042, 0.60, 0.06),
            font_size: 21.0,
            line_height: 1.2,
            color: disc.color,
            font_family: Some("serif".into()),
            bold: true,
            align: TextAlign::Right,
            typewriter: None,
            redact_words: vec![],
            corrupt: None,
            glow_color: None,
            glow_radius: 0,
            shadow_color: Some(disc.shadow_color),
            strikethrough: None,
            visible_start: 0.0,
            visible_end: 1.0,
            clip_rect: None,
            scroll_y_start: 0.0,
            scroll_y_end: 0.0,
            highlight_bg: None,
        });
    }

    if let Some(ticker) = &overlays.bottom_ticker {
        layers.push(Layer::SolidRect {
            rect: NormRect::new(0.0, 0.925, 1.0, 0.075),
            color: ticker.bg_color,
            border_color: Some(Rgba::rgb(235, 200, 88)),
            border_width: 1.5,
        });
        layers.push(Layer::MarqueeText {
            text: ticker.text.clone(),
            y: 0.962,
            font_size: 24.0,
            color: ticker.text_color,
            font_family: Some("serif".into()),
            bold: true,
            glow_color: None,
            glow_radius: 0,
            speed_px_per_sec: ticker.speed_px_per_sec,
        });
    }
}

fn build_style_fx(style: AnalogStylePreset) -> Vec<EffectConfig> {
    match style {
        AnalogStylePreset::Vhs1996 => vec![
            EffectConfig::Vhs {
                chroma_bleed: 4,
                rgb_shift: 2,
                grain: 0.15,
                tracking_noise: 0.36,
                dropouts: 0.25,
            },
            EffectConfig::Crt {
                scanlines: 0.24,
                vignette: 0.44,
                curvature: 0.07,
                flicker: 0.025,
            },
        ],
        AnalogStylePreset::WarmCableTv => vec![
            // Signature 1990s Chinese local cable TV: rich warm oversaturated tube + heavy chroma bleed
            EffectConfig::ColorGrade {
                contrast: 1.12,
                saturation: 1.24,
                red_tint: 0.0,
                warmth: 0.32,
            },
            EffectConfig::Vhs {
                chroma_bleed: 6,
                rgb_shift: 2,
                grain: 0.11,
                tracking_noise: 0.22,
                dropouts: 0.16,
            },
            EffectConfig::Crt {
                scanlines: 0.22,
                vignette: 0.30,
                curvature: 0.045,
                flicker: 0.02,
            },
        ],
        AnalogStylePreset::AgedVcd => vec![
            EffectConfig::ColorGrade {
                contrast: 1.08,
                saturation: 1.12,
                red_tint: 0.0,
                warmth: 0.14,
            },
            EffectConfig::Vhs {
                chroma_bleed: 4,
                rgb_shift: 1,
                grain: 0.09,
                tracking_noise: 0.10,
                dropouts: 0.08,
            },
            EffectConfig::Crt {
                scanlines: 0.18,
                vignette: 0.28,
                curvature: 0.03,
                flicker: 0.015,
            },
        ],
        AnalogStylePreset::NoirFilm => vec![
            EffectConfig::Vhs {
                chroma_bleed: 0,
                rgb_shift: 0,
                grain: 0.09,
                tracking_noise: 0.0,
                dropouts: 0.0,
            },
            EffectConfig::Crt {
                scanlines: 0.0,
                vignette: 0.56,
                curvature: 0.0,
                flicker: 0.012,
            },
        ],
        AnalogStylePreset::EasBroadcast => vec![
            EffectConfig::Vhs {
                chroma_bleed: 3,
                rgb_shift: 1,
                grain: 0.11,
                tracking_noise: 0.20,
                dropouts: 0.12,
            },
            EffectConfig::Crt {
                scanlines: 0.28,
                vignette: 0.35,
                curvature: 0.05,
                flicker: 0.018,
            },
        ],
        AnalogStylePreset::CctvNight => vec![
            EffectConfig::ColorGrade {
                contrast: 1.25,
                saturation: 0.22,
                red_tint: 0.0,
                warmth: -0.15,
            },
            EffectConfig::Vhs {
                chroma_bleed: 2,
                rgb_shift: 1,
                grain: 0.22,
                tracking_noise: 0.42,
                dropouts: 0.30,
            },
            EffectConfig::Crt {
                scanlines: 0.30,
                vignette: 0.55,
                curvature: 0.06,
                flicker: 0.04,
            },
        ],
        AnalogStylePreset::DossierTerminal => vec![
            EffectConfig::Vhs {
                chroma_bleed: 0,
                rgb_shift: 1,
                grain: 0.08,
                tracking_noise: 0.0,
                dropouts: 0.05,
            },
            EffectConfig::Crt {
                scanlines: 0.14,
                vignette: 0.42,
                curvature: 0.0,
                flicker: 0.012,
            },
        ],
        AnalogStylePreset::RetroMonitor => vec![
            EffectConfig::Vhs {
                chroma_bleed: 0,
                rgb_shift: 1,
                grain: 0.07,
                tracking_noise: 0.05,
                dropouts: 0.0,
            },
            EffectConfig::Crt {
                scanlines: 0.20,
                vignette: 0.34,
                curvature: 0.045,
                flicker: 0.015,
            },
        ],
        AnalogStylePreset::CamcorderNightshot => vec![
            EffectConfig::NightVision {
                tint: NightVisionTint::SonyGreen,
                flashlight_cone: 0.36,
                sensor_bloom: 0.32,
                handheld_sway: 3.4,
            },
            EffectConfig::SignalHijack {
                rf_ghost_px: 0,
                rf_ghost_strength: 0.0,
                hsync_tear: 0.16,
                snow_amount: 0.07,
                head_switch_height: 0.032,
            },
            EffectConfig::Vhs {
                chroma_bleed: 2,
                rgb_shift: 1,
                grain: 0.14,
                tracking_noise: 0.22,
                dropouts: 0.14,
            },
            EffectConfig::Crt {
                scanlines: 0.16,
                vignette: 0.24,
                curvature: 0.0,
                flicker: 0.025,
            },
        ],
        AnalogStylePreset::UncannyMonochrome => vec![
            EffectConfig::ColorGrade {
                contrast: 1.42,
                saturation: 0.92,
                red_tint: 0.0,
                warmth: -0.04,
            },
            EffectConfig::Vhs {
                chroma_bleed: 0,
                rgb_shift: 1,
                grain: 0.17,
                tracking_noise: 0.18,
                dropouts: 0.14,
            },
            EffectConfig::Crt {
                scanlines: 0.18,
                vignette: 0.56,
                curvature: 0.035,
                flicker: 0.022,
            },
        ],
        AnalogStylePreset::MidnightBroadcast => vec![
            EffectConfig::SignalHijack {
                rf_ghost_px: 14,
                rf_ghost_strength: 0.34,
                hsync_tear: 0.42,
                snow_amount: 0.15,
                head_switch_height: 0.028,
            },
            EffectConfig::Vhs {
                chroma_bleed: 3,
                rgb_shift: 2,
                grain: 0.15,
                tracking_noise: 0.32,
                dropouts: 0.22,
            },
            EffectConfig::Crt {
                scanlines: 0.28,
                vignette: 0.50,
                curvature: 0.075,
                flicker: 0.035,
            },
        ],
        AnalogStylePreset::Film16mmClinical => vec![EffectConfig::Film16mm {
            gate_weave: 2.0,
            scratches: 0.46,
            dust: 0.36,
            sepia_age: 0.52,
            vignette: 0.48,
        }],
        AnalogStylePreset::PeepholeIr => vec![
            EffectConfig::NightVision {
                tint: NightVisionTint::InfraredWhite,
                flashlight_cone: 0.62,
                sensor_bloom: 0.42,
                handheld_sway: 0.0,
            },
            EffectConfig::PeepholeLens {
                fisheye: 0.62,
                circular_mask: true,
                posterize_fps: 8,
            },
            EffectConfig::Vhs {
                chroma_bleed: 0,
                rgb_shift: 1,
                grain: 0.20,
                tracking_noise: 0.14,
                dropouts: 0.12,
            },
        ],
        AnalogStylePreset::Clean => vec![],
    }
}

fn resolve_theme(explicit: Option<SlideTheme>, tmpl: &ChannelTemplate) -> SlideTheme {
    explicit.unwrap_or(tmpl.default_theme)
}

fn theme_palette(theme: SlideTheme, tmpl: &ChannelTemplate) -> (Rgba, Rgba, Rgba, Rgba) {
    match theme {
        SlideTheme::EasBlue => (
            Rgba::EAS_BLUE,
            Rgba::rgb(240, 244, 255),
            Rgba::rgb(176, 198, 240),
            Rgba::rgb(140, 170, 230),
        ),
        SlideTheme::CrtDark => (
            Rgba::CRT_DARK,
            Rgba::rgb(228, 238, 226),
            Rgba::PHOSPHOR_GREEN,
            Rgba::rgb(82, 130, 96),
        ),
        SlideTheme::PaperManual => (
            Rgba::PAPER_BG,
            Rgba::rgb(24, 22, 20),
            Rgba::rgb(78, 68, 58),
            Rgba::rgb(60, 52, 46),
        ),
        SlideTheme::NoirMinimal => (
            Rgba::rgb(7, 7, 8),
            Rgba::rgb(236, 234, 230),
            Rgba::rgb(142, 140, 138),
            Rgba::rgb(64, 62, 62),
        ),
        SlideTheme::EasRed => (
            Rgba::rgb(9, 8, 10),
            Rgba::rgb(245, 242, 240),
            Rgba::rgb(235, 68, 68),
            Rgba::rgb(196, 36, 36),
        ),
        SlideTheme::DossierDark => (
            Rgba::rgb(12, 15, 19),
            Rgba::rgb(225, 230, 236),
            Rgba::rgb(156, 170, 186),
            Rgba::rgb(92, 106, 124),
        ),
        SlideTheme::RetroWin95 => (
            Rgba::rgb(0, 68, 74),
            Rgba::rgb(16, 16, 18),
            Rgba::rgb(228, 232, 238),
            Rgba::rgb(192, 196, 200),
        ),
        SlideTheme::CountyRedGold => (
            Rgba::rgb(168, 28, 18),
            Rgba::rgb(255, 248, 224),
            Rgba::rgb(255, 214, 72),
            Rgba::rgb(242, 192, 56),
        ),
        SlideTheme::NewsStudio => (
            Rgba::rgb(12, 32, 88),
            Rgba::rgb(246, 248, 255),
            Rgba::rgb(252, 212, 74),
            Rgba::rgb(196, 34, 34),
        ),
        SlideTheme::CableBlue => (
            Rgba::rgb(18, 30, 118),
            Rgba::rgb(245, 248, 255),
            Rgba::rgb(255, 232, 92),
            Rgba::rgb(142, 178, 255),
        ),
        SlideTheme::NightshotGreen => (
            Rgba::rgb(6, 12, 9),
            Rgba::rgb(220, 246, 224),
            Rgba::rgb(138, 228, 162),
            Rgba::rgb(78, 134, 92),
        ),
        SlideTheme::UncannyVoid => (
            Rgba::rgb(3, 3, 4),
            Rgba::rgb(240, 240, 238),
            Rgba::rgb(150, 150, 152),
            Rgba::rgb(72, 72, 76),
        ),
        SlideTheme::SignalBlueBlack => (
            Rgba::rgb(7, 12, 28),
            Rgba::rgb(228, 238, 252),
            Rgba::rgb(148, 186, 238),
            Rgba::rgb(94, 128, 182),
        ),
        SlideTheme::ClinicalReel => (
            Rgba::rgb(214, 206, 186),
            Rgba::rgb(24, 22, 18),
            Rgba::rgb(82, 74, 58),
            Rgba::rgb(68, 60, 48),
        ),
        SlideTheme::PeepholeDark => (
            Rgba::rgb(8, 10, 12),
            Rgba::rgb(232, 236, 242),
            Rgba::rgb(162, 174, 188),
            Rgba::rgb(96, 106, 118),
        ),
        SlideTheme::TemplateCustom => (
            tmpl.palette.bg,
            tmpl.palette.fg,
            tmpl.palette.accent,
            tmpl.palette.border,
        ),
    }
}

fn text_box_basic(
    text: String,
    rect: NormRect,
    font_size: f32,
    line_height: f32,
    color: Rgba,
    font_family: Option<String>,
    bold: bool,
    align: TextAlign,
) -> Layer {
    Layer::TextBox {
        reading_role: None,
        text,
        rect,
        font_size,
        line_height,
        color,
        font_family,
        bold,
        align,
        typewriter: None,
        redact_words: vec![],
        corrupt: None,
        glow_color: None,
        glow_radius: 0,
        shadow_color: None,
        strikethrough: None,
        visible_start: 0.0,
        visible_end: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        highlight_bg: None,
    }
}

fn text_box_outlined(
    text: String,
    rect: NormRect,
    font_size: f32,
    line_height: f32,
    color: Rgba,
    shadow_color: Rgba,
    font_family: Option<String>,
    bold: bool,
    align: TextAlign,
) -> Layer {
    Layer::TextBox {
        reading_role: None,
        text,
        rect,
        font_size,
        line_height,
        color,
        font_family,
        bold,
        align,
        typewriter: None,
        redact_words: vec![],
        corrupt: None,
        glow_color: None,
        glow_radius: 0,
        shadow_color: Some(shadow_color),
        strikethrough: None,
        visible_start: 0.0,
        visible_end: 1.0,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        highlight_bg: None,
    }
}

fn push_double_gold_frame(layers: &mut Vec<Layer>, border: Rgba) {
    layers.push(Layer::SolidRect {
        rect: NormRect::new(0.025, 0.03, 0.95, 0.94),
        color: Rgba::new(0, 0, 0, 0),
        border_color: Some(border),
        border_width: 4.0,
    });
    layers.push(Layer::SolidRect {
        rect: NormRect::new(0.038, 0.048, 0.924, 0.904),
        color: Rgba::new(0, 0, 0, 0),
        border_color: Some(Rgba::rgb(255, 232, 138)),
        border_width: 2.0,
    });
}

fn compile_scene(
    scene: &AnalogScene,
    script: &AnalogTapeScript,
    tmpl: &ChannelTemplate,
    video_spec: &VideoSpec,
    ctx: &CompileContext,
) -> Result<Clip> {
    let clip = match scene {
        AnalogScene::ColorBars {
            id,
            station_id,
            duration_sec,
            tone,
            ..
        } => {
            let mut layers = vec![Layer::ColorBars {
                rect: NormRect::FULL,
            }];
            let label = station_id.clone().unwrap_or_else(|| {
                format!("{}  //  {}", script.meta.organization, script.meta.tape_id)
            });
            layers.push(Layer::SolidRect {
                rect: NormRect::new(0.14, 0.41, 0.72, 0.16),
                color: Rgba::new(8, 8, 12, 225),
                border_color: Some(Rgba::WHITE),
                border_width: 2.0,
            });
            layers.push(text_box_basic(
                label,
                NormRect::new(0.15, 0.45, 0.70, 0.11),
                24.0,
                1.35,
                Rgba::WHITE,
                Some("serif".into()),
                true,
                TextAlign::Center,
            ));

            let mut audio_events = Vec::new();
            match tone {
                BarsTone::Calibration => audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.65,
                    source: AudioSource::Synth {
                        preset: SynthPreset::CalibrationTone,
                        duration_sec: *duration_sec,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                }),
                BarsTone::Eas => audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.72,
                    source: AudioSource::Synth {
                        preset: SynthPreset::EasAttention,
                        duration_sec: *duration_sec,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                }),
                BarsTone::None => {}
            }

            Clip {
                id: id.clone(),
                duration: DurationSpec::Fixed {
                    seconds: *duration_sec,
                },
                layers,
                clip_fx: vec![],
                audio_events,
                mute_beds: true,
                transition_in: None,
                camera: None,
            }
        }

        // === NEW RETRO LOCAL TV COMMERCIAL / NEWS / KIDS BROADCAST SCENE ===
        AnalogScene::TvBroadcast {
            id,
            background_image,
            corrupt_background_image,
            background_video,
            corrupt_background_video,
            trim_start_sec,
            speed,
            video_audio_gain,
            foreground_image,
            corrupt_foreground_image,
            foreground_placement,
            badge,
            headline,
            subline,
            corrupt_at,
            corrupt_headline,
            theme,
            narration,
            duration_sec,
            sub_bass_hit,
            ..
        } => {
            let active_theme = resolve_theme(*theme, tmpl);
            let (bg, fg, accent, border) = theme_palette(active_theme, tmpl);
            let has_corrupt = corrupt_background_image.is_some()
                || corrupt_background_video.is_some()
                || corrupt_foreground_image.is_some()
                || corrupt_headline.is_some();

            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: bg,
                border_color: None,
                border_width: 0.0,
            }];

            if let Some(bg_vid) = background_video {
                let bg_swap = corrupt_background_video.as_ref().map(|_| *corrupt_at);
                layers.push(Layer::Video {
                    path: bg_vid.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.06,
                    zoom_start: 1.0,
                    zoom_end: 1.02,
                    trim_start_sec: *trim_start_sec,
                    speed: *speed,
                    loop_video: true,
                    border_color: None,
                    border_width: 0.0,
                    visible_start: 0.0,
                    visible_end: bg_swap.unwrap_or(1.0),
                });
                if let Some(c_vid) = corrupt_background_video {
                    layers.push(Layer::Video {
                        path: c_vid.clone(),
                        rect: NormRect::FULL,
                        fit: ImageFit::Cover,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.32,
                        zoom_start: 1.02,
                        zoom_end: 1.06,
                        trim_start_sec: 0.0,
                        speed: *speed,
                        loop_video: true,
                        border_color: None,
                        border_width: 0.0,
                        visible_start: *corrupt_at,
                        visible_end: 1.0,
                    });
                }
            } else if let Some(bg_img) = background_image {
                let bg_swap = corrupt_background_image.as_ref().map(|_| *corrupt_at);
                layers.push(Layer::Image {
                    path: bg_img.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.06,
                    zoom_start: 1.0,
                    zoom_end: 1.03,
                    visible_start: 0.0,
                    visible_end: bg_swap.unwrap_or(1.0),
                    clip_rect: None,
                });
                if let Some(c_bg) = corrupt_background_image {
                    layers.push(Layer::Image {
                        path: c_bg.clone(),
                        rect: NormRect::FULL,
                        fit: ImageFit::Cover,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.32,
                        zoom_start: 1.02,
                        zoom_end: 1.07,
                        visible_start: *corrupt_at,
                        visible_end: 1.0,
                        clip_rect: None,
                    });
                }
            }

            if tmpl.frame_style == FrameStyle::DoubleGold
                || active_theme == SlideTheme::CountyRedGold
            {
                push_double_gold_frame(&mut layers, border);
            }

            if let Some(fg_img) = foreground_image {
                let fg_rect = match foreground_placement {
                    ForegroundPlacement::Left => NormRect::new(0.05, 0.16, 0.44, 0.72),
                    ForegroundPlacement::Right => NormRect::new(0.51, 0.16, 0.44, 0.72),
                    ForegroundPlacement::Center => NormRect::new(0.24, 0.14, 0.52, 0.68),
                };
                let fg_swap = corrupt_foreground_image.as_ref().map(|_| *corrupt_at);
                layers.push(Layer::Image {
                    path: fg_img.clone(),
                    rect: fg_rect,
                    fit: ImageFit::Contain,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.04,
                    zoom_start: 1.0,
                    zoom_end: 1.03,
                    visible_start: 0.0,
                    visible_end: fg_swap.unwrap_or(1.0),
                    clip_rect: None,
                });
                if let Some(c_fg) = corrupt_foreground_image {
                    layers.push(Layer::Image {
                        path: c_fg.clone(),
                        rect: fg_rect,
                        fit: ImageFit::Contain,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.35,
                        zoom_start: 1.03,
                        zoom_end: 1.09,
                        visible_start: *corrupt_at,
                        visible_end: 1.0,
                        clip_rect: None,
                    });
                }
            }

            // Classic Local TV Lower-Third Broadcast Banner (news / commercial style)
            if badge.is_some() || headline.is_some() || subline.is_some() {
                let bar_y = if tmpl.bottom_ticker.is_some()
                    || script
                        .tv_overlay
                        .as_ref()
                        .and_then(|o| o.ticker.as_ref())
                        .is_some()
                {
                    0.72
                } else {
                    0.76
                };
                let bar_bg = match active_theme {
                    SlideTheme::CountyRedGold => Rgba::new(146, 20, 14, 224),
                    SlideTheme::NewsStudio | SlideTheme::CableBlue => Rgba::new(10, 32, 98, 228),
                    _ => Rgba::new(14, 18, 30, 220),
                };
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.04, bar_y, 0.92, 0.175),
                    color: bar_bg,
                    border_color: Some(accent),
                    border_width: 2.5,
                });

                let mut text_x = 0.065;
                let mut text_w = 0.87;
                if let Some(b_txt) = badge {
                    let badge_bg = if active_theme == SlideTheme::CountyRedGold {
                        Rgba::rgb(236, 178, 34)
                    } else {
                        Rgba::rgb(198, 26, 26)
                    };
                    let badge_fg = if active_theme == SlideTheme::CountyRedGold {
                        Rgba::rgb(96, 12, 8)
                    } else {
                        Rgba::WHITE
                    };
                    layers.push(Layer::SolidRect {
                        rect: NormRect::new(0.055, bar_y + 0.022, 0.21, 0.13),
                        color: badge_bg,
                        border_color: Some(Rgba::WHITE),
                        border_width: 1.5,
                    });
                    layers.push(text_box_basic(
                        b_txt.clone(),
                        NormRect::new(0.06, bar_y + 0.052, 0.20, 0.08),
                        24.0,
                        1.2,
                        badge_fg,
                        Some("serif".into()),
                        true,
                        TextAlign::Center,
                    ));
                    text_x = 0.285;
                    text_w = 0.65;
                }

                if let Some(hl) = headline {
                    layers.push(Layer::TextBox {
                        reading_role: None,
                        text: hl.clone(),
                        rect: NormRect::new(text_x, bar_y + 0.022, text_w, 0.075),
                        font_size: 30.0,
                        line_height: 1.25,
                        color: if active_theme == SlideTheme::CountyRedGold {
                            accent
                        } else {
                            fg
                        },
                        font_family: Some("serif".into()),
                        bold: true,
                        align: TextAlign::Left,
                        typewriter: None,
                        redact_words: vec![],
                        corrupt: corrupt_headline.as_ref().map(|ch| TextCorruption {
                            at: *corrupt_at,
                            replacement_text: ch.clone(),
                            color: Rgba::rgb(255, 42, 42),
                            strike_original: false,
                        }),
                        glow_color: None,
                        glow_radius: 0,
                        shadow_color: Some(Rgba::new(0, 0, 0, 225)),
                        strikethrough: None,
                        visible_start: 0.0,
                        visible_end: 1.0,
                        clip_rect: None,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        highlight_bg: None,
                    });
                }

                if let Some(sub) = subline {
                    layers.push(text_box_outlined(
                        sub.clone(),
                        NormRect::new(text_x, bar_y + 0.102, text_w, 0.06),
                        22.0,
                        1.2,
                        fg,
                        Rgba::new(0, 0, 0, 210),
                        Some("serif".into()),
                        false,
                        TextAlign::Left,
                    ));
                }
            }

            let mut clip_fx = Vec::new();
            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.0,
                gain: 0.36,
                source: AudioSource::Synth {
                    preset: SynthPreset::ChannelSwitch,
                    duration_sec: 0.22,
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];

            if *sub_bass_hit || has_corrupt {
                audio_events.push(AudioEvent {
                    offset_sec: 0.15,
                    gain: 0.78,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.2,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            let mut voice_fx = AudioClipFx {
                broadcast_filter: script.voice.broadcast_filter,
                ..Default::default()
            };

            if has_corrupt {
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: (*corrupt_at - 0.03).max(0.0),
                    end: (*corrupt_at + 0.14).min(1.0),
                    intensity: 0.72,
                    invert_flash: true,
                });
                clip_fx.push(EffectConfig::Shake {
                    amplitude: 4.5,
                    start: *corrupt_at,
                    end: 1.0,
                });
                voice_fx.stutter_end = 2;
            }

            if let (Some(bg_vid), Some(gain)) = (background_video, video_audio_gain) {
                if *gain > 0.001 {
                    audio_events.push(AudioEvent {
                        offset_sec: 0.0,
                        gain: *gain,
                        source: AudioSource::File {
                            path: bg_vid.clone(),
                            trim_start_sec: *trim_start_sec,
                            max_duration_sec: *duration_sec,
                            optional_stream: true,
                        },
                        fx: AudioClipFx {
                            broadcast_filter: script.voice.broadcast_filter,
                            ..Default::default()
                        },
                        allow_tail_bleed: false,
                        duck_under_speech: None,
                    });
                }
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.5,
                &script.voice,
                voice_fx,
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::StaticFlash),
                camera: None,
            }
        }

        // === NEW 1990s CABLE TV / 点播台 PROGRAM SCHEDULE SCREEN ===
        AnalogScene::CableSchedule {
            id,
            channel_header,
            clock_label,
            rows,
            corrupt_row_index,
            corrupt_at,
            corrupt_row_text,
            hotline_footer,
            narration,
            duration_sec,
            ..
        } => {
            let (bg, fg, accent, border) = theme_palette(SlideTheme::CableBlue, tmpl);
            let has_top_bug = tmpl.station_bug.is_some()
                || script
                    .tv_overlay
                    .as_ref()
                    .and_then(|o| o.station_name.as_ref())
                    .is_some();
            let header_y = if has_top_bug { 0.21 } else { 0.11 };
            let mut layers = vec![
                Layer::SolidRect {
                    rect: NormRect::FULL,
                    color: bg,
                    border_color: None,
                    border_width: 0.0,
                },
                // Top EPG header bar
                Layer::SolidRect {
                    rect: NormRect::new(0.05, header_y, 0.90, 0.09),
                    color: Rgba::rgb(10, 18, 78),
                    border_color: Some(border),
                    border_width: 2.5,
                },
                text_box_outlined(
                    channel_header.clone(),
                    NormRect::new(0.075, header_y + 0.02, 0.62, 0.055),
                    26.0,
                    1.2,
                    accent,
                    Rgba::new(0, 0, 0, 220),
                    Some("serif".into()),
                    true,
                    TextAlign::Left,
                ),
            ];

            if let Some(clk) = clock_label {
                layers.push(text_box_outlined(
                    clk.clone(),
                    NormRect::new(0.68, header_y + 0.026, 0.245, 0.05),
                    22.0,
                    1.2,
                    fg,
                    Rgba::new(0, 0, 0, 220),
                    Some("monospace".into()),
                    true,
                    TextAlign::Right,
                ));
            }

            let max_rows = rows.len().min(5);
            let start_y = header_y + 0.115;
            let row_h = 0.090;

            for (i, row) in rows.iter().take(max_rows).enumerate() {
                let ry = start_y + i as f32 * (row_h + 0.012);
                let is_corrupt_target = *corrupt_row_index == Some(i);
                let row_bg = if row.highlight {
                    Rgba::rgb(32, 56, 168)
                } else {
                    Rgba::rgb(12, 22, 92)
                };

                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.05, ry, 0.90, row_h),
                    color: row_bg,
                    border_color: Some(if row.highlight { accent } else { border }),
                    border_width: if row.highlight { 2.0 } else { 1.2 },
                });

                layers.push(text_box_outlined(
                    row.time.clone(),
                    NormRect::new(0.072, ry + 0.022, 0.16, 0.055),
                    24.0,
                    1.2,
                    accent,
                    Rgba::new(0, 0, 0, 210),
                    Some("monospace".into()),
                    true,
                    TextAlign::Left,
                ));

                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: row.title.clone(),
                    rect: NormRect::new(0.24, ry + 0.022, 0.50, 0.055),
                    font_size: 25.0,
                    line_height: 1.2,
                    color: fg,
                    font_family: Some("serif".into()),
                    bold: row.highlight,
                    align: TextAlign::Left,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: if is_corrupt_target {
                        Some(TextCorruption {
                            at: *corrupt_at,
                            replacement_text: corrupt_row_text
                                .clone()
                                .unwrap_or_else(|| "【未登记信号：请勿换台，看着屏幕】".into()),
                            color: Rgba::rgb(255, 48, 48),
                            strike_original: false,
                        })
                    } else {
                        None
                    },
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

                if let Some(tag) = &row.tag {
                    layers.push(text_box_outlined(
                        tag.clone(),
                        NormRect::new(0.75, ry + 0.024, 0.18, 0.05),
                        20.0,
                        1.2,
                        if row.highlight { accent } else { border },
                        Rgba::new(0, 0, 0, 200),
                        Some("monospace".into()),
                        true,
                        TextAlign::Right,
                    ));
                }
            }

            if let Some(hotline) = hotline_footer {
                layers.push(text_box_outlined(
                    hotline.clone(),
                    NormRect::new(0.06, 0.855, 0.88, 0.055),
                    21.0,
                    1.2,
                    accent,
                    Rgba::new(0, 0, 0, 220),
                    Some("serif".into()),
                    false,
                    TextAlign::Center,
                ));
            }

            let mut clip_fx = Vec::new();
            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.0,
                gain: 0.5,
                source: AudioSource::Synth {
                    preset: SynthPreset::SlideClick,
                    duration_sec: 0.15,
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];
            if corrupt_row_index.is_some() {
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: (*corrupt_at - 0.03).max(0.0),
                    end: (*corrupt_at + 0.14).min(1.0),
                    intensity: 0.68,
                    invert_flash: true,
                });
                audio_events.push(AudioEvent {
                    offset_sec: 0.1,
                    gain: 0.72,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.1,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.5,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::StaticFlash),
                camera: None,
            }
        }

        AnalogScene::TitleCard {
            id,
            heading,
            subheading,
            warning_footer,
            logo,
            background_image,
            theme,
            narration,
            duration_sec,
            ..
        } => {
            let active_theme = resolve_theme(*theme, tmpl);
            let (bg, fg, accent, border) = theme_palette(active_theme, tmpl);
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: bg,
                border_color: None,
                border_width: 0.0,
            }];

            if let Some(bg_img) = background_image {
                layers.push(Layer::Image {
                    path: bg_img.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: if active_theme == SlideTheme::CountyRedGold {
                        0.55
                    } else if active_theme == SlideTheme::NoirMinimal {
                        0.26
                    } else {
                        0.24
                    },
                    opacity_end: None,
                    grayscale: active_theme != SlideTheme::CountyRedGold,
                    contrast: 1.2,
                    zoom_start: 1.0,
                    zoom_end: 1.04,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }

            if active_theme == SlideTheme::NoirMinimal {
                if let Some(logo_path) = logo {
                    layers.push(Layer::Image {
                        path: logo_path.clone(),
                        rect: NormRect::new(0.41, 0.16, 0.18, 0.22),
                        fit: ImageFit::Contain,
                        opacity: 0.92,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.0,
                        zoom_start: 1.0,
                        zoom_end: 1.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                        clip_rect: None,
                    });
                }
                let hy = if logo.is_some() { 0.43 } else { 0.37 };
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: heading.clone(),
                    rect: NormRect::new(0.08, hy, 0.84, 0.20),
                    font_size: 62.0,
                    line_height: 1.3,
                    color: Rgba::rgb(246, 244, 240),
                    font_family: Some("serif".into()),
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: Some(Rgba::new(220, 220, 220, 90)),
                    glow_radius: 6,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                if let Some(sub) = subheading {
                    layers.push(text_box_basic(
                        sub.clone(),
                        NormRect::new(0.14, hy + 0.18, 0.72, 0.10),
                        24.0,
                        1.4,
                        accent,
                        Some("serif".into()),
                        false,
                        TextAlign::Center,
                    ));
                }
                if let Some(foot) = warning_footer {
                    layers.push(text_box_basic(
                        foot.clone(),
                        NormRect::new(0.14, 0.82, 0.72, 0.08),
                        19.0,
                        1.35,
                        Rgba::rgb(112, 110, 108),
                        Some("serif".into()),
                        false,
                        TextAlign::Center,
                    ));
                }
            } else if active_theme == SlideTheme::RetroWin95 {
                draw_win95_window_layers(
                    &mut layers,
                    NormRect::new(0.12, 0.14, 0.76, 0.72),
                    &format!("{} - {}", script.meta.organization, script.meta.tape_id),
                );
                layers.push(text_box_basic(
                    heading.clone(),
                    NormRect::new(0.16, 0.34, 0.68, 0.18),
                    40.0,
                    1.35,
                    Rgba::rgb(14, 14, 18),
                    Some("serif".into()),
                    true,
                    TextAlign::Center,
                ));
                if let Some(sub) = subheading {
                    layers.push(text_box_basic(
                        sub.clone(),
                        NormRect::new(0.18, 0.54, 0.64, 0.12),
                        24.0,
                        1.4,
                        Rgba::rgb(52, 56, 66),
                        Some("serif".into()),
                        false,
                        TextAlign::Center,
                    ));
                }
                if let Some(foot) = warning_footer {
                    layers.push(text_box_basic(
                        foot.clone(),
                        NormRect::new(0.18, 0.71, 0.64, 0.09),
                        19.0,
                        1.3,
                        Rgba::BLOOD_RED,
                        Some("monospace".into()),
                        true,
                        TextAlign::Center,
                    ));
                }
            } else {
                if active_theme == SlideTheme::EasRed {
                    layers.push(Layer::SolidRect {
                        rect: NormRect::new(0.0, 0.0, 1.0, 0.075),
                        color: Rgba::rgb(186, 22, 22),
                        border_color: None,
                        border_width: 0.0,
                    });
                    layers.push(text_box_basic(
                        "EMERGENCY ALERT SYSTEM  //  紧急广播通告".into(),
                        NormRect::new(0.05, 0.015, 0.90, 0.05),
                        23.0,
                        1.2,
                        Rgba::WHITE,
                        Some("monospace".into()),
                        true,
                        TextAlign::Center,
                    ));
                } else if active_theme == SlideTheme::DossierDark {
                    layers.push(Layer::SolidRect {
                        rect: NormRect::new(0.06, 0.08, 0.18, 0.06),
                        color: Rgba::rgb(145, 20, 20),
                        border_color: Some(Rgba::rgb(235, 90, 90)),
                        border_width: 2.0,
                    });
                    layers.push(text_box_basic(
                        "TOP SECRET / 绝密".into(),
                        NormRect::new(0.065, 0.092, 0.17, 0.045),
                        18.0,
                        1.1,
                        Rgba::WHITE,
                        Some("monospace".into()),
                        true,
                        TextAlign::Center,
                    ));
                } else if active_theme == SlideTheme::CountyRedGold
                    || tmpl.frame_style == FrameStyle::DoubleGold
                {
                    push_double_gold_frame(&mut layers, border);
                }

                if active_theme != SlideTheme::CountyRedGold {
                    layers.push(Layer::SolidRect {
                        rect: NormRect::new(0.06, 0.095, 0.88, 0.82),
                        color: Rgba::new(bg.r, bg.g, bg.b, 0),
                        border_color: Some(border),
                        border_width: 3.0,
                    });
                }

                let use_shadow = matches!(
                    active_theme,
                    SlideTheme::CountyRedGold | SlideTheme::NewsStudio | SlideTheme::CableBlue
                );
                let shadow = if use_shadow {
                    Some(Rgba::new(0, 0, 0, 225))
                } else {
                    None
                };

                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: format!(
                        "{}  ·  {}  ·  {}",
                        script.meta.organization, script.meta.year, script.meta.tape_id
                    ),
                    rect: NormRect::new(0.10, 0.155, 0.80, 0.07),
                    font_size: 22.0,
                    line_height: 1.3,
                    color: accent,
                    font_family: Some("serif".into()),
                    bold: use_shadow,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: shadow,
                    strikethrough: None,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.18, 0.23, 0.64, 0.004),
                    color: border,
                    border_color: None,
                    border_width: 0.0,
                });

                let has_logo = logo.is_some();
                if let Some(logo_path) = logo {
                    layers.push(Layer::Image {
                        path: logo_path.clone(),
                        rect: NormRect::new(0.39, 0.25, 0.22, 0.19),
                        fit: ImageFit::Contain,
                        opacity: 0.95,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.0,
                        zoom_start: 1.0,
                        zoom_end: 1.0,
                        visible_start: 0.0,
                        visible_end: 1.0,
                        clip_rect: None,
                    });
                }

                let heading_y = if has_logo { 0.46 } else { 0.34 };
                let sub_y = if has_logo { 0.62 } else { 0.56 };

                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: heading.clone(),
                    rect: NormRect::new(0.10, heading_y, 0.80, 0.20),
                    font_size: if has_logo { 44.0 } else { 50.0 },
                    line_height: 1.35,
                    color: if active_theme == SlideTheme::CountyRedGold {
                        accent
                    } else {
                        fg
                    },
                    font_family: Some("serif".into()),
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: shadow,
                    strikethrough: None,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });

                if let Some(sub) = subheading {
                    layers.push(Layer::TextBox {
                        reading_role: Some(vstruc_core::ReadingRole::Subtitle),
                        text: sub.clone(),
                        rect: NormRect::new(0.12, sub_y, 0.76, 0.12),
                        font_size: 26.0,
                        line_height: 1.4,
                        color: fg,
                        font_family: Some("serif".into()),
                        bold: use_shadow,
                        align: TextAlign::Center,
                        typewriter: None,
                        redact_words: vec![],
                        corrupt: None,
                        glow_color: None,
                        glow_radius: 0,
                        shadow_color: shadow,
                        strikethrough: None,
                        visible_start: 0.0,
                        visible_end: 1.0,
                        clip_rect: None,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        highlight_bg: None,
                    });
                }

                if let Some(foot) = warning_footer {
                    layers.push(Layer::TextBox {
                        reading_role: None,
                        text: foot.clone(),
                        rect: NormRect::new(0.10, 0.775, 0.80, 0.09),
                        font_size: 20.0,
                        line_height: 1.35,
                        color: fg,
                        font_family: Some("serif".into()),
                        bold: false,
                        align: TextAlign::Center,
                        typewriter: None,
                        redact_words: vec![],
                        corrupt: None,
                        glow_color: None,
                        glow_radius: 0,
                        shadow_color: shadow,
                        strikethrough: None,
                        visible_start: 0.0,
                        visible_end: 1.0,
                        clip_rect: None,
                        scroll_y_start: 0.0,
                        scroll_y_end: 0.0,
                        highlight_bg: None,
                    });
                }
            }

            let mut audio_events = Vec::new();
            if active_theme == SlideTheme::EasRed {
                audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.45,
                    source: AudioSource::Synth {
                        preset: SynthPreset::EasAttention,
                        duration_sec: 0.9,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            } else if active_theme != SlideTheme::NoirMinimal {
                audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.55,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SlideClick,
                        duration_sec: 0.18,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                3.8,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx: vec![],
                audio_events,
                mute_beds: false,
                transition_in: if active_theme == SlideTheme::NoirMinimal {
                    Some(Transition::BlackDip)
                } else {
                    Some(Transition::StaticFlash)
                },
                camera: None,
            }
        }

        AnalogScene::RuleSlide {
            id,
            rule_number,
            heading,
            body,
            footer_note,
            illustration,
            theme,
            typewriter,
            redact_words,
            narration,
            corrupt,
            duration_sec,
            sfx_click,
            sub_bass_hit,
            ..
        } => {
            let active_theme = resolve_theme(*theme, tmpl);
            let (bg, fg, accent, border) = theme_palette(active_theme, tmpl);
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: bg,
                border_color: None,
                border_width: 0.0,
            }];

            if let Some(ill) = illustration {
                if ill.placement == IllustrationPlacement::Background {
                    let swap_at = corrupt
                        .as_ref()
                        .filter(|c| c.replacement_image.is_some())
                        .map(|c| c.at);
                    layers.push(Layer::Image {
                        path: ill.path.clone(),
                        rect: NormRect::FULL,
                        fit: ImageFit::Cover,
                        opacity: ill.opacity.min(0.28),
                        opacity_end: None,
                        grayscale: ill.grayscale,
                        contrast: ill.contrast,
                        zoom_start: ill.zoom_start,
                        zoom_end: ill.zoom_end,
                        visible_start: 0.0,
                        visible_end: swap_at.unwrap_or(1.0),
                        clip_rect: None,
                    });
                    if let (Some(at), Some(rep)) = (
                        swap_at,
                        corrupt.as_ref().and_then(|c| c.replacement_image.as_ref()),
                    ) {
                        layers.push(Layer::Image {
                            path: rep.clone(),
                            rect: NormRect::FULL,
                            fit: ImageFit::Cover,
                            opacity: 0.36,
                            opacity_end: None,
                            grayscale: false,
                            contrast: 1.4,
                            zoom_start: 1.04,
                            zoom_end: 1.12,
                            visible_start: at,
                            visible_end: 1.0,
                            clip_rect: None,
                        });
                    }
                }
            }

            if active_theme == SlideTheme::RetroWin95 {
                draw_win95_window_layers(
                    &mut layers,
                    NormRect::new(0.06, 0.08, 0.88, 0.82),
                    &format!(
                        "{}.txt - 记事本 ({})",
                        rule_number,
                        heading.as_deref().unwrap_or(&script.meta.title)
                    ),
                );
            } else {
                if active_theme == SlideTheme::CountyRedGold
                    || tmpl.frame_style == FrameStyle::DoubleGold
                {
                    push_double_gold_frame(&mut layers, border);
                }
                if active_theme == SlideTheme::EasRed {
                    layers.push(Layer::SolidRect {
                        rect: NormRect::new(0.0, 0.0, 1.0, 0.055),
                        color: Rgba::rgb(176, 22, 22),
                        border_color: None,
                        border_width: 0.0,
                    });
                }
                // Shift top box down slightly if TV station bug is present
                let header_y = if tmpl.station_bug.is_some()
                    || script
                        .tv_overlay
                        .as_ref()
                        .and_then(|o| o.station_name.as_ref())
                        .is_some()
                {
                    0.125
                } else {
                    0.075
                };
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.06, header_y, 0.88, 0.085),
                    color: Rgba::new(0, 0, 0, 65),
                    border_color: Some(border),
                    border_width: 2.0,
                });
                layers.push(text_box_basic(
                    format!(
                        "{}   |   {}",
                        rule_number,
                        heading.as_deref().unwrap_or(&script.meta.title)
                    ),
                    NormRect::new(0.085, header_y + 0.02, 0.83, 0.055),
                    25.0,
                    1.25,
                    accent,
                    Some("serif".into()),
                    true,
                    TextAlign::Left,
                ));
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.06, header_y + 0.115, 0.88, 0.58),
                    color: Rgba::new(0, 0, 0, 38),
                    border_color: Some(border),
                    border_width: 2.0,
                });
            }

            let top_content_y = if tmpl.station_bug.is_some()
                || script
                    .tv_overlay
                    .as_ref()
                    .and_then(|o| o.station_name.as_ref())
                    .is_some()
            {
                0.285
            } else {
                0.255
            };

            let (text_rect, text_font_size, side_ill_rect) = match illustration {
                Some(ill) if ill.placement == IllustrationPlacement::Right => (
                    NormRect::new(0.09, top_content_y, 0.48, 0.50),
                    31.0,
                    Some(NormRect::new(0.60, top_content_y - 0.015, 0.31, 0.52)),
                ),
                Some(ill) if ill.placement == IllustrationPlacement::Left => (
                    NormRect::new(0.43, top_content_y, 0.48, 0.50),
                    31.0,
                    Some(NormRect::new(0.09, top_content_y - 0.015, 0.31, 0.52)),
                ),
                _ => (
                    NormRect::new(0.10, top_content_y + 0.01, 0.80, 0.48),
                    35.0,
                    None,
                ),
            };

            if let (Some(ill), Some(ill_rect)) = (illustration, side_ill_rect) {
                layers.push(Layer::SolidRect {
                    rect: ill_rect,
                    color: Rgba::new(0, 0, 0, 48),
                    border_color: Some(border),
                    border_width: 1.5,
                });
                let inner = NormRect::new(
                    ill_rect.x + 0.012,
                    ill_rect.y + 0.016,
                    ill_rect.w - 0.024,
                    ill_rect.h - 0.032,
                );
                let swap_at = corrupt
                    .as_ref()
                    .filter(|c| c.replacement_image.is_some())
                    .map(|c| c.at);
                layers.push(Layer::Image {
                    path: ill.path.clone(),
                    rect: inner,
                    fit: ill.fit,
                    opacity: ill.opacity,
                    opacity_end: None,
                    grayscale: ill.grayscale,
                    contrast: ill.contrast,
                    zoom_start: ill.zoom_start,
                    zoom_end: ill.zoom_end,
                    visible_start: 0.0,
                    visible_end: swap_at.unwrap_or(1.0),
                    clip_rect: None,
                });
                if let (Some(at), Some(rep)) = (
                    swap_at,
                    corrupt.as_ref().and_then(|c| c.replacement_image.as_ref()),
                ) {
                    layers.push(Layer::Image {
                        path: rep.clone(),
                        rect: inner,
                        fit: ill.fit,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: false,
                        contrast: (ill.contrast * 1.25).min(2.2),
                        zoom_start: 1.02,
                        zoom_end: 1.10,
                        visible_start: at,
                        visible_end: 1.0,
                        clip_rect: None,
                    });
                }
            }

            layers.push(Layer::TextBox {
                reading_role: None,
                text: body.clone(),
                rect: text_rect,
                font_size: text_font_size,
                line_height: 1.48,
                color: fg,
                font_family: Some("serif".into()),
                bold: false,
                align: TextAlign::Left,
                typewriter: if *typewriter {
                    Some(TypewriterSpec {
                        start: 0.03,
                        end: 0.56,
                        show_cursor: true,
                    })
                } else {
                    None
                },
                redact_words: redact_words.clone(),
                corrupt: corrupt.as_ref().map(|c| TextCorruption {
                    at: c.at,
                    replacement_text: c.replacement_text.clone(),
                    color: Rgba::BLOOD_RED,
                    strike_original: c.strike_original,
                }),
                glow_color: None,
                glow_radius: 0,
                shadow_color: if active_theme == SlideTheme::CountyRedGold {
                    Some(Rgba::new(0, 0, 0, 200))
                } else {
                    None
                },
                strikethrough: None,
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });

            if active_theme != SlideTheme::RetroWin95 && tmpl.bottom_ticker.is_none() {
                let footer = footer_note.clone().unwrap_or_else(|| {
                    format!("{}  ·  {}", script.meta.tape_id, script.meta.date_label)
                });
                layers.push(text_box_basic(
                    footer,
                    NormRect::new(0.06, 0.855, 0.88, 0.06),
                    20.0,
                    1.25,
                    accent,
                    Some("monospace".into()),
                    false,
                    TextAlign::Right,
                ));
            }

            let mut clip_fx = Vec::new();
            let mut audio_events = Vec::new();

            if *sfx_click {
                audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.6,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SlideClick,
                        duration_sec: 0.16,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }
            if *sub_bass_hit {
                audio_events.push(AudioEvent {
                    offset_sec: 0.12,
                    gain: 0.85,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.2,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            let mut voice_fx = AudioClipFx {
                broadcast_filter: script.voice.broadcast_filter,
                ..Default::default()
            };

            if let Some(c) = corrupt {
                if c.glitch_fx {
                    clip_fx.push(EffectConfig::GlitchBurst {
                        start: (c.at - 0.03).max(0.0),
                        end: (c.at + 0.16).min(1.0),
                        intensity: 0.78,
                        invert_flash: true,
                    });
                    clip_fx.push(EffectConfig::Shake {
                        amplitude: 5.0,
                        start: c.at,
                        end: 1.0,
                    });
                }
                voice_fx.stutter_end = c.stutter_audio;
                audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.55,
                    source: AudioSource::Synth {
                        preset: SynthPreset::StaticBurst,
                        duration_sec: 0.22,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.2,
                &script.voice,
                voice_fx,
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        AnalogScene::SketchCard {
            id,
            series_label,
            section_label,
            image,
            corrupt_image,
            corrupt_at,
            caption,
            strike_caption,
            caption_color,
            zoom_start,
            zoom_end,
            narration,
            duration_sec,
            sub_bass_hit,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(7, 7, 8),
                border_color: None,
                border_width: 0.0,
            }];

            if let Some(series) = series_label.as_deref().or(Some(script.meta.title.as_str())) {
                layers.push(text_box_basic(
                    series.to_string(),
                    NormRect::new(0.055, 0.055, 0.45, 0.045),
                    17.0,
                    1.2,
                    Rgba::rgb(104, 102, 100),
                    Some("serif".into()),
                    false,
                    TextAlign::Left,
                ));
            }
            if let Some(sec) = section_label {
                layers.push(text_box_basic(
                    sec.clone(),
                    NormRect::new(0.055, 0.095, 0.45, 0.065),
                    24.0,
                    1.25,
                    Rgba::rgb(198, 196, 192),
                    Some("serif".into()),
                    false,
                    TextAlign::Left,
                ));
            }

            let center_rect = NormRect::new(0.18, 0.14, 0.64, 0.58);
            let swap_at = corrupt_image.as_ref().map(|_| *corrupt_at);
            layers.push(Layer::Image {
                path: image.clone(),
                rect: center_rect,
                fit: ImageFit::Contain,
                opacity: 1.0,
                opacity_end: None,
                grayscale: false,
                contrast: 1.0,
                zoom_start: *zoom_start,
                zoom_end: *zoom_end,
                visible_start: 0.0,
                visible_end: swap_at.unwrap_or(1.0),
                clip_rect: None,
            });
            if let Some(c_img) = corrupt_image {
                layers.push(Layer::Image {
                    path: c_img.clone(),
                    rect: center_rect,
                    fit: ImageFit::Contain,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.15,
                    zoom_start: *zoom_start + 0.01,
                    zoom_end: *zoom_end + 0.03,
                    visible_start: *corrupt_at,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }

            let cap_color = caption_color.unwrap_or_else(|| {
                if *strike_caption {
                    Rgba::rgb(214, 178, 178)
                } else {
                    Rgba::rgb(228, 226, 222)
                }
            });
            layers.push(Layer::TextBox {
                reading_role: Some(vstruc_core::ReadingRole::Subtitle),
                text: caption.clone(),
                rect: NormRect::new(0.10, 0.785, 0.80, 0.14),
                font_size: 29.0,
                line_height: 1.45,
                color: cap_color,
                font_family: Some("serif".into()),
                bold: false,
                align: TextAlign::Center,
                typewriter: None,
                redact_words: vec![],
                corrupt: None,
                glow_color: if *strike_caption {
                    Some(Rgba::new(205, 32, 32, 110))
                } else {
                    None
                },
                glow_radius: if *strike_caption { 5 } else { 0 },
                shadow_color: None,
                strikethrough: if *strike_caption {
                    Some(Rgba::rgb(220, 32, 32))
                } else {
                    None
                },
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });

            let mut clip_fx = Vec::new();
            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.05,
                gain: 0.24,
                source: AudioSource::Synth {
                    preset: SynthPreset::ChalkWrite,
                    duration_sec: 0.55,
                },
                fx: AudioClipFx {
                    reverb: 0.22,
                    ..Default::default()
                },
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];
            if *sub_bass_hit || corrupt_image.is_some() {
                audio_events.push(AudioEvent {
                    offset_sec: 0.1,
                    gain: 0.75,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.1,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }
            if corrupt_image.is_some() {
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: (*corrupt_at - 0.02).max(0.0),
                    end: (*corrupt_at + 0.09).min(1.0),
                    intensity: 0.55,
                    invert_flash: false,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.0,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        AnalogScene::WaveformCard {
            id,
            series_label,
            section_label,
            caption,
            strike_caption,
            wave_color,
            strands,
            narration,
            duration_sec,
            sub_bass_hit,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(7, 7, 8),
                border_color: None,
                border_width: 0.0,
            }];

            if let Some(series) = series_label.as_deref().or(Some(script.meta.title.as_str())) {
                layers.push(text_box_basic(
                    series.to_string(),
                    NormRect::new(0.055, 0.055, 0.45, 0.045),
                    17.0,
                    1.2,
                    Rgba::rgb(104, 102, 100),
                    Some("serif".into()),
                    false,
                    TextAlign::Left,
                ));
            }
            if let Some(sec) = section_label {
                layers.push(text_box_basic(
                    sec.clone(),
                    NormRect::new(0.055, 0.095, 0.45, 0.065),
                    24.0,
                    1.25,
                    Rgba::rgb(198, 196, 192),
                    Some("serif".into()),
                    false,
                    TextAlign::Left,
                ));
            }

            layers.push(Layer::Waveform {
                rect: NormRect::new(0.16, 0.34, 0.68, 0.26),
                color: *wave_color,
                glow_color: Some(*wave_color),
                strands: *strands,
                amplitude: 0.34,
                frequency: 2.3,
            });

            layers.push(Layer::TextBox {
                reading_role: Some(vstruc_core::ReadingRole::Subtitle),
                text: caption.clone(),
                rect: NormRect::new(0.10, 0.785, 0.80, 0.14),
                font_size: 29.0,
                line_height: 1.45,
                color: if *strike_caption {
                    Rgba::rgb(218, 178, 178)
                } else {
                    Rgba::rgb(228, 226, 222)
                },
                font_family: Some("serif".into()),
                bold: false,
                align: TextAlign::Center,
                typewriter: None,
                redact_words: vec![],
                corrupt: None,
                glow_color: if *strike_caption {
                    Some(Rgba::new(220, 32, 32, 120))
                } else {
                    None
                },
                glow_radius: if *strike_caption { 5 } else { 0 },
                shadow_color: None,
                strikethrough: if *strike_caption {
                    Some(Rgba::rgb(225, 32, 32))
                } else {
                    None
                },
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });

            let mut audio_events = Vec::new();
            if *sub_bass_hit {
                audio_events.push(AudioEvent {
                    offset_sec: 0.05,
                    gain: 0.8,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.2,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.2,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    pitch_scale: if *strike_caption { Some(0.90) } else { None },
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx: vec![],
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        AnalogScene::ChapterCard {
            id,
            title,
            subtitle,
            watermark_text,
            watermark_image,
            narration,
            duration_sec,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(7, 7, 8),
                border_color: None,
                border_width: 0.0,
            }];

            if let Some(wm_img) = watermark_image {
                layers.push(Layer::Image {
                    path: wm_img.clone(),
                    rect: NormRect::new(0.24, 0.10, 0.52, 0.80),
                    fit: ImageFit::Contain,
                    opacity: 0.14,
                    opacity_end: Some(0.22),
                    grayscale: false,
                    contrast: 1.2,
                    zoom_start: 1.0,
                    zoom_end: 1.05,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }

            if let Some(wm) = watermark_text {
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: wm.clone(),
                    rect: NormRect::new(0.10, 0.08, 0.80, 0.84),
                    font_size: 290.0,
                    line_height: 1.05,
                    color: Rgba::new(115, 16, 16, 48),
                    font_family: Some("serif".into()),
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: Some(Rgba::new(140, 12, 12, 55)),
                    glow_radius: 14,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
            }

            layers.push(text_box_basic(
                title.clone(),
                NormRect::new(0.08, 0.40, 0.84, 0.14),
                40.0,
                1.3,
                Rgba::rgb(240, 238, 234),
                Some("serif".into()),
                true,
                TextAlign::Center,
            ));

            if let Some(sub) = subtitle {
                layers.push(text_box_basic(
                    sub.clone(),
                    NormRect::new(0.12, 0.54, 0.76, 0.10),
                    22.0,
                    1.35,
                    Rgba::rgb(142, 138, 136),
                    Some("serif".into()),
                    false,
                    TextAlign::Center,
                ));
            }

            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.0,
                gain: 0.65,
                source: AudioSource::Synth {
                    preset: SynthPreset::SubBassHit,
                    duration_sec: 1.0,
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                3.6,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx: vec![],
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        AnalogScene::MarqueeCrawl {
            id,
            text,
            speed_px_per_sec,
            narration,
            pitch_scale,
            duration_sec,
            ..
        } => {
            let layers = vec![
                Layer::SolidRect {
                    rect: NormRect::FULL,
                    color: Rgba::rgb(18, 6, 7),
                    border_color: None,
                    border_width: 0.0,
                },
                Layer::MarqueeText {
                    text: text.clone(),
                    y: 0.50,
                    font_size: 54.0,
                    color: Rgba::rgb(238, 56, 56),
                    font_family: Some("serif".into()),
                    bold: true,
                    glow_color: Some(Rgba::rgb(230, 24, 24)),
                    glow_radius: 11,
                    speed_px_per_sec: *speed_px_per_sec,
                },
            ];

            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.0,
                gain: 0.42,
                source: AudioSource::Synth {
                    preset: SynthPreset::TapeScreech,
                    duration_sec: 0.35,
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.2,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: true,
                    pitch_scale: Some(*pitch_scale),
                    stutter_end: 2,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx: vec![EffectConfig::Shake {
                    amplitude: 2.0,
                    start: 0.0,
                    end: 1.0,
                }],
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        AnalogScene::EndingCredits {
            id,
            headline,
            credits,
            narration,
            duration_sec,
            audio,
        } => {
            let mut layers = vec![
                Layer::SolidRect {
                    rect: NormRect::FULL,
                    color: Rgba::rgb(6, 6, 7),
                    border_color: None,
                    border_width: 0.0,
                },
                Layer::TextBox {
                    reading_role: None,
                    text: headline.clone(),
                    rect: NormRect::new(0.08, 0.34, 0.84, 0.16),
                    font_size: 50.0,
                    line_height: 1.3,
                    color: Rgba::rgb(240, 62, 62),
                    font_family: Some("serif".into()),
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: Some(Rgba::rgb(225, 24, 24)),
                    glow_radius: 11,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                },
            ];

            if let Some(cred) = credits {
                layers.push(text_box_basic(
                    cred.clone(),
                    NormRect::new(0.14, 0.59, 0.72, 0.24),
                    20.0,
                    1.55,
                    Rgba::rgb(122, 120, 118),
                    Some("serif".into()),
                    false,
                    TextAlign::Center,
                ));
            }

            let mut audio_events = Vec::new();
            if audio.is_empty() {
                audio_events.push(AudioEvent {
                    offset_sec: 0.08,
                    gain: 0.30,
                    source: AudioSource::Synth {
                        preset: SynthPreset::BellToll,
                        duration_sec: (*duration_sec * 0.85).clamp(1.5, 4.0),
                    },
                    fx: AudioClipFx {
                        reverb: 0.48,
                        ..Default::default()
                    },
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }
            let duration = if let Some(text) = narration.as_deref() {
                build_narration_and_duration(
                    Some(text),
                    Some(*duration_sec),
                    *duration_sec,
                    &script.voice,
                    AudioClipFx {
                        broadcast_filter: true,
                        pitch_scale: Some(0.90),
                        ..Default::default()
                    },
                    &mut audio_events,
                )
            } else {
                DurationSpec::Fixed {
                    seconds: *duration_sec,
                }
            };

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx: vec![],
                audio_events,
                mute_beds: true,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        AnalogScene::OsDialog {
            id,
            window_title,
            body,
            button_label,
            icon_image,
            corrupt_cascade,
            corrupt_text,
            narration,
            duration_sec,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(0, 68, 74),
                border_color: None,
                border_width: 0.0,
            }];

            let main_rect = NormRect::new(0.16, 0.22, 0.68, 0.48);
            draw_win95_window_layers(&mut layers, main_rect, window_title);

            if let Some(icon) = icon_image {
                layers.push(Layer::Image {
                    path: icon.clone(),
                    rect: NormRect::new(0.19, 0.34, 0.12, 0.16),
                    fit: ImageFit::Contain,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.0,
                    zoom_start: 1.0,
                    zoom_end: 1.0,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }

            let text_x = if icon_image.is_some() { 0.33 } else { 0.20 };
            let text_w = if icon_image.is_some() { 0.47 } else { 0.60 };
            layers.push(text_box_basic(
                body.clone(),
                NormRect::new(text_x, 0.33, text_w, 0.22),
                27.0,
                1.45,
                Rgba::rgb(16, 16, 18),
                Some("serif".into()),
                false,
                TextAlign::Left,
            ));

            layers.push(Layer::SolidRect {
                rect: NormRect::new(0.41, 0.59, 0.18, 0.07),
                color: Rgba::rgb(196, 198, 202),
                border_color: Some(Rgba::rgb(42, 42, 46)),
                border_width: 2.0,
            });
            layers.push(text_box_basic(
                button_label.clone(),
                NormRect::new(0.41, 0.605, 0.18, 0.05),
                20.0,
                1.2,
                Rgba::rgb(16, 16, 18),
                Some("monospace".into()),
                true,
                TextAlign::Center,
            ));

            let mut clip_fx = Vec::new();
            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.0,
                gain: 0.48,
                source: AudioSource::Synth {
                    preset: SynthPreset::ErrorBeep,
                    duration_sec: 0.45,
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];

            if *corrupt_cascade {
                let msg = corrupt_text
                    .clone()
                    .unwrap_or_else(|| "致命错误：不要关闭此窗口。它已经在桌面外了。".into());
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: msg,
                    rect: NormRect::new(0.18, 0.74, 0.64, 0.14),
                    font_size: 28.0,
                    line_height: 1.35,
                    color: Rgba::BLOOD_RED,
                    font_family: Some("monospace".into()),
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: Some(Rgba::BLOOD_RED),
                    glow_radius: 6,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: 0.56,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: 0.55,
                    end: 0.82,
                    intensity: 0.72,
                    invert_flash: true,
                });
                audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.65,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.0,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
                audio_events.push(AudioEvent {
                    offset_sec: 1.6,
                    gain: 0.32,
                    source: AudioSource::Synth {
                        preset: SynthPreset::GlitchModem,
                        duration_sec: 0.65,
                    },
                    fx: AudioClipFx {
                        broadcast_filter: true,
                        ..Default::default()
                    },
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.0,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: None,
                camera: None,
            }
        }

        AnalogScene::ImageCard {
            id,
            image,
            corrupt_image,
            corrupt_at,
            fit,
            grayscale,
            contrast,
            zoom_start,
            zoom_end,
            heading,
            caption,
            theme,
            narration,
            duration_sec,
            sub_bass_hit,
            ..
        } => {
            let active_theme = resolve_theme(*theme, tmpl);
            let (bg, fg, accent, border) = theme_palette(active_theme, tmpl);
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: bg,
                border_color: None,
                border_width: 0.0,
            }];

            let top_y = if heading.is_some() { 0.16 } else { 0.05 };
            let img_h = match (heading.is_some(), caption.is_some()) {
                (true, true) => 0.60,
                (true, false) => 0.76,
                (false, true) => 0.73,
                (false, false) => 0.90,
            };
            let img_rect = NormRect::new(0.06, top_y, 0.88, img_h);

            let swap_at = corrupt_image.as_ref().map(|_| *corrupt_at);
            layers.push(Layer::Image {
                path: image.clone(),
                rect: img_rect,
                fit: *fit,
                opacity: 1.0,
                opacity_end: None,
                grayscale: *grayscale,
                contrast: *contrast,
                zoom_start: *zoom_start,
                zoom_end: *zoom_end,
                visible_start: 0.0,
                visible_end: swap_at.unwrap_or(1.0),
                clip_rect: None,
            });

            if let Some(corrupt_path) = corrupt_image {
                layers.push(Layer::Image {
                    path: corrupt_path.clone(),
                    rect: img_rect,
                    fit: *fit,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: *grayscale,
                    contrast: (*contrast * 1.25).min(2.4),
                    zoom_start: *zoom_start + 0.03,
                    zoom_end: *zoom_end + 0.05,
                    visible_start: *corrupt_at,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }

            layers.push(Layer::SolidRect {
                rect: img_rect,
                color: Rgba::new(0, 0, 0, 0),
                border_color: Some(border),
                border_width: 2.0,
            });

            if let Some(h) = heading {
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.06, 0.055, 0.88, 0.08),
                    color: Rgba::new(0, 0, 0, 75),
                    border_color: Some(border),
                    border_width: 2.0,
                });
                layers.push(text_box_basic(
                    h.clone(),
                    NormRect::new(0.085, 0.073, 0.83, 0.055),
                    25.0,
                    1.25,
                    accent,
                    Some("serif".into()),
                    true,
                    TextAlign::Left,
                ));
            }

            if let Some(cap) = caption {
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.06, 0.79, 0.88, 0.14),
                    color: Rgba::new(0, 0, 0, 175),
                    border_color: Some(border),
                    border_width: 1.5,
                });
                layers.push(text_box_basic(
                    cap.clone(),
                    NormRect::new(0.09, 0.815, 0.82, 0.10),
                    26.0,
                    1.35,
                    fg,
                    Some("serif".into()),
                    false,
                    TextAlign::Center,
                ));
            }

            let mut clip_fx = Vec::new();
            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.0,
                gain: 0.55,
                source: AudioSource::Synth {
                    preset: SynthPreset::SlideClick,
                    duration_sec: 0.16,
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];

            if *sub_bass_hit || corrupt_image.is_some() {
                audio_events.push(AudioEvent {
                    offset_sec: 0.15,
                    gain: 0.8,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.2,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            if corrupt_image.is_some() {
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: (*corrupt_at - 0.03).max(0.0),
                    end: (*corrupt_at + 0.12).min(1.0),
                    intensity: 0.75,
                    invert_flash: true,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.2,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        // === EXTERNAL VIDEO SHOWCASE / MULTI-VIDEO PIP & SPLIT-SCREEN SCENE ===
        AnalogScene::VideoCard {
            id,
            video,
            corrupt_video,
            corrupt_at,
            rect,
            fit,
            grayscale,
            contrast,
            zoom_start,
            zoom_end,
            trim_start_sec,
            speed,
            loop_video,
            video_audio_gain,
            heading,
            caption,
            theme,
            video_overlays,
            narration,
            duration_sec,
            sub_bass_hit,
            ..
        } => {
            let active_theme = resolve_theme(*theme, tmpl);
            let (bg, fg, accent, border) = theme_palette(active_theme, tmpl);
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: bg,
                border_color: None,
                border_width: 0.0,
            }];

            let has_top_overlay = tmpl.station_bug.is_some()
                || tmpl.disclaimer_tag.is_some()
                || script
                    .tv_overlay
                    .as_ref()
                    .map(|o| {
                        !o.hide_overlays && (o.station_name.is_some() || o.disclaimer.is_some())
                    })
                    .unwrap_or(false);
            let head_y = if has_top_overlay { 0.108 } else { 0.055 };
            let vid_rect = rect.unwrap_or_else(|| {
                if heading.is_some() || caption.is_some() {
                    let top: f32 = if heading.is_some() {
                        head_y + 0.082
                    } else {
                        0.12
                    };
                    let h = (0.79f32 - top).max(0.40);
                    NormRect::new(0.06, top, 0.88, h)
                } else {
                    NormRect::FULL
                }
            });

            let swap_at = corrupt_video.as_ref().map(|_| *corrupt_at);
            layers.push(Layer::Video {
                path: video.clone(),
                rect: vid_rect,
                fit: *fit,
                opacity: 1.0,
                opacity_end: None,
                grayscale: *grayscale,
                contrast: *contrast,
                zoom_start: *zoom_start,
                zoom_end: *zoom_end,
                trim_start_sec: *trim_start_sec,
                speed: *speed,
                loop_video: *loop_video,
                border_color: if heading.is_some() || caption.is_some() {
                    Some(border)
                } else {
                    None
                },
                border_width: if heading.is_some() || caption.is_some() {
                    2.5
                } else {
                    0.0
                },
                visible_start: 0.0,
                visible_end: swap_at.unwrap_or(1.0),
            });

            if let Some(c_vid) = corrupt_video {
                layers.push(Layer::Video {
                    path: c_vid.clone(),
                    rect: vid_rect,
                    fit: *fit,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: *grayscale,
                    contrast: (*contrast * 1.25).min(2.2),
                    zoom_start: *zoom_start + 0.02,
                    zoom_end: *zoom_end + 0.05,
                    trim_start_sec: 0.0,
                    speed: *speed,
                    loop_video: *loop_video,
                    border_color: Some(Rgba::BLOOD_RED),
                    border_width: 3.0,
                    visible_start: *corrupt_at,
                    visible_end: 1.0,
                });
            }

            let mut clip_fx = Vec::new();
            let mut audio_events = Vec::new();
            append_video_overlays(
                &mut layers,
                &mut audio_events,
                video_overlays,
                *duration_sec,
            );

            if let Some(h) = heading {
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.06, head_y, 0.88, 0.072),
                    color: Rgba::new(10, 12, 18, 200),
                    border_color: Some(border),
                    border_width: 1.5,
                });
                layers.push(text_box_outlined(
                    h.clone(),
                    NormRect::new(0.08, head_y + 0.013, 0.84, 0.055),
                    28.0,
                    1.2,
                    accent,
                    Rgba::new(0, 0, 0, 220),
                    Some("serif".into()),
                    true,
                    TextAlign::Center,
                ));
            }
            if let Some(c) = caption {
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.06, 0.805, 0.88, 0.115),
                    color: Rgba::new(8, 10, 14, 215),
                    border_color: Some(border),
                    border_width: 1.5,
                });
                layers.push(text_box_outlined(
                    c.clone(),
                    NormRect::new(0.08, 0.822, 0.84, 0.09),
                    26.0,
                    1.35,
                    fg,
                    Rgba::new(0, 0, 0, 220),
                    Some("serif".into()),
                    false,
                    TextAlign::Center,
                ));
            }

            if let Some(gain) = video_audio_gain {
                if *gain > 0.001 {
                    audio_events.push(AudioEvent {
                        offset_sec: 0.0,
                        gain: *gain,
                        source: AudioSource::File {
                            path: video.clone(),
                            trim_start_sec: *trim_start_sec,
                            max_duration_sec: *duration_sec,
                            optional_stream: true,
                        },
                        fx: AudioClipFx {
                            broadcast_filter: script.voice.broadcast_filter,
                            ..Default::default()
                        },
                        allow_tail_bleed: false,
                        duck_under_speech: None,
                    });
                }
            }

            if *sub_bass_hit || corrupt_video.is_some() {
                audio_events.push(AudioEvent {
                    offset_sec: 0.12,
                    gain: 0.78,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.2,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }
            if corrupt_video.is_some() {
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: (*corrupt_at - 0.03).max(0.0),
                    end: (*corrupt_at + 0.13).min(1.0),
                    intensity: 0.74,
                    invert_flash: true,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.5,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::StaticFlash),
                camera: None,
            }
        }

        // === BUILT-IN 3D MODELING & PBR RENDERING SANDBOX SCENE ===
        AnalogScene::Scene3d {
            id,
            preset,
            script: py_script,
            backend,
            samples,
            fog_density,
            rain_intensity,
            lamp_color_start,
            lamp_color_end,
            curtain_open,
            figure_animate,
            camera_shake,
            glb_model,
            camera_label,
            start_time,
            timecode_mode,
            grayscale,
            contrast,
            heading,
            caption,
            theme,
            video_overlays,
            narration,
            duration_sec,
            sub_bass_hit,
            ..
        } => {
            if let Some(sp) = py_script {
                let abs = if sp.is_absolute() {
                    sp.clone()
                } else {
                    ctx.base_dir.join(sp)
                };
                if !abs.exists() {
                    bail!(
                        "3D sandbox script not found for scene '{}': {}",
                        id,
                        abs.display()
                    );
                }
                let src = std::fs::read_to_string(&abs)?;
                validate_sandbox_script(&src)?;
            }
            if let Some(gp) = glb_model {
                let abs = if gp.is_absolute() {
                    gp.clone()
                } else {
                    ctx.base_dir.join(gp)
                };
                if !abs.exists() {
                    bail!(
                        "3D GLB/GLTF model not found for scene '{}': {}",
                        id,
                        abs.display()
                    );
                }
            }

            let active_theme = resolve_theme(*theme, tmpl);
            let (bg, fg, accent, border) = theme_palette(active_theme, tmpl);
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: bg,
                border_color: None,
                border_width: 0.0,
            }];

            let est_speech = narration
                .as_deref()
                .map(estimate_cjk_speech_sec)
                .unwrap_or(0.0);
            let render_dur = duration_sec
                .unwrap_or(5.5)
                .max(if est_speech > 0.0 {
                    est_speech + 1.0
                } else {
                    0.0
                })
                .clamp(1.5, 22.0);

            let has_top_overlay = tmpl.station_bug.is_some()
                || tmpl.disclaimer_tag.is_some()
                || script
                    .tv_overlay
                    .as_ref()
                    .map(|o| {
                        !o.hide_overlays && (o.station_name.is_some() || o.disclaimer.is_some())
                    })
                    .unwrap_or(false);
            let head_y = if has_top_overlay { 0.108 } else { 0.055 };
            let is_framed = heading.is_some() && camera_label.is_none();
            let vid_rect = if is_framed {
                let top: f32 = head_y + 0.082;
                let h = (0.79f32 - top).max(0.40);
                NormRect::new(0.06, top, 0.88, h)
            } else {
                NormRect::FULL
            };

            if ctx.materialize_3d {
                let mut spec3d = Scene3dSpec {
                    preset: preset.or(if py_script.is_none() {
                        Some(Scene3dPreset::RainyCourtyard)
                    } else {
                        None
                    }),
                    script: py_script.clone(),
                    backend: *backend,
                    width: if ctx.draft_3d {
                        (video_spec.width / 2).max(480)
                    } else {
                        video_spec.width.min(960)
                    },
                    height: if ctx.draft_3d {
                        (video_spec.height / 2).max(270)
                    } else {
                        ((video_spec.height as f32
                            * (video_spec.width.min(960) as f32 / video_spec.width.max(1) as f32))
                            .round() as u32
                            / 2
                            * 2)
                        .max(270)
                    },
                    // 15 fps matches authentic VHS/CCTV cadence & cuts Blender 3D render time in half!
                    fps: if ctx.draft_3d { 12 } else { 15 },
                    duration_sec: render_dur,
                    seed: script.meta.seed ^ (id.len() as u64).wrapping_mul(0x517C_C1B7),
                    samples: if ctx.draft_3d { 6 } else { (*samples).min(10) },
                    fog_density: *fog_density,
                    rain_intensity: *rain_intensity,
                    curtain_open: *curtain_open,
                    figure_animate: *figure_animate,
                    camera_shake: *camera_shake,
                    glb_model: glb_model.clone(),
                    ..Default::default()
                };
                if let Some(cs) = lamp_color_start {
                    spec3d.lamp_color_start = *cs;
                }
                if let Some(ce) = lamp_color_end {
                    spec3d.lamp_color_end = *ce;
                }

                let rep = render_scene3d_video(&spec3d, &ctx.base_dir, &ctx.cache_dir, None)?;
                layers.push(Layer::Video {
                    path: rep.output_path,
                    rect: vid_rect,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: *grayscale,
                    contrast: *contrast,
                    zoom_start: 1.0,
                    zoom_end: 1.02,
                    trim_start_sec: 0.0,
                    speed: 1.0,
                    loop_video: false,
                    border_color: if is_framed { Some(border) } else { None },
                    border_width: if is_framed { 2.5 } else { 0.0 },
                    visible_start: 0.0,
                    visible_end: 1.0,
                });
            }

            let mut audio_events = Vec::new();
            let mut clip_fx = Vec::new();
            append_video_overlays(
                &mut layers,
                &mut audio_events,
                video_overlays,
                Some(render_dur),
            );

            if let Some(cam_lbl) = camera_label {
                layers.push(Layer::TimecodeHud {
                    camera_label: cam_lbl.clone(),
                    date_label: script.meta.date_label.clone(),
                    start_seconds: parse_hms_seconds(start_time.as_deref().unwrap_or("02:17:00")),
                    mode: *timecode_mode,
                    color: Rgba::rgb(236, 240, 232),
                });
                if matches!(timecode_mode, TimecodeMode::Rewind | TimecodeMode::Corrupt) {
                    clip_fx.push(EffectConfig::GlitchBurst {
                        start: 0.45,
                        end: 0.62,
                        intensity: 0.58,
                        invert_flash: false,
                    });
                }
            }

            if let Some(h) = heading {
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.06, head_y, 0.88, 0.072),
                    color: Rgba::new(10, 12, 18, 200),
                    border_color: Some(border),
                    border_width: 1.5,
                });
                layers.push(text_box_outlined(
                    h.clone(),
                    NormRect::new(0.08, head_y + 0.013, 0.84, 0.055),
                    28.0,
                    1.2,
                    accent,
                    Rgba::new(0, 0, 0, 220),
                    Some("serif".into()),
                    true,
                    TextAlign::Center,
                ));
            }
            if let Some(c) = caption {
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.06, 0.805, 0.88, 0.115),
                    color: Rgba::new(8, 10, 14, 215),
                    border_color: Some(border),
                    border_width: 1.5,
                });
                layers.push(text_box_outlined(
                    c.clone(),
                    NormRect::new(0.08, 0.822, 0.84, 0.09),
                    26.0,
                    1.35,
                    fg,
                    Rgba::new(0, 0, 0, 220),
                    Some("serif".into()),
                    false,
                    TextAlign::Center,
                ));
            }

            if *sub_bass_hit {
                audio_events.push(AudioEvent {
                    offset_sec: 0.12,
                    gain: 0.72,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.2,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                5.5,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: script.voice.broadcast_filter,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        AnalogScene::CctvFeed {
            id,
            camera_label,
            date_label,
            start_time,
            timecode_mode,
            image,
            corrupt_image,
            video,
            corrupt_video,
            trim_start_sec,
            speed,
            video_audio_gain,
            corrupt_at,
            overlay_image,
            entity_appear_at,
            caption,
            narration,
            duration_sec,
            ..
        } => {
            let mut layers = Vec::new();
            let mut cctv_video_audio: Option<AudioEvent> = None;
            if let Some(vid_path) = video {
                let swap_at = corrupt_video.as_ref().map(|_| *corrupt_at);
                layers.push(Layer::Video {
                    path: vid_path.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: true,
                    contrast: 1.35,
                    zoom_start: 1.0,
                    zoom_end: 1.06,
                    trim_start_sec: *trim_start_sec,
                    speed: *speed,
                    loop_video: true,
                    border_color: None,
                    border_width: 0.0,
                    visible_start: 0.0,
                    visible_end: swap_at.unwrap_or(1.0),
                });
                if let Some(c_vid) = corrupt_video {
                    layers.push(Layer::Video {
                        path: c_vid.clone(),
                        rect: NormRect::FULL,
                        fit: ImageFit::Cover,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: true,
                        contrast: 1.6,
                        zoom_start: 1.04,
                        zoom_end: 1.10,
                        trim_start_sec: 0.0,
                        speed: *speed,
                        loop_video: true,
                        border_color: None,
                        border_width: 0.0,
                        visible_start: *corrupt_at,
                        visible_end: 1.0,
                    });
                }
                if let Some(gain) = video_audio_gain {
                    if *gain > 0.001 {
                        cctv_video_audio = Some(AudioEvent {
                            offset_sec: 0.0,
                            gain: *gain,
                            source: AudioSource::File {
                                path: vid_path.clone(),
                                trim_start_sec: *trim_start_sec,
                                max_duration_sec: *duration_sec,
                                optional_stream: true,
                            },
                            fx: AudioClipFx {
                                broadcast_filter: true,
                                ..Default::default()
                            },
                            allow_tail_bleed: false,
                            duck_under_speech: None,
                        });
                    }
                }
            } else if let Some(img_path) = image {
                let swap_at = corrupt_image.as_ref().map(|_| *corrupt_at);
                layers.push(Layer::Image {
                    path: img_path.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: true,
                    contrast: 1.35,
                    zoom_start: 1.0,
                    zoom_end: 1.08,
                    visible_start: 0.0,
                    visible_end: swap_at.unwrap_or(1.0),
                    clip_rect: None,
                });
                if let Some(c_path) = corrupt_image {
                    layers.push(Layer::Image {
                        path: c_path.clone(),
                        rect: NormRect::FULL,
                        fit: ImageFit::Cover,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: true,
                        contrast: 1.55,
                        zoom_start: 1.04,
                        zoom_end: 1.12,
                        visible_start: *corrupt_at,
                        visible_end: 1.0,
                        clip_rect: None,
                    });
                }
            } else {
                layers.push(Layer::ProceduralCctvRoom {
                    rect: NormRect::FULL,
                    entity_appear_at: *entity_appear_at,
                    zoom_end: 1.09,
                });
            }

            if let Some(ov_path) = overlay_image {
                layers.push(Layer::Image {
                    path: ov_path.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Contain,
                    opacity: 0.78,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.0,
                    zoom_start: 1.0,
                    zoom_end: 1.0,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }

            layers.push(Layer::ProceduralNoise {
                rect: NormRect::FULL,
                opacity: 0.12,
                monochrome: true,
            });
            layers.push(Layer::TimecodeHud {
                camera_label: camera_label.clone(),
                date_label: date_label
                    .clone()
                    .unwrap_or_else(|| script.meta.date_label.clone()),
                start_seconds: parse_hms_seconds(start_time),
                mode: *timecode_mode,
                color: Rgba::rgb(228, 245, 232),
            });

            if let Some(cap) = caption {
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(0.08, 0.74, 0.84, 0.12),
                    color: Rgba::new(0, 0, 0, 180),
                    border_color: None,
                    border_width: 0.0,
                });
                layers.push(text_box_basic(
                    cap.clone(),
                    NormRect::new(0.10, 0.76, 0.80, 0.09),
                    28.0,
                    1.3,
                    Rgba::WHITE,
                    Some("serif".into()),
                    false,
                    TextAlign::Center,
                ));
            }

            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.0,
                gain: 0.5,
                source: AudioSource::Synth {
                    preset: SynthPreset::StaticBurst,
                    duration_sec: 0.18,
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];
            if entity_appear_at.is_some() || corrupt_image.is_some() || corrupt_video.is_some() {
                audio_events.push(AudioEvent {
                    offset_sec: 0.9,
                    gain: 0.85,
                    source: AudioSource::Synth {
                        preset: SynthPreset::SubBassHit,
                        duration_sec: 1.5,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }
            if let Some(ev) = cctv_video_audio {
                audio_events.push(ev);
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                4.5,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: true,
                    ..Default::default()
                },
                &mut audio_events,
            );

            let mut clip_fx = vec![EffectConfig::ColorGrade {
                contrast: 1.18,
                saturation: 0.25,
                red_tint: 0.0,
                warmth: -0.1,
            }];
            if matches!(timecode_mode, TimecodeMode::Rewind | TimecodeMode::Corrupt)
                || corrupt_image.is_some()
                || corrupt_video.is_some()
            {
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: 0.42,
                    end: 0.62,
                    intensity: 0.65,
                    invert_flash: false,
                });
            }

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::StaticFlash),
                camera: None,
            }
        }

        AnalogScene::Subliminal {
            id,
            text,
            image,
            frames,
            bg_color,
            text_color,
            sfx_burst,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: *bg_color,
                border_color: None,
                border_width: 0.0,
            }];
            if let Some(p) = image {
                layers.push(Layer::Image {
                    path: p.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 0.92,
                    opacity_end: None,
                    grayscale: true,
                    contrast: 2.2,
                    zoom_start: 1.08,
                    zoom_end: 1.12,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }
            if let Some(t) = text {
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: t.clone(),
                    rect: NormRect::new(0.08, 0.34, 0.84, 0.32),
                    font_size: 56.0,
                    line_height: 1.25,
                    color: *text_color,
                    font_family: Some("serif".into()),
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: Some(*text_color),
                    glow_radius: 10,
                    shadow_color: Some(Rgba::new(0, 0, 0, 220)),
                    strikethrough: None,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
            }

            let mut audio_events = Vec::new();
            if *sfx_burst {
                audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.72,
                    source: AudioSource::Synth {
                        preset: SynthPreset::StaticBurst,
                        duration_sec: (*frames as f32 / script.video.fps.max(1) as f32).max(0.08),
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }

            Clip {
                id: id.clone(),
                duration: DurationSpec::Frames {
                    frames: (*frames).max(1),
                },
                layers,
                clip_fx: vec![EffectConfig::GlitchBurst {
                    start: 0.0,
                    end: 1.0,
                    intensity: 0.85,
                    invert_flash: true,
                }],
                audio_events,
                mute_beds: true,
                transition_in: None,
                camera: None,
            }
        }

        AnalogScene::Hijack {
            id,
            headline,
            repeated_lines,
            background_image,
            narration,
            pitch_scale,
            stutter_end,
            invert_flash,
            duration_sec,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(16, 4, 4),
                border_color: None,
                border_width: 0.0,
            }];

            if let Some(bg_img) = background_image {
                layers.push(Layer::Image {
                    path: bg_img.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 0.45,
                    opacity_end: Some(0.68),
                    grayscale: true,
                    contrast: 2.0,
                    zoom_start: 1.04,
                    zoom_end: 1.18,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }

            layers.push(Layer::ProceduralNoise {
                rect: NormRect::FULL,
                opacity: 0.24,
                monochrome: false,
            });
            layers.push(Layer::TextBox {
                reading_role: None,
                text: headline.clone(),
                rect: NormRect::new(0.06, 0.16, 0.88, 0.24),
                font_size: 54.0,
                line_height: 1.25,
                color: Rgba::BLOOD_RED,
                font_family: Some("serif".into()),
                bold: true,
                align: TextAlign::Center,
                typewriter: None,
                redact_words: vec![],
                corrupt: None,
                glow_color: Some(Rgba::BLOOD_RED),
                glow_radius: 10,
                shadow_color: Some(Rgba::new(0, 0, 0, 230)),
                strikethrough: None,
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });

            if let Some(rep) = repeated_lines {
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: rep.clone(),
                    rect: NormRect::new(0.08, 0.44, 0.84, 0.44),
                    font_size: 32.0,
                    line_height: 1.38,
                    color: Rgba::rgb(245, 225, 225),
                    font_family: Some("serif".into()),
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: Some(TypewriterSpec {
                        start: 0.05,
                        end: 0.65,
                        show_cursor: false,
                    }),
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

            let mut audio_events = vec![AudioEvent {
                offset_sec: 0.0,
                gain: 0.45,
                source: AudioSource::Synth {
                    preset: SynthPreset::TapeScreech,
                    duration_sec: 0.45,
                },
                fx: AudioClipFx::default(),
                allow_tail_bleed: false,
                duck_under_speech: None,
            }];

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                3.6,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: true,
                    stutter_end: *stutter_end,
                    pitch_scale: Some(*pitch_scale),
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx: vec![
                    EffectConfig::ColorGrade {
                        contrast: 1.35,
                        saturation: 1.2,
                        red_tint: 0.32,
                        warmth: 0.0,
                    },
                    EffectConfig::GlitchBurst {
                        start: 0.0,
                        end: 1.0,
                        intensity: 0.75,
                        invert_flash: *invert_flash,
                    },
                    EffectConfig::Shake {
                        amplitude: 8.0,
                        start: 0.0,
                        end: 1.0,
                    },
                ],
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::StaticFlash),
                camera: None,
            }
        }

        AnalogScene::DeadAir {
            id,
            whisper_text,
            ghost_image,
            reveal_at,
            duration_sec,
            narration,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::BLACK,
                border_color: None,
                border_width: 0.0,
            }];

            if let Some(g_img) = ghost_image {
                layers.push(Layer::Image {
                    path: g_img.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 0.0,
                    opacity_end: Some(0.32),
                    grayscale: true,
                    contrast: 1.8,
                    zoom_start: 1.0,
                    zoom_end: 1.06,
                    visible_start: *reveal_at,
                    visible_end: 1.0,
                    clip_rect: None,
                });
            }

            if let Some(wt) = whisper_text {
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: wt.clone(),
                    rect: NormRect::new(0.10, 0.34, 0.80, 0.34),
                    font_size: 32.0,
                    line_height: 1.5,
                    color: Rgba::rgb(215, 215, 215),
                    font_family: Some("serif".into()),
                    bold: false,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: *reveal_at,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
            }

            let mut audio_events = Vec::new();
            let duration = if let Some(text) = narration.as_deref() {
                build_narration_and_duration(
                    Some(text),
                    Some(*duration_sec),
                    *duration_sec,
                    &script.voice,
                    AudioClipFx {
                        broadcast_filter: true,
                        pitch_scale: Some(0.88),
                        ..Default::default()
                    },
                    &mut audio_events,
                )
            } else {
                DurationSpec::Fixed {
                    seconds: *duration_sec,
                }
            };

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx: vec![],
                audio_events,
                mute_beds: true,
                transition_in: None,
                camera: None,
            }
        }

        AnalogScene::CamcorderPov {
            id,
            status_label,
            tape_mode,
            battery_pct,
            date_label,
            start_time,
            timecode_mode,
            image,
            corrupt_image,
            video,
            corrupt_video,
            trim_start_sec,
            speed,
            video_audio_gain,
            corrupt_at,
            caption,
            corrupt_caption,
            narration,
            duration_sec,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(4, 9, 6),
                border_color: None,
                border_width: 0.0,
            }];
            let mut audio_events = Vec::new();
            let mut clip_fx = Vec::new();

            if let Some(vid) = video {
                let has_corrupt = corrupt_video.is_some() || corrupt_image.is_some();
                layers.push(Layer::Video {
                    path: vid.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.15,
                    zoom_start: 1.0,
                    zoom_end: 1.05,
                    trim_start_sec: *trim_start_sec,
                    speed: *speed,
                    loop_video: true,
                    border_color: None,
                    border_width: 0.0,
                    visible_start: 0.0,
                    visible_end: if has_corrupt { *corrupt_at } else { 1.0 },
                });
                if let Some(gain) = video_audio_gain {
                    if *gain > 0.0 {
                        audio_events.push(AudioEvent {
                            offset_sec: 0.0,
                            gain: *gain,
                            source: AudioSource::File {
                                path: vid.clone(),
                                trim_start_sec: *trim_start_sec,
                                max_duration_sec: *duration_sec,
                                optional_stream: true,
                            },
                            fx: AudioClipFx {
                                broadcast_filter: true,
                                ..Default::default()
                            },
                            allow_tail_bleed: false,
                            duck_under_speech: Some(true),
                        });
                    }
                }
            } else if let Some(img) = image {
                let has_corrupt = corrupt_image.is_some() || corrupt_video.is_some();
                layers.push(Layer::Image {
                    path: img.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.18,
                    zoom_start: 1.01,
                    zoom_end: 1.08,
                    visible_start: 0.0,
                    visible_end: if has_corrupt { *corrupt_at } else { 1.0 },
                    clip_rect: None,
                });
            } else {
                layers.push(Layer::ProceduralCctvRoom {
                    rect: NormRect::FULL,
                    entity_appear_at: Some(*corrupt_at),
                    zoom_end: 1.12,
                });
            }

            if let Some(cvid) = corrupt_video {
                layers.push(Layer::Video {
                    path: cvid.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.32,
                    zoom_start: 1.04,
                    zoom_end: 1.10,
                    trim_start_sec: *trim_start_sec,
                    speed: *speed,
                    loop_video: true,
                    border_color: None,
                    border_width: 0.0,
                    visible_start: *corrupt_at,
                    visible_end: 1.0,
                });
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: (*corrupt_at - 0.04).max(0.0),
                    end: (*corrupt_at + 0.08).min(1.0),
                    intensity: 0.72,
                    invert_flash: false,
                });
            } else if let Some(cimg) = corrupt_image {
                layers.push(Layer::Image {
                    path: cimg.clone(),
                    rect: NormRect::FULL,
                    fit: ImageFit::Cover,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: false,
                    contrast: 1.35,
                    zoom_start: 1.04,
                    zoom_end: 1.11,
                    visible_start: *corrupt_at,
                    visible_end: 1.0,
                    clip_rect: None,
                });
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: (*corrupt_at - 0.04).max(0.0),
                    end: (*corrupt_at + 0.08).min(1.0),
                    intensity: 0.72,
                    invert_flash: false,
                });
            }

            // Authentic 1990s Handycam pixel OSD corners
            let osd_white = Rgba::rgb(242, 248, 240);
            let osd_shadow = Rgba::new(0, 0, 0, 235);
            let rec_dot_color = if status_label.to_ascii_uppercase().contains("REC") {
                Rgba::rgb(235, 42, 42)
            } else {
                osd_white
            };
            // Top-left status indicator + REC dot
            layers.push(Layer::SolidRect {
                rect: NormRect::new(0.055, 0.058, 0.018, 0.024),
                color: rec_dot_color,
                border_color: None,
                border_width: 0.0,
            });
            layers.push(text_box_outlined(
                status_label.clone(),
                NormRect::new(0.082, 0.048, 0.24, 0.055),
                24.0,
                1.1,
                osd_white,
                osd_shadow,
                Some("monospace".into()),
                true,
                TextAlign::Left,
            ));

            // Top-right SP / NIGHTSHOT + battery gauge
            let batt = (*battery_pct).min(100);
            let batt_bars = match batt {
                0..=15 => "[!   ]",
                16..=40 => "[=   ]",
                41..=70 => "[==  ]",
                _ => "[=== ]",
            };
            layers.push(text_box_outlined(
                format!("{tape_mode}   BATT {batt}% {batt_bars}"),
                NormRect::new(0.46, 0.048, 0.485, 0.055),
                20.0,
                1.1,
                if batt <= 15 {
                    Rgba::rgb(255, 192, 128)
                } else {
                    osd_white
                },
                osd_shadow,
                Some("monospace".into()),
                true,
                TextAlign::Right,
            ));

            // Viewfinder subtle corner brackets
            let br_col = Rgba::new(220, 242, 224, 155);
            layers.push(Layer::SolidRect {
                rect: NormRect::new(0.045, 0.045, 0.91, 0.87),
                color: Rgba::new(0, 0, 0, 0),
                border_color: Some(br_col),
                border_width: 1.5,
            });

            // Bottom ticking Handycam timestamp (empty camera_label so top-left REC/PLAY OSD stays clean)
            let date_str = date_label
                .clone()
                .unwrap_or_else(|| script.meta.date_label.clone());
            layers.push(Layer::TimecodeHud {
                camera_label: String::new(),
                date_label: date_str,
                start_seconds: parse_hms_seconds(start_time),
                mode: *timecode_mode,
                color: osd_white,
            });

            if let Some(cap) = caption {
                let cap_corrupt = corrupt_caption.as_ref().map(|cc| TextCorruption {
                    at: *corrupt_at,
                    replacement_text: cc.clone(),
                    color: Rgba::BLOOD_RED,
                    strike_original: false,
                });
                layers.push(Layer::TextBox {
                    reading_role: Some(vstruc_core::ReadingRole::Subtitle),
                    text: cap.clone(),
                    rect: NormRect::new(0.08, 0.78, 0.84, 0.10),
                    font_size: 24.0,
                    line_height: 1.35,
                    color: Rgba::rgb(236, 244, 236),
                    font_family: Some("sans".into()),
                    bold: false,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: cap_corrupt,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: Some(osd_shadow),
                    strikethrough: None,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                5.5,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: true,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::StaticFlash),
                camera: None,
            }
        }

        AnalogScene::UncannyPortrait {
            id,
            case_tag,
            image,
            corrupt_image,
            corrupt_at,
            censor_eyes,
            censor_y,
            prompt_text,
            corrupt_text,
            zoom_start,
            zoom_end,
            narration,
            duration_sec,
            ..
        } => {
            let mut layers = vec![Layer::SolidRect {
                rect: NormRect::FULL,
                color: Rgba::rgb(3, 3, 4),
                border_color: None,
                border_width: 0.0,
            }];
            let mut clip_fx = Vec::new();
            let mut audio_events = Vec::new();

            if let Some(tag) = case_tag {
                layers.push(text_box_basic(
                    tag.clone(),
                    NormRect::new(0.06, 0.055, 0.88, 0.05),
                    19.0,
                    1.2,
                    Rgba::rgb(138, 138, 142),
                    Some("monospace".into()),
                    false,
                    TextAlign::Left,
                ));
            }

            // Centered stark monochrome archival portrait
            let img_rect = if prompt_text.is_some() || corrupt_text.is_some() {
                NormRect::new(0.24, 0.14, 0.52, 0.56)
            } else {
                NormRect::new(0.18, 0.12, 0.64, 0.74)
            };

            if let Some(img) = image {
                let has_corrupt = corrupt_image.is_some();
                layers.push(Layer::Image {
                    path: img.clone(),
                    rect: img_rect,
                    fit: ImageFit::Contain,
                    opacity: 0.96,
                    opacity_end: None,
                    grayscale: true,
                    contrast: 1.62,
                    zoom_start: *zoom_start,
                    zoom_end: *zoom_end,
                    visible_start: 0.0,
                    visible_end: if has_corrupt { *corrupt_at } else { 1.0 },
                    clip_rect: None,
                });
            }

            if let Some(cimg) = corrupt_image {
                layers.push(Layer::Image {
                    path: cimg.clone(),
                    rect: img_rect,
                    fit: ImageFit::Contain,
                    opacity: 1.0,
                    opacity_end: None,
                    grayscale: true,
                    contrast: 1.95,
                    zoom_start: (*zoom_start + *zoom_end) * 0.5,
                    zoom_end: *zoom_end + 0.05,
                    visible_start: *corrupt_at,
                    visible_end: 1.0,
                    clip_rect: None,
                });
                clip_fx.push(EffectConfig::GlitchBurst {
                    start: (*corrupt_at - 0.025).max(0.0),
                    end: (*corrupt_at + 0.045).min(1.0),
                    intensity: 0.68,
                    invert_flash: true,
                });
            }

            // Signature Mandela Catalogue matte-black eye censor bar
            if *censor_eyes && (image.is_some() || corrupt_image.is_some()) {
                let cy = censor_y.clamp(0.18, 0.72);
                layers.push(Layer::SolidRect {
                    rect: NormRect::new(img_rect.x + 0.08, cy - 0.032, img_rect.w - 0.16, 0.064),
                    color: Rgba::rgb(2, 2, 3),
                    border_color: Some(Rgba::rgb(24, 24, 26)),
                    border_width: 1.0,
                });
            }

            if let Some(pt) = prompt_text {
                let text_corrupt = corrupt_text.as_ref().map(|ct| TextCorruption {
                    at: *corrupt_at,
                    replacement_text: ct.clone(),
                    color: Rgba::BLOOD_RED,
                    strike_original: false,
                });
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: pt.clone(),
                    rect: NormRect::new(0.09, 0.74, 0.82, 0.19),
                    font_size: 30.0,
                    line_height: 1.45,
                    color: Rgba::rgb(238, 238, 236),
                    font_family: Some("serif".into()),
                    bold: false,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: text_corrupt,
                    glow_color: None,
                    glow_radius: 0,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: 0.0,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
            } else if let Some(ct) = corrupt_text {
                layers.push(Layer::TextBox {
                    reading_role: None,
                    text: ct.clone(),
                    rect: NormRect::new(0.09, 0.74, 0.82, 0.19),
                    font_size: 32.0,
                    line_height: 1.45,
                    color: Rgba::BLOOD_RED,
                    font_family: Some("serif".into()),
                    bold: true,
                    align: TextAlign::Center,
                    typewriter: None,
                    redact_words: vec![],
                    corrupt: None,
                    glow_color: Some(Rgba::BLOOD_RED),
                    glow_radius: 6,
                    shadow_color: None,
                    strikethrough: None,
                    visible_start: *corrupt_at,
                    visible_end: 1.0,
                    clip_rect: None,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    highlight_bg: None,
                });
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                5.0,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: true,
                    pitch_scale: Some(0.86),
                    reverb: 0.25,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }

        AnalogScene::ClinicalTest {
            id,
            plate_code,
            title,
            specimen_image,
            corrupt_specimen,
            question,
            corrupt_question,
            choices,
            corrupt_at,
            theme,
            projector_click,
            narration,
            duration_sec,
            ..
        } => {
            let eff_theme = resolve_theme(*theme, tmpl);
            let (bg, fg, accent, border) = theme_palette(eff_theme, tmpl);
            let mut layers = vec![
                Layer::SolidRect {
                    rect: NormRect::FULL,
                    color: bg,
                    border_color: None,
                    border_width: 0.0,
                },
                // Archival 16mm / broadcast plate border
                Layer::SolidRect {
                    rect: NormRect::new(0.045, 0.055, 0.91, 0.89),
                    color: Rgba::new(0, 0, 0, 0),
                    border_color: Some(border),
                    border_width: 2.0,
                },
            ];
            let mut clip_fx = Vec::new();
            let mut audio_events = Vec::new();

            if *projector_click {
                audio_events.push(AudioEvent {
                    offset_sec: 0.0,
                    gain: 0.72,
                    source: AudioSource::Synth {
                        preset: SynthPreset::ProjectorClick,
                        duration_sec: 0.26,
                    },
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: Some(false),
                });
            }

            // Top plate code + optional title header
            layers.push(text_box_basic(
                plate_code.clone(),
                NormRect::new(0.075, 0.08, 0.48, 0.05),
                19.0,
                1.2,
                accent,
                Some("monospace".into()),
                true,
                TextAlign::Left,
            ));
            if let Some(t) = title {
                layers.push(text_box_basic(
                    t.clone(),
                    NormRect::new(0.45, 0.08, 0.475, 0.05),
                    20.0,
                    1.2,
                    fg,
                    Some("serif".into()),
                    true,
                    TextAlign::Right,
                ));
            }
            layers.push(Layer::SolidRect {
                rect: NormRect::new(0.075, 0.135, 0.85, 0.004),
                color: border,
                border_color: None,
                border_width: 0.0,
            });

            // Central specimen / diagram frame
            let has_specimen = specimen_image.is_some() || corrupt_specimen.is_some();
            if has_specimen {
                let spec_rect = NormRect::new(0.18, 0.165, 0.64, 0.44);
                layers.push(Layer::SolidRect {
                    rect: spec_rect,
                    color: Rgba::new(0, 0, 0, 28),
                    border_color: Some(border),
                    border_width: 1.5,
                });
                if let Some(img) = specimen_image {
                    layers.push(Layer::Image {
                        path: img.clone(),
                        rect: NormRect::new(0.195, 0.18, 0.61, 0.41),
                        fit: ImageFit::Contain,
                        opacity: 0.96,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.15,
                        zoom_start: 1.0,
                        zoom_end: 1.03,
                        visible_start: 0.0,
                        visible_end: if corrupt_specimen.is_some() {
                            *corrupt_at
                        } else {
                            1.0
                        },
                        clip_rect: None,
                    });
                }
                if let Some(cimg) = corrupt_specimen {
                    layers.push(Layer::Image {
                        path: cimg.clone(),
                        rect: NormRect::new(0.195, 0.18, 0.61, 0.41),
                        fit: ImageFit::Contain,
                        opacity: 1.0,
                        opacity_end: None,
                        grayscale: false,
                        contrast: 1.38,
                        zoom_start: 1.02,
                        zoom_end: 1.07,
                        visible_start: *corrupt_at,
                        visible_end: 1.0,
                        clip_rect: None,
                    });
                    clip_fx.push(EffectConfig::GlitchBurst {
                        start: (*corrupt_at - 0.03).max(0.0),
                        end: (*corrupt_at + 0.05).min(1.0),
                        intensity: 0.62,
                        invert_flash: false,
                    });
                }
            }

            // Diagnostic question + choices
            let q_y = if has_specimen { 0.64 } else { 0.30 };
            let q_corrupt = corrupt_question.as_ref().map(|cq| TextCorruption {
                at: *corrupt_at,
                replacement_text: cq.clone(),
                color: tmpl.palette.danger,
                strike_original: false,
            });
            layers.push(Layer::TextBox {
                reading_role: None,
                text: question.clone(),
                rect: NormRect::new(0.09, q_y, 0.82, 0.14),
                font_size: if has_specimen { 27.0 } else { 34.0 },
                line_height: 1.4,
                color: fg,
                font_family: Some("serif".into()),
                bold: true,
                align: TextAlign::Center,
                typewriter: None,
                redact_words: vec![],
                corrupt: q_corrupt,
                glow_color: None,
                glow_radius: 0,
                shadow_color: None,
                strikethrough: None,
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });

            if !choices.is_empty() {
                let choices_text = choices.join("      ");
                layers.push(text_box_basic(
                    choices_text,
                    NormRect::new(0.09, q_y + 0.145, 0.82, 0.12),
                    22.0,
                    1.4,
                    accent,
                    Some("monospace".into()),
                    false,
                    TextAlign::Center,
                ));
            }

            let duration = build_narration_and_duration(
                narration.as_deref(),
                *duration_sec,
                5.2,
                &script.voice,
                AudioClipFx {
                    broadcast_filter: true,
                    wow_flutter: 0.18,
                    ..Default::default()
                },
                &mut audio_events,
            );

            Clip {
                id: id.clone(),
                duration,
                layers,
                clip_fx,
                audio_events,
                mute_beds: false,
                transition_in: Some(Transition::BlackDip),
                camera: None,
            }
        }
    };
    Ok(clip)
}

fn estimate_cjk_speech_sec(text: &str) -> f32 {
    let cjk = text
        .chars()
        .filter(|c| ('\u{4E00}'..='\u{9FFF}').contains(c))
        .count() as f32;
    let non_cjk = text.chars().filter(|c| !c.is_whitespace()).count() as f32 - cjk;
    (cjk / 3.8 + non_cjk / 12.5).max(1.0)
}

fn draw_win95_window_layers(layers: &mut Vec<Layer>, rect: NormRect, title: &str) {
    layers.push(Layer::SolidRect {
        rect: NormRect::new(rect.x + 0.01, rect.y + 0.014, rect.w, rect.h),
        color: Rgba::new(0, 0, 0, 145),
        border_color: None,
        border_width: 0.0,
    });
    layers.push(Layer::SolidRect {
        rect,
        color: Rgba::rgb(198, 200, 204),
        border_color: Some(Rgba::rgb(245, 246, 248)),
        border_width: 3.0,
    });
    let bar_h = 0.068;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(rect.x + 0.008, rect.y + 0.01, rect.w - 0.016, bar_h),
        color: Rgba::rgb(12, 34, 128),
        border_color: None,
        border_width: 0.0,
    });
    let btn_w = 0.042;
    let btn_x = rect.x + rect.w - btn_w - 0.016;
    layers.push(Layer::SolidRect {
        rect: NormRect::new(btn_x, rect.y + 0.02, btn_w, bar_h - 0.02),
        color: Rgba::rgb(198, 200, 204),
        border_color: Some(Rgba::rgb(32, 32, 36)),
        border_width: 1.5,
    });
    layers.push(text_box_basic(
        "X".into(),
        NormRect::new(btn_x, rect.y + 0.024, btn_w, bar_h - 0.02),
        18.0,
        1.1,
        Rgba::BLACK,
        Some("monospace".into()),
        true,
        TextAlign::Center,
    ));
    layers.push(text_box_basic(
        title.to_string(),
        NormRect::new(rect.x + 0.022, rect.y + 0.022, rect.w - 0.09, bar_h - 0.01),
        20.0,
        1.2,
        Rgba::WHITE,
        Some("monospace".into()),
        true,
        TextAlign::Left,
    ));
}

fn build_narration_and_duration(
    narration: Option<&str>,
    explicit_sec: Option<f32>,
    fallback_sec: f32,
    voice_cfg: &crate::schema::VoiceConfig,
    fx: AudioClipFx,
    audio_events: &mut Vec<AudioEvent>,
) -> DurationSpec {
    if let Some(text) = narration {
        if !text.trim().is_empty() {
            audio_events.push(AudioEvent {
                offset_sec: 0.0,
                gain: 0.95,
                source: AudioSource::Tts {
                    text: text.to_string(),
                    voice: voice_cfg.voice.clone(),
                    rate: voice_cfg.rate.clone(),
                    provider: Some(voice_cfg.provider.clone()),
                },
                fx,
                allow_tail_bleed: false,
                duck_under_speech: Some(false),
            });
            // Treat explicit `duration_sec` alongside `narration` as a minimum floor (`min_sec`)
            // so TTS narration NEVER gets truncated or bleeds over the next scene's narration!
            return DurationSpec::AutoAudio {
                pad_before: 0.22,
                pad_after: 0.58,
                min_sec: explicit_sec.unwrap_or(2.0).max(0.5),
            };
        }
    }

    DurationSpec::Fixed {
        seconds: explicit_sec.unwrap_or(fallback_sec),
    }
}

fn parse_hms_seconds(s: &str) -> i64 {
    let parts: Vec<i64> = s.split(':').filter_map(|p| p.trim().parse().ok()).collect();
    match parts.as_slice() {
        [h, m, sec] => h * 3600 + m * 60 + sec,
        [m, sec] => m * 60 + sec,
        _ => 23 * 3600 + 58 * 60 + 12,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::*;
    use crate::templates::{builtin_templates, save_custom_template, TemplatePalette};

    #[test]
    fn compiles_retro_tv_and_agent_created_custom_templates() {
        assert_eq!(builtin_templates().len(), 13);

        // Save an agent-created custom template into a temp dir and compile against it
        let tmp_dir = std::env::temp_dir().join("vstruc_custom_tmpl_test");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let custom = ChannelTemplate {
            id: "huixian_food".into(),
            name: "回县好滋味美食频道".into(),
            description: "自定义复古县城美食广告频道".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::WarmCableTv,
            custom_fx: vec![],
            default_theme: SlideTheme::TemplateCustom,
            palette: TemplatePalette {
                bg: Rgba::rgb(175, 32, 18),
                fg: Rgba::rgb(255, 250, 230),
                accent: Rgba::rgb(255, 214, 68),
                border: Rgba::rgb(245, 198, 52),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: Some(StationBugOverlay {
                text: "回县电视台".into(),
                logo: None,
                color: Rgba::WHITE,
                shadow_color: Rgba::BLACK,
            }),
            disclaimer_tag: Some(DisclaimerOverlay {
                text: "本片含惊悚恐怖虚构内容请谨慎观看！".into(),
                color: Rgba::WHITE,
                shadow_color: Rgba::BLACK,
            }),
            bottom_ticker: None,
            frame_style: FrameStyle::DoubleGold,
            audio_beds: vec![],
            recommended_scenes: vec!["tv_broadcast".into(), "cable_schedule".into()],
            is_custom: true,
            source_path: None,
        };
        save_custom_template(&custom, &tmp_dir).unwrap();

        let script = AnalogTapeScript {
            pack: "analog-horror".into(),
            channel: "huixian_food".into(),
            meta: TapeMeta {
                title: "回县好滋味".into(),
                organization: "回县电视台".into(),
                year: "1997".into(),
                tape_id: "CH-02".into(),
                date_label: "1997/01/28".into(),
                seed: 1997,
            },
            video: TapeVideoConfig::default(),
            style: None,
            tv_overlay: None,
            voice: VoiceConfig::default(),
            beds: None,
            bgm: None,
            soundtracks: vec![],
            scenes: vec![
                AnalogScene::TvBroadcast {
                    id: "tv1".into(),
                    background_image: None,
                    corrupt_background_image: None,
                    background_video: None,
                    corrupt_background_video: None,
                    trim_start_sec: 0.0,
                    speed: 1.0,
                    video_audio_gain: None,
                    video_overlays: vec![],
                    foreground_image: None,
                    corrupt_foreground_image: None,
                    foreground_placement: ForegroundPlacement::Left,
                    badge: Some("回县好滋味".into()),
                    headline: Some("迎春特辑：老街肉丸汤".into()),
                    subline: Some("欢迎各位居民前来品尝".into()),
                    corrupt_at: 0.6,
                    corrupt_headline: Some("不要问肉是从哪里来的。".into()),
                    theme: None,
                    narration: None,
                    duration_sec: Some(4.0),
                    sub_bass_hit: true,
                    audio: vec![],
                },
                AnalogScene::CableSchedule {
                    id: "epg1".into(),
                    channel_header: "回县有线点播台".into(),
                    clock_label: Some("00:42".into()),
                    rows: vec![ScheduleRow {
                        time: "00:45".into(),
                        title: "回县好滋味（重播）".into(),
                        tag: Some("CH-02".into()),
                        highlight: true,
                    }],
                    corrupt_row_index: Some(0),
                    corrupt_at: 0.6,
                    corrupt_row_text: Some("【它正在厨房里等你】".into()),
                    hotline_footer: Some("热线：168-99404".into()),
                    narration: None,
                    duration_sec: Some(3.5),
                    audio: vec![],
                },
            ],
        };

        let timeline = compile_analog_script_with_search_dirs(&script, &[tmp_dir.clone()]).unwrap();
        let _ = std::fs::remove_dir_all(&tmp_dir);
        assert_eq!(timeline.spec.width, 960);
        assert_eq!(timeline.spec.fps, 30);
        assert_eq!(timeline.clips.len(), 2);
        // WarmCableTv produces ColorGrade + Vhs + Crt = 3 global effects
        assert_eq!(timeline.global_fx.len(), 3);
    }

    #[test]
    fn compiles_all_5_new_analog_horror_channels_and_scenes() {
        for ch in [
            "camcorder_dv",
            "uncanny_archive",
            "midnight_signal",
            "clinical_reel",
            "peephole_cam",
        ] {
            let script = AnalogTapeScript {
                pack: "analog-horror".into(),
                channel: ch.into(),
                meta: TapeMeta {
                    title: "TEST".into(),
                    organization: "ARCHIVE".into(),
                    year: "1999".into(),
                    tape_id: "T-01".into(),
                    date_label: "1999/11/04".into(),
                    seed: 1999,
                },
                video: TapeVideoConfig::default(),
                style: None,
                tv_overlay: None,
                voice: VoiceConfig::default(),
                beds: None,
                bgm: None,
                soundtracks: vec![],
                scenes: vec![
                    AnalogScene::CamcorderPov {
                        id: "dv1".into(),
                        status_label: "REC".into(),
                        tape_mode: "SP NIGHTSHOT".into(),
                        battery_pct: 14,
                        date_label: None,
                        start_time: "02:17:04".into(),
                        timecode_mode: TimecodeMode::Normal,
                        image: None,
                        corrupt_image: None,
                        video: None,
                        corrupt_video: None,
                        trim_start_sec: 0.0,
                        speed: 1.0,
                        video_audio_gain: None,
                        corrupt_at: 0.6,
                        caption: Some("走廊尽头有人站着".into()),
                        corrupt_caption: Some("不要关掉夜视灯".into()),
                        narration: None,
                        duration_sec: Some(3.0),
                        audio: vec![],
                    },
                    AnalogScene::UncannyPortrait {
                        id: "up1".into(),
                        case_tag: Some("CASE 04-B // SUBJECT".into()),
                        image: None,
                        corrupt_image: None,
                        corrupt_at: 0.55,
                        censor_eyes: true,
                        censor_y: 0.36,
                        prompt_text: Some("你认识这张脸吗？".into()),
                        corrupt_text: Some("它刚才就在你窗外。".into()),
                        zoom_start: 1.0,
                        zoom_end: 1.08,
                        narration: None,
                        duration_sec: Some(3.0),
                        audio: vec![],
                    },
                    AnalogScene::ClinicalTest {
                        id: "ct1".into(),
                        plate_code: "PLATE 04".into(),
                        title: Some("认知测试".into()),
                        specimen_image: None,
                        corrupt_specimen: None,
                        question: "图中共有几个人？".into(),
                        corrupt_question: Some("你身后站着的是谁？".into()),
                        choices: vec!["A. 1人".into(), "B. 2人".into(), "C. 0人".into()],
                        corrupt_at: 0.65,
                        theme: None,
                        projector_click: true,
                        narration: None,
                        duration_sec: Some(3.5),
                        audio: vec![],
                    },
                ],
            };
            let tl = compile_analog_script(&script).unwrap();
            assert_eq!(tl.clips.len(), 3);
            assert!(!tl.global_fx.is_empty(), "channel {ch} must have global_fx");
            assert!(
                !tl.audio_beds.is_empty(),
                "channel {ch} must have audio_beds"
            );
        }
    }
}
