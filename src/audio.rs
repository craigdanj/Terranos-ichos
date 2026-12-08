//! Audio and MIDI plumbing.
//!
//! * **Live** — Soniclaw's `OutputHost` owns the engine on the device callback.
//! * **Preview** — when no output device can be opened, the same engine runs on
//!   a paced background thread so the UI (scopes, modulation, voices) still
//!   works; the audio is discarded.
//!
//! The UI and the MIDI-input thread each send notes through a [`NoteSink`].

use crate::dsp::{build_engine, shared::Shared, TapConsumer};
use crate::params::Params;
use crate::wavetables::Bank;
use crate::core::{Event, MidiMessage, ProcessSpec};
use soniclaw::device::{event_channel, EventSender, OutputHost, Telemetry};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const BLOCK: usize = 256;

/// Where notes go: the live device queue or the preview thread.
pub enum NoteSink {
    Live(EventSender),
    Preview(rtrb::Producer<MidiMessage>),
    None,
}

impl NoteSink {
    pub fn send(&mut self, m: MidiMessage) {
        match self {
            NoteSink::Live(s) => {
                s.send(m);
            }
            NoteSink::Preview(p) => {
                let _ = p.push(m);
            }
            NoteSink::None => {}
        }
    }
}

struct Preview {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub struct Audio {
    params: Arc<Params>,
    bank: Arc<Bank>,
    pub shared: Arc<Shared>,
    host: Option<OutputHost>,
    preview: Option<Preview>,
    pub ui: NoteSink,
    /// Shared with the MIDI callback thread; swapped on restart.
    midi: Arc<Mutex<NoteSink>>,
    midi_conn: Option<soniclaw::midi::native::Connection>,
    pub midi_port: Option<usize>,
    pub tap: Option<TapConsumer>,
    pub device: Option<usize>,
    pub status: String,
    pub live: bool,
    pub sample_rate: f64,
}

impl Audio {
    pub fn new(params: Arc<Params>, bank: Arc<Bank>, shared: Arc<Shared>) -> Self {
        Self {
            params,
            bank,
            shared,
            host: None,
            preview: None,
            ui: NoteSink::None,
            midi: Arc::new(Mutex::new(NoteSink::None)),
            midi_conn: None,
            midi_port: None,
            tap: None,
            device: None,
            status: String::new(),
            live: false,
            sample_rate: 48_000.0,
        }
    }

    /// Use `bank` for engines built from now on (the running engine is told
    /// separately through `Shared`).
    pub fn set_bank(&mut self, bank: Arc<Bank>) {
        self.bank = bank;
    }

    pub fn output_devices() -> Vec<String> {
        OutputHost::devices().unwrap_or_default()
    }

    pub fn midi_ports() -> Vec<String> {
        soniclaw::midi::native::input_ports().unwrap_or_default()
    }

    /// (Re)start audio on `device` (None = system default). Falls back to preview.
    pub fn start(&mut self, device: Option<usize>, allow_live: bool) {
        self.stop();
        self.device = device;
        let (tap_tx, tap_rx) = rtrb::RingBuffer::new(16_384);
        self.tap = Some(tap_rx);
        if allow_live {
            let telemetry = Arc::new(Telemetry::default());
            let (ui_tx, ui_rx) = event_channel(512, telemetry.clone());
            let (midi_tx, midi_rx) = event_channel(1024, telemetry.clone());
            match build_engine(&self.params, &self.bank, &self.shared, Some(tap_tx)) {
                Ok(engine) => {
                    match OutputHost::start(engine, device, BLOCK, vec![ui_rx, midi_rx], telemetry)
                    {
                        Ok(host) => {
                            self.status =
                                format!("{} · {} Hz", host.device_name, host.spec.sample_rate);
                            self.sample_rate = host.spec.sample_rate;
                            self.host = Some(host);
                            self.ui = NoteSink::Live(ui_tx);
                            *self.midi.lock().unwrap_or_else(|e| e.into_inner()) =
                                NoteSink::Live(midi_tx);
                            self.live = true;
                            return;
                        }
                        Err(e) => self.status = format!("No audio output ({e}) — preview mode"),
                    }
                }
                Err(e) => self.status = format!("Engine error: {e:?}"),
            }
            // tap producer was consumed by the failed engine; make a new pair
            let (tx, rx) = rtrb::RingBuffer::new(16_384);
            self.tap = Some(rx);
            self.start_preview(tx);
        } else {
            self.status = "Preview mode (audio disabled)".into();
            self.start_preview(tap_tx);
        }
    }

