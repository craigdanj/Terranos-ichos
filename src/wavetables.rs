//! Factory wavetables.
//!
//! Each table is a sequence of single-cycle frames. Every frame is stored as a
//! set of band-limited "mip" levels a third of an octave apart — level *k*
//! keeps at most 1023 × 2^(−k/3) harmonics, and every count from 16 down —
//! stored with at least [`STORAGE`]
//! samples per cycle of its highest harmonic (and never fewer than
//! [`MIN_LEVEL_LEN`]). At play time the oscillator picks the richest level
//! whose harmonics stay below Nyquist (see [`Bank::level_for`]), and reads it
//! with 4-point cubic interpolation. Octave-spaced levels lost up to the whole 10–20 kHz
//! band just above each level change; third-octave spacing keeps notes within
//! a fraction of a dB of a perfect oscillator. Fine storage and
//! cubic reads together keep interpolation images (aliasing) below about
//! −80 dB on every factory table from C2 up, where linear reads of 4× storage
//! reached −28 dB. Spectra are computed with the Ichos FFT.

use crate::core::Error;
use ichos::dsp::{Complex32, Fft as FftProcessor};
use std::f32::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Generation resolution of one frame.
pub const FRAME_LEN: usize = 2048;
/// Frames per factory table.
pub const FRAMES: usize = 32;
/// Points per frame kept for the UI's 3-D view.
pub const DISPLAY_LEN: usize = 128;
const TOP_HARMONIC: usize = FRAME_LEN / 2 - 1;
/// Samples stored per cycle of a level's highest harmonic (at least).
const STORAGE: usize = 16;
/// Longest stored level (other than level 0, the frame itself).
const MAX_LEVEL_LEN: usize = 4096;
/// Headroom under Nyquist for plain playback: pitch can rise ~3% before a
/// level is re-chosen.
const NYQUIST_MARGIN: f32 = 0.97;
/// Shortest stored level: the high-note levels have few harmonics, but cubic
/// reads still need many samples per cycle of them.
const MIN_LEVEL_LEN: usize = 256;

struct Level {
    data: Vec<f32>,
    mask: usize,
}

struct Frame {
    levels: Vec<Level>,
}

pub struct Table {
    pub name: String,
    /// Imported by the user (not a factory table).
    pub user: bool,
    frames: Vec<Frame>,
    /// Down-sampled frames for drawing.
    pub display: Vec<Vec<f32>>,
}

pub struct Bank {
    pub tables: Vec<Arc<Table>>,
    /// `levels[k]` = highest harmonic kept at mip level k.
    harmonics: Vec<usize>,
    /// How many of `tables` are factory tables (the rest are imported).
    factory: usize,
    /// Samples for the SAMPLE engine: factory first, then your own.
    pub samples: Vec<Arc<crate::samples::Sample>>,
    sample_factory: usize,
}

impl Bank {
    pub fn names(&self) -> Vec<String> {
        self.tables.iter().map(|t| t.name.clone()).collect()
    }

    /// Mip level for plain playback of a fundamental `hz` at `sr`: the richest
    /// whose harmonics stay below Nyquist, less a margin for pitch that rises
    /// before the next level choice. (Letting harmonics fold back above 20 kHz
    /// keeps a little more top end, but DRIVE turns those inaudible tones into
    /// audible ones: measured −75 → −48 dB at C6.)
    #[inline]
    pub fn level_for(&self, hz: f32, sr: f32) -> usize {
        self.level_below(hz, NYQUIST_MARGIN * 0.5 * sr)
    }

    /// Mip level for warped or modulated playback: harmonics stay below 0.45 ×
    /// `sr` with no folding, since warps and FM move them around, and only
    /// octave-spaced levels are used. Finer steps put harmonics closer to the
    /// limit, which warps then push over it (measured: up to 6 dB more aliasing
    /// at 1×).
    #[inline]
    pub fn level_for_warped(&self, hz: f32, sr: f32) -> usize {
        let max = (0.45 * sr / hz.max(1.0)) as usize;
        self.harmonics
            .iter()
            .position(|&h| h <= max && (h == TOP_HARMONIC || h.is_power_of_two()))
            .unwrap_or(self.harmonics.len() - 1)
    }

