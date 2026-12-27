use crate::bgm_library::{loop_pcm_with_crossfade, synth_builtin_bgm};
use crate::dsp::{apply_audio_fx_chain, soft_limit_master};
use crate::music::synth_music_score;
use crate::synth::{synth_bed, synth_preset, synth_tone};
use crate::tts::read_wav_stereo_f32;
use anyhow::{Context, Result};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use serde::{Deserialize, Serialize};
use std::path::Path;
use vstruc_core::{AudioScoreDocument, AudioSource, BedKind, ResolvedTimeline, SynthPreset};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioInspectReport {
    pub path: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_sec: f32,
    pub peak_linear: f32,
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    pub clipping_samples: usize,
    pub silent: bool,
}

/// Returns true if a clip-level non-TTS audio source should gently duck while TTS is speaking.
fn default_duck_under_speech(source: &AudioSource) -> bool {
    match source {
        AudioSource::Tts { .. } => false,
        AudioSource::Music(_) | AudioSource::Tone(_) | AudioSource::Bgm { .. } => true,
        AudioSource::File { .. } => true,
        AudioSource::Synth { preset, .. } => matches!(
            preset,
            SynthPreset::ClockTick
                | SynthPreset::WhistleWind
                | SynthPreset::DistantSiren
                | SynthPreset::Heartbeat
                | SynthPreset::RadioTuning
                | SynthPreset::DialTone
                | SynthPreset::PhoneRing
                | SynthPreset::HorrorRiser
                | SynthPreset::CommercialChime
                | SynthPreset::NewsStinger
                | SynthPreset::BellToll
                | SynthPreset::SubsonicDread
                | SynthPreset::VcrTracking
                | SynthPreset::TapeMelt
        ),
    }
}

