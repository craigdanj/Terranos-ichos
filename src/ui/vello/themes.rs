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
use serde::{Deserialize, Serialize};
use std::cell::Cell;

/// A colour theme the panel can be drawn in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColourTheme {
    /// Neutral graphite: the panel's original look.
    #[default]
    Graphite,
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
    pub const ALL: [ColourTheme; 1] = [ColourTheme::Graphite];

    /// The theme's name, as the settings window shows it.
    pub fn name(self) -> &'static str {
        match self {
            ColourTheme::Graphite => "Graphite",
        }
    }

    /// The Ichos palette for the body.
    pub fn palette(self) -> Palette {
        match self {
            ColourTheme::Graphite => Palette::graphite(),
        }
    }

    /// The colour of each part.
    pub fn sections(self) -> Sections {
        match self {
            ColourTheme::Graphite => Sections {
                e1: Color32::from_rgb(64, 218, 170),
                e2: Color32::from_rgb(78, 196, 236),
                filter: Color32::from_rgb(170, 120, 255),
                filter2: Color32::from_rgb(240, 130, 200),
                modulation: Color32::from_rgb(240, 110, 190),
                amp: Color32::from_rgb(110, 220, 140),
                fx: Color32::from_rgb(110, 150, 255),
                macros: Color32::from_rgb(255, 205, 90),
                arp: Color32::from_rgb(250, 120, 95),
                macro_knobs: [
                    Color32::from_rgb(78, 196, 236),
                    Color32::from_rgb(240, 100, 96),
                    Color32::from_rgb(246, 160, 64),
                    Color32::from_rgb(168, 124, 255),
                ],
                off: Color32::from_gray(110),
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