    /// The richest level whose highest harmonic of `hz` stays at or below `top` Hz.
    #[inline]
    fn level_below(&self, hz: f32, top: f32) -> usize {
        let max = (top / hz.max(1.0)) as usize;
        self.harmonics
            .iter()
            .position(|h| *h <= max)
            .unwrap_or(self.harmonics.len() - 1)
    }

    /// Read table `t` at `phase` (0..1), `pos` (0..1 across frames), mip `level`.
    #[inline]
    pub fn read(&self, t: usize, phase: f32, pos: f32, level: usize) -> f32 {
        let table = &self.tables[t.min(self.tables.len() - 1)];
        let n = table.frames.len();
        let fp = pos.clamp(0.0, 1.0) * (n - 1) as f32;
        let a = fp as usize;
        let b = (a + 1).min(n - 1);
        let frac = fp - a as f32;
        let la = &table.frames[a].levels[level];
        let x = read_level(la, phase);
        if frac <= 1e-6 {
            return x;
        }
        x + (read_level(&table.frames[b].levels[level], phase) - x) * frac
    }
}

/// 4-point, 3rd-order Lagrange interpolation over the level's cycle.
#[inline]
fn read_level(l: &Level, phase: f32) -> f32 {
    let pos = phase * l.data.len() as f32;
    let i = pos as usize;
    let t = pos - pos.floor();
    let at = |k: usize| l.data[k & l.mask];
    let (y0, y1, y2, y3) = (at(i.wrapping_sub(1)), at(i), at(i + 1), at(i + 2));
    let c1 = y2 - y0 * (1.0 / 3.0) - y1 * 0.5 - y3 * (1.0 / 6.0);
    let c2 = 0.5 * (y0 + y2) - y1;
    let c3 = (y3 - y0) * (1.0 / 6.0) + 0.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + y1
}

/// A frame generator: `(frame position 0..1, phase 0..1) -> sample`.
type Gen = fn(f32, f32) -> f32;