/// Mixes all beds, timeline BGM tracks (with speech ducking), procedural SFX/tones/music,
/// and TTS/audio files for a resolved timeline into a master 48kHz stereo 16-bit WAV file.
///
/// Guarantees:
/// - Clip-scoped events (`!allow_tail_bleed`) never bleed across clip boundaries (60ms smooth fade).
/// - Vocal Bus Exclusivity: two TTS tracks never overlap even on forced `Fixed` clip durations.
/// - `dead_air` (`mute_beds`) clips strictly silence beds, soundtracks, and prior-clip bleed.
pub fn mix_timeline_audio(resolved: &ResolvedTimeline, out_wav: &Path) -> Result<()> {
    let sr = resolved.timeline.audio_master.sample_rate;
    let total_audio_frames =
        ((resolved.total_duration_sec * sr as f32).ceil() as usize).max(sr as usize / 10);
    let mut master = vec![0.0f32; total_audio_frames * 2];

    // 1. Precompute dead_air mute envelope (0.0 during mute_beds clips, with 15ms de-click ramp)
    let mut bed_env = vec![1.0f32; total_audio_frames];
    let ramp = ((sr as f32) * 0.015) as usize;
    for rc in &resolved.clips {
        if rc.clip.mute_beds {
            let s = ((rc.start_sec * sr as f32).round() as usize).min(total_audio_frames);
            let e = (((rc.start_sec + rc.duration_sec) * sr as f32).round() as usize)
                .min(total_audio_frames);
            for v in &mut bed_env[s..e] {
                *v = 0.0;
            }
            for k in 0..ramp {
                if let Some(idx) = s.checked_sub(k + 1) {
                    bed_env[idx] = bed_env[idx].min((k + 1) as f32 / ramp as f32);
                }
            }
            for k in 0..ramp {
                let idx = e + k;
                if idx < total_audio_frames {
                    bed_env[idx] = bed_env[idx].min((k + 1) as f32 / ramp as f32);
                }
            }
        }
    }

    // 2. Precompute Vocal Bus Exclusivity cut points (sorted TTS start times) + speech ducking envelope
    let mut tts_starts: Vec<(usize, f32)> = resolved
        .audio_events
        .iter()
        .enumerate()
        .filter(|(_, rev)| {
            matches!(rev.event.source, AudioSource::Tts { .. }) && rev.resolved_wav.is_some()
        })
        .map(|(i, rev)| (i, rev.start_sec.max(0.0)))
        .collect();
    tts_starts.sort_by(|a, b| a.1.total_cmp(&b.1));

    let mut next_tts_start_for: std::collections::HashMap<usize, f32> =
        std::collections::HashMap::new();
    for w in tts_starts.windows(2) {
        next_tts_start_for.insert(w[0].0, w[1].1);
    }

    let mut speech_duck = vec![1.0f32; total_audio_frames];
    let duck_ramp = ((sr as f32) * 0.14) as usize;
    let duck_floor = 0.42f32;
    for (ev_i, rev) in resolved.audio_events.iter().enumerate() {
        if matches!(rev.event.source, AudioSource::Tts { .. }) && rev.resolved_wav.is_some() {
            let mut effective_end = rev.start_sec + rev.duration_sec;
            if !rev.event.allow_tail_bleed {
                effective_end = effective_end.min(rev.clip_end_sec);
            }
            if let Some(&next_start) = next_tts_start_for.get(&ev_i) {
                effective_end = effective_end.min((next_start - 0.04).max(rev.start_sec));
            }
            let s = ((rev.start_sec.max(0.0) * sr as f32).round() as usize).min(total_audio_frames);
            let e = ((effective_end.max(0.0) * sr as f32).round() as usize).min(total_audio_frames);
            if e > s {
                for v in &mut speech_duck[s..e] {
                    *v = v.min(duck_floor);
                }
                for k in 0..duck_ramp {
                    let ratio =
                        duck_floor + (1.0 - duck_floor) * ((k + 1) as f32 / duck_ramp as f32);
                    if let Some(idx) = s.checked_sub(k + 1) {
                        speech_duck[idx] = speech_duck[idx].min(ratio);
                    }
                    let idx = e + k;
                    if idx < total_audio_frames {
                        speech_duck[idx] = speech_duck[idx].min(ratio);
                    }
                }
            }
        }
    }

    // 3. Continuous background beds
    for (idx, bed) in resolved.timeline.audio_beds.iter().enumerate() {
        let bed_pcm = synth_bed(
            bed.kind,
            total_audio_frames,
            sr,
            resolved.timeline.spec.seed ^ (idx as u64).wrapping_mul(0xABCD_1234),
        );
        let melodic = matches!(
            bed.kind,
            BedKind::MusicBoxLullaby | BedKind::RetroTvMuzak | BedKind::DarkAmbientPad
        );
        for i in 0..total_audio_frames {
            let duck = if melodic {
                0.55 + 0.45 * speech_duck[i]
            } else {
                1.0
            };
            let g = bed.gain * bed_env[i] * duck;
            master[i * 2] += bed_pcm[i * 2] * g;
            master[i * 2 + 1] += bed_pcm[i * 2 + 1] * g;
        }
    }

    // 4. Timeline-spanning procedural BGM / music tracks
    for (tr_i, tr) in resolved.timeline.audio_tracks.iter().enumerate() {
        let seed = resolved.timeline.spec.seed ^ (tr_i as u64).wrapping_mul(0x3141_5926);
        let raw_pcm = match &tr.source {
            AudioSource::Synth {
                preset,
                duration_sec,
            } => synth_preset(*preset, *duration_sec, sr, seed),
            AudioSource::Tone(spec) => synth_tone(spec, sr, seed),
            AudioSource::Music(score) => {
                let mut sc = score.clone();
                if sc.loop_to_sec.is_none() && sc.repeat == 0 {
                    sc.loop_to_sec = Some((resolved.total_duration_sec - tr.start_sec).max(0.5));
                }
                synth_music_score(&sc, sr, seed)
            }
            AudioSource::File { path, .. } => {
                let pcm = read_wav_stereo_f32(path)?;
                if tr.loop_to_timeline {
                    let remain = ((resolved.total_duration_sec - tr.start_sec).max(0.5)
                        * sr as f32)
                        .ceil() as usize;
                    loop_pcm_with_crossfade(pcm, remain, sr)
                } else {
                    pcm
                }
            }
            AudioSource::Bgm { name, loop_to_sec } => {
                let dur = loop_to_sec
                    .unwrap_or_else(|| (resolved.total_duration_sec - tr.start_sec).max(0.5));
                synth_builtin_bgm(name, dur, sr, seed)
                    .with_context(|| format!("Unknown built-in BGM preset '{name}'"))?
            }
            AudioSource::Tts { .. } => continue,
        };
        let pcm = apply_audio_fx_chain(raw_pcm, sr, &tr.fx);
        let start_frame = (tr.start_sec.max(0.0) * sr as f32).round() as usize;
        let ev_frames = pcm.len() / 2;
        for i in 0..ev_frames {
            let dst = start_frame + i;
            if dst >= total_audio_frames {
                break;
            }
            let mut g = tr.gain;
            if tr.mute_on_dead_air {
                g *= bed_env[dst];
            }
            if tr.duck_under_speech {
                g *= speech_duck[dst];
            }
            master[dst * 2] += pcm[i * 2] * g;
            master[dst * 2 + 1] += pcm[i * 2 + 1] * g;
        }
    }

    // 5. Discrete clip audio events with strict clip-boundary fade, vocal-bus exclusivity & speech ducking
    let boundary_fade_frames = ((sr as f32) * 0.060).round() as usize; // 60ms smooth cosine fade-out
    for (ev_i, rev) in resolved.audio_events.iter().enumerate() {
        let seed = resolved.timeline.spec.seed ^ (ev_i as u64).wrapping_mul(0x91E1_0DA5);
        let raw_pcm: Vec<f32> = match &rev.event.source {
            AudioSource::Synth {
                preset,
                duration_sec,
            } => synth_preset(*preset, *duration_sec, sr, seed),
            AudioSource::Tone(spec) => synth_tone(spec, sr, seed),
            AudioSource::Music(score) => synth_music_score(score, sr, seed),
            AudioSource::Bgm { name, loop_to_sec } => {
                synth_builtin_bgm(name, loop_to_sec.unwrap_or(8.0), sr, seed)
                    .with_context(|| format!("Unknown built-in BGM preset '{name}'"))?
            }
            AudioSource::Tts { .. } | AudioSource::File { .. } => {
                if let Some(wav_path) = &rev.resolved_wav {
                    read_wav_stereo_f32(wav_path)?
                } else {
                    continue;
                }
            }
        };

        let pcm = apply_audio_fx_chain(raw_pcm, sr, &rev.event.fx);
        let start_frame = (rev.start_sec.max(0.0) * sr as f32).round() as usize;
        let clip_end_frame =
            ((rev.clip_end_sec.max(0.0) * sr as f32).round() as usize).min(total_audio_frames);
        let is_tts = matches!(rev.event.source, AudioSource::Tts { .. });
        let is_parent_dead_air = resolved
            .clips
            .get(rev.clip_index)
            .map(|c| c.clip.mute_beds)
            .unwrap_or(false);

        // Determine hard stop boundary to guarantee ZERO bleed / ZERO TTS overlap
        let mut hard_end_frame = total_audio_frames;
        if !rev.event.allow_tail_bleed {
            hard_end_frame = hard_end_frame.min(clip_end_frame);
        }
        if is_tts {
            if let Some(&next_tts_sec) = next_tts_start_for.get(&ev_i) {
                let guard_frame = ((next_tts_sec - 0.04).max(0.0) * sr as f32).round() as usize;
                hard_end_frame = hard_end_frame.min(guard_frame);
            }
        }

        if start_frame >= hard_end_frame {
            continue;
        }

        let max_len = hard_end_frame - start_frame;
        let raw_frames = pcm.len() / 2;
        let ev_frames = raw_frames.min(max_len);
        let was_clamped = raw_frames > max_len;
        let gain = rev.event.gain;
        let should_duck = rev
            .event
            .duck_under_speech
            .unwrap_or_else(|| default_duck_under_speech(&rev.event.source));

        for i in 0..ev_frames {
            let dst = start_frame + i;
            let mut g = gain;

            // Smooth cosine fade-out if clamped at clip end or vocal-bus guard
            if was_clamped && ev_frames > 16 {
                let fade_len = boundary_fade_frames.min(ev_frames / 2).max(16);
                let rem = ev_frames - i;
                if rem < fade_len {
                    let u = rem as f32 / fade_len as f32;
                    g *= 0.5 - 0.5 * (u * std::f32::consts::PI).cos();
                }
            }

            // If an event has `allow_tail_bleed: true` and enters a *later* dead_air clip, silence it!
            if !is_parent_dead_air && dst >= clip_end_frame {
                g *= bed_env[dst];
            }

            // Gentle speech ducking (~-4.5 dB) for clip-level background music & ambient SFX
            if should_duck {
                // Map speech_duck [0.42..1.0] -> [0.58..1.0] so foley/music stays present yet non-competing
                let duck_g = 0.58
                    + 0.42 * ((speech_duck[dst] - duck_floor) / (1.0 - duck_floor)).clamp(0.0, 1.0);
                g *= duck_g;
            }

            master[dst * 2] += pcm[i * 2] * g;
            master[dst * 2 + 1] += pcm[i * 2 + 1] * g;
        }
    }

    // 6. Soft master limiter & WAV export
    soft_limit_master(&mut master, resolved.timeline.audio_master.master_gain);
    write_wav_stereo_i16(&master, sr, out_wav)
}

