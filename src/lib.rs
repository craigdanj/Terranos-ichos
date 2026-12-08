//! Terranos — a polyphonic wavetable synthesizer.
//! Audio: Ichos. UI: crug.
//!
//! The library holds the engine, parameters, presets, wavetables and (with the
//! `gui` feature) the interface. The `terranos` binary is the desktop app; the
//! `plugin/` crate wraps the same pieces as a CLAP instrument.

// Index loops over fixed voice/oscillator arrays read more clearly in DSP code.
#![allow(clippy::needless_range_loop)]

#[cfg(feature = "standalone")]
pub mod audio;
pub mod core;
pub mod dsp;
pub mod mseg;
pub mod param_meta;
pub mod params;
pub mod library;
pub mod presets;
pub mod render;
pub mod samples;
pub mod wav;
#[cfg(feature = "gui")]
pub mod ui;
pub mod wavetables;
pub mod wtedit;