/// Additive helper: sum of `amp(k)` × sin(2πkx) for k in 1..=n.
fn additive(x: f32, n: usize, amp: impl Fn(usize) -> f32) -> f32 {
    (1..=n).map(|k| amp(k) * (TAU * k as f32 * x).sin()).sum()
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

fn basic_shapes(t: f32, x: f32) -> f32 {
    let sine = (TAU * x).sin();
    let tri = if x < 0.25 {
        4.0 * x
    } else if x < 0.75 {
        2.0 - 4.0 * x
    } else {
        4.0 * x - 4.0
    };
    let saw = 1.0 - 2.0 * ((x + 0.5) % 1.0);
    let sq = if x < 0.5 { 1.0 } else { -1.0 };
    let s = t * 3.0;
    match s as usize {
        0 => lerp(sine, tri, s),
        1 => lerp(tri, saw, s - 1.0),
        _ => lerp(saw, sq, (s - 2.0).min(1.0)),
    }
}

fn harmonic_sweep(t: f32, x: f32) -> f32 {
    let n = 1.0 + t * 63.0;
    additive(x, n.ceil() as usize, |k| {
        let w = if (k as f32) > n.floor() {
            n.fract()
        } else {
            1.0
        };
        w / k as f32
    })
}

fn pwm(t: f32, x: f32) -> f32 {
    let w = lerp(0.5, 0.04, t);
    if x < w {
        1.0
    } else {
        -1.0
    }
}

fn vowels(t: f32, x: f32) -> f32 {
    // (F1, F2, F3) for A E I O U, relative to a 110 Hz fundamental
    const V: [[f32; 3]; 5] = [
        [800.0, 1150.0, 2900.0],
        [400.0, 1700.0, 2600.0],
        [300.0, 2200.0, 3000.0],
        [450.0, 800.0, 2830.0],
        [325.0, 700.0, 2530.0],
    ];
    let s = t * 4.0;
    let i = (s as usize).min(3);
    let f = s - i as f32;
    let fm: Vec<f32> = (0..3).map(|j| lerp(V[i][j], V[i + 1][j], f)).collect();
    additive(x, 60, |k| {
        let hz = 110.0 * k as f32;
        let g = |c: f32, bw: f32| (-((hz - c) / bw).powi(2)).exp();
        (g(fm[0], 90.0) + 0.6 * g(fm[1], 130.0) + 0.3 * g(fm[2], 200.0)) * (1.0 / (k as f32).sqrt())
    })
}

fn fm_bells(t: f32, x: f32) -> f32 {
    let index = t * 7.0;
    (TAU * x + index * (TAU * 3.5 * x).sin() * (TAU * x).sin()).sin()
}

fn hard_sync(t: f32, x: f32) -> f32 {
    let ratio = 1.0 + t * 7.0;
    let s = (x * ratio).fract();
    (1.0 - 2.0 * s) * (0.5 - 0.5 * (TAU * x).cos()).sqrt().max(0.05)
}

fn wavefold(t: f32, x: f32) -> f32 {
    let g = 1.0 + t * 7.0;
    ((TAU * x).sin() * g * PI * 0.5).sin()
}

fn phase_distortion(t: f32, x: f32) -> f32 {
    let d = lerp(0.5, 0.02, t);
    let xp = if x < d {
        x * 0.5 / d
    } else {
        0.5 + (x - d) * 0.5 / (1.0 - d)
    };
    -(TAU * xp).cos()
}

fn digital(t: f32, x: f32) -> f32 {
    let bits = lerp(16.0, 1.5, t);
    let steps = 2f32.powf(bits);
    let held = (x * lerp(256.0, 12.0, t)).floor() / lerp(256.0, 12.0, t);
    ((TAU * held).sin() * steps).round() / steps
}

fn drawbars(t: f32, x: f32) -> f32 {
    // Hammond footages 16', 5⅓', 8', 4', 2⅔', 2', 1⅗', 1⅓', 1' as harmonic multiples of 16'
    const H: [f32; 9] = [0.5, 1.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0];
    const REG: [[f32; 9]; 4] = [
        [8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [8.0, 6.0, 8.0, 6.0, 4.0, 0.0, 0.0, 0.0, 0.0],
        [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0],
        [0.0, 0.0, 8.0, 0.0, 0.0, 6.0, 0.0, 6.0, 8.0],
    ];
    let s = t * 3.0;
    let i = (s as usize).min(2);
    let f = s - i as f32;
    (0..9)
        .map(|k| {
            let lvl = lerp(REG[i][k], REG[i + 1][k], f) / 8.0;
            lvl * (TAU * H[k] * 2.0 * x).sin()
        })
        .sum()
}

fn comb(t: f32, x: f32) -> f32 {
    let spacing = 0.04 + t * 0.35;
    additive(x, 96, |k| {
        (0.5 + 0.5 * (TAU * k as f32 * spacing).cos()).powi(2) / (k as f32).powf(0.6)
    })
}

fn chaos(t: f32, x: f32) -> f32 {
    let s = t * 6.0;
    let a = s as u32;
    let f = s.fract();
    additive(x, 48, |k| {
        let r = lerp(hash(a * 131 + k as u32), hash((a + 1) * 131 + k as u32), f);
        r * r / (k as f32).powf(0.8)
    })
}

const FACTORY: [(&str, Gen); 12] = [
    ("Basic Shapes", basic_shapes),
    ("Harmonic Sweep", harmonic_sweep),
    ("Pulse Width", pwm),
    ("Vowels", vowels),
    ("FM Bells", fm_bells),
    ("Hard Sync", hard_sync),
    ("Wavefold", wavefold),
    ("Phase Distortion", phase_distortion),
    ("Digital", digital),
    ("Drawbars", drawbars),
    ("Spectral Comb", comb),
    ("Chaos", chaos),
];

/// FFT plans and mip layout shared by every table build.
pub struct Builder {
    harmonics: Vec<usize>,
    sizes: Vec<usize>,
    full: FftProcessor,
    ffts: Vec<FftProcessor>,
}

impl Builder {
    pub fn new() -> Result<Self, Error> {
        // a third of an octave apart from all harmonics down to 16, then every
        // count below that: at the top notes a third-octave step would skip the
        // only harmonic left in the top octave of hearing
        let mut harmonics: Vec<usize> = vec![];
        for k in 0.. {
            let h = (TOP_HARMONIC as f64 * 2f64.powf(-(k as f64) / 3.0)).round() as usize;
            if h <= 16 {
                break;
            }
            harmonics.push(h);
        }
        harmonics.extend((1..=16).rev());
        let sizes: Vec<usize> = harmonics
            .iter()
            .enumerate()
            // level 0 is the frame itself (editing reads it back), the rest as fine as needed
            .map(|(i, h)| if i == 0 { FRAME_LEN } else { (h * STORAGE).next_power_of_two().clamp(MIN_LEVEL_LEN, MAX_LEVEL_LEN) })
            .collect();
        let ffts = sizes
            .iter()
            .map(|s| FftProcessor::new(*s))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            harmonics,
            sizes,
            full: FftProcessor::new(FRAME_LEN)?,
            ffts,
        })
    }

    /// Band-limit and normalise one frame of `FRAME_LEN` samples.
    fn frame(&mut self, samples: &[f32]) -> Result<Frame, Error> {
        let mut spec: Vec<Complex32> = samples.iter().map(|x| Complex32::new(*x, 0.0)).collect();
        self.full.forward(&mut spec)?;
        spec[0] = Complex32::default(); // remove DC
        let mut levels = vec![];
        for (li, &hmax) in self.harmonics.iter().enumerate() {
            let n = self.sizes[li];
            let mut bins = vec![Complex32::default(); n];
            for k in 1..=hmax.min(n / 2 - 1) {
                // scale keeps amplitude when the inverse length changes
                let s = n as f32 / FRAME_LEN as f32;
                bins[k] = spec[k] * s;
                bins[n - k] = spec[FRAME_LEN - k] * s;
            }
            self.ffts[li].inverse(&mut bins)?;
            levels.push(Level {
                data: bins.iter().map(|c| c.re).collect(),
                mask: n - 1,
            });
        }
        Ok(Frame { levels })
    }

    /// Build a table from frames of `FRAME_LEN` samples each.
    pub fn table(&mut self, name: &str, frames: &[Vec<f32>]) -> Result<Table, Error> {
        let mut built = frames
            .iter()
            .map(|f| self.frame(f))
            .collect::<Result<Vec<_>, _>>()?;
        // normalise every frame by its full-band peak so morphing keeps loudness steady;
        // silent frames (e.g. an all-zero cycle in an imported file) are left alone
        for f in &mut built {
            let peak = f.levels[0].data.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            if peak > 1e-4 {
                for l in &mut f.levels {
                    for x in &mut l.data {
                        *x /= peak;
                    }
                }
            }
        }
        let step = FRAME_LEN / DISPLAY_LEN;
        let display = built
            .iter()
            .map(|f| {
                (0..DISPLAY_LEN)
                    .map(|i| f.levels[0].data[i * step])
                    .collect()
            })
            .collect();
        Ok(Table {
            name: name.to_string(),
            frames: built,
            display,
            user: false,
        })
    }

    pub fn harmonics(&self) -> Vec<usize> {
        self.harmonics.clone()
    }
}

