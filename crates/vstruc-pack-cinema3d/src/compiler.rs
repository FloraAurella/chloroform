//! Compiles declarative `Cinema3dScript` YAML into universal `vstruc_core::Timeline` IR.

use crate::schema::Cinema3dScript;
use anyhow::Result;
use vstruc_core::{
    AudioEvent, AudioSource, Clip, DurationSpec, Layer, NormRect, ReadingRole, Rgba,
    Scene3dLayerSpec, TextAlign, Timeline, VideoSpec,
};

pub fn compile_cinema3d_script(script: &Cinema3dScript) -> Result<Timeline> {
    let mut clips = Vec::with_capacity(script.shots.len());

    for (idx, shot) in script.shots.iter().enumerate() {
        let mut layers = Vec::new();
        let scene_spec = Scene3dLayerSpec {
            backend: shot.backend.unwrap_or(script.backend),
            quality: shot.quality.unwrap_or(script.quality),
            world_preset: shot.world_preset.clone(),
            environment: shot.environment.clone(),
            camera: shot.camera.clone(),
            lights: shot.lights.clone(),
            objects: shot.objects.clone(),
            post: shot.post.clone(),
            pathtrace: shot
                .pathtrace
                .clone()
                .unwrap_or_else(|| script.pathtrace.clone()),
            seed: script.seed.wrapping_add((idx as u64 + 1) * 7919),
        };

        // 1. Primary native GPU 3D layer
        layers.push(Layer::Scene3d {
            rect: NormRect::FULL,
            opacity: 1.0,
            scene: Box::new(scene_spec),
            visible_start: 0.0,
            visible_end: 1.0,
        });

        // 2. Optional 2.39:1 cinema letterbox mattes
        if script.letterbox {
            layers.push(Layer::SolidRect {
                rect: NormRect::new(0.0, 0.0, 1.0, 0.11),
                color: Rgba::BLACK,
                border_color: None,
                border_width: 0.0,
            });
            layers.push(Layer::SolidRect {
                rect: NormRect::new(0.0, 0.89, 1.0, 0.11),
                color: Rgba::BLACK,
                border_color: None,
                border_width: 0.0,
            });
        }

        // 3. Optional surveillance / camcorder timecode HUD
        if let Some(cam_label) = &shot.hud_camera_label {
            layers.push(Layer::TimecodeHud {
                camera_label: cam_label.clone(),
                date_label: shot
                    .hud_date_label
                    .clone()
                    .unwrap_or_else(|| "2008-05-12".into()),
                start_seconds: shot.hud_start_seconds.unwrap_or(23 * 3600 + 42 * 60),
                mode: shot.hud_mode,
                color: Rgba::rgb(232, 240, 236),
            });
        }

        // 4. Optional editorial title overlay
        if let Some(title) = &shot.title_overlay {
            layers.push(Layer::TextBox {
                reading_role: Some(ReadingRole::Subtitle),
                text: title.clone(),
                rect: NormRect::new(0.10, 0.40, 0.80, 0.20),
                font_size: 46.0,
                line_height: 1.35,
                color: Rgba::rgb(245, 244, 240),
                font_family: None,
                bold: true,
                align: TextAlign::Center,
                typewriter: None,
                redact_words: Vec::new(),
                corrupt: None,
                glow_color: None,
                glow_radius: 0,
                shadow_color: Some(Rgba::new(0, 0, 0, 210)),
                strikethrough: None,
                visible_start: 0.08,
                visible_end: 0.92,
                clip_rect: None,
                scroll_y_start: 0.0,
                scroll_y_end: 0.0,
                highlight_bg: None,
            });
        }

        // 5. Optional lower-third cinema subtitle
        if let Some(sub) = &shot.subtitle {
            let y = if script.letterbox { 0.80 } else { 0.84 };
            layers.push(Layer::TextBox {
                reading_role: Some(ReadingRole::Subtitle),
                text: sub.clone(),
                rect: NormRect::new(0.08, y, 0.84, 0.12),
                font_size: 28.0,
                line_height: 1.35,
                color: Rgba::rgb(246, 244, 238),
                font_family: None,
                bold: false,
                align: TextAlign::Center,
                typewriter: None,
                redact_words: Vec::new(),
                corrupt: None,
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

        // 6. Audio events + optional TTS narration
        let mut audio_events = shot.audio_events.clone();
        if let Some(narr) = &shot.narration {
            if !narr.trim().is_empty() {
                audio_events.push(AudioEvent {
                    offset_sec: 0.25,
                    gain: 1.0,
                    source: AudioSource::Tts {
                        text: narr.clone(),
                        voice: shot.narration_voice.clone(),
                        rate: shot.narration_rate.clone(),
                        provider: None,
                    },
                    fx: Default::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                });
            }
        }

        let duration = if shot.auto_audio && shot.narration.is_some() {
            DurationSpec::AutoAudio {
                pad_before: 0.25,
                pad_after: 0.65,
                min_sec: shot.duration.max(1.5),
            }
        } else {
            DurationSpec::Fixed {
                seconds: shot.duration.max(0.2),
            }
        };

        clips.push(Clip {
            id: shot.id.clone(),
            duration,
            layers,
            clip_fx: shot.clip_fx.clone(),
            audio_events,
            mute_beds: shot.mute_beds,
            transition_in: shot.transition_in,
            camera: None,
        });
    }

    Ok(Timeline {
        spec: VideoSpec {
            width: script.width,
            height: script.height,
            fps: script.fps,
            background: Rgba::BLACK,
            seed: script.seed,
            fonts_dir: None,
        },
        clips,
        global_fx: script.global_fx.clone(),
        audio_beds: script.audio_beds.clone(),
        audio_tracks: script.audio_tracks.clone(),
        audio_master: script.audio_master.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Cinema3dShot;

    #[test]
    fn cinema3d_script_compiles_to_timeline_with_scene3d_layer() {
        let script = Cinema3dScript {
            kind: "cinema3d".into(),
            title: "Rainy Alley Test".into(),
            width: 1280,
            height: 720,
            fps: 30,
            seed: 20080512,
            backend: Default::default(),
            quality: Default::default(),
            pathtrace: Default::default(),
            letterbox: true,
            global_fx: Vec::new(),
            audio_beds: Vec::new(),
            audio_tracks: Vec::new(),
            audio_master: Default::default(),
            shots: vec![Cinema3dShot {
                id: "s01_alley".into(),
                duration: 4.5,
                world_preset: Some("rainy_alley_2008".into()),
                backend: None,
                quality: None,
                environment: Default::default(),
                camera: Default::default(),
                lights: Vec::new(),
                objects: Vec::new(),
                post: Default::default(),
                pathtrace: None,
                subtitle: Some("雨夜的小巷。".into()),
                title_overlay: None,
                hud_camera_label: None,
                hud_date_label: None,
                hud_start_seconds: None,
                hud_mode: Default::default(),
                narration: None,
                narration_voice: None,
                narration_rate: None,
                auto_audio: false,
                clip_fx: Vec::new(),
                audio_events: Vec::new(),
                transition_in: None,
                mute_beds: false,
            }],
        };

        let tl = compile_cinema3d_script(&script).expect("compile cinema3d");
        assert_eq!(tl.clips.len(), 1);
        assert!(matches!(tl.clips[0].layers[0], Layer::Scene3d { .. }));
        // 1 Scene3d + 2 letterbox bars + 1 subtitle = 4 layers
        assert_eq!(tl.clips[0].layers.len(), 4);
    }

    #[test]
    fn cinema3d_yaml_compiles_parametric_shapes_and_pathtrace_spec() {
        let yaml = r#"
kind: cinema3d
title: "M4 Parametric Test"
width: 1280
height: 720
backend: pathtrace
pathtrace:
  spp: 24
  max_bounces: 8
  denoise: true
shots:
  - id: s01
    duration: 2.0
    lights:
      - type: area_rect
        pos: [1.5, 2.2, 1.0]
        target: [0.0, 0.8, 0.0]
        width: 1.4
        height: 1.0
        intensity: 20.0
    objects:
      - type: parametric
        shape:
          kind: lathe
          profile: [[0.0, 0.0], [0.06, 0.0], [0.01, 0.03], [0.05, 0.14]]
          segments: 48
        pos: [0.0, 0.8, 0.0]
        material:
          shading_model: clearcoat_glass
          ior: 1.52
          transmission: 0.95
      - type: parametric
        shape:
          kind: extrude
          polygon: [[-0.5, 0.0], [0.5, 0.0], [0.5, 1.0], [-0.5, 1.0]]
          depth: 0.2
          bevel: 0.02
        instances:
          - pos: [-1.0, 0.0, -1.0]
          - pos: [1.0, 0.0, -1.0]
"#;
        let script: Cinema3dScript = serde_yaml::from_str(yaml).expect("parse M4 yaml");
        let tl = compile_cinema3d_script(&script).expect("compile M4 yaml");
        assert_eq!(tl.clips.len(), 1);
        match &tl.clips[0].layers[0] {
            Layer::Scene3d { scene, .. } => {
                assert_eq!(scene.backend, vstruc_core::Render3dBackendKind::PathTrace);
                assert_eq!(scene.pathtrace.spp, Some(24));
                assert_eq!(scene.pathtrace.max_bounces, 8);
                assert_eq!(scene.lights.len(), 1);
                assert_eq!(scene.objects.len(), 2);
            }
            _ => panic!("expected Scene3d layer"),
        }
    }
}
