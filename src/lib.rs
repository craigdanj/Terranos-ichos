//! Terranos — a polyphonic wavetable synthesizer.
//! Audio: Ichos. UI: crug.
//!
//! The library holds the engine, parameters, presets, wavetables and (with the
//! `gui` feature) the interface. The `terranos` binary is the desktop app;
//! with the `plugin` feature the library is also the CLAP, VST3 and LV2 plugin
//! (`cargo ichos bundle`).

// Index loops over fixed voice/oscillator arrays read more clearly in DSP code.
#![allow(clippy::needless_range_loop)]

pub mod core;
pub mod dsp;
pub mod icon;
pub mod mseg;
pub mod param_meta;
pub mod params;
pub mod library;
pub mod plugin;
pub mod presets;
pub mod render;
pub mod samples;
pub mod wav;
#[cfg(feature = "gui")]
pub mod ui;
pub mod wavetables;
pub mod wtedit;
