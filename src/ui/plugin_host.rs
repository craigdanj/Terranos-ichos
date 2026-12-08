//! The interface's view of a [`Terranos`](crate::plugin::Terranos) instance,
//! used by the plugin editor and (wrapped) by the desktop app.

use super::Host;
use crate::core::MidiMessage;
use crate::dsp::TapConsumer;
use crate::plugin::Handles;
use crate::wavetables::Bank;
use std::sync::Arc;

pub struct PluginHost {
    pub handles: Handles,
    tap: Option<TapConsumer>,
    /// Tempo comes from a plugin host (false in the desktop app).
    pub hosted: bool,
}

impl PluginHost {
    pub fn new(handles: Handles, hosted: bool) -> Self {
        Self { handles, tap: None, hosted }
    }
}

impl Host for PluginHost {
    fn note_on(&mut self, note: u8, velocity: u8) {
        self.handles.send(MidiMessage::NoteOn { channel: 0, note, velocity: velocity.clamp(1, 127) });
    }
    fn note_off(&mut self, note: u8) {
        self.handles.send(MidiMessage::NoteOff { channel: 0, note, velocity: 0 });
    }
    fn pitch_bend(&mut self, value: f32) {
        let v = ((value.clamp(-1.0, 1.0) + 1.0) * 8191.5) as u16;
        self.handles.send(MidiMessage::PitchBend { channel: 0, value: v.min(16383) });
    }
    fn panic(&mut self) {
        self.handles.send(MidiMessage::AllNotesOff);
    }
    fn tap(&mut self) -> Option<&mut TapConsumer> {
        // a newly prepared engine brings a new tap
        if let Ok(mut slot) = self.handles.tap.try_lock()
            && let Some(t) = slot.take()
        {
            self.tap = Some(t);
        }
        self.tap.as_mut()
    }
    fn sample_rate(&self) -> f64 {
        self.handles.sample_rate()
    }
    fn set_bank(&mut self, bank: Arc<Bank>) {
        if let Ok(mut b) = self.handles.bank.lock() {
            *b = bank;
        }
    }
    fn host_clock(&self) -> bool {
        self.hosted
    }
}
