//! Every user-facing control is a Soniclaw [`Parameter`]: an atomic value the UI
//! writes and the audio thread reads once per block, with no locks.

use crate::core::{Error, Parameter, ParameterInfo};
use std::sync::Arc;

pub type P = Arc<Parameter>;

/// Modulation sources, in matrix-row order.
pub const SOURCES: [&str; 16] = [
    "ENV 2", "ENV 3", "LFO 1", "LFO 2", "VELO", "KEY", "WHEEL", "AFTER", "RAND", "M1", "M2", "M3",
    "M4", "MSEG1", "MSEG2", "SLIDE",
];
pub const SRC_ENV2: usize = 0;
pub const SRC_ENV3: usize = 1;
pub const SRC_LFO1: usize = 2;
pub const SRC_LFO2: usize = 3;
pub const SRC_VEL: usize = 4;
pub const SRC_KEY: usize = 5;
pub const SRC_WHEEL: usize = 6;
pub const SRC_AFTER: usize = 7;
pub const SRC_RAND: usize = 8;
pub const SRC_MACRO: usize = 9;
/// MSEG 1 and 2 (appended, so older presets' matrix routes keep their numbers).
pub const SRC_MSEG: usize = 13;
/// Slide: CC 74 (per note with MPE), or a host's per-note brightness.
pub const SRC_SLIDE: usize = 15;

/// Modulation destinations, in matrix-column order.
pub const DESTS: [&str; 18] = [
    "E1 POS", "E1 PITCH", "E1 LEVEL", "E1 WARP", "E2 POS", "E2 PITCH", "E2 LEVEL", "E2 WARP",
    "DETUNE", "F1 CUT", "F1 RES", "F2 CUT", "AMP", "PAN", "FX A", "FX B", "FX C", "FX D",
];
pub const D_POS: [usize; 2] = [0, 4];
pub const D_PITCH: [usize; 2] = [1, 5];
pub const D_LEVEL: [usize; 2] = [2, 6];
pub const D_WARP: [usize; 2] = [3, 7];
pub const D_DETUNE: usize = 8;
pub const D_CUT: [usize; 2] = [9, 11];
pub const D_RES: usize = 10;
pub const D_AMP: usize = 12;
pub const D_PAN: usize = 13;
/// Four effect-modulation slots; each slot picks which effect setting it moves.
pub const D_FX: [usize; 4] = [14, 15, 16, 17];
pub const FX_MOD_SLOTS: usize = 4;
pub const NS: usize = SOURCES.len();
pub const ND: usize = DESTS.len();

/// How far a full-scale (amount = 1) route moves each destination.
pub const DEST_SCALE: [f32; ND] = [
    1.0,  // position, normalised
    24.0, // pitch, semitones
    1.0,  // level
    1.0,  // warp amount
    1.0, 24.0, 1.0, 1.0, // engine 2
    1.0, // detune, normalised
    6.0, // cutoff, octaves
    1.0, // resonance
    6.0, // filter 2 cutoff, octaves
    1.0, // amp
    1.0, // pan
    1.0, 1.0, 1.0, 1.0, // FX A–D: fractions of the target knob's travel
];

pub const WARP_MODES: [&str; 4] = ["OFF", "BEND", "SYNC", "MIRR"];
pub const FILTER_TYPES: [&str; 6] = ["LP24", "LP12", "BP", "HP", "NOTCH", "LADDER"];
/// Oscillator oversampling choices (used only when an engine warps or does FM).
pub const QUALITY: [&str; 3] = ["1×", "2×", "4×"];
pub const ROUTINGS: [&str; 3] = ["SERIAL", "PARALLEL", "F1 ONLY"];
pub const LFO_SHAPES: [&str; 6] = ["SIN", "TRI", "SAW", "RMP", "SQR", "S&H"];
pub const VOICE_MODES: [&str; 3] = ["POLY", "MONO", "LEGATO"];

/// Oscillator engine types.
pub const ENGINE_TYPES: [&str; 4] = ["WAVE", "ANALOG", "FM", "SAMPLE"];
pub const ENG_WAVE: usize = 0;
pub const ENG_ANALOG: usize = 1;
pub const ENG_FM: usize = 2;
pub const ENG_SAMPLE: usize = 3;
pub const SAMPLE_MODES: [&str; 2] = ["SAMPLER", "GRANULAR"];
/// FM modulator : carrier frequency ratios.
pub const FM_RATIOS: [f32; 16] = [
    0.25, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 11.0, 13.0,
];
pub const FM_RATIO_NAMES: [&str; 16] = [
    "1/4", "1/2", "1", "1.5", "2", "2.5", "3", "3.5", "4", "5", "6", "7", "8", "9", "11", "13",
];

/// Factory tables plus room for imported ones; the table parameter's range is fixed
/// so presets and automation stay stable when tables are imported.
pub const MAX_USER_TABLES: usize = 16;

