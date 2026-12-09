//! Synced LFOs and the arpeggiator follow the host's beat position, which
//! stays exact when the tempo changes (a sample count times the current tempo
//! doesn't).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use terranos::core::{Event, MidiMessage, ProcessSpec, Transport};
use terranos::dsp::{Engine, build_engine, shared::Shared};
use terranos::params::*;

fn set(p: &Params, id: &str, v: f32) {
    p.by_id(id).unwrap_or_else(|| panic!("no parameter {id}")).set(v).unwrap();
}

fn div(name: &str) -> f32 {
    DIVS.iter().position(|(n, _)| *n == name).unwrap() as f32
}

fn engine() -> (Engine, Arc<Params>, Arc<Shared>) {
    let bank = Arc::new(terranos::wavetables::factory_bank().unwrap());
    let params = Arc::new(Params::new(bank.tables.len()).unwrap());
    let shared = Arc::new(Shared::default());
    let mut engine = build_engine(&params, &bank, &shared, None).unwrap();
    engine.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 512, channels: 2 }).unwrap();
    shared.host_clock.store(true, Ordering::Relaxed);
    (engine, params, shared)
}

/// One block at a host position: `beats` disagrees with `sample_position` on
/// purpose (as after a tempo change), so only the beats can give the right answer.
fn block(engine: &mut Engine, tempo: f64, beats: f64, frames: usize, events: &[Event]) {
    engine
        .set_transport(Transport { sample_position: 0, tempo, playing: true, beats: Some(beats) })
        .unwrap();
    let mut buf = vec![0.0f32; frames * 2];
    engine.process(&mut buf, events).unwrap();
}

fn note_on() -> Event {
    Event { frame: 0, message: MidiMessage::NoteOn { channel: 0, note: 60, velocity: 100 } }
}

#[test]
fn a_synced_lfo_is_locked_to_the_song_position() {
    let (mut engine, params, shared) = engine();
    set(&params, "lfo1.shape", 3.0); // rising saw: 2 × phase − 1
    set(&params, "lfo1.sync", 1.0);
    set(&params, "lfo1.div", div("1/4"));
    set(&params, "lfo1.retrig", 0.0);
    let saw = |beat: f64| (2.0 * beat.rem_euclid(1.0) - 1.0) as f32;
    // the value published is the one at the end of the block
    let frames = 480;
    let end = |start: f64, tempo: f64| start + frames as f64 * tempo / 60.0 / 48_000.0;

    block(&mut engine, 140.0, 10.25, frames, &[note_on()]);
    let got = shared.source(SRC_LFO1);
    assert!((got - saw(end(10.25, 140.0))).abs() < 0.02, "at beat 10.25: {got} vs {}", saw(end(10.25, 140.0)));

    // a loop back to the same place gives the same value
    block(&mut engine, 140.0, 33.6, frames, &[]);
    block(&mut engine, 140.0, 10.25, frames, &[]);
    assert!((shared.source(SRC_LFO1) - got).abs() < 0.02);

    // a new note joins the running phase rather than starting its own
    block(&mut engine, 90.0, 7.6, frames, &[Event { frame: 0, message: MidiMessage::NoteOn { channel: 0, note: 64, velocity: 90 } }]);
    assert!((shared.source(SRC_LFO1) - saw(end(7.6, 90.0))).abs() < 0.02);

    // retriggered LFOs still start from zero on each note
    set(&params, "lfo1.retrig", 1.0);
    block(&mut engine, 120.0, 3.9, 64, &[Event { frame: 0, message: MidiMessage::NoteOn { channel: 0, note: 67, velocity: 90 } }]);
    let one_block = (64.0 * 120.0 / 60.0 / 48_000.0) as f32; // beats of 1/4 cycles
    assert!((shared.source(SRC_LFO1) - (2.0 * one_block - 1.0)).abs() < 0.02, "{}", shared.source(SRC_LFO1));
}

#[test]
fn the_arp_steps_on_the_hosts_beat_grid() {
    let (mut engine, params, shared) = engine();
    set(&params, "arp.on", 1.0);
    set(&params, "arp.rate", div("1/16"));
    // just before the 11th sixteenth (beat 2.5) of the song
    block(&mut engine, 120.0, 2.495, 256, &[note_on()]);
    assert_eq!(shared.arp_step(), 10);
}
