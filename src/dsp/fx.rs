//! The effects rack: eight units in a user-chosen order, with four
//! modulation slots that route matrix sources to any effect setting.
//!
//! Every unit reads its settings from its own *internal* parameter handles.
//! Once per block the rack writes each one as the user's knob value plus any
//! modulation, so modulating a reverb's mix never moves the knob itself (and
//! never lands in undo history or presets).
//!
//! Units: DRIVE (six distortion types), CHORUS, PHASER, DELAY, REVERB (as
//! before), and new EQ (low shelf, bell, high shelf), COMP (stereo-linked
//! feed-forward compressor) and FILTER (the synth's filter types).

use super::delay::PingPong;
use super::parts::{Filter, FilterCoef};
use ichos::dsp::{Oversampler, Phase};
use super::shared::Shared;
use crate::params::*;
use crate::core::{AudioBuffer, AudioProcessor, Error, Parameter, ParameterInfo, ProcessContext, ProcessSpec};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// A fresh parameter with the same info as `p` (not part of `Params::all`).
fn shadow(p: &P) -> P {
    let i = p.info();
    Arc::new(
        Parameter::new(ParameterInfo { id: i.id, name: i.name, min: i.min, max: i.max, default: i.default, unit: i.unit })
            .expect("copy of a valid parameter"),
    )
}

/// Whether a parameter is best modulated on a log scale (frequencies, times).
pub fn log_scaled(p: &P) -> bool {
    let i = p.info();
    i.min > 0.0 && i.max / i.min >= 20.0
}

/// Apply a modulation offset `m` (in fractions of the knob's travel) to `v`.
pub fn modulate(p: &P, v: f32, m: f32) -> f32 {
    let i = p.info();
    if m == 0.0 {
        return v;
    }
    if log_scaled(p) {
        let span = (i.max / i.min).ln();
        let t = (v.max(i.min) / i.min).ln() / span + m;
        i.min * (t.clamp(0.0, 1.0) * span).exp()
    } else {
        (v + m * (i.max - i.min)).clamp(i.min, i.max)
    }
}

// ---------------------------------------------------------------------------
// Biquads (RBJ cookbook)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [[f32; 2]; 2],
}

impl Biquad {
    fn set(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        self.b = [b0 / a0, b1 / a0, b2 / a0];
        self.a = [a1 / a0, a2 / a0];
    }
    fn shelf(&mut self, low: bool, f: f32, db: f32, sr: f32) {
        let a = 10f32.powf(db / 40.0);
        let w = TAU * f.min(sr * 0.45) / sr;
        let (c, s) = (w.cos(), w.sin());
        let alpha = s / 2.0 * 2f32.sqrt(); // shelf slope 1
        let k = 2.0 * a.sqrt() * alpha;
        if low {
            self.set(
                a * ((a + 1.0) - (a - 1.0) * c + k),
                2.0 * a * ((a - 1.0) - (a + 1.0) * c),
                a * ((a + 1.0) - (a - 1.0) * c - k),
                (a + 1.0) + (a - 1.0) * c + k,
                -2.0 * ((a - 1.0) + (a + 1.0) * c),
                (a + 1.0) + (a - 1.0) * c - k,
            );
        } else {
            self.set(
                a * ((a + 1.0) + (a - 1.0) * c + k),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                a * ((a + 1.0) + (a - 1.0) * c - k),
                (a + 1.0) - (a - 1.0) * c + k,
                2.0 * ((a - 1.0) - (a + 1.0) * c),
                (a + 1.0) - (a - 1.0) * c - k,
            );
        }
    }
    fn peak(&mut self, f: f32, db: f32, q: f32, sr: f32) {
        let a = 10f32.powf(db / 40.0);
        let w = TAU * f.min(sr * 0.45) / sr;
        let alpha = w.sin() / (2.0 * q.max(0.05));
        let c = w.cos();
        self.set(1.0 + alpha * a, -2.0 * c, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * c, 1.0 - alpha / a);
    }
    #[inline]
    fn run(&mut self, ch: usize, x: f32) -> f32 {
        let z = &mut self.z[ch];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1];
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Magnitude (dB) of the EQ at `f` for display.
#[allow(clippy::too_many_arguments)]
pub fn eq_response_db(low_db: f32, low_hz: f32, mid_db: f32, mid_hz: f32, q: f32, high_db: f32, high_hz: f32, f: f32) -> f32 {
    let sr = 48_000.0;
    let mut bs = [Biquad::default(); 3];
    bs[0].shelf(true, low_hz, low_db, sr);
    bs[1].peak(mid_hz, mid_db, q, sr);
    bs[2].shelf(false, high_hz, high_db, sr);
    let w = TAU * f / sr;
    let mut db = 0.0;
    for b in &bs {
        // |H(e^jw)|
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = b.b[0] + b.b[1] * c1 + b.b[2] * c2;
        let ni = -(b.b[1] * s1 + b.b[2] * s2);
        let dr = 1.0 + b.a[0] * c1 + b.a[1] * c2;
        let di = -(b.a[0] * s1 + b.a[1] * s2);
        db += 10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di)).log10();
    }
    db
}