/// Build every factory table. Takes a fraction of a second in release builds.
pub fn factory_bank() -> Result<Bank, Error> {
    let mut b = Builder::new()?;
    let mut tables = vec![];
    for (name, shape) in FACTORY {
        let frames: Vec<Vec<f32>> = (0..FRAMES)
            .map(|f| {
                let t = f as f32 / (FRAMES - 1) as f32;
                (0..FRAME_LEN)
                    .map(|i| shape(t, i as f32 / FRAME_LEN as f32))
                    .collect()
            })
            .collect();
        tables.push(Arc::new(b.table(name, &frames)?));
    }
    let samples = crate::samples::factory_samples();
    Ok(Bank {
        tables,
        harmonics: b.harmonics(),
        factory: FACTORY.len(),
        sample_factory: samples.len(),
        samples,
    })
}

// ---------------------------------------------------------------------------
// Imported wavetables
// ---------------------------------------------------------------------------

/// Most frames kept from an imported file (larger files are thinned evenly).
pub const MAX_IMPORT_FRAMES: usize = 256;

/// Where imported tables are kept; every `.wav` here is loaded at start-up.
pub fn user_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".terranos").join("wavetables")
}

/// Frame size stored in a Serum-style `clm ` chunk ("<!>2048 ..."), if any.
fn clm_frame_size(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut i = 12;
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let len =
            u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]) as usize;
        let body = &bytes[i + 8..(i + 8 + len).min(bytes.len())];
        if id == b"clm " {
            let text = String::from_utf8_lossy(body);
            let t = text.trim_start_matches("<!>");
            let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            return digits.parse().ok().filter(|n| (16..=65_536).contains(n));
        }
        i += 8 + len + (len & 1);
    }
    None
}

