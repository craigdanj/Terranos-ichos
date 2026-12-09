//! The Terranos voice engine: 16 voices × 2 wavetable engines (up to 7 unison
//! oscillators each) + noise → 2 filters → amp, with a 13 × 14 modulation matrix.
//!
//! Real-time rules: nothing here allocates, locks or does I/O in `process`.
//! Parameters are read once per block and smoothed (≈8 ms) so knob moves glide;
//! modulation is evaluated every 32 frames and every control value is ramped
//! sample by sample between those points, so nothing steps ("zipper" noise).
//! Oscillators run 2× or 4× oversampled when an engine warps or does FM.

use super::arp::{Arp, ArpCfg, ArpEvent};
use super::parts::*;
use super::shared::Shared;
use crate::params::*;
use crate::wavetables::Bank;
use crate::core::{
    AudioBuffer, AudioProcessor, Error, MidiMessage, ProcessContext, ProcessSpec,
};
use ichos::dsp::{Downsampler, Phase};
use std::sync::Arc;

pub const VOICES: usize = 16;
/// Peak FM index (radians) at full FM amount.
const FM_DEPTH: f32 = 8.0;
const UNISON: usize = 7;
/// Highest oscillator oversampling factor (`voice.quality` 2).
const MAX_OVERSAMPLING: usize = 4;
const SUB: usize = 32;
/// Knob smoothing time constant (seconds).
const SMOOTH_S: f32 = 0.008;
/// A stolen voice fades out over this long before the new note starts.
const STEAL_FADE_S: f32 = 0.004;

/// Everything read from the parameters once per block.
#[derive(Clone, Copy, Default)]
struct Cfg {
    eng_on: [bool; 2],
    table: [usize; 2],
    pos: [f32; 2],
    coarse: [f32; 2],
    fine: [f32; 2],
    level: [f32; 2],
    pan: [f32; 2],
    unison: [usize; 2],
    detune: [f32; 2],
    spread: [f32; 2],
    warp_mode: [usize; 2],
    warp: [f32; 2],
    kind: [usize; 2],
    ratio: [f32; 2],
    smp: [SmpCfg; 2],
    noise: f32,
    f_kind: [usize; 2],
    f_cut: [f32; 2],
    f_res: [f32; 2],
    f_drive: [f32; 2],
    f_key: [f32; 2],
    routing: usize,
    amp: [f32; 4],
    velocity: f32,
    env: [[f32; 4]; 2],
    lfo_shape: [usize; 2],
    lfo_rate: [f32; 2],
    /// A synced LFO's cycle in beats (0 when free): its phase follows the beat.
    lfo_beats: [f64; 2],
    mseg: [crate::mseg::Shape; 2],
    /// MSEG passes per second, and whether each loops.
    mseg_rate: [f32; 2],
    mseg_loop: [bool; 2],
    lfo_retrig: [bool; 2],
    macros: [f32; 4],
    matrix: [[f32; ND]; NS],
    mode: usize,
    glide: f32,
    bend_range: f32,
    arp: ArpCfg,
    /// Oversampling choice: 0 = off, 1 = 2×, 2 = 4×.
    quality: usize,
    /// MPE on, and the member channels' bend range in semitones.
    mpe: bool,
    mpe_bend: f32,
}

/// SAMPLE engine settings.
#[derive(Clone, Copy, Default)]
struct SmpCfg {
    index: usize,
    granular: bool,
    looped: bool,
    root_hz: f32,
    density: f32,
    spray: f32,
    scan: f32,
    jitter: f32,
}

const MAX_GRAINS: usize = 24;

#[derive(Clone, Copy, Default)]
struct Grain {
    /// Read position and step in source samples.
    pos: f64,
    step: f64,
    /// Age and length in (oversampled) output steps.
    age: f32,
    len: f32,
    gl: f32,
    gr: f32,
}

/// Per-voice playback state of a SAMPLE engine.
#[derive(Clone, Copy)]
struct SmpVoice {
    /// Sampler playhead (source samples); negative = not started.
    play: f64,
    loop_start: f64,
    grains: [Grain; MAX_GRAINS],
    /// Steps until the next grain.
    until: f32,
    /// Granular scan offset, 0..1 of the sample.
    scan: f64,
}

impl Default for SmpVoice {
    fn default() -> Self {
        SmpVoice { play: -1.0, loop_start: 0.0, grains: [Grain::default(); MAX_GRAINS], until: 0.0, scan: 0.0 }
    }
}

impl SmpVoice {
    /// One output step. `ratio`: source samples per step at the played pitch;
    /// `pos` 0..1, `size` (WARP knob) 0..1, `rate`: output steps per second.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn tick(&mut self, smp: &crate::samples::Sample, c: &SmpCfg, ratio: f64, pos: f32, size: f32, width: f32, rate: f32, rng: &mut Rng) -> (f32, f32) {
        let len = smp.len as f64;
        if !c.granular {
            if self.play < 0.0 {
                self.play = pos as f64 * len;
                self.loop_start = self.play.min(len - 1.0);
            }
            let x = smp.read(self.play);
            self.play += ratio;
            if self.play >= len && c.looped {
                let span = (len - self.loop_start).max(1.0);
                self.play = self.loop_start + (self.play - len) % span;
            }
            return (x, x);
        }
        // spawn
        self.until -= 1.0;
        if self.until <= 0.0 {
            self.until += rate / c.density.max(0.1);
            let secs = 0.01 * 50f32.powf(size); // 10 ms – 500 ms
            if let Some(g) = self.grains.iter_mut().find(|g| g.age >= g.len) {
                let spray = rng.next_f32() * 0.5 * c.spray; // ±spray/2
                let at = (pos as f64 + self.scan + spray as f64).rem_euclid(1.0) * len;
                let detune = (rng.next_f32() * c.jitter / 12.0).exp2(); // ±1 semitone at full jitter
                let step = ratio * detune as f64;
                let glen = secs * rate;
                // centre the grain on its position
                let half = step * glen as f64 * 0.5;
                let p = (rng.next_f32() * width).clamp(-1.0, 1.0);
                let a = (p + 1.0) * std::f32::consts::FRAC_PI_4;
                // overlapping grains add up: keep the level steady
                let overlap = (c.density * secs).max(1.0);
                let gain = std::f32::consts::SQRT_2 / overlap.sqrt();
                *g = Grain { pos: at - half, step, age: 0.0, len: glen.max(2.0), gl: a.cos() * gain, gr: a.sin() * gain };
            }
        }
        // scan: SCAN = 1 moves through the sample at its own speed
        self.scan = (self.scan + c.scan as f64 / (rate as f64 * smp.seconds() as f64)).rem_euclid(1.0);
        let (mut l, mut r) = (0.0, 0.0);
        for g in self.grains.iter_mut() {
            if g.age >= g.len {
                continue;
            }
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * g.age / g.len).cos();
            let x = smp.read_wrap(g.pos) * w;
            l += x * g.gl;
            r += x * g.gr;
            g.pos += g.step;
            g.age += 1.0;
        }
        (l, r)
    }
}

