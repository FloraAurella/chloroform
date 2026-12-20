use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Command, ExitCode, ExitStatus, Stdio},
};
use vstruc_render::RenderStats;

#[derive(Serialize, Clone, Copy)]
pub struct Expected {
    width: u32,
    height: u32,
    fps: u32,
    frames: u32,
    duration_sec: f64,
    audio_required: bool,
}
impl From<&RenderStats> for Expected {
    fn from(s: &RenderStats) -> Self {
        Self {
            width: s.width,
            height: s.height,
            fps: s.fps,
            frames: s.total_frames,
            duration_sec: s.total_frames as f64 / s.fps as f64,
            audio_required: true,
        }
    }
}
#[derive(Default, Serialize)]
struct Measured {
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    frames: Option<u64>,
    video_duration_sec: Option<f64>,
    has_audio: Option<bool>,
    audio_duration_sec: Option<f64>,
    sample_rate: Option<u32>,
    channels: Option<usize>,
    decoded_audio_sec: Option<f64>,
    peak_linear: Option<f32>,
}
#[derive(Serialize, PartialEq, Eq, Debug, Clone, Copy, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Status {
    Pass,
    Review,
    Fail,
    Incomplete,
}
impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "通过",
            Self::Review => "需复核",
            Self::Fail => "不通过",
            Self::Incomplete => "未完成",
        }
    }
    fn code(self) -> u8 {
        match self {
            Self::Pass | Self::Review => 0,
            Self::Fail => 1,
            Self::Incomplete => 2,
        }
    }
}
#[derive(Serialize)]
struct Issue {
    #[serde(skip_serializing_if = "Option::is_none")]
    evidence_sec: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layer: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bounds: Option<[f32; 4]>,
    code: &'static str,
    severity: Status,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    message: String,
    suggestion: &'static str,
}
#[derive(Serialize)]
pub struct Report {
    version: u8,
    video_path: String,
    status: Status,
    measured: Measured,
    expected: Option<Expected>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    shots: Vec<Shot>,
    issues: Vec<Issue>,
}
fn clock(t: f64) -> String {
    let ms = (t * 1000.).round() as u64;
    format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}
