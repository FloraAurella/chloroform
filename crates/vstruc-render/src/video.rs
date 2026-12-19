use anyhow::{bail, Context, Result};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use vstruc_core::ImageFit;

/// Pre-decoded, aspect-preserved RGBA video frame sequence for lock-free parallel Rayon compositing.
#[derive(Debug, Clone)]
pub struct LoadedVideo {
    pub width: u32,
    pub height: u32,
    pub frames: Arc<Vec<Vec<u8>>>,
    pub loop_video: bool,
}

impl LoadedVideo {
    /// Returns the raw RGBA slice for a given clip-local frame index (zero-allocation O(1)).
    #[inline]
    pub fn frame_at(&self, local_frame: u32) -> &[u8] {
        let len = self.frames.len();
        debug_assert!(len > 0);
        let idx = if self.loop_video {
            (local_frame as usize) % len
        } else {
            (local_frame as usize).min(len - 1)
        };
        &self.frames[idx]
    }
}

/// Probes native video width & height using `ffprobe`.
fn probe_video_dimensions(path: &Path) -> Result<(u32, u32)> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
        ])
        .arg(path)
        .output()
        .with_context(|| format!("Failed executing ffprobe on {}", path.display()))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("ffprobe failed on {}: {}", path.display(), err.trim());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.contains('x')).unwrap_or("").trim();
    let (w_str, h_str) = line.split_once('x').with_context(|| {
        format!(
            "Unexpected ffprobe output '{}' for {}",
            line,
            path.display()
        )
    })?;
    let w: u32 = w_str.trim().parse().unwrap_or(640).max(16);
    let h: u32 = h_str.trim().parse().unwrap_or(480).max(16);
    Ok((w, h))
}

/// Decodes the exact required frame window from an external video file into pre-scaled RGBA frames
/// via a single fast FFmpeg pipe pass.
#[allow(clippy::too_many_arguments)]
pub fn load_video_frames(
    path: &Path,
    target_w: u32,
    target_h: u32,
    canvas_w: u32,
    canvas_h: u32,
    fit: ImageFit,
    fps: u32,
    clip_duration_sec: f32,
    trim_start_sec: f32,
    speed: f32,
    loop_video: bool,
) -> Result<LoadedVideo> {
    if !path.exists() {
        bail!("External video file not found: {}", path.display());
    }

    let (src_w, src_h) = probe_video_dimensions(path)?;

    // Compute crisp decode size preserving native aspect ratio (with 1.15x headroom for Ken Burns zoom)
    let want_w = ((target_w as f32 * 1.15).ceil() as u32).clamp(32, canvas_w.max(64));
    let want_h = ((target_h as f32 * 1.15).ceil() as u32).clamp(32, canvas_h.max(64));
    let scale = match fit {
        ImageFit::Cover => (want_w as f32 / src_w as f32).max(want_h as f32 / src_h as f32),
        ImageFit::Contain => (want_w as f32 / src_w as f32).min(want_h as f32 / src_h as f32),
    }
    .min(1.0); // never wastefully upscale beyond native source resolution

    let mut dec_w = ((src_w as f32 * scale).round() as u32).max(16);
    let mut dec_h = ((src_h as f32 * scale).round() as u32).max(16);
    // Keep dimensions even for clean FFmpeg swscale conversion
    if dec_w % 2 != 0 {
        dec_w += 1;
    }
    if dec_h % 2 != 0 {
        dec_h += 1;
    }

    let clamped_speed = speed.clamp(0.1, 8.0);
    let needed_sec = (clip_duration_sec + 0.12).max(0.2);
    let max_frames = ((clip_duration_sec * fps as f32).ceil() as usize + 2).max(1);

    let vf = format!(
        "setpts=PTS/{:.4},fps={},scale={}:{}:flags=bilinear",
        clamped_speed,
        fps.max(1),
        dec_w,
        dec_h
    );

    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-loglevel", "error"]);
    if trim_start_sec > 0.001 {
        cmd.arg("-ss").arg(format!("{:.3}", trim_start_sec));
    }
    cmd.arg("-i")
        .arg(path)
        .arg("-t")
        .arg(format!("{:.3}", needed_sec))
        .arg("-vf")
        .arg(&vf)
        .args([
            "-an", "-sn", "-dn", "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .with_context(|| format!("Failed spawning ffmpeg to decode {}", path.display()))?;

    let frame_bytes = (dec_w as usize) * (dec_h as usize) * 4;
    let mut frames: Vec<Vec<u8>> = Vec::with_capacity(max_frames.min(300));
    let mut stdout = child
        .stdout
        .take()
        .context("Failed capturing ffmpeg stdout pipe")?;

    while frames.len() < max_frames {
        let mut buf = vec![0u8; frame_bytes];
        let mut read_total = 0usize;
        while read_total < frame_bytes {
            match stdout.read(&mut buf[read_total..]) {
                Ok(0) => break,
                Ok(n) => read_total += n,
                Err(e) => return Err(e).context("Error reading decoded video frames from ffmpeg"),
            }
        }
        if read_total == frame_bytes {
            frames.push(buf);
        } else {
            break;
        }
    }

    // Drop stdout before waiting so ffmpeg closes cleanly if we hit max_frames early
    drop(stdout);
    let output = child.wait_with_output()?;
    if frames.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!(
            "Decoded 0 frames from video {}: {}",
            path.display(),
            stderr.trim()
        );
    }

    Ok(LoadedVideo {
        width: dec_w,
        height: dec_h,
        frames: Arc::new(frames),
        loop_video,
    })
}