/// Knob values that glide instead of jumping (cutoff in octaves).
#[derive(Clone, Copy, Default)]
struct Smooth {
    pos: [f32; 2],
    level: [f32; 2],
    pan: [f32; 2],
    warp: [f32; 2],
    fine: [f32; 2],
    detune: [f32; 2],
    spread: [f32; 2],
    cut_oct: [f32; 2],
    res: [f32; 2],
    drive: [f32; 2],
    noise: f32,
    macros: [f32; 4],
    ready: bool,
}

impl Smooth {
    /// Move toward `c` by `k` (0..1), then write the smoothed values back into `c`.
    fn apply(&mut self, c: &mut Cfg, k: f32) {
        let k = if self.ready { k } else { 1.0 };
        self.ready = true;
        let go = |s: &mut f32, t: f32| *s += (t - *s) * k;
        for e in 0..2 {
            go(&mut self.pos[e], c.pos[e]);
            go(&mut self.level[e], c.level[e]);
            go(&mut self.pan[e], c.pan[e]);
            go(&mut self.warp[e], c.warp[e]);
            go(&mut self.fine[e], c.fine[e]);
            go(&mut self.detune[e], c.detune[e]);
            go(&mut self.spread[e], c.spread[e]);
            go(&mut self.cut_oct[e], c.f_cut[e].max(1.0).log2());
            go(&mut self.res[e], c.f_res[e]);
            go(&mut self.drive[e], c.f_drive[e]);
            c.pos[e] = self.pos[e];
            c.level[e] = self.level[e];
            c.pan[e] = self.pan[e];
            c.warp[e] = self.warp[e];
            c.fine[e] = self.fine[e];
            c.detune[e] = self.detune[e];
            c.spread[e] = self.spread[e];
            c.f_cut[e] = self.cut_oct[e].exp2();
            c.f_res[e] = self.res[e];
            c.f_drive[e] = self.drive[e];
        }
        go(&mut self.noise, c.noise);
        c.noise = self.noise;
        for i in 0..4 {
            go(&mut self.macros[i], c.macros[i]);
            c.macros[i] = self.macros[i];
        }
    }
}

/// A voice's control values at the end of its last sub-block; the next one
/// ramps from these to its new values, one step per sample.
#[derive(Clone, Copy, Default)]
struct Ctl {
    inc: [[f32; UNISON]; 2],
    minc: [[f32; UNISON]; 2],
    gl: [[f32; UNISON]; 2],
    gr: [[f32; UNISON]; 2],
    pos: [f32; 2],
    warp: [f32; 2],
    /// Filter pre-warp (tan) gain, resonance and drive.
    g: [f32; 2],
    res: [f32; 2],
    drive: [f32; 2],
    gain: f32,
    pl: f32,
    pr: f32,
}

impl Ctl {
    /// Per-sample step from `self` to `to` over `n` samples.
    fn delta(&self, to: &Ctl, n: usize, nu: [usize; 2]) -> Ctl {
        let k = 1.0 / n as f32;
        let mut d = Ctl::default();
        for e in 0..2 {
            for u in 0..nu[e] {
                d.inc[e][u] = (to.inc[e][u] - self.inc[e][u]) * k;
                d.minc[e][u] = (to.minc[e][u] - self.minc[e][u]) * k;
                d.gl[e][u] = (to.gl[e][u] - self.gl[e][u]) * k;
                d.gr[e][u] = (to.gr[e][u] - self.gr[e][u]) * k;
            }
            d.pos[e] = (to.pos[e] - self.pos[e]) * k;
            d.warp[e] = (to.warp[e] - self.warp[e]) * k;
            d.g[e] = (to.g[e] - self.g[e]) * k;
            d.res[e] = (to.res[e] - self.res[e]) * k;
            d.drive[e] = (to.drive[e] - self.drive[e]) * k;
        }
        d.gain = (to.gain - self.gain) * k;
        d.pl = (to.pl - self.pl) * k;
        d.pr = (to.pr - self.pr) * k;
        d
    }

    #[inline]
    fn step(&mut self, d: &Ctl, nu: [usize; 2]) {
        for e in 0..2 {
            for u in 0..nu[e] {
                self.inc[e][u] += d.inc[e][u];
                self.minc[e][u] += d.minc[e][u];
                self.gl[e][u] += d.gl[e][u];
                self.gr[e][u] += d.gr[e][u];
            }
            self.pos[e] += d.pos[e];
            self.warp[e] += d.warp[e];
            self.g[e] += d.g[e];
            self.res[e] += d.res[e];
            self.drive[e] += d.drive[e];
        }
        self.gain += d.gain;
        self.pl += d.pl;
        self.pr += d.pr;
    }
}

/// A note waiting for its (stolen) voice to fade out.
#[derive(Clone, Copy)]
struct Pending {
    note: u8,
    chan: u8,
    velocity: f32,
    /// The key was released before the note could start.
    released: bool,
}

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    gate: bool,
    sustained: bool,
    note: u8,
    velocity: f32,
    age: u64,
    pitch: f32,
    target: f32,
    amp: Env,
    env: [Env; 2],
    lfo_phase: [f32; 2],
    lfo_held: [f32; 2],
    mseg_phase: [f32; 2],
    smp: [SmpVoice; 2],
    /// MIDI channel the note came in on (MPE).
    chan: u8,
    /// Per-note expression: pitch offset (semitones), pressure, slide.
    /// `x_*` are values a plugin host sent for this note.
    note_bend: f32,
    press: f32,
    slide: f32,
    x_bend: f32,
    x_press: Option<f32>,
    x_slide: Option<f32>,
    random: f32,
    phases: [[f32; UNISON]; 2],
    /// FM modulator phases.
    mphases: [[f32; UNISON]; 2],
    filters: [[Filter; 2]; 2],
    rng: Rng,
    mods: [f32; ND],
    /// Control values at the end of the last sub-block (see [`Ctl`]).
    ctl: Ctl,
    /// `ctl` holds real values (false right after a note starts: no ramp from junk).
    ctl_ready: bool,
    /// Unison counts `ctl` was computed for.
    ctl_nu: [usize; 2],
    /// Oversampling factor in use (1, 2 or 4); see `TerranosSynth::decimators`.
    os: usize,
    /// Steal fade: 1 = normal, ramps to 0, then `pending` starts.
    fade: f32,
    pending: Option<Pending>,
    /// DC blocker on the oscillator sum, per channel: (last input, last output).
    /// FM at some ratios (1:1, 1:2…) puts a sideband at 0 Hz.
    dc: [[f32; 2]; 2],
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            active: false,
            gate: false,
            sustained: false,
            note: 60,
            velocity: 0.0,
            age: 0,
            pitch: 60.0,
            target: 60.0,
            amp: Env::default(),
            env: [Env::default(); 2],
            lfo_phase: [0.0; 2],
            lfo_held: [0.0; 2],
            mseg_phase: [0.0; 2],
            smp: [SmpVoice::default(); 2],
            chan: 0,
            note_bend: 0.0,
            press: 0.0,
            slide: 0.0,
            x_bend: 0.0,
            x_press: None,
            x_slide: None,
            random: 0.0,
            phases: [[0.0; UNISON]; 2],
            mphases: [[0.0; UNISON]; 2],
            filters: [[Filter::default(); 2]; 2],
            rng: Rng(0x1234_5678),
            mods: [0.0; ND],
            ctl: Ctl::default(),
            ctl_ready: false,
            ctl_nu: [0; 2],
            os: 1,
            fade: 1.0,
            pending: None,
            dc: [[0.0; 2]; 2],
        }
    }
}

