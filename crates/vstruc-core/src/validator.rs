use crate::ir::{AudioSource, DurationSpec, Layer, Timeline};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: DiagnosticSeverity,
    pub code: String,
    pub clip_id: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationReport {
    pub ok: bool,
    pub clip_count: usize,
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
}

pub fn validate_timeline(timeline: &Timeline, base_dir: Option<&Path>) -> ValidationReport {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if timeline.spec.width == 0 || timeline.spec.height == 0 {
        errors.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            code: "INVALID_RESOLUTION".into(),
            clip_id: None,
            message: format!(
                "Invalid resolution {}x{}",
                timeline.spec.width, timeline.spec.height
            ),
            hint: Some("Use positive even dimensions such as 960x720.".into()),
        });
    } else if timeline.spec.width % 2 != 0 || timeline.spec.height % 2 != 0 {
        errors.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            code: "ODD_RESOLUTION".into(),
            clip_id: None,
            message: format!(
                "Resolution {}x{} must have even width and height for yuv420p H.264 encoding",
                timeline.spec.width, timeline.spec.height
            ),
            hint: Some("Round width and height to multiples of 2.".into()),
        });
    }

    if timeline.spec.fps == 0 || timeline.spec.fps > 120 {
        errors.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            code: "INVALID_FPS".into(),
            clip_id: None,
            message: format!(
                "FPS {} is out of supported range [1..120]",
                timeline.spec.fps
            ),
            hint: Some("Use 30 fps for VHS/broadcast style or 15 fps for draft.".into()),
        });
    }

    if timeline.clips.is_empty() {
        errors.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            code: "EMPTY_TIMELINE".into(),
            clip_id: None,
            message: "Timeline contains zero clips".into(),
            hint: Some("Add at least one clip or scene.".into()),
        });
    }

    let mut seen_ids = std::collections::HashSet::new();

    for clip in &timeline.clips {
        if !seen_ids.insert(clip.id.clone()) {
            warnings.push(Diagnostic {
                severity: DiagnosticSeverity::Warning,
                code: "DUPLICATE_CLIP_ID".into(),
                clip_id: Some(clip.id.clone()),
                message: format!("Duplicate clip id '{}'", clip.id),
                hint: Some("Give every clip a unique id for unambiguous diagnostics.".into()),
            });
        }

        match &clip.duration {
            DurationSpec::Fixed { seconds } if *seconds <= 0.0 => {
                errors.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: "NON_POSITIVE_DURATION".into(),
                    clip_id: Some(clip.id.clone()),
                    message: format!("Clip duration {}s must be > 0", seconds),
                    hint: None,
                });
            }
            DurationSpec::Frames { frames } if *frames == 0 => {
                errors.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: "ZERO_FRAMES".into(),
                    clip_id: Some(clip.id.clone()),
                    message: "Clip frame count must be >= 1".into(),
                    hint: None,
                });
            }
            DurationSpec::AutoAudio { min_sec, .. } if *min_sec <= 0.0 => {
                errors.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: "NON_POSITIVE_MIN_DURATION".into(),
                    clip_id: Some(clip.id.clone()),
                    message: "AutoAudio min_sec must be > 0".into(),
                    hint: None,
                });
            }
            _ => {}
        }

        if let Some(cam) = &clip.camera {
            if !cam.valid_keys() {
                errors.push(Diagnostic{severity:DiagnosticSeverity::Error,code:"INVALID_CAMERA_KEYS".into(),clip_id:Some(clip.id.clone()),message:"Expected >=2 strictly increasing keyframes, at/cx/cy in 0..1 and zoom in 1..6".into(),hint:None});
            }
            if !cam.start_zoom.is_finite()
                || !cam.end_zoom.is_finite()
                || cam.start_zoom < 1.0
                || cam.end_zoom < 1.0
                || cam.start_zoom > 6.0
                || cam.end_zoom > 6.0
            {
                errors.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: "INVALID_CAMERA_ZOOM".into(),
                    clip_id: Some(clip.id.clone()),
                    message: format!(
                        "Camera2d zoom ({:.2} -> {:.2}) must be within [1.0..6.0]",
                        cam.start_zoom, cam.end_zoom
                    ),
                    hint: Some("Use zoom >= 1.0 (e.g. 1.0 full desktop, 1.8-2.2 closeup).".into()),
                });
            }
        }

        for layer in &clip.layers {
            match layer {
                Layer::Image { path, .. } => {
                    let resolved = resolve_path(path, base_dir);
                    if !resolved.exists() {
                        errors.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            code: "MISSING_IMAGE".into(),
                            clip_id: Some(clip.id.clone()),
                            message: format!("Image/SVG file not found: {}", resolved.display()),
                            hint: Some(
                                "Check the path relative to the script directory (supports .png, .jpg, .webp, .svg)."
                                    .into(),
                            ),
                        });
                    } else if let Some(ext) = resolved.extension().and_then(|e| e.to_str()) {
                        let ext_lower = ext.to_ascii_lowercase();
                        match ext_lower.as_str() {
                            "svg" => {
                                match std::fs::read_to_string(&resolved) {
                                    Ok(content) if content.contains("<svg") => {}
                                    Ok(_) => errors.push(Diagnostic {
                                        severity: DiagnosticSeverity::Error,
                                        code: "INVALID_SVG".into(),
                                        clip_id: Some(clip.id.clone()),
                                        message: format!(
                                            "File does not appear to contain a valid <svg> root: {}",
                                            resolved.display()
                                        ),
                                        hint: Some(
                                            "Ensure the generated SVG file has a valid <svg ...>...</svg> element."
                                                .into(),
                                        ),
                                    }),
                                    Err(err) => errors.push(Diagnostic {
                                        severity: DiagnosticSeverity::Error,
                                        code: "UNREADABLE_SVG".into(),
                                        clip_id: Some(clip.id.clone()),
                                        message: format!(
                                            "Cannot read SVG {}: {err}",
                                            resolved.display()
                                        ),
                                        hint: None,
                                    }),
                                }
                            }
                            "png" | "jpg" | "jpeg" | "webp" => {}
                            other => {
                                warnings.push(Diagnostic {
                                    severity: DiagnosticSeverity::Warning,
                                    code: "UNSUPPORTED_IMAGE_EXT".into(),
                                    clip_id: Some(clip.id.clone()),
                                    message: format!(
                                        "Unrecognized image extension '.{other}' on {}",
                                        resolved.display()
                                    ),
                                    hint: Some("Use .png, .jpg, .webp, or .svg.".into()),
                                });
                            }
                        }
                    }
                }
                Layer::Video {
                    path,
                    trim_start_sec,
                    speed,
                    ..
                } => {
                    let resolved = resolve_path(path, base_dir);
                    if !resolved.exists() {
                        errors.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            code: "MISSING_VIDEO".into(),
                            clip_id: Some(clip.id.clone()),
                            message: format!("Video file not found: {}", resolved.display()),
                            hint: Some(
                                "Check the path relative to the script directory (supports .mp4, .mov, .webm, .mkv, .avi, .gif)."
                                    .into(),
                            ),
                        });
                    } else if let Some(ext) = resolved.extension().and_then(|e| e.to_str()) {
                        let ext_lower = ext.to_ascii_lowercase();
                        match ext_lower.as_str() {
                            "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" | "gif" => {}
                            other => {
                                warnings.push(Diagnostic {
                                    severity: DiagnosticSeverity::Warning,
                                    code: "UNSUPPORTED_VIDEO_EXT".into(),
                                    clip_id: Some(clip.id.clone()),
                                    message: format!(
                                        "Unrecognized video extension '.{other}' on {}",
                                        resolved.display()
                                    ),
                                    hint: Some(
                                        "Use .mp4, .mov, .webm, .mkv, .avi, or .gif.".into(),
                                    ),
                                });
                            }
                        }
                    }
                    if *speed <= 0.0 || !speed.is_finite() {
                        errors.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            code: "INVALID_VIDEO_SPEED".into(),
                            clip_id: Some(clip.id.clone()),
                            message: format!("Video speed {} must be > 0", speed),
                            hint: Some(
                                "Use 1.0 for normal speed, 0.5 for eerie slow-motion.".into(),
                            ),
                        });
                    }
                    if *trim_start_sec < 0.0 || !trim_start_sec.is_finite() {
                        errors.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            code: "INVALID_VIDEO_TRIM".into(),
                            clip_id: Some(clip.id.clone()),
                            message: format!(
                                "Video trim_start_sec {} must be >= 0",
                                trim_start_sec
                            ),
                            hint: None,
                        });
                    }
                }
                Layer::TextBox {
                    text,
                    rect,
                    font_size,
                    line_height,
                    clip_rect,
                    ..
                } => {
                    if clip_rect.is_some() {
                        continue;
                    }
                    let box_w = rect.w * timeline.spec.width as f32;
                    let box_h = rect.h * timeline.spec.height as f32;
                    if box_w > 0.0 && box_h > 0.0 && *font_size > 0.0 {
                        // Conservative CJK glyph width ~= font_size * 1.02
                        let chars_per_line = (box_w / (*font_size * 1.02)).floor().max(1.0);
                        let max_lines = (box_h / (*font_size * (*line_height))).floor().max(1.0);
                        let estimated_lines: f32 = text
                            .lines()
                            .map(|l| {
                                let weighted: f32 = l
                                    .chars()
                                    .map(|c| if c.is_ascii() { 0.58 } else { 1.02 })
                                    .sum();
                                (weighted / chars_per_line).ceil().max(1.0)
                            })
                            .sum();
                        if estimated_lines > max_lines + 0.5 {
                            warnings.push(Diagnostic {
                                severity: DiagnosticSeverity::Warning,
                                code: "TEXT_OVERFLOW_RISK".into(),
                                clip_id: Some(clip.id.clone()),
                                message: format!(
                                    "Text may overflow box (est. {:.0} lines > {:.0} max lines)",
                                    estimated_lines, max_lines
                                ),
                                hint: Some(
                                    "Shorten text or reduce font_size for clean 4:3 readability."
                                        .into(),
                                ),
                            });
                        }
                    }
                }
                Layer::SvgInline { svg, .. } => {
                    if !svg.contains("<svg") {
                        errors.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            code: "INVALID_INLINE_SVG".into(),
                            clip_id: Some(clip.id.clone()),
                            message: "SvgInline markup does not contain a <svg root element".into(),
                            hint: Some("Provide valid inline <svg ...>...</svg> markup.".into()),
                        });
                    }
                }
                Layer::ProgressBar {
                    progress_start,
                    progress_end,
                    ..
                } => {
                    if !progress_start.is_finite() || !progress_end.is_finite() {
                        errors.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            code: "INVALID_PROGRESS_BAR".into(),
                            clip_id: Some(clip.id.clone()),
                            message: "ProgressBar progress values must be finite".into(),
                            hint: None,
                        });
                    }
                }
                Layer::Cursor {
                    move_start,
                    move_end,
                    ..
                } => {
                    if *move_start < 0.0 || *move_end > 1.001 || *move_end < *move_start {
                        warnings.push(Diagnostic {
                            severity: DiagnosticSeverity::Warning,
                            code: "SUSPECT_CURSOR_TIMING".into(),
                            clip_id: Some(clip.id.clone()),
                            message: format!(
                                "Cursor move window [{:.2}..{:.2}] is out of order or outside [0..1]",
                                move_start, move_end
                            ),
                            hint: None,
                        });
                    }
                }
                Layer::Scene3d { scene, .. } => {
                    if let Some(hdri) = &scene.environment.hdri_path {
                        let resolved = resolve_path(hdri, base_dir);
                        if !resolved.exists() {
                            errors.push(Diagnostic {
                                severity: DiagnosticSeverity::Error,
                                code: "MISSING_3D_HDRI".into(),
                                clip_id: Some(clip.id.clone()),
                                message: format!("3D HDRI environment map not found: {}", resolved.display()),
                                hint: Some("Provide a valid Radiance .hdr file or remove hdri_path to use the built-in physical sky.".into()),
                            });
                        }
                    }
                    if let Some(lut) = &scene.post.lut_path {
                        let resolved = resolve_path(lut, base_dir);
                        if !resolved.exists() {
                            errors.push(Diagnostic {
                                severity: DiagnosticSeverity::Error,
                                code: "MISSING_3D_LUT".into(),
                                clip_id: Some(clip.id.clone()),
                                message: format!("3D LUT .cube file not found: {}", resolved.display()),
                                hint: Some("Provide a valid Adobe/DaVinci .cube 3D LUT file or remove lut_path.".into()),
                            });
                        }
                    }
                    if scene.camera.near <= 0.0 || scene.camera.far <= scene.camera.near {
                        errors.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            code: "INVALID_3D_CAMERA_CLIP".into(),
                            clip_id: Some(clip.id.clone()),
                            message: format!(
                                "3D camera clip planes near={} far={} are invalid",
                                scene.camera.near, scene.camera.far
                            ),
                            hint: Some(
                                "Ensure 0 < near < far (e.g., near: 0.1, far: 250.0).".into(),
                            ),
                        });
                    }
                    for pair in scene.camera.keyframes.windows(2) {
                        if pair[1].at <= pair[0].at {
                            errors.push(Diagnostic {
                                severity: DiagnosticSeverity::Error,
                                code: "UNORDERED_3D_CAMERA_KEYS".into(),
                                clip_id: Some(clip.id.clone()),
                                message: format!(
                                    "3D camera keyframes must have strictly increasing `at` values ({:.3} -> {:.3})",
                                    pair[0].at, pair[1].at
                                ),
                                hint: None,
                            });
                            break;
                        }
                    }
                    for obj in scene.world_objects.iter().chain(scene.objects.iter()) {
                        match obj {
                            crate::scene3d::Object3dSpec::Gltf { path, .. } => {
                                let resolved = resolve_path(path, base_dir);
                                if !resolved.exists() {
                                    errors.push(Diagnostic {
                                        severity: DiagnosticSeverity::Error,
                                        code: "MISSING_3D_GLTF".into(),
                                        clip_id: Some(clip.id.clone()),
                                        message: format!("3D glTF/GLB asset not found: {}", resolved.display()),
                                        hint: Some("Check the .glb/.gltf path relative to the script directory.".into()),
                                    });
                                }
                            }
                            crate::scene3d::Object3dSpec::Primitive { material, .. }
                            | crate::scene3d::Object3dSpec::Parametric { material, .. } => {
                                for tex in [
                                    &material.albedo_map,
                                    &material.normal_map,
                                    &material.roughness_metallic_map,
                                ]
                                .into_iter()
                                .flatten()
                                {
                                    let resolved = resolve_path(tex, base_dir);
                                    if !resolved.exists() {
                                        errors.push(Diagnostic {
                                            severity: DiagnosticSeverity::Error,
                                            code: "MISSING_3D_TEXTURE".into(),
                                            clip_id: Some(clip.id.clone()),
                                            message: format!(
                                                "3D PBR texture not found: {}",
                                                resolved.display()
                                            ),
                                            hint: None,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        for ev in &clip.audio_events {
            match &ev.source {
                AudioSource::File { path, .. } => {
                    let resolved = resolve_path(path, base_dir);
                    if !resolved.exists() {
                        errors.push(Diagnostic {
                            severity: DiagnosticSeverity::Error,
                            code: "MISSING_AUDIO".into(),
                            clip_id: Some(clip.id.clone()),
                            message: format!("Audio file not found: {}", resolved.display()),
                            hint: None,
                        });
                    }
                }
                AudioSource::Tone(spec) if spec.duration_sec <= 0.0 => {
                    errors.push(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        code: "INVALID_TONE_DURATION".into(),
                        clip_id: Some(clip.id.clone()),
                        message: format!("Tone duration {}s must be > 0", spec.duration_sec),
                        hint: None,
                    });
                }
                AudioSource::Music(score) if score.notes.is_empty() => {
                    warnings.push(Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        code: "EMPTY_MUSIC_SCORE".into(),
                        clip_id: Some(clip.id.clone()),
                        message: "Music score has zero notes".into(),
                        hint: Some(
                            "Add shorthand notes such as [\"C4:1\", \"E4:1\", \"G4:2\"].".into(),
                        ),
                    });
                }
                _ => {}
            }
        }
    }

    for (idx, tr) in timeline.audio_tracks.iter().enumerate() {
        if let AudioSource::File { path, .. } = &tr.source {
            let resolved = resolve_path(path, base_dir);
            if !resolved.exists() {
                errors.push(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: "MISSING_AUDIO_TRACK".into(),
                    clip_id: tr.id.clone().or_else(|| Some(format!("audio_track_{idx}"))),
                    message: format!("Audio track file not found: {}", resolved.display()),
                    hint: None,
                });
            }
        }
    }

    ValidationReport {
        ok: errors.is_empty(),
        clip_count: timeline.clips.len(),
        errors,
        warnings,
    }
}

fn resolve_path(path: &Path, base_dir: Option<&Path>) -> std::path::PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Some(base) = base_dir {
        base.join(path)
    } else {
        path.to_path_buf()
    }
}
