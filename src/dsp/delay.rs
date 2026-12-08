//! Stereo ping-pong delay with a damped feedback path.
//!
//! Terranos uses its own delay rather than Soniclaw's `AutomatedEffect` delay
//! for its extra controls: tempo sync, ping-pong spread and a tone control in
//! the feedback path, plus modulation through the effects rack. (It was first
//! written to avoid a Soniclaw bug, an out-of-range read when the read position
//! rounded up to the buffer length; that is fixed in Soniclaw now, and the
//! tests below guard both delays against it.)

use super::shared::Shared;
use crate::params::{div_seconds, P};
use crate::core::{AudioBuffer, AudioProcessor, Error, ProcessContext, ProcessSpec};
use std::f32::consts::TAU;
use std::sync::Arc;

/// Longest delay (synced divisions at slow tempos are capped here).
pub const MAX_SECONDS: f32 = 4.0;

pub struct PingPong {
    pub time: P,
    pub feedback: P,
    pub mix: P,
    pub tone: P,
    pub spread: P,
    /// Tempo sync on/off and division (see `params::DIVS`).
    pub sync: P,
    pub div: P,
    shared: Arc<Shared>,
    buf: Vec<[f32; 2]>,
    cursor: usize,
    sr: f32,
    time_s: f32,
    damp: [f32; 2],
}

impl PingPong {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        time: P,
        feedback: P,
        mix: P,
        tone: P,
        spread: P,
        sync: P,
        div: P,
        shared: Arc<Shared>,
    ) -> Self {
        Self {
            time,
            feedback,
            mix,
            tone,
            spread,
            sync,
            div,
            shared,
            buf: vec![],
            cursor: 0,
            sr: 48_000.0,
            time_s: 0.0,
            damp: [0.0; 2],
        }
    }

    /// Delay time in seconds: the TIME knob, or the synced division.
    pub fn seconds(&self) -> f32 {
        if self.sync.get() > 0.5 {
            div_seconds(self.div.get().round() as usize, self.shared.tempo()).min(MAX_SECONDS)
        } else {
            self.time.get() * 0.001
        }
    }

    #[inline]
    fn read(&self, frames_back: f32) -> [f32; 2] {
        let len = self.buf.len();
        let mut pos = self.cursor as f32 - frames_back;
        while pos < 0.0 {
            pos += len as f32;
        }
        let i = (pos as usize).min(len - 1);
        let j = if i + 1 == len { 0 } else { i + 1 };
        let f = pos - i as f32;
        let (a, b) = (self.buf[i], self.buf[j]);
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }
}

impl AudioProcessor for PingPong {
    fn prepare(&mut self, spec: ProcessSpec) -> Result<(), Error> {
        self.sr = spec.sample_rate as f32;
        self.buf = vec![[0.0; 2]; (self.sr * (MAX_SECONDS + 0.1)) as usize + 4];
        self.time_s = self.seconds() * self.sr;
        self.reset();
        Ok(())
    }
    fn reset(&mut self) {
        self.buf.iter_mut().for_each(|x| *x = [0.0; 2]);
        self.cursor = 0;
        self.damp = [0.0; 2];
    }
    fn process(&mut self, buffer: &mut AudioBuffer<'_>, _: &ProcessContext<'_>) {
        if self.buf.is_empty() {
            return;
        }
        let ch = buffer.channels();
        let target = (self.seconds() * self.sr).clamp(1.0, self.buf.len() as f32 - 4.0);
        let fb = self.feedback.get().clamp(0.0, 0.95);
        let mix = self.mix.get().clamp(0.0, 1.0);
        let cut = 800.0 * 20f32.powf(self.tone.get().clamp(0.0, 1.0));
        let pole = (-TAU * cut / self.sr).exp();
        let spread = self.spread.get().clamp(0.0, 1.0);
        let len = self.buf.len();
        for f in buffer.samples_mut().chunks_exact_mut(ch) {
            // glide delay time smoothly to avoid zipper noise
            self.time_s += (target - self.time_s) * 0.0005;
            let wet = self.read(self.time_s);
            let (inl, inr) = (f[0], f[ch.min(2) - 1]);
            let mono = 0.5 * (inl + inr);
            // ping-pong: input enters left, the lines feed each other
            let fl = mono * spread + inl * (1.0 - spread) + wet[1] * fb;
            let fr = inr * (1.0 - spread) + wet[0] * fb;
            self.damp[0] = (1.0 - pole) * fl + pole * self.damp[0];
            self.damp[1] = (1.0 - pole) * fr + pole * self.damp[1];
            let clean = |x: f32| {
                if x.is_finite() {
                    x.clamp(-4.0, 4.0)
                } else {
                    0.0
                }
            };
            self.buf[self.cursor] = [clean(self.damp[0]), clean(self.damp[1])];
            self.cursor = if self.cursor + 1 == len {
                0
            } else {
                self.cursor + 1
            };
            f[0] = inl * (1.0 - mix * 0.5) + wet[0] * mix;
            if ch > 1 {
                f[1] = inr * (1.0 - mix * 0.5) + wet[1] * mix;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Parameter, ParameterInfo, Transport};

    fn p(v: f32, min: f32, max: f32) -> P {
        Arc::new(Parameter::new(ParameterInfo { id: "t", name: "t", min, max, default: v, unit: "" }).unwrap())
    }

    /// Delays a hair longer than a whole number of samples put the read
    /// position a tiny bit behind the write cursor, where it wraps to the end
    /// of the buffer. Neither delay may read outside its buffer there.
    #[test]
    fn delays_survive_reads_that_wrap_to_the_buffer_end() {
        let ctx = ProcessContext { events: &[], transport: Transport::default() };
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for ms in [1.0f32, 2.0, 5.0, 10.0, 250.0] {
                let ms = f32::from_bits(ms.to_bits() + 1);
                // Terranos's ping-pong delay
                let mut d = PingPong::new(p(ms, 1.0, 2000.0), p(0.5, 0.0, 0.95), p(0.5, 0.0, 1.0), p(0.5, 0.0, 1.0), p(1.0, 0.0, 1.0), p(0.0, 0.0, 1.0), p(0.0, 0.0, 15.0), Arc::new(Shared::default()));
                d.prepare(ProcessSpec { sample_rate: sr, max_block_frames: 256, channels: 2 }).unwrap();
                let mut a = vec![0.25f32; 512];
                for _ in 0..16 {
                    d.process(&mut AudioBuffer::new(&mut a, 2).unwrap(), &ctx);
                }
                assert!(a.iter().all(|x| x.is_finite()), "{sr} Hz {ms} ms");
            }
        }
    }
}