/// Tempo divisions: label and length in beats (quarter notes).
pub const DIVS: [(&str, f64); 16] = [
    ("4 BARS", 16.0),
    ("2 BARS", 8.0),
    ("1/1", 4.0),
    ("1/2", 2.0),
    ("1/2 D", 3.0),
    ("1/2 T", 4.0 / 3.0),
    ("1/4", 1.0),
    ("1/4 D", 1.5),
    ("1/4 T", 2.0 / 3.0),
    ("1/8", 0.5),
    ("1/8 D", 0.75),
    ("1/8 T", 1.0 / 3.0),
    ("1/16", 0.25),
    ("1/16 D", 0.375),
    ("1/16 T", 1.0 / 6.0),
    ("1/32", 0.125),
];
pub const DIV_NAMES: [&str; 16] = [
    "4 BARS", "2 BARS", "1/1", "1/2", "1/2 D", "1/2 T", "1/4", "1/4 D", "1/4 T", "1/8", "1/8 D",
    "1/8 T", "1/16", "1/16 D", "1/16 T", "1/32",
];

/// Length of division `i` in seconds at `bpm`.
pub fn div_seconds(i: usize, bpm: f32) -> f32 {
    (DIVS[i.min(DIVS.len() - 1)].1 * 60.0 / bpm.max(1.0) as f64) as f32
}

pub const ARP_MODES: [&str; 6] = ["UP", "DOWN", "UP/DN", "RAND", "ORDER", "CHORD"];
pub const ARP_STEPS: usize = 16;

pub struct StepParams {
    pub on: P,
    pub vel: P,
    pub trans: P,
}

pub struct ArpParams {
    pub on: P,
    pub mode: P,
    pub rate: P,
    pub octaves: P,
    pub gate: P,
    pub swing: P,
    pub latch: P,
    pub length: P,
    pub steps: Vec<StepParams>,
    /// Scale (index into `ARP_SCALES`, 0 = off) and its root (0 = C).
    pub scale: P,
    pub root: P,
    /// Chord memory: each key plays the stored chord, built on that key.
    pub chord_mem: P,
    /// The stored chord as a bit mask of semitones above the key (bits 0–23).
    pub chord: P,
}

/// Scales for the arp: name and the semitones in it (bit n = n semitones above the root).
pub const ARP_SCALES: [(&str, u16); 12] = [
    ("OFF", 0xFFF),
    ("MAJOR", 0b1010_1011_0101),
    ("MINOR", 0b0101_1010_1101),
    ("DORIAN", 0b0110_1010_1101),
    ("PHRYGIAN", 0b0101_1010_1011),
    ("LYDIAN", 0b1010_1101_0101),
    ("MIXOLYDIAN", 0b0110_1011_0101),
    ("HARM MINOR", 0b1001_1010_1101),
    ("MAJ PENTA", 0b0010_1001_0101),
    ("MIN PENTA", 0b0100_1010_1001),
    ("BLUES", 0b0100_1110_1001),
    ("WHOLE TONE", 0b0101_0101_0101),
];
pub const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// Default chord memory: a major triad.
pub const DEFAULT_CHORD: u32 = 0b1001_0001;

pub const NFX: usize = 8;
pub const FX_NAMES: [&str; NFX] = ["DRIVE", "CHORUS", "PHASER", "DELAY", "REVERB", "EQ", "COMP", "FILTER"];
pub const FX_DRIVE: usize = 0;
pub const FX_CHORUS: usize = 1;
pub const FX_PHASER: usize = 2;
pub const FX_REVERB: usize = 4;
pub const FX_DELAY: usize = 3;
pub const FX_EQ: usize = 5;
pub const FX_COMP: usize = 6;
pub const FX_FILTER: usize = 7;
pub const FX_PREFIX: [&str; NFX] = [
    "fx.drive",
    "fx.chorus",
    "fx.phaser",
    "fx.delay",
    "fx.reverb",
    "fx.eq",
    "fx.comp",
    "fx.filter",
];
/// Default processing order (unit indices).
pub const DEFAULT_FX_ORDER: [usize; NFX] = [FX_DRIVE, FX_FILTER, FX_EQ, FX_COMP, 1, 2, FX_DELAY, 4];
pub const FX_FILTER_TYPES: [&str; 6] = ["LP24", "LP12", "BP", "HP", "NOTCH", "LADDER"];

pub struct EngineParams {
    pub on: P,
    pub table: P,
    pub pos: P,
    pub coarse: P,
    pub fine: P,
    pub level: P,
    pub pan: P,
    pub unison: P,
    pub detune: P,
    pub spread: P,
    pub warp_mode: P,
    pub warp: P,
    /// WAVE / ANALOG / FM.
    pub kind: P,
    /// FM ratio index into `FM_RATIOS`.
    pub ratio: P,
    /// SAMPLE engine: which sample, SAMPLER / GRANULAR, loop, root note.
    pub sample: P,
    pub smp_mode: P,
    pub smp_loop: P,
    pub root: P,
    /// Granular: grains per second, position randomness, scan speed
    /// (× real time), per-grain pitch randomness.
    pub density: P,
    pub spray: P,
    pub scan: P,
    pub jitter: P,
}

