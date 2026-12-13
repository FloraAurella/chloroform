use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectReport {
    pub video_path: PathBuf,
    pub preview_image: PathBuf,
    pub file_size_bytes: u64,
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
    pub video_codec: String,
    pub audio_codec: Option<String>,
    pub grid: String,
    pub sample_timestamps_sec: Vec<f64>,
}

/// Probes an MP4 via ffprobe and builds a visual QA contact-sheet grid via ffmpeg.
pub fn inspect_video(
    video_path: &Path,
    preview_out: &Path,
    cols: u32,
    rows: u32,
) -> Result<InspectReport> {
    if !video_path.exists() {
        bail!("Video file not found: {}", video_path.display());
    }
    if let Some(parent) = preview_out.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(video_path)
        .output()
        .context("Failed executing ffprobe")?;

    if !probe.status.success() {
        bail!("ffprobe failed on {}", video_path.display());
    }

    let parsed: serde_json::Value = serde_json::from_slice(&probe.stdout)?;
    let duration_sec: f64 = parsed["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0);
    let file_size_bytes = std::fs::metadata(video_path)?.len();

    let mut width = 0u32;
    let mut height = 0u32;
    let mut video_codec = "unknown".to_string();
    let mut audio_codec = None;

    if let Some(streams) = parsed["streams"].as_array() {
        for st in streams {
            match st["codec_type"].as_str() {
                Some("video") => {
                    width = st["width"].as_u64().unwrap_or(0) as u32;
                    height = st["height"].as_u64().unwrap_or(0) as u32;
                    video_codec = st["codec_name"].as_str().unwrap_or("unknown").to_string();
                }
                Some("audio") => {
                    audio_codec = st["codec_name"].as_str().map(|s| s.to_string());
                }
                _ => {}
            }
        }
    }

    let total_tiles = (cols * rows).max(1);
    let sample_fps = (total_tiles as f64 / duration_sec.max(0.2)).max(0.05);
    let sample_timestamps_sec: Vec<f64> = (0..total_tiles)
        .map(|i| ((i as f64 + 0.5) / total_tiles as f64 * duration_sec * 100.0).round() / 100.0)
        .collect();

    let filter = format!(
        "fps={sample_fps:.6},scale=360:-2:flags=lanczos,tile={cols}x{rows}:padding=6:margin=8:color=0x141414"
    );

    let status = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(video_path)
        .args(["-frames:v", "1", "-vf", &filter])
        .arg(preview_out)
        .status()
        .context("Failed executing ffmpeg for contact sheet generation")?;

    if !status.success() {
        bail!("ffmpeg contact sheet generation failed");
    }

    Ok(InspectReport {
        video_path: video_path.to_path_buf(),
        preview_image: preview_out.to_path_buf(),
        file_size_bytes,
        duration_sec,
        width,
        height,
        video_codec,
        audio_codec,
        grid: format!("{cols}x{rows}"),
        sample_timestamps_sec,
    })
}
