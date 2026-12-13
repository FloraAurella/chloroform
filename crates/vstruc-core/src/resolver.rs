use crate::ir::{AudioEvent, Clip, DurationSpec, Timeline};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedAudioEvent {
    pub clip_id: String,
    pub event_index: usize,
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

/// Key identifying a specific audio event: `(clip_id, event_index)`.
pub type AudioEventKey = (String, usize);

#[derive(Debug, Clone)]
pub struct ProbedAudio {
    pub duration_sec: f32,
    pub wav_path: Option<PathBuf>,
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

    for clip in &timeline.clips {
        let mut max_audio_end: f32 = 0.0;
        for (idx, ev) in clip.audio_events.iter().enumerate() {
            let key = (clip.id.clone(), idx);
            let dur = probed_audio
                .get(&key)
                .map(|p| p.duration_sec)
                .unwrap_or_else(|| match &ev.source {
                    crate::AudioSource::Synth { duration_sec, .. } => *duration_sec,
                    crate::AudioSource::Tone(spec) => spec.duration_sec,
                    crate::AudioSource::Music(score) => score.total_duration_sec(),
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

        let pad_before_offset = match &clip.duration {
            DurationSpec::AutoAudio { pad_before, .. } => *pad_before,
            _ => 0.0,
        };

        for (idx, ev) in clip.audio_events.iter().enumerate() {
            let key = (clip.id.clone(), idx);
            let probed = probed_audio.get(&key);
            let dur = probed.map(|p| p.duration_sec).unwrap_or_else(|| match &ev.source {
                crate::AudioSource::Synth { duration_sec, .. } => *duration_sec,
                crate::AudioSource::Tone(spec) => spec.duration_sec,
                crate::AudioSource::Music(score) => score.total_duration_sec(),
                _ => 0.0,
            });
            let ev_offset = match &ev.source {
                crate::AudioSource::Tts { .. } => ev.offset_sec + pad_before_offset,
                _ => ev.offset_sec,
            };
            resolved_audio.push(ResolvedAudioEvent {
                clip_id: clip.id.clone(),
                event_index: idx,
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
                    audio_events: vec![AudioEvent {
                        offset_sec: 0.0,
                        gain: 1.0,
                        source: AudioSource::Tts {
                            text: "规则一".into(),
                            voice: None,
                            rate: None,
                            provider: None,
                        },
                        fx: AudioClipFx::default(),
                    }],
                    mute_beds: false,
                    transition_in: None,
                },
                Clip {
                    id: "c2".into(),
                    duration: DurationSpec::Frames { frames: 3 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: true,
                    transition_in: None,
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

        let resolved = resolve_timeline(timeline, &probed);
        // 2.5 + 0.2 + 0.3 = 3.0s -> 90 frames, plus 3 frames = 93 frames
        assert_eq!(resolved.clips[0].frame_count, 90);
        assert_eq!(resolved.clips[1].start_frame, 90);
        assert_eq!(resolved.clips[1].frame_count, 3);
        assert_eq!(resolved.total_frames, 93);
    }
}