pub struct FilterParams {
    pub kind: P,
    pub cutoff: P,
    pub res: P,
    pub drive: P,
    pub key: P,
}

pub struct EnvParams {
    pub a: P,
    pub d: P,
    pub s: P,
    pub r: P,
}

pub struct LfoParams {
    pub shape: P,
    pub rate: P,
    pub retrig: P,
    pub sync: P,
    pub div: P,
}

/// Most points an MSEG curve can have.
pub const MSEG_POINTS: usize = 16;
pub const MSEG_MODES: [&str; 2] = ["ENV", "LOOP"];

/// A drawable modulator: `points` points (x 0..1 time, y 0..1 level) joined by
/// segments; `curve[i]` bends the segment that starts at point i (−1..1).
pub struct MsegParams {
    pub mode: P,
    /// Length of one pass in seconds (when not synced).
    pub time: P,
    pub sync: P,
    pub div: P,
    pub points: P,
    pub x: Vec<P>,
    pub y: Vec<P>,
    pub curve: Vec<P>,
}

pub struct Params {
    pub eng: [EngineParams; 2],
    pub noise: P,
    pub filt: [FilterParams; 2],
    pub routing: P,
    pub amp: EnvParams,
    pub velocity: P,
    pub env: [EnvParams; 2],
    pub lfo: [LfoParams; 2],
    pub mseg: [MsegParams; 2],
    pub macros: [P; 4],
    /// `matrix[src * ND + dst]`, −1..=1.
    pub matrix: Vec<P>,
    pub mode: P,
    pub glide: P,
    pub bend: P,
    /// Oscillator oversampling: 0 = off, 1 = 2×, 2 = 4×.
    pub quality: P,
    /// MPE: per-note pitch, pressure and slide on MIDI channels 2–16.
    pub mpe: P,
    /// Pitch-bend range of MPE member channels, in semitones.
    pub mpe_bend: P,
    pub volume: P,
    pub wheel: P,
    pub fx_on: [P; NFX],
    /// Parameters owned by Soniclaw's `AutomatedEffect`s, one list per FX slot.
    pub fx: [Vec<P>; NFX],
    /// `fx.order1..8`: which unit runs in each position.
    pub fx_order: Vec<P>,
    /// `fxmod1..4.target`: 0 = none, else 1 + index into `fx_targets`.
    pub fx_mod: Vec<P>,
    /// Effect settings a modulation slot can move: (unit, setting index).
    pub fx_targets: Vec<(usize, usize)>,
    /// Tempo used when no host clock is present.
    pub bpm: P,
    pub delay_sync: P,
    pub delay_div: P,
    pub arp: ArpParams,
    /// Every parameter, for presets.
    pub all: Vec<P>,
}

fn p(
    all: &mut Vec<P>,
    id: &str,
    name: &str,
    min: f32,
    max: f32,
    default: f32,
    unit: &str,
) -> Result<P, Error> {
    let p = Arc::new(Parameter::new(ParameterInfo {
        id,
        name,
        min,
        max,
        default,
        unit,
    })?);
    all.push(p.clone());
    Ok(p)
}

impl Params {
    /// Position of `p` in `all` (the index MIDI learn and undo use).
    pub fn index_of(&self, p: &P) -> Option<usize> {
        self.all.iter().position(|q| Arc::ptr_eq(q, p))
    }