pub struct TerranosSynth {
    params: Arc<Params>,
    bank: Arc<Bank>,
    shared: Arc<Shared>,
    voices: [Voice; VOICES],
    cfg: Cfg,
    sr: f32,
    clock: u64,
    bend: f32,
    wheel: f32,
    after: f32,
    /// CC 74 from a non-MPE source: slide for every note.
    slide: f32,
    /// MPE member channels: bend (−1..1), pressure and slide (0..1).
    ch_bend: [f32; 16],
    ch_press: [f32; 16],
    ch_slide: [f32; 16],
    sustain: bool,
    /// Chord memory learning: keys pressed so far, and how many are down.
    learn: [u8; 24],
    learn_n: usize,
    keys_down: usize,
    /// Chord each key started with chord memory (0 = a plain note), so its
    /// release matches even if the chord changes while it's held.
    key_chord: [u32; 128],
    held: [u8; 16],
    held_n: usize,
    free_lfo: [f32; 2],
    /// Musical time for synced LFOs: the host's beat position while it plays,
    /// running on at the tempo otherwise.
    beat_clock: ichos::tempo::BeatClock,
    last_voice: usize,
    seed: u32,
    arp: Arp,
    arp_was_on: bool,
    latch_was_on: bool,
    /// Tempo for this block, and whether the host's transport is rolling.
    bpm: f32,
    host_running: bool,
    smooth: Smooth,
    /// Each voice's decimators (L, R) back from its oversampled rate. Minimum
    /// phase: a few samples of delay, and cheap enough to run per voice.
    decimators: Vec<[Downsampler; 2]>,
    /// Per-sample decrement of a steal fade.
    fade_step: f32,
}

impl TerranosSynth {
    pub fn new(params: Arc<Params>, bank: Arc<Bank>, shared: Arc<Shared>) -> Self {
        Self {
            params,
            bank,
            shared,
            voices: [Voice::default(); VOICES],
            cfg: Cfg::default(),
            sr: 48_000.0,
            clock: 0,
            bend: 0.0,
            wheel: 0.0,
            after: 0.0,
            slide: 0.0,
            ch_bend: [0.0; 16],
            ch_press: [0.0; 16],
            ch_slide: [0.0; 16],
            sustain: false,
            learn: [0; 24],
            learn_n: 0,
            keys_down: 0,
            key_chord: [0; 128],
            held: [0; 16],
            held_n: 0,
            free_lfo: [0.0; 2],
            beat_clock: ichos::tempo::BeatClock::new(48_000.0),
            last_voice: 0,
            seed: 0x9E37_79B9,
            arp: Arp::default(),
            arp_was_on: false,
            latch_was_on: false,
            bpm: 120.0,
            host_running: false,
            smooth: Smooth::default(),
            decimators: (0..VOICES).map(|_| [(); 2].map(|_| Downsampler::new(1, MAX_OVERSAMPLING, Phase::Minimum))).collect(),
            fade_step: 1.0 / (STEAL_FADE_S * 48_000.0),
        }
    }

    /// Pick up a bank queued by the UI (wavetable import). `try_lock` only: never blocks.
    fn swap_bank(&mut self) {
        let Ok(mut out) = self.shared.bank_out.try_lock() else {
            return;
        };
        if out.is_some() {
            // the UI hasn't collected the last one yet; try next block
            return;
        }
        let Ok(mut inbox) = self.shared.bank_in.try_lock() else {
            return;
        };
        if let Some(b) = inbox.take() {
            // the old bank goes back to the UI thread to be freed there
            *out = Some(std::mem::replace(&mut self.bank, b));
        }
    }

    fn read_cfg(&mut self) {
        let p = &*self.params;
        let c = &mut self.cfg;
        let tables = self.bank.tables.len();
        for e in 0..2 {
            let ep = &p.eng[e];
            c.eng_on[e] = ep.on.get() > 0.5;
            c.table[e] = idx(&ep.table).min(tables - 1);
            c.pos[e] = ep.pos.get();
            c.coarse[e] = ep.coarse.get().round();
            c.fine[e] = ep.fine.get();
            c.level[e] = ep.level.get();
            c.pan[e] = ep.pan.get();
            c.unison[e] = idx(&ep.unison).clamp(1, UNISON);
            c.detune[e] = ep.detune.get();
            c.spread[e] = ep.spread.get();
            c.warp_mode[e] = idx(&ep.warp_mode).min(3);
            c.warp[e] = ep.warp.get();
            c.kind[e] = idx(&ep.kind).min(3);
            if c.kind[e] == ENG_SAMPLE {
                // one player per voice; SPREAD widens the grains instead
                c.unison[e] = 1;
                let nsm = self.bank.samples.len();
                c.smp[e] = SmpCfg {
                    index: idx(&ep.sample).min(nsm.saturating_sub(1)),
                    granular: idx(&ep.smp_mode) == 1,
                    looped: ep.smp_loop.get() > 0.5,
                    root_hz: 440.0 * ((ep.root.get().round() - 69.0) / 12.0).exp2(),
                    density: ep.density.get(),
                    spray: ep.spray.get(),
                    scan: ep.scan.get(),
                    jitter: ep.jitter.get(),
                };
                if nsm == 0 {
                    c.eng_on[e] = false;
                }
            }
            c.ratio[e] = FM_RATIOS[idx(&ep.ratio).min(FM_RATIOS.len() - 1)];
            let fp = &p.filt[e];
            c.f_kind[e] = idx(&fp.kind).min(LADDER);
            c.f_cut[e] = fp.cutoff.get();
            c.f_res[e] = fp.res.get();
            c.f_drive[e] = fp.drive.get();
            c.f_key[e] = fp.key.get();
            let ev = &p.env[e];
            c.env[e] = [ev.a.get(), ev.d.get(), ev.s.get(), ev.r.get()];
            let l = &p.lfo[e];
            c.lfo_shape[e] = idx(&l.shape).min(5);
            let synced = l.sync.get() > 0.5;
            c.lfo_rate[e] = if synced {
                1.0 / div_seconds(idx(&l.div), self.bpm)
            } else {
                l.rate.get()
            };
            c.lfo_beats[e] = if synced { DIVS[idx(&l.div).min(DIVS.len() - 1)].1 } else { 0.0 };
            c.lfo_retrig[e] = l.retrig.get() > 0.5;
            let ms = &p.mseg[e];
            c.mseg[e] = crate::mseg::Shape::from_params(ms);
            c.mseg_rate[e] = 1.0
                / if ms.sync.get() > 0.5 {
                    div_seconds(idx(&ms.div), self.bpm)
                } else {
                    ms.time.get().max(0.001)
                };
            c.mseg_loop[e] = idx(&ms.mode) == 1;
        }
        c.noise = p.noise.get();
        c.routing = idx(&p.routing).min(2);
        c.amp = [p.amp.a.get(), p.amp.d.get(), p.amp.s.get(), p.amp.r.get()];
        c.velocity = p.velocity.get();
        for (i, m) in p.macros.iter().enumerate() {
            c.macros[i] = m.get();
        }
        for s in 0..NS {
            for d in 0..ND {
                c.matrix[s][d] = p.matrix[s * ND + d].get();
            }
        }
        c.mode = idx(&p.mode).min(2);
        c.glide = p.glide.get();
        c.bend_range = p.bend.get();
        c.arp = ArpCfg::read(&p.arp);
        c.quality = idx(&p.quality).min(2);
        c.mpe = p.mpe.get() > 0.5;
        c.mpe_bend = p.mpe_bend.get();
        // UI wheel and hardware CC1 share one value; the UI wins when it moves
        let w = p.wheel.get();
        if (w - self.wheel).abs() > 1e-4 {
            self.wheel = w;
        }
    }

