//! The sound of the channel test: one stream with a channel per tested
//! output, played as a single voice. Speech comes in ready-made; the noise
//! of the subwoofer test is made here.

use sm_audio::SampleSource;
use sm_core::channel_test::Part;
use std::sync::Arc;

/// Loudest sample of the speech (-9 dBFS).
const SPEECH_PEAK: f32 = 0.355;
/// Average level of the noise (-20 dBFS); its peaks stay below about -8 dBFS.
const NOISE_RMS: f32 = 0.1;
pub const NOISE_SECS: f64 = 5.0;
const HIGH_CUT: f64 = 100.0;

/// What is heard from `at` on, for the display.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub at: u64,
    /// Which output (0-based) and its name; of the subwoofer test the first one, and all names.
    pub index: usize,
    pub name: String,
    /// The subwoofer test.
    pub sub: bool,
}

struct Segment {
    channels: Vec<usize>,
    at: usize,
    audio: Arc<[f32]>,
    gain: f32,
}

/// The whole test, ready to play.
pub struct ChannelTest {
    segments: Vec<Segment>,
    pub steps: Vec<Step>,
    /// Device channel of each channel of the stream.
    pub outputs: Vec<u16>,
    len: usize,
    pos: usize,
}

impl ChannelTest {
    /// `names[i]` is the speech for `parts[i]`, `sub` the one before the noise. The subwoofer
    /// test comes last, on the main outputs at the same time.
    pub fn new(parts: &[Part], names: &[Arc<[f32]>], sub: &Arc<[f32]>, sample_rate: u32) -> Self {
        let sr = f64::from(sample_rate.max(1));
        let gap = |s: f64| (s * sr) as usize;
        let noise: Arc<[f32]> = brown_noise(sample_rate, NOISE_SECS).into();
        let mut t = Self {
            segments: Vec::new(),
            steps: Vec::new(),
            outputs: parts.iter().map(|p| p.channel).collect(),
            len: gap(0.1),
            pos: 0,
        };
        for (index, (p, name)) in parts.iter().zip(names).enumerate() {
            t.step(index, &p.name, false);
            t.add(vec![index], name, 1.0, gap(0.5));
        }
        let mains = || parts.iter().enumerate().filter(|(_, p)| p.main);
        if let Some((first, _)) = mains().next() {
            let on: Vec<usize> = mains().map(|(i, _)| i).collect();
            let names: Vec<&str> = mains().map(|(_, p)| p.name.as_str()).collect();
            // The same bass from every main adds up: together as loud as one alone.
            let gain = 1.0 / on.len() as f32;
            t.step(first, &names.join(" + "), true);
            t.add(on.clone(), sub, gain, gap(0.4));
            t.add(on, &noise, gain, gap(0.5));
        }
        t
    }

    /// One output says its name again and again (for ten minutes), to find its speaker.
    pub fn repeat(index: usize, part: &Part, name: &Arc<[f32]>, sample_rate: u32) -> Self {
        let sr = sample_rate.max(1) as usize;
        let mut t = Self {
            segments: Vec::new(),
            steps: Vec::new(),
            outputs: vec![part.channel],
            len: sr / 10,
            pos: 0,
        };
        t.step(index, &part.name, false);
        while t.len < sr * 600 {
            t.add(vec![0], name, 1.0, sr);
        }
        t
    }

    fn step(&mut self, index: usize, name: &str, sub: bool) {
        self.steps.push(Step {
            at: self.len as u64,
            index,
            name: name.to_string(),
            sub,
        });
    }

    fn add(&mut self, channels: Vec<usize>, audio: &Arc<[f32]>, gain: f32, gap: usize) {
        self.segments.push(Segment {
            channels,
            at: self.len,
            audio: audio.clone(),
            gain,
        });
        self.len += audio.len() + gap;
    }
}

impl SampleSource for ChannelTest {
    fn channels(&self) -> usize {
        self.outputs.len()
    }

    fn total_frames(&self) -> Option<u64> {
        Some(self.len as u64)
    }