// ---------------------------------------------------------------------------
// Units
// ---------------------------------------------------------------------------

/// `p[j]` by key order of each unit's parameter list (see `Params::new`).
struct Eq3 {
    p: Vec<P>,
    bq: [Biquad; 3],
    sr: f32,
    last: [f32; 7],
}

impl Eq3 {
    fn process(&mut self, buf: &mut [f32], ch: usize) {
        let v: [f32; 7] = std::array::from_fn(|i| self.p[i].get());
        if v != self.last {
            self.last = v;
            let z = [self.bq[0].z, self.bq[1].z, self.bq[2].z];
            self.bq[0].shelf(true, v[1], v[0], self.sr);
            self.bq[1].peak(v[3], v[2], v[4], self.sr);
            self.bq[2].shelf(false, v[6], v[5], self.sr);
            for (b, z) in self.bq.iter_mut().zip(z) {
                b.z = z;
            }
        }
        for f in buf.chunks_exact_mut(ch) {
            for (c, s) in f.iter_mut().enumerate().take(2) {
                let mut x = *s;
                for b in &mut self.bq {
                    x = b.run(c, x);
                }
                *s = x;
            }
        }
    }
}

struct Comp {
    p: Vec<P>,
    sr: f32,
    /// Gain reduction now, in dB (≥ 0).
    gr: f32,
    shared: Arc<Shared>,
}

impl Comp {
    fn process(&mut self, buf: &mut [f32], ch: usize) {
        let [thr, ratio, att, rel, makeup, mix] = std::array::from_fn(|i| self.p[i].get());
        let ka = (-1.0 / (att.max(0.05) * 0.001 * self.sr)).exp();
        let kr = (-1.0 / (rel.max(1.0) * 0.001 * self.sr)).exp();
        let knee = 6.0;
        let mk = 10f32.powf(makeup / 20.0);
        let mut most = 0.0f32;
        for f in buf.chunks_exact_mut(ch) {
            let lvl = f.iter().take(2).fold(0.0f32, |m, x| m.max(x.abs()));
            let db = 20.0 * lvl.max(1e-6).log10();
            let over = db - thr;
            // soft knee
            let want = if over <= -knee * 0.5 {
                0.0
            } else if over >= knee * 0.5 {
                over * (1.0 - 1.0 / ratio)
            } else {
                let t = over + knee * 0.5;
                (1.0 - 1.0 / ratio) * t * t / (2.0 * knee)
            };
            let k = if want > self.gr { ka } else { kr };
            self.gr = want + (self.gr - want) * k;
            most = most.max(self.gr);
            let g = 10f32.powf(-self.gr / 20.0) * mk;
            for s in f.iter_mut().take(2) {
                *s = *s * (1.0 - mix) + *s * g * mix;
            }
        }
        self.shared.set_comp_gr(most);
    }
}

pub const DRIVE_TYPES: [&str; 6] = ["SOFT", "HARD", "TUBE", "FOLD", "CRUSH", "RECT"];

/// How far DRIVE oversamples its waveshaper.
const DRIVE_OVERSAMPLING: usize = 16;

/// A whole-sample delay.
struct Delay {
    buf: Vec<f32>,
    pos: usize,
}

impl Delay {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len], pos: 0 }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let Some(slot) = self.buf.get_mut(self.pos) else {
            return x;
        };
        let y = std::mem::replace(slot, x);
        self.pos = (self.pos + 1) % self.buf.len();
        y
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

struct Dist {
    p: Vec<P>,
    sr: f32,
    /// The waveshaper runs oversampled (linear phase) …
    os: [Oversampler; 2],
    /// … and the dry signal waits for it, so the two mix without comb filtering.
    dry: [Delay; 2],
    tone: [f32; 2],
    dc: [[f32; 2]; 2],
    hold: [f32; 2],
    hold_n: f32,
    drive_s: f32,
}

