//! Compiles declarative `Cinema3dScript` YAML into universal `vstruc_core::Timeline` IR.

use crate::schema::Cinema3dScript;
use anyhow::{bail, Result};
use vstruc_core::{
    AudioEvent, AudioSource, Clip, DurationSpec, Environment3dSpec, Layer, NormRect, Post3dSpec,
    ReadingRole, Rgba, Scene3dLayerSpec, TextAlign, Timeline, VideoSpec,
};

pub fn compile_cinema3d_script(script: &Cinema3dScript) -> Result<Timeline> {
    let mut clips = Vec::with_capacity(script.shots.len());
    let mut cumulative_time_sec = 0.0f32;

    for (idx, shot) in script.shots.iter().enumerate() {
        let world_ref: Option<(&str, &crate::schema::Cinema3dWorld)> =
            if let Some(wid) = &shot.world {
                match script.worlds.get(wid) {
                    Some(w) => Some((wid.as_str(), w)),
                    None => bail!(
                        "Shot '{}' references unknown world '{}'. Define it under top-level `worlds:`.",
                        shot.id,
                        wid
                    ),
                }
            } else {
                None
            };

        let world_id = world_ref.map(|(id, _)| id.to_string());
        let world_preset = shot
            .world_preset
            .clone()
            .or_else(|| world_ref.and_then(|(_, w)| w.world_preset.clone()));
        let environment = shot
            .environment
            .clone()
            .or_else(|| world_ref.and_then(|(_, w)| w.environment.clone()))
            .unwrap_or_else(Environment3dSpec::default);
        let post = shot
            .post
            .clone()
            .or_else(|| world_ref.and_then(|(_, w)| w.post.clone()))
            .unwrap_or_else(Post3dSpec::default);
        let dynamic_shadow_radius = shot
            .dynamic_shadow_radius
            .or_else(|| world_ref.and_then(|(_, w)| w.dynamic_shadow_radius));

        // Lights: explicit shot.lights overrides world.lights; add_lights appends onto base lights.
        let mut lights = if !shot.lights.is_empty() {
            shot.lights.clone()
        } else if let Some((_, w)) = world_ref {
            w.lights.clone()
        } else {
            Vec::new()
        };
        lights.extend(shot.add_lights.iter().cloned());

        // Shared world objects vs shot-local delta objects
        let world_objects = world_ref
            .map(|(_, w)| w.objects.clone())
            .unwrap_or_default();
        let mut objects = shot.objects.clone();
        objects.extend(shot.add_objects.iter().cloned());

        // Combine VFX: script -> world -> shot (or replace if replace_vfx == true)
        let mut vfx = Vec::new();
        if !shot.replace_vfx {
            vfx.extend(script.vfx.iter().cloned());
            if let Some((_, w)) = world_ref {
                vfx.extend(w.vfx.iter().cloned());
            }
        }
        vfx.extend(shot.vfx.iter().cloned());

        let shot_duration_sec = shot.duration.max(0.2);
        let time_offset_sec = if script.continuous_time {
            cumulative_time_sec
        } else {
            0.0
        };

        let mut layers = Vec::new();
        let scene_spec = Scene3dLayerSpec {
            backend: shot.backend.unwrap_or(script.backend),
            quality: shot.quality.unwrap_or(script.quality),
            world_id,
            world_preset,
            environment,
            camera: shot.camera.clone(),
            lights,
            world_objects,
            objects,
            post,
            post_end: shot.post_end.clone(),
            pathtrace: shot
                .pathtrace
                .clone()
                .unwrap_or_else(|| script.pathtrace.clone()),
            vfx,
            time_offset_sec,
            dynamic_shadow_radius,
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

        // 4. Optional shot-level editorial title overlay
        if let Some(title) = &shot.title_overlay {
            layers.push(make_title_layer(title.clone(), 0.08, 0.92));
        }

        // 5. Optional shot-level lower-third cinema subtitle
        let sub_y = if script.letterbox { 0.80 } else { 0.84 };
        if let Some(sub) = &shot.subtitle {
            layers.push(make_subtitle_layer(sub.clone(), sub_y, 0.0, 1.0));
        }

        // 6. Audio events + optional shot-level TTS narration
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

        // 7. M5: Long-take timed beats (multi-subtitle + timed narration + SFX inside one shot)
        let mut min_beats_end = shot_duration_sec;
        for beat in &shot.beats {
            let beat_start = beat.at_sec.max(0.0);
            let beat_dur = beat.duration.max(0.25);
            min_beats_end = min_beats_end.max(beat_start + beat_dur);
        }
        let eff_duration = if shot.beats.is_empty() {
            shot_duration_sec
        } else {
            min_beats_end.max(shot_duration_sec)
        };

        for beat in &shot.beats {
            let beat_start = beat.at_sec.max(0.0);
            let beat_dur = beat.duration.max(0.25);
            let vs = (beat_start / eff_duration).clamp(0.0, 0.995);
            let ve = ((beat_start + beat_dur) / eff_duration).clamp(vs + 0.005, 1.0);

            if let Some(title) = &beat.title_overlay {
                layers.push(make_title_layer(title.clone(), vs, ve));
            }
            if let Some(sub) = &beat.subtitle {
                layers.push(make_subtitle_layer(sub.clone(), sub_y, vs, ve));
            }
            if let Some(narr) = &beat.narration {
                if !narr.trim().is_empty() {
                    audio_events.push(AudioEvent {
                        offset_sec: beat_start,
                        gain: 1.0,
                        source: AudioSource::Tts {
                            text: narr.clone(),
                            voice: beat
                                .narration_voice
                                .clone()
                                .or_else(|| shot.narration_voice.clone()),
                            rate: beat
                                .narration_rate
                                .clone()
                                .or_else(|| shot.narration_rate.clone()),
                            provider: None,
                        },
                        fx: Default::default(),
                        allow_tail_bleed: false,
                        duck_under_speech: None,
                    });
                }
            }
            for ev in &beat.audio_events {
                let mut shifted = ev.clone();
                shifted.offset_sec += beat_start;
                audio_events.push(shifted);
            }
        }

        let has_any_narration =
            shot.narration.is_some() || shot.beats.iter().any(|b| b.narration.is_some());
        let duration = if shot.auto_audio && has_any_narration {
            DurationSpec::AutoAudio {
                pad_before: 0.25,
                pad_after: 0.65,
                min_sec: eff_duration.max(1.5),
            }
        } else {
            DurationSpec::Fixed {
                seconds: eff_duration,
            }
        };

        cumulative_time_sec += eff_duration;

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

fn make_title_layer(text: String, visible_start: f32, visible_end: f32) -> Layer {
    Layer::TextBox {
        reading_role: Some(ReadingRole::Subtitle),
        text,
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
        visible_start,
        visible_end,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        highlight_bg: None,
    }
}

fn make_subtitle_layer(text: String, y: f32, visible_start: f32, visible_end: f32) -> Layer {
    Layer::TextBox {
        reading_role: Some(ReadingRole::Subtitle),
        text,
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
        visible_start,
        visible_end,
        clip_rect: None,
        scroll_y_start: 0.0,
        scroll_y_end: 0.0,
        highlight_bg: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Cinema3dShot;
    use std::collections::BTreeMap;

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
            continuous_time: false,
            worlds: BTreeMap::new(),
            asset_catalog: None,
            vfx: Vec::new(),
            letterbox: true,
            global_fx: Vec::new(),
            audio_beds: Vec::new(),
            audio_tracks: Vec::new(),
            audio_master: Default::default(),
            shots: vec![Cinema3dShot {
                id: "s01_alley".into(),
                duration: 4.5,
                world: None,
                world_preset: Some("rainy_alley_2008".into()),
                backend: None,
                quality: None,
                environment: None,
                camera: Default::default(),
                lights: Vec::new(),
                add_lights: Vec::new(),
                objects: Vec::new(),
                add_objects: Vec::new(),
                post: None,
                post_end: None,
                pathtrace: None,
                vfx: Vec::new(),
                replace_vfx: false,
                dynamic_shadow_radius: None,
                beats: Vec::new(),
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

    #[test]
    fn cinema3d_m5_shared_world_continuous_time_beats_and_vfx_compile() {
        let yaml = r#"
kind: cinema3d
title: "M5 Long Scene Test"
continuous_time: true
worlds:
  snow_plaza:
    environment:
      sky: night_overcast
      starfield_intensity: 0.8
      aurora_intensity: 0.5
    lights:
      - type: directional
        direction: [-0.3, -0.8, -0.4]
        intensity: 2.2
    objects:
      - type: primitive
        kind: plane
        scale: [40.0, 1.0, 40.0]
        material:
          procedural: packed_snow
    vfx:
      - kind: snowfall
        density: 0.9
shots:
  - id: s01_long_take
    world: snow_plaza
    duration: 12.0
    beats:
      - at_sec: 0.5
        duration: 4.0
        subtitle: "第一段旁白字幕"
        narration: "第一段旁白"
      - at_sec: 5.5
        duration: 4.5
        subtitle: "第二段旁白字幕"
        narration: "第二段旁白"
    vfx:
      - kind: ground_mist
        height: 0.3
  - id: s02_closeup
    world: snow_plaza
    duration: 5.0
    backend: pathtrace
"#;
        let script: Cinema3dScript = serde_yaml::from_str(yaml).expect("parse M5 yaml");
        let tl = compile_cinema3d_script(&script).expect("compile M5 yaml");
        assert_eq!(tl.clips.len(), 2);
        // Clip 1: Scene3d + 2 beat subtitles
        assert_eq!(tl.clips[0].layers.len(), 3);
        assert_eq!(tl.clips[0].audio_events.len(), 2);
        match &tl.clips[0].layers[0] {
            Layer::Scene3d { scene, .. } => {
                assert_eq!(scene.world_id.as_deref(), Some("snow_plaza"));
                assert_eq!(scene.world_objects.len(), 1);
                assert_eq!(scene.vfx.len(), 2);
                assert!((scene.time_offset_sec - 0.0).abs() < 1e-4);
                assert!((scene.environment.aurora_intensity - 0.5).abs() < 1e-4);
            }
            _ => panic!("expected Scene3d"),
        }
        match &tl.clips[1].layers[0] {
            Layer::Scene3d { scene, .. } => {
                assert_eq!(scene.world_id.as_deref(), Some("snow_plaza"));
                assert!((scene.time_offset_sec - 12.0).abs() < 1e-4);
                assert_eq!(scene.backend, vstruc_core::Render3dBackendKind::PathTrace);
            }
            _ => panic!("expected Scene3d"),
        }
    }
}
