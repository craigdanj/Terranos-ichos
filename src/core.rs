//! Terranos's audio contracts: interleaved buffers, the processor trait,
//! MIDI-style events and atomic parameters.
//!
//! The engine renders interleaved stereo in small chunks; the Ichos plugin
//! and app wrappers (see `crate::plugin`) convert at the edges.

use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidSpec,
    InvalidBuffer,
    NotPrepared,
    InvalidParameter,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy)]
pub struct ProcessSpec {
    pub sample_rate: f64,
    pub max_block_frames: usize,
    pub channels: usize,
}

impl ProcessSpec {
    pub fn validate(self) -> Result<Self, Error> {
        if !self.sample_rate.is_finite()
            || !(1.0..=1_536_000.0).contains(&self.sample_rate)
            || self.max_block_frames == 0
            || !(1..=8).contains(&self.channels)
        {
            return Err(Error::InvalidSpec);
        }
        Ok(self)
    }
}

/// Interleaved, borrowed audio with whole frames.
pub struct AudioBuffer<'a> {
    data: &'a mut [f32],
    channels: usize,
}

impl<'a> AudioBuffer<'a> {
    pub fn new(data: &'a mut [f32], channels: usize) -> Result<Self, Error> {
        if channels == 0 || !data.len().is_multiple_of(channels) {
            return Err(Error::InvalidBuffer);
        }
        Ok(Self { data, channels })
    }
    pub fn frames(&self) -> usize {
        self.data.len() / self.channels
    }
    pub fn channels(&self) -> usize {
        self.channels
    }
    pub fn samples(&self) -> &[f32] {
        self.data
    }
    pub fn samples_mut(&mut self) -> &mut [f32] {
        self.data
    }
    pub fn clear(&mut self) {
        self.data.fill(0.0);
    }
}

/// Which notes a per-note event applies to; `-1` matches any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteTarget {
    pub note_id: i32,
    pub channel: i16,
    pub key: i16,
}

impl NoteTarget {
    pub fn matches(self, note_id: i32, channel: u8, key: u8) -> bool {
        (self.note_id < 0 || self.note_id == note_id)
            && (self.channel < 0 || self.channel == channel as i16)
            && (self.key < 0 || self.key == key as i16)
    }
}

/// Per-note expression. Tuning is in semitones, the rest `0..=1`
/// (volume `0..=4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteExpression {
    Tuning,
    Pressure,
    Timbre,
    Pan,
    Volume,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MidiMessage {
    NoteOn { channel: u8, note: u8, velocity: u8 },
    NoteOff { channel: u8, note: u8, velocity: u8 },
    ControlChange { channel: u8, controller: u8, value: u8 },
    /// 14-bit, 8192 is centre.
    PitchBend { channel: u8, value: u16 },
    ChannelPressure { channel: u8, value: u8 },
    PolyPressure { channel: u8, note: u8, value: u8 },
    /// A note with a host note ID and float velocity (CLAP/VST3 notes).
    NoteOnId { channel: u8, note: u8, velocity: f32, note_id: i32 },
    NoteOffId { target: NoteTarget },
    NoteChoke { target: NoteTarget },
    NoteExpression { target: NoteTarget, expression: NoteExpression, value: f64 },
    AllNotesOff,
}