    fn start_preview(&mut self, tap: crate::dsp::TapProducer) {
        let Ok(mut engine) = build_engine(&self.params, &self.bank, &self.shared, Some(tap)) else {
            return;
        };
        let sr = 48_000.0;
        if engine
            .prepare(ProcessSpec {
                sample_rate: sr,
                max_block_frames: BLOCK,
                channels: 2,
            })
            .is_err()
        {
            return;
        }
        self.sample_rate = sr;
        let (ui_tx, mut ui_rx) = rtrb::RingBuffer::<MidiMessage>::new(512);
        let (midi_tx, mut midi_rx) = rtrb::RingBuffer::<MidiMessage>::new(1024);
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("terranos-preview".into())
            .spawn(move || {
                let mut buf = vec![0.0f32; BLOCK * 2];
                let mut events: Vec<Event> = Vec::with_capacity(256);
                let block = Duration::from_secs_f64(BLOCK as f64 / sr);
                let mut next = Instant::now();
                while !s2.load(Ordering::Relaxed) {
                    events.clear();
                    while let Ok(m) = ui_rx.pop() {
                        events.push(Event {
                            frame: 0,
                            message: m,
                        });
                    }
                    while let Ok(m) = midi_rx.pop() {
                        events.push(Event {
                            frame: 0,
                            message: m,
                        });
                    }
                    events.truncate(256);
                    let _ = engine.process(&mut buf, &events);
                    next += block;
                    let now = Instant::now();
                    if next > now {
                        std::thread::sleep(next - now);
                    } else {
                        next = now;
                    }
                }
            })
            .ok();
        self.ui = NoteSink::Preview(ui_tx);
        *self.midi.lock().unwrap_or_else(|e| e.into_inner()) = NoteSink::Preview(midi_tx);
        self.preview = Some(Preview { stop, thread });
        self.live = false;
    }

    pub fn stop(&mut self) {
        self.host = None;
        self.preview = None;
        self.ui = NoteSink::None;
        *self.midi.lock().unwrap_or_else(|e| e.into_inner()) = NoteSink::None;
        self.live = false;
    }

    /// Connect hardware MIDI input `port` (None disconnects).
    pub fn connect_midi(&mut self, port: Option<usize>) -> Result<(), String> {
        self.midi_conn = None;
        self.midi_port = None;
        let Some(port) = port else { return Ok(()) };
        let sink = self.midi.clone();
        let conn = soniclaw::midi::native::connect_input(port, move |m| {
            // MIDI thread only; the audio thread never touches this lock.
            if let Ok(mut s) = sink.lock() {
                s.send(m);
            }
        })
        .map_err(|e| e.to_string())?;
        self.midi_conn = Some(conn);
        self.midi_port = Some(port);
        Ok(())
    }

    pub fn note_on(&mut self, note: u8, velocity: u8) {
        self.ui.send(MidiMessage::NoteOn {
            channel: 0,
            note,
            velocity: velocity.clamp(1, 127),
        });
    }
    pub fn note_off(&mut self, note: u8) {
        self.ui.send(MidiMessage::NoteOff {
            channel: 0,
            note,
            velocity: 0,
        });
    }
    pub fn pitch_bend(&mut self, v: f32) {
        let value = ((v.clamp(-1.0, 1.0) + 1.0) * 8191.5) as u16;
        self.ui.send(MidiMessage::PitchBend {
            channel: 0,
            value: value.min(16383),
        });
    }
    pub fn panic(&mut self) {
        self.ui.send(MidiMessage::AllNotesOff);
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.stop();
    }
}
