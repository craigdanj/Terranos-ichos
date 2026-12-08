//! Samples for the SAMPLE engine: a few built-in recordings (synthesised at
//! start-up) plus your own `.wav` files kept in `~/.terranos/samples`.

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MAX_USER_SAMPLES: usize = 16;
/// Longer files are cut to this length.
pub const MAX_SECONDS: f32 = 20.0;
/// Points in the overview drawn by the UI.
pub const DISPLAY_LEN: usize = 256;
pub const FACTORY_SAMPLES: [&str; 4] = ["Vox Choir", "Glass Bell", "Plucked String", "Breath"];

pub struct Sample {
    pub name: String,
    pub user: bool,
    pub sr: f32,
    /// Mono audio, followed by two guard samples for interpolation.
    data: Vec<f32>,
    /// Usable length in samples.
    pub len: usize,
    /// MIDI note the recording plays at its own speed.
    pub root: f32,
    /// Peak level per slice, for drawing.
    pub display: Vec<f32>,
}

impl Sample {
    /// Build a sample from mono audio: trimmed to [`MAX_SECONDS`], peak
    /// normalised, root note detected (or `root` when given).
    pub fn new(name: &str, sr: f32, mono: &[f32], user: bool, root: Option<f32>) -> Self {
        let n = mono.len().min((MAX_SECONDS * sr) as usize).max(1);
        let mut data: Vec<f32> = mono[..n.min(mono.len())].to_vec();
        data.resize(n, 0.0);
        let peak = data.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        if peak > 1e-6 {
            for x in &mut data {
                *x *= 0.9 / peak;
            }
        }
        let root = root.unwrap_or_else(|| {
            crate::wtedit::detect_pitch(&data, sr).map(|hz| (69.0 + 12.0 * (hz / 440.0).log2()).round().clamp(0.0, 127.0)).unwrap_or(60.0)
        });
        let slice = n.div_ceil(DISPLAY_LEN).max(1);
        let display = data.chunks(slice).map(|c| c.iter().fold(0.0f32, |m, x| m.max(x.abs()))).collect();
        data.extend_from_slice(&[0.0, 0.0]);
        Sample { name: name.into(), user, sr, data, len: n, root, display }
    }

    /// Linear-interpolated read; silence outside the sample.
    #[inline]
    pub fn read(&self, pos: f64) -> f32 {
        if pos < 0.0 || pos >= self.len as f64 {
            return 0.0;
        }
        let i = pos as usize;
        let t = (pos - i as f64) as f32;
        let a = self.data[i];
        a + (self.data[i + 1] - a) * t
    }

    /// Read with `pos` wrapped into the sample (for grains).
    #[inline]
    pub fn read_wrap(&self, pos: f64) -> f32 {
        let l = self.len as f64;
        // a tiny negative `pos` can round up to exactly `l` (the same slip
        // an earlier delay had): that point is the first sample, not silence
        let p = pos.rem_euclid(l);
        self.read(if p >= l { 0.0 } else { p })
    }

    pub fn seconds(&self) -> f32 {
        self.len as f32 / self.sr
    }
}

fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x & 0xFFFF) as f32 / 32_768.0 - 1.0
}

/// The built-in samples, generated so they need no files.
pub fn factory_samples() -> Vec<Arc<Sample>> {
    let sr = 48_000.0f32;
    let n = (sr * 2.5) as usize;
    let fade = |i: usize| (i as f32 / (sr * 0.02)).min(1.0) * ((n - i) as f32 / (sr * 0.15)).min(1.0);
    // Vox Choir: a sung "ah" opening to "eh", with vibrato (C3)
    let vox = {
        let f0 = 130.81f32;
        let mut ph = 0.0f32;
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                ph += f0 * (1.0 + 0.007 * (TAU * 5.2 * t).sin()) / sr;
                let morph = (t / 2.5).min(1.0);
                let (f1, f2) = (800.0 - 300.0 * morph, 1150.0 + 700.0 * morph);
                let mut s = 0.0;
                for k in 1..60 {
                    let hz = k as f32 * f0;
                    let a = (-((hz - f1) / 160.0).powi(2)).exp() + 0.6 * (-((hz - f2) / 220.0).powi(2)).exp() + 0.25 * (-((hz - 2600.0) / 300.0).powi(2)).exp() + 0.3 / k as f32;
                    s += a * (TAU * k as f32 * ph).sin();
                }
                s * fade(i)
            })
            .collect::<Vec<f32>>()
    };
    // Glass Bell: inharmonic partials with their own decays (C4)
    let bell: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f32 / sr;
            let f0 = 261.63;
            [(1.0, 1.0, 1.2), (2.76, 0.6, 0.9), (5.40, 0.4, 0.5), (8.93, 0.25, 0.3), (13.34, 0.15, 0.2)]
                .iter()
                .map(|&(r, a, d): &(f32, f32, f32)| a * (-t / d).exp() * (TAU * f0 * r * t).sin())
                .sum::<f32>()
                * (i as f32 / 48.0).min(1.0)
        })
        .collect();
    // Plucked String: Karplus–Strong (A2)
    let pluck = {
        let p = (sr / 110.0).round() as usize;
        let mut line: Vec<f32> = (0..p).map(|i| hash(i as u32 + 7)).collect();
        let mut out = Vec::with_capacity(n);
        let mut j = 0;
        for i in 0..n {
            let a = line[j];
            let b = line[(j + 1) % p];
            line[j] = 0.4985 * (a + b);
            out.push(a * fade(i).max(if i < 10 { 1.0 } else { 0.0 }));
            j = (j + 1) % p;
        }
        out
    };
    // Breath: noise through a slowly sweeping resonant band-pass
    let breath = {
        let (mut l, mut b) = (0.0f32, 0.0f32);
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let fc = 500.0 + 1800.0 * (0.5 - 0.5 * (TAU * 0.4 * t).cos());
                let f = 2.0 * (std::f32::consts::PI * fc / sr).sin();
                let x = hash(i as u32 * 3 + 1);
                let h = x - l - 0.35 * b;
                b += f * h;
                l += f * b;
                b * fade(i) * (0.6 + 0.4 * (TAU * 0.7 * t).sin())
            })
            .collect::<Vec<f32>>()
    };
    let roots = [48.0, 60.0, 45.0, 60.0];
    [vox, bell, pluck, breath]
        .iter()
        .zip(FACTORY_SAMPLES)
        .zip(roots)
        .map(|((d, name), root)| Arc::new(Sample::new(name, sr, d, false, Some(root))))
        .collect()
}