/// Mixes a standalone `AudioScoreDocument` YAML/JSON into a 48kHz stereo WAV file (`vstruc audio compose`).
pub fn mix_audio_score(
    doc: &AudioScoreDocument,
    base_dir: &Path,
    out_wav: &Path,
) -> Result<AudioInspectReport> {
    let sr = doc.sample_rate.max(8_000);
    let mut rendered_events: Vec<(f32, f32, Vec<f32>)> = Vec::with_capacity(doc.events.len());
    let mut auto_duration = 0.0f32;

    for (idx, ev) in doc.events.iter().enumerate() {
        let seed = doc.seed ^ (idx as u64).wrapping_mul(0x9E37_79B9);
        let raw = match &ev.source {
            AudioSource::Synth {
                preset,
                duration_sec,
            } => synth_preset(*preset, *duration_sec, sr, seed),
            AudioSource::Tone(spec) => synth_tone(spec, sr, seed),
            AudioSource::Music(score) => synth_music_score(score, sr, seed),
            AudioSource::Bgm { name, loop_to_sec } => {
                let dur = loop_to_sec.or(doc.duration_sec).unwrap_or(12.0);
                synth_builtin_bgm(name, dur, sr, seed)
                    .with_context(|| format!("Unknown built-in BGM preset '{name}'"))?
            }
            AudioSource::File { path, .. } => {
                let p = if path.is_absolute() {
                    path.clone()
                } else {
                    base_dir.join(path)
                };
                read_wav_stereo_f32(&p)?
            }
            AudioSource::Tts { .. } => continue,
        };
        let processed = apply_audio_fx_chain(raw, sr, &ev.fx);
        let end_sec = ev.offset_sec.max(0.0) + (processed.len() / 2) as f32 / sr as f32;
        if end_sec > auto_duration {
            auto_duration = end_sec;
        }
        rendered_events.push((ev.offset_sec.max(0.0), ev.gain, processed));
    }

    let total_sec = doc
        .duration_sec
        .unwrap_or_else(|| auto_duration.max(2.0))
        .max(0.1);
    let total_frames = (total_sec * sr as f32).ceil() as usize;
    let mut master = vec![0.0f32; total_frames * 2];

    for (idx, bed) in doc.beds.iter().enumerate() {
        let bed_pcm = synth_bed(
            bed.kind,
            total_frames,
            sr,
            doc.seed ^ (idx as u64).wrapping_mul(0xABCD_1234),
        );
        for i in 0..total_frames {
            master[i * 2] += bed_pcm[i * 2] * bed.gain;
            master[i * 2 + 1] += bed_pcm[i * 2 + 1] * bed.gain;
        }
    }

    for (start_sec, gain, pcm) in rendered_events {
        let start_frame = (start_sec * sr as f32).round() as usize;
        let frames = pcm.len() / 2;
        for i in 0..frames {
            let dst = start_frame + i;
            if dst >= total_frames {
                break;
            }
            master[dst * 2] += pcm[i * 2] * gain;
            master[dst * 2 + 1] += pcm[i * 2 + 1] * gain;
        }
    }

    soft_limit_master(&mut master, doc.master_gain);
    write_wav_stereo_i16(&master, sr, out_wav)?;
    inspect_wav_file(out_wav)
}

