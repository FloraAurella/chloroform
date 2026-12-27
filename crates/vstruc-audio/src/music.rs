use crate::dsp::{apply_reverb, apply_wow_flutter, Biquad};
use crate::synth::FastRng;
use std::f32::consts::TAU;
use vstruc_core::{MusicInstrument, MusicScoreSpec, NoteEvent};

#[derive(Debug, Clone)]
struct ParsedNote {
    midi_notes: Vec<f32>,
    start_beat: f32,
    duration_beats: f32,
    velocity: f32,
}

/// Renders a programmatic `MusicScoreSpec` into stereo interleaved 48kHz PCM.
pub fn synth_music_score(score: &MusicScoreSpec, sample_rate: u32, seed: u64) -> Vec<f32> {
    let sr = sample_rate as f32;
    let bpm = score.bpm.clamp(20.0, 320.0);
    let beat_sec = 60.0 / bpm;

    let (parsed, pattern_beats) = parse_score_notes(&score.notes);
    let pattern_sec = (pattern_beats * beat_sec).max(0.1);
    let total_sec = score.total_duration_sec();
    let total_frames = ((total_sec * sr).ceil() as usize).max(1);

    let repeats = if let Some(target) = score.loop_to_sec {
        ((target / pattern_sec).ceil() as u32).max(1)
    } else {
        score.repeat.max(1)
    };

    let mut buf = vec![0.0f32; total_frames * 2];
    let detune_ratio = 2.0f32.powf(score.detune_cents / 1200.0);
    let mut rng = FastRng::new(seed ^ 0x51A7_9C2D);

    for rep in 0..repeats {
        let rep_offset_sec = rep as f32 * pattern_sec;
        if rep_offset_sec >= total_sec {
            break;
        }
        for note in &parsed {
            if note.midi_notes.is_empty() {
                continue;
            }
            let start_sec = rep_offset_sec + note.start_beat * beat_sec;
            if start_sec >= total_sec {
                continue;
            }
            let start_frame = (start_sec * sr).round() as usize;
            let dur_sec = (note.duration_beats * beat_sec).max(0.03);
            let vel = note.velocity.clamp(0.05, 1.2);
            let chord_scale = 1.0 / (note.midi_notes.len() as f32).sqrt();

            for (voice_i, &midi) in note.midi_notes.iter().enumerate() {
                let freq = midi_to_hz(midi) * detune_ratio;
                let voice_seed = rng.next_u64() ^ (voice_i as u64).wrapping_mul(0x9E37_79B9);
                let pan = if note.midi_notes.len() > 1 {
                    ((voice_i as f32 / (note.midi_notes.len() - 1) as f32) * 2.0 - 1.0) * 0.28
                } else {
                    ((midi - 60.0) / 36.0).clamp(-0.25, 0.25)
                };
                render_instrument_note(
                    score.instrument,
                    freq,
                    midi,
                    dur_sec,
                    vel * chord_scale,
                    pan,
                    sample_rate,
                    voice_seed,
                    start_frame,
                    &mut buf,
                );
            }
        }
    }

    // Gentle de-click end fade if looped to exact target duration
    if score.loop_to_sec.is_some() {
        let fade = ((0.06 * sr) as usize).min(total_frames / 4);
        for k in 0..fade {
            let idx = total_frames - 1 - k;
            let g = k as f32 / fade.max(1) as f32;
            buf[idx * 2] *= g;
            buf[idx * 2 + 1] *= g;
        }
    }

    if score.wow_flutter > 0.005 {
        buf = apply_wow_flutter(&buf, sample_rate, score.wow_flutter);
    }
    if score.reverb > 0.005 {
        buf = apply_reverb(&buf, sample_rate, score.reverb);
        // Trim back to exact target if loop_to_sec was requested
        if score.loop_to_sec.is_some() && buf.len() > total_frames * 2 {
            buf.truncate(total_frames * 2);
        }
    }

    // Gentle warmth soft-clip to keep music musical and never harsh
    for s in &mut buf {
        *s = (*s * 0.92).tanh();
    }

    buf
}