impl Dist {
    fn new(p: Vec<P>) -> Self {
        let os = || Oversampler::new(DRIVE_OVERSAMPLING, DRIVE_OVERSAMPLING, Phase::Linear);
        let latency = os().latency();
        Self {
            p,
            sr: 48_000.0,
            os: [os(), os()],
            dry: [Delay::new(latency), Delay::new(latency)],
            tone: [0.0; 2],
            dc: [[0.0; 2]; 2],
            hold: [0.0; 2],
            hold_n: 0.0,
            drive_s: 0.0,
        }
    }

    fn latency(&self) -> usize {
        self.os[0].latency()
    }

    /// While the unit is off: the signal still takes the unit's latency (the
    /// host compensates for it either way), and the oversampler keeps up so
    /// switching on doesn't start from silence.
    fn bypass(&mut self, buf: &mut [f32], ch: usize) {
        for f in buf.chunks_exact_mut(ch) {
            for (c, s) in f.iter_mut().enumerate().take(2) {
                self.os[c].process(*s, |v| v);
                *s = self.dry[c].process(*s);
            }
        }
        self.tone = [0.0; 2];
        self.dc = [[0.0; 2]; 2];
        self.drive_s = self.p[0].get();
    }

    #[inline]
    fn shape(kind: usize, g: f32, x: f32) -> f32 {
        let y = g * x;
        match kind {
            1 => y.clamp(-1.0, 1.0),
            2 => (y + 0.35).tanh() - 0.35f32.tanh(),
            3 => (PI * 0.5 * y).sin(),
            5 => (y.abs() * 1.6).tanh() * 2.0 - 1.0,
            _ => y.tanh() / g.tanh().max(0.35),
        }
    }

    fn process(&mut self, buf: &mut [f32], ch: usize) {
        let drive = self.p[0].get();
        let mix = self.p[1].get();
        let kind = idx(&self.p[2]).min(DRIVE_TYPES.len() - 1);
        let tone = self.p[3].get();
        // tone: a one-pole low-pass from 1.5 kHz (0) to open (1)
        let fc = 1500.0 * (13.0f32).powf(tone);
        let kt = 1.0 - (-TAU * fc.min(self.sr * 0.45) / self.sr).exp();
        let dc_r = 1.0 - TAU * 10.0 / self.sr;
        let n = (buf.len() / ch).max(1) as f32;
        let step = (drive - self.drive_s) / n;
        for f in buf.chunks_exact_mut(ch) {
            self.drive_s += step;
            let g = 1.0 + self.drive_s;
            for (c, s) in f.iter_mut().enumerate().take(2) {
                let shaped = self.os[c].process(*s, |v| Self::shape(kind, g, v));
                // the dry signal, in step with the oversampled path
                let x = self.dry[c].process(*s);
                let wet = if kind == 4 {
                    // CRUSH: fewer bits and a lower sample rate as drive rises
                    let bits = 16.0 - self.drive_s.clamp(0.0, 32.0) / 32.0 * 13.0;
                    let q = 2f32.powf(bits - 1.0);
                    if c == 0 {
                        self.hold_n += 1.0;
                    }
                    let every = 1.0 + self.drive_s * 0.5;
                    if self.hold_n >= every {
                        if c + 1 == ch.min(2) {
                            self.hold_n -= every;
                        }
                        self.hold[c] = (x * q).round() / q;
                    }
                    self.hold[c]
                } else {
                    shaped
                };
                // DC blocker (TUBE and RECT are asymmetric) and tone
                let d = &mut self.dc[c];
                let y = wet - d[0] + dc_r * d[1];
                *d = [wet, y];
                self.tone[c] += (y - self.tone[c]) * kt;
                *s = x + (self.tone[c] * 0.8 - x) * mix;
            }
        }
    }
}

struct FilterFx {
    p: Vec<P>,
    sr: f32,
    f: [Filter; 2],
    cut_s: f32,
}

