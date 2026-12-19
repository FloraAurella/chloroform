use crate::ir::{AudioEvent, AudioSource, Clip, DurationSpec, Timeline};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedAudioEvent {
    pub clip_id: String,
    pub clip_index: usize,
    pub event_index: usize,
    pub clip_start_sec: f32,
    pub clip_end_sec: f32,
    pub start_sec: f32,
    pub duration_sec: f32,
    pub resolved_wav: Option<PathBuf>,
    pub event: AudioEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedClip {
    pub clip: Clip,
    pub start_frame: u32,
    pub end_frame: u32,
    pub frame_count: u32,
    pub start_sec: f32,
    pub duration_sec: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedTimeline {
    pub timeline: Timeline,
    pub clips: Vec<ResolvedClip>,
    pub audio_events: Vec<ResolvedAudioEvent>,
    pub total_frames: u32,
    pub total_duration_sec: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioOverlapIssue {
    pub kind: String,
    pub clip_id: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AudioTimelineAudit {
    pub tts_overlaps: usize,
    pub clamped_clip_events: usize,
    pub issues: Vec<AudioOverlapIssue>,
}

/// Key identifying a specific audio event: `(clip_id, event_index)`.
pub type AudioEventKey = (String, usize);

#[derive(Debug, Clone)]
pub struct ProbedAudio {
    pub duration_sec: f32,
    pub wav_path: Option<PathBuf>,
}

/// Audits a resolved timeline for TTS overlaps or audio events exceeding clip boundaries.
pub fn audit_audio_timeline(resolved: &ResolvedTimeline) -> AudioTimelineAudit {
    let mut audit = AudioTimelineAudit::default();

    let mut tts_spans: Vec<(&str, f32, f32)> = Vec::new();
    for ev in &resolved.audio_events {
        let ev_end = ev.start_sec + ev.duration_sec;
        if matches!(ev.event.source, AudioSource::Tts { .. }) && ev.duration_sec > 0.01 {
            tts_spans.push((ev.clip_id.as_str(), ev.start_sec, ev_end));
        }
        if !ev.event.allow_tail_bleed && ev_end > ev.clip_end_sec + 0.08 {
            audit.clamped_clip_events += 1;
            audit.issues.push(AudioOverlapIssue {
                kind: "clamped_to_clip_end".into(),
                clip_id: ev.clip_id.clone(),
                detail: format!(
                    "event[{}] ({:.2}s..{:.2}s) smoothly faded at clip end {:.2}s",
                    ev.event_index, ev.start_sec, ev_end, ev.clip_end_sec
                ),
            });
        }
    }

    tts_spans.sort_by(|a, b| a.1.total_cmp(&b.1));
    for w in tts_spans.windows(2) {
        let (c1, _s1, e1) = w[0];
        let (c2, s2, _e2) = w[1];
        if e1 > s2 + 0.03 {
            audit.tts_overlaps += 1;
            audit.issues.push(AudioOverlapIssue {
                kind: "tts_overlap_guarded".into(),
                clip_id: c1.to_string(),
                detail: format!(
                    "TTS in '{}' (ends {:.2}s) would overlap '{}' (starts {:.2}s); vocal bus guard active",
                    c1, e1, c2, s2
                ),
            });
        }
    }

    audit
}

/// Resolves abstract clip durations (including `AutoAudio`) into exact frame spans.
pub fn resolve_timeline(
    timeline: Timeline,
    probed_audio: &HashMap<AudioEventKey, ProbedAudio>,
) -> ResolvedTimeline {
    let fps = timeline.spec.fps.max(1) as f32;
    let mut cursor_frame: u32 = 0;
    let mut resolved_clips = Vec::with_capacity(timeline.clips.len());
    let mut resolved_audio = Vec::new();

    for (clip_index, clip) in timeline.clips.iter().enumerate() {
        let has_tts = clip
            .audio_events
            .iter()
            .any(|ev| matches!(ev.source, AudioSource::Tts { .. }));

        let mut max_audio_end: f32 = 0.0;
        for (idx, ev) in clip.audio_events.iter().enumerate() {
            // When a clip has TTS narration, let speech drive AutoAudio length so decorative
            // ambient SFX (e.g. a 6s clock tick) don't artificially inflate clip duration.
            if has_tts && !matches!(ev.source, AudioSource::Tts { .. }) {
                continue;
            }
            let key = (clip.id.clone(), idx);
            let dur = probed_audio
                .get(&key)
                .map(|p| p.duration_sec)
                .unwrap_or_else(|| match &ev.source {
                    AudioSource::Synth { duration_sec, .. } => *duration_sec,
                    AudioSource::Tone(spec) => spec.duration_sec,
                    AudioSource::Music(score) => score.total_duration_sec(),
                    _ => 0.0,
                });
            let end = ev.offset_sec + dur;
            if end > max_audio_end {
                max_audio_end = end;
            }
        }

        let frame_count = match &clip.duration {
            DurationSpec::Frames { frames } => (*frames).max(1),
            DurationSpec::Fixed { seconds } => ((seconds * fps).round() as u32).max(1),
            DurationSpec::AutoAudio {
                pad_before,
                pad_after,
                min_sec,
            } => {
                let target_sec = if max_audio_end > 0.0 {
                    (max_audio_end + pad_before + pad_after).max(*min_sec)
                } else {
                    *min_sec
                };
                ((target_sec * fps).round() as u32).max(1)
            }
        };

        let start_frame = cursor_frame;
        let end_frame = start_frame + frame_count;
        let start_sec = start_frame as f32 / fps;
        let duration_sec = frame_count as f32 / fps;
        let clip_end_sec = start_sec + duration_sec;

        let pad_before_offset = match &clip.duration {
            DurationSpec::AutoAudio { pad_before, .. } => *pad_before,
            _ => 0.0,
        };

        for (idx, ev) in clip.audio_events.iter().enumerate() {
            let key = (clip.id.clone(), idx);
            let probed = probed_audio.get(&key);
            let dur = probed
                .map(|p| p.duration_sec)
                .unwrap_or_else(|| match &ev.source {
                    AudioSource::Synth { duration_sec, .. } => *duration_sec,
                    AudioSource::Tone(spec) => spec.duration_sec,
                    AudioSource::Music(score) => score.total_duration_sec(),
                    _ => 0.0,
                });
            let ev_offset = match &ev.source {
                AudioSource::Tts { .. } => ev.offset_sec + pad_before_offset,
                _ => ev.offset_sec,
            };
            resolved_audio.push(ResolvedAudioEvent {
                clip_id: clip.id.clone(),
                clip_index,
                event_index: idx,
                clip_start_sec: start_sec,
                clip_end_sec,
                start_sec: start_sec + ev_offset,
                duration_sec: dur,
                resolved_wav: probed.and_then(|p| p.wav_path.clone()),
                event: ev.clone(),
            });
        }

        resolved_clips.push(ResolvedClip {
            clip: clip.clone(),
            start_frame,
            end_frame,
            frame_count,
            start_sec,
            duration_sec,
        });

        cursor_frame = end_frame;
    }

    let total_frames = cursor_frame;
    let total_duration_sec = total_frames as f32 / fps;

    ResolvedTimeline {
        timeline,
        clips: resolved_clips,
        audio_events: resolved_audio,
        total_frames,
        total_duration_sec,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::*;

    #[test]
    fn resolves_auto_audio_duration_precisely() {
        let timeline = Timeline {
            spec: VideoSpec {
                fps: 30,
                ..Default::default()
            },
            clips: vec![
                Clip {
                    id: "c1".into(),
                    duration: DurationSpec::AutoAudio {
                        pad_before: 0.2,
                        pad_after: 0.3,
                        min_sec: 1.0,
                    },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![
                        AudioEvent {
                            offset_sec: 0.0,
                            gain: 1.0,
                            source: AudioSource::Tts {
                                text: "规则一".into(),
                                voice: None,
                                rate: None,
                                provider: None,
                            },
                            fx: AudioClipFx::default(),
                            allow_tail_bleed: false,
                            duck_under_speech: None,
                        },
                        // Decorative long SFX must NOT stretch TTS-driven clip duration
                        AudioEvent {
                            offset_sec: 0.0,
                            gain: 0.3,
                            source: AudioSource::Synth {
                                preset: SynthPreset::ClockTick,
                                duration_sec: 8.0,
                            },
                            fx: AudioClipFx::default(),
                            allow_tail_bleed: false,
                            duck_under_speech: None,
                        },
                    ],
                    mute_beds: false,
                    transition_in: None,
                    camera: None,
                },
                Clip {
                    id: "c2".into(),
                    duration: DurationSpec::Frames { frames: 3 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: true,
                    transition_in: None,
                    camera: None,
                },
            ],
            global_fx: vec![],
            audio_beds: vec![],
            audio_tracks: vec![],
            audio_master: AudioMasterConfig::default(),
        };

        let mut probed = HashMap::new();
        probed.insert(
            ("c1".into(), 0),
            ProbedAudio {
                duration_sec: 2.5,
                wav_path: None,
            },
        );
        probed.insert(
            ("c1".into(), 1),
            ProbedAudio {
                duration_sec: 8.0,
                wav_path: None,
            },
        );

        let resolved = resolve_timeline(timeline, &probed);
        // 2.5 + 0.2 + 0.3 = 3.0s -> 90 frames, plus 3 frames = 93 frames
        assert_eq!(resolved.clips[0].frame_count, 90);
        assert_eq!(resolved.clips[1].start_frame, 90);
        assert_eq!(resolved.clips[1].frame_count, 3);
        assert_eq!(resolved.total_frames, 93);

        let audit = audit_audio_timeline(&resolved);
        assert_eq!(audit.tts_overlaps, 0);
        assert_eq!(audit.clamped_clip_events, 1);
    }
}
