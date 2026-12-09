//! Terranos as an Ichos [`Plugin`]: one type for the desktop app (through an
//! Ichos `Session`), the CLAP, VST3 and LV2 plugins, and offline rendering.
//!
//! The engine works on interleaved stereo; this converts host events and
//! transport, renders, and copies into the host's planar buffers.

use crate::core::{Event, MidiMessage, ProcessSpec, Transport};
use crate::dsp::shared::Shared;
use crate::dsp::{Engine, TapConsumer, build_engine};
use crate::params::Params;
use crate::presets::{self, Preset};
use crate::wavetables::Bank;
use ichos::params::Param;
use ichos::{
    Buffer, Plugin, PluginInfo, PluginState, ProcessConfig, ProcessContext, ProcessStatus, Tail,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Most notes queued from the interface between two blocks.
const UI_NOTES: usize = 512;
/// Most events handed to the engine per block.
const MAX_EVENTS: usize = 2048;

/// Everything the interface shares with the audio side. Cheap to clone.
#[derive(Clone)]
pub struct Handles {
    pub params: Arc<Params>,
    pub shared: Arc<Shared>,
    /// The bank new engines use (the interface swaps it after an import).
    pub bank: Arc<Mutex<Arc<Bank>>>,
    /// Notes from the on-screen and computer keyboards.
    pub notes: Arc<Mutex<rtrb::Producer<MidiMessage>>>,
    /// The scope tap of the newest engine, collected by the interface.
    pub tap: Arc<Mutex<Option<TapConsumer>>>,
    pub sample_rate: Arc<AtomicU64>,
    pub preset_name: Arc<Mutex<String>>,
}

impl Handles {
    pub fn send(&self, m: MidiMessage) {
        if let Ok(mut tx) = self.notes.lock() {
            let _ = tx.push(m);
        }
    }

    pub fn sample_rate(&self) -> f64 {
        f64::from_bits(self.sample_rate.load(Ordering::Relaxed))
    }

    pub fn bank(&self) -> Arc<Bank> {
        self.bank.lock().map(|b| b.clone()).unwrap_or_else(|e| e.into_inner().clone())
    }
}

/// The host-facing parameter list.
pub struct HostParams(pub Arc<Params>);

impl ichos::params::Params for HostParams {
    fn list(&self) -> Vec<&dyn Param> {
        self.0.all.iter().map(|p| &**p as &dyn Param).collect()
    }
}

pub struct Terranos {
    handles: Handles,
    host_params: Arc<HostParams>,
    notes_rx: rtrb::Consumer<MidiMessage>,
    engine: Option<Engine>,
    scratch: Vec<f32>,
    events: Vec<Event>,
}

/// The factory wavetables are built once per process and shared.
fn shared_bank() -> Arc<Bank> {
    static BANK: OnceLock<Arc<Bank>> = OnceLock::new();
    BANK.get_or_init(|| match crate::wavetables::load_bank() {
        Ok((bank, _)) => bank,
        Err(_) => Arc::new(crate::wavetables::factory_bank().expect("factory wavetables")),
    })
    .clone()
}

impl Default for Terranos {
    fn default() -> Self {
        let bank = shared_bank();
        let params = Arc::new(Params::new(bank.factory_count()).expect("valid parameters"));
        let this = Self::new(params, bank);
        // a fresh instance starts on the Init sound, as the app does
        if let Some(init) = presets::factory().first() {
            presets::apply_with_bank(&this.handles.params, &this.handles.bank(), init);
        }
        this
    }
}

impl Terranos {
    pub fn new(params: Arc<Params>, bank: Arc<Bank>) -> Self {
        let (tx, rx) = rtrb::RingBuffer::new(UI_NOTES);
        let handles = Handles {
            params: params.clone(),
            shared: Arc::new(Shared::default()),
            bank: Arc::new(Mutex::new(bank)),
            notes: Arc::new(Mutex::new(tx)),
            tap: Arc::new(Mutex::new(None)),
            sample_rate: Arc::new(AtomicU64::new(48_000f64.to_bits())),
            preset_name: Arc::new(Mutex::new("Init".into())),
        };
        Self {
            host_params: Arc::new(HostParams(params)),
            handles,
            notes_rx: rx,
            engine: None,
            scratch: Vec::new(),
            events: Vec::with_capacity(MAX_EVENTS),
        }
    }

    pub fn handles(&self) -> Handles {
        self.handles.clone()
    }
}

impl Plugin for Terranos {
    const INFO: PluginInfo = PluginInfo {
        name: "Terranos",
        vendor: "Terranos",
        id: "audio.terranos.synth",
        version: env!("CARGO_PKG_VERSION"),
        note_expressions: true,
        ..PluginInfo::instrument()
    };
    type Params = HostParams;

    fn params(&self) -> Arc<HostParams> {
        self.host_params.clone()
    }

    fn prepare(&mut self, config: &ProcessConfig) -> bool {
        let h = &self.handles;
        let (tap_tx, tap_rx) = rtrb::RingBuffer::new(16_384);
        let Ok(mut engine) = build_engine(&h.params, &h.bank(), &h.shared, Some(tap_tx)) else {
            return false;
        };
        let spec = ProcessSpec {
            sample_rate: config.sample_rate,
            max_block_frames: config.max_block_frames,
            channels: 2,
        };
        if engine.prepare(spec).is_err() {
            return false;
        }
        if let Ok(mut t) = h.tap.lock() {
            *t = Some(tap_rx);
        }
        h.sample_rate.store(config.sample_rate.to_bits(), Ordering::Relaxed);
        self.scratch = vec![0.0; config.max_block_frames * 2];
        self.engine = Some(engine);
        true
    }

    fn reset(&mut self) {
        if let Some(e) = self.engine.as_mut() {
            e.reset();
        }
    }

    fn process(&mut self, buffer: &mut Buffer<'_, '_>, ctx: &mut ProcessContext<'_>) -> ProcessStatus {
        let frames = buffer.frames();
        let Some(engine) = self.engine.as_mut() else {
            buffer.clear();
            return ProcessStatus::Normal;
        };
        if frames * 2 > self.scratch.len() {
            buffer.clear();
            return ProcessStatus::Error("block larger than prepared");
        }
        self.events.clear();
        while let Ok(m) = self.notes_rx.pop() {
            if self.events.len() < MAX_EVENTS / 2 {
                self.events.push(Event { frame: 0, message: m });
            }
        }
        for e in ctx.events {
            if self.events.len() == MAX_EVENTS {
                break;
            }
            if let Some(message) = MidiMessage::from_ichos(e.kind) {
                let frame = (e.time as usize).min(frames.saturating_sub(1));
                self.events.push(Event { frame, message });
            }
        }
        // the queued interface notes sit at frame 0, so the list stays sorted

        // the host's tempo and song position drive synced LFOs, the delay and the arp
        let t = ctx.transport;
        self.handles.shared.host_clock.store(t.tempo.is_some(), Ordering::Relaxed);
        let tempo = t.tempo.filter(|x| x.is_finite() && *x > 0.0).unwrap_or(120.0);
        let position = match (t.position_samples, t.position_beats) {
            (Some(s), _) => s.max(0) as u64,
            (None, Some(b)) => (b.max(0.0) * 60.0 / tempo * ctx.sample_rate) as u64,
            _ => 0,
        };
        let _ = engine.set_transport(Transport {
            sample_position: position,
            tempo,
            playing: t.playing || t.tempo.is_none(),
            beats: t.position_beats,
        });

        let data = &mut self.scratch[..frames * 2];
        if engine.process(data, &self.events).is_err() {
            data.fill(0.0);
        }
        let channels = buffer.channel_count();
        for c in 0..channels {
            let out = buffer.channel_mut(c);
            let src = c.min(1);
            for (i, s) in out.iter_mut().enumerate() {
                *s = data[i * 2 + src];
            }
        }
        ProcessStatus::Normal
    }

    fn tail(&self) -> Tail {
        Tail::Infinite
    }

    fn latency_samples(&self) -> u32 {
        self.engine.as_ref().map_or(0, |e| e.latency_frames() as u32)
    }

    fn state(&mut self) -> Option<Arc<dyn PluginState>> {
        Some(Arc::new(SavedSound(self.handles.clone())))
    }

    #[cfg(feature = "plugin")]
    fn editor(&mut self) -> Option<Box<dyn ichos::Editor>> {
        Some(crate::ui::plugin_editor::create(self.handles.clone()))
    }
}

/// The saved form of an instance in a host project: the whole sound as
/// preset JSON (imported tables by name) plus MIDI-learn links.
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    format: String,
    version: u32,
    preset_name: String,
    sound: Preset,
    #[serde(default)]
    midi_map: Vec<presets::MidiMapEntry>,
}

