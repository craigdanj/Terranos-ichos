//! Audio graph: `TerranosSynth → FxRack (eight effects, user-ordered) → Master`.

pub mod arp;
pub mod delay;
pub mod fx;
pub mod parts;
pub mod shared;
pub mod synth;

use crate::params::{Params, P};
use crate::wavetables::Bank;
use shared::Shared;
use crate::core::{
    AudioBuffer, AudioProcessor, Error, Event, ProcessContext, ProcessSpec, SmoothedValue,
    Transport,
};
use std::sync::Arc;
use synth::TerranosSynth;

/// Stereo frames copied to the UI for the scope / spectrum.
pub type TapProducer = rtrb::Producer<[f32; 2]>;
pub type TapConsumer = rtrb::Consumer<[f32; 2]>;

/// Volume, safety clip, peak metering and the UI tap.
struct Master {
    volume: P,
    smooth: SmoothedValue,
    shared: Arc<Shared>,
    tap: Option<TapProducer>,
    sample_rate: f32,
}

impl AudioProcessor for Master {
    fn prepare(&mut self, spec: ProcessSpec) -> Result<(), Error> {
        self.smooth = SmoothedValue::new(self.volume.get(), (spec.sample_rate * 0.02) as usize);
        self.sample_rate = spec.sample_rate as f32;
        Ok(())
    }
    fn reset(&mut self) {}
    fn process(&mut self, buffer: &mut AudioBuffer<'_>, _: &ProcessContext<'_>) {
        let ch = buffer.channels();
        let v = self.volume.get();
        self.smooth.set_target(v * v);
        let (mut pl, mut pr) = (0.0f32, 0.0f32);
        for f in buffer.samples_mut().chunks_exact_mut(ch) {
            let g = self.smooth.next_value();
            for s in f.iter_mut() {
                // gentle soft-clip above ~-3 dBFS so stacked voices can't hard-clip harshly
                let x = *s * g;
                *s = if x.abs() < 0.7 {
                    x
                } else {
                    x.signum() * (0.7 + 0.3 * ((x.abs() - 0.7) / 0.3).tanh())
                };
            }
            let (l, r) = (f[0], f[ch.min(2) - 1]);
            pl = pl.max(l.abs());
            pr = pr.max(r.abs());
            if let Some(t) = &mut self.tap {
                let _ = t.push([l, r]);
            }
        }
        self.shared.add_peak(pl, pr);
        // the synth marked the start of this block; it runs first in the graph
        self.shared.block_finished(buffer.frames(), self.sample_rate);
    }
}

/// The whole instrument: synth → effects → master, on interleaved audio.
pub struct Engine {
    synth: TerranosSynth,
    fx: fx::FxRack,
    master: Master,
    spec: Option<ProcessSpec>,
    transport: Transport,
}

impl Engine {
    pub fn prepare(&mut self, spec: ProcessSpec) -> Result<(), Error> {
        self.spec = None;
        let spec = spec.validate()?;
        self.synth.prepare(spec)?;
        self.fx.prepare(spec)?;
        self.master.prepare(spec)?;
        self.spec = Some(spec);
        self.transport.sample_position = 0;
        self.transport.beats = self.transport.beats.map(|_| 0.0);
        Ok(())
    }

    pub fn reset(&mut self) {
        self.synth.reset();
        self.fx.reset();
        self.master.reset();
        self.transport.sample_position = 0;
        self.transport.beats = self.transport.beats.map(|_| 0.0);
    }

    pub fn set_transport(&mut self, transport: Transport) -> Result<(), Error> {
        if !transport.tempo.is_finite() || transport.tempo <= 0.0 {
            return Err(Error::InvalidParameter);
        }
        self.transport = transport;
        Ok(())
    }

    pub fn latency_frames(&self) -> usize {
        self.fx.latency_frames()
    }

    /// Renders one block in place (interleaved). `events` must be sorted by
    /// frame and within the block. On error the block is silenced.
    pub fn process(&mut self, data: &mut [f32], events: &[Event]) -> Result<(), Error> {
        let Some(spec) = self.spec else {
            data.fill(0.0);
            return Err(Error::NotPrepared);
        };
        let mut buffer = match AudioBuffer::new(data, spec.channels) {
            Ok(b) => b,
            Err(e) => {
                data.fill(0.0);
                return Err(e);
            }
        };
        let ctx = ProcessContext { events, transport: self.transport };
        self.synth.process(&mut buffer, &ctx);
        self.fx.process(&mut buffer, &ctx);
        self.master.process(&mut buffer, &ctx);
        let frames = buffer.frames();
        self.transport.sample_position += frames as u64;
        // keep the beat position moving too, for callers that set it once
        if self.transport.playing {
            let beats = frames as f64 * self.transport.tempo / 60.0 / spec.sample_rate;
            self.transport.beats = self.transport.beats.map(|b| b + beats);
        }
        Ok(())
    }
}

/// Build a fresh, unprepared engine. FX reuse the app's parameter handles so
/// state survives device restarts.
pub fn build_engine(
    params: &Arc<Params>,
    bank: &Arc<Bank>,
    shared: &Arc<Shared>,
    tap: Option<TapProducer>,
) -> Result<Engine, Error> {
    Ok(Engine {
        synth: TerranosSynth::new(params.clone(), bank.clone(), shared.clone()),
        fx: fx::FxRack::new(params, shared)?,
        master: Master {
            volume: params.volume.clone(),
            smooth: SmoothedValue::new(0.5, 960),
            shared: shared.clone(),
            tap,
            sample_rate: 48_000.0,
        },
        spec: None,
        transport: Transport::default(),
    })
}
