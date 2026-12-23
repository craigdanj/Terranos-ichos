//! Colour themes for the Vello panel. Each is one of Ichos's palettes for
//! the body (chassis, modules, screens, type) with Terranos's own colour for
//! each part of the synth (engines, filters, modulation, effects …), tuned
//! to sit on that palette.
//!
//! The panel sets the theme it's drawing in at the start of each frame
//! ([`set_current`]), and everything it draws asks [`colours`] for a part's
//! colour. Each editor sets it for itself, so two open editors can each be
//! in their own theme.

use super::skin::TerranosSkin;
use ichos::vello::{Color32, Palette, Theme};
use std::cell::Cell;

/// A colour theme the panel can be drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColourTheme {
    /// Neutral graphite: the panel's original look.
    #[default]
    Graphite,
    /// Cool blue-grey.
    Slate,
    /// Deep navy, in cooler colours.
    Midnight,
    /// Warm brown-black lit in amber, brass and rust.
    Amber,
    /// Light grey, with deeper colours so they read on it.
    Daylight,
}

/// The colour of each part of the synth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sections {
    pub e1: Color32,
    pub e2: Color32,
    pub filter: Color32,
    /// Filter 2, beside filter 1's [`filter`](Self::filter).
    pub filter2: Color32,
    pub modulation: Color32,
    pub amp: Color32,
    pub fx: Color32,
    /// Macro sources as a group (a dragged macro chip).
    pub macros: Color32,
    pub arp: Color32,
    /// Each macro's knob ring and chip.
    pub macro_knobs: [Color32; 4],
    /// A part that's switched off.
    pub off: Color32,
}

impl ColourTheme {
    /// Every theme, in the order the settings window lists them.
    pub const ALL: [ColourTheme; 5] = [
        ColourTheme::Graphite,
        ColourTheme::Slate,
        ColourTheme::Midnight,
        ColourTheme::Amber,
        ColourTheme::Daylight,
    ];

    /// The theme's name, as the settings window shows it.
    pub fn name(self) -> &'static str {
        match self {
            ColourTheme::Graphite => "Graphite",
            ColourTheme::Slate => "Slate",
            ColourTheme::Midnight => "Midnight",
            ColourTheme::Amber => "Amber",
            ColourTheme::Daylight => "Daylight",
        }
    }

    /// The theme's name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            ColourTheme::Graphite => "graphite",
            ColourTheme::Slate => "slate",
            ColourTheme::Midnight => "midnight",
            ColourTheme::Amber => "amber",
            ColourTheme::Daylight => "daylight",
        }
    }

    /// The theme a settings file names, if it's one of these.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// The Ichos palette for the body.
    pub fn palette(self) -> Palette {
        match self {
            ColourTheme::Graphite => Palette::graphite(),
            ColourTheme::Slate => Palette::slate(),
            ColourTheme::Midnight => Palette::scifi(),
            ColourTheme::Amber => Palette::amber(),
            ColourTheme::Daylight => Palette::daylight(),
        }
    }

    /// The colour of each part.
    pub fn sections(self) -> Sections {
        match self {
            ColourTheme::Graphite => Sections {
                e1: rgb(64, 218, 170),
                e2: rgb(78, 196, 236),
                filter: rgb(170, 120, 255),
                filter2: rgb(240, 130, 200),
                modulation: rgb(240, 110, 190),
                amp: rgb(110, 220, 140),
                fx: rgb(110, 150, 255),
                macros: rgb(255, 205, 90),
                arp: rgb(250, 120, 95),
                macro_knobs: [
                    rgb(78, 196, 236),
                    rgb(240, 100, 96),
                    rgb(246, 160, 64),
                    rgb(168, 124, 255),
                ],
                off: rgb(110, 110, 110),
            },
            // Graphite's colours sit as well on blue-grey.
            ColourTheme::Slate => ColourTheme::Graphite.sections(),
            ColourTheme::Midnight => Sections {
                e1: rgb(0, 228, 200),
                e2: rgb(60, 182, 255),
                filter: rgb(140, 126, 255),
                filter2: rgb(214, 122, 255),
                modulation: rgb(255, 106, 200),
                amp: rgb(84, 236, 172),
                fx: rgb(92, 142, 255),
                macros: rgb(255, 210, 112),
                arp: rgb(255, 128, 112),
                macro_knobs: [
                    rgb(0, 200, 255),
                    rgb(255, 106, 132),
                    rgb(255, 180, 84),
                    rgb(150, 130, 255),
                ],
                off: rgb(88, 104, 124),
            },
            ColourTheme::Amber => Sections {
                e1: rgb(255, 168, 56),
                e2: rgb(236, 206, 120),
                filter: rgb(232, 112, 78),
                filter2: rgb(240, 152, 120),
                modulation: rgb(236, 120, 150),
                amp: rgb(190, 210, 110),
                fx: rgb(118, 198, 182),
                macros: rgb(255, 206, 96),
                arp: rgb(250, 136, 76),
                macro_knobs: [
                    rgb(236, 206, 120),
                    rgb(232, 112, 78),
                    rgb(190, 210, 110),
                    rgb(118, 198, 182),
                ],
                off: rgb(122, 110, 96),
            },
            ColourTheme::Daylight => Sections {
                e1: rgb(0, 150, 116),
                e2: rgb(0, 124, 200),
                filter: rgb(116, 72, 224),
                filter2: rgb(198, 52, 140),
                modulation: rgb(214, 46, 130),
                amp: rgb(30, 150, 72),
                fx: rgb(52, 96, 224),
                macros: rgb(196, 134, 0),
                arp: rgb(222, 86, 46),
                macro_knobs: [
                    rgb(0, 124, 200),
                    rgb(212, 60, 60),
                    rgb(212, 120, 0),
                    rgb(116, 72, 224),
                ],
                off: rgb(150, 155, 166),
            },
        }
    }

    /// The whole Ichos theme: the skeuomorphic skin with Terranos's knobs,
    /// on this theme's palette.
    pub fn theme(self) -> Theme {
        Theme::skeuomorphic()
            .with_palette(self.palette())
            .with_skin(TerranosSkin::default())
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

thread_local! {
    static CURRENT: Cell<ColourTheme> = const { Cell::new(ColourTheme::Graphite) };
}

/// Draws this frame in `theme`: what [`colours`] returns from now on, on
/// this thread.
pub(crate) fn set_current(theme: ColourTheme) {
    CURRENT.with(|c| c.set(theme));
}

/// The colour of each part, in the theme being drawn.
pub(crate) fn colours() -> Sections {
    CURRENT.with(|c| c.get()).sections()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_distinct_and_keys_round_trip() {
        for (i, t) in ColourTheme::ALL.iter().enumerate() {
            assert!(ColourTheme::ALL[..i].iter().all(|o| o.name() != t.name()));
            assert_eq!(t.key(), t.name().to_lowercase());
            assert_eq!(ColourTheme::from_key(t.key()), Some(*t));
        }
        assert_eq!(ColourTheme::from_key("neon"), None);
    }

    #[test]
    fn light_themes_have_dark_part_colours() {
        // a part's colour is its text on chips and selected segments
        let luma = |c: Color32| 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32;
        for t in ColourTheme::ALL {
            let s = t.sections();
            let parts = [s.e1, s.e2, s.filter, s.filter2, s.modulation, s.amp, s.fx, s.arp];
            for c in parts {
                if t.palette().is_light() {
                    assert!(luma(c) < 140.0, "{} has a pale part colour {c:?}", t.name());
                } else {
                    assert!(luma(c) > 100.0, "{} has a dark part colour {c:?}", t.name());
                }
            }
        }
    }
}