/// Writes stereo interleaved f32 PCM (`[-1.0..1.0]`) to a 16-bit WAV file.
pub fn write_wav_stereo_i16(stereo_pcm: &[f32], sample_rate: u32, out_wav: &Path) -> Result<()> {
    if let Some(parent) = out_wav.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let spec = WavSpec {
        channels: 2,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(out_wav, spec)
        .with_context(|| format!("Failed creating WAV {}", out_wav.display()))?;
    for &s in stereo_pcm {
        let v = if s.is_finite() {
            s.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let q = (v * i16::MAX as f32).round() as i16;
        writer.write_sample(q)?;
    }
    writer.finalize()?;
    Ok(())
}

/// Inspects a WAV file and reports duration, loudness (RMS/Peak dBFS), and clipping diagnostics.
pub fn inspect_wav_file(path: &Path) -> Result<AudioInspectReport> {
    let reader =
        WavReader::open(path).with_context(|| format!("Failed opening WAV {}", path.display()))?;
    let spec = reader.spec();
    let samples = read_wav_stereo_f32(path)?;
    let frames = samples.len() / 2;
    let duration_sec = frames as f32 / spec.sample_rate.max(1) as f32;

    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut clipping_samples = 0usize;
    for &s in &samples {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        if a >= 0.999 {
            clipping_samples += 1;
        }
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = if samples.is_empty() {
        0.0f32
    } else {
        (sum_sq / samples.len() as f64).sqrt() as f32
    };
    let peak_dbfs = if peak > 1e-6 {
        20.0 * peak.log10()
    } else {
        -120.0
    };
    let rms_dbfs = if rms > 1e-6 {
        20.0 * rms.log10()
    } else {
        -120.0
    };

    Ok(AudioInspectReport {
        path: path.display().to_string(),
        sample_rate: spec.sample_rate,
        channels: spec.channels,
        duration_sec,
        peak_linear: peak,
        peak_dbfs,
        rms_dbfs,
        clipping_samples,
        silent: peak < 0.001,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use vstruc_core::*;

    #[test]
    fn dead_air_clip_ducks_continuous_bed_to_silence() {
        let timeline = Timeline {
            spec: VideoSpec {
                fps: 30,
                ..Default::default()
            },
            clips: vec![
                Clip {
                    id: "normal".into(),
                    duration: DurationSpec::Fixed { seconds: 0.5 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: false,
                    transition_in: None,
                    camera: None,
                },
                Clip {
                    id: "dead".into(),
                    duration: DurationSpec::Fixed { seconds: 0.5 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: true,
                    transition_in: None,
                    camera: None,
                },
            ],
            global_fx: vec![],
            audio_beds: vec![AudioBed {
                kind: BedKind::AnalogDrone,
                gain: 0.5,
            }],
            audio_tracks: vec![],
            audio_master: AudioMasterConfig::default(),
        };

        let resolved = resolve_timeline(timeline, &HashMap::new());
        let tmp = std::env::temp_dir().join("vstruc_test_dead_air.wav");
        mix_timeline_audio(&resolved, &tmp).unwrap();
        let samples = read_wav_stereo_f32(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        let s1 = samples[12_000 * 2..13_000 * 2]
            .iter()
            .map(|v| v.abs())
            .fold(0.0f32, f32::max);
        let s2 = samples[34_000 * 2..38_000 * 2]
            .iter()
            .map(|v| v.abs())
            .fold(0.0f32, f32::max);
        assert!(s1 > 0.05, "Expected audible drone in clip 1, got {s1}");
        assert!(s2 < 0.0005, "Expected silence in dead_air clip, got {s2}");
    }

    #[test]
    fn clip_sfx_and_reverb_do_not_bleed_into_next_clip() {
        let timeline = Timeline {
            spec: VideoSpec {
                fps: 30,
                ..Default::default()
            },
            clips: vec![
                Clip {
                    id: "c1".into(),
                    duration: DurationSpec::Fixed { seconds: 0.5 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![AudioEvent {
                        offset_sec: 0.0,
                        gain: 0.85,
                        source: AudioSource::Synth {
                            preset: SynthPreset::CalibrationTone,
                            duration_sec: 3.0, // intentionally longer than 0.5s clip!
                        },
                        fx: AudioClipFx {
                            reverb: 0.55, // adds extra tail too!
                            ..Default::default()
                        },
                        allow_tail_bleed: false,
                        duck_under_speech: None,
                    }],
                    mute_beds: false,
                    transition_in: None,
                    camera: None,
                },
                Clip {
                    id: "c2_silent".into(),
                    duration: DurationSpec::Fixed { seconds: 0.5 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: false,
                    transition_in: None,
                    camera: None,
                },
            ],
            global_fx: vec![],
            audio_beds: vec![],
            audio_tracks: vec![],
            audio_master: AudioMasterConfig::default(),
        };

        let resolved = resolve_timeline(timeline, &HashMap::new());
        let tmp = std::env::temp_dir().join("vstruc_test_no_bleed.wav");
        mix_timeline_audio(&resolved, &tmp).unwrap();
        let samples = read_wav_stereo_f32(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);

        // Clip 1 (0.2s) must be clearly audible
        let s1 = samples[9_600 * 2..12_000 * 2]
            .iter()
            .map(|v| v.abs())
            .fold(0.0f32, f32::max);
        // Clip 2 (0.55s..0.95s) must be strictly silent (zero bleed!)
        let s2 = samples[26_400 * 2..45_600 * 2]
            .iter()
            .map(|v| v.abs())
            .fold(0.0f32, f32::max);
        assert!(s1 > 0.1, "Expected audible tone in clip 1, got {s1}");
        assert!(s2 < 0.0005, "Expected zero audio bleed in clip 2, got {s2}");
    }

    #[test]
    fn standalone_audio_score_mixes_and_inspects_cleanly() {
        let doc = AudioScoreDocument {
            sample_rate: 48_000,
            seed: 42,
            master_gain: 0.9,
            duration_sec: Some(2.0),
            beds: vec![AudioBed {
                kind: BedKind::NoirRain,
                gain: 0.25,
            }],
            events: vec![
                AudioEvent {
                    offset_sec: 0.1,
                    gain: 0.65,
                    source: AudioSource::Synth {
                        preset: SynthPreset::DoorKnock,
                        duration_sec: 1.0,
                    },
                    fx: AudioClipFx {
                        pan: -0.6,
                        reverb: 0.35,
                        ..Default::default()
                    },
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                },
                AudioEvent {
                    offset_sec: 0.5,
                    gain: 0.45,
                    source: AudioSource::Music(MusicScoreSpec {
                        bpm: 92.0,
                        instrument: MusicInstrument::MusicBox,
                        notes: vec![
                            NoteEvent::Shorthand("E5:0.5".into()),
                            NoteEvent::Shorthand("C5:0.5".into()),
                            NoteEvent::Shorthand("A4:1.0".into()),
                        ],
                        detune_cents: -18.0,
                        wow_flutter: 0.25,
                        reverb: 0.3,
                        repeat: 1,
                        loop_to_sec: None,
                        tail_sec: 0.4,
                    }),
                    fx: AudioClipFx::default(),
                    allow_tail_bleed: false,
                    duck_under_speech: None,
                },
            ],
        };
        let tmp = std::env::temp_dir().join("vstruc_test_score.wav");
        let report = mix_audio_score(&doc, Path::new("."), &tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert!(!report.silent);
        assert!((report.duration_sec - 2.0).abs() < 0.02);
        assert_eq!(report.clipping_samples, 0);
    }
}

#[test]
fn relative_track_resamples_and_reports_missing_file() {
    use vstruc_core::*;
    let dir = std::env::temp_dir().join(format!("track-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut timeline = Timeline {
        spec: VideoSpec {
            fps: 30,
            ..Default::default()
        },
        clips: vec![
            Clip {
                id: "normal".into(),
                duration: DurationSpec::Fixed { seconds: 0.5 },
                layers: vec![],
                clip_fx: vec![],
                audio_events: vec![],
                mute_beds: false,
                transition_in: None,
                camera: None,
            },
            Clip {
                id: "dead".into(),
                duration: DurationSpec::Fixed { seconds: 0.5 },
                layers: vec![],
                clip_fx: vec![],
                audio_events: vec![],
                mute_beds: true,
                transition_in: None,
                camera: None,
            },
        ],
        global_fx: vec![],
        audio_beds: vec![AudioBed {
            kind: BedKind::AnalogDrone,
            gain: 0.5,
        }],
        audio_tracks: vec![],
        audio_master: AudioMasterConfig::default(),
    };
    timeline.audio_tracks.push(TimelineAudioTrack {
        id: None,
        start_sec: 0.,
        gain: 1.,
        duck_under_speech: false,
        mute_on_dead_air: false,
        loop_to_timeline: false,
        fx: Default::default(),
        source: AudioSource::File {
            path: "tone.wav".into(),
            trim_start_sec: 0.,
            max_duration_sec: None,
            optional_stream: false,
        },
    });
    let tone = dir.join("tone.wav");
    let pcm: Vec<_> = (0..44100)
        .flat_map(|i| [0.5 * (i as f32 * 440. * std::f32::consts::TAU / 44100.).sin(); 2])
        .collect();
    write_wav_stereo_i16(&pcm, 44100, &tone).unwrap();
    let (probes, _) = crate::prepare_timeline_audio(&mut timeline, &dir, &dir).unwrap();
    timeline.audio_beds.clear();
    let resolved = resolve_timeline(timeline.clone(), &probes);
    let out = dir.join("mix.wav");
    mix_timeline_audio(&resolved, &out).unwrap();
    let pcm = read_wav_stereo_f32(&out).unwrap();
    assert_eq!(pcm.len(), 96000);
    let crossings = pcm
        .windows(3)
        .step_by(2)
        .filter(|w| w[0] <= 0. && w[2] > 0.)
        .count();
    assert!(crossings.abs_diff(440) <= 1, "{crossings}");
    if let AudioSource::File { path, .. } = &mut timeline.audio_tracks[0].source {
        *path = "missing.wav".into();
    }
    let e = crate::prepare_timeline_audio(&mut timeline, &dir, &dir).unwrap_err();
    assert!(e
        .to_string()
        .contains(&dir.join("missing.wav").display().to_string()));
    std::fs::remove_dir_all(dir).unwrap();
}