    pub fn new(factory_tables: usize) -> Result<Self, Error> {
        let table_count = factory_tables + MAX_USER_TABLES;
        let mut all = vec![];
        let a = &mut all;
        let engine =
            |a: &mut Vec<P>, i: usize, table: f32, on: f32| -> Result<EngineParams, Error> {
                let k = |s: &str| format!("eng{}.{s}", i + 1);
                Ok(EngineParams {
                    on: p(a, &k("on"), "On", 0.0, 1.0, on, "")?,
                    table: p(
                        a,
                        &k("table"),
                        "Table",
                        0.0,
                        (table_count - 1) as f32,
                        table,
                        "",
                    )?,
                    pos: p(a, &k("pos"), "Position", 0.0, 1.0, 0.0, "")?,
                    coarse: p(a, &k("coarse"), "Coarse", -24.0, 24.0, 0.0, "st")?,
                    fine: p(a, &k("fine"), "Fine", -100.0, 100.0, 0.0, "ct")?,
                    level: p(a, &k("level"), "Level", 0.0, 1.0, 0.8, "")?,
                    pan: p(a, &k("pan"), "Pan", -1.0, 1.0, 0.0, "")?,
                    unison: p(a, &k("unison"), "Unison", 1.0, 7.0, 1.0, "")?,
                    detune: p(a, &k("detune"), "Detune", 0.0, 1.0, 0.2, "")?,
                    spread: p(a, &k("spread"), "Spread", 0.0, 1.0, 0.6, "")?,
                    warp_mode: p(a, &k("warp_mode"), "Warp mode", 0.0, 3.0, 0.0, "")?,
                    warp: p(a, &k("warp"), "Warp", 0.0, 1.0, 0.0, "")?,
                    kind: p(a, &k("type"), "Engine type", 0.0, 3.0, 0.0, "")?,
                    ratio: p(a, &k("fm_ratio"), "FM ratio", 0.0, 15.0, 2.0, "")?,
                    sample: p(a, &k("sample"), "Sample", 0.0, (crate::samples::FACTORY_SAMPLES.len() + crate::samples::MAX_USER_SAMPLES - 1) as f32, 0.0, "")?,
                    smp_mode: p(a, &k("smp_mode"), "Sample mode", 0.0, 1.0, 1.0, "")?,
                    smp_loop: p(a, &k("smp_loop"), "Sample loop", 0.0, 1.0, 0.0, "")?,
                    root: p(a, &k("root"), "Root note", 0.0, 127.0, 48.0, "")?,
                    density: p(a, &k("density"), "Grain density", 2.0, 200.0, 30.0, "/s")?,
                    spray: p(a, &k("spray"), "Grain spray", 0.0, 1.0, 0.1, "")?,
                    scan: p(a, &k("scan"), "Scan speed", -2.0, 2.0, 0.25, "×")?,
                    jitter: p(a, &k("jitter"), "Grain pitch jitter", 0.0, 1.0, 0.0, "")?,
                })
            };
        let eng = [engine(a, 0, 0.0, 1.0)?, engine(a, 1, 1.0, 0.0)?];
        let noise = p(a, "noise.level", "Noise", 0.0, 1.0, 0.0, "")?;
        let filter =
            |a: &mut Vec<P>, i: usize, kind: f32, cutoff: f32| -> Result<FilterParams, Error> {
                let k = |s: &str| format!("f{}.{s}", i + 1);
                Ok(FilterParams {
                    kind: p(a, &k("type"), "Type", 0.0, 5.0, kind, "")?,
                    cutoff: p(a, &k("cutoff"), "Cutoff", 20.0, 20_000.0, cutoff, "Hz")?,
                    res: p(a, &k("res"), "Resonance", 0.0, 1.0, 0.2, "")?,
                    drive: p(a, &k("drive"), "Drive", 0.0, 1.0, 0.0, "")?,
                    key: p(a, &k("key"), "Key track", 0.0, 1.0, 0.0, "")?,
                })
            };
        let filt = [filter(a, 0, 0.0, 2400.0)?, filter(a, 1, 3.0, 40.0)?];
        let routing = p(a, "filter.routing", "Routing", 0.0, 2.0, 2.0, "")?;
        let env = |a: &mut Vec<P>,
                   pre: &str,
                   at: f32,
                   d: f32,
                   s: f32,
                   r: f32|
         -> Result<EnvParams, Error> {
            Ok(EnvParams {
                a: p(a, &format!("{pre}.a"), "Attack", 0.001, 8.0, at, "s")?,
                d: p(a, &format!("{pre}.d"), "Decay", 0.001, 8.0, d, "s")?,
                s: p(a, &format!("{pre}.s"), "Sustain", 0.0, 1.0, s, "")?,
                r: p(a, &format!("{pre}.r"), "Release", 0.001, 8.0, r, "s")?,
            })
        };
        let amp = env(a, "amp", 0.005, 0.4, 0.8, 0.35)?;
        let velocity = p(a, "amp.velocity", "Velocity", 0.0, 1.0, 0.5, "")?;
        let envs = [
            env(a, "env2", 0.01, 0.6, 0.2, 0.5)?,
            env(a, "env3", 0.8, 1.5, 0.5, 1.2)?,
        ];
        let lfo = |a: &mut Vec<P>, i: usize, shape: f32, rate: f32| -> Result<LfoParams, Error> {
            Ok(LfoParams {
                shape: p(
                    a,
                    &format!("lfo{}.shape", i + 1),
                    "Shape",
                    0.0,
                    5.0,
                    shape,
                    "",
                )?,
                rate: p(
                    a,
                    &format!("lfo{}.rate", i + 1),
                    "Rate",
                    0.02,
                    20.0,
                    rate,
                    "Hz",
                )?,
                retrig: p(
                    a,
                    &format!("lfo{}.retrig", i + 1),
                    "Retrigger",
                    0.0,
                    1.0,
                    1.0,
                    "",
                )?,
                sync: p(
                    a,
                    &format!("lfo{}.sync", i + 1),
                    "Tempo sync",
                    0.0,
                    1.0,
                    0.0,
                    "",
                )?,
                div: p(
                    a,
                    &format!("lfo{}.div", i + 1),
                    "Sync rate",
                    0.0,
                    15.0,
                    6.0,
                    "",
                )?,
            })
        };
        let lfos = [lfo(a, 0, 0.0, 0.8)?, lfo(a, 1, 1.0, 5.0)?];
        // MSEG 1: an attack–decay envelope; MSEG 2: a looping rise-and-fall
        let mseg = |a: &mut Vec<P>, i: usize, mode: f32, div: f32, pts: &[(f32, f32, f32)]| -> Result<MsegParams, Error> {
            let k = |n: &str| format!("mseg{}.{n}", i + 1);
            let (mut x, mut y, mut curve) = (vec![], vec![], vec![]);
            for j in 0..MSEG_POINTS {
                let (dx, dy, dc) = pts.get(j).copied().unwrap_or((1.0, 0.0, 0.0));
                x.push(p(a, &k(&format!("p{}.x", j + 1)), "Point time", 0.0, 1.0, dx, "")?);
                y.push(p(a, &k(&format!("p{}.y", j + 1)), "Point level", 0.0, 1.0, dy, "")?);
                curve.push(p(a, &k(&format!("p{}.curve", j + 1)), "Segment curve", -1.0, 1.0, dc, "")?);
            }
            Ok(MsegParams {
                mode: p(a, &k("mode"), "Mode", 0.0, 1.0, mode, "")?,
                time: p(a, &k("time"), "Time", 0.02, 30.0, 1.0, "s")?,
                sync: p(a, &k("sync"), "Tempo sync", 0.0, 1.0, 0.0, "")?,
                div: p(a, &k("div"), "Sync length", 0.0, 15.0, div, "")?,
                points: p(a, &k("points"), "Points", 2.0, MSEG_POINTS as f32, pts.len() as f32, "")?,
                x,
                y,
                curve,
            })
        };
        let msegs = [
            mseg(a, 0, 0.0, 2.0, &[(0.0, 0.0, -0.3), (0.06, 1.0, -0.5), (0.4, 0.45, -0.4), (1.0, 0.0, 0.0)])?,
            mseg(a, 1, 1.0, 2.0, &[(0.0, 0.0, -0.4), (0.5, 1.0, 0.4), (1.0, 0.0, 0.0)])?,
        ];
        let macros = [
            p(a, "macro1", "Macro 1", 0.0, 1.0, 0.0, "")?,
            p(a, "macro2", "Macro 2", 0.0, 1.0, 0.0, "")?,
            p(a, "macro3", "Macro 3", 0.0, 1.0, 0.0, "")?,
            p(a, "macro4", "Macro 4", 0.0, 1.0, 0.0, "")?,
        ];
        let mut matrix = Vec::with_capacity(NS * ND);
        for s in 0..NS {
            for d in 0..ND {
                matrix.push(p(a, &format!("mod.{s}.{d}"), "Amount", -1.0, 1.0, 0.0, "")?);
            }
        }
        let mode = p(a, "voice.mode", "Voice mode", 0.0, 2.0, 0.0, "")?;
        let glide = p(a, "voice.glide", "Glide", 0.0, 2.0, 0.0, "s")?;
        let bend = p(a, "voice.bend", "Bend range", 0.0, 24.0, 2.0, "st")?;
        let quality = p(a, "voice.quality", "Oversampling", 0.0, 2.0, 1.0, "")?;
        let mpe = p(a, "mpe.on", "MPE", 0.0, 1.0, 0.0, "")?;
        let mpe_bend = p(a, "mpe.bend", "MPE bend range", 1.0, 96.0, 48.0, "st")?;
        let volume = p(a, "master.volume", "Volume", 0.0, 1.0, 0.8, "")?;
        let wheel = p(a, "perf.wheel", "Mod wheel", 0.0, 1.0, 0.0, "")?;
        let fx_on = [
            p(a, "fx.drive.on", "Drive", 0.0, 1.0, 0.0, "")?,
            p(a, "fx.chorus.on", "Chorus", 0.0, 1.0, 0.0, "")?,
            p(a, "fx.phaser.on", "Phaser", 0.0, 1.0, 0.0, "")?,
            p(a, "fx.delay.on", "Delay", 0.0, 1.0, 1.0, "")?,
            p(a, "fx.reverb.on", "Reverb", 0.0, 1.0, 1.0, "")?,
            p(a, "fx.eq.on", "EQ", 0.0, 1.0, 0.0, "")?,
            p(a, "fx.comp.on", "Compressor", 0.0, 1.0, 0.0, "")?,
            p(a, "fx.filter.on", "Filter FX", 0.0, 1.0, 0.0, "")?,
        ];
        let mut fx: [Vec<P>; NFX] = Default::default();
        for (i, slot) in fx.iter_mut().enumerate() {
            // Terranos's own units (see dsp::fx); the order of each list matters
            let own: Option<Vec<P>> = match i {
                FX_DRIVE => Some(vec![
                    p(a, "fx.drive.drive", "Drive", 0.0, 32.0, 2.0, "")?,
                    p(a, "fx.drive.mix", "Drive mix", 0.0, 1.0, 0.5, "")?,
                    p(a, "fx.drive.type", "Drive type", 0.0, 5.0, 0.0, "")?,
                    p(a, "fx.drive.tone", "Drive tone", 0.0, 1.0, 1.0, "")?,
                ]),
                FX_EQ => Some(vec![
                    p(a, "fx.eq.low_db", "EQ low gain", -18.0, 18.0, 0.0, "dB")?,
                    p(a, "fx.eq.low_hz", "EQ low freq", 30.0, 1000.0, 120.0, "Hz")?,
                    p(a, "fx.eq.mid_db", "EQ mid gain", -18.0, 18.0, 0.0, "dB")?,
                    p(a, "fx.eq.mid_hz", "EQ mid freq", 100.0, 10_000.0, 1000.0, "Hz")?,
                    p(a, "fx.eq.mid_q", "EQ mid Q", 0.2, 8.0, 0.9, "")?,
                    p(a, "fx.eq.high_db", "EQ high gain", -18.0, 18.0, 0.0, "dB")?,
                    p(a, "fx.eq.high_hz", "EQ high freq", 1000.0, 18_000.0, 6000.0, "Hz")?,
                ]),
                FX_COMP => Some(vec![
                    p(a, "fx.comp.threshold_db", "Threshold", -48.0, 0.0, -18.0, "dB")?,
                    p(a, "fx.comp.ratio", "Ratio", 1.0, 20.0, 4.0, ":1")?,
                    p(a, "fx.comp.attack_ms", "Attack", 0.1, 100.0, 10.0, "ms")?,
                    p(a, "fx.comp.release_ms", "Release", 10.0, 1000.0, 120.0, "ms")?,
                    p(a, "fx.comp.makeup_db", "Makeup", 0.0, 24.0, 0.0, "dB")?,
                    p(a, "fx.comp.mix", "Comp mix", 0.0, 1.0, 1.0, "")?,
                ]),
                FX_FILTER => Some(vec![
                    p(a, "fx.filter.type", "Filter FX type", 0.0, 5.0, 0.0, "")?,
                    p(a, "fx.filter.cutoff", "Filter FX cutoff", 20.0, 20_000.0, 2000.0, "Hz")?,
                    p(a, "fx.filter.res", "Filter FX resonance", 0.0, 1.0, 0.3, "")?,
                    p(a, "fx.filter.drive", "Filter FX drive", 0.0, 1.0, 0.0, "")?,
                    p(a, "fx.filter.mix", "Filter FX mix", 0.0, 1.0, 1.0, "")?,
                ]),
                _ => None,
            };
            if let Some(v) = own {
                *slot = v;
                continue;
            }
            if i == FX_DELAY {
                // Terranos's own ping-pong delay (see dsp::delay)
                *slot = vec![
                    p(a, "fx.delay.time_ms", "Time", 10.0, 2000.0, 375.0, "ms")?,
                    p(a, "fx.delay.feedback", "Feedback", 0.0, 0.95, 0.35, "")?,
                    p(a, "fx.delay.mix", "Mix", 0.0, 1.0, 0.22, "")?,
                    p(a, "fx.delay.tone", "Tone", 0.0, 1.0, 0.6, "")?,
                    p(a, "fx.delay.spread", "Ping-pong", 0.0, 1.0, 1.0, "")?,
                ];
                continue;
            }
            // chorus, phaser and reverb (ichos-dsp, see dsp::fx)
            *slot = match i {
                FX_CHORUS => vec![
                    p(a, "fx.chorus.rate_hz", "Rate", 0.02, 8.0, 0.7, "Hz")?,
                    p(a, "fx.chorus.depth_ms", "Depth", 0.0, 12.0, 3.0, "ms")?,
                    p(a, "fx.chorus.mix", "Mix", 0.0, 1.0, 0.15, "")?,
                    p(a, "fx.chorus.voices", "Voices", 1.0, 4.0, 2.0, "")?,
                    p(a, "fx.chorus.delay_ms", "Delay", 5.0, 30.0, 15.0, "ms")?,
                    p(a, "fx.chorus.feedback", "Feedback", -0.9, 0.9, 0.0, "")?,
                ],
                FX_PHASER => vec![
                    p(a, "fx.phaser.rate_hz", "Rate", 0.05, 5.0, 0.3, "Hz")?,
                    p(a, "fx.phaser.depth", "Depth", 0.0, 1.0, 0.7, "")?,
                    p(a, "fx.phaser.feedback", "Feedback", -0.8, 0.8, 0.3, "")?,
                    p(a, "fx.phaser.mix", "Mix", 0.0, 1.0, 0.5, "")?,
                    p(a, "fx.phaser.stages", "Stages", 1.0, 6.0, 3.0, "")?,
                ],
                _ => vec![
                    p(a, "fx.reverb.rt60", "Decay", 0.1, 15.0, 2.0, "s")?,
                    p(a, "fx.reverb.mix", "Mix", 0.0, 1.0, 0.25, "")?,
                    p(a, "fx.reverb.damping_hz", "Damping", 500.0, 16000.0, 6000.0, "Hz")?,
                    p(a, "fx.reverb.predelay_ms", "Predelay", 0.0, 200.0, 15.0, "ms")?,
                    p(a, "fx.reverb.diffusion", "Diffusion", 0.0, 1.0, 0.7, "")?,
                    p(a, "fx.reverb.modulation", "Modulation", 0.0, 1.0, 0.3, "")?,
                ],
            };
        }
        let fx_order = (0..NFX)
            .map(|i| p(a, &format!("fx.order{}", i + 1), "FX order", 0.0, (NFX - 1) as f32, DEFAULT_FX_ORDER[i] as f32, ""))
            .collect::<Result<Vec<_>, _>>()?;
        // every continuous effect setting can be a modulation target
        let fx_targets: Vec<(usize, usize)> = (0..NFX)
            .flat_map(|i| {
                let f = &fx[i];
                (0..f.len()).filter(move |&j| !is_stepped_fx(f[j].info().id)).map(move |j| (i, j))
            })
            .collect();
        let fx_mod = (0..FX_MOD_SLOTS)
            .map(|s| p(a, &format!("fxmod{}.target", s + 1), "FX mod target", 0.0, fx_targets.len() as f32, 0.0, ""))
            .collect::<Result<Vec<_>, _>>()?;
        let bpm = p(a, "clock.bpm", "Tempo", 40.0, 240.0, 120.0, "bpm")?;
        let delay_sync = p(a, "fx.delay.sync", "Delay sync", 0.0, 1.0, 0.0, "")?;
        let delay_div = p(a, "fx.delay.div", "Delay division", 0.0, 15.0, 10.0, "")?;
        let arp_extra = (
            p(a, "arp.scale", "Arp scale", 0.0, (ARP_SCALES.len() - 1) as f32, 0.0, "")?,
            p(a, "arp.root", "Arp scale root", 0.0, 11.0, 0.0, "")?,
            p(a, "arp.chord_mem", "Chord memory", 0.0, 1.0, 0.0, "")?,
            p(a, "arp.chord", "Stored chord", 1.0, 16_777_215.0, DEFAULT_CHORD as f32, "")?,
        );
        let arp = ArpParams {
            scale: arp_extra.0,
            root: arp_extra.1,
            chord_mem: arp_extra.2,
            chord: arp_extra.3,
            on: p(a, "arp.on", "Arp", 0.0, 1.0, 0.0, "")?,
            mode: p(a, "arp.mode", "Arp mode", 0.0, 5.0, 0.0, "")?,
            rate: p(a, "arp.rate", "Arp rate", 0.0, 15.0, 12.0, "")?,
            octaves: p(a, "arp.octaves", "Arp octaves", 1.0, 4.0, 1.0, "")?,
            gate: p(a, "arp.gate", "Arp gate", 0.05, 1.0, 0.6, "")?,
            swing: p(a, "arp.swing", "Arp swing", 0.0, 1.0, 0.0, "")?,
            latch: p(a, "arp.latch", "Arp latch", 0.0, 1.0, 0.0, "")?,
            length: p(
                a,
                "arp.length",
                "Arp steps",
                1.0,
                ARP_STEPS as f32,
                ARP_STEPS as f32,
                "",
            )?,
            steps: (0..ARP_STEPS)
                .map(|i| {
                    Ok(StepParams {
                        on: p(
                            a,
                            &format!("arp.step{}.on", i + 1),
                            "Step on",
                            0.0,
                            1.0,
                            1.0,
                            "",
                        )?,
                        vel: p(
                            a,
                            &format!("arp.step{}.vel", i + 1),
                            "Step velocity",
                            0.0,
                            1.0,
                            1.0,
                            "",
                        )?,
                        trans: p(
                            a,
                            &format!("arp.step{}.trans", i + 1),
                            "Step transpose",
                            -12.0,
                            12.0,
                            0.0,
                            "st",
                        )?,
                    })
                })
                .collect::<Result<_, Error>>()?,
        };
        Ok(Self {
            eng,
            noise,
            filt,
            routing,
            amp,
            velocity,
            env: envs,
            lfo: lfos,
            mseg: msegs,
            macros,
            matrix,
            mode,
            glide,
            bend,
            quality,
            mpe,
            mpe_bend,
            volume,
            wheel,
            fx_on,
            fx,
            fx_order,
            fx_mod,
            fx_targets,
            bpm,
            delay_sync,
            delay_div,
            arp,
            all,
        })
    }

