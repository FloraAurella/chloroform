use anyhow::{bail, Context, Result};
use hound::WavReader;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use vstruc_core::resolver::{AudioEventKey, ProbedAudio};
use vstruc_core::{AudioSource, Timeline};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsAssetSummary {
    pub clip_id: String,
    pub event_index: usize,
    pub provider_used: String,
    pub cached: bool,
    pub duration_sec: f32,
    pub wav_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreparedAudioReport {
    pub cache_dir: PathBuf,
    pub assets: Vec<TtsAssetSummary>,
}

/// Prepares (synthesizes / converts / caches) all audio sources referenced in a timeline
/// and returns exact probed durations for timeline resolution.
pub fn prepare_timeline_audio(
    timeline: &mut Timeline,
    base_dir: &Path,
    cache_dir: &Path,
) -> Result<(HashMap<AudioEventKey, ProbedAudio>, PreparedAudioReport)> {
    let tts_cache = cache_dir.join("tts");
    let file_cache = cache_dir.join("files");
    std::fs::create_dir_all(&tts_cache)?;
    std::fs::create_dir_all(&file_cache)?;

    let sr = timeline.audio_master.sample_rate;
    let mut probed = HashMap::new();
    let mut summaries = Vec::new();

    // Resolve spanning tracks before mixing; unlike clip events these have no event key.
    let mut tracks = Vec::new();
    for (idx, mut tr) in timeline.audio_tracks.clone().into_iter().enumerate() {
        if let AudioSource::Bgm { name, .. } = &tr.source {
            if let Some(ext_path) =
                crate::bgm_library::resolve_external_bgm_file(name, Some(base_dir))
            {
                if let Some((wav, cached)) =
                    ensure_wav_48k(&ext_path, &file_cache, sr, 0.0, None, false)?
                {
                    summaries.push(TtsAssetSummary {
                        clip_id: tr.id.clone().unwrap_or_else(|| format!("bgm-{idx}")),
                        event_index: idx,
                        provider_used: "bgm_file".into(),
                        cached,
                        duration_sec: probe_wav_duration(&wav)?,
                        wav_path: Some(wav.clone()),
                    });
                    tr.source = AudioSource::File {
                        path: wav,
                        trim_start_sec: 0.0,
                        max_duration_sec: None,
                        optional_stream: false,
                    };
                    tr.loop_to_timeline = true;
                }
            } else if !crate::bgm_library::is_builtin_bgm(name) {
                bail!(
                    "Unknown BGM track '{name}'. Run `vstruc audio bgm list` to view built-in and custom BGM tracks."
                );
            }
        }
        if let AudioSource::File {
            path,
            trim_start_sec,
            max_duration_sec,
            optional_stream,
        } = &mut tr.source
        {
            let src = if path.is_absolute() {
                path.clone()
            } else {
                base_dir.join(&*path)
            };
            let Some((wav, cached)) = ensure_wav_48k(
                &src,
                &file_cache,
                sr,
                *trim_start_sec,
                *max_duration_sec,
                *optional_stream,
            )?
            else {
                continue;
            };
            summaries.push(TtsAssetSummary {
                clip_id: tr.id.clone().unwrap_or_else(|| format!("track-{idx}")),
                event_index: idx,
                provider_used: "file".into(),
                cached,
                duration_sec: probe_wav_duration(&wav)?,
                wav_path: Some(wav.clone()),
            });
            *path = wav;
            *trim_start_sec = 0.;
            *max_duration_sec = None;
        }
        tracks.push(tr);
    }
    for clip in &timeline.clips {
        for (idx, ev) in clip.audio_events.iter().enumerate() {
            let key = (clip.id.clone(), idx);
            match &ev.source {
                AudioSource::Synth { duration_sec, .. } => {
                    probed.insert(
                        key,
                        ProbedAudio {
                            duration_sec: *duration_sec,
                            wav_path: None,
                        },
                    );
                }
                AudioSource::Tone(spec) => {
                    probed.insert(
                        key,
                        ProbedAudio {
                            duration_sec: spec.duration_sec,
                            wav_path: None,
                        },
                    );
                }
                AudioSource::Music(score) => {
                    probed.insert(
                        key,
                        ProbedAudio {
                            duration_sec: score.total_duration_sec(),
                            wav_path: None,
                        },
                    );
                }
                AudioSource::Bgm { loop_to_sec, .. } => {
                    probed.insert(
                        key,
                        ProbedAudio {
                            duration_sec: loop_to_sec.unwrap_or(8.0),
                            wav_path: None,
                        },
                    );
                }
                AudioSource::File {
                    path,
                    trim_start_sec,
                    max_duration_sec,
                    optional_stream,
                } => {
                    let abs = if path.is_absolute() {
                        path.clone()
                    } else {
                        base_dir.join(path)
                    };
                    match ensure_wav_48k(
                        &abs,
                        &file_cache,
                        sr,
                        *trim_start_sec,
                        *max_duration_sec,
                        *optional_stream,
                    )? {
                        Some((wav_path, cached)) => {
                            let dur = probe_wav_duration(&wav_path)?;
                            probed.insert(
                                key,
                                ProbedAudio {
                                    duration_sec: dur,
                                    wav_path: Some(wav_path.clone()),
                                },
                            );
                            summaries.push(TtsAssetSummary {
                                clip_id: clip.id.clone(),
                                event_index: idx,
                                provider_used: "file".into(),
                                cached,
                                duration_sec: dur,
                                wav_path: Some(wav_path),
                            });
                        }
                        None => {
                            probed.insert(
                                key,
                                ProbedAudio {
                                    duration_sec: 0.0,
                                    wav_path: None,
                                },
                            );
                        }
                    }
                }
                AudioSource::Tts {
                    text,
                    voice,
                    rate,
                    provider,
                } => {
                    let requested = provider.as_deref().unwrap_or("auto");
                    let (wav_opt, used_provider, cached, dur) = synthesize_tts_cached(
                        text,
                        voice.as_deref(),
                        rate.as_deref(),
                        requested,
                        &tts_cache,
                        sr,
                    )?;
                    // Account for pitch_scale lengthening duration if present
                    let effective_dur = if let Some(ps) = ev.fx.pitch_scale {
                        dur / ps.clamp(0.35, 2.0)
                    } else {
                        dur
                    };
                    let stutter_extra = if ev.fx.stutter_end > 0 {
                        ev.fx.stutter_end as f32 * 0.125
                    } else {
                        0.0
                    };
                    probed.insert(
                        key,
                        ProbedAudio {
                            duration_sec: effective_dur + stutter_extra,
                            wav_path: wav_opt.clone(),
                        },
                    );
                    summaries.push(TtsAssetSummary {
                        clip_id: clip.id.clone(),
                        event_index: idx,
                        provider_used: used_provider,
                        cached,
                        duration_sec: effective_dur + stutter_extra,
                        wav_path: wav_opt,
                    });
                }
            }
        }
    }

    timeline.audio_tracks = tracks;
    Ok((
        probed,
        PreparedAudioReport {
            cache_dir: cache_dir.to_path_buf(),
            assets: summaries,
        },
    ))
}

fn synthesize_tts_cached(
    text: &str,
    voice: Option<&str>,
    rate: Option<&str>,
    requested_provider: &str,
    cache_dir: &Path,
    sample_rate: u32,
) -> Result<(Option<PathBuf>, String, bool, f32)> {
    if requested_provider == "none" || requested_provider == "silent" || text.trim().is_empty() {
        return Ok((None, "silent".into(), true, estimate_speech_duration(text)));
    }

    let hash = compute_tts_hash(text, voice, rate, requested_provider, sample_rate);
    let wav_path = cache_dir.join(format!("{hash}.wav"));
    if wav_path.exists() {
        if let Ok(dur) = probe_wav_duration(&wav_path) {
            return Ok((
                Some(wav_path),
                format!("{requested_provider}(cache)"),
                true,
                dur,
            ));
        }
    }

    let providers_to_try: Vec<&str> = match requested_provider {
        "auto" => vec!["edge-tts", "macos-say", "silent"],
        other => vec![other],
    };

    for prov in providers_to_try {
        match prov {
            "edge-tts" => {
                if try_edge_tts(text, voice, rate, &wav_path, sample_rate).is_ok() {
                    let dur = probe_wav_duration(&wav_path)?;
                    return Ok((Some(wav_path), "edge-tts".into(), false, dur));
                }
            }
            "macos-say" => {
                if try_macos_say(text, voice, rate, &wav_path, sample_rate).is_ok() {
                    let dur = probe_wav_duration(&wav_path)?;
                    return Ok((Some(wav_path), "macos-say".into(), false, dur));
                }
            }
            "silent" => {
                return Ok((None, "silent".into(), false, estimate_speech_duration(text)));
            }
            unknown => {
                bail!("Unsupported TTS provider '{unknown}'. Use auto, edge-tts, macos-say, or silent.");
            }
        }
    }

    Ok((
        None,
        "silent-fallback".into(),
        false,
        estimate_speech_duration(text),
    ))
}

fn try_edge_tts(
    text: &str,
    voice: Option<&str>,
    rate: Option<&str>,
    out_wav: &Path,
    sample_rate: u32,
) -> Result<()> {
    let has_edge = Command::new("edge-tts")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !has_edge {
        bail!("edge-tts not installed on PATH");
    }

    let tmp_mp3 = out_wav.with_extension("mp3");
    let chosen_voice = voice.unwrap_or_else(|| {
        if contains_cjk(text) {
            "zh-CN-YunxiNeural"
        } else {
            "en-US-ChristopherNeural"
        }
    });

    let mut cmd = Command::new("edge-tts");
    cmd.arg("--voice")
        .arg(chosen_voice)
        .arg("--text")
        .arg(text)
        .arg("--write-media")
        .arg(&tmp_mp3);
    if let Some(r) = rate {
        cmd.arg(format!("--rate={r}"));
    }

    let status = cmd.status().context("Failed executing edge-tts")?;
    if !status.success() || !tmp_mp3.exists() {
        let _ = std::fs::remove_file(&tmp_mp3);
        bail!("edge-tts exited with non-zero status");
    }

    let conv = convert_to_wav_ffmpeg(&tmp_mp3, out_wav, sample_rate);
    let _ = std::fs::remove_file(&tmp_mp3);
    conv
}

fn try_macos_say(
    text: &str,
    voice: Option<&str>,
    rate: Option<&str>,
    out_wav: &Path,
    sample_rate: u32,
) -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("macos-say only available on macOS");
    }

    let tmp_aiff = out_wav.with_extension("aiff");
    let mut cmd = Command::new("say");

    // Only forward voice if it doesn't look like an Azure Neural voice id
    let mac_voice = match voice {
        Some(v) if !v.contains("Neural") => Some(v),
        _ => {
            if contains_cjk(text) {
                Some("Tingting")
            } else {
                None
            }
        }
    };
    if let Some(v) = mac_voice {
        cmd.arg("-v").arg(v);
    }

    // Parse optional rate percentage like "-10%" or "+15%" -> WPM around 165
    let wpm: u32 = match rate {
        Some(r) => {
            let trimmed = r.trim().trim_end_matches('%');
            let pct: f32 = trimmed.parse().unwrap_or(0.0);
            (168.0 * (1.0 + pct / 100.0)).clamp(90.0, 280.0).round() as u32
        }
        None => 165,
    };
    cmd.arg("-r").arg(wpm.to_string());
    cmd.arg("-o").arg(&tmp_aiff).arg(text);

    let status = cmd.status().context("Failed executing macOS say")?;
    if !status.success() || !tmp_aiff.exists() {
        // Fallback without -v in case Tingting voice isn't installed
        let _ = std::fs::remove_file(&tmp_aiff);
        let fallback_status = Command::new("say")
            .arg("-r")
            .arg(wpm.to_string())
            .arg("-o")
            .arg(&tmp_aiff)
            .arg(text)
            .status()?;
        if !fallback_status.success() || !tmp_aiff.exists() {
            bail!("macOS say failed");
        }
    }

    let conv = convert_to_wav_ffmpeg(&tmp_aiff, out_wav, sample_rate);
    let _ = std::fs::remove_file(&tmp_aiff);
    conv
}