struct SavedSound(Handles);

impl PluginState for SavedSound {
    fn save(&self) -> Vec<u8> {
        let h = &self.0;
        let name = h.preset_name.lock().map(|n| n.clone()).unwrap_or_default();
        let saved = Saved {
            format: "terranos".into(),
            version: 1,
            sound: presets::capture(&h.params, &h.bank(), &name),
            preset_name: name,
            midi_map: presets::export_midi_map(&h.params, &h.shared),
        };
        serde_json::to_vec(&saved).unwrap_or_default()
    }

    fn load(&self, data: &[u8]) -> bool {
        let Ok(saved) = serde_json::from_slice::<Saved>(data) else {
            return false;
        };
        if saved.format != "terranos" {
            return false;
        }
        let h = &self.0;
        presets::apply_with_bank(&h.params, &h.bank(), &saved.sound);
        presets::import_midi_map(&h.params, &h.shared, &saved.midi_map);
        if let Ok(mut n) = h.preset_name.lock() {
            *n = saved.preset_name;
        }
        true
    }
}

#[cfg(feature = "plugin")]
ichos::clap::export_clap!(Terranos);
#[cfg(feature = "plugin")]
ichos::vst3::export_vst3!(Terranos);
#[cfg(feature = "plugin")]
ichos::lv2::export_lv2!(Terranos);

#[cfg(test)]
mod tests {
    use super::*;
    use ichos::{EventKind, OfflineRender, render_offline};

    #[test]
    fn plays_notes_and_restores_state() {
        let mut synth = Terranos::default();
        let handles = synth.handles();
        let note = |time, on| {
            ichos::Event::new(
                time,
                if on {
                    EventKind::NoteOn { channel: 0, key: 60, velocity: 0.8, note_id: 1 }
                } else {
                    EventKind::NoteOff { channel: 0, key: 60, velocity: 0.0, note_id: 1 }
                },
            )
        };
        let events = [note(100, true), note(20_000, false)];
        let out = render_offline(
            &mut synth,
            &OfflineRender {
                sample_rate: 48_000.0,
                block_frames: 256,
                frames: 24_000,
                events: &events,
                input: &[],
                sidechain: &[],
                ..Default::default()
            },
        );
        let peak = out.audio.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.01 && peak < 1.5, "peak {peak}");

        let state = SavedSound(handles.clone());
        let saved = state.save();
        let cutoff = handles.params.by_id("f1.cutoff").unwrap();
        let before = cutoff.get();
        cutoff.set(before * 0.5).unwrap();
        assert!(state.load(&saved));
        assert_eq!(cutoff.get(), before);
    }
}
