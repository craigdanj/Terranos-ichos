//! UI-side analysis of the audio tap: spectrum, scope, vectorscope, meters.

use crate::dsp::{shared::Shared, TapConsumer};
use ichos::dsp::{Complex32, Fft as FftProcessor};
use std::f32::consts::TAU;

const HISTORY: usize = 4096;
const FFT: usize = 2048;
pub const SPECTRUM_BINS: usize = 160;

pub struct Analysis {
    ring: Vec<[f32; 2]>,
    write: usize,
    fft: Option<FftProcessor>,
    window: Vec<f32>,
    scratch: Vec<Complex32>,
    /// Log-spaced magnitudes 0..=1 (20 Hz – 20 kHz), smoothed.
    pub spectrum: Vec<f32>,
    pub peak: [f32; 2],
    pub hold: [f32; 2],
    hold_age: [f32; 2],
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            ring: vec![[0.0; 2]; HISTORY],
            write: 0,
            fft: FftProcessor::new(FFT).ok(),
            window: (0..FFT)
                .map(|i| 0.5 - 0.5 * (TAU * i as f32 / FFT as f32).cos())
                .collect(),
            scratch: vec![Complex32::default(); FFT],
            spectrum: vec![0.0; SPECTRUM_BINS],
            peak: [0.0; 2],
            hold: [0.0; 2],
            hold_age: [0.0; 2],
        }
    }
}

fn db_norm(x: f32) -> f32 {
    ((20.0 * x.max(1e-9).log10() + 72.0) / 72.0).clamp(0.0, 1.0)
}

impl Analysis {
    pub fn update(
        &mut self,
        tap: Option<&mut TapConsumer>,
        shared: &Shared,
        sample_rate: f64,
        dt: f32,
    ) {
        if let Some(t) = tap {
            while let Ok(f) = t.pop() {
                self.ring[self.write] = f;
                self.write = (self.write + 1) % HISTORY;
            }
        }
        // meters: fast attack, ~20 dB/s fall, 1.5 s peak hold
        let (l, r) = shared.take_peaks();
        for (i, v) in [l, r].into_iter().enumerate() {
            let n = db_norm(v);
            self.peak[i] = n.max(self.peak[i] - dt * 0.35);
            if n >= self.hold[i] {
                self.hold[i] = n;
                self.hold_age[i] = 0.0;
            } else {
                self.hold_age[i] += dt;
                if self.hold_age[i] > 1.5 {
                    self.hold[i] = (self.hold[i] - dt * 0.5).max(self.peak[i]);
                }
            }
        }
        let Some(fft) = &mut self.fft else { return };
        for i in 0..FFT {
            let f = self.ring[(self.write + HISTORY - FFT + i) % HISTORY];
            self.scratch[i] = Complex32::new((f[0] + f[1]) * 0.5 * self.window[i], 0.0);
        }
        if fft.forward(&mut self.scratch).is_err() {
            return;
        }
        let sr = sample_rate as f32;
        let norm = 2.0 / (FFT as f32 * 0.5);
        for (b, out) in self.spectrum.iter_mut().enumerate() {
            let f0 = 20.0 * 1000f32.powf(b as f32 / SPECTRUM_BINS as f32);
            let f1 = 20.0 * 1000f32.powf((b + 1) as f32 / SPECTRUM_BINS as f32);
            let k0 = ((f0 / sr * FFT as f32) as usize).clamp(1, FFT / 2 - 1);
            let k1 = ((f1 / sr * FFT as f32) as usize).clamp(k0 + 1, FFT / 2);
            let m = self.scratch[k0..k1]
                .iter()
                .map(|c| c.norm())
                .fold(0.0, f32::max)
                * norm;
            // +3 dB/oct tilt so pink-ish material looks flat
            let tilt = (f0 / 1000.0).max(0.02).sqrt();
            let v = db_norm(m * tilt);
            *out = if v > *out {
                v
            } else {
                *out + (v - *out) * (dt * 8.0).min(1.0)
            };
        }
    }

    /// Most recent `n` mono samples, oldest first.
    pub fn scope(&self, n: usize) -> Vec<f32> {
        // align to a rising zero crossing for a stable picture
        let back = n + 512;
        let start = (self.write + HISTORY - back) % HISTORY;
        let mut offset = 0;
        for i in 0..511 {
            let a = self.ring[(start + i) % HISTORY];
            let b = self.ring[(start + i + 1) % HISTORY];
            if a[0] + a[1] <= 0.0 && b[0] + b[1] > 0.0 {
                offset = i;
                break;
            }
        }
        (0..n)
            .map(|i| {
                let f = self.ring[(start + offset + i) % HISTORY];
                (f[0] + f[1]) * 0.5
            })
            .collect()
    }

    /// Most recent `n` stereo pairs for the vectorscope.
    pub fn pairs(&self, n: usize) -> Vec<(f32, f32)> {
        (0..n)
            .map(|i| {
                let f = self.ring[(self.write + HISTORY - n + i) % HISTORY];
                (f[0] * 1.6, f[1] * 1.6)
            })
            .collect()
    }
}