fn parse_score_notes(events: &[NoteEvent]) -> (Vec<ParsedNote>, f32) {
    let mut out = Vec::with_capacity(events.len());
    let mut cursor = 0.0f32;
    let mut max_end = 0.0f32;

    for ev in events {
        let (pitch_str, explicit_start, duration_beats, velocity) = match ev {
            NoteEvent::Shorthand(s) => {
                let trimmed = s.trim();
                let (main_part, explicit_start) = if let Some((l, r)) = trimmed.split_once('@') {
                    (l.trim(), r.trim().parse::<f32>().ok())
                } else {
                    (trimmed, None)
                };
                let (p, dur) = if let Some((p_str, d_str)) = main_part.split_once(':') {
                    (p_str.trim(), d_str.trim().parse::<f32>().unwrap_or(1.0))
                } else {
                    (main_part, 1.0)
                };
                (p, explicit_start, dur.max(0.05), 0.82)
            }
            NoteEvent::Detailed {
                pitch,
                start_beat,
                duration_beats,
                velocity,
            } => (
                pitch.trim(),
                *start_beat,
                duration_beats.max(0.05),
                *velocity,
            ),
        };

        let start_beat = explicit_start.unwrap_or(cursor);
        let end = start_beat + duration_beats;
        if end > max_end {
            max_end = end;
        }
        if explicit_start.is_none() {
            cursor = end;
        }

        let midi_notes = parse_pitch_or_chord(pitch_str);
        out.push(ParsedNote {
            midi_notes,
            start_beat,
            duration_beats,
            velocity,
        });
    }

    (out, max_end.max(0.25))
}

/// Parses `"C4"`, `"F#3"`, `"Bb4"`, chord `"C4+E4+G4"`, or rest `"R"`.
pub fn parse_pitch_or_chord(spec: &str) -> Vec<f32> {
    let s = spec.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("r") || s.eq_ignore_ascii_case("rest") || s == "-" {
        return Vec::new();
    }
    s.split('+')
        .filter_map(|tok| parse_single_note_midi(tok.trim()))
        .collect()
}

fn parse_single_note_midi(tok: &str) -> Option<f32> {
    if tok.is_empty() {
        return None;
    }
    // Allow direct numeric MIDI note or Hz? Interpret 12..127 integer as MIDI.
    if let Ok(midi_num) = tok.parse::<f32>() {
        return Some(midi_num.clamp(12.0, 120.0));
    }

    let bytes = tok.as_bytes();
    let letter = (bytes[0] as char).to_ascii_uppercase();
    let base_semi: i32 = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };

    let mut idx = 1;
    let mut accidental = 0;
    if idx < bytes.len() {
        match bytes[idx] as char {
            '#' | 's' | 'S' => {
                accidental = 1;
                idx += 1;
            }
            'b' | 'B' => {
                accidental = -1;
                idx += 1;
            }
            _ => {}
        }
    }
    let octave: i32 = tok[idx..].parse().unwrap_or(4);
    Some(((octave + 1) * 12 + base_semi + accidental) as f32)
}

#[inline]
pub fn midi_to_hz(midi: f32) -> f32 {
    440.0 * 2.0f32.powf((midi - 69.0) / 12.0)
}