    fn start_voice(&mut self, v: usize, note: u8, chan: u8, velocity: f32, legato: bool) {
        self.clock += 1;
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let retrig = self.cfg.lfo_retrig;
        let free = self.free_lfo;
        let voice = &mut self.voices[v];
        let was_active = voice.active;
        voice.active = true;
        voice.gate = true;
        voice.sustained = false;
        voice.note = note;
        voice.target = note as f32;
        if !was_active || self.cfg.glide <= 0.0 {
            voice.pitch = note as f32;
        }
        voice.age = self.clock;
        voice.chan = chan;
        voice.x_bend = 0.0;
        voice.x_press = None;
        voice.x_slide = None;
        voice.fade = 1.0;
        voice.pending = None;
        if !was_active {
            // nothing carried over from whatever this voice played before: no
            // ramps, no decimator history, and envelopes start from silence
            // (a stolen voice faded out, but its envelope levels didn't)
            voice.ctl_ready = false;
            for d in &mut self.decimators[v] {
                d.reset();
            }
            voice.amp = Env::default();
            voice.env = [Env::default(); 2];
            voice.dc = [[0.0; 2]; 2];
        }
        if !legato {
            voice.velocity = velocity;
            voice.random = (self.seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            voice.rng = Rng(self.seed | 1);
            voice.amp.gate_on(false);
            for e in &mut voice.env {
                e.gate_on(false);
            }
            for i in 0..2 {
                voice.lfo_phase[i] = if retrig[i] { 0.0 } else { free[i] };
                voice.mseg_phase[i] = 0.0;
                voice.smp[i] = SmpVoice::default();
            }
            if !was_active {
                // spread unison start phases so stacks don't start in a phase-locked spike
                for e in 0..2 {
                    for u in 0..UNISON {
                        voice.phases[e][u] = ((self.seed >> (u * 3)) & 0xFF) as f32 / 256.0;
                    }
                }
                voice.filters = [[Filter::default(); 2]; 2];
            }
        }
        self.last_voice = v;
    }

    fn note_on(&mut self, note: u8, chan: u8, vel: u8) {
        let velocity = vel as f32 / 127.0;
        if self.cfg.mode == 0 {
            // poly: a free voice, else steal the oldest (released voices first,
            // and not one that's already fading out for another note)
            let vs = &self.voices;
            let free = (0..VOICES).find(|&i| !vs[i].active);
            let victim = || {
                (0..VOICES)
                    .filter(|&i| vs[i].pending.is_none() && !vs[i].gate)
                    .min_by_key(|&i| vs[i].age)
                    .or_else(|| (0..VOICES).filter(|&i| vs[i].pending.is_none()).min_by_key(|&i| vs[i].age))
                    .unwrap_or_else(|| (0..VOICES).min_by_key(|&i| vs[i].age).unwrap_or(0))
            };
            match free {
                Some(v) => self.start_voice(v, note, chan, velocity, false),
                None => {
                    // fade the stolen voice out (a few ms), then start the note: no click
                    let v = victim();
                    self.clock += 1;
                    let voice = &mut self.voices[v];
                    voice.age = self.clock;
                    voice.pending = Some(Pending { note, chan, velocity, released: false });
                }
            }
        } else {
            if self.held_n < self.held.len() {
                self.held[self.held_n] = note;
                self.held_n += 1;
            }
            let legato = self.cfg.mode == 2 && self.voices[0].active && self.voices[0].gate;
            self.start_voice(0, note, chan, velocity, legato);
        }
    }

    fn note_off(&mut self, note: u8, chan: u8) {
        // with MPE the same key can sound on two channels: match both
        let mpe = self.cfg.mpe;
        let same = |n: u8, c: u8| n == note && (!mpe || c == chan);
        if self.cfg.mode != 0 {
            if let Some(i) = self.held[..self.held_n].iter().position(|n| *n == note) {
                self.held.copy_within(i + 1..self.held_n, i);
                self.held_n -= 1;
            }
            if self.held_n > 0 {
                let back = self.held[self.held_n - 1];
                let vel = (self.voices[0].velocity * 127.0) as u8;
                if self.voices[0].note == note {
                    // return to the previous held note; mono retriggers, legato glides
                    let ch = self.voices[0].chan;
                    self.start_voice(0, back, ch, vel as f32 / 127.0, self.cfg.mode == 2);
                }
                return;
            }
        }
        for v in &mut self.voices {
            if let Some(p) = v.pending.as_mut() {
                if same(p.note, p.chan) {
                    p.released = true;
                }
            }
            if v.active && v.gate && same(v.note, v.chan) {
                if self.sustain {
                    v.sustained = true;
                } else {
                    v.gate = false;
                    v.amp.gate_off();
                    for e in &mut v.env {
                        e.gate_off();
                    }
                }
            }
        }
    }

    fn release_all(&mut self) {
        self.held_n = 0;
        for v in &mut self.voices {
            v.pending = None;
            v.gate = false;
            v.sustained = false;
            v.amp.gate_off();
            for e in &mut v.env {
                e.gate_off();
            }
        }
    }

    fn key_on(&mut self, note: u8, vel: u8, chan: u8) {
        self.keys_down += 1;
        if self.shared.chord_learning() {
            // learning a chord: collect the keys, play them as they are
            if self.learn_n < self.learn.len() && !self.learn[..self.learn_n].contains(&note) {
                self.learn[self.learn_n] = note;
                self.learn_n += 1;
            }
            self.note_on(note, chan, vel);
            return;
        }
        if self.cfg.arp.on {
            let cfg = self.cfg.arp;
            self.arp.key_on(note, vel, &cfg, self.host_running);
        } else if let Some(mask) = self.cfg.arp.chord {
            self.key_chord[note as usize & 127] = mask;
            let mut t = [0i32; 24];
            let n = super::arp::chord_notes(note, mask, &mut t);
            for &x in &t[..n] {
                self.note_on(x as u8, chan, vel);
            }
        } else {
            self.note_on(note, chan, vel);
        }
    }

    fn key_off(&mut self, note: u8, chan: u8) {
        self.keys_down = self.keys_down.saturating_sub(1);
        if self.shared.chord_learning() {
            self.note_off(note, chan);
            if self.keys_down == 0 && self.learn_n > 0 {
                // the whole chord was let go: store it and switch chord memory on
                if let Some(m) = super::arp::chord_mask(&self.learn[..self.learn_n]) {
                    let _ = self.params.arp.chord.set(m as f32);
                    let _ = self.params.arp.chord_mem.set(1.0);
                }
                self.learn_n = 0;
                self.shared.start_chord_learn(false);
            }
            return;
        }
        if !self.cfg.arp.on {
            let mask = std::mem::take(&mut self.key_chord[note as usize & 127]);
            if mask != 0 {
                let mut t = [0i32; 24];
                let n = super::arp::chord_notes(note, mask, &mut t);
                for &x in &t[..n] {
                    self.note_off(x as u8, chan);
                }
                return;
            }
        }
        if self.cfg.arp.on {
            let cfg = self.cfg.arp;
            self.arp.key_off(note, &cfg);
        } else {
            self.note_off(note, chan);
        }
    }

    /// MIDI learn: complete a pending learn and apply a learned controller.
    /// Returns true if `cc` is linked to a parameter.
    fn learned_cc(&mut self, cc: u8, value: u8) -> bool {
        let Some(m) = self.shared.take_cc(cc) else { return false };
        let Some(p) = self.params.all.get(m.param) else { return false };
        let info = p.info();
        let x = value as f32 / 127.0;
        let v = if m.log && info.min > 0.0 {
            info.min * (info.max / info.min).powf(x)
        } else {
            info.min + (info.max - info.min) * x
        };
        let _ = p.set(v);
        true
    }

    fn arp_event(&mut self, e: ArpEvent) {
        match e {
            ArpEvent::On(n, v) => self.note_on(n, 0, v),
            ArpEvent::Off(n) => self.note_off(n, 0),
        }
    }

    /// Run every arp event due now.
    fn arp_fire(&mut self) {
        let cfg = self.cfg.arp;
        let mut buf = [ArpEvent::Off(0); 48];
        let mut n = 0;
        self.arp.fire(&cfg, &mut |e| {
            if n < buf.len() {
                buf[n] = e;
                n += 1;
            }
        });
        for e in &buf[..n] {
            self.arp_event(*e);
        }
    }

    fn arp_clear(&mut self) {
        let mut buf = [ArpEvent::Off(0); 16];
        let mut n = 0;
        self.arp.clear(&mut |e| {
            if n < buf.len() {
                buf[n] = e;
                n += 1;
            }
        });
        for e in &buf[..n] {
            self.arp_event(*e);
        }
    }

    fn handle(&mut self, m: MidiMessage) {
        match m {
            MidiMessage::NoteOn { note, velocity, channel } if velocity > 0 => {
                self.key_on(note, velocity, channel & 15)
            }
            MidiMessage::NoteOn { note, channel, .. } | MidiMessage::NoteOff { note, channel, .. } => {
                self.key_off(note, channel & 15)
            }
            MidiMessage::NoteOnId { note, velocity, channel, .. } => {
                self.key_on(note, (velocity * 127.0).round().clamp(1.0, 127.0) as u8, channel & 15)
            }
            // MPE: channel 1 (0 here) is the master channel; 2–16 carry one note each
            MidiMessage::PitchBend { value, channel } => {
                let b = (value as f32 - 8192.0) / 8192.0;
                if self.cfg.mpe && channel & 15 != 0 {
                    self.ch_bend[(channel & 15) as usize] = b;
                } else {
                    self.bend = b;
                }
            }
            MidiMessage::ChannelPressure { value, channel } => {
                let x = value as f32 / 127.0;
                if self.cfg.mpe && channel & 15 != 0 {
                    self.ch_press[(channel & 15) as usize] = x;
                } else {
                    self.after = x;
                }
            }
            MidiMessage::PolyPressure { note, value, channel } => {
                let mpe = self.cfg.mpe;
                for v in self.voices.iter_mut().filter(|v| v.active && v.note == note && (!mpe || v.chan == channel & 15)) {
                    v.x_press = Some(value as f32 / 127.0);
                }
            }
            MidiMessage::NoteExpression { target, expression, value } => {
                use crate::core::NoteExpression as X;
                for v in self.voices.iter_mut().filter(|v| v.active) {
                    // hosts identify notes by key and channel (note IDs aren't tracked)
                    let t = crate::core::NoteTarget { note_id: -1, ..target };
                    if !t.matches(-1, v.chan, v.note) {
                        continue;
                    }
                    match expression {
                        X::Tuning => v.x_bend = value as f32,
                        X::Pressure => v.x_press = Some(value as f32),
                        X::Timbre => v.x_slide = Some(value as f32),
                        _ => {}
                    }
                }
            }
            // a learned controller drives its parameter (and nothing else)
            MidiMessage::ControlChange { controller, value, .. } if self.learned_cc(controller, value) => {}
            MidiMessage::ControlChange { controller: 74, value, channel } => {
                let x = value as f32 / 127.0;
                if self.cfg.mpe && channel & 15 != 0 {
                    self.ch_slide[(channel & 15) as usize] = x;
                } else {
                    self.slide = x;
                }
            }
            MidiMessage::ControlChange {
                controller: 1,
                value,
                ..
            } => {
                self.wheel = value as f32 / 127.0;
                let _ = self.params.wheel.set(self.wheel);
            }
            MidiMessage::ControlChange {
                controller: 64,
                value,
                ..
            } => {
                self.sustain = value >= 64;
                if !self.sustain {
                    for v in &mut self.voices {
                        if v.sustained {
                            v.sustained = false;
                            v.gate = false;
                            v.amp.gate_off();
                            for e in &mut v.env {
                                e.gate_off();
                            }
                        }
                    }
                }
            }
            MidiMessage::ControlChange {
                controller: 123, ..
            }
            | MidiMessage::AllNotesOff => {
                self.arp_clear();
                self.release_all();
            }
            _ => {}
        }
    }

    /// Render `out` (interleaved, `ch` channels, ≤ SUB frames) — adds into it.
    fn render(&mut self, out: &mut [f32], ch: usize) {
        let n = out.len() / ch;
        if n == 0 {
            return;
        }
        let sr = self.sr;
        // knob values glide toward their targets (≈8 ms)
        let mut c = self.cfg;
        self.smooth.apply(&mut c, 1.0 - (-(n as f32) / (SMOOTH_S * sr)).exp());
        let bank = &*self.bank;
        let fade_step = self.fade_step;
        let amp_c = EnvCoefs::new(c.amp[0], c.amp[1], c.amp[2], c.amp[3], sr);
        let env_c = [
            EnvCoefs::new(c.env[0][0], c.env[0][1], c.env[0][2], c.env[0][3], sr),
            EnvCoefs::new(c.env[1][0], c.env[1][1], c.env[1][2], c.env[1][3], sr),
        ];
        let dt = n as f32 / sr;
        // synced: the phase at the end of this step, straight from the beat
        // position, so every pass of a loop lines up the same way
        let beat_end = self.beat_clock.beats_after(n);
        for i in 0..2 {
            self.free_lfo[i] = if c.lfo_beats[i] > 0.0 {
                (beat_end / c.lfo_beats[i]).rem_euclid(1.0) as f32
            } else {
                (self.free_lfo[i] + c.lfo_rate[i] * dt).fract()
            };
        }
        let free_lfo = self.free_lfo;
        let bend = self.bend * c.bend_range;
        let globals = [self.wheel, self.after];
        // oversample only engines that make harmonics the wavetables can't
        // band-limit: warp modes and FM
        let needs_os = (0..2).any(|e| c.eng_on[e] && (c.kind[e] == ENG_FM || (c.kind[e] == ENG_WAVE && c.warp_mode[e] != 0)));
        let os = if needs_os { [1, 2, MAX_OVERSAMPLING][c.quality.min(2)] } else { 1 };
        let os_inv = 1.0 / os as f32;
        let dc_r = 1.0 - std::f32::consts::TAU * 5.0 / sr;
        let nu = [c.unison[0], c.unison[1]];
        for vi in 0..VOICES {
            let v = &mut self.voices[vi];
            if !v.active {
                continue;
            }
            // --- control rate: sources -> matrix -> destinations
            // per-note expression
            if c.mpe && v.chan != 0 {
                let ch = v.chan as usize;
                v.note_bend = self.ch_bend[ch] * c.mpe_bend + v.x_bend;
                v.press = v.x_press.unwrap_or(self.ch_press[ch]);
                v.slide = v.x_slide.unwrap_or(self.ch_slide[ch]);
            } else {
                v.note_bend = v.x_bend;
                v.press = v.x_press.unwrap_or(0.0);
                v.slide = v.x_slide.unwrap_or(self.slide);
            }
            let mut src = [0.0f32; NS];
            src[SRC_ENV2] = v.env[0].level;
            src[SRC_ENV3] = v.env[1].level;
            for i in 0..2 {
                // free-running voices share the global phase exactly; retriggered
                // ones keep their own
                let (ph, wrapped) = if c.lfo_retrig[i] {
                    let ph = v.lfo_phase[i] + c.lfo_rate[i] * dt;
                    (ph.fract(), ph >= 1.0)
                } else {
                    (free_lfo[i], free_lfo[i] < v.lfo_phase[i])
                };
                if wrapped {
                    v.lfo_held[i] = v.rng.next_f32();
                }
                v.lfo_phase[i] = ph;
                src[SRC_LFO1 + i] = lfo_value(c.lfo_shape[i], v.lfo_phase[i], v.lfo_held[i]);
            }
            for i in 0..2 {
                let ph = v.mseg_phase[i] + c.mseg_rate[i] * dt;
                v.mseg_phase[i] = if c.mseg_loop[i] { ph.fract() } else { ph.min(1.0) };
                src[SRC_MSEG + i] = c.mseg[i].eval(v.mseg_phase[i]);
            }
            src[SRC_VEL] = v.velocity;
            src[SRC_KEY] = (v.note as f32 - 60.0) / 48.0;
            src[SRC_WHEEL] = globals[0];
            src[SRC_AFTER] = globals[1].max(v.press);
            src[SRC_SLIDE] = v.slide;
            src[SRC_RAND] = v.random;
            src[SRC_MACRO..SRC_MACRO + 4].copy_from_slice(&c.macros);
            let mut m = [0.0f32; ND];
            for (s, row) in c.matrix.iter().enumerate() {
                let x = src[s];
                if x != 0.0 {
                    for d in 0..ND {
                        m[d] += x * row[d];
                    }
                }
            }
            for d in 0..ND {
                m[d] *= DEST_SCALE[d];
            }
            v.mods = m;
            if vi == self.last_voice {
                self.shared.publish(&src, &m);
                self.shared.set_mseg_pos(v.mseg_phase);
            }
            // glide
            if c.glide > 0.0 {
                let k = 1.0 - (-dt / (c.glide * 0.4)).exp();
                v.pitch += (v.target - v.pitch) * k;
            } else {
                v.pitch = v.target;
            }
            // --- this sub-block's target control values
            let mut to = Ctl::default();
            let mut mip = [[0usize; UNISON]; 2];
            let mut lvl = [0.0f32; 2];
            for e in 0..2 {
                if !c.eng_on[e] {
                    continue;
                }
                to.pos[e] = (c.pos[e] + m[D_POS[e]]).clamp(0.0, 1.0);
                lvl[e] = (c.level[e] + m[D_LEVEL[e]]).clamp(0.0, 1.0);
                to.warp[e] = (c.warp[e] + m[D_WARP[e]]).clamp(0.0, 1.0);
                let det = (c.detune[e] + m[D_DETUNE]).clamp(0.0, 1.0);
                let base = v.pitch + c.coarse[e] + c.fine[e] * 0.01 + m[D_PITCH[e]] + bend + v.note_bend;
                let sync = if c.kind[e] == ENG_WAVE && c.warp_mode[e] == 2 { 1.0 + to.warp[e] * 7.0 } else { 1.0 };
                // FM: the modulator's sidebands widen the spectrum; pick a mip level that covers them
                let fm_bw = if c.kind[e] == ENG_FM { 1.0 + c.ratio[e] * (1.0 + to.warp[e] * FM_DEPTH) } else { 1.0 };
                let n_u = nu[e];
                for u in 0..n_u {
                    let spread = if n_u > 1 { u as f32 / (n_u - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
                    let hz = 440.0 * ((base + spread * det * 0.6 - 69.0) / 12.0).exp2();
                    let pan = (c.pan[e] + spread * c.spread[e]).clamp(-1.0, 1.0);
                    let a = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
                    let g = lvl[e] / (n_u as f32).sqrt();
                    // phase increments are per oversampled step
                    let inc = hz / sr * os_inv;
                    to.inc[e][u] = inc;
                    to.minc[e][u] = inc * c.ratio[e];
                    to.gl[e][u] = a.cos() * g;
                    to.gr[e][u] = a.sin() * g;
                    // the oversampled rate keeps more of each table's harmonics, except
                    // for warps with edges (SYNC, MIRR): harmonics too high to hear anyway
                    // only add curvature at each edge, which aliases
                    let edges = c.kind[e] == ENG_WAVE && matches!(c.warp_mode[e], 2 | 3) && to.warp[e] > 0.0;
                    let rate = if edges { sr } else { sr * os as f32 };
                    // BEND plays the end of each cycle up to 1 + 3 × warp times faster:
                    // keep only harmonics that stay below Nyquist even there
                    let speed = if c.kind[e] == ENG_WAVE && c.warp_mode[e] == 1 { 1.0 + to.warp[e] * 3.0 } else { 1.0 };
                    // plain playback may let harmonics fold back above 20 kHz; warps and
                    // FM move harmonics around, so they stay strictly below Nyquist
                    let plain = c.kind[e] == ENG_WAVE && (c.warp_mode[e] == 0 || to.warp[e] <= 0.0);
                    mip[e][u] = if plain {
                        bank.level_for(hz, rate)
                    } else {
                        bank.level_for_warped(hz * sync * fm_bw * speed, rate)
                    };
                }
            }
            let key = v.pitch - 60.0;
            for f in 0..2 {
                let oct = m[D_CUT[f]] + c.f_key[f] * key / 12.0;
                to.g[f] = prewarp((c.f_cut[f] * oct.exp2()).clamp(20.0, 20_000.0), sr);
                to.drive[f] = c.f_drive[f];
            }
            to.res[0] = (c.f_res[0] + m[D_RES]).clamp(0.0, 1.0);
            to.res[1] = c.f_res[1];
            let vel_gain = 1.0 - c.velocity + c.velocity * v.velocity;
            to.gain = vel_gain * (1.0 + m[D_AMP]).clamp(0.0, 2.0) * 0.55;
            let pan = m[D_PAN].clamp(-1.0, 1.0);
            let pa = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
            to.pl = pa.cos() * std::f32::consts::SQRT_2;
            to.pr = pa.sin() * std::f32::consts::SQRT_2;
            // ramp from last sub-block's values (not on a fresh note, or when the
            // unison count changed and old per-oscillator values don't exist)
            if !v.ctl_ready || v.ctl_nu != nu {
                v.ctl = to;
                v.ctl_ready = true;
                v.ctl_nu = nu;
            }
            if v.os != os {
                v.os = os;
                for d in &mut self.decimators[vi] {
                    d.set_factor(os);
                }
            }
            let d = v.ctl.delta(&to, n, nu);
            let mut k = v.ctl;
            // --- audio rate
            for frame in out.chunks_exact_mut(ch) {
                k.step(&d, nu);
                let mut sub_l = [0.0f32; MAX_OVERSAMPLING];
                let mut sub_r = [0.0f32; MAX_OVERSAMPLING];
                for o in 0..os {
                    let (mut l, mut r) = (0.0f32, 0.0f32);
                    for e in 0..2 {
                        if !c.eng_on[e] || lvl[e] <= 0.0 {
                            continue;
                        }
                        let mode = c.warp_mode[e];
                        let w = k.warp[e];
                        let pos = k.pos[e];
                        let kind = c.kind[e];
                        let sync = 1.0 + w * 7.0;
                        if kind == ENG_SAMPLE {
                            let smp = &bank.samples[c.smp[e].index];
                            // inc is cycles per step at the played pitch
                            let ratio = k.inc[e][0] as f64 * smp.sr as f64 / c.smp[e].root_hz as f64;
                            let (a, b) = v.smp[e].tick(smp, &c.smp[e], ratio, pos, w, c.spread[e], sr * os as f32, &mut v.rng);
                            l += a * k.gl[e][0];
                            r += b * k.gr[e][0];
                            continue;
                        }
                        for u in 0..nu[e] {
                            let inc = k.inc[e][u];
                            let mut ph = v.phases[e][u] + inc;
                            if ph >= 1.0 {
                                ph -= 1.0;
                            }
                            v.phases[e][u] = ph;
                            let s = match kind {
                                ENG_ANALOG => analog(ph, inc, pos, 0.5 - w * 0.45),
                                ENG_FM => {
                                    let mut mp = v.mphases[e][u] + k.minc[e][u];
                                    if mp >= 1.0 {
                                        mp -= mp.floor();
                                    }
                                    v.mphases[e][u] = mp;
                                    let pm = fast_sin(mp) * w * FM_DEPTH * (1.0 / std::f32::consts::TAU);
                                    let x = ph + pm;
                                    bank.read(c.table[e], x - x.floor(), pos, mip[e][u])
                                }
                                _ => {
                                    // MIRR: forward to mid-cycle, then bending back
                                    let mirror = |p: f32| {
                                        let mir = if p < 0.5 { p * 2.0 } else { 2.0 - p * 2.0 };
                                        p + (mir * 0.5 - p) * w
                                    };
                                    let bend = 1.0 + w * 3.0;
                                    let x = match mode {
                                        1 => ph.powf(bend),
                                        2 => (ph * sync).fract(),
                                        3 => mirror(ph),
                                        _ => ph,
                                    };
                                    let read = |x: f32| bank.read(c.table[e], x, pos, mip[e][u]);
                                    let mut s = read(x);
                                    match mode {
                                        // BEND leaves the cycle fast and starts the next one
                                        // slow: a corner at the wrap
                                        1 if w > 0.0 => s += warp_edge(|p| read(p.powf(bend)), ph, inc, 1.0, 0.0),
                                        // hard sync resets the slave at each master cycle:
                                        // smooth the jump (and the kink) it leaves
                                        2 => s += warp_edge(|p| read((p * sync).fract()), ph, inc, 1.0, 0.0),
                                        // a jump back at the wrap (from 1 − warp to 0) and a
                                        // corner where it turns around at mid-cycle
                                        3 if w > 0.0 => {
                                            let g = |p: f32| read(mirror(p));
                                            s += warp_edge(g, ph, inc, 1.0, 0.0) + warp_edge(g, ph, inc, 0.5, 0.5);
                                        }
                                        _ => {}
                                    }
                                    s
                                }
                            };
                            l += s * k.gl[e][u];
                            r += s * k.gr[e][u];
                        }
                    }
                    sub_l[o] = l;
                    sub_r[o] = r;
                }
                let (l0, r0) = if os > 1 {
                    let [dl, dr] = &mut self.decimators[vi];
                    (dl.process(&sub_l[..os]), dr.process(&sub_r[..os]))
                } else {
                    (sub_l[0], sub_r[0])
                };
                // DC blocker (≈5 Hz one-pole high-pass)
                let mut dcb = |j: usize, x: f32| {
                    let y = x - v.dc[j][0] + dc_r * v.dc[j][1];
                    v.dc[j] = [x, y];
                    y
                };
                let (mut l, mut r) = (dcb(0, l0), dcb(1, r0));
                if c.noise > 0.0 {
                    let nz = v.rng.next_f32() * c.noise * 0.5;
                    l += nz;
                    r += nz;
                }
                // filters: coefficients follow the ramped cutoff every sample
                let f1 = FilterCoef::from_g(c.f_kind[0], k.g[0], k.res[0], k.drive[0]);
                let f2 = if c.routing != 2 { FilterCoef::from_g(c.f_kind[1], k.g[1], k.res[1], k.drive[1]) } else { f1 };
                let mut ys = [l, r];
                for (j, y) in ys.iter_mut().enumerate() {
                    let x = *y;
                    *y = match c.routing {
                        0 => {
                            let a = v.filters[0][j].process(&f1, x);
                            v.filters[1][j].process(&f2, a)
                        }
                        1 => 0.5 * (v.filters[0][j].process(&f1, x) + v.filters[1][j].process(&f2, x)),
                        _ => v.filters[0][j].process(&f1, x),
                    };
                }
                let mut a = v.amp.next(&amp_c) * k.gain;
                v.env[0].next(&env_c[0]);
                v.env[1].next(&env_c[1]);
                if v.pending.is_some() {
                    // stolen: fade out before the new note takes over, on a
                    // raised-cosine curve (no corner at either end, so no tick)
                    a *= 0.5 - 0.5 * (std::f32::consts::PI * v.fade).cos();
                    v.fade = (v.fade - fade_step).max(0.0);
                }
                if ch == 1 {
                    frame[0] += (ys[0] + ys[1]) * 0.5 * a;
                } else {
                    frame[0] += ys[0] * a * k.pl;
                    frame[1] += ys[1] * a * k.pr;
                }
            }
            v.ctl = to;
            if v.amp.is_idle() && v.pending.is_none() {
                v.active = false;
            }
        }
        // stolen voices that have faded out start their new notes
        for vi in 0..VOICES {
            let ready = self.voices[vi].pending.filter(|_| self.voices[vi].fade <= 0.0 || self.voices[vi].amp.is_idle());
            if let Some(p) = ready {
                self.voices[vi].active = false;
                self.start_voice(vi, p.note, p.chan, p.velocity, false);
                if p.released {
                    let sustain = self.sustain;
                    let v = &mut self.voices[vi];
                    if sustain {
                        v.sustained = true;
                    } else {
                        v.gate = false;
                        v.amp.gate_off();
                        for e in &mut v.env {
                            e.gate_off();
                        }
                    }
                }
            }
        }
    }
}

/// Band-limiting correction for an edge in a phase-warped wavetable: `g` is
/// the warped waveform over its phase, and the edge sits between `before`
/// (approached from below) and `after` (the same point, from above; they differ
/// at the wrap, 1 and 0). `ph` and `dt` are the oscillator's phase and
/// increment. The jump and the change of slope come from `g` itself, so this
/// works for any table and any warp.
#[inline]
fn warp_edge(g: impl Fn(f32) -> f32, ph: f32, dt: f32, before: f32, after: f32) -> f32 {
    let t = ph - after;
    let t = t - t.floor();
    let dt = dt.clamp(1e-6, 0.5);
    if t >= dt && t <= 1.0 - dt {
        return 0.0;
    }
    // slopes either side (near-tangent chords)
    let h = 2e-4;
    let (b, a) = (g(before), g(after));
    let slope = ((g(after + h) - a) - (b - g(before - h))) * (dt / h);
    edge_residual(t, dt, a - b, slope)
}

impl AudioProcessor for TerranosSynth {
    fn prepare(&mut self, spec: ProcessSpec) -> Result<(), Error> {
        // any rate a host might use; filters clamp their cutoff below Nyquist and
        // the wavetables pick band-limited levels for the rate
        let spec = spec.validate()?;
        if spec.sample_rate < 1_000.0 {
            return Err(Error::InvalidSpec);
        }
        self.sr = spec.sample_rate as f32;
        self.beat_clock.set_sample_rate(spec.sample_rate);
        self.fade_step = 1.0 / (STEAL_FADE_S * self.sr);
        self.reset();
        Ok(())
    }

    fn reset(&mut self) {
        for v in &mut self.voices {
            *v = Voice::default();
        }
        for d in self.decimators.iter_mut().flatten() {
            d.set_factor(1);
        }
        self.held_n = 0;
        self.sustain = false;
        self.arp = Arp::default();
        self.smooth = Smooth::default();
    }

    fn process(&mut self, buffer: &mut AudioBuffer<'_>, context: &ProcessContext<'_>) {
        let ch = buffer.channels();
        let frames = buffer.frames();
        self.shared.block_started();
        self.swap_bank();
        // --- clock: the host's tempo when hosted, else the BPM parameter
        let t = context.transport;
        let hosted = self
            .shared
            .host_clock
            .load(std::sync::atomic::Ordering::Relaxed);
        self.bpm = if hosted && t.tempo.is_finite() && t.tempo > 0.0 {
            t.tempo as f32
        } else {
            self.params.bpm.get()
        };
        self.bpm = self.bpm.clamp(20.0, 999.0);
        self.shared.set_tempo(self.bpm);
        self.host_running = hosted && t.playing;
        self.read_cfg();
        let beats_per_frame = self.bpm as f64 / 60.0 / self.sr as f64;
        // arp switched on/off or latch released
        if self.cfg.arp.on != self.arp_was_on {
            self.arp_clear();
            self.release_all();
            self.arp_was_on = self.cfg.arp.on;
        }
        if self.latch_was_on && !self.cfg.arp.latch {
            self.arp.unlatch();
        }
        self.latch_was_on = self.cfg.arp.latch;
        // follow the host's song position when it is rolling; re-align after jumps,
        // loops and rate changes either way
        // the host's own beat position when it gives one: exact across tempo
        // changes (samples × the current tempo is only right at a fixed tempo)
        let host_beat = self
            .host_running
            .then(|| t.beats.unwrap_or(t.sample_position as f64 * beats_per_frame));
        self.beat_clock.sync(&ichos::Transport {
            playing: host_beat.is_some(),
            tempo: Some(f64::from(self.bpm)),
            position_beats: host_beat,
            ..ichos::Transport::default()
        });
        let acfg = self.cfg.arp;
        self.arp.retime(host_beat, &acfg);
        let data = buffer.samples_mut();
        data.fill(0.0);
        let events = context.events;
        let mut ei = 0;
        let mut pos = 0;
        while pos < frames {
            while ei < events.len() && events[ei].frame <= pos {
                self.handle(events[ei].message);
                ei += 1;
            }
            let next = events.get(ei).map_or(frames, |e| e.frame.max(pos + 1));
            let mut end = (pos + SUB).min(next).min(frames);
            if self.cfg.arp.on {
                let cfg = self.cfg.arp;
                if self.arp.beats_to_event(&cfg) * 1.0 < 0.5 * beats_per_frame {
                    self.arp_fire();
                }
                let d = self.arp.beats_to_event(&cfg);
                if d < f64::MAX {
                    let f = (d / beats_per_frame).ceil().max(1.0);
                    if f < (end - pos) as f64 {
                        end = pos + f as usize;
                    }
                }
            }
            self.render(&mut data[pos * ch..end * ch], ch);
            self.arp.beat += (end - pos) as f64 * beats_per_frame;
            self.beat_clock.advance(end - pos);
            pos = end;
        }
        self.shared.set_arp_step(if self.cfg.arp.on {
            self.arp.shown_step
        } else {
            -1
        });
        while ei < events.len() {
            self.handle(events[ei].message);
            ei += 1;
        }
        let mut notes = [0u64; 2];
        let mut count = 0;
        for v in &self.voices {
            if v.active {
                count += 1;
                if v.gate || v.sustained {
                    notes[(v.note >> 6) as usize & 1] |= 1 << (v.note & 63);
                }
            }
        }
        let lv = &self.voices[self.last_voice];
        let live_pos = [
            (self.cfg.pos[0] + lv.mods[D_POS[0]]).clamp(0.0, 1.0),
            (self.cfg.pos[1] + lv.mods[D_POS[1]]).clamp(0.0, 1.0),
        ];
        self.shared.publish_voices(
            count,
            notes,
            if lv.active { Some(live_pos) } else { None },
            lv.amp.level,
        );
    }
}