/// Split mono audio into single-cycle frames and resample each to `FRAME_LEN`.
///
/// Frame size: a `clm ` chunk if present; otherwise 2048 when the length divides
/// evenly (the common wavetable layout); otherwise the whole file is one cycle if
/// it is short (≤ 4096 samples), else it is cut into 2048-sample slices.
pub fn split_frames(mono: &[f32], frame_hint: Option<usize>) -> Result<Vec<Vec<f32>>, String> {
    if mono.len() < 16 {
        return Err("file is too short to be a wavetable".into());
    }
    let len = match frame_hint {
        Some(n) if n <= mono.len() => n,
        _ if mono.len().is_multiple_of(FRAME_LEN) => FRAME_LEN,
        _ if mono.len() <= 2 * FRAME_LEN => mono.len(),
        _ => FRAME_LEN,
    };
    let count = mono.len() / len;
    let picks: Vec<usize> = if count > MAX_IMPORT_FRAMES {
        (0..MAX_IMPORT_FRAMES)
            .map(|i| i * (count - 1) / (MAX_IMPORT_FRAMES - 1))
            .collect()
    } else {
        (0..count).collect()
    };
    let mut frames: Vec<Vec<f32>> = picks
        .iter()
        .map(|&f| {
            let src = &mono[f * len..(f + 1) * len];
            (0..FRAME_LEN)
                .map(|i| {
                    // cyclic linear resample to FRAME_LEN
                    let p = i as f32 * len as f32 / FRAME_LEN as f32;
                    let a = p as usize % len;
                    let b = (a + 1) % len;
                    let t = p - p.floor();
                    src[a] + (src[b] - src[a]) * t
                })
                .collect()
        })
        .collect();
    if frames.len() == 1 {
        // a single cycle: a two-frame table that doesn't move
        frames.push(frames[0].clone());
    }
    Ok(frames)
}

/// Read a `.wav` file as a wavetable (any channel count, mixed to mono).
pub fn import_wav(b: &mut Builder, path: &Path) -> Result<Table, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let audio =
        crate::wav::read(path, 64 * 1024 * 1024)?;
    let ch = audio.channels.max(1) as usize;
    let mono: Vec<f32> = audio
        .samples
        .chunks_exact(ch)
        .map(|f| f.iter().sum::<f32>() / ch as f32)
        .collect();
    let frames = split_frames(&mono, clm_frame_size(&bytes))?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Imported".into());
    let mut t = b.table(&name, &frames).map_err(|e| e.to_string())?;
    t.user = true;
    Ok(t)
}

impl Table {
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Full-band samples of frame `i` (`FRAME_LEN` long, normalised), for
    /// editing an existing table.
    pub fn frame_samples(&self, i: usize) -> Vec<f32> {
        self.frames[i.min(self.frames.len() - 1)].levels[0].data.clone()
    }
}