#[allow(clippy::too_many_arguments)]
fn render_instrument_note(
    instrument: MusicInstrument,
    freq: f32,
    midi: f32,
    dur_sec: f32,
    gain: f32,
    pan: f32,
    sample_rate: u32,
    seed: u64,
    start_frame: usize,
    out: &mut [f32],
) {
    let sr = sample_rate as f32;
    let total_buf_frames = out.len() / 2;
    let pan_l = ((1.0 - pan) * 0.5).sqrt();
    let pan_r = ((1.0 + pan) * 0.5).sqrt();
    let mut rng = FastRng::new(seed);

    match instrument {
        MusicInstrument::MusicBox => {
            let note_sec = (dur_sec + 1.35).min(3.5);
            let n_frames = (note_sec * sr) as usize;
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.0025).min(1.0);
                let env1 = (-t * 2.6).exp();
                let env2 = (-t * 7.5).exp();
                let ping = (-t * 45.0).exp() * (TAU * freq * 6.2 * t).sin() * 0.25;
                let tine = (TAU * freq * t).sin() * env1
                    + (TAU * freq * 2.98 * t).sin() * 0.24 * env2
                    + ping;
                let s = tine * atk * gain * 0.42;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::DetunedPiano => {
            let release = 0.55;
            let n_frames = ((dur_sec + release) * sr) as usize;
            let mut lp = Biquad::lowpass(sr, (freq * 6.5).clamp(900.0, 6200.0), 0.707);
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.006).min(1.0);
                let rel = if t > dur_sec {
                    (-(t - dur_sec) * 6.5).exp()
                } else {
                    1.0
                };
                let decay = (-t * 1.45).exp() * 0.75 + 0.25 * (-t * 0.35).exp();
                let s1 = (TAU * freq * t).sin();
                let s2 = (TAU * freq * 1.0038 * t).sin(); // slightly detuned horror string
                let s3 = (TAU * freq * 2.001 * t).sin() * 0.38 * (-t * 3.0).exp();
                let s4 = (TAU * freq * 3.004 * t).sin() * 0.16 * (-t * 5.0).exp();
                let hammer = (-t * 75.0).exp() * rng.next_bipolar() * 0.14;
                let raw = (s1 * 0.55 + s2 * 0.45 + s3 + s4 + hammer) * atk * decay * rel;
                let s = lp.process(raw) * gain * 0.48;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::FmEpiano => {
            // 1990s DX7 electric piano (retro local TV / cable EPG signature)
            let release = 0.45;
            let n_frames = ((dur_sec + release) * sr) as usize;
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.004).min(1.0);
                let rel = if t > dur_sec {
                    (-(t - dur_sec) * 7.0).exp()
                } else {
                    1.0
                };
                let mod_env = (-t * 5.2).exp() * 2.6 + 0.25;
                let modulator = (TAU * freq * 14.0 * t).sin() * (-t * 18.0).exp() * 0.55
                    + (TAU * freq * 2.0 * t).sin() * mod_env;
                let carrier = (TAU * freq * t + modulator).sin();
                let body_env = (-t * 1.2).exp() * 0.65 + 0.35;
                let s = carrier * atk * body_env * rel * gain * 0.42;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::RetroBrass => {
            // 1990s TV news fanfare analog synth brass
            let release = 0.25;
            let n_frames = ((dur_sec + release) * sr) as usize;
            let mut lp = Biquad::lowpass(sr, (freq * 5.2).clamp(1100.0, 5200.0), 1.15);
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.045).min(1.0);
                let rel = if t > dur_sec {
                    (-(t - dur_sec) * 11.0).exp()
                } else {
                    1.0
                };
                let vib = 1.0 + 0.004 * (TAU * 5.4 * t).sin() * (t / 0.18).min(1.0);
                let p1 = (t * freq * vib).fract() * 2.0 - 1.0;
                let p2 = (t * freq * 1.006 * vib).fract() * 2.0 - 1.0;
                let p3 = (t * freq * 0.5 * vib).fract() * 2.0 - 1.0;
                let raw = (p1 * 0.45 + p2 * 0.40 + p3 * 0.25) * atk * rel;
                let s = (lp.process(raw) * 1.3).tanh() * gain * 0.40;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::DarkPad => {
            let release = 1.1;
            let n_frames = ((dur_sec + release) * sr) as usize;
            let mut lp = Biquad::lowpass(sr, (freq * 3.2).clamp(420.0, 2400.0), 0.707);
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.35).min(1.0);
                let rel = if t > dur_sec {
                    (-(t - dur_sec) * 2.8).exp()
                } else {
                    1.0
                };
                let w1 = (TAU * freq * 0.996 * t).sin();
                let w2 = (TAU * freq * 1.005 * t).sin();
                let w3 = (t * freq * 0.5).fract() * 2.0 - 1.0;
                let s = lp.process((w1 + w2) * 0.35 + w3 * 0.22) * atk * rel * gain * 0.42;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::ChiptuneSquare => {
            let release = 0.05;
            let n_frames = ((dur_sec + release) * sr) as usize;
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.003).min(1.0);
                let rel = if t > dur_sec {
                    (1.0 - (t - dur_sec) / release).max(0.0)
                } else {
                    1.0
                };
                let duty = if (t * freq).fract() < 0.25 { 1.0 } else { -1.0 };
                let s = duty * atk * rel * (-t * 1.5).exp().max(0.4) * gain * 0.28;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::SubBass => {
            let release = 0.18;
            let n_frames = ((dur_sec + release) * sr) as usize;
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.012).min(1.0);
                let rel = if t > dur_sec {
                    (-(t - dur_sec) * 14.0).exp()
                } else {
                    1.0
                };
                let base = (TAU * freq * t).sin() + (TAU * freq * 2.0 * t).sin() * 0.22;
                let s = (base * 1.35).tanh() * atk * rel * gain * 0.52;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::Bell => {
            let note_sec = (dur_sec + 2.2).min(5.0);
            let n_frames = (note_sec * sr) as usize;
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.003).min(1.0);
                let mod1 = (TAU * freq * 2.756 * t).sin() * 2.8 * (-t * 2.4).exp();
                let c1 = (TAU * freq * t + mod1).sin() * (-t * 1.15).exp();
                let c2 = (TAU * freq * 2.002 * t).sin() * 0.35 * (-t * 2.2).exp();
                let c3 = (TAU * freq * 5.404 * t).sin() * 0.15 * (-t * 6.5).exp();
                let s = (c1 + c2 + c3) * atk * gain * 0.38;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::GuzhengPluck => {
            // Karplus-Strong physical-modeling Chinese plucked string!
            let note_sec = (dur_sec + 1.4).min(3.6);
            let n_frames = (note_sec * sr) as usize;
            let delay_len = (sr / freq.clamp(55.0, 2200.0)).round() as usize;
            let delay_len = delay_len.max(8);
            let mut ring = vec![0.0f32; delay_len];
            // Fill string with band-shaped pluck burst
            let mut prev = 0.0f32;
            for item in &mut ring {
                let n = rng.next_bipolar();
                prev = prev * 0.45 + n * 0.55;
                *item = prev;
            }
            let mut idx = 0usize;
            let damping = 0.9965f32;
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let next_idx = (idx + 1) % delay_len;
                let val = ring[idx];
                let avg = 0.5 * (val + ring[next_idx]) * damping;
                ring[idx] = avg;
                idx = next_idx;
                let t = i as f32 / sr;
                let env = (t / 0.002).min(1.0) * (-t * 0.95).exp();
                let s = val * env * gain * 0.65;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::LofiDrum => {
            // Map pitch classes: C (kick), D (snare), F#/G (hihat), else tom
            let pc = (midi.round() as i32).rem_euclid(12);
            let n_frames = (0.35 * sr) as usize;
            let mut phase = 0.0f32;
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let s = match pc {
                    0 | 1 => {
                        // Kick
                        let f = 48.0 + 125.0 * (-t * 36.0).exp();
                        phase += TAU * f / sr;
                        (phase.sin() * 1.4).tanh() * (-t * 11.0).exp() * 0.72
                    }
                    2 | 3 | 4 => {
                        // Lo-fi Snare
                        let body = (TAU * 185.0 * t).sin() * (-t * 22.0).exp() * 0.35;
                        let snap = rng.next_bipolar() * (-t * 17.0).exp() * 0.55;
                        (body + snap).tanh() * 0.65
                    }
                    6 | 7 | 8 => {
                        // Closed hi-hat
                        rng.next_bipolar() * (-t * 62.0).exp() * 0.35
                    }
                    _ => {
                        // Retro Tom
                        let f = 92.0 + 75.0 * (-t * 18.0).exp();
                        phase += TAU * f / sr;
                        phase.sin() * (-t * 9.5).exp() * 0.58
                    }
                };
                out[dst * 2] += s * gain * pan_l;
                out[dst * 2 + 1] += s * gain * pan_r;
            }
        }
        MusicInstrument::WarmPiano => {
            // Expressive felt acoustic piano: warm harmonics, smooth sustain, zero eerie detuning
            let release = 0.85;
            let n_frames = ((dur_sec + release) * sr) as usize;
            let mut lp = Biquad::lowpass(sr, (freq * 5.2).clamp(900.0, 4600.0), 0.707);
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.009).min(1.0);
                let rel = if t > dur_sec {
                    (-(t - dur_sec) * 4.2).exp()
                } else {
                    1.0
                };
                let decay = (-t * 1.15).exp() * 0.65 + (-t * 0.28).exp() * 0.35;
                let f1 = (TAU * freq * t).sin();
                let f2 = (TAU * freq * 2.0 * t).sin() * 0.34 * (-t * 2.2).exp();
                let f3 = (TAU * freq * 3.0 * t).sin() * 0.14 * (-t * 4.0).exp();
                let f4 = (TAU * freq * 4.0 * t).sin() * 0.06 * (-t * 6.5).exp();
                let felt = (-t * 48.0).exp() * rng.next_bipolar() * 0.04;
                let raw = (f1 * 0.62 + f2 + f3 + f4 + felt) * atk * decay * rel;
                let s = lp.process(raw) * gain * 0.50;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
        MusicInstrument::SoftStrings => {
            // Lush stereo bowed string ensemble with gentle vibrato and slow bloom
            let release = 1.25;
            let n_frames = ((dur_sec + release) * sr) as usize;
            let mut lp_l = Biquad::lowpass(sr, (freq * 3.8).clamp(650.0, 2900.0), 0.707);
            let mut lp_r = Biquad::lowpass(sr, (freq * 3.8).clamp(650.0, 2900.0), 0.707);
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let t = i as f32 / sr;
                let atk = (t / 0.32).min(1.0).powf(1.4);
                let rel = if t > dur_sec {
                    (-(t - dur_sec) * 2.4).exp()
                } else {
                    1.0
                };
                let vib = 1.0 + 0.0032 * (TAU * 4.8 * t).sin() * (t / 0.4).min(1.0);
                let saw = |f: f32| (t * f).fract() * 2.0 - 1.0;
                let raw_l = (saw(freq * 0.997 * vib) * 0.45
                    + saw(freq * 1.002 * vib) * 0.35
                    + (TAU * freq * 0.5 * t).sin() * 0.25)
                    * atk
                    * rel;
                let raw_r = (saw(freq * 1.003 * vib) * 0.45
                    + saw(freq * 0.998 * vib) * 0.35
                    + (TAU * freq * 0.5 * t).sin() * 0.25)
                    * atk
                    * rel;
                out[dst * 2] += lp_l.process(raw_l) * gain * 0.30 * pan_l;
                out[dst * 2 + 1] += lp_r.process(raw_r) * gain * 0.30 * pan_r;
            }
        }
        MusicInstrument::NylonGuitar => {
            // Warm Karplus-Strong nylon acoustic guitar with body lowpass warmth
            let note_sec = (dur_sec + 1.15).min(3.2);
            let n_frames = (note_sec * sr) as usize;
            let delay_len = ((sr / freq.clamp(65.0, 1800.0)).round() as usize).max(8);
            let mut ring = vec![0.0f32; delay_len];
            let mut prev = 0.0f32;
            for item in &mut ring {
                let n = rng.next_bipolar();
                prev = prev * 0.68 + n * 0.32;
                *item = prev;
            }
            let mut idx = 0usize;
            let mut body_lp = Biquad::lowpass(sr, (freq * 4.5).clamp(750.0, 3200.0), 0.707);
            for i in 0..n_frames {
                let dst = start_frame + i;
                if dst >= total_buf_frames {
                    break;
                }
                let next_idx = (idx + 1) % delay_len;
                let val = ring[idx];
                ring[idx] = 0.5 * (val + ring[next_idx]) * 0.9955;
                idx = next_idx;
                let t = i as f32 / sr;
                let env = (t / 0.004).min(1.0) * (-t * 1.15).exp();
                let s = body_lp.process(val) * env * gain * 0.68;
                out[dst * 2] += s * pan_l;
                out[dst * 2 + 1] += s * pan_r;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chords_and_synthesizes_all_instruments() {
        assert_eq!(parse_pitch_or_chord("C4+E4+G4"), vec![60.0, 64.0, 67.0]);
        assert!(parse_pitch_or_chord("R").is_empty());

        for inst in [
            MusicInstrument::MusicBox,
            MusicInstrument::DetunedPiano,
            MusicInstrument::FmEpiano,
            MusicInstrument::RetroBrass,
            MusicInstrument::DarkPad,
            MusicInstrument::ChiptuneSquare,
            MusicInstrument::SubBass,
            MusicInstrument::Bell,
            MusicInstrument::GuzhengPluck,
            MusicInstrument::LofiDrum,
            MusicInstrument::WarmPiano,
            MusicInstrument::SoftStrings,
            MusicInstrument::NylonGuitar,
        ] {
            let score = MusicScoreSpec {
                bpm: 120.0,
                instrument: inst,
                notes: vec![
                    NoteEvent::Shorthand("C4:0.5".into()),
                    NoteEvent::Shorthand("E4+G4:0.5".into()),
                ],
                detune_cents: -8.0,
                wow_flutter: 0.15,
                reverb: 0.25,
                repeat: 1,
                loop_to_sec: None,
                tail_sec: 0.3,
            };
            let pcm = synth_music_score(&score, 48_000, 77);
            assert!(!pcm.is_empty());
            let peak = pcm.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
            assert!(peak > 0.03, "Instrument {:?} was too quiet ({peak})", inst);
            assert!(pcm.iter().all(|v| v.is_finite()));
        }
    }
}
