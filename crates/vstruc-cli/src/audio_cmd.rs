use anyhow::{bail, Context, Result};
use clap::Subcommand;
use serde::Serialize;
use std::path::PathBuf;
use vstruc_audio::{
    apply_audio_fx_chain, inspect_wav_file, mix_audio_score, synth_bed, synth_preset,
    write_wav_stereo_i16,
};
use vstruc_core::{AudioClipFx, AudioScoreDocument, BedKind, SynthPreset};

#[derive(Subcommand, Debug)]
pub enum AudioAction {
    /// List all 25 procedural SFX presets, 11 generative beds, 10 musical instruments, and DSP FX.
    Presets {
        #[arg(long)]
        json: bool,
    },
    /// Synthesize a procedural SFX preset straight to a 48kHz stereo WAV file (with optional DSP FX).
    Synth {
        /// Preset name (snake_case, e.g. door_knock, news_stinger, commercial_chime, horror_riser).
        #[arg(long)]
        preset: String,
        /// Duration in seconds.
        #[arg(long, default_value_t = 1.5)]
        duration: f32,
        /// Output WAV file path.
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 48_000)]
        sample_rate: u32,
        #[arg(long, default_value_t = 19980714)]
        seed: u64,
        /// Optional Schroeder hall reverb wetness [0.0..1.0].
        #[arg(long, default_value_t = 0.0)]
        reverb: f32,
        /// Optional VHS tape wow & flutter instability [0.0..1.0].
        #[arg(long, default_value_t = 0.0)]
        wow_flutter: f32,
        /// Optional pitch/speed scale (e.g. 0.72 lowers pitch & slows audio).
        #[arg(long)]
        pitch: Option<f32>,
        /// Optional bitcrush bit-depth (e.g. 6 or 8).
        #[arg(long)]
        bitcrush: Option<u8>,
        /// Optional sample-rate downsampling in Hz (e.g. 8000).
        #[arg(long)]
        downsample: Option<u32>,
        /// Optional echo delay time in seconds (e.g. 0.28).
        #[arg(long)]
        echo_delay: Option<f32>,
        /// Echo feedback [0.0..0.85].
        #[arg(long, default_value_t = 0.42)]
        echo_feedback: f32,
        /// Apply 300Hz-3300Hz vintage TV/radio broadcast filter.
        #[arg(long)]
        broadcast: bool,
        /// Reverse audio playback (backmasking horror effect).
        #[arg(long)]
        reverse: bool,
        /// Stereo pan [-1.0 left .. +1.0 right].
        #[arg(long, default_value_t = 0.0)]
        pan: f32,
        #[arg(long)]
        json: bool,
    },
    /// Synthesize a continuous generative background bed (rain, muzak, music box, subway, etc.) to WAV.
    Bed {
        /// Bed kind (snake_case, e.g. noir_rain, retro_tv_muzak, music_box_lullaby, subway_rumble).
        #[arg(long)]
        kind: String,
        /// Duration in seconds.
        #[arg(long, default_value_t = 8.0)]
        duration: f32,
        /// Output WAV file path.
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 0.85)]
        gain: f32,
        #[arg(long, default_value_t = 48_000)]
        sample_rate: u32,
        #[arg(long, default_value_t = 19980714)]
        seed: u64,
        #[arg(long)]
        json: bool,
    },
    /// Render a standalone multi-track programmatic AudioScoreDocument YAML/JSON to WAV.
    Compose {
        /// Path to an AudioScoreDocument YAML/JSON file.
        score: PathBuf,
        /// Output WAV file path.
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Inspect any WAV file for duration, loudness (RMS/Peak dBFS), silence, and clipping.
    Inspect {
        /// Input WAV file path.
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Serialize)]
struct AudioCatalog {
    sfx_presets: Vec<String>,
    beds: Vec<String>,
    instruments: Vec<&'static str>,
    tone_waveforms: Vec<&'static str>,
    dsp_fx: Vec<&'static str>,
}

