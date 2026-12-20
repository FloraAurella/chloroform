use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HwAccelMode {
    #[default]
    Auto,
    VideoToolbox,
    Cpu,
}

pub struct FfmpegPipeEncoder {
    child: Child,
    stdin: Option<ChildStdin>,
    pub encoder_name: String,
}

impl FfmpegPipeEncoder {
    pub fn spawn(
        width: u32,
        height: u32,
        fps: u32,
        audio_wav: Option<&Path>,
        output_mp4: &Path,
        hwaccel: HwAccelMode,
        (lo, hi): (u32, u32),
        total: u32,
    ) -> Result<Self> {
        if let Some(parent) = output_mp4.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let use_vt = match hwaccel {
            HwAccelMode::VideoToolbox => true,
            HwAccelMode::Cpu => false,
            HwAccelMode::Auto => cfg!(target_os = "macos") && has_videotoolbox(),
        };

        let encoder_name = if use_vt {
            "h264_videotoolbox".to_string()
        } else {
            "libx264".to_string()
        };

        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{width}x{height}"),
            "-r",
            &fps.to_string(),
            "-i",
            "pipe:0",
        ]);

        if let Some(wav) = audio_wav {
            if (lo, hi) != (0, total) {
                cmd.args([
                    "-ss",
                    &format!("{:.10}", lo as f64 / fps as f64),
                    "-t",
                    &format!("{:.10}", (hi - lo) as f64 / fps as f64),
                ]);
            }
            cmd.arg("-i").arg(wav);
        }

        if use_vt {
            cmd.args([
                "-c:v",
                "h264_videotoolbox",
                "-b:v",
                "4500k",
                "-maxrate",
                "6500k",
                "-bufsize",
                "9000k",
                "-allow_sw",
                "1",
                "-pix_fmt",
                "yuv420p",
                "-tag:v",
                "avc1",
            ]);
        } else {
            cmd.args([
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p",
            ]);
        }

        if audio_wav.is_some() {
            cmd.args(["-c:a", "aac", "-b:a", "192k", "-shortest"]);
        }

        cmd.args(["-movflags", "+faststart"]).arg(output_mp4);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .context("Failed spawning ffmpeg encoder process (is ffmpeg on PATH?)")?;
        let stdin = child
            .stdin
            .take()
            .context("Failed opening ffmpeg stdin pipe")?;

        Ok(Self {
            child,
            stdin: Some(stdin),
            encoder_name,
        })
    }

    #[inline]
    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<()> {
        if let Some(stdin) = self.stdin.as_mut() {
            stdin
                .write_all(rgba)
                .context("Broken pipe while streaming raw RGBA frame to ffmpeg")?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<()> {
        // Close stdin to signal EOF to ffmpeg
        drop(self.stdin.take());
        let output = self
            .child
            .wait_with_output()
            .context("Failed waiting for ffmpeg encoder")?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            bail!(
                "ffmpeg encoding failed ({}): {}",
                self.encoder_name,
                err.trim()
            );
        }
        Ok(())
    }
}

fn has_videotoolbox() -> bool {
    Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("h264_videotoolbox"))
        .unwrap_or(false)
}