impl Bank {
    /// A new bank: these factory tables plus `user` tables (capped at `MAX_USER_TABLES`).
    pub fn with_user(&self, user: Vec<Arc<Table>>) -> Bank {
        let mut tables: Vec<Arc<Table>> = self.tables[..self.factory].to_vec();
        tables.extend(user.into_iter().take(crate::params::MAX_USER_TABLES));
        Bank {
            tables,
            harmonics: self.harmonics.clone(),
            factory: self.factory,
            samples: self.samples.clone(),
            sample_factory: self.sample_factory,
        }
    }

    /// A new bank with these factory samples plus `user` samples.
    pub fn with_user_samples(&self, user: Vec<Arc<crate::samples::Sample>>) -> Bank {
        let mut samples = self.samples[..self.sample_factory].to_vec();
        samples.extend(user.into_iter().take(crate::samples::MAX_USER_SAMPLES));
        Bank {
            tables: self.tables.clone(),
            harmonics: self.harmonics.clone(),
            factory: self.factory,
            samples,
            sample_factory: self.sample_factory,
        }
    }

    pub fn user_samples(&self) -> Vec<Arc<crate::samples::Sample>> {
        self.samples[self.sample_factory..].to_vec()
    }

    pub fn sample_names(&self) -> Vec<String> {
        self.samples.iter().map(|s| s.name.clone()).collect()
    }

    /// Index of the sample called `name` (case-insensitive).
    pub fn find_sample(&self, name: &str) -> Option<usize> {
        self.samples.iter().position(|s| s.name.eq_ignore_ascii_case(name))
    }

    /// The imported tables in this bank.
    pub fn user_tables(&self) -> Vec<Arc<Table>> {
        self.tables[self.factory..].to_vec()
    }

    pub fn factory_count(&self) -> usize {
        self.factory
    }

    /// Index of the table called `name` (case-insensitive).
    pub fn find(&self, name: &str) -> Option<usize> {
        self.tables
            .iter()
            .position(|t| t.name.eq_ignore_ascii_case(name))
    }
}

