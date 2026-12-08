//! Offline rendering (no audio hardware): `terranos --render out.wav [preset]`.

use crate::dsp::{build_engine, shared::Shared};
use crate::params::Params;
use crate::presets;
use crate::wavetables::Bank;
use crate::core::{Event, MidiMessage, ProcessSpec};
use std::sync::Arc;

/// Render a short phrase with the given preset; returns interleaved stereo.
pub fn render_phrase(
    params: &Arc<Params>,
    bank: &Arc<Bank>,
    seconds: f32,
) -> Result<Vec<f32>, Box<dyn std::error::Error>> {
    let sr = 48_000.0;
    let total = (seconds * sr as f32) as usize;
    // a i-vi-IV-V style phrase: chord + melody notes, (start s, len s, note)
    let mut notes: Vec<(f32, f32, u8)> = vec![];
    let chords: [[u8; 3]; 4] = [[57, 60, 64], [53, 57, 60], [48, 52, 55], [55, 59, 62]];
    let bar = seconds / 4.5;
    for (i, c) in chords.iter().enumerate() {
        for n in c {
            notes.push((i as f32 * bar, bar * 0.9, *n));
        }
        notes.push((i as f32 * bar + bar * 0.5, bar * 0.4, c[2] + 12));
    }
    let mut events: Vec<(usize, MidiMessage)> = vec![];
    for (s, l, n) in notes {
        let a = (s * sr as f32) as usize;
        let b = ((s + l) * sr as f32) as usize;
        events.push((
            a,
            MidiMessage::NoteOn {
                channel: 0,
                note: n,
                velocity: 100,
            },
        ));
        events.push((
            b.min(total - 1),
            MidiMessage::NoteOff {
                channel: 0,
                note: n,
                velocity: 0,
            },
        ));
    }
    events.sort_by_key(|e| e.0);
    render_events(params, bank, &events, total)
}

/// Render `total` frames at 48 kHz with sample-positioned MIDI `events`.
pub fn render_events(
    params: &Arc<Params>,
    bank: &Arc<Bank>,
    events: &[(usize, MidiMessage)],
    total: usize,
) -> Result<Vec<f32>, Box<dyn std::error::Error>> {
    let shared = Arc::new(Shared::default());
    let mut engine = build_engine(params, bank, &shared, None)?;
    engine.prepare(ProcessSpec {
        sample_rate: 48_000.0,
        max_block_frames: 256,
        channels: 2,
    })?;
    let mut out = vec![0.0f32; total * 2];
    let mut ei = 0;
    let mut pos = 0;
    let mut evs = Vec::with_capacity(64);
    while pos < total {
        let n = 256.min(total - pos);
        evs.clear();
        while ei < events.len() && events[ei].0 < pos + n {
            evs.push(Event {
                frame: events[ei].0.saturating_sub(pos),
                message: events[ei].1,
            });
            ei += 1;
        }
        engine.process(&mut out[pos * 2..(pos + n) * 2], &evs)?;
        pos += n;
    }
    Ok(out)
}