impl FilterFx {
    fn process(&mut self, buf: &mut [f32], ch: usize) {
        let kind = idx(&self.p[0]).min(super::parts::LADDER);
        let cut = self.p[1].get().clamp(20.0, 20_000.0).log2();
        let res = self.p[2].get();
        let drive = self.p[3].get();
        let mix = self.p[4].get();
        if self.cut_s == 0.0 {
            self.cut_s = cut;
        }
        let n = (buf.len() / ch).max(1);
        let step = (cut - self.cut_s) / n as f32;
        let mut c = FilterCoef::new(kind, self.cut_s.exp2(), res, drive, self.sr);
        for (i, f) in buf.chunks_exact_mut(ch).enumerate() {
            self.cut_s += step;
            // coefficients follow the gliding cutoff every 8 samples
            if i % 8 == 7 {
                c = FilterCoef::new(kind, self.cut_s.exp2(), res, drive, self.sr);
            }
            for (j, s) in f.iter_mut().enumerate().take(2) {
                let y = self.f[j].process(&c, *s);
                *s += (y - *s) * mix;
            }
        }
    }
}

/// CHORUS, PHASER and REVERB: Ichos effects driven by the unit's settings.
enum Space {
    Chorus(ichos::dsp::Chorus),
    Phaser(ichos::dsp::Phaser),
    Reverb(ichos::dsp::Reverb),
}

struct SpaceFx {
    p: Vec<P>,
    fx: Space,
    sr: f32,
    channels: usize,
}

impl SpaceFx {
    fn prepare(&mut self, sr: f32, channels: usize) {
        self.sr = sr;
        self.channels = channels;
        self.apply();
        match &mut self.fx {
            Space::Chorus(c) => c.prepare(sr as f64, channels),
            Space::Phaser(f) => f.prepare(sr as f64, channels),
            Space::Reverb(r) => r.prepare(sr as f64, channels),
        }
    }

    /// Hands the current settings to the effect, which smooths them.
    fn apply(&mut self) {
        let v = |i: usize| self.p[i].get();
        match &mut self.fx {
            Space::Chorus(c) => {
                let _ = c.set(v(0), v(1), v(2));
                let _ = c.set_voices(v(3).round().clamp(1.0, 4.0) as usize);
                let _ = c.set_character(v(4), v(5));
            }
            Space::Phaser(f) => {
                let _ = f.set(v(0), v(1), v(2), v(3));
                let _ = f.set_stages(2 * v(4).round().clamp(1.0, 6.0) as usize);
            }
            Space::Reverb(r) => {
                let _ = r.set(v(0), v(1), v(2), v(3), v(4), v(5));
            }
        }
    }

    fn reset(&mut self) {
        self.apply();
        match &mut self.fx {
            Space::Chorus(c) => c.reset(),
            Space::Phaser(f) => f.reset(),
            Space::Reverb(r) => r.reset(),
        }
    }

    fn process(&mut self, buf: &mut [f32], ch: usize) {
        self.apply();
        for f in buf.chunks_exact_mut(ch) {
            match &mut self.fx {
                Space::Chorus(c) => c.process_frame(f),
                Space::Phaser(p) => p.process_frame(f),
                Space::Reverb(r) => r.process_frame(f),
            }
        }
    }
}

enum Kind {
    Space(Box<SpaceFx>),
    Delay(Box<PingPong>),
    Eq(Box<Eq3>),
    Comp(Box<Comp>),
    Dist(Box<Dist>),
    Filter(Box<FilterFx>),
}

struct Unit {
    kind: Kind,
    /// The unit's own copies of its settings (written each block).
    inner: Vec<P>,
    on: P,
    was_on: bool,
    available: bool,
}

impl Unit {
    fn prepare(&mut self, spec: ProcessSpec) {
        let sr = spec.sample_rate as f32;
        self.available = match &mut self.kind {
            Kind::Space(f) => {
                f.prepare(sr, spec.channels);
                true
            }
            Kind::Delay(d) => d.prepare(spec).is_ok(),
            Kind::Eq(e) => {
                e.sr = sr;
                e.last = [f32::NAN; 7];
                true
            }
            Kind::Comp(c) => {
                c.sr = sr;
                true
            }
            Kind::Dist(d) => {
                d.sr = sr;
                true
            }
            Kind::Filter(f) => {
                f.sr = sr;
                true
            }
        };
        self.reset();
    }

    fn reset(&mut self) {
        match &mut self.kind {
            Kind::Space(f) => f.reset(),
            Kind::Delay(d) => d.reset(),
            Kind::Eq(e) => {
                for b in &mut e.bq {
                    b.z = [[0.0; 2]; 2];
                }
            }
            Kind::Comp(c) => c.gr = 0.0,
            Kind::Dist(d) => {
                for (os, dry) in d.os.iter_mut().zip(&mut d.dry) {
                    os.reset();
                    dry.clear();
                }
                d.tone = [0.0; 2];
                d.dc = [[0.0; 2]; 2];
                d.drive_s = d.p[0].get();
            }
            Kind::Filter(f) => {
                f.f = [Filter::default(); 2];
                f.cut_s = 0.0;
            }
        }
    }