/// Load every `.wav` in `dir` (sorted by name). Errors are returned per file.
pub fn load_user_tables(dir: &Path) -> (Vec<Arc<Table>>, Vec<String>) {
    let mut ok = vec![];
    let mut errors = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (ok, errors);
    };
    let mut paths: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")))
        .collect();
    paths.sort();
    let Ok(mut b) = Builder::new() else {
        return (ok, errors);
    };
    for p in paths.into_iter().take(crate::params::MAX_USER_TABLES) {
        match import_wav(&mut b, &p) {
            Ok(t) => ok.push(Arc::new(t)),
            Err(e) => errors.push(format!("{}: {e}", p.display())),
        }
    }
    (ok, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_is_finite_and_normalised() {
        let bank = factory_bank().unwrap();
        assert_eq!(bank.tables.len(), 12);
        for t in 0..bank.tables.len() {
            for &pos in &[0.0, 0.37, 1.0] {
                let mut peak = 0.0f32;
                for i in 0..512 {
                    let v = bank.read(t, i as f32 / 512.0, pos, 0);
                    assert!(v.is_finite());
                    peak = peak.max(v.abs());
                }
                assert!(
                    peak > 0.2 && peak <= 1.01,
                    "table {t} pos {pos} peak {peak}"
                );
            }
        }
    }

    #[test]
    fn imports_split_and_name() {
        let saw: Vec<f32> = (0..FRAME_LEN * 4)
            .map(|i| ((i % FRAME_LEN) as f32 / FRAME_LEN as f32) * 2.0 - 1.0)
            .collect();
        assert_eq!(split_frames(&saw, None).unwrap().len(), 4);
        let single: Vec<f32> = (0..600).map(|i| (i as f32 / 600.0 * TAU).sin()).collect();
        let f = split_frames(&single, None).unwrap();
        assert_eq!(f.len(), 2);
        assert!((f[0][FRAME_LEN / 4] - 1.0).abs() < 0.01);
        let odd: Vec<f32> = vec![0.1; 256 * 10];
        assert_eq!(split_frames(&odd, Some(256)).unwrap().len(), 10);
        // write a stereo 3-frame table with a clm chunk and import it
        let dir = std::env::temp_dir().join("terranos-test-import");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("Saw Steps.wav");
        let frames = 3;
        let mut inter = vec![];
        for i in 0..1024 * frames {
            let v = ((i % 1024) as f32 / 1024.0) * 2.0 - 1.0;
            inter.extend_from_slice(&[v * 0.5, v * 0.5]);
        }
        crate::wav::write(&path, 48_000, 2, &inter).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        let clm = b"<!>1024 01000000 wavetable (terranos)";
        bytes.extend_from_slice(b"clm ");
        bytes.extend_from_slice(&(clm.len() as u32).to_le_bytes());
        bytes.extend_from_slice(clm);
        if clm.len() % 2 == 1 {
            bytes.push(0);
        }
        let riff = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&riff.to_le_bytes());
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(clm_frame_size(&bytes), Some(1024));
        let mut b = Builder::new().unwrap();
        let t = import_wav(&mut b, &path).unwrap();
        assert_eq!(t.name, "Saw Steps");
        assert_eq!(t.frames.len(), 3);
        let bank = factory_bank().unwrap().with_user(vec![Arc::new(t)]);
        assert_eq!(bank.tables.len(), 13);
        assert_eq!(bank.find("saw steps"), Some(12));
        let peak = (0..512)
            .map(|i| bank.read(12, i as f32 / 512.0, 0.5, 0).abs())
            .fold(0.0, f32::max);
        assert!(peak > 0.9 && peak < 1.05);
    }

    /// Worst aliasing (dB, 20 Hz–20 kHz) and worst loss of a kept harmonic
    /// (dB) over every factory table, for a note played plainly at 48 kHz.
    fn plain_playback(bank: &Bank, note: f64) -> (f64, f64) {
        let (sr, n) = (48_000.0f64, 16_384usize);
        // a fundamental exactly on an FFT bin, so the spectrum doesn't leak
        let bin = (440.0 * 2f64.powf((note - 69.0) / 12.0) * n as f64 / sr).round() as usize;
        let hz = bin as f64 * sr / n as f64;
        let level = bank.level_for(hz as f32, sr as f32);
        let mut fft = FftProcessor::new(n).unwrap();
        let (mut alias, mut loss) = (f64::NEG_INFINITY, 0.0f64);
        for (t, table) in bank.tables.iter().enumerate() {
            for pos in [0.0, 0.5, 1.0] {
                let mut y: Vec<Complex32> =
                    (0..n).map(|i| Complex32::new(bank.read(t, (i as f64 * hz / sr).fract() as f32, pos, level), 0.0)).collect();
                fft.forward(&mut y).unwrap();
                // inharmonic energy below 20 kHz against everything the note plays
                let (mut all, mut o) = (0.0f64, 0.0f64);
                for (k, c) in y.iter().enumerate().take(n / 2).skip(1) {
                    let e = c.norm_sqr() as f64;
                    all += e;
                    if k % bin != 0 && k < 20_000 * n / 48_000 {
                        o += e;
                    }
                }
                alias = alias.max(10.0 * (o / all).log10());
                if pos == 0.5 {
                    continue; // between two frames: no single stored spectrum to compare with
                }
                // each stored harmonic (within 40 dB of the loudest) against the table
                let l = &table.frames[(pos * (table.frames.len() - 1) as f32) as usize].levels[level];
                let mut z: Vec<Complex32> = l.data.iter().map(|&v| Complex32::new(v, 0.0)).collect();
                FftProcessor::new(l.data.len()).unwrap().forward(&mut z).unwrap();
                let peak = (1..=bank.harmonics[level]).map(|k| z[k].norm()).fold(0.0, f32::max);
                for k in (1..=bank.harmonics[level]).filter(|&k| z[k].norm() > peak * 0.01) {
                    let ideal = z[k].norm() * n as f32 / l.data.len() as f32;
                    loss = loss.min(20.0 * (y[k * bin].norm() / ideal).log10() as f64);
                }
            }
        }
        (alias, loss)
    }

    #[test]
    fn plain_playback_is_clean_and_keeps_its_top_end() {
        let bank = factory_bank().unwrap();
        let floats: usize = bank.tables[0].frames[0].levels.iter().map(|l| l.data.len()).sum();
        eprintln!("levels {}, {floats} floats/frame, factory {:.1} MB, user table {:.2} MB", bank.harmonics.len(), floats as f64 * 4.0 * 32.0 * 12.0 / 1e6, floats as f64 * 4.0 * 32.0 / 1e6);
        for (note, worst) in [(36.0, -86.0), (48.0, -90.0), (60.0, -90.0), (72.0, -90.0), (84.0, -90.0), (96.0, -90.0), (108.0, -90.0)] {
            let (alias, loss) = plain_playback(&bank, note);
            eprintln!("note {note}: aliasing {alias:.1} dB, top-end loss {loss:.2} dB");
            assert!(alias < worst, "note {note}: aliasing {alias:.1} dB");
            assert!(loss > -0.1, "note {note}: harmonics lose {loss:.2} dB");
        }
    }

    #[test]
    fn warped_levels_are_octave_spaced_and_below_nyquist() {
        let bank = factory_bank().unwrap();
        for q in 0..=(108 * 4) {
            let hz = 440.0 * 2f32.powf((12.0 + q as f32 / 4.0 - 69.0) / 12.0);
            let h = bank.harmonics[bank.level_for_warped(hz, 48_000.0)];
            assert!(h == TOP_HARMONIC || h.is_power_of_two(), "{hz} Hz: {h}");
            assert!(h == 1 || h as f32 * hz <= 0.45 * 48_000.0);
        }
    }

    #[test]
    fn cubic_reads_hit_the_stored_samples() {
        let bank = factory_bank().unwrap();
        let l = &bank.tables[0].frames[0].levels[2];
        for i in [0, 1, 17, l.data.len() - 1] {
            let v = read_level(l, i as f32 / l.data.len() as f32);
            assert!((v - l.data[i]).abs() < 1e-5, "sample {i}");
        }
    }

    #[test]
    fn levels_never_alias_and_keep_the_top_end() {
        let bank = factory_bank().unwrap();
        assert_eq!(bank.level_for(20.0, 48_000.0), 0);
        // quarter semitones from C0 to C9
        for sr in [22_050.0f32, 44_100.0, 48_000.0, 96_000.0] {
            for q in 0..=(108 * 4) {
                let hz = 440.0 * 2f32.powf((12.0 + q as f32 / 4.0 - 69.0) / 12.0);
                let l = bank.level_for(hz, sr);
                let h = bank.harmonics[l];
                assert!(h == 1 || h as f32 * hz < sr / 2.0, "{sr} Hz, {hz:.1} Hz: {h} harmonics pass Nyquist");
                // nothing audible is dropped: the first missing harmonic is high
                let floor = match sr as u32 { 44_100 => 17_000.0, 48_000 => 18_500.0, _ => 0.0 };
                if l > 0 && floor > 0.0 {
                    assert!((h + 1) as f32 * hz >= floor, "{sr} Hz, {hz:.1} Hz: drops harmonic {} at {} Hz", h + 1, (h + 1) as f32 * hz);
                }
            }
        }
    }
}

/// The factory bank with the user's imported wavetables and samples, plus
/// any problems loading them.
pub fn load_bank() -> Result<(Arc<Bank>, Vec<String>), Box<dyn std::error::Error>> {
    let factory = factory_bank()?;
    let (user, mut errors) = load_user_tables(&user_dir());
    let (samples, e2) = crate::samples::load_user_samples(&crate::samples::user_dir());
    errors.extend(e2);
    Ok((Arc::new(factory.with_user(user).with_user_samples(samples)), errors))
}
