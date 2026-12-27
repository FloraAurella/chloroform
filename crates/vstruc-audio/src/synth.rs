use crate::dsp::{apply_reverb, Biquad};
use crate::music::synth_music_score;
use std::f32::consts::TAU;
use vstruc_core::{
    BedKind, MusicInstrument, MusicScoreSpec, NoteEvent, OscWaveform, SynthPreset, ToneSpec,
};

pub struct FastRng {
    state: u64,
}

impl FastRng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Returns uniform float in [-1.0, 1.0].
    #[inline]
    pub fn next_bipolar(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as f32 / ((1u32 << 24) as f32);
        bits * 2.0 - 1.0
    }

    /// Returns uniform float in [0.0, 1.0).
    #[inline]
    pub fn next_unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / ((1u32 << 24) as f32)
    }
}

/// Generates stereo interleaved PCM (`[L, R, L, R, ...]`) for any of the 25 procedural SFX presets.
pub fn synth_preset(
    preset: SynthPreset,
    duration_sec: f32,
    sample_rate: u32,
    seed: u64,
) -> Vec<f32> {
    let dur = duration_sec.max(0.03);
    let frames = (dur * sample_rate as f32).round() as usize;
    let mut out = vec![0.0f32; frames * 2];
    let sr = sample_rate as f32;
    let mut rng = FastRng::new(seed ^ (preset as u64).wrapping_mul(0x517C_C1B7));

    match preset {
        SynthPreset::CalibrationTone => {
            let fade = (0.015 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                let s = (TAU * 1000.0 * t).sin() * 0.28 * env;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::EasAttention => {
            // Classic dual-tone EAS broadcast attention signal (853 Hz + 960 Hz)
            let fade = (0.01 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                let tone = (TAU * 853.0 * t).sin() + (TAU * 960.0 * t).sin();
                let s = (tone * 0.22).tanh() * 0.55 * env;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::TvSignOff => {
            // CRT high-voltage flyback power-down chirp + deep power-relay thump
            let mut phase = 0.0f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let p = (t / dur).min(1.0);
                // Flyback whine swooping rapidly downward from 6.4kHz -> 240Hz
                let whine_f = 6400.0 * (-t * 14.0).exp() + 180.0;
                phase += TAU * whine_f / sr;
                let whine = phase.sin() * (-t * 6.5).exp() * 0.34;
                let thump = (TAU * 68.0 * t).sin() * (-t * 28.0).exp() * 0.62;
                let snap = (-t * 160.0).exp() * rng.next_bipolar() * 0.45;
                let fade_out = (1.0 - p).clamp(0.0, 1.0);
                let s = ((whine + thump + snap) * fade_out).tanh() * 0.72;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::ChannelSwitch => {
            // Mechanical CRT channel knob click + brief VHF snow burst
            let mut hp_prev = 0.0f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let click = (-t * 240.0).exp() * rng.next_bipolar() * 0.95
                    + (-t * 95.0).exp() * (TAU * 240.0 * t).sin() * 0.5;
                let snow_env = if t > 0.015 {
                    (-(t - 0.015) * 16.0).exp()
                } else {
                    0.0
                };
                let n = rng.next_bipolar();
                let hp = n - 0.6 * hp_prev;
                hp_prev = n;
                let s = (click * 0.75 + hp * snow_env * 0.48).clamp(-0.95, 0.95);
                out[i * 2] = s;
                out[i * 2 + 1] =
                    (click * 0.72 + rng.next_bipolar() * snow_env * 0.42).clamp(-0.95, 0.95);
            }
        }
        SynthPreset::DialTone => {
            // North American / classic telephone dual-tone (350 Hz + 440 Hz)
            let fade = (0.012 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                let s = ((TAU * 350.0 * t).sin() + (TAU * 440.0 * t).sin()) * 0.22 * env;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::PhoneRing => {
            // 1990s landline dual-bell ring cadence (440 + 480 Hz modulated by 20 Hz hammer)
            let mut lp = Biquad::bandpass(sr, 1200.0, 1.4);
            for i in 0..frames {
                let t = i as f32 / sr;
                let cycle = t % 2.4;
                let active = if cycle < 1.05 { 1.0 } else { 0.0 };
                let hammer = 0.5 + 0.5 * (TAU * 20.0 * t).sin();
                let bell = (TAU * 440.0 * t).sin() * 0.45
                    + (TAU * 480.0 * t).sin() * 0.45
                    + (TAU * 1360.0 * t).sin() * 0.25
                    + (TAU * 2210.0 * t).sin() * 0.14;
                let raw = bell * (0.28 + 0.72 * hammer) * active;
                let s = (lp.process(raw) * 1.4 + raw * 0.35).tanh() * 0.52;
                out[i * 2] = s;
                out[i * 2 + 1] = s * 0.96;
            }
        }
        SynthPreset::RadioTuning => {
            // Shortwave AM frequency sweep with heterodyne whistles & intermittent static bursts
            let mut phase1 = 0.0f32;
            let mut phase2 = 0.0f32;
            let mut bp = Biquad::bandpass(sr, 1400.0, 1.2);
            let fade = (0.02 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                let sweep1 = 420.0 + 1850.0 * (0.5 + 0.5 * (TAU * 0.75 * t + 0.4).sin());
                let sweep2 = 1600.0 - 1100.0 * ((t * 1.35).fract());
                phase1 += TAU * sweep1 / sr;
                phase2 += TAU * sweep2 / sr;
                let gate = ((TAU * 2.3 * t).sin() + 0.25).clamp(0.0, 1.0);
                let whistle = (phase1.sin() * 0.35 + phase2.sin() * 0.22) * gate;
                let static_bed = bp.process(rng.next_bipolar()) * (0.45 + 0.4 * (1.0 - gate));
                let s = ((whistle + static_bed) * 1.15).tanh() * 0.54 * env;
                out[i * 2] = s;
                out[i * 2 + 1] = ((whistle * 0.9 + static_bed * 1.05) * 1.15).tanh() * 0.54 * env;
            }
        }
        SynthPreset::NewsStinger => {
            // 1990s Chinese local TV evening news 4-note brass + bell intro fanfare!
            let score = MusicScoreSpec {
                bpm: 152.0,
                instrument: MusicInstrument::RetroBrass,
                notes: vec![
                    NoteEvent::Shorthand("G4:0.5".into()),
                    NoteEvent::Shorthand("C5:0.5".into()),
                    NoteEvent::Shorthand("D5:0.5".into()),
                    NoteEvent::Shorthand("G5+C5+E5:2.2".into()),
                ],
                detune_cents: -4.0,
                wow_flutter: 0.14,
                reverb: 0.32,
                repeat: 1,
                loop_to_sec: Some(dur),
                tail_sec: 0.4,
            };
            let brass = synth_music_score(&score, sample_rate, seed);
            let bell_score = MusicScoreSpec {
                bpm: 152.0,
                instrument: MusicInstrument::Bell,
                notes: vec![
                    NoteEvent::Shorthand("R:1.5".into()),
                    NoteEvent::Shorthand("C6:2.2".into()),
                ],
                detune_cents: 0.0,
                wow_flutter: 0.08,
                reverb: 0.38,
                repeat: 1,
                loop_to_sec: Some(dur),
                tail_sec: 0.4,
            };
            let bell = synth_music_score(&bell_score, sample_rate, seed ^ 0x55);
            for i in 0..out.len().min(brass.len()) {
                let b = bell.get(i).copied().unwrap_or(0.0);
                out[i] = (brass[i] * 0.85 + b * 0.45).tanh();
            }
        }
        SynthPreset::CommercialChime => {
            // Warm Chinese pentatonic celesta/guzheng jingle for county TV commercials (like 回县好滋味)
            let score = MusicScoreSpec {
                bpm: 144.0,
                instrument: MusicInstrument::GuzhengPluck,
                notes: vec![
                    NoteEvent::Shorthand("C5:0.5".into()),
                    NoteEvent::Shorthand("D5:0.5".into()),
                    NoteEvent::Shorthand("E5:0.5".into()),
                    NoteEvent::Shorthand("G5:0.5".into()),
                    NoteEvent::Shorthand("A5:0.75".into()),
                    NoteEvent::Shorthand("C6+G5:1.5".into()),
                ],
                detune_cents: -6.0,
                wow_flutter: 0.18,
                reverb: 0.30,
                repeat: 1,
                loop_to_sec: Some(dur),
                tail_sec: 0.5,
            };
            let mut pcm = synth_music_score(&score, sample_rate, seed);
            pcm.resize(out.len(), 0.0);
            out = pcm;
        }
        SynthPreset::SlideClick => {
            let mut lp = 0.0f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let click1 = (-t * 140.0).exp() * rng.next_bipolar();
                let body = (-t * 55.0).exp() * (TAU * 185.0 * t).sin() * 0.6;
                let click2 = if t > 0.032 {
                    let t2 = t - 0.032;
                    (-t2 * 180.0).exp() * rng.next_bipolar() * 0.75
                } else {
                    0.0
                };
                let raw = (click1 + click2) * 0.8 + body;
                lp = lp * 0.45 + raw * 0.55;
                let s = (lp * 0.85).clamp(-1.0, 1.0);
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::StaticBurst => {
            let fade = (0.008 * sr) as usize;
            let mut prev = 0.0f32;
            for i in 0..frames {
                let env = edge_envelope(i, frames, fade);
                let n = rng.next_bipolar();
                let hp = n - 0.5 * prev;
                prev = n;
                let s = (hp * 0.42 * env).clamp(-0.9, 0.9);
                out[i * 2] = s;
                out[i * 2 + 1] =
                    (hp * 0.38 * env + rng.next_bipolar() * 0.08 * env).clamp(-0.9, 0.9);
            }
        }
        SynthPreset::SubBassHit => {
            let mut phase = 0.0f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = (-t * 2.8).exp() * (1.0 - (-t * 90.0).exp());
                let freq = 34.0 + 62.0 * (-t * 7.5).exp();
                phase += TAU * freq / sr;
                let s = (phase.sin() * 1.45).tanh() * 0.72 * env;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::TapeScreech => {
            let fade = (0.015 * sr) as usize;
            let mut phase = 0.0f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                let mod_f = (TAU * 31.0 * t).sin() * 210.0;
                let freq = 680.0 - 260.0 * (t / dur.max(0.1)).min(1.0) + mod_f;
                phase += TAU * freq.max(80.0) / sr;
                let harsh = (phase.sin() * 2.5 + rng.next_bipolar() * 0.45).tanh();
                let s = harsh * 0.48 * env;
                out[i * 2] = s;
                out[i * 2 + 1] = s * 0.92;
            }
        }
        SynthPreset::Heartbeat => {
            // Realistic dual-thump lub-dub repeating cleanly over `dur`
            let mut phase = 0.0f32;
            let period = 0.92f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let ct = t % period;
                let lub = (-ct * 18.0).exp() * (1.0 - (-ct * 160.0).exp());
                let dub = if ct > 0.22 {
                    let dt = ct - 0.22;
                    (-dt * 24.0).exp() * (1.0 - (-dt * 180.0).exp()) * 0.72
                } else {
                    0.0
                };
                let env = lub + dub;
                let freq = 42.0 + 38.0 * env;
                phase += TAU * freq / sr;
                let s = (phase.sin() * 1.6).tanh() * env * 0.78;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::ClockTick => {
            // Mechanical wall-clock tick-tock (tick on even half-seconds, slightly lower tock on odd)
            let mut bp_tick = Biquad::bandpass(sr, 2600.0, 2.5);
            let mut bp_tock = Biquad::bandpass(sr, 1950.0, 2.2);
            for i in 0..frames {
                let t = i as f32 / sr;
                let beat_idx = (t * 1.0).floor() as u32;
                let lt = t - beat_idx as f32;
                let raw = (-lt * 210.0).exp() * rng.next_bipolar()
                    + (-lt * 130.0).exp()
                        * (TAU * if beat_idx % 2 == 0 { 1650.0 } else { 1280.0 } * lt).sin()
                        * 0.4;
                let s = if beat_idx % 2 == 0 {
                    bp_tick.process(raw) * 1.4
                } else {
                    bp_tock.process(raw) * 1.3
                }
                .clamp(-0.9, 0.9);
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::DoorKnock => {
            // Three eerie hollow wooden door knocks with cavernous hallway reverb
            let knock_times = [0.04f32, 0.34, 0.66];
            let mut bp = Biquad::bandpass(sr, 210.0, 2.8);
            for i in 0..frames {
                let t = i as f32 / sr;
                let mut sum = 0.0f32;
                for (k, &kt) in knock_times.iter().enumerate() {
                    if t >= kt {
                        let lt = t - kt;
                        let amp = if k == 2 { 1.0 } else { 0.82 };
                        let wood_body = (TAU * (155.0 + k as f32 * 8.0) * lt).sin()
                            * (-lt * 32.0).exp()
                            + (TAU * 315.0 * lt).sin() * (-lt * 48.0).exp() * 0.55;
                        let impact = rng.next_bipolar() * (-lt * 120.0).exp() * 0.9;
                        sum += (wood_body + impact) * amp;
                    }
                }
                let shaped = (bp.process(sum) * 1.6 + sum * 0.35).tanh() * 0.72;
                out[i * 2] = shaped;
                out[i * 2 + 1] = shaped;
            }
            let rev = apply_reverb(&out, sample_rate, 0.38);
            let n = out.len();
            out.copy_from_slice(&rev[..n]);
        }
        SynthPreset::ChalkWrite => {
            // Gritty dry chalk / graphite scratching strokes on slate (made for noir_sketch!)
            let mut bp1 = Biquad::bandpass(sr, 2400.0, 2.0);
            let mut bp2 = Biquad::bandpass(sr, 4200.0, 1.8);
            for i in 0..frames {
                let t = i as f32 / sr;
                // Multiple natural writing strokes
                let stroke = ((TAU * 4.5 * t).sin() * 0.5 + 0.5).powf(1.6)
                    * (0.4 + 0.6 * (TAU * 1.3 * t + 0.7).cos().abs());
                let grit = rng.next_bipolar();
                let s = (bp1.process(grit) * 0.8 + bp2.process(grit) * 0.5)
                    * stroke
                    * edge_envelope(i, frames, (0.04 * sr) as usize)
                    * 0.58;
                out[i * 2] = s;
                out[i * 2 + 1] = s * 0.94;
            }
        }
        SynthPreset::Footsteps => {
            // Heavy slow echoing corridor footsteps
            let step_interval = 0.62f32;
            let mut lp = Biquad::lowpass(sr, 680.0, 0.9);
            for i in 0..frames {
                let t = i as f32 / sr;
                let step_idx = (t / step_interval).floor() as usize;
                let lt = t - step_idx as f32 * step_interval;
                let heel = (TAU * (78.0 + (step_idx % 2) as f32 * 9.0) * lt).sin()
                    * (-lt * 26.0).exp()
                    * 0.75;
                let scuff = rng.next_bipolar() * (-lt * 42.0).exp() * 0.55;
                let s = lp.process(heel + scuff) * 0.85;
                let pan_shift = if step_idx % 2 == 0 { 0.88 } else { 1.0 };
                out[i * 2] = s * pan_shift;
                out[i * 2 + 1] = s * (1.88 - pan_shift);
            }
            let rev = apply_reverb(&out, sample_rate, 0.45);
            let n = out.len();
            out.copy_from_slice(&rev[..n]);
        }
        SynthPreset::DistantSiren => {
            // Haunting distant air-raid / civil defense wail with cavernous air wash
            let mut phase = 0.0f32;
            let mut lp = Biquad::lowpass(sr, 1250.0, 0.8);
            let fade = (0.15 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                let sweep = 0.5 - 0.5 * (TAU * 0.32 * t).cos();
                let freq = 290.0 + 360.0 * sweep;
                phase += TAU * freq / sr;
                let raw =
                    phase.sin() * 0.65 + (phase * 2.0).sin() * 0.25 + (phase * 3.0).sin() * 0.12;
                let s = lp.process(raw) * 0.46 * env;
                out[i * 2] = s;
                out[i * 2 + 1] = s * 0.95;
            }
            let rev = apply_reverb(&out, sample_rate, 0.58);
            let n = out.len();
            out.copy_from_slice(&rev[..n]);
        }
        SynthPreset::GlitchModem => {
            // 1990s FSK modem / corrupted data burst
            let mut phase = 0.0f32;
            let freqs = [1200.0f32, 2200.0, 1650.0, 980.0, 2400.0, 1480.0];
            let fade = (0.01 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                let slot = ((t * 48.0) as usize) ^ ((seed as usize).wrapping_mul(31));
                let f = freqs[slot % freqs.len()];
                phase += TAU * f / sr;
                let sq = if phase.sin() >= 0.0 { 1.0 } else { -1.0 };
                let s = (sq * 0.34 + rng.next_bipolar() * 0.12) * env;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::ErrorBeep => {
            // Retro Windows 95 / BIOS critical stop chord
            let fade = (0.008 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade) * (-t * 4.2).exp();
                let chord = (TAU * 311.13 * t).sin() * 0.45 // Eb4
                    + (TAU * 392.0 * t).sin() * 0.40        // G4
                    + (TAU * 587.33 * t).sin() * 0.32       // D5
                    + (TAU * 622.25 * t).sin() * 0.25; // Eb5
                let s = (chord * 1.3).tanh() * 0.55 * env;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::HorrorRiser => {
            // Exponentially rising dissonant tension cluster culminating in sharp cutoff
            let mut p1 = 0.0f32;
            let mut p2 = 0.0f32;
            let mut p3 = 0.0f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let u = (t / dur).clamp(0.0, 1.0);
                let exp_u = u * u;
                let f1 = 55.0 * (1.0 + 7.5 * exp_u);
                let f2 = 77.78 * (1.0 + 8.2 * exp_u); // tritone
                let f3 = 116.54 * (1.0 + 9.0 * exp_u);
                p1 += TAU * f1 / sr;
                p2 += TAU * f2 / sr;
                p3 += TAU * f3 / sr;
                let grit = rng.next_bipolar() * exp_u * 0.28;
                let end_cut = if i + 64 >= frames {
                    (frames - i) as f32 / 64.0
                } else {
                    1.0
                };
                let env = (0.08 + 0.92 * exp_u) * end_cut;
                let s = ((p1.sin() * 0.45 + p2.sin() * 0.38 + p3.sin() * 0.3 + grit) * 1.4).tanh()
                    * env
                    * 0.65;
                out[i * 2] = s;
                out[i * 2 + 1] = s * 0.97;
            }
        }
        SynthPreset::WaterDrip => {
            // Classic echoing cave/basement water droplet plink (rapid upward pitch chirp)
            let mut phase = 0.0f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let freq = 620.0 + 1750.0 * (1.0 - (-t * 48.0).exp());
                phase += TAU * freq / sr;
                let env = (-t * 28.0).exp() * (1.0 - (-t * 320.0).exp());
                let s = phase.sin() * env * 0.68;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
            let rev = apply_reverb(&out, sample_rate, 0.55);
            let n = out.len();
            out.copy_from_slice(&rev[..n]);
        }
        SynthPreset::BellToll => {
            // Deep inharmonic temple / cathedral bronze bell toll
            let f0 = 146.83f32; // D3
            for i in 0..frames {
                let t = i as f32 / sr;
                let atk = (t / 0.005).min(1.0);
                let hum = (TAU * f0 * 0.5 * t).sin() * (-t * 0.65).exp() * 0.45;
                let prime = (TAU * f0 * t).sin() * (-t * 0.9).exp() * 0.52;
                let minor3 = (TAU * f0 * 1.188 * t).sin() * (-t * 1.35).exp() * 0.34;
                let fifth = (TAU * f0 * 1.50 * t).sin() * (-t * 1.8).exp() * 0.22;
                let metallic = (TAU * f0 * 2.756 * t).sin() * (-t * 3.8).exp() * 0.24;
                let clapper = rng.next_bipolar() * (-t * 95.0).exp() * 0.22;
                let s =
                    ((hum + prime + minor3 + fifth + metallic + clapper) * atk * 1.1).tanh() * 0.64;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::WhistleWind => {
            // Cold eerie wind howling through narrow apartment window / corridor
            let mut bp_l = Biquad::bandpass(sr, 520.0, 5.5);
            let mut bp_r = Biquad::bandpass(sr, 610.0, 5.5);
            let fade = (0.18 * sr) as usize;
            let mut prev = 0.0f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                if i % 128 == 0 {
                    let mod_f = 380.0 + 340.0 * (0.5 + 0.5 * (TAU * 0.42 * t).sin());
                    bp_l = Biquad::bandpass(sr, mod_f, 5.2);
                    bp_r = Biquad::bandpass(sr, mod_f * 1.13, 5.2);
                }
                let n = rng.next_bipolar();
                prev = prev * 0.55 + n * 0.45;
                let l = bp_l.process(prev) * 1.8 * env;
                let r = bp_r.process(prev) * 1.8 * env;
                out[i * 2] = l.tanh() * 0.55;
                out[i * 2 + 1] = r.tanh() * 0.55;
            }
        }
        SynthPreset::TapeMelt => {
            // Sickening VHS tape slowdown / pitch-drag melt + oxide flutter + muffled hiss
            let mut ph1 = 0.0f32;
            let mut ph2 = 0.0f32;
            let mut lp = Biquad::lowpass(sr, 1350.0, 0.9);
            let fade = (0.08 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let p = (t / dur).clamp(0.0, 1.0);
                let env = edge_envelope(i, frames, fade);
                // Pitch collapses from normal speed down to 0.24x with warped tape flutter
                let speed =
                    (1.0 - 0.76 * p.powf(1.35)) * (1.0 + 0.045 * (TAU * (4.5 - 2.6 * p) * t).sin());
                let f1 = 293.66 * speed;
                let f2 = 349.23 * speed * 0.992;
                ph1 += TAU * f1 / sr;
                ph2 += TAU * f2 / sr;
                let chord = (ph1.sin() * 0.45 + (ph1 * 2.0).sin() * 0.16 + ph2.sin() * 0.36)
                    * (1.0 - p * 0.22);
                let hiss = rng.next_bipolar() * (0.10 + 0.14 * p);
                let s = (lp.process(chord + hiss) * 0.85 * env).tanh() * 0.72;
                out[i * 2] = s;
                out[i * 2 + 1] = s * 0.96;
            }
        }
        SynthPreset::ProjectorClick => {
            // Crisp mechanical Kodak Carousel 16mm slide advance clack + shutter snap
            let mut bp = Biquad::bandpass(sr, 1450.0, 2.2);
            let mut thump_lp = Biquad::lowpass(sr, 260.0, 0.9);
            for i in 0..frames {
                let t = i as f32 / sr;
                let n = rng.next_bipolar();
                // Two-stage mechanical latch (t=0.0s release clack, t=0.068s drop-in snap)
                let e1 = (-t * 145.0).exp();
                let e2 = if t > 0.068 {
                    (-(t - 0.068) * 95.0).exp() * 0.88
                } else {
                    0.0
                };
                let metal = bp.process(n) * (e1 * 1.4 + e2 * 1.8);
                let body = thump_lp.process(n) * (e1 * 1.1 + e2 * 1.3)
                    + (TAU * 175.0 * t).sin() * e1 * 0.35
                    + if t > 0.068 {
                        (TAU * 132.0 * (t - 0.068)).sin() * e2 * 0.42
                    } else {
                        0.0
                    };
                let s = ((metal + body) * 0.78).tanh() * 0.76;
                out[i * 2] = s;
                out[i * 2 + 1] = s * 0.94;
            }
        }
        SynthPreset::VcrTracking => {
            // Rhythmic analog VCR head-tracking buzz + tearing static crackle
            let mut bp = Biquad::bandpass(sr, 1100.0, 1.3);
            let fade = (0.04 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade);
                let buzz_gate = 0.55 + 0.45 * (TAU * 14.5 * t).sin();
                let frame_buzz =
                    ((TAU * 59.94 * t).sin() * 0.42 + (TAU * 179.82 * t).sin() * 0.25) * buzz_gate;
                let crackle = if rng.next_unit() < 0.035 {
                    rng.next_bipolar() * 1.25
                } else {
                    rng.next_bipolar() * 0.32
                };
                let s = ((frame_buzz + bp.process(crackle) * 0.75) * env).tanh() * 0.68;
                out[i * 2] = s;
                out[i * 2 + 1] = ((frame_buzz + rng.next_bipolar() * 0.22) * env).tanh() * 0.64;
            }
        }
        SynthPreset::SubsonicDread => {
            // Physiological 34Hz + 37.5Hz beating infrasonic chest-pressure swell
            let fade = (0.22 * sr) as usize;
            let mut lp = Biquad::lowpass(sr, 160.0, 0.8);
            for i in 0..frames {
                let t = i as f32 / sr;
                let p = (t / dur).clamp(0.0, 1.0);
                let env = edge_envelope(i, frames, fade) * (0.45 + 0.55 * p);
                let beat_l = (TAU * 34.0 * t).sin() * 0.52 + (TAU * 37.5 * t).sin() * 0.44;
                let beat_r = (TAU * 34.0 * t).sin() * 0.52 + (TAU * 37.9 * t).sin() * 0.44;
                let rumble = lp.process(rng.next_bipolar()) * 0.38;
                let l = ((beat_l + rumble) * env).tanh() * 0.76;
                let r = ((beat_r + rumble) * env).tanh() * 0.76;
                out[i * 2] = l;
                out[i * 2 + 1] = r;
            }
        }
        SynthPreset::BroadcastCut => {
            // Sudden VHF carrier snap + dead-relay thump (ideal right before dead air / hijack)
            for i in 0..frames {
                let t = i as f32 / sr;
                let snap = (-t * 210.0).exp() * rng.next_bipolar() * 0.95;
                let thump = (TAU * 58.0 * t).sin() * (-t * 24.0).exp() * 0.72;
                let chirp = (TAU * (1800.0 * (-t * 32.0).exp() + 90.0) * t).sin()
                    * (-t * 28.0).exp()
                    * 0.38;
                let s = (snap + thump + chirp).tanh() * 0.78;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::KeyboardTyping => {
            // Crisp, realistic desktop keyboard typing stream (high-definition tactile clack + air snap)
            let mut key_times: Vec<(f32, f32, bool)> = Vec::new();
            let mut cursor = 0.02f32;
            while cursor < dur - 0.03 {
                let is_space = rng.next_unit() < 0.16;
                let pitch = 0.88 + rng.next_unit() * 0.26;
                key_times.push((cursor, pitch, is_space));
                let pause = if rng.next_unit() < 0.14 {
                    0.16 + rng.next_unit() * 0.11
                } else {
                    0.068 + rng.next_unit() * 0.062
                };
                cursor += pause;
            }
            if key_times.is_empty() {
                let onset = if dur <= 0.03 { 0.0 } else { 0.01 };
                key_times.push((onset, 1.0, false));
            }
            for &(kt, pitch, is_space) in &key_times {
                let start = (kt * sr) as usize;
                let len = (0.054 * sr) as usize;
                let pan = -0.18 + rng.next_unit() * 0.36;
                let gl = (1.0 - pan).clamp(0.55, 1.0);
                let gr = (1.0 + pan).clamp(0.55, 1.0);
                let amp = if is_space {
                    0.96
                } else {
                    0.76 + rng.next_unit() * 0.22
                };
                let mut hp_snap = Biquad::highpass(sr, if is_space { 3000.0 } else { 3600.0 }, 0.8);
                let mut bp_clack = Biquad::bandpass(
                    sr,
                    if is_space { 1950.0 } else { 2450.0 * pitch },
                    2.1,
                );
                let mut bp_tick = Biquad::bandpass(
                    sr,
                    if is_space { 4600.0 } else { 5200.0 * pitch.sqrt() },
                    1.8,
                );
                let body_hz = if is_space { 235.0 } else { 335.0 * pitch };
                let up_at = if is_space { 0.024 } else { 0.020 };
                for k in 0..len {
                    let idx = start + k;
                    if idx >= frames {
                        break;
                    }
                    let lt = k as f32 / sr;
                    let n = rng.next_bipolar();
                    let atk = 1.0 - (-lt * 9500.0).exp();
                    let snap = (-lt * 520.0).exp() * hp_snap.process(n) * 1.15;
                    let clack = (-lt * 290.0).exp() * bp_clack.process(n) * 2.15;
                    let tick = (-lt * 430.0).exp() * bp_tick.process(n) * 1.85;
                    let ping = (-lt * 360.0).exp() * (TAU * 1920.0 * pitch * lt).sin() * 0.16;
                    let body = (-lt * 215.0).exp()
                        * (TAU * (body_hz + 190.0 * (-lt * 280.0).exp()) * lt).sin()
                        * if is_space { 0.32 } else { 0.22 };
                    let up = if lt > up_at {
                        let ut = lt - up_at;
                        (-ut * 540.0).exp() * (hp_snap.process(rng.next_bipolar()) * 0.42)
                    } else {
                        0.0
                    };
                    let s = ((snap + clack + tick + ping + body + up) * atk * amp)
                        .tanh()
                        * 0.94;
                    out[idx * 2] = (out[idx * 2] + s * gl).clamp(-0.98, 0.98);
                    out[idx * 2 + 1] = (out[idx * 2 + 1] + s * gr).clamp(-0.98, 0.98);
                }
            }
        }
        SynthPreset::KeyboardKeyTap => {
            // Crisp single tactile desktop keystroke starting immediately at t=0:
            // bright fingertip/stem snap (4-10kHz) + ABS keycap clack (2.4kHz) + tight short body + clean upstroke
            let pitch = 0.88 + rng.next_unit() * 0.25;
            let pan = -0.20 + rng.next_unit() * 0.40;
            let gl = (1.0 - pan).clamp(0.58, 1.0);
            let gr = (1.0 + pan).clamp(0.58, 1.0);
            let amp = 0.84 + rng.next_unit() * 0.18;
            let body_hz = 340.0 * pitch;
            let mut hp_snap = Biquad::highpass(sr, 3600.0, 0.8);
            let mut bp_clack = Biquad::bandpass(sr, 2450.0 * pitch, 2.1);
            let mut bp_tick = Biquad::bandpass(sr, 5300.0 * pitch.sqrt(), 1.75);
            let mut hp_up = Biquad::highpass(sr, 4200.0, 0.85);
            let up_at = 0.019 + rng.next_unit() * 0.005;
            let len = ((0.062 * sr) as usize).min(frames);
            for k in 0..len {
                let lt = k as f32 / sr;
                let n = rng.next_bipolar();
                let atk = 1.0 - (-lt * 9500.0).exp();
                let snap = (-lt * 520.0).exp() * hp_snap.process(n) * 1.25;
                let clack = (-lt * 290.0).exp() * bp_clack.process(n) * 2.25;
                let tick = (-lt * 430.0).exp() * bp_tick.process(n) * 1.95;
                let cap_ping = (-lt * 360.0).exp()
                    * ((TAU * 2050.0 * pitch * lt).sin() * 0.16
                        + (TAU * 4350.0 * pitch.sqrt() * lt).sin() * 0.10);
                // Short, tight damped plate knock (no muddy low-frequency bloom)
                let body = (-lt * 220.0).exp()
                    * (TAU * (body_hz + 210.0 * (-lt * 280.0).exp()) * lt).sin()
                    * 0.23;
                let up = if lt > up_at {
                    let ut = lt - up_at;
                    let un = rng.next_bipolar();
                    (-ut * 560.0).exp()
                        * (hp_up.process(un) * 0.50
                            + (TAU * 4800.0 * pitch.sqrt() * ut).sin() * 0.08)
                } else {
                    0.0
                };
                let s = ((snap + clack + tick + cap_ping + body + up) * atk * amp).tanh() * 0.94;
                out[k * 2] = (s * gl).clamp(-0.96, 0.96);
                out[k * 2 + 1] = (s * gr).clamp(-0.96, 0.96);
            }
        }
        SynthPreset::KeyboardSpace => {
            // Crisp wide spacebar commit: stabilizer wire rattle/snap + resonant ABS bar clack + tight punchy body
            let mut hp_snap = Biquad::highpass(sr, 2900.0, 0.8);
            let mut bp_bar = Biquad::bandpass(sr, 1950.0, 1.9);
            let mut bp_stab = Biquad::bandpass(sr, 4700.0, 1.8);
            let mut hp_up = Biquad::highpass(sr, 3600.0, 0.85);
            let len = ((0.065 * sr) as usize).min(frames);
            for k in 0..len {
                let lt = k as f32 / sr;
                let n = rng.next_bipolar();
                let atk = 1.0 - (-lt * 9000.0).exp();
                let snap = (-lt * 460.0).exp() * hp_snap.process(n) * 1.18;
                let bar = (-lt * 255.0).exp() * bp_bar.process(n) * 2.25;
                // Subtle second stabilizer contact 2.2ms after primary impact
                let stab_env = (-lt * 420.0).exp()
                    + if lt > 0.0022 {
                        (-(lt - 0.0022) * 440.0).exp() * 0.55
                    } else {
                        0.0
                    };
                let stab = stab_env * bp_stab.process(n) * 1.65;
                let body = (-lt * 175.0).exp()
                    * ((TAU * (235.0 + 130.0 * (-lt * 240.0).exp()) * lt).sin() * 0.30
                        + (TAU * 540.0 * lt).sin() * 0.14);
                let up = if lt > 0.025 {
                    let ut = lt - 0.025;
                    (-ut * 460.0).exp() * hp_up.process(rng.next_bipolar()) * 0.48
                } else {
                    0.0
                };
                let s = ((snap + bar + stab + body + up) * atk * 0.96).tanh() * 0.95;
                out[k * 2] = s * 0.97;
                out[k * 2 + 1] = s * 0.97;
            }
        }
        SynthPreset::KeyboardEnter => {
            // Decisive crisp mechanical Enter keystroke (message send): bright stem clack + firm plate + crisp rebound
            let mut hp_snap = Biquad::highpass(sr, 3300.0, 0.8);
            let mut bp_clack = Biquad::bandpass(sr, 2600.0, 2.0);
            let mut bp_hi = Biquad::bandpass(sr, 5600.0, 1.8);
            let mut hp_up = Biquad::highpass(sr, 3900.0, 0.85);
            let len = ((0.065 * sr) as usize).min(frames);
            for k in 0..len {
                let lt = k as f32 / sr;
                let n = rng.next_bipolar();
                let atk = 1.0 - (-lt * 9500.0).exp();
                let snap = (-lt * 480.0).exp() * hp_snap.process(n) * 1.32;
                let clack = (-lt * 270.0).exp() * bp_clack.process(n) * 2.35;
                let hi = (-lt * 430.0).exp() * bp_hi.process(n) * 2.05;
                let body = (-lt * 185.0).exp()
                    * ((TAU * (290.0 + 170.0 * (-lt * 260.0).exp()) * lt).sin() * 0.30
                        + (TAU * 660.0 * lt).sin() * 0.15);
                let rebound = if lt > 0.027 {
                    let ut = lt - 0.027;
                    (-ut * 480.0).exp()
                        * (hp_up.process(rng.next_bipolar()) * 0.56
                            + (TAU * 3700.0 * ut).sin() * 0.11)
                } else {
                    0.0
                };
                let s = ((snap + clack + hi + body + rebound) * atk * 1.02).tanh() * 0.96;
                out[k * 2] = s * 0.93;
                out[k * 2 + 1] = s;
            }
        }
        SynthPreset::KeyboardBackspace => {
            // Crisp wide Backspace key tap(s) — hollow bright clack with fast clean transient
            let mut cursor = if dur <= 0.075 { 0.0 } else { 0.015 };
            let mut idx_k = 0usize;
            while cursor < dur - 0.02 || idx_k == 0 {
                let start = (cursor * sr) as usize;
                let len = (if dur <= 0.075 { 0.060 } else { 0.040 } * sr) as usize;
                let pitch = 0.94 + rng.next_unit() * 0.14;
                let mut hp_snap = Biquad::highpass(sr, 3200.0, 0.8);
                let mut bp_clack = Biquad::bandpass(sr, 2150.0 * pitch, 2.0);
                let mut bp_hi = Biquad::bandpass(sr, 4900.0 * pitch, 1.8);
                let mut hp_up = Biquad::highpass(sr, 3900.0, 0.85);
                for k in 0..len {
                    let idx = start + k;
                    if idx >= frames {
                        break;
                    }
                    let lt = k as f32 / sr;
                    let n = rng.next_bipolar();
                    let atk = 1.0 - (-lt * 9500.0).exp();
                    let snap = (-lt * 500.0).exp() * hp_snap.process(n) * 1.18;
                    let clack = (-lt * 290.0).exp() * bp_clack.process(n) * 2.15;
                    let hi = (-lt * 430.0).exp() * bp_hi.process(n) * 1.80;
                    let body = (-lt * 210.0).exp()
                        * (TAU * (305.0 * pitch + 160.0 * (-lt * 270.0).exp()) * lt).sin()
                        * 0.24;
                    let up = if dur <= 0.075 && lt > 0.021 {
                        let ut = lt - 0.021;
                        (-ut * 520.0).exp() * hp_up.process(rng.next_bipolar()) * 0.44
                    } else {
                        0.0
                    };
                    let s = ((snap + clack + hi + body + up) * atk * 0.92).tanh() * 0.94;
                    out[idx * 2] = (out[idx * 2] + s * 0.92).clamp(-0.98, 0.98);
                    out[idx * 2 + 1] = (out[idx * 2 + 1] + s).clamp(-0.98, 0.98);
                }
                cursor += 0.058 + rng.next_unit() * 0.014;
                idx_k += 1;
            }
        }
        SynthPreset::MouseClick => {
            // Ultra-crisp desktop optical mouse Omron microswitch press + clean higher-pitched release click
            let mut hp_down = Biquad::highpass(sr, 2800.0, 0.85);
            let mut bp_switch = Biquad::bandpass(sr, 4150.0, 2.3);
            let mut bp_spark = Biquad::bandpass(sr, 7500.0, 1.9);
            let mut hp_up = Biquad::highpass(sr, 3600.0, 0.85);
            let mut bp_up = Biquad::bandpass(sr, 5200.0, 2.2);
            let rel_at = 0.048f32;
            for i in 0..frames {
                let t = i as f32 / sr;
                let n = rng.next_bipolar();
                let atk = 1.0 - (-t * 14000.0).exp();
                // Microswitch leaf-spring press click (razor-sharp 3.5-8kHz transient + subtle 1.2kHz plastic shell)
                let down_noise = (-t * 480.0).exp() * hp_down.process(n) * 1.45
                    + (-t * 360.0).exp() * bp_switch.process(n) * 2.55
                    + (-t * 540.0).exp() * bp_spark.process(n) * 2.10;
                let down_tone = (-t * 520.0).exp()
                    * ((TAU * 3680.0 * t).sin() * 0.24 + (TAU * 6300.0 * t).sin() * 0.16)
                    + (-t * 380.0).exp()
                        * ((TAU * 1260.0 * t).sin() * 0.16 + (TAU * 580.0 * t).sin() * 0.10);
                let down = (down_noise + down_tone) * atk;

                // Lighter, brighter button release un-click ~48ms later
                let up = if t > rel_at {
                    let ut = t - rel_at;
                    let uatk = 1.0 - (-ut * 14000.0).exp();
                    let un = rng.next_bipolar();
                    let up_noise = (-ut * 560.0).exp() * hp_up.process(un) * 0.85
                        + (-ut * 480.0).exp() * bp_up.process(un) * 1.45;
                    let up_tone = (-ut * 620.0).exp()
                        * ((TAU * 4720.0 * ut).sin() * 0.16 + (TAU * 7900.0 * ut).sin() * 0.10);
                    (up_noise + up_tone) * uatk
                } else {
                    0.0
                };
                let s = ((down + up) * 0.98).tanh() * 0.96;
                out[i * 2] = s * 0.94;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::ImMessagePing => {
            // Classic nostalgic 2008 IM double-chirp notification ("di-di" harmonic ping)
            for i in 0..frames {
                let t = i as f32 / sr;
                let p1 = if t < 0.14 {
                    let env = (1.0 - (-t * 320.0).exp()) * (-t * 28.0).exp();
                    let f = 1480.0 + 260.0 * (-t * 45.0).exp();
                    ((TAU * f * t).sin() * 0.72 + (TAU * f * 2.0 * t).sin() * 0.22) * env
                } else {
                    0.0
                };
                let p2 = if t >= 0.125 && t < 0.34 {
                    let lt = t - 0.125;
                    let env = (1.0 - (-lt * 320.0).exp()) * (-lt * 22.0).exp();
                    let f = 1760.0 + 320.0 * (-lt * 40.0).exp();
                    ((TAU * f * lt).sin() * 0.75 + (TAU * f * 2.0 * lt).sin() * 0.24) * env
                } else {
                    0.0
                };
                let s = (p1 + p2) * 0.62;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::ImOnlineCough => {
            // Subtle nostalgic contact-online double-tap wood/chime alert
            for i in 0..frames {
                let t = i as f32 / sr;
                let tap1 = if t < 0.11 {
                    let env = (1.0 - (-t * 400.0).exp()) * (-t * 44.0).exp();
                    ((TAU * 620.0 * t).sin() * 0.65 + (TAU * 930.0 * t).sin() * 0.30) * env
                } else {
                    0.0
                };
                let tap2 = if t >= 0.11 && t < 0.28 {
                    let lt = t - 0.11;
                    let env = (1.0 - (-lt * 400.0).exp()) * (-lt * 32.0).exp();
                    ((TAU * 820.0 * lt).sin() * 0.65 + (TAU * 1230.0 * lt).sin() * 0.28) * env
                } else {
                    0.0
                };
                let s = (tap1 + tap2) * 0.56;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::XpNotify => {
            // Warm nostalgic two-note desktop balloon notification chime
            for i in 0..frames {
                let t = i as f32 / sr;
                let n1 = if t < 0.32 {
                    let env = (1.0 - (-t * 220.0).exp()) * (-t * 9.0).exp();
                    ((TAU * 587.33 * t).sin() * 0.6 + (TAU * 1174.66 * t).sin() * 0.22) * env
                } else {
                    0.0
                };
                let n2 = if t >= 0.095 {
                    let lt = t - 0.095;
                    let env = (1.0 - (-lt * 220.0).exp()) * (-lt * 6.5).exp();
                    ((TAU * 880.0 * lt).sin() * 0.62 + (TAU * 1760.0 * lt).sin() * 0.18) * env
                } else {
                    0.0
                };
                let s = (n1 + n2) * 0.48;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::XpError => {
            // Authoritative retro OS critical-stop / trojan alert low-mid chord thud
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = (1.0 - (-t * 360.0).exp()) * (-t * 7.8).exp();
                let chord = (TAU * 196.0 * t).sin() * 0.45
                    + (TAU * 233.08 * t).sin() * 0.38
                    + (TAU * 293.66 * t).sin() * 0.34
                    + (TAU * 466.16 * t).sin() * 0.18;
                let punch = (-t * 90.0).exp() * (TAU * 98.0 * t).sin() * 0.45;
                let s = ((chord * env + punch) * 0.72).tanh() * 0.76;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::XpNavigate => {
            // Classic Windows XP Explorer crisp folder navigation click ("Start.wav" double-tick feel)
            let mut bp = Biquad::bandpass(sr, 2400.0, 2.2);
            for i in 0..frames {
                let t = i as f32 / sr;
                let n = bp.process(rng.next_bipolar());
                let t1 = (-t * 280.0).exp() * ((TAU * 1320.0 * t).sin() * 0.55 + n * 0.65);
                let t2 = if t > 0.028 {
                    let lt = t - 0.028;
                    (-lt * 340.0).exp() * ((TAU * 1760.0 * lt).sin() * 0.45 + n * 0.40)
                } else {
                    0.0
                };
                let s = ((t1 + t2) * 0.64).tanh();
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::XpBalloon => {
            // Soft Windows XP tray balloon notification pop ("Balloon.wav" style hollow woody pop)
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = (1.0 - (-t * 400.0).exp()) * (-t * 36.0).exp();
                let f = 620.0 + 460.0 * (-t * 52.0).exp();
                let s =
                    ((TAU * f * t).sin() * 0.68 + (TAU * f * 1.98 * t).sin() * 0.20) * env * 0.72;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::UsbConnect => {
            // Iconic Windows XP Hardware Insert ascending two-note "ding-dong" chime
            for i in 0..frames {
                let t = i as f32 / sr;
                let n1 = if t < 0.17 {
                    let env = (1.0 - (-t * 280.0).exp()) * (-t * 16.0).exp();
                    ((TAU * 523.25 * t).sin() * 0.70 + (TAU * 1046.5 * t).sin() * 0.22) * env
                } else {
                    0.0
                };
                let n2 = if t >= 0.135 {
                    let lt = t - 0.135;
                    let env = (1.0 - (-lt * 260.0).exp()) * (-lt * 10.5).exp();
                    ((TAU * 783.99 * lt).sin() * 0.72 + (TAU * 1567.98 * lt).sin() * 0.24) * env
                } else {
                    0.0
                };
                let s = ((n1 + n2) * 0.68).tanh();
                out[i * 2] = s * 0.96;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::QqNudge => {
            // Classic 2008 QQ Window Nudge rapid buzzing shake alert
            for i in 0..frames {
                let t = i as f32 / sr;
                let burst = ((t * 22.0 * TAU).sin().max(0.0)).powf(0.6);
                let env = (1.0 - (-t * 180.0).exp()) * (-t * 4.5).exp() * (0.45 + 0.55 * burst);
                let f = 410.0 + 95.0 * (TAU * 18.0 * t).sin();
                let buzz = (TAU * f * t).sin() * 0.55
                    + (TAU * f * 2.02 * t).sin() * 0.28
                    + (TAU * 115.0 * t).sin() * 0.35;
                let s = (buzz * env * 0.78).tanh();
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        SynthPreset::HddSeek => {
            // Subtle vintage 2008 mechanical HDD actuator seek chatter (opening archives/folders)
            let mut bp = Biquad::bandpass(sr, 1850.0, 2.4);
            let mut cursor = 0.01f32;
            while cursor < dur - 0.02 {
                let start = (cursor * sr) as usize;
                let len = (0.014 * sr) as usize;
                let amp = 0.28 + rng.next_unit() * 0.34;
                for k in 0..len {
                    let idx = start + k;
                    if idx >= frames {
                        break;
                    }
                    let lt = k as f32 / sr;
                    let tick = (-lt * 650.0).exp()
                        * (bp.process(rng.next_bipolar()) * 1.4 + (TAU * 420.0 * lt).sin() * 0.4);
                    let s = (tick * amp).clamp(-0.6, 0.6);
                    out[idx * 2] = (out[idx * 2] + s * 0.9).clamp(-0.95, 0.95);
                    out[idx * 2 + 1] = (out[idx * 2 + 1] + s).clamp(-0.95, 0.95);
                }
                cursor += 0.018 + rng.next_unit() * 0.026;
            }
        }
        SynthPreset::AiThinkPulse => {
            // Subtle airy crystalline completion chime for AI tool-call finish
            let fade = (0.02 * sr) as usize;
            for i in 0..frames {
                let t = i as f32 / sr;
                let env = edge_envelope(i, frames, fade) * (-t * 5.2).exp();
                let shimmer = (TAU * 783.99 * t).sin() * 0.42
                    + (TAU * 1174.66 * t).sin() * 0.28
                    + (TAU * 1567.98 * t).sin() * 0.15;
                let s = shimmer * env * 0.42;
                out[i * 2] = s;
                out[i * 2 + 1] = s * 0.96;
            }
        }
    }

    out
}

/// Renders a parametric `ToneSpec` patch (oscillator/FM/noise + pitch sweep + ADSR + LFO + filter).
pub fn synth_tone(spec: &ToneSpec, sample_rate: u32, seed: u64) -> Vec<f32> {
    let dur = spec.duration_sec.max(0.02);
    let frames = (dur * sample_rate as f32).round() as usize;
    let sr = sample_rate as f32;
    let mut out = vec![0.0f32; frames * 2];
    let mut rng = FastRng::new(seed ^ 0x70E1_4411);

    let f0 = spec.freq_hz.clamp(16.0, sr * 0.42);
    let f1 = spec.freq_end_hz.unwrap_or(f0).clamp(16.0, sr * 0.42);
    let atk = spec.attack_sec.max(0.001);
    let dec = spec.decay_sec.max(0.001);
    let sus = spec.sustain.clamp(0.0, 1.0);
    let rel = spec.release_sec.max(0.002).min(dur * 0.9);
    let rel_start = (dur - rel).max(0.0);

    let mut lp_l = spec
        .filter_cutoff_hz
        .map(|fc| Biquad::lowpass(sr, fc, spec.filter_q));

    let mut phase = 0.0f32;
    let mut mod_phase = 0.0f32;
    // Pink/brown noise state
    let mut b0 = 0.0f32;
    let mut b1 = 0.0f32;
    let mut b2 = 0.0f32;
    let mut brown = 0.0f32;

    for i in 0..frames {
        let t = i as f32 / sr;
        let u = (t / dur).clamp(0.0, 1.0);

        // Exponential frequency glide when both > 0
        let base_freq = if (f0 - f1).abs() > 0.01 {
            f0 * (f1 / f0).powf(u)
        } else {
            f0
        };
        let lfo_mult = if spec.lfo_hz > 0.0 && spec.lfo_depth_semitones.abs() > 0.001 {
            let semi = (TAU * spec.lfo_hz * t).sin() * spec.lfo_depth_semitones;
            2.0f32.powf(semi / 12.0)
        } else {
            1.0
        };
        let freq = (base_freq * lfo_mult).clamp(16.0, sr * 0.45);
        phase = (phase + freq / sr).fract();
        mod_phase = (mod_phase + (freq * spec.fm_ratio.max(0.1)) / sr).fract();

        let raw = match spec.waveform {
            OscWaveform::Sine => (TAU * phase).sin(),
            OscWaveform::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
            OscWaveform::Saw => phase * 2.0 - 1.0,
            OscWaveform::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            OscWaveform::Pulse => {
                if phase < spec.pulse_width.clamp(0.05, 0.95) {
                    1.0
                } else {
                    -1.0
                }
            }
            OscWaveform::Fm => {
                let m = (TAU * mod_phase).sin() * spec.fm_index;
                (TAU * phase + m).sin()
            }
            OscWaveform::WhiteNoise => rng.next_bipolar(),
            OscWaveform::PinkNoise => {
                let w = rng.next_bipolar();
                b0 = 0.99765 * b0 + w * 0.099046;
                b1 = 0.96300 * b1 + w * 0.2965164;
                b2 = 0.57000 * b2 + w * 1.0526913;
                (b0 + b1 + b2 + w * 0.1848) * 0.24
            }
            OscWaveform::BrownNoise => {
                brown = (brown + rng.next_bipolar() * 0.06).clamp(-1.0, 1.0);
                brown * 0.85
            }
        };

        // ADSR envelope
        let env = if t < atk {
            t / atk
        } else if t < atk + dec {
            let du = (t - atk) / dec;
            1.0 + (sus - 1.0) * du
        } else if t < rel_start {
            sus
        } else {
            let ru = ((t - rel_start) / rel).clamp(0.0, 1.0);
            sus * (1.0 - ru)
        };

        let filtered = if let Some(ref mut lp) = lp_l {
            lp.process(raw)
        } else {
            raw
        };
        let s = (filtered * env * 0.65).clamp(-1.0, 1.0);
        out[i * 2] = s;
        out[i * 2 + 1] = s;
    }

    out
}

/// Generates a continuous background audio bed / generative music bed in stereo interleaved PCM.
pub fn synth_bed(kind: BedKind, total_frames: usize, sample_rate: u32, seed: u64) -> Vec<f32> {
    let mut out = vec![0.0f32; total_frames * 2];
    let sr = sample_rate as f32;
    let total_sec = total_frames as f32 / sr;
    let mut rng = FastRng::new(seed ^ (kind as u64).wrapping_mul(0x9E37_79B9));

    match kind {
        BedKind::AnalogDrone => {
            let mut b0 = 0.0f32;
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let lfo = 0.72 + 0.28 * (TAU * 0.13 * t).sin();
                let sub = (TAU * 36.7 * t).sin() * 0.35;
                let root_l = (TAU * 55.0 * t).sin() * 0.30;
                let root_r = (TAU * 55.38 * t).sin() * 0.30;
                let fifth = (TAU * 82.41 * t).sin() * 0.14 * (0.6 + 0.4 * (TAU * 0.07 * t).cos());
                let eerie = (TAU * 116.5 * t).sin() * 0.06;
                let noise = rng.next_bipolar();
                b0 = b0 * 0.96 + noise * 0.04;
                out[i * 2] = ((sub + root_l + fifth + eerie) * lfo + b0 * 0.22).tanh() * 0.75;
                out[i * 2 + 1] = ((sub + root_r + fifth + eerie) * lfo + b0 * 0.22).tanh() * 0.75;
            }
        }
        BedKind::TapeHiss => {
            let mut lp_l = 0.0f32;
            let mut lp_r = 0.0f32;
            for i in 0..total_frames {
                let nl = rng.next_bipolar();
                let nr = rng.next_bipolar();
                lp_l = lp_l * 0.68 + nl * 0.32;
                lp_r = lp_r * 0.68 + nr * 0.32;
                out[i * 2] = lp_l * 0.38;
                out[i * 2 + 1] = lp_r * 0.38;
            }
        }
        BedKind::MainsHum60Hz => {
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let hum = (TAU * 60.0 * t).sin() * 0.55
                    + (TAU * 120.0 * t).sin() * 0.25
                    + (TAU * 180.0 * t).sin() * 0.12;
                let s = hum * 0.42;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        BedKind::NoirRain => {
            // Multi-layer stereo rainfall + distant window rumble + occasional crisp raindrop patter
            let mut lp_l = Biquad::lowpass(sr, 2800.0, 0.707);
            let mut lp_r = Biquad::lowpass(sr, 2650.0, 0.707);
            let mut rumble_lp = Biquad::lowpass(sr, 160.0, 0.707);
            let mut drop_env_l = 0.0f32;
            let mut drop_env_r = 0.0f32;
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let swell = 0.82 + 0.18 * (TAU * 0.11 * t).sin();
                let nl = rng.next_bipolar();
                let nr = rng.next_bipolar();
                let rain_l = lp_l.process(nl) * 0.42 * swell;
                let rain_r = lp_r.process(nr) * 0.42 * swell;
                let rumble = rumble_lp.process(nl + nr) * 0.24;

                if rng.next_unit() < 0.00055 {
                    drop_env_l = 0.45;
                }
                if rng.next_unit() < 0.00055 {
                    drop_env_r = 0.45;
                }
                drop_env_l *= 0.992;
                drop_env_r *= 0.992;

                out[i * 2] = (rain_l + rumble + nl * drop_env_l * 0.5).tanh() * 0.65;
                out[i * 2 + 1] = (rain_r + rumble + nr * drop_env_r * 0.5).tanh() * 0.65;
            }
        }
        BedKind::CrtWhine => {
            // Authentic 1990s CRT TV tube 50Hz mains hum + gentle 7.8kHz/15.6kHz flyback undertone
            let mut lp = 0.0f32;
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let hum = (TAU * 50.0 * t).sin() * 0.40 + (TAU * 100.0 * t).sin() * 0.22;
                let tube = (TAU * 7812.5 * t).sin() * 0.045 + (TAU * 15625.0 * t).sin() * 0.035;
                lp = lp * 0.72 + rng.next_bipolar() * 0.28;
                let s = (hum + tube + lp * 0.14) * 0.55;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        BedKind::SubwayRumble => {
            // Rhythmic subterranean train rail clack-clack + deep tunnel rumble
            let mut rumble_lp = Biquad::lowpass(sr, 130.0, 0.85);
            let mut rail_bp = Biquad::bandpass(sr, 380.0, 1.8);
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let n = rng.next_bipolar();
                let tunnel = rumble_lp.process(n) * 1.65 + (TAU * 46.0 * t).sin() * 0.20;
                // Double rail-joint clack every 1.45s
                let ct = t % 1.45;
                let c1 = (-ct * 36.0).exp();
                let c2 = if ct > 0.17 {
                    (-(ct - 0.17) * 38.0).exp() * 0.85
                } else {
                    0.0
                };
                let clack = rail_bp.process(n) * (c1 + c2) * 1.45;
                let s = ((tunnel + clack) * 0.72).tanh() * 0.72;
                out[i * 2] = s;
                out[i * 2 + 1] = ((tunnel * 0.96 + clack * 1.05) * 0.72).tanh() * 0.72;
            }
        }
        BedKind::MusicBoxLullaby => {
            // Generative uncanny out-of-tune A-minor music-box lullaby with VHS tape drift
            let score = MusicScoreSpec {
                bpm: 74.0,
                instrument: MusicInstrument::MusicBox,
                notes: vec![
                    NoteEvent::Shorthand("E5:1.0".into()),
                    NoteEvent::Shorthand("C5:0.5".into()),
                    NoteEvent::Shorthand("B4:0.5".into()),
                    NoteEvent::Shorthand("A4:1.0".into()),
                    NoteEvent::Shorthand("E5:1.0".into()),
                    NoteEvent::Shorthand("F5:1.0".into()),
                    NoteEvent::Shorthand("D#5:0.5".into()),
                    NoteEvent::Shorthand("E5:1.5".into()),
                    NoteEvent::Shorthand("R:1.0".into()),
                    NoteEvent::Shorthand("C5:1.0".into()),
                    NoteEvent::Shorthand("A4:1.0".into()),
                    NoteEvent::Shorthand("G#4:1.0".into()),
                    NoteEvent::Shorthand("A4:2.0".into()),
                    NoteEvent::Shorthand("R:2.0".into()),
                ],
                detune_cents: -22.0,
                wow_flutter: 0.38,
                reverb: 0.42,
                repeat: 1,
                loop_to_sec: Some(total_sec.max(0.5)),
                tail_sec: 0.5,
            };
            let mut pcm = synth_music_score(&score, sample_rate, seed);
            pcm.resize(total_frames * 2, 0.0);
            out = pcm;
        }
        BedKind::RetroTvMuzak => {
            // Authentic 1990s Chinese local cable TV / EPG pentatonic DX7 electric-piano + soft bass muzak!
            let ep_score = MusicScoreSpec {
                bpm: 102.0,
                instrument: MusicInstrument::FmEpiano,
                notes: vec![
                    NoteEvent::Shorthand("C5+E4:1.0".into()),
                    NoteEvent::Shorthand("D5:0.5".into()),
                    NoteEvent::Shorthand("E5:0.5".into()),
                    NoteEvent::Shorthand("G5+C5:1.5".into()),
                    NoteEvent::Shorthand("E5:0.5".into()),
                    NoteEvent::Shorthand("A5+C5:1.0".into()),
                    NoteEvent::Shorthand("G5:1.0".into()),
                    NoteEvent::Shorthand("E5+G4:1.5".into()),
                    NoteEvent::Shorthand("D5:0.5".into()),
                    NoteEvent::Shorthand("C5+E4:1.0".into()),
                    NoteEvent::Shorthand("A4:1.0".into()),
                    NoteEvent::Shorthand("D5+F4:1.5".into()),
                    NoteEvent::Shorthand("E5:0.5".into()),
                    NoteEvent::Shorthand("G4+C5:2.0".into()),
                    NoteEvent::Shorthand("R:2.0".into()),
                ],
                detune_cents: -11.0,
                wow_flutter: 0.24,
                reverb: 0.26,
                repeat: 1,
                loop_to_sec: Some(total_sec.max(0.5)),
                tail_sec: 0.4,
            };
            let bass_score = MusicScoreSpec {
                bpm: 102.0,
                instrument: MusicInstrument::SubBass,
                notes: vec![
                    NoteEvent::Shorthand("C3:2.0".into()),
                    NoteEvent::Shorthand("G2:2.0".into()),
                    NoteEvent::Shorthand("A2:2.0".into()),
                    NoteEvent::Shorthand("E2:2.0".into()),
                    NoteEvent::Shorthand("F2:2.0".into()),
                    NoteEvent::Shorthand("D2:2.0".into()),
                    NoteEvent::Shorthand("G2:2.0".into()),
                    NoteEvent::Shorthand("C2:2.0".into()),
                ],
                detune_cents: -11.0,
                wow_flutter: 0.16,
                reverb: 0.0,
                repeat: 1,
                loop_to_sec: Some(total_sec.max(0.5)),
                tail_sec: 0.2,
            };
            let ep = synth_music_score(&ep_score, sample_rate, seed);
            let bass = synth_music_score(&bass_score, sample_rate, seed ^ 0x99);
            for i in 0..out.len() {
                let a = ep.get(i).copied().unwrap_or(0.0);
                let b = bass.get(i).copied().unwrap_or(0.0);
                out[i] = (a * 0.72 + b * 0.34).tanh();
            }
        }
        BedKind::DarkAmbientPad => {
            // Slowly evolving bowed-glass dark cluster chord (D2 + A2 + Eb3 + F3)
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let breath1 = 0.55 + 0.45 * (TAU * 0.08 * t).sin();
                let breath2 = 0.55 + 0.45 * (TAU * 0.053 * t + 1.4).sin();
                let d2 = (TAU * 73.42 * t).sin() * 0.36;
                let a2_l = (TAU * 110.0 * t).sin() * 0.26 * breath1;
                let a2_r = (TAU * 110.45 * t).sin() * 0.26 * breath1;
                let eb3 = (TAU * 155.56 * t).sin() * 0.16 * breath2; // minor 2nd tension!
                let f3 = (TAU * 174.61 * t).sin() * 0.14 * breath1;
                let high = (TAU * 311.13 * t).sin() * 0.05 * breath2;
                out[i * 2] = (d2 + a2_l + eb3 + f3 + high).tanh() * 0.72;
                out[i * 2 + 1] = (d2 + a2_r + eb3 * 0.92 + f3 * 1.06 + high).tanh() * 0.72;
            }
        }
        BedKind::NightCrickets => {
            // Midnight rural county crickets + faint warm wind
            let mut wind_lp = Biquad::lowpass(sr, 420.0, 0.707);
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let wind = wind_lp.process(rng.next_bipolar()) * 0.22;
                // Two independent cricket chirp cadences in L and R
                let c_cycle_l = t % 1.35;
                let chirp_l = if c_cycle_l < 0.36 {
                    let pulse = (0.5 + 0.5 * (TAU * 28.0 * c_cycle_l).sin()).powf(2.0);
                    (TAU * 4320.0 * t).sin() * pulse * 0.22
                } else {
                    0.0
                };
                let c_cycle_r = (t + 0.62) % 1.62;
                let chirp_r = if c_cycle_r < 0.42 {
                    let pulse = (0.5 + 0.5 * (TAU * 24.0 * c_cycle_r).sin()).powf(2.0);
                    (TAU * 4680.0 * t).sin() * pulse * 0.18
                } else {
                    0.0
                };
                out[i * 2] = (wind + chirp_l + chirp_r * 0.28).tanh() * 0.75;
                out[i * 2 + 1] = (wind + chirp_r + chirp_l * 0.28).tanh() * 0.75;
            }
        }
        BedKind::HeartbeatPulse => {
            // Continuous tense heartbeat pulse
            let mut phase = 0.0f32;
            let period = 1.05f32;
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let ct = t % period;
                let lub = (-ct * 16.0).exp() * (1.0 - (-ct * 150.0).exp());
                let dub = if ct > 0.24 {
                    let dt = ct - 0.24;
                    (-dt * 22.0).exp() * (1.0 - (-dt * 170.0).exp()) * 0.68
                } else {
                    0.0
                };
                let env = lub + dub;
                phase += TAU * (40.0 + 36.0 * env) / sr;
                let s = (phase.sin() * 1.45).tanh() * env * 0.76;
                out[i * 2] = s;
                out[i * 2 + 1] = s;
            }
        }
        BedKind::CamcorderMotor => {
            // Authentic Sony Hi8/MiniDV internal cassette transport motor whirr + head drum hum + faint room air
            let mut bp_motor = Biquad::bandpass(sr, 245.0, 3.8);
            let mut lp_air = Biquad::lowpass(sr, 1800.0, 0.707);
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let flutter = 0.88 + 0.12 * (TAU * 6.2 * t).sin();
                // Head drum spinning at ~30Hz (1800 rpm) + harmonics
                let drum = (TAU * 30.0 * t).sin() * 0.12
                    + (TAU * 90.0 * t).sin() * 0.16
                    + (TAU * 240.0 * t).sin() * 0.11 * flutter;
                let n = rng.next_bipolar();
                let mech = bp_motor.process(n) * 0.42 * flutter;
                let air = lp_air.process(n) * 0.18;
                let l = (drum + mech + air) * 0.52;
                let r = (drum * 0.96 + mech * 1.04 + rng.next_bipolar() * 0.05) * 0.52;
                out[i * 2] = l.clamp(-0.95, 0.95);
                out[i * 2 + 1] = r.clamp(-0.95, 0.95);
            }
        }
        BedKind::FilmProjectorLoop => {
            // Rhythmic 18fps 16mm optical projector clatter + optical-track crackle + warm tube hum
            let mut bp_clack = Biquad::bandpass(sr, 920.0, 2.4);
            let mut lp_hiss = Biquad::lowpass(sr, 2400.0, 0.707);
            let period = 1.0 / 18.0;
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let ct = t % period;
                let shutter = (-ct * 110.0).exp();
                let n = rng.next_bipolar();
                let clatter = bp_clack.process(n) * shutter * 0.62;
                let pop = if rng.next_unit() < 0.00045 {
                    rng.next_bipolar() * 0.75
                } else {
                    0.0
                };
                let hum = (TAU * 60.0 * t).sin() * 0.14 + (TAU * 120.0 * t).sin() * 0.08;
                let hiss = lp_hiss.process(n) * 0.16;
                let s = (clatter + hiss + hum + pop).tanh() * 0.56;
                out[i * 2] = s;
                out[i * 2 + 1] = (s * 0.95 + pop * 0.2).clamp(-0.95, 0.95);
            }
        }
        BedKind::DeadChannelSnow => {
            // Midnight off-air VHF carrier static snow + 50/60Hz broadcast hum + slow atmospheric RF drift
            let mut bp_rf = Biquad::bandpass(sr, 2100.0, 0.9);
            let mut lp_low = Biquad::lowpass(sr, 280.0, 0.8);
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let drift = 0.75 + 0.25 * (TAU * 0.19 * t).sin();
                let nl = rng.next_bipolar();
                let nr = rng.next_bipolar();
                let rf_l = bp_rf.process(nl) * 0.36 * drift;
                let rf_r = (nr * 0.26 + rf_l * 0.45) * drift;
                let hum = (TAU * 50.0 * t).sin() * 0.24
                    + (TAU * 100.0 * t).sin() * 0.11
                    + lp_low.process(nl) * 0.22;
                out[i * 2] = ((rf_l + hum) * 0.62).tanh();
                out[i * 2 + 1] = ((rf_r + hum) * 0.62).tanh();
            }
        }
        BedKind::PcCaseHum => {
            // Subtle 2008 desktop PC cooling fan airflow + gentle 100Hz PSU/HDD hum
            let mut lp_fan = Biquad::lowpass(sr, 520.0, 0.707);
            let mut bp_whir = Biquad::bandpass(sr, 215.0, 3.2);
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let n = rng.next_bipolar();
                let air = lp_fan.process(n) * 0.38;
                let fan = bp_whir.process(n) * 0.26;
                let psu = (TAU * 100.0 * t).sin() * 0.10 + (TAU * 150.0 * t).sin() * 0.05;
                let s = (air + fan + psu) * 0.55;
                out[i * 2] = s;
                out[i * 2 + 1] = (s * 0.96 + rng.next_bipolar() * 0.015).clamp(-0.95, 0.95);
            }
        }
        BedKind::NightSuspensePad => {
            // Sparse dark investigative tension drone (soft minor-second / fifth glass pad)
            let mut lp = Biquad::lowpass(sr, 680.0, 0.75);
            for i in 0..total_frames {
                let t = i as f32 / sr;
                let breathe = 0.62 + 0.38 * (TAU * 0.085 * t).sin();
                let pulse = 0.78 + 0.22 * (TAU * 0.21 * t + 0.8).sin();
                let sub = (TAU * 55.0 * t).sin() * 0.30;
                let root = (TAU * 110.0 * t).sin() * 0.24;
                let fifth = (TAU * 164.81 * t).sin() * 0.16 * pulse;
                let minor_tension =
                    (TAU * 233.08 * t).sin() * 0.08 * (0.5 + 0.5 * (TAU * 0.05 * t).cos());
                let air = lp.process(rng.next_bipolar()) * 0.10;
                let l = ((sub + root + fifth + minor_tension) * breathe + air).tanh() * 0.52;
                let r = ((sub + (TAU * 110.35 * t).sin() * 0.24 + fifth * 0.92 + minor_tension)
                    * breathe
                    + air)
                    .tanh()
                    * 0.52;
                out[i * 2] = l;
                out[i * 2 + 1] = r;
            }
        }
    }

    out
}

#[inline]
fn edge_envelope(i: usize, total: usize, fade: usize) -> f32 {
    if fade == 0 {
        return 1.0;
    }
    let f = fade.min(total / 2).max(1);
    if i < f {
        i as f32 / f as f32
    } else if i + f >= total {
        (total.saturating_sub(i)) as f32 / f as f32
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_input_taps_start_at_the_event_boundary() {
        let sr = 48_000;
        let leading_samples = (sr as usize * 5 / 1000) * 2;
        for preset in [
            SynthPreset::KeyboardTyping,
            SynthPreset::KeyboardKeyTap,
            SynthPreset::KeyboardSpace,
            SynthPreset::KeyboardEnter,
            SynthPreset::KeyboardBackspace,
            SynthPreset::MouseClick,
        ] {
            let tap = synth_preset(preset, 0.03, sr, 42);
            assert!(
                tap[..leading_samples].iter().any(|s| s.abs() > 0.03),
                "{preset:?} tap starts late"
            );
        }
        for preset in [SynthPreset::KeyboardTyping, SynthPreset::KeyboardBackspace] {
            let stream = synth_preset(preset, 0.5, sr, 42);
            assert!(
                stream[..leading_samples].iter().all(|s| *s == 0.0),
                "{preset:?} lost its legacy lead-in"
            );
        }
    }

    #[test]
    fn all_25_procedural_presets_generate_finite_non_silent_audio() {
        for &preset in SynthPreset::ALL {
            let pcm = synth_preset(preset, 0.6, 48_000, 42);
            assert!(!pcm.is_empty());
            let mut max_abs = 0.0f32;
            for &s in &pcm {
                assert!(s.is_finite(), "Non-finite sample in {:?}", preset);
                max_abs = max_abs.max(s.abs());
            }
            assert!(
                max_abs > 0.03,
                "Preset {:?} unexpectedly silent (peak={max_abs})",
                preset
            );
        }
    }

    #[test]
    fn all_11_beds_generate_finite_non_silent_audio() {
        for &bed in BedKind::ALL {
            let pcm = synth_bed(bed, 48_000, 48_000, 123);
            assert_eq!(pcm.len(), 96_000);
            let peak = pcm.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
            assert!(pcm.iter().all(|v| v.is_finite()), "Non-finite in {:?}", bed);
            assert!(
                peak > 0.02,
                "Bed {:?} unexpectedly silent (peak={peak})",
                bed
            );
        }
    }

    #[test]
    fn keyboard_and_mouse_sfx_have_crisp_high_frequency_definition() {
        let sr = 48_000u32;
        for preset in [
            SynthPreset::KeyboardKeyTap,
            SynthPreset::KeyboardSpace,
            SynthPreset::KeyboardEnter,
            SynthPreset::KeyboardBackspace,
            SynthPreset::MouseClick,
        ] {
            let pcm = synth_preset(preset, 0.10, sr, 2026);
            let mono: Vec<f32> = pcm.chunks_exact(2).map(|c| 0.5 * (c[0] + c[1])).collect();
            let mut hp = Biquad::highpass(sr as f32, 2000.0, 0.707);
            let mut lp = Biquad::lowpass(sr as f32, 500.0, 0.707);
            let mut hi_energy = 0.0f64;
            let mut lo_energy = 0.0f64;
            for &x in &mono {
                let h = hp.process(x) as f64;
                let l = lp.process(x) as f64;
                hi_energy += h * h;
                lo_energy += l * l;
            }
            assert!(
                hi_energy > lo_energy * 1.2,
                "{preset:?} still sounds muffled: >2kHz energy ({hi_energy:.4}) should clearly exceed <500Hz mud ({lo_energy:.4})"
            );
        }
    }

    #[test]
    fn parametric_tone_sweep_works() {
        let spec = ToneSpec {
            waveform: OscWaveform::Fm,
            freq_hz: 180.0,
            freq_end_hz: 520.0.into(),
            duration_sec: 0.5,
            attack_sec: 0.02,
            decay_sec: 0.1,
            sustain: 0.7,
            release_sec: 0.1,
            fm_ratio: 2.5,
            fm_index: 3.0,
            pulse_width: 0.5,
            lfo_hz: 5.0,
            lfo_depth_semitones: 0.5,
            filter_cutoff_hz: Some(2200.0),
            filter_q: 0.9,
        };
        let pcm = synth_tone(&spec, 48_000, 99);
        let peak = pcm.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.1 && pcm.iter().all(|v| v.is_finite()));
    }
}
