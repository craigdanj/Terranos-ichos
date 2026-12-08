//! Wavetable editing: draw frames by hand, or turn an audio recording into a
//! wavetable by spectral analysis.
//!
//! A [`Draft`] is a list of single-cycle frames of [`FRAME_LEN`] samples. Saving
//! builds it with the same [`Builder`] the factory tables use (FFT band-limiting
//! into per-octave mip levels) and writes a `.wav` with a `clm ` chunk to the
//! user wavetable folder, so it loads like any imported table.
//!
//! Audio analysis: find the recording's pitch (YIN), pick evenly spaced
//! moments across its loud part, and at each measure the amplitude and phase
//! of every harmonic of the local pitch over a Hann window a few periods long.
//! Phases are aligned to the fundamental so neighbouring frames morph without
//! cancelling, then each frame is resynthesised with an inverse FFT.

use crate::wavetables::{Builder, Table, FRAME_LEN};
use ichos::dsp::{Complex32, Fft as FftProcessor};
use std::f32::consts::{PI, TAU};
use std::path::Path;

pub const MAX_FRAMES: usize = 256;
/// Harmonics shown (and editable) in the editor's bar view.
pub const HARMONIC_VIEW: usize = 32;
const TOP: usize = FRAME_LEN / 2 - 1;

/// Starting shapes for a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basic {
    Sine,
    Triangle,
    Saw,
    Square,
    Noise,
    Silence,
}