pub fn handle_audio_command(action: AudioAction) -> Result<()> {
    match action {
        AudioAction::Presets { json } => {
            let sfx_presets: Vec<String> = SynthPreset::ALL
                .iter()
                .filter_map(|p| serde_json::to_value(p).ok()?.as_str().map(String::from))
                .collect();
            let beds: Vec<String> = BedKind::ALL
                .iter()
                .filter_map(|b| serde_json::to_value(b).ok()?.as_str().map(String::from))
                .collect();
            let catalog = AudioCatalog {
                sfx_presets,
                beds,
                instruments: vec![
                    "music_box",
                    "detuned_piano",
                    "fm_epiano",
                    "retro_brass",
                    "dark_pad",
                    "chiptune_square",
                    "sub_bass",
                    "bell",
                    "guzheng_pluck",
                    "lofi_drum",
                ],
                tone_waveforms: vec![
                    "sine",
                    "triangle",
                    "saw",
                    "square",
                    "pulse",
                    "fm",
                    "white_noise",
                    "pink_noise",
                    "brown_noise",
                ],
                dsp_fx: vec![
                    "broadcast_filter",
                    "stutter_end",
                    "pitch_scale",
                    "reverb",
                    "wow_flutter",
                    "bitcrush_bits",
                    "downsample_hz",
                    "echo_delay_sec",
                    "echo_feedback",
                    "reverse",
                    "pan",
                    "fade_in_sec",
                    "fade_out_sec",
                ],
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&catalog)?);
            } else {
                println!(
                    "Procedural SFX presets ({}):",
                    catalog.sfx_presets.len()
                );
                println!("  {}", catalog.sfx_presets.join(", "));
                println!(
                    "\nContinuous generative beds ({}):",
                    catalog.beds.len()
                );
                println!("  {}", catalog.beds.join(", "));
                println!(
                    "\nSequencer instruments ({}):",
                    catalog.instruments.len()
                );
                println!("  {}", catalog.instruments.join(", "));
                println!(
                    "\nParametric tone waveforms ({}):",
                    catalog.tone_waveforms.len()
                );
                println!("  {}", catalog.tone_waveforms.join(", "));
                println!("\nDSP effects ({}):", catalog.dsp_fx.len());
                println!("  {}", catalog.dsp_fx.join(", "));
            }
            Ok(())
        }
        AudioAction::Synth {
            preset,
            duration,
            output,
            sample_rate,
            seed,
            reverb,
            wow_flutter,
            pitch,
            bitcrush,
            downsample,
            echo_delay,
            echo_feedback,
            broadcast,
            reverse,
            pan,
            json,
        } => {
            let parsed: SynthPreset = serde_json::from_value(serde_json::Value::String(
                preset.trim().to_ascii_lowercase().replace('-', "_"),
            ))
            .with_context(|| {
                format!("Unknown synth preset '{preset}'. Run `vstruc audio presets` to see all 25 presets.")
            })?;
            let raw = synth_preset(parsed, duration, sample_rate, seed);
            let fx = AudioClipFx {
                broadcast_filter: broadcast,
                stutter_end: 0,
                pitch_scale: pitch,
                reverb,
                wow_flutter,
                bitcrush_bits: bitcrush,
                downsample_hz: downsample,
                echo_delay_sec: echo_delay,
                echo_feedback,
                reverse,
                pan,
                fade_in_sec: 0.0,
                fade_out_sec: 0.0,
            };
            let processed = apply_audio_fx_chain(raw, sample_rate, &fx);
            write_wav_stereo_i16(&processed, sample_rate, &output)?;
            let report = inspect_wav_file(&output)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Synthesized '{}' -> {} ({:.2}s, peak {:.1} dBFS, rms {:.1} dBFS)",
                    preset,
                    output.display(),
                    report.duration_sec,
                    report.peak_dbfs,
                    report.rms_dbfs
                );
            }
            Ok(())
        }
        AudioAction::Bed {
            kind,
            duration,
            output,
            gain,
            sample_rate,
            seed,
            json,
        } => {
            let parsed: BedKind = serde_json::from_value(serde_json::Value::String(
                kind.trim().to_ascii_lowercase().replace('-', "_"),
            ))
            .with_context(|| {
                format!("Unknown bed kind '{kind}'. Run `vstruc audio presets` to see all 11 beds.")
            })?;
            let total_frames = ((duration.max(0.1)) * sample_rate as f32).round() as usize;
            let mut pcm = synth_bed(parsed, total_frames, sample_rate, seed);
            for s in &mut pcm {
                *s = (*s * gain).clamp(-1.0, 1.0);
            }
            write_wav_stereo_i16(&pcm, sample_rate, &output)?;
            let report = inspect_wav_file(&output)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Synthesized bed '{}' -> {} ({:.2}s, peak {:.1} dBFS, rms {:.1} dBFS)",
                    kind,
                    output.display(),
                    report.duration_sec,
                    report.peak_dbfs,
                    report.rms_dbfs
                );
            }
            Ok(())
        }
        AudioAction::Compose {
            score,
            output,
            json,
        } => {
            let raw = std::fs::read_to_string(&score)
                .with_context(|| format!("Failed reading audio score {}", score.display()))?;
            let ext = score
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let doc: AudioScoreDocument = if ext == "json" {
                serde_json::from_str(&raw)?
            } else {
                serde_yaml::from_str(&raw)?
            };
            let base_dir = score
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."));
            let report = mix_audio_score(&doc, &base_dir, &output)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Composed {} -> {} ({:.2}s, peak {:.1} dBFS, rms {:.1} dBFS, clips={})",
                    score.display(),
                    output.display(),
                    report.duration_sec,
                    report.peak_dbfs,
                    report.rms_dbfs,
                    report.clipping_samples
                );
            }
            Ok(())
        }
        AudioAction::Inspect { file, json } => {
            if !file.exists() {
                bail!("Audio file not found: {}", file.display());
            }
            let report = inspect_wav_file(&file)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Audio {} | {}Hz {}ch | {:.2}s | peak {:.1} dBFS | rms {:.1} dBFS | clipping={} | silent={}",
                    report.path,
                    report.sample_rate,
                    report.channels,
                    report.duration_sec,
                    report.peak_dbfs,
                    report.rms_dbfs,
                    report.clipping_samples,
                    report.silent
                );
            }
            Ok(())
        }
    }
}