impl MidiMessage {
    /// Converts an Ichos event. Returns `None` for events Terranos ignores.
    pub fn from_ichos(kind: ichos::EventKind) -> Option<Self> {
        use ichos::EventKind as K;
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 127.0).round() as u8;
        Some(match kind {
            K::NoteOn { channel, key, velocity, note_id } => Self::NoteOnId {
                channel,
                note: key,
                velocity,
                note_id,
            },
            K::NoteOff { channel, key, note_id, .. } => Self::NoteOffId {
                target: NoteTarget { note_id, channel: channel as i16, key: key as i16 },
            },
            K::ControlChange { channel, cc, value } => {
                Self::ControlChange { channel, controller: cc, value: byte(value) }
            }
            K::PitchBend { channel, value } => Self::PitchBend {
                channel,
                value: ((value.clamp(-1.0, 1.0) * 8192.0) as i32 + 8192).clamp(0, 16383) as u16,
            },
            K::ChannelPressure { channel, pressure } => {
                Self::ChannelPressure { channel, value: byte(pressure) }
            }
            K::PolyPressure { channel, key, pressure } => {
                Self::PolyPressure { channel, note: key, value: byte(pressure) }
            }
            K::NoteExpression { note_id, channel, key, expression, value } => {
                use ichos::NoteExpression as X;
                let expression = match expression {
                    X::Tuning => NoteExpression::Tuning,
                    X::Pressure => NoteExpression::Pressure,
                    X::Brightness => NoteExpression::Timbre,
                    X::Pan => NoteExpression::Pan,
                    X::Volume => NoteExpression::Volume,
                    X::Vibrato | X::Expression => return None,
                };
                Self::NoteExpression {
                    target: NoteTarget { note_id, channel, key },
                    expression,
                    value: value as f64,
                }
            }
            // Terranos doesn't declare polyphonic modulation, so hosts send
            // no ParamMod; NoteEnd only ever goes out to the host
            K::ProgramChange { .. } | K::NoteEnd { .. } | K::ParamMod { .. } => return None,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    /// Frame offset within the block.
    pub frame: usize,
    pub message: MidiMessage,
}

#[derive(Debug, Clone, Copy)]
pub struct Transport {
    pub sample_position: u64,
    pub tempo: f64,
    pub playing: bool,
    /// The host's song position in beats (quarter notes), when it gives one.
    /// Exact even across tempo changes, unlike `sample_position` × tempo.
    pub beats: Option<f64>,
}

impl Default for Transport {
    fn default() -> Self {
        Self { sample_position: 0, tempo: 120.0, playing: true, beats: None }
    }
}

pub struct ProcessContext<'a> {
    pub events: &'a [Event],
    pub transport: Transport,
}

/// Allocate in `prepare`; never allocate, lock or block in `process`.
pub trait AudioProcessor: Send {
    fn prepare(&mut self, spec: ProcessSpec) -> Result<(), Error>;
    fn process(&mut self, buffer: &mut AudioBuffer<'_>, context: &ProcessContext<'_>);
    fn reset(&mut self);
    fn latency_frames(&self) -> usize {
        0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ParameterInfo<'a> {
    /// Stable identifier: persist this, never the display name.
    pub id: &'a str,
    pub name: &'a str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'a str,
}

/// A single atomic scalar with a fixed range.
#[derive(Debug)]
pub struct Parameter {
    id: Box<str>,
    name: Box<str>,
    unit: Box<str>,
    range: [f32; 3],
    value: AtomicU32,
    hash: u32,
    /// Host-facing name, built on first use.
    label: std::sync::OnceLock<Box<str>>,
}

impl Parameter {
    pub fn new(info: ParameterInfo<'_>) -> Result<Self, Error> {
        if info.id.is_empty()
            || !info.min.is_finite()
            || !info.max.is_finite()
            || info.min >= info.max
            || !(info.min..=info.max).contains(&info.default)
        {
            return Err(Error::InvalidParameter);
        }
        Ok(Self {
            id: info.id.into(),
            name: info.name.into(),
            unit: info.unit.into(),
            range: [info.min, info.max, info.default],
            value: AtomicU32::new(info.default.to_bits()),
            hash: ichos::params::stable_hash(info.id),
            label: std::sync::OnceLock::new(),
        })
    }
    pub fn info(&self) -> ParameterInfo<'_> {
        ParameterInfo {
            id: &self.id,
            name: &self.name,
            unit: &self.unit,
            min: self.range[0],
            max: self.range[1],
            default: self.range[2],
        }
    }
    #[inline]
    pub fn get(&self) -> f32 {
        f32::from_bits(self.value.load(Ordering::Relaxed))
    }
    /// Clamps to the range. Rejects NaN and infinities.
    pub fn set(&self, value: f32) -> Result<(), Error> {
        if !value.is_finite() {
            return Err(Error::InvalidParameter);
        }
        let v = value.clamp(self.range[0], self.range[1]);
        self.value.store(v.to_bits(), Ordering::Relaxed);
        Ok(())
    }
    pub fn normalized(&self) -> f32 {
        (self.get() - self.range[0]) / (self.range[1] - self.range[0])
    }
    pub fn set_normalized(&self, n: f32) -> Result<(), Error> {
        if !n.is_finite() {
            return Err(Error::InvalidParameter);
        }
        self.set(self.range[0] + n.clamp(0.0, 1.0) * (self.range[1] - self.range[0]))
    }
}

/// A linear ramp that only restarts when the target changes, so its output
/// doesn't depend on block size.
#[derive(Debug, Clone)]
pub struct SmoothedValue {
    current: f32,
    target: f32,
    step: f32,
    remaining: usize,
    ramp_frames: usize,
}

impl SmoothedValue {
    pub fn new(value: f32, ramp_frames: usize) -> Self {
        Self { current: value, target: value, step: 0.0, remaining: 0, ramp_frames }
    }
    pub fn set_target(&mut self, target: f32) {
        if !target.is_finite() || target == self.target {
            return;
        }
        self.target = target;
        self.remaining = self.ramp_frames;
        if self.remaining == 0 {
            self.current = target;
        } else {
            self.step = (target - self.current) / self.remaining as f32;
        }
    }
    /// The value once the ramp has finished, `None` while it runs.
    pub fn settled_value(&self) -> Option<f32> {
        (self.remaining == 0).then_some(self.current)
    }
    pub fn next_value(&mut self) -> f32 {
        if self.remaining > 0 {
            self.current += self.step;
            self.remaining -= 1;
            if self.remaining == 0 {
                self.current = self.target;
            }
        }
        self.current
    }
    pub fn reset(&mut self, value: f32) {
        self.current = value;
        self.target = value;
        self.remaining = 0;
    }
}

/// Hosts see every Terranos parameter through this.
impl ichos::params::Param for Parameter {
    fn id(&self) -> &str {
        &self.id
    }
    fn hash(&self) -> u32 {
        self.hash
    }
    fn name(&self) -> &str {
        self.label
            .get_or_init(|| crate::param_meta::display_name(&self.id, &self.name).into())
    }
    fn unit(&self) -> &str {
        &self.unit
    }
    fn normalized(&self) -> f32 {
        Parameter::normalized(self)
    }
    fn set_normalized(&self, n: f32) {
        let _ = Parameter::set_normalized(self, n);
    }
    fn default_normalized(&self) -> f32 {
        self.normalized_of(self.range[2])
    }
    fn step_count(&self) -> Option<u32> {
        let steps = (self.range[1] - self.range[0]).round();
        (crate::param_meta::stepped(&self.id) && steps >= 1.0).then_some(steps as u32)
    }
    fn plain(&self) -> f32 {
        self.get()
    }
    fn set_plain(&self, plain: f32) {
        let _ = self.set(plain);
    }
    fn format_normalized(&self, n: f32) -> String {
        let v = self.plain_of(n);
        if self.step_count().is_some() {
            format!("{}", v.round())
        } else if v.abs() >= 100.0 {
            format!("{v:.0}")
        } else {
            format!("{v:.2}")
        }
    }
    fn parse(&self, text: &str) -> Option<f32> {
        let t = text.trim().trim_end_matches(&*self.unit).trim();
        let v: f32 = t.parse().ok()?;
        v.is_finite().then(|| self.normalized_of(v))
    }
    fn plain_of(&self, n: f32) -> f32 {
        let v = self.range[0] + n.clamp(0.0, 1.0) * (self.range[1] - self.range[0]);
        if self.step_count().is_some() { v.round() } else { v }
    }
    fn normalized_of(&self, plain: f32) -> f32 {
        ((plain - self.range[0]) / (self.range[1] - self.range[0])).clamp(0.0, 1.0)
    }
}

impl From<ichos::dsp::FftError> for Error {
    fn from(_: ichos::dsp::FftError) -> Self {
        Error::InvalidBuffer
    }
}
