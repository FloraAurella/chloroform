use crate::dsp::{apply_audio_fx_chain, soft_limit_master};
use crate::music::synth_music_score;
use crate::synth::{synth_bed, synth_preset, synth_tone};
use crate::tts::read_wav_stereo_f32;
use anyhow::{Context, Result};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use serde::{Deserialize, Serialize};
use std::path::Path;
use vstruc_core::{AudioScoreDocument, AudioSource, BedKind, ResolvedTimeline};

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

/// Mixes all beds, timeline BGM tracks (with speech ducking), procedural SFX/tones/music,
/// and TTS/audio files for a resolved timeline into a master 48kHz stereo 16-bit WAV file.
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

    // 2. Precompute smooth speech-ducking envelope (~0.42x / -7.5dB while TTS is speaking)
    let mut speech_duck = vec![1.0f32; total_audio_frames];
    let duck_ramp = ((sr as f32) * 0.14) as usize;
    let duck_floor = 0.42f32;
    for rev in &resolved.audio_events {
        if matches!(rev.event.source, AudioSource::Tts { .. }) && rev.resolved_wav.is_some() {
            let s = ((rev.start_sec.max(0.0) * sr as f32).round() as usize).min(total_audio_frames);
            let e = (((rev.start_sec + rev.duration_sec).max(0.0) * sr as f32).round() as usize)
                .min(total_audio_frames);
            for v in &mut speech_duck[s..e] {
                *v = v.min(duck_floor);
            }
            for k in 0..duck_ramp {
                let ratio = duck_floor + (1.0 - duck_floor) * ((k + 1) as f32 / duck_ramp as f32);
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

    // 3. Continuous background beds
    for (idx, bed) in resolved.timeline.audio_beds.iter().enumerate() {
        let bed_pcm = synth_bed(
            bed.kind,
            total_audio_frames,
            sr,
            resolved.timeline.spec.seed ^ (idx as u64).wrapping_mul(0xABCD_1234),
        );
        // Melodic music beds gently duck under narration so speech stays crystal clear!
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
                // If user didn't set loop_to_sec and repeat == 1 on a timeline track, let it play as specified
                if sc.loop_to_sec.is_none() && sc.repeat == 0 {
                    sc.loop_to_sec = Some((resolved.total_duration_sec - tr.start_sec).max(0.5));
                }
                synth_music_score(&sc, sr, seed)
            }
            AudioSource::File { path, .. } => {
                if path.exists() {
                    read_wav_stereo_f32(path)?
                } else {
                    continue;
                }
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

    // 5. Discrete clip audio events (TTS, files, procedural SFX, parametric tones, music motifs)
    for (ev_i, rev) in resolved.audio_events.iter().enumerate() {
        let seed = resolved.timeline.spec.seed ^ (ev_i as u64).wrapping_mul(0x91E1_0DA5);
        let raw_pcm: Vec<f32> = match &rev.event.source {
            AudioSource::Synth {
                preset,
                duration_sec,
            } => synth_preset(*preset, *duration_sec, sr, seed),
            AudioSource::Tone(spec) => synth_tone(spec, sr, seed),
            AudioSource::Music(score) => synth_music_score(score, sr, seed),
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
        let ev_frames = pcm.len() / 2;
        let gain = rev.event.gain;

        for i in 0..ev_frames {
            let dst = start_frame + i;
            if dst >= total_audio_frames {
                break;
            }
            master[dst * 2] += pcm[i * 2] * gain;
            master[dst * 2 + 1] += pcm[i * 2 + 1] * gain;
        }
    }

    // 6. Soft master limiter & WAV export
    soft_limit_master(&mut master, resolved.timeline.audio_master.master_gain);
    write_wav_stereo_i16(&master, sr, out_wav)
}

/// Mixes a standalone `AudioScoreDocument` YAML/JSON into a 48kHz stereo WAV file (`vstruc audio compose`).
pub fn mix_audio_score(doc: &AudioScoreDocument, base_dir: &Path, out_wav: &Path) -> Result<AudioInspectReport> {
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
        let v = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        let q = (v * i16::MAX as f32).round() as i16;
        writer.write_sample(q)?;
    }
    writer.finalize()?;
    Ok(())
}

/// Inspects a WAV file and reports duration, loudness (RMS/Peak dBFS), and clipping diagnostics.
pub fn inspect_wav_file(path: &Path) -> Result<AudioInspectReport> {
    let reader = WavReader::open(path)
        .with_context(|| format!("Failed opening WAV {}", path.display()))?;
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
                },
                Clip {
                    id: "dead".into(),
                    duration: DurationSpec::Fixed { seconds: 0.5 },
                    layers: vec![],
                    clip_fx: vec![],
                    audio_events: vec![],
                    mute_beds: true,
                    transition_in: None,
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