    pub fn amount(&self, src: usize, dst: usize) -> &P {
        &self.matrix[src * ND + dst]
    }

    /// Find a parameter by persistent ID.
    pub fn by_id(&self, id: &str) -> Option<&P> {
        self.all.iter().find(|p| p.info().id == id)
    }

    /// An FX parameter by its key inside the slot (e.g. `"mix"`).
    pub fn fx_param(&self, slot: usize, key: &str) -> Option<&P> {
        let id = format!("{}.{key}", FX_PREFIX[slot]);
        self.fx[slot].iter().find(|p| p.info().id == id)
    }

    /// The processing order: a permutation of the units (repaired if the
    /// stored values repeat a unit).
    pub fn fx_order(&self) -> [usize; NFX] {
        let mut out = [usize::MAX; NFX];
        let mut used = [false; NFX];
        let mut n = 0;
        for p in &self.fx_order {
            let u = idx(p).min(NFX - 1);
            if !used[u] {
                used[u] = true;
                out[n] = u;
                n += 1;
            }
        }
        for u in DEFAULT_FX_ORDER {
            if !used[u] {
                used[u] = true;
                out[n] = u;
                n += 1;
            }
        }
        out
    }

    pub fn set_fx_order(&self, order: &[usize; NFX]) {
        for (p, u) in self.fx_order.iter().zip(order) {
            let _ = p.set(*u as f32);
        }
    }