impl Report {
    pub fn exit(&self) -> ExitCode {
        ExitCode::from(self.status.code())
    }
    pub fn print(&self) {
        println!("验片{}｜{}", self.status.label(), self.video_path);
        let m = &self.measured;
        if let (Some(w), Some(h), Some(n)) = (m.width, m.height, m.frames) {
            println!(
                "{w}×{h}，{n} 帧，帧率 {}，视频时长 {}",
                m.fps.map_or("未知".into(), |f| format!("{f:.3} fps")),
                m.video_duration_sec
                    .map_or("未知".into(), |d| format!("{d:.3} 秒"))
            );
        }
        for s in &self.shots {
            println!(
                "镜头 {} {}–{} [{}..{})",
                s.id,
                clock(s.start_sec),
                clock(s.end_sec),
                s.start_frame,
                s.end_frame
            );
        }
        for i in &self.issues {
            let range = i.start_sec.zip(i.end_sec).map_or(String::new(), |(s, e)| {
                format!("{}–{} ", clock(s), clock(e))
            });
            println!(
                "{}｜{range}{}，{} [{}]",
                i.severity.label(),
                i.message,
                i.suggestion,
                i.code
            );
        }
    }
    fn issue(
        &mut self,
        severity: Status,
        code: &'static str,
        range: Option<(f64, f64)>,
        message: impl Into<String>,
        suggestion: &'static str,
    ) {
        self.status = self.status.max(severity);
        let (start_sec, end_sec) = range.unzip();
        self.issues.push(Issue {
            images: vec![],
            evidence_sec: None,
            shot: None,
            layer: None,
            bounds: None,
            code,
            severity,
            start_sec,
            end_sec,
            message: message.into(),
            suggestion,
        });
    }
    fn media_error(&mut self, code: &'static str, message: impl Into<String>) {
        self.issue(Status::Fail, code, None, message, "请检查源文件或重新导出")
    }
    fn tool_error(&mut self, tool: &str, status: ExitStatus, detail: &str) -> Result<()> {
        let reason = detail.to_ascii_lowercase();
        let damaged = [
            "invalid data",
            "moov atom not found",
            "partial file",
            "corrupt",
            "decoding",
            "error while decoding",
            "invalid nal",
            "invalid packet",
            "end of file",
            "error reading header",
            "could not find codec parameters",
            "error submitting packet",
            "error during demuxing",
            "error splitting",
        ]
        .iter()
        .any(|key| reason.contains(key));
        let diagnostic = format!("{tool} ({status}): {}", detail.trim());
        ensure!(status.code().is_some() && damaged, "{diagnostic}");
        self.media_error(
            if tool == "ffprobe" {
                "invalid_media"
            } else {
                "decode_error"
            },
            format!("媒体损坏或解码失败：{diagnostic}"),
        );
        Ok(())
    }
}
pub fn check(video: &Path, expected: Option<Expected>) -> Report {
    let mut report = Report {
        version: 1,
        video_path: video.display().to_string(),
        status: Status::Pass,
        expected,
        measured: Measured::default(),
        shots: vec![],
        issues: vec![],
    };
    if let Err(err) = inspect(video, &mut report) {
        report.issue(
            Status::Incomplete,
            "check_incomplete",
            None,
            format!("检查未完成：{err:#}"),
            "请检查输入权限及 FFprobe、FFmpeg 安装后重试",
        );
    }
    report
}
#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
}
#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    duration: Option<String>,
    channels: Option<usize>,
    sample_rate: Option<String>,
    disposition: Option<Disposition>,
}
#[derive(Deserialize)]
struct Disposition {
    attached_pic: u8,
}
fn duration(s: &Stream) -> Option<f64> {
    s.duration
        .as_ref()?
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v > 0.)
}
fn rate(raw: &str) -> Option<f64> {
    let (n, d) = raw.split_once('/')?;
    let f = n.parse::<f64>().ok()? / d.parse::<f64>().ok()?;
    (f.is_finite() && f > 0.).then_some(f)
}
fn inspect(video: &Path, r: &mut Report) -> Result<()> {
    let path = video.canonicalize().context("无法访问输入文件")?;
    ensure!(path.is_file(), "输入不是普通文件");
    let file = File::open(&path).context("无法读取输入文件")?;
    if file.metadata()?.len() == 0 {
        r.media_error("invalid_media", "文件为空");
        return Ok(());
    }
    let probe=Command::new("ffprobe").args(["-v","error","-of","json","-show_entries","stream=codec_type,width,height,avg_frame_rate,r_frame_rate,duration,sample_rate,channels:stream_disposition=attached_pic"]).arg(&path).output().context("无法运行 ffprobe")?;
    if !probe.status.success() || !probe.stderr.is_empty() {
        return r.tool_error(
            "ffprobe",
            probe.status,
            &String::from_utf8_lossy(&probe.stderr),
        );
    }
    let data: Probe = serde_json::from_slice(&probe.stdout).context("ffprobe 返回异常")?;
    let Some(v) = data.streams.iter().find(|s| {
        s.codec_type.as_deref() == Some("video")
            && !s.disposition.as_ref().is_some_and(|d| d.attached_pic != 0)
    }) else {
        r.media_error("missing_video", "未找到视频流");
        return Ok(());
    };
    let a = data
        .streams
        .iter()
        .find(|s| s.codec_type.as_deref() == Some("audio"));
    let m = &mut r.measured;
    m.width = v.width;
    m.height = v.height;
    m.fps = v
        .avg_frame_rate
        .as_deref()
        .and_then(rate)
        .or_else(|| v.r_frame_rate.as_deref().and_then(rate));
    m.video_duration_sec = duration(v);
    m.has_audio = Some(a.is_some());
    m.audio_duration_sec = a.and_then(duration);
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-xerror",
        "-nostats",
        "-progress",
        "pipe:2",
        "-i",
    ])
    .arg(path)
    .args([
        "-map",
        "0:V:0",
        "-fps_mode",
        "passthrough",
        "-f",
        "null",
        "-",
    ]);
    let mut audio = None;
    if let Some(a) = a {
        let sr = a
            .sample_rate
            .as_ref()
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|s| *s > 0)
            .context("音频采样率未知")?;
        let channels = a
            .channels
            .filter(|n| (1..=512).contains(n))
            .context("音频声道数未知")?;
        m.sample_rate = Some(sr);
        m.channels = Some(channels);
        audio = Some(Audio::new(sr, channels));
        cmd.args(["-map", "0:a:0", "-f", "f32le", "pipe:1"]);
    }
    // Drain progress/errors concurrently so neither pipe can block the decoder.
    let mut child = cmd
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("无法运行 ffmpeg")?;
    let stderr = child.stderr.take().unwrap();
    let progress = std::thread::spawn(move || read_progress(stderr));
    let stdout = child.stdout.take().unwrap();
    let pcm = audio.as_mut().map(|a| a.read(stdout)).transpose();
    if pcm.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let (frames, detail, finished) = progress
        .join()
        .map_err(|_| anyhow::anyhow!("无法读取解码进度"))??;
    if !status.success() {
        return r.tool_error("ffmpeg", status, &detail);
    }
    pcm?;
    ensure!(finished, "ffmpeg 未报告解码完成");
    m.frames = Some(frames.context("缺少解码帧数")?);
    if !detail.is_empty() {
        return r.tool_error("ffmpeg", status, &detail);
    }
    if let Some(audio) = audio {
        audio.finish(r);
    }
    compare(r);
    Ok(())
}
fn read_progress(input: impl Read) -> Result<(Option<u64>, String, bool)> {
    let mut frames = None;
    let mut detail = String::new();
    let mut finished = false;
    for line in BufReader::new(input).lines() {
        let line = line?;
        if let Some(value) = line.strip_prefix("frame=") {
            frames = value.trim().parse().ok();
        } else if line == "progress=end" {
            finished = true;
        } else if !line
            .split_once('=')
            .is_some_and(|(key, _)| key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
            && detail.len() < 4096
        {
            detail.push_str(&line);
            detail.push('\n');
        }
    }
    Ok((frames, detail, finished))
}
fn compare(r: &mut Report) {
    let Measured {
        width,
        height,
        fps,
        frames,
        video_duration_sec,
        has_audio,
        audio_duration_sec,
        decoded_audio_sec,
        sample_rate,
        ..
    } = r.measured;
    if frames.unwrap_or(0) == 0 || width.unwrap_or(0) == 0 || height.unwrap_or(0) == 0 {
        r.media_error("no_video_frames", "无有效视频帧");
        return;
    }
    let video = video_duration_sec.or_else(|| Some(frames? as f64 / fps?));
    let interval = fps.map_or(0., |f| 1. / f);
    if let Some(e) = r.expected {
        if width != Some(e.width) || height != Some(e.height) {
            r.media_error(
                "resolution_mismatch",
                format!("分辨率不符，预期 {}×{}", e.width, e.height),
            );
        }
        if frames != Some(e.frames.into()) {
            r.media_error(
                "frame_count_mismatch",
                format!("帧数不符，预期 {} 帧", e.frames),
            );
        }
        if fps.is_none_or(|f| (f - e.fps as f64).abs() > 0.01) {
            r.media_error("fps_mismatch", format!("帧率不符，预期 {} fps", e.fps));
        }
        if video.is_some_and(|v| (v - e.duration_sec).abs() > 1. / e.fps as f64 + 0.001) {
            r.media_error(
                "duration_mismatch",
                format!("视频时长不符，预期 {:.3} 秒", e.duration_sec),
            );
        }
    }
    if has_audio == Some(false) {
        r.issue(
            if r.expected.is_some_and(|e| e.audio_required) {
                Status::Fail
            } else {
                Status::Review
            },
            "missing_audio",
            video.map(|v| (0., v)),
            "未找到音轨",
            "请确认是否需要声音并检查混音输出",
        );
        return;
    }
    let tolerance = interval + 2048. / sample_rate.unwrap_or(48000) as f64 + 0.001;
    if let (Some(v), Some(a)) = (video, audio_duration_sec.or(decoded_audio_sec)) {
        if (v - a).abs() > tolerance {
            r.issue(
                Status::Fail,
                "av_duration_mismatch",
                Some((a.min(v), a.max(v))),
                format!("视频 {v:.3} 秒，音频 {a:.3} 秒"),
                "请核对音画时长和导出范围",
            );
        }
    }
    if let (Some(a), Some(d)) = (audio_duration_sec, decoded_audio_sec) {
        if (a - d).abs() > tolerance {
            r.media_error(
                "audio_decode_duration",
                format!("音轨标称 {a:.3} 秒，解码 {d:.3} 秒"),
            );
        }
    }
}

// Keep channel runs separate: interleaved stereo peaks are not consecutive samples.
struct Audio {
    rate: u32,
    frames: u64,
    peak: f32,
    quiet: u64,
    runs: Vec<u64>,
    gaps: Vec<(u64, u64)>,
    longest_clip: Option<(usize, u64, u64)>,
}
impl Audio {
    fn new(rate: u32, channels: usize) -> Self {
        Self {
            rate,
            frames: 0,
            peak: 0.,
            quiet: 0,
            runs: vec![0; channels],
            gaps: vec![],
            longest_clip: None,
        }
    }
    fn read(&mut self, mut input: impl Read) -> Result<()> {
        let stride = self.runs.len() * 4;
        let mut buf = [0u8; 65536];
        let mut pending = 0;
        loop {
            let n = input.read(&mut buf[pending..])?;
            if n == 0 {
                ensure!(pending == 0, "PCM 尾帧不完整");
                return Ok(());
            }
            let end = pending + n;
            for frame in buf[..end].chunks_exact(stride) {
                let mut peak = 0f32;
                for (ch, s) in frame.chunks_exact(4).enumerate() {
                    let value = f32::from_le_bytes(s.try_into().unwrap()).abs();
                    ensure!(value.is_finite(), "PCM 样本异常");
                    peak = peak.max(value);
                    let run = &mut self.runs[ch];
                    if value >= 0.999 {
                        *run += 1;
                    } else {
                        *run = 0;
                    }
                    if *run >= 3 && self.longest_clip.is_none_or(|(_, _, len)| *run > len) {
                        self.longest_clip = Some((ch, self.frames + 1 - *run, *run));
                    }
                }
                self.peak = self.peak.max(peak);
                if peak < 0.001 {
                    self.quiet += 1;
                } else {
                    self.end_gap();
                }
                self.frames += 1;
            }
            pending = end % stride;
            buf.copy_within(end - pending..end, 0);
        }
    }
    fn end_gap(&mut self) {
        if self.quiet >= 5 * u64::from(self.rate) {
            self.gaps.push((self.frames - self.quiet, self.frames));
        }
        self.quiet = 0;
    }
    fn finish(mut self, r: &mut Report) {
        let rate = self.rate as f64;
        let sec = |n: u64| n as f64 / rate;
        let duration = sec(self.frames);
        r.measured.decoded_audio_sec = Some(duration);
        r.measured.peak_linear = Some(self.peak);
        if self.frames == 0 {
            r.media_error("empty_audio", "音轨无有效样本");
            return;
        }
        if self.quiet == self.frames {
            r.issue(
                Status::Review,
                "silent_audio",
                Some((0., duration)),
                format!("整轨无声 {duration:.3} 秒，峰值 {:.6}", self.peak),
                "请确认是否为刻意留白",
            );
        } else {
            self.end_gap();
            for (s, e) in self.gaps {
                r.issue(
                    Status::Review,
                    "long_silence",
                    Some((sec(s), sec(e))),
                    format!("连续静音 {:.3} 秒", sec(e - s)),
                    "请确认是否为刻意留白",
                );
            }
        }
        if let Some((ch, s, n)) = self.longest_clip {
            r.issue(
                Status::Review,
                "possible_clipping",
                Some((sec(s), sec(s + n))),
                format!(
                    "声道 {} 疑似削波，连续 {n} 个近满幅样本，整轨峰值 {:.4}",
                    ch + 1,
                    self.peak
                ),
                "请试听并检查混音增益",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Report {
        Report {
            version: 1,
            video_path: String::new(),
            status: Status::Pass,
            measured: Measured {
                width: Some(640),
                height: Some(360),
                fps: Some(24.),
                frames: Some(24),
                has_audio: Some(true),
                ..Default::default()
            },
            expected: None,
            shots: vec![],
            issues: vec![],
        }
    }
    fn analyze(samples: &[f32], channels: usize) -> Report {
        let mut r = report();
        let mut a = Audio::new(2, channels);
        let bytes: Vec<_> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
        a.read(bytes.as_slice()).unwrap();
        a.finish(&mut r);
        r
    }
    #[test]
    fn silence() {
        assert_eq!(analyze(&[0.], 1).issues[0].code, "silent_audio");
        let mut s = [0.; 11];
        s[0] = 0.001;
        assert_eq!(analyze(&s[..10], 1).status, Status::Pass);
        let r = analyze(&s, 1);
        assert_eq!(r.issues[0].start_sec, Some(0.5));
        assert_eq!(r.issues[0].end_sec, Some(5.5));
    }
    #[test]
    fn clipping() {
        assert_eq!(analyze(&[1., 1., 1., 0.], 2).status, Status::Pass);
        assert_eq!(analyze(&[1., 0., 1.], 1).status, Status::Pass);
        assert_eq!(
            analyze(&[-0.999, 0., -1., 0., -1., 0.], 2).issues[0].code,
            "possible_clipping"
        );
    }
    #[test]
    fn duration_and_padding() {
        let mut r = report();
        r.measured.frames = Some(1);
        r.measured.decoded_audio_sec = Some(1. / 24. + 2048. / 48000.);
        compare(&mut r);
        assert_eq!(r.status, Status::Pass);
        r.measured.decoded_audio_sec = Some(0.2);
        compare(&mut r);
        assert_eq!(r.status, Status::Fail);
    }
    #[test]
    fn unknown_duration() {
        let mut r = report();
        r.measured.fps = None;
        r.measured.decoded_audio_sec = Some(4.);
        compare(&mut r);
        assert_eq!(r.status, Status::Pass);
        assert_eq!(rate("0/0"), None);
    }
    #[test]
    fn audio_intent() {
        let mut r = report();
        r.measured.has_audio = Some(false);
        compare(&mut r);
        assert_eq!(r.status, Status::Review);
        r.expected = Some(Expected {
            width: 640,
            height: 360,
            fps: 24,
            frames: 24,
            duration_sec: 1.,
            audio_required: true,
        });
        compare(&mut r);
        assert_eq!(r.status, Status::Fail);
    }
    #[test]
    fn render_mismatches() {
        let mut r = report();
        r.expected = Some(Expected {
            width: 320,
            height: 180,
            fps: 30,
            frames: 60,
            duration_sec: 2.,
            audio_required: true,
        });
        compare(&mut r);
        assert_eq!(r.status, Status::Fail);
        assert_eq!(
            r.issues.iter().map(|i| i.code).collect::<Vec<_>>(),
            [
                "resolution_mismatch",
                "frame_count_mismatch",
                "fps_mismatch",
                "duration_mismatch"
            ]
        );
    }
    #[test]
    fn exits() {
        assert_eq!(
            [
                Status::Pass,
                Status::Review,
                Status::Fail,
                Status::Incomplete
            ]
            .map(Status::code),
            [0, 0, 1, 2]
        );
    }
}

#[derive(Serialize)]
struct Shot {
    id: String,
    start_frame: u32,
    end_frame: u32,
    start_sec: f64,
    end_sec: f64,
}
impl Report {
    pub fn layout(&mut self, r: &vstruc_core::ResolvedTimeline, (lo, hi): (u32, u32)) {
        let sec = |f: u32| f as f64 / r.timeline.spec.fps as f64;
        self.shots = r
            .clips
            .iter()
            .filter(|c| c.end_frame > lo && c.start_frame < hi)
            .map(|c| Shot {
                id: c.clip.id.clone(),
                start_frame: c.start_frame.max(lo) - lo,
                end_frame: c.end_frame.min(hi) - lo,
                start_sec: sec(c.start_frame.max(lo) - lo),
                end_sec: sec(c.end_frame.min(hi) - lo),
            })
            .collect();
        for i in &mut self.issues {
            if let Some(t) = i.start_sec {
                i.shot = self
                    .shots
                    .iter()
                    .find(|s| s.start_sec <= t && t < s.end_sec)
                    .map(|s| s.id.clone());
            }
        }
        for l in vstruc_render::compositor::audit_layout(r, (lo, hi)) {
            let id = &r.clips[l.clip].clip.id;
            let mut add = |code, detail: String, tip| {
                self.issue(
                    Status::Review,
                    code,
                    Some((sec(l.start - lo), sec(l.end - lo))),
                    format!("镜头 {id} 层 {}：{detail}", l.layer),
                    tip,
                );
                let i = self.issues.last_mut().unwrap();
                i.shot = Some(id.clone());
                i.layer = Some(l.layer);
                i.bounds = Some(l.bounds);
                i.evidence_sec = Some(sec(l.evidence_frame - lo));
            };
            if l.overflow {
                add(
                    "text_overflow",
                    "字形超出文本框".into(),
                    "增加文本框宽高或缩小字号",
                );
            }
            if l.clipped {
                add(
                    "text_clipped",
                    "文字被视口裁切".into(),
                    "检查滚动、镜头及裁切区域",
                );
            } else if l.unsafe_edge {
                add(
                    "text_safe_area",
                    "文字进入边缘 5% 区域".into(),
                    "检查是否需要内移",
                );
            }
            if let Some((role, actual, needed)) = l.reading {
                if actual < needed {
                    add(
                        "reading_time",
                        format!("{role:?} 完整可读 {actual:.2}s，建议 {needed:.2}s"),
                        "延长停留或精简文案",
                    );
                }
            }
        }
    }
}

#[derive(clap::Args, Debug)]
pub struct Export {
    /// Write a new directory containing index.html and report.json.
    #[arg(long)]
    pub report_dir: Option<std::path::PathBuf>,
    /// Capture at most twelve issue frames and magnify text regions.
    #[arg(long, requires = "report_dir")]
    screenshots: bool,
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
impl Export {
    pub fn save(&self, r: &mut Report, video: &Path) {
        if let Some(dir) = &self.report_dir {
            if let Err(e) = self.write(r, video, dir) {
                r.issue(
                    Status::Incomplete,
                    "export_error",
                    None,
                    format!("报告写入失败：{e:#}"),
                    "请使用新的可写目录",
                );
            }
        }
    }
    fn write(&self, r: &mut Report, video: &Path, dir: &Path) -> Result<()> {
        use std::fs;
        if let Some(p) = dir.parent() {
            fs::create_dir_all(p)?;
        }
        fs::create_dir(dir)?;
        let mut html = String::from(include_str!("report.html"));
        html += &format!("<h1>{}</h1>", escape(&r.video_path));
        if let (Ok(file), Ok(folder)) = (video.canonicalize(), dir.canonicalize()) {
            let common = folder.ancestors().find(|p| file.starts_with(p));
            if let Some(base) = common {
                let prefix = "../".repeat(folder.strip_prefix(base)?.components().count());
                let path = file
                    .strip_prefix(base)?
                    .to_string_lossy()
                    .replace('\\', "/")
                    .replace('%', "%25")
                    .replace('#', "%23")
                    .replace('?', "%3F");
                html += &format!(
                    r#"<video id="film" controls preload="metadata" src="{prefix}{}"></video>"#,
                    escape(&path)
                );
            }
        }
        let mut errors = 0;
        for (n, i) in r.issues.iter_mut().enumerate() {
            let t = i.start_sec.unwrap_or_default();
            let end = i.end_sec.unwrap_or(t);
            let t = i.evidence_sec.unwrap_or((t + end) * 0.5);
            let shot = escape(i.shot.as_deref().unwrap_or("全片"));
            html += &format!(
                r#"<article data-level="{}" data-shot="{shot}"><h2>{} · {shot} · {}</h2><button data-time="{t:.6}">定位 {}</button><p>{} · {}</p>"#,
                i.severity.label(),
                i.severity.label(),
                i.code,
                clock(t),
                escape(&i.message),
                escape(i.suggestion)
            );
            if !self.screenshots || n >= 12 || r.measured.frames.unwrap_or_default() == 0 {
                html.push_str("</article>");
                continue;
            }
            let step = 1. / r.measured.fps.unwrap_or(25.).max(1.);
            let last = (r.measured.video_duration_sec.unwrap_or(end) - step).max(0.);
            let mut filters = vec![];
            for (kind, time) in [("before", t - step), ("frame", t), ("after", t + step)] {
                if kind == "frame" || (0.0..=last).contains(&time) {
                    filters.push((kind, time, "scale='min(960,iw)':-2".to_string()));
                }
            }
            if let Some([a, b, c, d]) = i.bounds {
                let x = (a - 0.025).clamp(0., 0.94);
                let y = (b - 0.025).clamp(0., 0.94);
                let w = (c + 0.025 - x).clamp(0.05, 1. - x);
                let h = (d + 0.025 - y).clamp(0.05, 1. - y);
                filters.push(("detail", t,format!("crop=iw*{w}:ih*{h}:iw*{x}:ih*{y},scale='min(1200,iw*3)':'min(1000,ih*3)':force_original_aspect_ratio=decrease")));
            }
            for (kind, t, filter) in filters {
                let name = format!("{n:03}-{kind}.png");
                let path = dir.join(&name);
                let ok = Command::new("ffmpeg")
                    .args(["-nostdin", "-v", "error", "-ss", &format!("{t:.6}"), "-i"])
                    .arg(video.canonicalize()?)
                    .args([
                        "-frames:v",
                        "1",
                        "-vf",
                        &filter,
                        "-f",
                        "image2pipe",
                        "-c:v",
                        "png",
                        "-",
                    ])
                    .output();
                match ok {
                    Ok(o) if o.status.success() && o.stdout.starts_with(b"\x89PNG") => {
                        fs::write(path, o.stdout)?;
                        let label = match kind {
                            "before" => "前一帧",
                            "after" => "后一帧",
                            "detail" => "局部放大",
                            _ => "问题帧",
                        };
                        html += &format!(
                            r#"<figure><a href="{name}"><img src="{name}" alt="{label}"></a><figcaption>{label}</figcaption></figure>"#
                        );
                        i.images.push(name);
                    }
                    _ => errors += 1,
                }
            }
            html.push_str("</article>");
        }
        if errors > 0 {
            r.issue(
                Status::Incomplete,
                "capture_error",
                None,
                format!("{errors} 张截图失败"),
                "检查对应时间点的解码能力",
            );
        }
        let json = serde_json::to_string_pretty(r)?;
        html += &format!(
            "<h2>{}</h2><pre>{}</pre></html>",
            r.status.label(),
            escape(&json)
        );
        fs::write(dir.join("report.json"), json)?;
        fs::write(dir.join("index.html"), html)?;
        Ok(())
    }
}
#[test]
fn html_escape() {
    assert_eq!(escape("<x>&"), "&lt;x&gt;&amp;");
}