    fn read(&mut self, buf: &mut [f32]) -> usize {
        let ch = self.channels().max(1);
        let frames = (buf.len() / ch).min(self.len - self.pos);
        let out = &mut buf[..frames * ch];
        out.fill(0.0);
        let (from, to) = (self.pos, self.pos + frames);
        for s in &self.segments {
            let end = s.at + s.audio.len();
            for t in from.max(s.at)..to.min(end) {
                for c in &s.channels {
                    out[(t - from) * ch + c] = s.audio[t - s.at] * s.gain;
                }
            }
        }
        self.pos = to;
        frames
    }
}

/// Speech from a file, made ready: no silence around it, always the same level.
pub fn ready_speech(mut audio: Vec<f32>) -> Option<Arc<[f32]>> {
    let peak = audio.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if !peak.is_finite() || peak < 1e-4 {
        return None;
    }
    let loud = |s: &f32| s.abs() > peak * 0.01;
    let end = audio.iter().rposition(loud)? + 1;
    let start = audio.iter().position(loud)?;
    audio.truncate(end);
    audio.drain(..start);
    audio.iter_mut().for_each(|s| *s *= SPEECH_PEAK / peak);
    Some(audio.into())
}

/// Short beeps, `count` of them: for a computer that cannot speak.
pub fn beeps(sample_rate: u32, count: usize) -> Arc<[f32]> {
    let sr = sample_rate.max(1) as f32;
    let (on, off) = ((sr * 0.12) as usize, (sr * 0.12) as usize);
    let edge = sr * 0.005;
    let mut out = Vec::new();
    for _ in 0..count {
        out.extend((0..on).map(|i| {
            let fade = (i.min(on - i) as f32 / edge).min(1.0);
            (i as f32 * 1000.0 * std::f32::consts::TAU / sr).sin() * 0.2 * fade
        }));
        out.extend(std::iter::repeat_n(0.0, off));
    }
    out.into()
}

/// Brown noise (falling 6 dB per octave) with a high cut at 100 Hz (24 dB per octave) and
/// nothing below about 20 Hz, where it would only move the cones.
fn brown_noise(sample_rate: u32, seconds: f64) -> Vec<f32> {
    use std::f64::consts::TAU;
    let sr = f64::from(sample_rate.max(1));
    let n = (seconds * sr) as usize;
    // Butterworth, fourth order: two second-order low passes.
    let w = TAU * HIGH_CUT / sr;
    let mut lows = [0.541_196_1, 1.306_563].map(|q: f64| Biquad::low_pass(w, q));
    let pole = (-TAU * 20.0 / sr).exp();
    let (mut seed, mut brown) = (0x2545_F491_4F6C_DD1D_u64, 0.0f64);
    let (mut hp_in, mut hp_out) = (0.0f64, 0.0f64);
    let settle = (sr * 0.5) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n + settle {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let white = (seed >> 11) as f64 / (1u64 << 52) as f64 - 1.0;
        brown = brown * pole + white;
        let high = pole * (hp_out + brown - hp_in);
        (hp_in, hp_out) = (brown, high);
        let s = lows.iter_mut().fold(high, |s, f| f.next(s));
        if i >= settle {
            out.push(s);
        }
    }
    let rms = (out.iter().map(|s| s * s).sum::<f64>() / n.max(1) as f64).sqrt();
    let gain = f64::from(NOISE_RMS) / rms.max(1e-12);
    let edge = sr * 0.05;
    out.iter()
        .enumerate()
        .map(|(i, s)| {
            let fade = (i.min(n - i) as f64 / edge).min(1.0);
            (s * gain * fade).clamp(-0.6, 0.6) as f32
        })
        .collect()
}

struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    fn low_pass(w: f64, q: f64) -> Self {
        let (cos, alpha) = (w.cos(), w.sin() / (2.0 * q));
        let a0 = 1.0 + alpha;
        let b1 = (1.0 - cos) / a0;
        Self {
            b: [b1 / 2.0, b1, b1 / 2.0],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            z: [0.0; 2],
        }
    }

    fn next(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn power(audio: &[f32], hz: f64) -> f64 {
        let w = std::f64::consts::TAU * hz / 48_000.0;
        // Averaged over short blocks: a single line of noise says little.
        audio
            .chunks_exact(9_600)
            .map(|b| {
                let (mut re, mut im) = (0.0, 0.0);
                for (i, s) in b.iter().enumerate() {
                    let win = (std::f64::consts::PI * i as f64 / 9_600.0).sin();
                    re += f64::from(*s) * win * (w * i as f64).cos();
                    im += f64::from(*s) * win * (w * i as f64).sin();
                }
                re * re + im * im
            })
            .sum::<f64>()
    }

    #[test]
    fn the_noise_is_brown_and_ends_at_100_hz() {
        let n = brown_noise(48_000, 20.0);
        let band = |hz: &[f64]| hz.iter().map(|h| power(&n, *h)).sum::<f64>() / hz.len() as f64;
        let db = |a: f64, b: f64| 10.0 * (a / b).log10();
        let at40 = band(&[36.0, 40.0, 44.0]);
        let at80 = band(&[75.0, 80.0, 85.0]);
        let at400 = band(&[390.0, 400.0, 410.0]);
        assert!((3.0..11.0).contains(&db(at40, at80)), "{}", db(at40, at80));
        assert!(db(at40, at400) > 50.0, "{}", db(at40, at400));
        assert!(n.iter().all(|s| s.abs() <= 0.6));
        assert_eq!((n[0], n.len()), (0.0, 960_000));
    }

    #[test]
    fn names_one_by_one_then_the_subwoofers_on_the_mains_together() {
        let part = |channel, name: &str, main| Part {
            channel,
            name: name.into(),
            main,
        };
        let parts = [
            part(0, "Front Left", true),
            part(1, "Front Right", true),
            part(5, "Bar", false),
        ];
        let word: Arc<[f32]> = vec![0.5; 4_800].into();
        let mut t = ChannelTest::new(&parts, &vec![word.clone(); 3], &word, 48_000);
        assert_eq!(t.outputs, [0, 1, 5]);
        let steps: Vec<(usize, bool)> = t.steps.iter().map(|s| (s.index, s.sub)).collect();
        assert_eq!(steps, [(0, false), (1, false), (2, false), (0, true)]);
        assert_eq!(t.steps[3].name, "Front Left + Front Right");
        let at: Vec<usize> = t.steps.iter().map(|s| s.at as usize).collect();
        let total = t.total_frames().unwrap() as usize;
        assert!(total - at[3] > 5 * 48_000);
        let mut all = Vec::new();
        let mut buf = vec![0.0; 3 * 1_000];
        loop {
            let n = t.read(&mut buf);
            if n == 0 {
                break;
            }
            all.extend_from_slice(&buf[..n * 3]);
        }
        assert_eq!(all.len(), total * 3);
        for (i, f) in all.chunks_exact(3).enumerate() {
            let now = at.iter().rposition(|a| *a <= i);
            if now == Some(3) {
                assert_eq!((f[0], f[2]), (f[1], 0.0));
            } else {
                for (c, s) in f.iter().enumerate() {
                    assert!(*s == 0.0 || now == Some(c));
                }
            }
        }
        assert_eq!(all[at[1] * 3 + 1], 0.5);
        // Two mains together: half the level each.
        assert_eq!(all[at[3] * 3], 0.25);
        let noise = &all[(at[3] + 48_000) * 3..];
        assert!(noise.iter().any(|s| s.abs() > 0.02));
    }

    #[test]
    fn speech_is_trimmed_and_levelled() {
        let mut a = vec![0.0; 1_000];
        a.extend([0.1, -0.05, 0.1]);
        a.extend([0.0; 500]);
        let s = ready_speech(a).unwrap();
        assert_eq!(s.len(), 3);
        assert!((s[0] - SPEECH_PEAK).abs() < 1e-6);
        assert!(ready_speech(vec![0.0; 100]).is_none());
    }
}