pub fn render_to_file(
    path: &str,
    preset_name: Option<&str>,
    params: &Arc<Params>,
    bank: &Arc<Bank>,
) -> Result<(), Box<dyn std::error::Error>> {
    let all = presets::factory();
    let preset = match preset_name {
        Some(n) => all
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(n))
            .ok_or_else(|| format!("unknown preset {n:?}"))?,
        None => &all[1],
    };
    presets::apply(params, preset);
    let audio = render_phrase(params, bank, 9.0)?;
    crate::wav::write(path, 48_000, 2, &audio)?;
    let peak = audio.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    println!(
        "Rendered {:?} to {path} ({:.1} s, peak {:.2})",
        preset.name,
        audio.len() as f32 / 96_000.0,
        peak
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::*;
    use crate::wavetables::factory_bank;

    #[test]
    fn every_factory_preset_renders_cleanly() {
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        for p in presets::factory() {
            presets::apply(&params, &p);
            let audio = render_phrase(&params, &bank, 2.5).unwrap();
            assert!(
                audio.iter().all(|x| x.is_finite()),
                "{} produced non-finite audio",
                p.name
            );
            let peak = audio.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            let rms = (audio.iter().map(|x| x * x).sum::<f32>() / audio.len() as f32).sqrt();
            assert!(peak > 0.02, "{} is silent (peak {peak})", p.name);
            assert!(peak <= 1.0, "{} exceeds full scale (peak {peak})", p.name);
            assert!(rms > 0.003, "{} too quiet (rms {rms})", p.name);
        }
    }

    fn onsets(audio: &[f32]) -> Vec<f32> {
        // 5 ms RMS windows; an onset is a jump from quiet to loud
        let win = 240;
        let env: Vec<f32> = audio
            .chunks(win * 2)
            .map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let peak = env.iter().cloned().fold(0.0, f32::max);
        let mut out = vec![];
        let mut armed = true;
        for (i, e) in env.iter().enumerate() {
            if armed && *e > peak * 0.5 {
                out.push(i as f32 * win as f32 / 48_000.0);
                armed = false;
            } else if *e < peak * 0.15 {
                armed = true;
            }
        }
        out
    }

    #[test]
    fn arp_plays_sixteenths_in_time() {
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        for (id, v) in [
            ("arp.on", 1.0),
            ("arp.rate", 12.0),
            ("arp.gate", 0.4),
            ("clock.bpm", 120.0),
            ("amp.a", 0.001),
            ("amp.d", 0.03),
            ("amp.s", 0.0),
            ("amp.r", 0.01),
            ("fx.delay.on", 0.0),
            ("fx.reverb.on", 0.0),
        ] {
            params.by_id(id).unwrap().set(v).unwrap();
        }
        let ev = [
            (
                0,
                MidiMessage::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 100,
                },
            ),
            (
                0,
                MidiMessage::NoteOn {
                    channel: 0,
                    note: 64,
                    velocity: 100,
                },
            ),
            (
                47_000,
                MidiMessage::NoteOff {
                    channel: 0,
                    note: 60,
                    velocity: 0,
                },
            ),
            (
                47_000,
                MidiMessage::NoteOff {
                    channel: 0,
                    note: 64,
                    velocity: 0,
                },
            ),
        ];
        let audio = render_events(&params, &bank, &ev, 72_000).unwrap();
        let on = onsets(&audio);
        // 1/16 at 120 BPM = 125 ms; keys held for ~0.98 s -> 8 steps, then silence
        assert_eq!(on.len(), 8, "{on:?}");
        for (i, t) in on.iter().enumerate() {
            assert!((t - i as f32 * 0.125).abs() < 0.008, "step {i} at {t}");
        }
    }

    #[test]
    fn analog_and_fm_engines_sound_different() {
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        params.fx_on[3].set(0.0).unwrap();
        params.fx_on[4].set(0.0).unwrap();
        params.filt[0].cutoff.set(20_000.0).unwrap();
        let ev = [(
            0,
            MidiMessage::NoteOn {
                channel: 0,
                note: 57,
                velocity: 110,
            },
        )];
        let mut renders = vec![];
        for kind in [ENG_WAVE, ENG_ANALOG, ENG_FM] {
            params.eng[0].kind.set(kind as f32).unwrap();
            params.eng[0].pos.set(0.5).unwrap();
            params.eng[0].warp.set(0.5).unwrap();
            let a = render_events(&params, &bank, &ev, 24_000).unwrap();
            assert!(a.iter().all(|x| x.is_finite()));
            let rms = (a.iter().map(|x| x * x).sum::<f32>() / a.len() as f32).sqrt();
            assert!(rms > 0.02, "engine {kind} too quiet: {rms}");
            renders.push(a);
        }
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let d: f32 = renders[i]
                .iter()
                .zip(&renders[j])
                .map(|(x, y)| (x - y).abs())
                .sum();
            assert!(d > 50.0, "engines {i} and {j} are too similar");
        }
    }

    #[test]
    fn synced_lfo_follows_tempo() {
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        // square LFO on amp: loud/quiet alternating every half cycle of a synced 1/4 (0.5 s at 120)
        for (id, v) in [
            ("lfo1.sync", 1.0),
            ("lfo1.div", 6.0),
            ("lfo1.shape", 4.0),
            ("clock.bpm", 120.0),
            ("fx.delay.on", 0.0),
            ("fx.reverb.on", 0.0),
            ("amp.s", 1.0),
        ] {
            params.by_id(id).unwrap().set(v).unwrap();
        }
        params.amount(SRC_LFO1, D_AMP).set(-1.0).unwrap();
        let ev = [(
            0,
            MidiMessage::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            },
        )];
        let audio = render_events(&params, &bank, &ev, 96_000).unwrap();
        let on = onsets(&audio);
        assert!(on.len() >= 3, "{on:?}");
        let period = on[2] - on[1];
        assert!((period - 0.5).abs() < 0.02, "period {period}");
    }

    #[test]
    fn running_engine_switches_to_an_offered_bank() {
        use crate::dsp::build_engine;
        let factory = factory_bank().unwrap();
        let bank = Arc::new(factory.with_user(vec![]));
        let params = Arc::new(Params::new(bank.factory_count()).unwrap());
        let shared = Arc::new(Shared::default());
        let mut engine = build_engine(&params, &bank, &shared, None).unwrap();
        engine
            .prepare(ProcessSpec {
                sample_rate: 48_000.0,
                max_block_frames: 256,
                channels: 2,
            })
            .unwrap();
        // a one-frame "imported" table: a square wave
        let mut b = crate::wavetables::Builder::new().unwrap();
        let sq: Vec<f32> = (0..crate::wavetables::FRAME_LEN)
            .map(|i| {
                if i < crate::wavetables::FRAME_LEN / 2 {
                    1.0
                } else {
                    -1.0
                }
            })
            .collect();
        let t = b.table("Square Import", &[sq.clone(), sq]).unwrap();
        let bigger = Arc::new(bank.with_user(vec![Arc::new(t)]));
        params.eng[0].table.set(12.0).unwrap();
        assert!(shared.offer_bank(bigger.clone()));
        let mut buf = vec![0.0; 512];
        engine
            .process(
                &mut buf,
                &[Event {
                    frame: 0,
                    message: MidiMessage::NoteOn {
                        channel: 0,
                        note: 60,
                        velocity: 100,
                    },
                }],
            )
            .unwrap();
        // the audio thread took the new bank and handed the old one back
        assert!(shared.bank_in.lock().unwrap().is_none());
        assert!(shared
            .bank_out
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|old| Arc::ptr_eq(old, &bank)));
        shared.collect_garbage();
        assert!(shared.bank_out.lock().unwrap().is_none());
        assert_eq!(
            Arc::strong_count(&bank),
            1,
            "old bank freed on this (UI) thread"
        );
        assert!(buf.iter().any(|x| x.abs() > 0.01));
    }

    #[test]
    fn unusual_sample_rates_work() {
        use crate::dsp::build_engine;
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        for sr in [1_234.567_8, 22_050.0, 384_000.0, 1_234_567.8] {
            let shared = Arc::new(Shared::default());
            let mut engine = build_engine(&params, &bank, &shared, None).unwrap();
            engine.prepare(ProcessSpec { sample_rate: sr, max_block_frames: 512, channels: 2 }).unwrap();
            let mut out = vec![];
            for b in 0..40 {
                let mut buf = vec![0.0; 1024];
                let ev = if b == 0 { vec![Event { frame: 0, message: MidiMessage::NoteOn { channel: 0, note: 60, velocity: 100 } }] } else { vec![] };
                engine.process(&mut buf, &ev).unwrap();
                out.extend(buf);
            }
            assert!(out.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{sr}");
            assert!(out.iter().any(|x| x.abs() > 0.01), "silent at {sr}");
        }
    }

    #[test]
    fn midi_learn_links_a_controller() {
        use crate::dsp::build_engine;
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        let shared = Arc::new(Shared::default());
        let mut engine = build_engine(&params, &bank, &shared, None).unwrap();
        engine.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 256, channels: 2 }).unwrap();
        let cut = params.index_of(&params.filt[0].cutoff).unwrap();
        assert_eq!(shared.learning(), None, "nothing is waiting at start-up");
        let cc = |n: u8, v: u8| Event { frame: 0, message: MidiMessage::ControlChange { channel: 3, controller: n, value: v } };
        let mut buf = vec![0.0; 512];
        // learn: the next controller to move (on any channel) is linked
        shared.start_learn(cut, true);
        engine.process(&mut buf, &[cc(74, 0)]).unwrap();
        assert_eq!(shared.learning(), None);
        assert_eq!(shared.cc_for_param(cut), Some(74));
        assert!((params.filt[0].cutoff.get() - 20.0).abs() < 0.01);
        engine.process(&mut buf, &[cc(74, 127)]).unwrap();
        assert!((params.filt[0].cutoff.get() - 20_000.0).abs() < 1.0);
        engine.process(&mut buf, &[cc(74, 64)]).unwrap();
        let mid = params.filt[0].cutoff.get();
        assert!(mid > 500.0 && mid < 800.0, "log response puts the middle near 640 Hz, got {mid}");
        // relearning the same knob moves it to the new controller; a learned CC 1
        // drives the knob instead of the mod wheel
        shared.start_learn(cut, true);
        engine.process(&mut buf, &[cc(1, 0)]).unwrap();
        assert_eq!(shared.cc_for_param(cut), Some(1));
        assert!(shared.cc_mapping(74).is_none());
        params.wheel.set(0.5).unwrap();
        engine.process(&mut buf, &[cc(1, 127)]).unwrap();
        assert_eq!(params.wheel.get(), 0.5);
        // channel-mode messages can't be learned
        let vol = params.index_of(&params.volume).unwrap();
        shared.start_learn(vol, false);
        engine.process(&mut buf, &[cc(123, 0)]).unwrap();
        assert_eq!(shared.learning(), Some(vol));
        shared.cancel_learn();
        // the map survives a save/load by parameter ID
        let saved = crate::presets::export_midi_map(&params, &shared);
        assert_eq!(saved, vec![crate::presets::MidiMapEntry { cc: 1, param: "f1.cutoff".into(), log: true }]);
        let other = Shared::default();
        crate::presets::import_midi_map(&params, &other, &saved);
        assert_eq!(other.cc_for_param(cut), Some(1));
    }

    /// Render one held note through the engine with settings `set`, in 256-frame
    /// blocks; `between(block)` can change parameters between blocks. Returns mono.
    fn render_note(set: &[(&str, f32)], note: u8, blocks: usize, mut between: impl FnMut(usize, &Params)) -> Vec<f32> {
        use crate::dsp::build_engine;
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        for (id, v) in set {
            params.by_id(id).unwrap_or_else(|| panic!("{id}")).set(*v).unwrap();
        }
        let shared = Arc::new(Shared::default());
        let mut engine = build_engine(&params, &bank, &shared, None).unwrap();
        engine.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 256, channels: 2 }).unwrap();
        let mut out = vec![];
        for b in 0..blocks {
            between(b, &params);
            let mut buf = vec![0.0; 512];
            let ev = if b == 0 { vec![Event { frame: 0, message: MidiMessage::NoteOn { channel: 0, note, velocity: 100 } }] } else { vec![] };
            engine.process(&mut buf, &ev).unwrap();
            out.extend(buf.chunks_exact(2).map(|f| f[0] + f[1]));
        }
        out
    }

    /// Share of energy (dB) that isn't at a harmonic of `f0`: aliasing.
    fn inharmonic_db(x: &[f32], f0: f32) -> f32 {
        use ichos::dsp::{Complex32, Fft as FftProcessor};
        let n = 16_384;
        let seg = &x[x.len() - n..];
        // 4-term Blackman-Harris: sidelobes below −92 dB, so leakage doesn't pose as aliasing
        let w = |i: usize| {
            let t = std::f32::consts::TAU * i as f32 / n as f32;
            0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos()
        };
        let mut buf: Vec<Complex32> = seg.iter().enumerate().map(|(i, v)| Complex32::new(v * w(i), 0.0)).collect();
        FftProcessor::new(n).unwrap().forward(&mut buf).unwrap();
        let bin_hz = 48_000.0 / n as f32;
        let (mut harm, mut other) = (0.0f64, 0.0f64);
        // the audible band (above 16 kHz, decimator transition bands aren't the point)
        for (k, c) in buf.iter().enumerate().take(n / 2).skip(3) {
            let f = k as f32 * bin_hz;
            if f > 16_000.0 {
                break;
            }
            let e = (c.re * c.re + c.im * c.im) as f64;
            let h = (f / f0).round();
            if h >= 1.0 && (f - h * f0).abs() <= 6.0 * bin_hz {
                harm += e;
            } else {
                other += e;
            }
        }
        (10.0 * (other / (harm + other)).log10()) as f32
    }

    #[test]
    fn oversampling_removes_aliasing_from_warp_and_fm() {
        let open = [("f1.cutoff", 20_000.0), ("f1.type", 1.0), ("fx.delay.on", 0.0), ("fx.reverb.on", 0.0), ("amp.s", 1.0)];
        let f0 = 440.0 * 2f32.powf((96.0 - 69.0) / 12.0); // C7, 2093 Hz
        for (name, extra) in [
            ("SYNC warp", vec![("eng1.warp_mode", 2.0), ("eng1.warp", 0.6), ("eng1.pos", 0.66)]),
            ("BEND warp", vec![("eng1.warp_mode", 1.0), ("eng1.warp", 0.8), ("eng1.pos", 0.66)]),
            ("FM", vec![("eng1.type", ENG_FM as f32), ("eng1.fm_ratio", 4.0), ("eng1.warp", 0.7)]),
        ] {
            let at = |q: f32| {
                let mut set: Vec<(&str, f32)> = open.to_vec();
                set.extend(extra.iter().copied());
                set.push(("voice.quality", q));
                inharmonic_db(&render_note(&set, 96, 80, |_, _| {}), f0)
            };
            let (x1, x2, x4) = (at(0.0), at(1.0), at(2.0));
            eprintln!("{name}: aliasing 1× {x1:.1} dB, 2× {x2:.1} dB, 4× {x4:.1} dB");
            assert!(x2 < x1 - 10.0, "{name}: 2× should cut aliasing by >10 dB ({x1:.1} → {x2:.1})");
            assert!(x4 < x2 - 2.0, "{name}: 4× should be cleaner still ({x2:.1} → {x4:.1})");
        }
        // plain wavetables don't need it: oversampling isn't used, and they're clean
        let plain = inharmonic_db(&render_note(&[("f1.cutoff", 20_000.0), ("f1.type", 1.0), ("fx.delay.on", 0.0), ("fx.reverb.on", 0.0), ("eng1.pos", 0.66)], 96, 80, |_, _| {}), f0);
        // (what's left is table interpolation error, not aliasing from warp/FM)
        assert!(plain < -50.0, "band-limited table: {plain:.1} dB");
    }

    /// Aliasing (dB) of engine 1 at C7 with a warp mode, amount and quality.
    fn warp_aliasing(mode: f32, warp: f32, quality: usize) -> f32 {
        let f0 = 440.0 * 2f32.powf((96.0 - 69.0) / 12.0); // C7, 2093 Hz
        let set = [
            ("f1.cutoff", 20_000.0),
            ("f1.type", 1.0),
            ("fx.delay.on", 0.0),
            ("fx.reverb.on", 0.0),
            ("amp.s", 1.0),
            ("eng1.warp_mode", mode),
            ("eng1.warp", warp),
            ("eng1.pos", 0.66),
            ("voice.quality", quality as f32),
        ];
        inharmonic_db(&render_note(&set, 96, 80, |_, _| {}), f0)
    }

    /// Checks a warp mode's aliasing against limits for qualities 1×, 2×, 4×.
    fn check_warp(name: &str, mode: f32, limits: &[(f32, [f32; 3])]) {
        for &(warp, worst) in limits {
            for (q, worst) in worst.into_iter().enumerate() {
                let x = warp_aliasing(mode, warp, q);
                eprintln!("{name} {warp} at quality {q}: aliasing {x:.1} dB");
                assert!(x < worst, "{name} {warp} at quality {q}: aliasing {x:.1} dB (limit {worst})");
            }
        }
    }

    #[test]
    fn hard_sync_is_band_limited() {
        check_warp("SYNC", 2.0, &[(0.6, [-38.0, -58.0, -76.0]), (0.3, [-40.0, -56.0, -58.0])]);
    }

    #[test]
    fn mirror_warp_is_band_limited() {
        check_warp("MIRR", 3.0, &[(0.3, [-43.0, -57.0, -71.0]), (0.7, [-35.0, -51.0, -63.0]), (1.0, [-35.0, -51.0, -61.0])]);
    }

    #[test]
    fn bend_warp_is_band_limited() {
        check_warp("BEND", 1.0, &[(0.3, [-38.0, -45.0, -53.0]), (0.8, [-21.0, -33.0, -42.0])]);
    }

    #[test]
    fn knob_jumps_glide_instead_of_stepping() {
        // a 1 kHz sine with LEVEL jumping 0.1 → 1.0 between blocks: the level
        // should rise over several milliseconds, not in one step
        let set = [("eng1.pos", 0.0), ("eng1.level", 0.1), ("f1.cutoff", 20_000.0), ("fx.delay.on", 0.0), ("fx.reverb.on", 0.0), ("amp.s", 1.0), ("amp.a", 0.001)];
        let x = render_note(&set, 84, 40, |b, p| {
            if b == 20 {
                p.eng[0].level.set(1.0).unwrap();
            }
        });
        // peak per 1 kHz cycle (≈46 samples)
        let peaks: Vec<f32> = x[20 * 256 - 46 * 4..].chunks(46).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect();
        let (lo, hi) = (peaks[1], *peaks.last().unwrap());
        assert!(hi > lo * 8.0, "level rose {lo} → {hi}");
        // the biggest rise in one cycle, as a share of the whole change (a step = 100%)
        let max_step = peaks.windows(2).map(|w| (w[1] - w[0]) / (hi - lo)).fold(0.0f32, f32::max);
        assert!(max_step < 0.2, "no cycle-to-cycle jump: biggest step {:.0}% of the change", max_step * 100.0);
        let t90 = peaks.iter().position(|p| *p > lo + 0.9 * (hi - lo)).unwrap() as f32 * 46.0 / 48.0;
        assert!(t90 > 8.0, "glides over ~10–20 ms, reached 90% after {t90:.1} ms");

        // a cutoff jump 150 Hz → 12 kHz on a 1 kHz tone through LP24
        let set = [("eng1.pos", 0.0), ("f1.cutoff", 150.0), ("fx.delay.on", 0.0), ("fx.reverb.on", 0.0), ("amp.s", 1.0), ("amp.a", 0.001)];
        let x = render_note(&set, 84, 40, |b, p| {
            if b == 20 {
                p.filt[0].cutoff.set(12_000.0).unwrap();
            }
        });
        let peaks: Vec<f32> = x[20 * 256..].chunks(46).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect();
        let hi = *peaks.last().unwrap();
        let t10 = peaks.iter().position(|p| *p > 0.1 * hi).unwrap();
        let t90 = peaks.iter().position(|p| *p > 0.9 * hi).unwrap();
        assert!(t90 > t10 + 2, "cutoff sweeps over several cycles (10%→90% in {} cycles)", t90 - t10);
        assert!(x.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn stolen_voices_fade_instead_of_clicking() {
        use crate::dsp::build_engine;
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        // low sines only: smooth signal, so any click stands out
        for (id, v) in [("eng1.pos", 0.0), ("fx.delay.on", 0.0), ("fx.reverb.on", 0.0), ("amp.s", 1.0), ("amp.a", 0.02), ("amp.velocity", 1.0), ("f1.cutoff", 20_000.0)] {
            params.by_id(id).unwrap().set(v).unwrap();
        }
        let shared = Arc::new(Shared::default());
        let mut engine = build_engine(&params, &bank, &shared, None).unwrap();
        engine.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 256, channels: 2 }).unwrap();
        let on = |n: u8, v: u8| Event { frame: 0, message: MidiMessage::NoteOn { channel: 0, note: n, velocity: v } };
        let mut out = vec![];
        let mut steal_at = 0;
        for b in 0..60 {
            let ev: Vec<Event> = match b {
                0 => (24..40).map(|n| on(n, 127)).collect(), // 16 voices, full velocity
                30 => {
                    steal_at = out.len();
                    vec![on(41, 20)] // the 17th note steals the oldest
                }
                _ => vec![],
            };
            let mut buf = vec![0.0; 512];
            engine.process(&mut buf, &ev).unwrap();
            out.extend(buf.chunks_exact(2).map(|f| f[0]));
        }
        let d2 = |a: &[f32]| a.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0f32, f32::max);
        let before = d2(&out[steal_at - 2000..steal_at]);
        let around = d2(&out[steal_at..steal_at + 2000]);
        assert!(around < before * 3.0, "no click at the steal: curvature {around:.2e} vs {before:.2e} before");
        assert_eq!(shared.voices(), 16);
    }

    #[test]
    fn fm_at_one_to_one_has_no_dc_offset() {
        // carrier and modulator at the same frequency put a sideband at 0 Hz
        let set = [("eng1.type", ENG_FM as f32), ("eng1.fm_ratio", 2.0), ("eng1.warp", 0.3), ("fx.delay.on", 0.0), ("fx.reverb.on", 0.0), ("amp.s", 1.0)];
        let x = render_note(&set, 60, 200, |_, _| {});
        let tail = &x[x.len() / 2..];
        let dc = tail.iter().sum::<f32>() / tail.len() as f32;
        let rms = (tail.iter().map(|v| v * v).sum::<f32>() / tail.len() as f32).sqrt();
        assert!(dc.abs() < rms * 0.01, "DC {dc:.4} vs RMS {rms:.3}");
    }

    #[test]
    fn ladder_filter_plays_cleanly_in_the_engine() {
        let set = [("f1.type", 5.0), ("f1.cutoff", 600.0), ("f1.res", 0.95), ("f1.drive", 0.5), ("eng1.pos", 0.66), ("lfo1.rate", 6.0)];
        let mut x = render_note(&set, 48, 60, |_, _| {});
        // and with the cutoff swept hard by an LFO
        let mut sweep = render_note(&set, 48, 60, |b, p| {
            if b == 0 {
                p.amount(SRC_LFO1, D_CUT[0]).set(1.0).unwrap();
            }
        });
        x.append(&mut sweep);
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 1.5));
        let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        assert!(rms > 0.02, "audible: {rms}");
    }

    #[test]
    fn modulation_matrix_changes_output() {
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        params.eng[0].table.set(1.0).unwrap();
        let a = render_phrase(&params, &bank, 1.0).unwrap();
        params
            .amount(crate::params::SRC_LFO1, crate::params::D_POS[0])
            .set(1.0)
            .unwrap();
        params.lfo[0].rate.set(3.0).unwrap();
        let b = render_phrase(&params, &bank, 1.0).unwrap();
        let diff: f32 = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum();
        assert!(diff > 1.0);
    }

    #[test]
    fn mseg_shapes_a_note_as_loop_and_envelope() {
        use crate::dsp::build_engine;
        use crate::mseg::{presets, Shape};
        use crate::params::{D_LEVEL, SRC_MSEG};
        let bank = Arc::new(factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        // MSEG 2 loops a square every 0.2 s and gates engine 1's level
        let sq = presets().into_iter().find(|p| p.0 == "Square").unwrap().1;
        sq.store(&params.mseg[1]);
        params.mseg[1].time.set(0.2).unwrap();
        params.eng[0].level.set(0.0).unwrap();
        params.amount(SRC_MSEG + 1, D_LEVEL[0]).set(1.0).unwrap();
        // MSEG 1 stays a one-shot: a 0.1 s ramp up that then holds
        Shape::from_points(&[(0.0, 0.0, 0.0), (1.0, 1.0, 0.0)]).store(&params.mseg[0]);
        params.mseg[0].time.set(0.1).unwrap();
        let shared = Arc::new(Shared::default());
        let mut engine = build_engine(&params, &bank, &shared, None).unwrap();
        engine.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 240, channels: 2 }).unwrap();
        let mut rms = vec![];
        let mut held = vec![];
        for b in 0..200 {
            let mut buf = vec![0.0; 480];
            let ev = if b == 0 { vec![Event { frame: 0, message: MidiMessage::NoteOn { channel: 0, note: 57, velocity: 100 } }] } else { vec![] };
            engine.process(&mut buf, &ev).unwrap();
            rms.push((buf.iter().map(|x| x * x).sum::<f32>() / 480.0).sqrt());
            held.push(shared.source(SRC_MSEG));
        }
        // 5 ms blocks: the square is high for blocks 0..20 of each 40
        let on: f32 = (45..55).map(|b| rms[b]).sum();
        let off: f32 = (65..75).map(|b| rms[b]).sum();
        assert!(on > 10.0 * off.max(1e-6), "on {on} off {off}");
        let on2: f32 = (125..135).map(|b| rms[b]).sum();
        assert!(on2 > 10.0 * off.max(1e-6), "loops: {on2}");
        assert!((held[10] - 0.55).abs() < 0.06, "ramp {}", held[10]);
        assert!((held[150] - 1.0).abs() < 1e-6, "holds at the end");
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn sampler_plays_at_pitch_and_stops_or_loops() {
        // Plucked String is an A2 (MIDI 45); play A3: an octave up
        let base = [("eng1.type", 3.0), ("eng1.smp_mode", 0.0), ("eng1.sample", 2.0), ("eng1.root", 45.0), ("f1.cutoff", 20_000.0), ("amp.r", 0.01)];
        let out = render_note(&base, 57, 40, |_, _| {});
        let hz = crate::wtedit::detect_pitch(&out[2_000..], 48_000.0).unwrap();
        assert!((hz / 220.0 - 1.0).abs() < 0.01, "{hz}");
        // Glass Bell (2.5 s) an octave up lasts 1.25 s; then silence unless looped
        let bell = [("eng1.type", 3.0), ("eng1.smp_mode", 0.0), ("eng1.sample", 1.0), ("eng1.root", 60.0), ("f1.cutoff", 20_000.0), ("fx.delay.on", 0.0), ("fx.reverb.on", 0.0)];
        let once = render_note(&bell, 72, 300, |_, _| {});
        assert!(rms(&once[24_000..48_000]) > 1e-3);
        assert!(rms(&once[66_000..72_000]) < 1e-6, "stopped at the end: {}", rms(&once[66_000..72_000]));
        let mut looped = bell.to_vec();
        looped.push(("eng1.smp_loop", 1.0));
        let lp = render_note(&looped, 72, 300, |_, _| {});
        assert!(rms(&lp[66_000..72_000]) > 1e-4, "loops");
    }

    #[test]
    fn granular_keeps_pitch_and_level_while_stretching() {
        // Vox Choir is a C3 (48); play C4; scan at quarter speed = 4× stretch
        let set = [("eng1.type", 3.0), ("eng1.smp_mode", 1.0), ("eng1.sample", 0.0), ("eng1.root", 48.0), ("eng1.pos", 0.2), ("eng1.warp", 0.5), ("eng1.spray", 0.05), ("f1.cutoff", 20_000.0)];
        let out = render_note(&set, 60, 300, |_, _| {});
        let hz = crate::wtedit::detect_pitch(&out[9_600..], 48_000.0).unwrap();
        assert!((hz / 261.63 - 1.0).abs() < 0.02, "{hz}");
        let levels: Vec<f32> = out[9_600..].chunks(2_400).map(rms).collect();
        let (lo, hi) = levels.iter().fold((f32::MAX, 0.0f32), |(a, b), x| (a.min(*x), b.max(*x)));
        assert!(lo > 0.01 && hi / lo < 4.0, "steady: {lo} {hi}");
        assert!(out.iter().all(|x| x.is_finite() && x.abs() < 4.0));
        // frozen (scan 0, no spray) and dense: still clean
        let mut frozen = set.to_vec();
        frozen.extend([("eng1.scan", 0.0), ("eng1.spray", 0.0), ("eng1.density", 200.0), ("eng1.warp", 1.0), ("eng1.jitter", 1.0)]);
        let f = render_note(&frozen, 60, 100, |_, _| {});
        assert!(f.iter().all(|x| x.is_finite() && x.abs() < 4.0) && rms(&f[9_600..]) > 0.01);
    }

    /// Like `render_events`, but mono and with the telemetry kept.
    fn run_events(params: &Arc<Params>, events: &[(usize, MidiMessage)], total: usize) -> (Vec<f32>, Arc<Shared>) {
        use crate::dsp::build_engine;
        let bank = Arc::new(factory_bank().unwrap());
        let shared = Arc::new(Shared::default());
        let mut engine = build_engine(params, &bank, &shared, None).unwrap();
        engine.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 256, channels: 2 }).unwrap();
        let mut out = vec![];
        let mut ei = 0;
        let mut pos = 0;
        while pos < total {
            let n = 256.min(total - pos);
            let mut evs = vec![];
            while ei < events.len() && events[ei].0 < pos + n {
                evs.push(Event { frame: events[ei].0 - pos, message: events[ei].1 });
                ei += 1;
            }
            let mut buf = vec![0.0; n * 2];
            engine.process(&mut buf, &evs).unwrap();
            out.extend(buf.chunks(2).map(|f| f[0] + f[1]));
            pos += n;
        }
        (out, shared)
    }

    fn mpe_params(on: bool) -> Arc<Params> {
        let p = Arc::new(Params::new(12).unwrap());
        p.mpe.set(on as u8 as f32).unwrap();
        p.by_id("f1.cutoff").unwrap().set(20_000.0).unwrap();
        p.by_id("fx.delay.on").unwrap().set(0.0).unwrap();
        p.by_id("fx.reverb.on").unwrap().set(0.0).unwrap();
        p.by_id("amp.r").unwrap().set(0.005).unwrap();
        p
    }

    fn on(ch: u8, note: u8) -> MidiMessage {
        MidiMessage::NoteOn { channel: ch, note, velocity: 100 }
    }

    /// 14-bit bend for `st` semitones with a ±`range` range.
    fn bend(ch: u8, st: f32, range: f32) -> MidiMessage {
        MidiMessage::PitchBend { channel: ch, value: (8192.0 + st / range * 8192.0).round().min(16383.0) as u16 }
    }

    #[test]
    fn mpe_bends_one_note_without_touching_the_others() {
        let p = mpe_params(true);
        // A3 on channel 2 bent up 12 semitones (±48 range) → A4
        let (out, _) = run_events(&p, &[(0, bend(1, 12.0, 48.0)), (0, on(1, 57))], 24_000);
        let hz = crate::wtedit::detect_pitch(&out[4_800..], 48_000.0).unwrap();
        assert!((hz / 440.0 - 1.0).abs() < 0.01, "{hz}");
        // a bend on channel 3 leaves the note on channel 2 alone
        let (out, _) = run_events(&p, &[(0, on(1, 57)), (0, bend(2, 12.0, 48.0))], 24_000);
        let hz = crate::wtedit::detect_pitch(&out[4_800..], 48_000.0).unwrap();
        assert!((hz / 220.0 - 1.0).abs() < 0.01, "{hz}");
        // without MPE every channel's bend is the global ±2 bend
        let off = mpe_params(false);
        let (out, _) = run_events(&off, &[(0, on(1, 57)), (0, bend(2, 2.0, 2.0))], 24_000);
        let hz = crate::wtedit::detect_pitch(&out[4_800..], 48_000.0).unwrap();
        assert!((hz / 246.94 - 1.0).abs() < 0.01, "{hz}");
    }

    #[test]
    fn mpe_pressure_slide_and_note_off_are_per_channel() {
        let p = mpe_params(true);
        let ev = [
            (0, on(1, 60)),
            (0, on(2, 60)),
            (256, MidiMessage::ChannelPressure { channel: 2, value: 127 }),
            (256, MidiMessage::ControlChange { channel: 2, controller: 74, value: 64 }),
            (256, MidiMessage::ChannelPressure { channel: 1, value: 20 }),
            (512, MidiMessage::NoteOff { channel: 1, note: 60, velocity: 0 }),
        ];
        let (_, sh) = run_events(&p, &ev, 9_600);
        // the last-played voice (channel 3) shows its own pressure and slide
        assert!((sh.source(SRC_AFTER) - 1.0).abs() < 1e-6);
        assert!((sh.source(SRC_SLIDE) - 64.0 / 127.0).abs() < 1e-6);
        // only the note on channel 2 was released
        assert_eq!(sh.voices(), 1);
    }

    #[test]
    fn host_note_expressions_and_poly_aftertouch() {
        use crate::core::{NoteExpression, NoteTarget};
        let p = mpe_params(false);
        let t = NoteTarget { note_id: -1, channel: -1, key: 57 };
        let ev = [
            (0, on(0, 57)),
            (0, MidiMessage::NoteExpression { target: t, expression: NoteExpression::Tuning, value: 12.0 }),
            (0, MidiMessage::NoteExpression { target: t, expression: NoteExpression::Timbre, value: 0.25 }),
            (0, MidiMessage::PolyPressure { channel: 0, note: 57, value: 127 }),
        ];
        let (out, sh) = run_events(&p, &ev, 24_000);
        let hz = crate::wtedit::detect_pitch(&out[4_800..], 48_000.0).unwrap();
        assert!((hz / 440.0 - 1.0).abs() < 0.01, "{hz}");
        assert!((sh.source(SRC_SLIDE) - 0.25).abs() < 1e-6);
        assert!((sh.source(SRC_AFTER) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn chord_memory_plays_and_learns_without_the_arp() {
        let p = mpe_params(false);
        p.arp.chord_mem.set(1.0).unwrap();
        let (_, sh) = run_events(&p, &[(0, on(0, 60))], 2_400);
        assert_eq!(sh.voices(), 3, "a triad from one key");
        // releasing the key releases the whole chord
        let (_, sh) = run_events(&p, &[(0, on(0, 60)), (512, MidiMessage::NoteOff { channel: 0, note: 60, velocity: 0 })], 9_600);
        assert_eq!(sh.voices(), 0);
        // learn: play a minor chord, let go → stored and switched on
        let q = mpe_params(false);
        let bank = Arc::new(factory_bank().unwrap());
        let shared = Arc::new(Shared::default());
        shared.start_chord_learn(true);
        let mut engine = crate::dsp::build_engine(&q, &bank, &shared, None).unwrap();
        engine.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 256, channels: 2 }).unwrap();
        let mut buf = vec![0.0; 512];
        let ev: Vec<Event> = [50u8, 53, 57].iter().map(|&n| Event { frame: 0, message: on(0, n) }).collect();
        engine.process(&mut buf, &ev).unwrap();
        let off: Vec<Event> = [50u8, 53, 57].iter().map(|&n| Event { frame: 0, message: MidiMessage::NoteOff { channel: 0, note: n, velocity: 0 } }).collect();
        engine.process(&mut buf, &off).unwrap();
        assert!(!shared.chord_learning());
        assert_eq!(q.arp.chord.get() as u32, 0b1000_1001);
        assert_eq!(q.arp.chord_mem.get(), 1.0);
    }

    #[test]
    fn random_sounds_are_playable() {
        let bank = Arc::new(factory_bank().unwrap());
        for seed in 0..16u32 {
            let p = Arc::new(Params::new(bank.tables.len()).unwrap());
            crate::presets::randomise(&p, &bank, seed);
            let (out, _) = run_events(&p, &[(0, on(0, 60)), (0, on(0, 64)), (0, on(0, 67))], 96_000);
            let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(out.iter().all(|x| x.is_finite()), "seed {seed}");
            // loudest 50 ms (a pluck may have died away by the end)
            let loud = out.chunks(2_400).map(rms).fold(0.0f32, f32::max);
            assert!(loud > 0.03, "seed {seed} is too quiet: {loud}");
            assert!(peak < 3.0, "seed {seed} peak {peak}");
        }
    }

    /// Every factory preset makes sound at a sensible level, with nothing
    /// broken; the drones and pads keep sounding while the key is held.
    #[test]
    fn factory_presets_play_at_sane_levels() {
        let bank = Arc::new(factory_bank().unwrap());
        let mut bad = vec![];
        for pr in crate::presets::factory() {
            let p = Arc::new(Params::new(bank.tables.len()).unwrap());
            crate::presets::apply_with_bank(&p, &bank, &pr);
            // a held two-note chord for 6 s (A2 + E3)
            let (out, _) = run_events(&p, &[(0, on(0, 45)), (0, on(0, 52))], 288_000);
            let win: Vec<f32> = out.chunks(4_800).map(rms).collect();
            let loud = win.iter().cloned().fold(0.0f32, f32::max);
            let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            let end = win[win.len() - 5..].iter().sum::<f32>() / 5.0;
            if std::env::var("PRESET_LEVELS").is_ok() {
                eprintln!("{:<18} {:<8} loudest {loud:.3}  end {end:.3}  peak {peak:.2}", pr.name, pr.category);
            }
            if !out.iter().all(|x| x.is_finite()) {
                bad.push(format!("{}: not finite", pr.name));
            }
            if loud < 0.08 {
                bad.push(format!("{} is too quiet: {loud:.3}", pr.name));
            }
            if loud > 0.5 || peak > 1.5 {
                bad.push(format!("{} is too loud: {loud:.3}, peak {peak:.2}", pr.name));
            }
            if pr.tags.iter().any(|t| t == "drone" || t == "ambient") && end < 0.3 * loud {
                bad.push(format!("{} fades while held: {end:.3} of {loud:.3}", pr.name));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