/// Where your samples are kept; every `.wav` here loads at start-up.
pub fn user_dir() -> PathBuf {
    crate::wavetables::user_dir().parent().map(|p| p.join("samples")).unwrap_or_else(|| PathBuf::from("samples"))
}

/// Read a `.wav` (any channel count, mixed to mono) as a sample.
pub fn import(path: &Path) -> Result<Sample, String> {
    let (mono, sr) = crate::wtedit::read_mono(path)?;
    if mono.len() < 64 {
        return Err("file is too short".into());
    }
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Sample".into());
    Ok(Sample::new(&name, sr, &mono, true, None))
}

/// Load every `.wav` in `dir`, sorted by name. Errors are returned per file.
pub fn load_user_samples(dir: &Path) -> (Vec<Arc<Sample>>, Vec<String>) {
    let mut ok = vec![];
    let mut errors = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return (ok, errors) };
    let mut paths: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav"))).collect();
    paths.sort();
    for p in paths.into_iter().take(MAX_USER_SAMPLES) {
        match import(&p) {
            Ok(s) => ok.push(Arc::new(s)),
            Err(e) => errors.push(format!("{}: {e}", p.display())),
        }
    }
    (ok, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_samples_are_tuned_and_clean() {
        let s = factory_samples();
        assert_eq!(s.len(), FACTORY_SAMPLES.len());
        for x in &s {
            assert!(x.len > 48_000 && x.display.len() <= DISPLAY_LEN);
            let peak = (0..x.len).map(|i| x.read(i as f64).abs()).fold(0.0, f32::max);
            assert!((peak - 0.9).abs() < 1e-3, "{}", x.name);
        }
        // the pitched ones really are at their root notes
        for (i, hz) in [(0, 130.81), (2, 110.0)] {
            let d: Vec<f32> = (0..s[i].len).map(|j| s[i].read(j as f64)).collect();
            let got = crate::wtedit::detect_pitch(&d, 48_000.0).unwrap();
            assert!((got / hz - 1.0).abs() < 0.01, "{} {got}", s[i].name);
        }
    }

    #[test]
    fn reads_interpolate_and_wrap() {
        let s = Sample::new("r", 1000.0, &[0.0, 1.0, 0.0, -1.0], true, Some(60.0));
        assert!((s.read(0.5) - 0.45).abs() < 1e-6);
        assert_eq!(s.read(4.0), 0.0);
        assert_eq!(s.read(-0.1), 0.0);
        assert!((s.read_wrap(5.0) - 0.9).abs() < 1e-6);
        assert!((s.read_wrap(-1.0) + 0.9).abs() < 1e-6);
        // just below zero wraps to the very end, which rounds to the start
        let big = Sample::new("b", 48_000.0, &vec![0.5; 960_000], true, Some(60.0));
        assert_eq!((-1e-12f64).rem_euclid(big.len as f64), big.len as f64, "the case being guarded");
        assert!(big.read_wrap(-1e-12) > 0.4, "reads the first sample, not silence");
    }

    #[test]
    fn root_note_is_detected_on_import() {
        let sr = 44_100.0;
        let x: Vec<f32> = (0..44_100).map(|i| (TAU * 220.0 * i as f32 / sr).sin() + 0.3 * (TAU * 440.0 * i as f32 / sr).sin()).collect();
        let s = Sample::new("a3", sr, &x, true, None);
        assert_eq!(s.root, 57.0);
        let long: Vec<f32> = vec![0.1; (sr * 30.0) as usize];
        assert_eq!(Sample::new("l", sr, &long, true, Some(60.0)).len, (sr * MAX_SECONDS) as usize);
    }
}
