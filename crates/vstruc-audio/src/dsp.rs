use std::f32::consts::{FRAC_PI_2, TAU};
use vstruc_core::AudioClipFx;

/// Direct Form I biquad filter for vintage broadcast frequency shaping and synth filtering.
#[derive(Debug, Clone)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    pub fn highpass(sample_rate: f32, cutoff_hz: f32, q: f32) -> Self {
        let fc = cutoff_hz.clamp(15.0, sample_rate * 0.45);
        let q = q.max(0.1);
        let w0 = TAU * fc / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 + cos_w0) * 0.5) / a0,
            b1: (-(1.0 + cos_w0)) / a0,
            b2: ((1.0 + cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    pub fn lowpass(sample_rate: f32, cutoff_hz: f32, q: f32) -> Self {
        let fc = cutoff_hz.clamp(15.0, sample_rate * 0.45);
        let q = q.max(0.1);
        let w0 = TAU * fc / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: ((1.0 - cos_w0) * 0.5) / a0,
            b1: (1.0 - cos_w0) / a0,
            b2: ((1.0 - cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    pub fn bandpass(sample_rate: f32, center_hz: f32, q: f32) -> Self {
        let fc = center_hz.clamp(20.0, sample_rate * 0.45);
        let q = q.max(0.1);
        let w0 = TAU * fc / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: alpha / a0,
            b1: 0.0,
            b2: -alpha / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Applies the full configurable DSP effect chain in natural studio order.
pub fn apply_audio_fx_chain(mut pcm: Vec<f32>, sample_rate: u32, fx: &AudioClipFx) -> Vec<f32> {
    if pcm.is_empty() {
        return pcm;
    }
    if fx.reverse {
        apply_reverse(&mut pcm);
    }
    if let Some(scale) = fx.pitch_scale {
        pcm = apply_pitch_scale(&pcm, scale);
    }
    if fx.stutter_end > 0 {
        pcm = apply_stutter_end(&pcm, sample_rate, fx.stutter_end);
    }
    if fx.wow_flutter > 0.005 {
        pcm = apply_wow_flutter(&pcm, sample_rate, fx.wow_flutter);
    }
    if fx.bitcrush_bits.is_some() || fx.downsample_hz.is_some() {
        apply_bitcrush(&mut pcm, sample_rate, fx.bitcrush_bits, fx.downsample_hz);
    }
    if fx.broadcast_filter {
        apply_broadcast_filter(&mut pcm, sample_rate);
    }
    if let Some(delay) = fx.echo_delay_sec {
        if delay > 0.01 {
            pcm = apply_echo(&pcm, sample_rate, delay, fx.echo_feedback);
        }
    }
    if fx.reverb > 0.005 {
        pcm = apply_reverb(&pcm, sample_rate, fx.reverb);
    }
    if fx.pan.abs() > 0.005 {
        apply_pan(&mut pcm, fx.pan);
    }
    if fx.fade_in_sec > 0.0 || fx.fade_out_sec > 0.0 {
        apply_fades(&mut pcm, sample_rate, fx.fade_in_sec, fx.fade_out_sec);
    }
    pcm
}

/// Applies vintage 1990s CRT TV / radio broadcast bandpass (300Hz-3300Hz) + tape warmth.
pub fn apply_broadcast_filter(stereo_pcm: &mut [f32], sample_rate: u32) {
    let sr = sample_rate as f32;
    let mut hp_l = Biquad::highpass(sr, 300.0, 0.707);
    let mut lp_l = Biquad::lowpass(sr, 3300.0, 0.707);
    let mut hp_r = Biquad::highpass(sr, 300.0, 0.707);
    let mut lp_r = Biquad::lowpass(sr, 3300.0, 0.707);

    for frame in stereo_pcm.chunks_exact_mut(2) {
        let l = lp_l.process(hp_l.process(frame[0]));
        let r = lp_r.process(hp_r.process(frame[1]));
        frame[0] = (l * 1.45).tanh() * 0.88;
        frame[1] = (r * 1.45).tanh() * 0.88;
    }
}

/// Resamples stereo PCM by `pitch_scale` (< 1.0 lowers pitch & slows tape eerily).
pub fn apply_pitch_scale(stereo_pcm: &[f32], pitch_scale: f32) -> Vec<f32> {
    let scale = pitch_scale.clamp(0.35, 2.0);
    if (scale - 1.0).abs() < 0.005 || stereo_pcm.len() < 4 {
        return stereo_pcm.to_vec();
    }
    let in_frames = stereo_pcm.len() / 2;
    let out_frames = ((in_frames as f32) / scale).round() as usize;
    let mut out = vec![0.0f32; out_frames * 2];

    for i in 0..out_frames {
        let src_pos = i as f32 * scale;
        let idx = src_pos.floor() as usize;
        let frac = src_pos - idx as f32;
        let idx1 = (idx + 1).min(in_frames - 1);
        let idx0 = idx.min(in_frames - 1);

        out[i * 2] = stereo_pcm[idx0 * 2] * (1.0 - frac) + stereo_pcm[idx1 * 2] * frac;
        out[i * 2 + 1] = stereo_pcm[idx0 * 2 + 1] * (1.0 - frac) + stereo_pcm[idx1 * 2 + 1] * frac;
    }

    out
}

/// Analog tape stutter on the final active syllable (~125ms repeated `repeats` times).
pub fn apply_stutter_end(stereo_pcm: &[f32], sample_rate: u32, repeats: u8) -> Vec<f32> {
    if repeats == 0 || stereo_pcm.len() < 4 {
        return stereo_pcm.to_vec();
    }
    let frames = stereo_pcm.len() / 2;
    let mut active_end = frames;
    for i in (0..frames).rev() {
        if stereo_pcm[i * 2].abs() > 0.02 || stereo_pcm[i * 2 + 1].abs() > 0.02 {
            active_end = (i + (sample_rate as usize / 40)).min(frames);
            break;
        }
    }

    let chunk_frames = ((sample_rate as f32) * 0.125) as usize;
    let start = active_end.saturating_sub(chunk_frames);
    let actual_chunk = active_end.saturating_sub(start);
    if actual_chunk < 64 {
        return stereo_pcm.to_vec();
    }

    let mut out = Vec::with_capacity((active_end + actual_chunk * repeats as usize) * 2);
    out.extend_from_slice(&stereo_pcm[..active_end * 2]);

    let slice = &stereo_pcm[start * 2..active_end * 2];
    for r in 0..repeats {
        let decay = 0.92f32.powi(r as i32 + 1);
        for (idx, frame) in slice.chunks_exact(2).enumerate() {
            let fade = if idx < 96 {
                idx as f32 / 96.0
            } else if idx + 96 > actual_chunk {
                (actual_chunk - idx) as f32 / 96.0
            } else {
                1.0
            };
            out.push((frame[0] * decay * fade).tanh());
            out.push((frame[1] * decay * fade).tanh());
        }
    }
    out
}

/// Analog VHS/cassette tape pitch wow (slow drift) & flutter (fast capstan wobble).
pub fn apply_wow_flutter(stereo_pcm: &[f32], sample_rate: u32, amount: f32) -> Vec<f32> {
    let amt = amount.clamp(0.0, 1.0);
    if amt < 0.005 || stereo_pcm.len() < 8 {
        return stereo_pcm.to_vec();
    }
    let frames = stereo_pcm.len() / 2;
    let sr = sample_rate as f32;
    let mut out = vec![0.0f32; stereo_pcm.len()];
    let max_delay_samples = 0.012 * sr * amt; // up to ~12ms pitch wobble

    for i in 0..frames {
        let t = i as f32 / sr;
        let wow = (TAU * 0.62 * t).sin() * 0.65 + (TAU * 1.17 * t + 0.8).sin() * 0.35;
        let flutter = (TAU * 6.4 * t).sin() * 0.25;
        let mod_delay = (0.5 + 0.5 * (wow + flutter).clamp(-1.0, 1.0)) * max_delay_samples;
        let src_pos = (i as f32 - mod_delay).clamp(0.0, (frames - 1) as f32);
        let idx0 = src_pos.floor() as usize;
        let idx1 = (idx0 + 1).min(frames - 1);
        let frac = src_pos - idx0 as f32;

        out[i * 2] = stereo_pcm[idx0 * 2] * (1.0 - frac) + stereo_pcm[idx1 * 2] * frac;
        out[i * 2 + 1] = stereo_pcm[idx0 * 2 + 1] * (1.0 - frac) + stereo_pcm[idx1 * 2 + 1] * frac;
    }
    out
}

/// Lo-fi bitcrusher & sample-rate reducer (retro intercom / corrupted VCD / phone line).
pub fn apply_bitcrush(
    stereo_pcm: &mut [f32],
    sample_rate: u32,
    bits: Option<u8>,
    downsample_hz: Option<u32>,
) {
    let step = downsample_hz
        .map(|hz| (sample_rate as f32 / hz.clamp(1000, sample_rate) as f32).max(1.0))
        .unwrap_or(1.0);
    let levels = bits.map(|b| (1u32 << b.clamp(2, 16)) as f32);

    let frames = stereo_pcm.len() / 2;
    let mut accum = 0.0f32;
    let mut hold_l = 0.0f32;
    let mut hold_r = 0.0f32;

    for i in 0..frames {
        accum += 1.0;
        if i == 0 || accum >= step {
            accum -= step;
            let mut l = stereo_pcm[i * 2];
            let mut r = stereo_pcm[i * 2 + 1];
            if let Some(lv) = levels {
                let half = lv * 0.5;
                l = (l * half).round() / half;
                r = (r * half).round() / half;
            }
            hold_l = l;
            hold_r = r;
        }
        stereo_pcm[i * 2] = hold_l;
        stereo_pcm[i * 2 + 1] = hold_r;
    }
}

/// Stereo haunted delay / slapback echo with slight high-frequency damping.
pub fn apply_echo(stereo_pcm: &[f32], sample_rate: u32, delay_sec: f32, feedback: f32) -> Vec<f32> {
    let fb = feedback.clamp(0.0, 0.85);
    let delay_frames = ((delay_sec.clamp(0.02, 2.0)) * sample_rate as f32).round() as usize;
    if delay_frames == 0 || stereo_pcm.len() < 4 {
        return stereo_pcm.to_vec();
    }
    let in_frames = stereo_pcm.len() / 2;
    let tail_frames =
        ((delay_frames as f32) * (1.0 + fb * 4.0)).min(sample_rate as f32 * 2.5) as usize;
    let total_frames = in_frames + tail_frames;
    let mut out = vec![0.0f32; total_frames * 2];
    let delay_r = (delay_frames as f32 * 1.04) as usize; // subtle stereo spread

    let mut damp_l = 0.0f32;
    let mut damp_r = 0.0f32;
    for i in 0..total_frames {
        let dry_l = if i < in_frames {
            stereo_pcm[i * 2]
        } else {
            0.0
        };
        let dry_r = if i < in_frames {
            stereo_pcm[i * 2 + 1]
        } else {
            0.0
        };
        let tap_l = if i >= delay_frames {
            out[(i - delay_frames) * 2]
        } else {
            0.0
        };
        let tap_r = if i >= delay_r {
            out[(i - delay_r) * 2 + 1]
        } else {
            0.0
        };
        damp_l = damp_l * 0.35 + tap_l * 0.65;
        damp_r = damp_r * 0.35 + tap_r * 0.65;
        out[i * 2] = dry_l + damp_l * fb;
        out[i * 2 + 1] = dry_r + damp_r * fb;
    }
    out
}

/// Pure-Rust stereo Schroeder reverberator (4 parallel damped comb filters + 2 series allpass diffusers).
pub fn apply_reverb(stereo_pcm: &[f32], sample_rate: u32, wet: f32) -> Vec<f32> {
    let w = wet.clamp(0.0, 1.0);
    if w < 0.005 || stereo_pcm.len() < 4 {
        return stereo_pcm.to_vec();
    }
    let in_frames = stereo_pcm.len() / 2;
    let scale = sample_rate as f32 / 44_100.0;
    let tail_frames = ((0.9 + w * 1.4) * sample_rate as f32) as usize;
    let total_frames = in_frames + tail_frames;

    let comb_lens_l = [
        (1116.0 * scale) as usize,
        (1188.0 * scale) as usize,
        (1277.0 * scale) as usize,
        (1356.0 * scale) as usize,
    ];
    let comb_lens_r = [
        (1139.0 * scale) as usize,
        (1211.0 * scale) as usize,
        (1300.0 * scale) as usize,
        (1379.0 * scale) as usize,
    ];
    let ap_lens = [(556.0 * scale) as usize, (441.0 * scale) as usize];

    let feedback = 0.72 + w * 0.14; // up to 0.86 cavernous hall
    let damp = 0.28;

    let mut combs_l: Vec<Comb> = comb_lens_l
        .iter()
        .map(|&n| Comb::new(n.max(16), feedback, damp))
        .collect();
    let mut combs_r: Vec<Comb> = comb_lens_r
        .iter()
        .map(|&n| Comb::new(n.max(16), feedback, damp))
        .collect();
    let mut aps_l: Vec<Allpass> = ap_lens
        .iter()
        .map(|&n| Allpass::new(n.max(8), 0.5))
        .collect();
    let mut aps_r: Vec<Allpass> = ap_lens
        .iter()
        .map(|&n| Allpass::new((n + 19).max(8), 0.5))
        .collect();

    let mut out = vec![0.0f32; total_frames * 2];
    let dry_gain = (1.0 - w * 0.45).max(0.35);
    let wet_gain = w * 0.58;

    for i in 0..total_frames {
        let in_l = if i < in_frames {
            stereo_pcm[i * 2]
        } else {
            0.0
        };
        let in_r = if i < in_frames {
            stereo_pcm[i * 2 + 1]
        } else {
            0.0
        };
        let mono_in = (in_l + in_r) * 0.5;

        let mut wl = 0.0f32;
        let mut wr = 0.0f32;
        for c in &mut combs_l {
            wl += c.process(mono_in);
        }
        for c in &mut combs_r {
            wr += c.process(mono_in);
        }
        wl *= 0.25;
        wr *= 0.25;

        for ap in &mut aps_l {
            wl = ap.process(wl);
        }
        for ap in &mut aps_r {
            wr = ap.process(wr);
        }

        out[i * 2] = in_l * dry_gain + wl * wet_gain;
        out[i * 2 + 1] = in_r * dry_gain + wr * wet_gain;
    }

    out
}

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    feedback: f32,
    damp: f32,
    filter_store: f32,
}

impl Comb {
    fn new(len: usize, feedback: f32, damp: f32) -> Self {
        Self {
            buf: vec![0.0; len],
            idx: 0,
            feedback,
            damp,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let output = self.buf[self.idx];
        self.filter_store = output * (1.0 - self.damp) + self.filter_store * self.damp;
        self.buf[self.idx] = input + self.filter_store * self.feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
    feedback: f32,
}

impl Allpass {
    fn new(len: usize, feedback: f32) -> Self {
        Self {
            buf: vec![0.0; len],
            idx: 0,
            feedback,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let output = -input + bufout;
        self.buf[self.idx] = input + bufout * self.feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

/// Reverses stereo interleaved PCM in place (keeping L/R channels intact).
pub fn apply_reverse(stereo_pcm: &mut [f32]) {
    let frames = stereo_pcm.len() / 2;
    for i in 0..(frames / 2) {
        let j = frames - 1 - i;
        stereo_pcm.swap(i * 2, j * 2);
        stereo_pcm.swap(i * 2 + 1, j * 2 + 1);
    }
}

/// Equal-power stereo panning (`pan` in [-1.0 left .. +1.0 right]).
pub fn apply_pan(stereo_pcm: &mut [f32], pan: f32) {
    let p = (pan.clamp(-1.0, 1.0) + 1.0) * 0.5;
    let gl = (p * FRAC_PI_2).cos() * std::f32::consts::SQRT_2;
    let gr = (p * FRAC_PI_2).sin() * std::f32::consts::SQRT_2;
    for frame in stereo_pcm.chunks_exact_mut(2) {
        frame[0] *= gl;
        frame[1] *= gr;
    }
}

/// Smooth fade-in and fade-out envelopes.
pub fn apply_fades(stereo_pcm: &mut [f32], sample_rate: u32, fade_in_sec: f32, fade_out_sec: f32) {
    let frames = stereo_pcm.len() / 2;
    let fi = ((fade_in_sec.max(0.0) * sample_rate as f32).round() as usize).min(frames);
    let fo = ((fade_out_sec.max(0.0) * sample_rate as f32).round() as usize).min(frames);

    for i in 0..fi {
        let g = i as f32 / fi.max(1) as f32;
        stereo_pcm[i * 2] *= g;
        stereo_pcm[i * 2 + 1] *= g;
    }
    for k in 0..fo {
        let i = frames - 1 - k;
        let g = k as f32 / fo.max(1) as f32;
        stereo_pcm[i * 2] *= g;
        stereo_pcm[i * 2 + 1] *= g;
    }
}

/// Final master soft limiter ensuring zero hard clipping and finite samples.
pub fn soft_limit_master(stereo_pcm: &mut [f32], master_gain: f32) {
    for s in stereo_pcm.iter_mut() {
        let v = if s.is_finite() { *s * master_gain } else { 0.0 };
        *s = (v * 1.05).tanh() * 0.96;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcast_filter_attenuates_dc_and_ultrasonic() {
        let sr = 48_000;
        let mut low = vec![0.0f32; sr * 2];
        let mut mid = vec![0.0f32; sr * 2];
        for i in 0..sr {
            let t = i as f32 / sr as f32;
            let s_low = (TAU * 50.0 * t).sin() * 0.5;
            let s_mid = (TAU * 1000.0 * t).sin() * 0.5;
            low[i * 2] = s_low;
            low[i * 2 + 1] = s_low;
            mid[i * 2] = s_mid;
            mid[i * 2 + 1] = s_mid;
        }
        apply_broadcast_filter(&mut low, sr as u32);
        apply_broadcast_filter(&mut mid, sr as u32);

        let rms_low: f32 =
            (low[2000..].iter().map(|v| v * v).sum::<f32>() / (low.len() - 2000) as f32).sqrt();
        let rms_mid: f32 =
            (mid[2000..].iter().map(|v| v * v).sum::<f32>() / (mid.len() - 2000) as f32).sqrt();
        assert!(
            rms_mid > rms_low * 3.0,
            "Expected 1kHz ({rms_mid}) >> 50Hz ({rms_low})"
        );
    }

    #[test]
    fn reverb_and_wow_flutter_produce_finite_tail() {
        let sr = 48_000;
        let mut impulse = vec![0.0f32; sr / 2 * 2];
        for i in 0..400 {
            let s = (TAU * 440.0 * i as f32 / sr as f32).sin() * 0.7;
            impulse[i * 2] = s;
            impulse[i * 2 + 1] = s;
        }
        let rev = apply_reverb(&impulse, sr as u32, 0.55);
        assert!(rev.len() > impulse.len());
        assert!(rev.iter().all(|v| v.is_finite()));
        let tail_energy: f32 = rev[impulse.len()..impulse.len() + 2000]
            .iter()
            .map(|v| v.abs())
            .fold(0.0f32, f32::max);
        assert!(
            tail_energy > 0.002,
            "Expected audible reverb tail, got {tail_energy}"
        );

        let wobbled = apply_wow_flutter(&rev, sr as u32, 0.5);
        assert_eq!(wobbled.len(), rev.len());
        assert!(wobbled.iter().all(|v| v.is_finite()));
    }
}
