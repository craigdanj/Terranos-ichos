//! The audio thread must never allocate or free memory: an allocation can
//! take a lock or wait on the operating system, and a late audio block is an
//! audible click.
//!
//! This test installs a counting global allocator that only counts on the
//! thread under test while a flag is set, then drives the whole engine through
//! every feature that runs in the audio thread: polyphony and voice stealing,
//! all engine types (wavetable, analog, FM, sampler and granular), oversampling,
//! the modulation matrix with MSEGs, every effect in a reordered chain with
//! effect modulation, the arpeggiator with scale and chord memory, MPE and
//! note expressions, MIDI learn, host transport, and a wavetable-bank swap.

use terranos::core::{Event, MidiMessage, NoteExpression, NoteTarget, ProcessSpec, Transport};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use terranos::dsp::{build_engine, shared::Shared};
use terranos::params::*;

struct Counting;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static FREES: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static WATCH: Cell<bool> = const { Cell::new(false) };
}

fn watching() -> bool {
    WATCH.try_with(|w| w.get()).unwrap_or(false)
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if watching() {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if watching() {
            FREES.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if watching() {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if watching() {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

fn set(p: &Params, id: &str, v: f32) {
    p.by_id(id).unwrap_or_else(|| panic!("no parameter {id}")).set(v).unwrap();
}

fn note(ch: u8, n: u8, on: bool) -> MidiMessage {
    if on {
        MidiMessage::NoteOn { channel: ch, note: n, velocity: 100 }
    } else {
        MidiMessage::NoteOff { channel: ch, note: n, velocity: 0 }
    }
}

/// Run `blocks` blocks; `events(i)` gives each block's MIDI. Returns
/// (allocations, frees) made while processing.
fn run(engine: &mut terranos::dsp::Engine, blocks: usize, frames: usize, mut events: impl FnMut(usize) -> Vec<Event>) -> (usize, usize) {
    let mut buf = vec![0.0f32; frames * 2];
    let (a0, f0) = (ALLOCS.load(Ordering::Relaxed), FREES.load(Ordering::Relaxed));
    for i in 0..blocks {
        // build the event list before watching: the host owns that memory
        let ev = events(i);
        WATCH.with(|w| w.set(true));
        engine.process(&mut buf, &ev).unwrap();
        WATCH.with(|w| w.set(false));
        assert!(buf.iter().all(|x| x.is_finite()), "block {i}");
        drop(ev);
    }
    (ALLOCS.load(Ordering::Relaxed) - a0, FREES.load(Ordering::Relaxed) - f0)
}

#[test]
fn the_audio_thread_never_allocates() {
    // the counter itself works
    let before = ALLOCS.load(Ordering::Relaxed);
    WATCH.with(|w| w.set(true));
    let v = std::hint::black_box(vec![1u8; 64]);
    WATCH.with(|w| w.set(false));
    drop(v);
    assert_eq!(ALLOCS.load(Ordering::Relaxed), before + 1, "allocation counter is broken");

    let bank = Arc::new(terranos::wavetables::factory_bank().unwrap());
    let params = Arc::new(Params::new(bank.tables.len()).unwrap());
    let shared = Arc::new(Shared::default());
    // everything switched on: two engines, all effects, oversampling, warps
    set(&params, "eng2.on", 1.0);
    set(&params, "eng1.warp_mode", 2.0);
    set(&params, "eng1.unison", 7.0);
    set(&params, "voice.quality", 2.0);
    set(&params, "noise.level", 0.1);
    for i in 0..NFX {
        params.fx_on[i].set(1.0).unwrap();
    }
    params.move_fx(FX_COMP, 0);
    params.fx_mod_assign(FX_FILTER, 1);
    params.amount(SRC_LFO1, D_FX[0]).set(0.4).unwrap();
    params.amount(SRC_MSEG, D_CUT[0]).set(0.5).unwrap();
    params.amount(SRC_MSEG + 1, D_POS[1]).set(0.5).unwrap();
    params.amount(SRC_SLIDE, D_WARP[0]).set(0.3).unwrap();
    set(&params, "mseg2.mode", 1.0);
    set(&params, "lfo1.sync", 1.0);
    set(&params, "fx.delay.sync", 1.0);

    let mut engine = build_engine(&params, &bank, &shared, None).unwrap();
    // preparing may allocate (buffers, delay lines): that happens off the audio thread
    engine.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 512, channels: 2 }).unwrap();
    // warm up once so lazily-created statics (the CPU clock) exist
    run(&mut engine, 2, 256, |_| vec![]);

    let mut report = vec![];
    let mut check = |name: &str, r: (usize, usize)| report.push(format!("{name}: {} allocations, {} frees", r.0, r.1));

    // 1. chords, 20 notes on 16 voices (stealing), pitch bend, wheel, aftertouch
    let r = run(&mut engine, 200, 256, |i| {
        let mut ev = vec![];
        if i % 10 == 0 {
            for k in 0..5u8 {
                ev.push(Event { frame: k as usize * 7, message: note(0, 48 + (i as u8 / 10 * 3 + k * 4) % 40, true) });
            }
        }
        if i % 10 == 6 {
            for k in 0..5u8 {
                ev.push(Event { frame: 3, message: note(0, 48 + (i as u8 / 10 * 3 + k * 4) % 40, false) });
            }
        }
        ev.push(Event { frame: 100, message: MidiMessage::PitchBend { channel: 0, value: (8192 + (i * 50) % 4000) as u16 } });
        ev.push(Event { frame: 120, message: MidiMessage::ControlChange { channel: 0, controller: 1, value: (i % 128) as u8 } });
        ev.push(Event { frame: 140, message: MidiMessage::ChannelPressure { channel: 0, value: (i % 128) as u8 } });
        ev
    });
    check("wavetable chords, stealing, controllers", r);
    assert!(shared.voices() > 0, "notes are sounding");

    // 2. every engine type, the sampler and granular player
    for (kind, mode) in [(ENG_ANALOG, 0.0), (ENG_FM, 0.0), (ENG_SAMPLE, 0.0), (ENG_SAMPLE, 1.0)] {
        set(&params, "eng1.type", kind as f32);
        set(&params, "eng2.type", kind as f32);
        set(&params, "eng1.smp_mode", mode);
        set(&params, "eng1.smp_loop", 1.0);
        set(&params, "eng1.density", 200.0);
        let r = run(&mut engine, 60, 256, |i| match i {
            0 => (0..8).map(|k| Event { frame: 0, message: note(0, 40 + k * 5, true) }).collect(),
            40 => (0..8).map(|k| Event { frame: 0, message: note(0, 40 + k * 5, false) }).collect(),
            _ => vec![],
        });
        check(&format!("engine type {kind} mode {mode}"), r);
    }
    set(&params, "eng1.type", ENG_WAVE as f32);
    set(&params, "eng2.type", ENG_WAVE as f32);

    // 3. the arpeggiator with a scale, chord memory, latch and swing, following a host clock
    set(&params, "arp.on", 1.0);
    set(&params, "arp.rate", 14.0);
    set(&params, "arp.scale", 2.0);
    set(&params, "arp.chord_mem", 1.0);
    set(&params, "arp.swing", 0.6);
    set(&params, "arp.mode", 3.0);
    let r = run(&mut engine, 300, 128, |i| {
        match i {
            0 => vec![Event { frame: 0, message: note(0, 57, true) }, Event { frame: 0, message: note(0, 60, true) }],
            250 => vec![Event { frame: 0, message: note(0, 57, false) }, Event { frame: 0, message: note(0, 60, false) }],
            _ => vec![],
        }
    });
    check("arpeggiator", r);
    engine.set_transport(Transport { sample_position: 0, tempo: 133.0, playing: true, beats: Some(0.0) }).unwrap();
    shared.host_clock.store(true, Ordering::Relaxed);
    let r = run(&mut engine, 100, 333, |i| if i == 0 { vec![Event { frame: 5, message: note(0, 50, true) }] } else { vec![] });
    check("arpeggiator on a host clock, odd block size", r);
    shared.host_clock.store(false, Ordering::Relaxed);
    set(&params, "arp.on", 0.0);

    // 4. chord memory without the arp, then MPE and host note expressions
    let r = run(&mut engine, 40, 256, |i| match i {
        0 => vec![Event { frame: 0, message: note(0, 62, true) }],
        20 => vec![Event { frame: 0, message: note(0, 62, false) }],
        _ => vec![],
    });
    check("chord memory", r);
    set(&params, "arp.chord_mem", 0.0);
    set(&params, "mpe.on", 1.0);
    let r = run(&mut engine, 120, 256, |i| {
        let ch = (1 + i % 15) as u8;
        let mut ev = vec![
            Event { frame: 0, message: MidiMessage::PitchBend { channel: ch, value: 9000 } },
            Event { frame: 0, message: MidiMessage::ChannelPressure { channel: ch, value: 90 } },
            Event { frame: 0, message: MidiMessage::ControlChange { channel: ch, controller: 74, value: 70 } },
            Event { frame: 1, message: note(ch, 50 + (i % 30) as u8, i % 2 == 0) },
            Event { frame: 2, message: MidiMessage::PolyPressure { channel: ch, note: 50, value: 60 } },
        ];
        ev.push(Event {
            frame: 3,
            message: MidiMessage::NoteExpression { target: NoteTarget { note_id: -1, channel: -1, key: 50 }, expression: NoteExpression::Tuning, value: 0.5 },
        });
        ev
    });
    check("MPE and note expressions", r);
    set(&params, "mpe.on", 0.0);

    // 5. MIDI learn completing on the audio thread, then a learned controller moving
    shared.start_learn(params.all.iter().position(|p| p.info().id == "f1.cutoff").unwrap(), true);
    let r = run(&mut engine, 20, 256, |i| vec![Event { frame: 0, message: MidiMessage::ControlChange { channel: 0, controller: 21, value: (i * 6) as u8 } }]);
    check("MIDI learn", r);

    // 6. a new wavetable bank arriving from the UI (the old one goes back to be freed there)
    let bank2 = Arc::new(bank.with_user(vec![]));
    shared.offer_bank(bank2);
    let r = run(&mut engine, 20, 256, |i| if i == 0 { vec![Event { frame: 0, message: note(0, 60, true) }] } else { vec![] });
    check("bank swap", r);
    shared.collect_garbage();

    // 7. panic and all-notes-off
    let r = run(&mut engine, 10, 256, |i| if i == 0 { vec![Event { frame: 0, message: MidiMessage::ControlChange { channel: 0, controller: 123, value: 0 } }] } else { vec![] });
    check("all notes off", r);

    let bad: Vec<&String> = report.iter().filter(|l| !l.ends_with(": 0 allocations, 0 frees")).collect();
    assert!(bad.is_empty(), "the audio thread touched the allocator:\n{}", report.join("\n"));
}