fn ensure_wav_48k(
    src: &Path,
    cache_dir: &Path,
    sample_rate: u32,
    trim_start_sec: f32,
    max_duration_sec: Option<f32>,
    optional_stream: bool,
) -> Result<Option<(PathBuf, bool)>> {
    if !src.exists() {
        bail!("Audio/video file not found: {}", src.display());
    }
    let meta = std::fs::metadata(src)?;
    let mut hasher = Sha256::new();
    hasher.update(src.canonicalize()?.to_string_lossy().as_bytes());
    if let Ok(time) = meta.modified()?.duration_since(std::time::UNIX_EPOCH) {
        hasher.update(time.as_nanos().to_le_bytes());
    }
    hasher.update(meta.len().to_le_bytes());
    hasher.update(sample_rate.to_le_bytes());
    hasher.update(trim_start_sec.to_le_bytes());
    hasher.update(max_duration_sec.unwrap_or(-1.0).to_le_bytes());
    let key = format!("{:x}", hasher.finalize());
    let out_wav = cache_dir.join(format!("{key}.wav"));
    if out_wav.exists() {
        return Ok(Some((out_wav, true)));
    }
    match convert_to_wav_ffmpeg_trimmed(
        src,
        &out_wav,
        sample_rate,
        trim_start_sec,
        max_duration_sec,
    ) {
        Ok(()) => Ok(Some((out_wav, false))),
        Err(_) if optional_stream => {
            let _ = std::fs::remove_file(&out_wav);
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

fn convert_to_wav_ffmpeg(input: &Path, output: &Path, sample_rate: u32) -> Result<()> {
    convert_to_wav_ffmpeg_trimmed(input, output, sample_rate, 0.0, None)
}

fn convert_to_wav_ffmpeg_trimmed(
    input: &Path,
    output: &Path,
    sample_rate: u32,
    trim_start_sec: f32,
    max_duration_sec: Option<f32>,
) -> Result<()> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-y", "-loglevel", "error"]);
    if trim_start_sec > 0.001 {
        cmd.arg("-ss").arg(format!("{:.3}", trim_start_sec));
    }
    cmd.arg("-i").arg(input).arg("-vn");
    if let Some(dur) = max_duration_sec {
        if dur > 0.05 {
            cmd.arg("-t").arg(format!("{:.3}", dur));
        }
    }
    let status = cmd
        .args([
            "-ar",
            &sample_rate.to_string(),
            "-ac",
            "2",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(output)
        .status()
        .context("Failed executing ffmpeg for audio normalization")?;
    if !status.success() {
        bail!("ffmpeg audio conversion failed for {}", input.display());
    }
    Ok(())
}

pub fn probe_wav_duration(wav_path: &Path) -> Result<f32> {
    let reader = WavReader::open(wav_path)
        .with_context(|| format!("Failed opening WAV {}", wav_path.display()))?;
    let spec = reader.spec();
    let total_samples = reader.duration();
    Ok(total_samples as f32 / spec.sample_rate.max(1) as f32)
}

pub fn read_wav_stereo_f32(wav_path: &Path) -> Result<Vec<f32>> {
    let mut reader = WavReader::open(wav_path)
        .with_context(|| format!("Failed opening WAV {}", wav_path.display()))?;
    let spec = reader.spec();
    let channels = spec.channels as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let max_val = ((1i64 << (spec.bits_per_sample - 1)) as f32).max(1.0);
            reader
                .samples::<i32>()
                .map(|s| s.unwrap_or(0) as f32 / max_val)
                .collect()
        }
        hound::SampleFormat::Float => reader.samples::<f32>().map(|s| s.unwrap_or(0.0)).collect(),
    };

    if channels == 2 {
        Ok(raw)
    } else if channels == 1 {
        let mut stereo = Vec::with_capacity(raw.len() * 2);
        for s in raw {
            stereo.push(s);
            stereo.push(s);
        }
        Ok(stereo)
    } else {
        let frames = raw.len() / channels.max(1);
        let mut stereo = Vec::with_capacity(frames * 2);
        for f in 0..frames {
            stereo.push(raw[f * channels]);
            stereo.push(raw[f * channels + 1]);
        }
        Ok(stereo)
    }
}

fn compute_tts_hash(
    text: &str,
    voice: Option<&str>,
    rate: Option<&str>,
    provider: &str,
    sample_rate: u32,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hasher.update(b"|");
    hasher.update(voice.unwrap_or("").as_bytes());
    hasher.update(b"|");
    hasher.update(rate.unwrap_or("").as_bytes());
    hasher.update(b"|");
    hasher.update(provider.as_bytes());
    hasher.update(b"|");
    hasher.update(sample_rate.to_le_bytes());
    format!("{:x}", hasher.finalize())
}

fn contains_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3040}'..='\u{30FF}').contains(&c))
}

fn estimate_speech_duration(text: &str) -> f32 {
    let cjk = text
        .chars()
        .filter(|c| ('\u{4E00}'..='\u{9FFF}').contains(c))
        .count() as f32;
    let non_cjk = text.chars().filter(|c| !c.is_whitespace()).count() as f32 - cjk;
    (cjk / 4.2 + non_cjk / 13.5).max(1.0)
}