    /// Move unit `u` to position `to` in the chain.
    pub fn move_fx(&self, u: usize, to: usize) {
        let mut o: Vec<usize> = self.fx_order().to_vec();
        if let Some(from) = o.iter().position(|x| *x == u) {
            o.remove(from);
            o.insert(to.min(NFX - 1), u);
            let mut a = [0; NFX];
            a.copy_from_slice(&o);
            self.set_fx_order(&a);
        }
    }

    /// The effect setting modulation slot `s` moves, as (unit, setting index).
    pub fn fx_mod_target(&self, s: usize) -> Option<(usize, usize)> {
        let t = idx(self.fx_mod.get(s)?);
        if t == 0 {
            None
        } else {
            self.fx_targets.get(t - 1).copied()
        }
    }

    /// The slot already moving `(unit, setting)`, if any.
    pub fn fx_mod_slot_for(&self, unit: usize, j: usize) -> Option<usize> {
        (0..FX_MOD_SLOTS).find(|&s| self.fx_mod_target(s) == Some((unit, j)))
    }

    /// A slot for `(unit, setting)`: the one already assigned, else the first
    /// free one (assigning it). None when all four are in use.
    pub fn fx_mod_assign(&self, unit: usize, j: usize) -> Option<usize> {
        if let Some(s) = self.fx_mod_slot_for(unit, j) {
            return Some(s);
        }
        let t = self.fx_targets.iter().position(|x| *x == (unit, j))?;
        let s = (0..FX_MOD_SLOTS).find(|&s| self.fx_mod_target(s).is_none())?;
        // a slot that's free may still have routes from earlier: start clean
        for src in 0..NS {
            let _ = self.amount(src, D_FX[s]).set(0.0);
        }
        let _ = self.fx_mod[s].set((t + 1) as f32);
        Some(s)
    }