    fn process(&mut self, buffer: &mut AudioBuffer<'_>, context: &ProcessContext<'_>) {
        let ch = buffer.channels();
        match &mut self.kind {
            Kind::Space(f) => f.process(buffer.samples_mut(), ch),
            Kind::Delay(d) => d.process(buffer, context),
            Kind::Eq(e) => e.process(buffer.samples_mut(), ch),
            Kind::Comp(c) => c.process(buffer.samples_mut(), ch),
            Kind::Dist(d) => d.process(buffer.samples_mut(), ch),
            Kind::Filter(f) => f.process(buffer.samples_mut(), ch),
        }
    }

    fn latency(&self) -> usize {
        match &self.kind {
            Kind::Dist(d) => d.latency(),
            _ => 0,
        }
    }

    /// Processing while switched off: only units with latency do any (they
    /// keep delaying the signal by it).
    fn bypass(&mut self, buffer: &mut AudioBuffer<'_>) {
        let ch = buffer.channels();
        if let Kind::Dist(d) = &mut self.kind {
            d.bypass(buffer.samples_mut(), ch);
        }
    }
}

/// The whole effects chain as one processor.
pub struct FxRack {
    params: Arc<Params>,
    shared: Arc<Shared>,
    units: Vec<Unit>,
    /// Smoothed modulation per slot.
    m: [f32; FX_MOD_SLOTS],
    order: [usize; NFX],
    sr: f32,
}

impl FxRack {
    pub fn new(params: &Arc<Params>, shared: &Arc<Shared>) -> Result<Self, Error> {
        let mut units = Vec::with_capacity(NFX);
        for i in 0..NFX {
            let inner: Vec<P> = params.fx[i].iter().map(shadow).collect();
            let kind = match i {
                FX_DRIVE => Kind::Dist(Box::new(Dist::new(inner.clone()))),
                FX_DELAY => Kind::Delay(Box::new(PingPong::new(
                    inner[0].clone(),
                    inner[1].clone(),
                    inner[2].clone(),
                    inner[3].clone(),
                    inner[4].clone(),
                    params.delay_sync.clone(),
                    params.delay_div.clone(),
                    shared.clone(),
                ))),
                FX_EQ => Kind::Eq(Box::new(Eq3 { p: inner.clone(), bq: [Biquad::default(); 3], sr: 48_000.0, last: [f32::NAN; 7] })),
                FX_COMP => Kind::Comp(Box::new(Comp { p: inner.clone(), sr: 48_000.0, gr: 0.0, shared: shared.clone() })),
                FX_FILTER => Kind::Filter(Box::new(FilterFx { p: inner.clone(), sr: 48_000.0, f: [Filter::default(); 2], cut_s: 0.0 })),
                _ => {
                    let fx = match i {
                        FX_CHORUS => Space::Chorus(ichos::dsp::Chorus::default()),
                        FX_PHASER => Space::Phaser(ichos::dsp::Phaser::default()),
                        _ => Space::Reverb(ichos::dsp::Reverb::default()),
                    };
                    Kind::Space(Box::new(SpaceFx { p: inner.clone(), fx, sr: 48_000.0, channels: 2 }))
                }
            };
            units.push(Unit { kind, inner, on: params.fx_on[i].clone(), was_on: false, available: true });
        }
        Ok(FxRack { params: params.clone(), shared: shared.clone(), units, m: [0.0; FX_MOD_SLOTS], order: DEFAULT_FX_ORDER, sr: 48_000.0 })
    }

    /// Copy knob values plus modulation into every unit's own settings.
    fn update_settings(&mut self, frames: usize, sr: f32) {
        let p = &*self.params;
        // modulation follows the most recent note; it eases to zero when
        // nothing is playing so held effect settings return to the knobs
        let live = self.shared.voices() > 0;
        let k = 1.0 - (-(frames as f32) / (0.01 * sr)).exp();
        for s in 0..FX_MOD_SLOTS {
            let want = if live { self.shared.dest(D_FX[s]) } else { 0.0 };
            self.m[s] += (want - self.m[s]) * k;
        }
        let targets: [Option<(usize, usize)>; FX_MOD_SLOTS] = std::array::from_fn(|s| p.fx_mod_target(s));
        for (i, u) in self.units.iter_mut().enumerate() {
            for (j, (inner, base)) in u.inner.iter().zip(&p.fx[i]).enumerate() {
                let mut m = 0.0;
                for s in 0..FX_MOD_SLOTS {
                    if targets[s] == Some((i, j)) {
                        m += self.m[s];
                    }
                }
                let _ = inner.set(modulate(base, base.get(), m));
            }
        }
        self.order = p.fx_order();
    }
}