impl Basic {
    pub const ALL: [Basic; 6] = [Basic::Sine, Basic::Triangle, Basic::Saw, Basic::Square, Basic::Noise, Basic::Silence];
    pub fn name(self) -> &'static str {
        match self {
            Basic::Sine => "SINE",
            Basic::Triangle => "TRI",
            Basic::Saw => "SAW",
            Basic::Square => "SQUARE",
            Basic::Noise => "NOISE",
            Basic::Silence => "CLEAR",
        }
    }
    fn sample(self, x: f32, seed: &mut u32) -> f32 {
        match self {
            Basic::Sine => (TAU * x).sin(),
            Basic::Triangle => 1.0 - 4.0 * ((x + 0.25).fract() - 0.5).abs(),
            Basic::Saw => 1.0 - 2.0 * x,
            Basic::Square => {
                if x < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Basic::Noise => {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (*seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
            }
            Basic::Silence => 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub name: String,
    pub frames: Vec<Vec<f32>>,
}

/// Forward/inverse FFT of one frame.
struct Spec(FftProcessor);

impl Spec {
    fn new() -> Self {
        Spec(FftProcessor::new(FRAME_LEN).expect("power-of-two FFT"))
    }
    fn forward(&mut self, x: &[f32]) -> Vec<Complex32> {
        let mut v: Vec<Complex32> = x.iter().map(|s| Complex32::new(*s, 0.0)).collect();
        let _ = self.0.forward(&mut v);
        v
    }
    fn inverse(&mut self, mut v: Vec<Complex32>) -> Vec<f32> {
        let _ = self.0.inverse(&mut v);
        v.iter().map(|c| c.re).collect()
    }
}

/// Build a frame from harmonic amplitudes and phases: Σ aₖ·sin(k·ωt + φₖ).
fn synth(spec: &mut Spec, harm: &[(f32, f32)]) -> Vec<f32> {
    let n = FRAME_LEN as f32;
    let mut bins = vec![Complex32::default(); FRAME_LEN];
    for (i, &(a, ph)) in harm.iter().enumerate().take(TOP) {
        let k = i + 1;
        if a == 0.0 {
            continue;
        }
        let c = Complex32::from_polar(a * n * 0.5, ph - PI * 0.5);
        bins[k] = c;
        bins[FRAME_LEN - k] = c.conj();
    }
    spec.inverse(bins)
}

impl Draft {
    /// A new single-frame draft holding a sine.
    pub fn new(name: &str) -> Self {
        let mut d = Draft { name: name.into(), frames: vec![vec![0.0; FRAME_LEN]] };
        d.fill(0, Basic::Sine);
        d
    }

    /// Start from an existing table's frames.
    pub fn from_table(t: &Table) -> Self {
        let frames = (0..t.frame_count().min(MAX_FRAMES)).map(|i| t.frame_samples(i)).collect();
        Draft { name: format!("{} edit", t.name), frames }
    }

    pub fn fill(&mut self, f: usize, shape: Basic) {
        let mut seed = 0x9E37_79B9u32.wrapping_add(f as u32 * 7919);
        if let Some(fr) = self.frames.get_mut(f) {
            for (i, s) in fr.iter_mut().enumerate() {
                *s = shape.sample(i as f32 / FRAME_LEN as f32, &mut seed);
            }
        }
    }

    /// Draw a straight stroke on frame `f` from (x0, y0) to (x1, y1):
    /// x is 0..1 across the cycle, y is −1..1.
    pub fn draw(&mut self, f: usize, (x0, y0): (f32, f32), (x1, y1): (f32, f32)) {
        let Some(fr) = self.frames.get_mut(f) else { return };
        let to_i = |x: f32| ((x.clamp(0.0, 1.0) * (FRAME_LEN - 1) as f32).round()) as usize;
        let (a, b) = (to_i(x0), to_i(x1));
        let (lo, hi, ylo, yhi) = if a <= b { (a, b, y0, y1) } else { (b, a, y1, y0) };
        for i in lo..=hi {
            let t = if hi == lo { 1.0 } else { (i - lo) as f32 / (hi - lo) as f32 };
            fr[i] = (ylo + (yhi - ylo) * t).clamp(-1.0, 1.0);
        }
    }

    /// Amplitudes of the first `n` harmonics of frame `f` (1.0 = a full-scale sine).
    pub fn harmonics(&self, f: usize, n: usize) -> Vec<f32> {
        let mut spec = Spec::new();
        let v = spec.forward(&self.frames[f.min(self.frames.len() - 1)]);
        (1..=n.min(TOP)).map(|k| v[k].norm() * 2.0 / FRAME_LEN as f32).collect()
    }

    /// Set harmonic `k` (1-based) of frame `f` to amplitude `amp`, keeping its phase.
    pub fn set_harmonic(&mut self, f: usize, k: usize, amp: f32) {
        if f >= self.frames.len() || k == 0 || k > TOP {
            return;
        }
        let mut spec = Spec::new();
        let mut v = spec.forward(&self.frames[f]);
        let cur = v[k];
        let target = amp.max(0.0) * FRAME_LEN as f32 * 0.5;
        // a silent harmonic gets sine phase
        let c = if cur.norm() > 1e-6 { cur * (target / cur.norm()) } else { Complex32::from_polar(target, -PI * 0.5) };
        v[k] = c;
        v[FRAME_LEN - k] = c.conj();
        self.frames[f] = spec.inverse(v);
    }

    /// Remove harmonics above `keep` from frame `f` (a smoothing filter).
    pub fn smooth(&mut self, f: usize, keep: usize) {
        if f >= self.frames.len() {
            return;
        }
        let mut spec = Spec::new();
        let mut v = spec.forward(&self.frames[f]);
        v[0] = Complex32::default();
        for k in keep.max(1) + 1..=FRAME_LEN / 2 {
            v[k] = Complex32::default();
            v[(FRAME_LEN - k) % FRAME_LEN] = Complex32::default();
        }
        self.frames[f] = spec.inverse(v);
    }

    /// Scale frame `f` so its peak is 1 (and remove any DC offset).
    pub fn normalise(&mut self, f: usize) {
        let Some(fr) = self.frames.get_mut(f) else { return };
        let mean = fr.iter().sum::<f32>() / fr.len() as f32;
        let peak = fr.iter().fold(0.0f32, |m, x| m.max((x - mean).abs()));
        if peak > 1e-6 {
            for x in fr.iter_mut() {
                *x = (*x - mean) / peak;
            }
        }
    }

    /// Duplicate frame `f` after itself; returns the new frame's index.
    pub fn duplicate(&mut self, f: usize) -> usize {
        if self.frames.len() >= MAX_FRAMES || f >= self.frames.len() {
            return f;
        }
        let c = self.frames[f].clone();
        self.frames.insert(f + 1, c);
        f + 1
    }

    pub fn remove(&mut self, f: usize) {
        if self.frames.len() > 1 && f < self.frames.len() {
            self.frames.remove(f);
        }
    }

    /// Turn the current frames into `count` frames by crossfading between
    /// neighbours, so a few hand-drawn key frames become a smooth morph.
    pub fn spread(&mut self, count: usize) {
        let count = count.clamp(2, MAX_FRAMES);
        let n = self.frames.len();
        if n < 2 {
            self.frames = vec![self.frames[0].clone(); count];
            return;
        }
        let keys = std::mem::take(&mut self.frames);
        self.frames = (0..count)
            .map(|j| {
                let p = j as f32 * (n - 1) as f32 / (count - 1) as f32;
                let a = (p.floor() as usize).min(n - 2);
                let t = p - a as f32;
                keys[a].iter().zip(&keys[a + 1]).map(|(x, y)| x + (y - x) * t).collect()
            })
            .collect();
    }

    /// Build the band-limited table.
    pub fn build(&self, b: &mut Builder) -> Result<Table, String> {
        let frames = if self.frames.len() == 1 { vec![self.frames[0].clone(); 2] } else { self.frames.clone() };
        let mut t = b.table(&self.name, &frames).map_err(|e| format!("{e:?}"))?;
        t.user = true;
        Ok(t)
    }

    /// Write as a 32-bit float mono `.wav` with a `clm ` chunk giving the frame size.
    pub fn save_wav(&self, path: &Path) -> std::io::Result<()> {
        let mut data = Vec::with_capacity(self.frames.len() * FRAME_LEN * 4);
        for fr in &self.frames {
            for s in fr {
                data.extend_from_slice(&s.to_le_bytes());
            }
        }
        let clm = format!("<!>{FRAME_LEN} 00000000 Terranos");
        let mut clm = clm.into_bytes();
        if clm.len() % 2 == 1 {
            clm.push(0);
        }
        let mut out = vec![];
        let riff_len = 4 + (8 + 16) + (8 + clm.len()) + (8 + data.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(riff_len as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&48_000u32.to_le_bytes());
        out.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(b"clm ");
        out.extend_from_slice(&(clm.len() as u32).to_le_bytes());
        out.extend_from_slice(&clm);
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        std::fs::write(path, out)
    }
}

// ---------------------------------------------------------------------------
// Audio → wavetable
// ---------------------------------------------------------------------------

/// YIN pitch estimate of `x` (searching 30 Hz – 2 kHz). Returns (Hz, confidence 0..1).
pub fn yin(x: &[f32], sr: f32) -> Option<(f32, f32)> {
    let tmin = (sr / 2000.0).floor().max(2.0) as usize;
    let tmax = (sr / 30.0).ceil() as usize;
    let w = x.len().saturating_sub(tmax);
    if w < tmax / 2 || tmax <= tmin + 2 {
        return None;
    }
    let w = w.min(tmax * 2);
    let mut d = vec![0.0f32; tmax + 1];
    for (tau, dv) in d.iter_mut().enumerate().skip(1) {
        let mut s = 0.0;
        for i in 0..w {
            let e = x[i] - x[i + tau];
            s += e * e;
        }
        *dv = s;
    }
    // cumulative mean normalised difference
    let mut cm = vec![1.0f32; tmax + 1];
    let mut run = 0.0;
    for tau in 1..=tmax {
        run += d[tau];
        cm[tau] = if run > 0.0 { d[tau] * tau as f32 / run } else { 1.0 };
    }
    let mut best = None;
    for tau in tmin..tmax {
        if cm[tau] < 0.15 {
            // walk down to the local minimum
            let mut t = tau;
            while t + 1 < tmax && cm[t + 1] < cm[t] {
                t += 1;
            }
            best = Some(t);
            break;
        }
    }
    let t = match best {
        Some(t) => t,
        None => {
            let t = (tmin..tmax).min_by(|a, b| cm[*a].total_cmp(&cm[*b]))?;
            if cm[t] > 0.4 {
                return None;
            }
            t
        }
    };
    // parabolic interpolation
    let (a, b, c) = (cm[t - 1], cm[t], cm[t + 1]);
    let den = a - 2.0 * b + c;
    let off = if den.abs() > 1e-9 { 0.5 * (a - c) / den } else { 0.0 };
    Some((sr / (t as f32 + off.clamp(-1.0, 1.0)), (1.0 - b).clamp(0.0, 1.0)))
}

/// The recording's pitch, measured at its loudest part.
pub fn detect_pitch(mono: &[f32], sr: f32) -> Option<f32> {
    let tmax = (sr / 30.0).ceil() as usize;
    let len = (tmax * 3).min(mono.len());
    if len < tmax + 16 {
        return None;
    }
    // loudest window, coarse hop
    let hop = (len / 4).max(1);
    let mut best = (0usize, -1.0f32);
    let mut i = 0;
    while i + len <= mono.len() {
        let e: f32 = mono[i..i + len].iter().map(|x| x * x).sum();
        if e > best.1 {
            best = (i, e);
        }
        i += hop;
    }
    yin(&mono[best.0..best.0 + len], sr).map(|p| p.0)
}

/// Range of `mono` that's within 26 dB of its loudest moment.
fn loud_range(mono: &[f32], win: usize) -> (usize, usize) {
    let win = win.max(16);
    let rms: Vec<f32> = mono.chunks(win).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let peak = rms.iter().cloned().fold(0.0, f32::max);
    if peak <= 0.0 {
        return (0, mono.len());
    }
    let th = peak * 0.05;
    let first = rms.iter().position(|r| *r >= th).unwrap_or(0);
    let last = rms.iter().rposition(|r| *r >= th).unwrap_or(rms.len() - 1);
    (first * win, ((last + 1) * win).min(mono.len()))
}

/// Complex amplitude of each harmonic of `f0` in `x` (Hann-windowed).
fn measure(x: &[f32], sr: f32, f0: f32, kmax: usize) -> Vec<Complex32> {
    let n = x.len();
    let w: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos()).collect();
    let norm = 2.0 / w.iter().sum::<f32>();
    let xs: Vec<f32> = x.iter().zip(&w).map(|(a, b)| a * b).collect();
    (1..=kmax)
        .map(|k| {
            // rotate a phasor instead of calling sin/cos per sample
            let step = Complex32::from_polar(1.0, -TAU * k as f32 * f0 / sr);
            let mut ph = Complex32::new(1.0, 0.0);
            let mut acc = Complex32::default();
            for (i, s) in xs.iter().enumerate() {
                acc += ph * *s;
                ph *= step;
                if i & 255 == 255 {
                    ph /= ph.norm(); // keep the phasor on the unit circle
                }
            }
            acc * norm
        })
        .collect()
}

/// Result of [`from_audio`].
pub struct Analysis {
    pub frames: Vec<Vec<f32>>,
    /// Pitch the frames were measured at (Hz).
    pub f0: f32,
}

/// Turn mono audio into `count` single-cycle frames by spectral analysis.
/// `f0` overrides pitch detection.
pub fn from_audio(mono: &[f32], sr: f32, count: usize, f0: Option<f32>) -> Result<Analysis, String> {
    let count = count.clamp(1, MAX_FRAMES);
    let f0 = match f0 {
        Some(f) if f > 10.0 => f,
        _ => detect_pitch(mono, sr).ok_or("couldn't find a pitch in this recording (set one by hand)")?,
    };
    let period = sr / f0;
    let win = ((period * 4.0).ceil() as usize).max(64);
    if mono.len() < win {
        return Err("recording is shorter than four cycles of its pitch".into());
    }
    let (start, end) = loud_range(mono, win / 2);
    let (start, end) = if end - start < win { (0, mono.len()) } else { (start, end) };
    let kmax = ((0.45 * sr / f0).floor() as usize).clamp(1, TOP);
    let mut spec = Spec::new();
    let span = end - start - win;
    let tmax = (sr / 30.0).ceil() as usize;
    let mut frames = Vec::with_capacity(count);
    for j in 0..count {
        let at = start + if count == 1 { span / 2 } else { j * span / (count - 1) };
        // follow small pitch drift (vibrato, slides) when the local estimate is sure
        let local = {
            let a = at.saturating_sub(tmax);
            let b = (at + win + tmax * 2).min(mono.len());
            yin(&mono[a..b], sr).filter(|(p, conf)| *conf > 0.8 && (p / f0).log2().abs() < 0.1).map(|p| p.0)
        };
        let f = local.unwrap_or(f0);
        let k = ((0.45 * sr / f).floor() as usize).clamp(1, kmax);
        let c = measure(&mono[at..at + win], sr, f, k);
        let ph1 = c[0].arg();
        let harm: Vec<(f32, f32)> = c
            .iter()
            .enumerate()
            .map(|(i, z)| {
                // align phases to the fundamental, so frames line up
                let k = (i + 1) as f32;
                (z.norm(), z.arg() - k * ph1 + PI * 0.5)
            })
            .collect();
        frames.push(synth(&mut spec, &harm));
    }
    Ok(Analysis { frames, f0 })
}

/// Read a WAV file (any channel count) as mono for [`from_audio`].
pub fn read_mono(path: &Path) -> Result<(Vec<f32>, f32), String> {
    let a = crate::wav::read(path, 256 * 1024 * 1024)?;
    let ch = a.channels.max(1) as usize;
    Ok((a.samples.chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect(), a.sample_rate as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(sr: f32, f: impl Fn(f32) -> f32, secs: f32, harm: &[(usize, f32, f32)]) -> Vec<f32> {
        let n = (sr * secs) as usize;
        let mut ph = 0.0f32;
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                ph += f(t) / sr;
                harm.iter().map(|&(k, a, p)| a * (TAU * k as f32 * ph + p).sin()).sum()
            })
            .collect()
    }

    #[test]
    fn pitch_detection() {
        for hz in [55.0, 110.0, 220.0, 440.0, 1000.0] {
            let x = tone(48_000.0, |_| hz, 0.5, &[(1, 0.5, 0.0), (2, 0.3, 0.4), (3, 0.2, 1.0)]);
            let got = detect_pitch(&x, 48_000.0).unwrap();
            assert!((got / hz - 1.0).abs() < 0.003, "{hz}: {got}");
        }
        assert!(detect_pitch(&vec![0.0; 48_000], 48_000.0).is_none());
    }

    #[test]
    fn analysis_recovers_harmonics_and_their_shape() {
        let sr = 44_100.0;
        // harmonic 3 fades in over the recording; arbitrary phases
        let n = (sr * 1.0) as usize;
        let mut x = tone(sr, |_| 130.0, 1.0, &[(1, 0.6, 0.7), (2, 0.25, 2.0)]);
        let h3 = tone(sr, |_| 130.0, 1.0, &[(3, 1.0, -1.0)]);
        for i in 0..n {
            x[i] += h3[i] * 0.4 * i as f32 / n as f32;
        }
        let a = from_audio(&x, sr, 8, None).unwrap();
        assert!((a.f0 - 130.0).abs() < 0.5);
        let d = Draft { name: "t".into(), frames: a.frames };
        let first = d.harmonics(0, 4);
        let last = d.harmonics(7, 4);
        assert!((first[0] - 0.6).abs() < 0.03, "{first:?}");
        assert!((first[1] - 0.25).abs() < 0.03, "{first:?}");
        assert!(first[2] < 0.06 && last[2] > 0.3, "h3 grows: {first:?} {last:?}");
        assert!(first[3] < 0.02);
        // aligned phases: neighbouring frames are nearly the same waveform
        let diff: f32 = d.frames[3].iter().zip(&d.frames[4]).map(|(p, q)| (p - q).abs()).sum::<f32>() / FRAME_LEN as f32;
        assert!(diff < 0.05, "{diff}");
    }

    #[test]
    fn analysis_follows_vibrato() {
        let sr = 48_000.0;
        let x = tone(sr, |t| 220.0 * (1.0 + 0.01 * (TAU * 5.0 * t).sin()), 1.0, &[(1, 0.5, 0.0), (2, 0.5, 0.0)]);
        let a = from_audio(&x, sr, 16, None).unwrap();
        let d = Draft { name: "v".into(), frames: a.frames };
        for f in 0..16 {
            let h = d.harmonics(f, 3);
            assert!(h[0] > 0.4 && h[1] > 0.4 && h[2] < 0.05, "frame {f}: {h:?}");
        }
    }

    #[test]
    fn drawing_and_frame_tools() {
        let mut d = Draft::new("d");
        assert!((d.harmonics(0, 2)[0] - 1.0).abs() < 1e-3);
        d.fill(0, Basic::Silence);
        d.draw(0, (0.0, 1.0), (0.5, 1.0));
        d.draw(0, (1.0, -1.0), (0.5, -1.0)); // drawn right to left
        assert_eq!(d.frames[0][10], 1.0);
        assert_eq!(d.frames[0][FRAME_LEN - 10], -1.0);
        // a square: odd harmonics only
        let h = d.harmonics(0, 4);
        assert!(h[1] < 0.01 && h[2] > 0.3);
        d.set_harmonic(0, 2, 0.5);
        assert!((d.harmonics(0, 2)[1] - 0.5).abs() < 1e-3);
        d.smooth(0, 1);
        let h = d.harmonics(0, 4);
        assert!(h[1] < 1e-4 && h[2] < 1e-4 && h[0] > 1.0);
        d.normalise(0);
        assert!((d.frames[0].iter().fold(0.0f32, |m, x| m.max(x.abs())) - 1.0).abs() < 1e-5);
        let i = d.duplicate(0);
        d.fill(i, Basic::Saw);
        d.spread(5);
        assert_eq!(d.frames.len(), 5);
        // the middle frame is half way between the sine and the saw
        let mid = d.harmonics(2, 2)[1];
        let saw2 = 1.0 / PI; // 2/(πk) at k = 2
        assert!((mid - saw2 * 0.5).abs() < 0.02, "{mid}");
        d.remove(0);
        assert_eq!(d.frames.len(), 4);
    }

    #[test]
    fn saved_table_loads_back_band_limited() {
        let mut d = Draft::new("Roundtrip");
        d.duplicate(0);
        d.fill(1, Basic::Square);
        d.spread(12);
        let dir = std::env::temp_dir().join(format!("terranos-wt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Roundtrip.wav");
        d.save_wav(&path).unwrap();
        let mut b = Builder::new().unwrap();
        let t = crate::wavetables::import_wav(&mut b, &path).unwrap();
        assert_eq!(t.frame_count(), 12);
        assert_eq!(t.name, "Roundtrip");
        let back = Draft::from_table(&t);
        let err: f32 = back.frames[11].iter().zip(&d.frames[11]).map(|(a, b)| (a - b).abs()).sum::<f32>() / FRAME_LEN as f32;
        // the square loses only what band-limiting removes (Gibbs ripple)
        assert!(err < 0.02, "{err}");
        let built = d.build(&mut b).unwrap();
        assert!(built.user && built.frame_count() == 12);
        let _ = std::fs::remove_dir_all(dir);
    }
}