    /// Readable name of a target: "REVERB MIX".
    pub fn fx_target_name(&self, unit: usize, j: usize) -> String {
        let id = self.fx[unit][j].info().id;
        let key = id.rsplit('.').next().unwrap_or(id);
        let key = key.trim_end_matches("_ms").trim_end_matches("_hz").trim_end_matches("_db").replace('_', " ");
        format!("{} {}", FX_NAMES[unit], key.to_uppercase())
    }

    /// Reset everything to defaults.
    pub fn reset(&self) {
        for p in &self.all {
            let _ = p.set(p.info().default);
        }
    }
}

/// Read an enum/stepped parameter as an index.
pub fn idx(p: &P) -> usize {
    p.get().round().max(0.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_fx_found() {
        let p = Params::new(12).unwrap();
        let mut ids: Vec<_> = p.all.iter().map(|p| p.info().id.to_string()).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
        for (slot, keys) in [
            (0, &["drive", "mix"][..]),
            (1, &["rate_hz", "mix"]),
            (2, &["rate_hz", "feedback", "mix"]),
            (3, &["time_ms", "feedback", "mix", "tone", "spread"]),
            (4, &["rt60", "mix"]),
        ] {
            for k in keys {
                assert!(p.fx_param(slot, k).is_some(), "missing fx {slot} {k}");
            }
        }
    }
}

/// Effect settings that pick a mode or count rather than a continuous value
/// (not offered as modulation targets).
pub fn is_stepped_fx(id: &str) -> bool {
    [".type", ".voices", ".stages"].iter().any(|s| id.ends_with(s))
}
