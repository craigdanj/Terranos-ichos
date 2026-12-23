//! Desktop-app settings remembered between launches, in `~/.terranos/settings.json`:
//! audio output, MIDI input, last preset, window size, interface size,
//! MIDI-learn links and the colour theme. The colour theme is the plugin's
//! too: it reads it from here and saves it back ([`save_theme`]). The sound itself, knob for knob, is kept next to it in
//! [`session_path`] by Ichos' `SavedState`.
//!
//! Devices are stored by name, not number, because numbers change when devices
//! are plugged in or out. Command-line options override what's saved.

use super::vello::themes::ColourTheme;
use crate::presets::MidiMapEntry;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// Audio output name; `None` = system default.
    #[serde(default)]
    pub output: Option<String>,
    /// MIDI input port name; `None` = no MIDI input.
    #[serde(default)]
    pub midi_input: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
    /// Window size in points.
    #[serde(default)]
    pub window: Option<[f32; 2]>,
    #[serde(default)]
    pub midi_map: Vec<MidiMapEntry>,
    /// Interface size: `None` fits the layout to the window; a number is a
    /// fixed scale (1.0 = 100%).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_scale: Option<f32>,
    /// The colour theme's [`key`](ColourTheme::key); `None` until one is picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
}

pub fn path() -> PathBuf {
    crate::presets::user_dir().parent().map(Path::to_path_buf).unwrap_or_default().join("settings.json")
}

/// Where the last session's whole sound is kept between launches.
pub fn session_path() -> PathBuf {
    path().with_file_name("session.ichosstate")
}

impl Settings {
    /// Saved settings, or defaults if there are none (or the file is unreadable).
    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    /// Write atomically (temp file + rename), so a crash can't leave half a file.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).map_err(std::io::Error::other)?)?;
        std::fs::rename(tmp, path)
    }
}

impl Settings {
    /// The colour theme saved; the default if none is, or it's not one we know.
    pub fn colour_theme(&self) -> ColourTheme {
        self.theme
            .as_deref()
            .and_then(ColourTheme::from_key)
            .unwrap_or_default()
    }
}

/// The colour theme saved in the settings file.
pub fn saved_theme() -> ColourTheme {
    Settings::load_from(&path()).colour_theme()
}

/// Saves `theme` in the settings file, keeping everything else in it.
pub fn save_theme(theme: ColourTheme) -> std::io::Result<()> {
    let p = path();
    let mut s = Settings::load_from(&p);
    s.theme = Some(theme.key().to_string());
    s.save_to(&p)
}

/// Index of `name` in `list`, if it's still there.
pub fn find(list: &[String], name: &Option<String>) -> Option<usize> {
    name.as_ref().and_then(|n| list.iter().position(|d| d == n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_tolerant_loading() {
        let dir = std::env::temp_dir().join("terranos-settings-test");
        let p = dir.join("settings.json");
        let s = Settings {
            output: Some("MacBook Pro Speakers".into()),
            midi_input: Some("USB MIDI Keyboard".into()),
            preset: Some("Prism Pad".into()),
            window: Some([1500.0, 980.0]),
            midi_map: vec![MidiMapEntry { cc: 74, param: "f1.cutoff".into(), log: true }],
            ui_scale: Some(1.25),
            theme: Some("amber".into()),
        };
        s.save_to(&p).unwrap();
        assert_eq!(Settings::load_from(&p), s);
        assert_eq!(s.colour_theme(), ColourTheme::Amber);
        // missing fields and junk files fall back to defaults
        std::fs::write(&p, r#"{"preset":"Init"}"#).unwrap();
        assert_eq!(Settings::load_from(&p).preset.as_deref(), Some("Init"));
        assert_eq!(Settings::load_from(&p).ui_scale, None, "no scale saved = fit the window");
        assert_eq!(Settings::load_from(&p).colour_theme(), ColourTheme::Graphite);
        std::fs::write(&p, r#"{"preset":"Init","theme":"a theme from a later version"}"#).unwrap();
        assert_eq!(Settings::load_from(&p).preset.as_deref(), Some("Init"), "an unknown theme spoils nothing");
        assert_eq!(Settings::load_from(&p).colour_theme(), ColourTheme::Graphite);
        std::fs::write(&p, "not json").unwrap();
        assert_eq!(Settings::load_from(&p), Settings::default());
        assert_eq!(find(&["A".into(), "B".into()], &Some("B".into())), Some(1));
        assert_eq!(find(&["A".into()], &Some("gone".into())), None);
    }
}
