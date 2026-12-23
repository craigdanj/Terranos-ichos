//! Stereo ping-pong delay with a damped feedback path.
//!
//! Ichos's [`StereoDelay`] makes the echoes. This adds tempo sync, the tone
//! control on the first echo as well as the repeats, Terranos's dry/wet
//! balance, and modulation through the effects rack.

use super::shared::Shared;
use crate::params::{div_seconds, P};
use crate::core::{AudioBuffer, AudioProcessor, Error, ProcessContext, ProcessSpec};
use ichos::dsp::{DelaySettings, StereoDelay};
use std::f32::consts::TAU;
use std::sync::Arc;

/// Longest delay (synced divisions at slow tempos are capped here).
pub const MAX_SECONDS: f32 = 4.0;
/// How long the time takes to glide most of the way to a new setting.
const GLIDE_MS: f32 = 41.7;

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
    echo: StereoDelay,
    prepared: bool,
    sr: f32,
    /// The tone control's low-pass on the way in.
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
            echo: StereoDelay::default(),
            prepared: false,
            sr: 48_000.0,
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

    /// The tone control's cutoff in Hz.
    fn cutoff(&self) -> f32 {
        800.0 * 20f32.powf(self.tone.get().clamp(0.0, 1.0))
    }

    /// Passes the knobs on to the delay.
    fn update(&mut self) {
        let settings = DelaySettings {
            time_ms: self.seconds().max(1e-6) * 1_000.0,
            feedback: self.feedback.get().clamp(0.0, 0.95),
            tone_hz: self.cutoff(),
            // each repeat swaps sides, wherever the input starts
            cross: 1.0,
            spread: self.spread.get().clamp(0.0, 1.0),
            level: 1.0,
        };
        // fails only for a setting that isn't a number: keep the last ones
        let _ = self.echo.set(&settings);
    }
}

impl AudioProcessor for PingPong {
    fn prepare(&mut self, spec: ProcessSpec) -> Result<(), Error> {
        self.sr = spec.sample_rate as f32;
        self.echo.set_glide_ms(GLIDE_MS);
        self.echo.prepare(spec.sample_rate, MAX_SECONDS);
        self.prepared = true;
        self.reset();
        Ok(())
    }
    fn reset(&mut self) {
        self.update();
        self.echo.reset();
        self.damp = [0.0; 2];
    }
    fn process(&mut self, buffer: &mut AudioBuffer<'_>, _: &ProcessContext<'_>) {
        if !self.prepared {
            return;
        }
        self.update();
        let ch = buffer.channels();
        let mix = self.mix.get().clamp(0.0, 1.0);
        let step = 1.0 - (-TAU * self.cutoff() / self.sr).exp();
        for f in buffer.samples_mut().chunks_exact_mut(ch) {
            let dry = [f[0], f[ch.min(2) - 1]];
            for (low, x) in self.damp.iter_mut().zip(dry) {
                let x = if x.is_finite() { x } else { 0.0 };
                *low += (x - *low) * step;
            }
            let wet = self.echo.echoes(self.damp[0], self.damp[1]);
            f[0] = dry[0] * (1.0 - mix * 0.5) + wet[0] * mix;
            if ch > 1 {
                f[1] = dry[1] * (1.0 - mix * 0.5) + wet[1] * mix;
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
    /// of a plain buffer. The delay must stay sound there.
    #[test]
    fn delays_survive_reads_that_wrap_to_the_buffer_end() {
        let ctx = ProcessContext { events: &[], transport: Transport::default() };
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for ms in [1.0f32, 2.0, 5.0, 10.0, 250.0] {
                let ms = f32::from_bits(ms.to_bits() + 1);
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