impl AudioProcessor for FxRack {
    fn prepare(&mut self, spec: ProcessSpec) -> Result<(), Error> {
        let spec = spec.validate()?;
        self.sr = spec.sample_rate as f32;
        self.update_settings(0, self.sr);
        for u in &mut self.units {
            u.prepare(spec);
        }
        Ok(())
    }

    fn reset(&mut self) {
        for u in &mut self.units {
            u.reset();
        }
    }

    fn process(&mut self, buffer: &mut AudioBuffer<'_>, context: &ProcessContext<'_>) {
        let frames = buffer.frames();
        self.update_settings(frames, self.sr);
        for &i in &self.order {
            let u = &mut self.units[i];
            let on = u.on.get() > 0.5 && u.available;
            // units with latency run all the time (see `Unit::bypass`): no
            // tails to clear when they switch on
            let latent = u.latency() > 0;
            if on {
                if !u.was_on && !latent {
                    u.reset(); // clear tails from the last time it ran
                }
                u.process(buffer, context);
            } else if latent {
                u.bypass(buffer);
            }
            u.was_on = on;
        }
    }

    fn latency_frames(&self) -> usize {
        self.units.iter().map(|u| u.latency()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_curve_matches_its_settings() {
        let r = |f| eq_response_db(6.0, 100.0, -9.0, 1000.0, 1.0, 4.0, 8000.0, f);
        assert!((r(20.0) - 6.0).abs() < 0.5);
        assert!((r(1000.0) + 9.0).abs() < 0.3);
        assert!((r(18_000.0) - 4.0).abs() < 0.6);
        assert!(eq_response_db(0.0, 100.0, 0.0, 1000.0, 1.0, 0.0, 8000.0, 3000.0).abs() < 1e-3);
    }

    #[test]
    fn modulation_scales_linear_and_log_settings() {
        let lin: P = Arc::new(Parameter::new(ParameterInfo { id: "a", name: "a", min: 0.0, max: 1.0, default: 0.5, unit: "" }).unwrap());
        let hz: P = Arc::new(Parameter::new(ParameterInfo { id: "b", name: "b", min: 20.0, max: 20_000.0, default: 1000.0, unit: "Hz" }).unwrap());
        assert!((modulate(&lin, 0.5, 0.25) - 0.75).abs() < 1e-6);
        assert_eq!(modulate(&lin, 0.5, 2.0), 1.0);
        // a third of the log range is a factor of 10 here
        assert!((modulate(&hz, 1000.0, 1.0 / 3.0) / 10_000.0 - 1.0).abs() < 1e-3);
        assert!((modulate(&hz, 1000.0, -1.0) - 20.0).abs() < 1e-3);
    }

    #[test]
    fn every_drive_type_is_bounded_and_odd_or_dc_blocked() {
        for k in 0..DRIVE_TYPES.len() {
            if k == 4 {
                continue;
            }
            for g in [1.0f32, 4.0, 33.0] {
                for i in -20..=20 {
                    let y = Dist::shape(k, g, i as f32 / 10.0);
                    assert!(y.is_finite() && y.abs() <= 2.9, "{k} {g} {y}");
                }
            }
        }
    }

    /// Run `x` (mono, duplicated to stereo) through a rack with only `on` units.
    fn run(params: &Arc<Params>, shared: &Arc<Shared>, on: &[usize], x: &[f32]) -> Vec<f32> {
        for (i, p) in params.fx_on.iter().enumerate() {
            p.set(on.contains(&i) as u8 as f32).unwrap();
        }
        let mut rack = FxRack::new(params, shared).unwrap();
        rack.prepare(ProcessSpec { sample_rate: 48_000.0, max_block_frames: 256, channels: 2 }).unwrap();
        let mut out = vec![];
        for c in x.chunks(256) {
            let mut buf: Vec<f32> = c.iter().flat_map(|v| [*v, *v]).collect();
            let mut b = AudioBuffer::new(&mut buf, 2).unwrap();
            rack.process(&mut b, &ProcessContext { events: &[], transport: Default::default() });
            out.extend(buf.chunks(2).map(|f| f[0]));
        }
        out
    }

    fn sine(hz: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amp * (TAU * hz * i as f32 / 48_000.0).sin()).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn setup() -> (Arc<Params>, Arc<Shared>) {
        (Arc::new(Params::new(12).unwrap()), Arc::new(Shared::default()))
    }

    #[test]
    fn eq_comp_and_filter_do_their_jobs() {
        let (p, sh) = setup();
        let x = sine(1000.0, 0.25, 24_000);
        p.by_id("fx.eq.mid_db").unwrap().set(12.0).unwrap();
        let y = run(&p, &sh, &[FX_EQ], &x);
        let gain = 20.0 * (rms(&y[12_000..]) / rms(&x[12_000..])).log10();
        assert!((gain - 12.0).abs() < 0.5, "eq {gain}");
        // compressor: −6 dBFS sine over a −18 dB threshold at 4:1 loses ~9 dB
        let loud = sine(200.0, 0.5, 48_000);
        let y = run(&p, &sh, &[FX_COMP], &loud);
        let gr = 20.0 * (rms(&y[36_000..]) / rms(&loud[36_000..])).log10();
        assert!(gr < -6.0 && gr > -12.0, "comp {gr}");
        assert!(sh.comp_gr() > 5.0);
        // filter: LP24 at 500 Hz removes most of a 4 kHz tone
        p.by_id("fx.filter.cutoff").unwrap().set(500.0).unwrap();
        let hi = sine(4000.0, 0.5, 24_000);
        let y = run(&p, &sh, &[FX_FILTER], &hi);
        assert!(rms(&y[12_000..]) < rms(&hi) * 0.01);
    }

    #[test]
    fn drive_types_add_harmonics_and_crush_steps() {
        let (p, sh) = setup();
        p.by_id("fx.drive.mix").unwrap().set(1.0).unwrap();
        p.by_id("fx.drive.drive").unwrap().set(8.0).unwrap();
        let x = sine(220.0, 0.5, 24_000);
        for k in 0..DRIVE_TYPES.len() {
            p.by_id("fx.drive.type").unwrap().set(k as f32).unwrap();
            let y = run(&p, &sh, &[FX_DRIVE], &x);
            assert!(y.iter().all(|v| v.is_finite() && v.abs() < 3.0), "{k}");
            let diff = rms(&y[12_000..].iter().zip(&x[12_000..]).map(|(a, b)| a - b).collect::<Vec<_>>());
            assert!(diff > 0.05, "type {} changes the sound: {diff}", DRIVE_TYPES[k]);
            // no DC left behind
            let mean = y[12_000..].iter().sum::<f32>() / 12_000.0;
            assert!(mean.abs() < 0.02, "{k} dc {mean}");
        }
    }

    /// Energy (dB) in 20 Hz–20 kHz that isn't at a harmonic of `bin`: aliasing.
    /// `x` is 16384 samples and the tone sits exactly on a bin, so there's no leakage.
    fn inharmonic_db(x: &[f32], bin: usize) -> f64 {
        use ichos::dsp::{Complex32, Fft};
        let n = x.len();
        let mut buf: Vec<Complex32> = x.iter().map(|&v| Complex32::new(v, 0.0)).collect();
        Fft::new(n).unwrap().forward(&mut buf).unwrap();
        let (mut harm, mut other) = (0.0f64, 0.0f64);
        let top = 20_000 * n / 48_000;
        for (k, c) in buf.iter().enumerate().take(top).skip(n / 2400) {
            let e = c.norm_sqr() as f64;
            if k % bin == 0 { harm += e } else { other += e }
        }
        10.0 * (other / harm).log10()
    }

    #[test]
    fn drive_is_oversampled_enough_to_keep_aliasing_inaudible() {
        let (p, sh) = setup();
        p.by_id("fx.drive.mix").unwrap().set(1.0).unwrap();
        p.by_id("fx.drive.drive").unwrap().set(16.0).unwrap();
        // ≈ 2.1 kHz, exactly on a bin of the last 16384 samples
        let (n, bin) = (16_384, 714);
        let x: Vec<f32> = (0..2 * n).map(|i| 0.8 * (TAU as f64 * (bin * i) as f64 / n as f64).sin() as f32).collect();
        // (RECT's |x| has a corner no oversampling factor fully cleans up)
        for (k, worst) in [(0, -80.0), (1, -68.0), (2, -80.0), (3, -72.0), (5, -38.0)] {
            p.by_id("fx.drive.type").unwrap().set(k as f32).unwrap();
            let y = run(&p, &sh, &[FX_DRIVE], &x);
            let a = inharmonic_db(&y[n..], bin);
            eprintln!("{}: aliasing {a:.1} dB", DRIVE_TYPES[k]);
            assert!(a < worst, "{}: aliasing {a:.1} dB", DRIVE_TYPES[k]);
        }
    }

    #[test]
    fn drive_latency_is_constant_and_dry_lines_up() {
        let (p, sh) = setup();
        let rack = FxRack::new(&p, &sh).unwrap();
        let lat = rack.latency_frames();
        assert!(lat > 0);
        let x = sine(1000.0, 0.5, 4096);
        // on with no wet signal, or off: the input, delayed by the reported latency
        p.by_id("fx.drive.mix").unwrap().set(0.0).unwrap();
        let on = run(&p, &sh, &[FX_DRIVE], &x);
        let off = run(&p, &sh, &[], &x);
        for i in lat..x.len() {
            assert!((on[i] - x[i - lat]).abs() < 1e-6, "on, frame {i}");
            assert!((off[i] - x[i - lat]).abs() < 1e-6, "off, frame {i}");
        }
        // the wet path peaks at the same delay, so dry and wet mix without comb filtering
        p.by_id("fx.drive.mix").unwrap().set(1.0).unwrap();
        p.by_id("fx.drive.drive").unwrap().set(0.0).unwrap();
        let mut click = vec![0.0; 1024];
        click[100] = 0.001;
        let y = run(&p, &sh, &[FX_DRIVE], &click);
        let peak = (0..y.len()).max_by(|&a, &b| y[a].abs().total_cmp(&y[b].abs())).unwrap();
        assert_eq!(peak, 100 + lat);
    }

    #[test]
    fn order_changes_the_result_and_is_repaired() {
        let (p, sh) = setup();
        p.by_id("fx.drive.mix").unwrap().set(1.0).unwrap();
        p.by_id("fx.drive.drive").unwrap().set(20.0).unwrap();
        p.by_id("fx.filter.cutoff").unwrap().set(300.0).unwrap();
        let x = sine(110.0, 0.5, 24_000);
        let a = run(&p, &sh, &[FX_DRIVE, FX_FILTER], &x); // default: drive, then filter
        p.move_fx(FX_FILTER, 0);
        assert_eq!(p.fx_order()[0], FX_FILTER);
        let b = run(&p, &sh, &[FX_DRIVE, FX_FILTER], &x);
        let d = rms(&a[12_000..].iter().zip(&b[12_000..]).map(|(u, v)| u - v).collect::<Vec<_>>());
        assert!(d > 0.05, "{d}");
        // a broken stored order still runs every unit once
        for o in &p.fx_order {
            o.set(2.0).unwrap();
        }
        let mut seen = p.fx_order().to_vec();
        seen.sort();
        assert_eq!(seen, (0..NFX).collect::<Vec<_>>());
    }

    #[test]
    fn modulation_slots_move_effect_settings_not_knobs() {
        let (p, sh) = setup();
        let s = p.fx_mod_assign(FX_FILTER, 1).unwrap();
        assert_eq!(s, 0);
        assert_eq!(p.fx_mod_assign(FX_FILTER, 1), Some(0), "reuses its slot");
        assert_eq!(p.fx_target_name(FX_FILTER, 1), "FILTER CUTOFF");
        assert_eq!(p.fx_mod_assign(FX_COMP, 0), Some(1));
        let cut = p.by_id("fx.filter.cutoff").unwrap();
        cut.set(200.0).unwrap();
        // pretend a note is playing whose matrix sends +0.5 to FX A
        let mut dest = [0.0; ND];
        dest[D_FX[0]] = 0.5;
        sh.publish(&[0.0; NS], &dest);
        sh.publish_voices(1, [0, 0], None, 0.0);
        let x = sine(2000.0, 0.5, 24_000);
        let moved = run(&p, &sh, &[FX_FILTER], &x);
        sh.publish_voices(0, [0, 0], None, 0.0);
        let still = run(&p, &sh, &[FX_FILTER], &x);
        assert!(rms(&moved[12_000..]) > 10.0 * rms(&still[12_000..]), "cutoff opened");
        assert_eq!(cut.get(), 200.0, "knob untouched");
    }
}
