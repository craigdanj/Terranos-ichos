//! The panel drawn with Vello: GPU vector graphics in the Ichos skeuomorphic
//! skin, in the colour theme picked in the settings window ([`themes`]). The crug panel in [`super`] opens instead
//! where Vello can't run.
//!
//! Every page, the wavetable and MSEG editors, the preset browser and the
//! settings window are drawn here. Text fields (a preset's name, the browser's
//! search) are egui fields over the panel, as Ichos's own value entry is.

mod dialogs;
mod menu;
mod mseg;
mod pages;
mod skin;
pub mod themes;
mod widgets;

use super::{App, ShellCell};
use themes::{ColourTheme, colours};
use ichos::vello::paint::alpha;
use ichos::vello::{
    Align2, Color32, IconButton, Icon, Led, PresetAction, PresetBar, Pos2, Rect, Stroke, Ui, Vec2, VelloEditor,
    WindowIcon,
};
use std::time::Instant;

/// The size the panel is laid out at, in logical pixels.
pub const SIZE: (u32, u32) = (1448, 940);

/// The smallest the window can be scaled to, as a fraction of [`SIZE`].
const MIN_SCALE: f32 = 0.5;
/// The size the window first opens at: comfortable on a laptop screen.
const OPEN_SCALE: f32 = 0.75;

/// The page area, between the header and the keyboard.
pub(crate) const PAGE: Rect = Rect {
    min: Pos2::new(24.0, 64.0),
    max: Pos2::new(1424.0, 744.0),
};
/// The keyboard module at the foot of every page.
pub(crate) const KEYS: Rect = Rect {
    min: Pos2::new(24.0, 756.0),
    max: Pos2::new(1424.0, 906.0),
};
const HEADER: Rect = Rect {
    min: Pos2::new(24.0, 12.0),
    max: Pos2::new(1424.0, 52.0),
};
const STATUS: Rect = Rect {
    min: Pos2::new(28.0, 912.0),
    max: Pos2::new(1420.0, 930.0),
};

const PAGES: [&str; 4] = ["SYNTH", "MOD", "ARP", "FX"];

/// What the panel keeps between frames, besides the [`App`].
pub struct Panel {
    last_frame: Option<Instant>,
    /// Seconds since the panel opened, for pulsing outlines.
    pub(crate) time: f32,
    /// The menu open over the panel.
    pub(crate) menu: Option<menu::Open>,
    /// A modulation source being dragged from its chip, and where from.
    pub(crate) chip: Option<(usize, Pos2)>,
    /// An effect being dragged along the chain.
    pub(crate) fx_drag: Option<usize>,
    /// Where each engine module is, for files dropped on one.
    pub(crate) engine_rects: [Rect; 2],
    /// Put the cursor in the save window's name field when it opens.
    pub(crate) save_focus: bool,
    /// The colour theme the [`Ui`] was last given.
    theme: Option<ColourTheme>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            last_frame: None,
            time: 0.0,
            menu: None,
            chip: None,
            fx_drag: None,
            engine_rects: [Rect::NOTHING; 2],
            save_focus: false,
            theme: None,
        }
    }
}

impl std::fmt::Debug for Panel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Panel").finish_non_exhaustive()
    }
}

impl Panel {
    /// Draws the whole panel; called every frame.
    pub fn show(&mut self, ui: &mut Ui<'_>, app: &mut App) {
        let now = Instant::now();
        let dt = self.last_frame.map_or(1.0 / 60.0, |t| (now - t).as_secs_f32()).clamp(0.0, 0.1);
        self.last_frame = Some(now);
        self.time = app.time;
        app.begin_frame(dt);
        // the colour theme: this frame's part colours, and the palette when it changes
        themes::set_current(app.colour_theme);
        if self.theme != Some(app.colour_theme) {
            ui.set_theme(app.colour_theme.theme());
            self.theme = Some(app.colour_theme);
        }

        // The app keeps its keys: with no DAW behind it, a key nobody handled
        // makes the system play its alert. A plugin passes them on to the DAW.
        ui.capture_keys(app.host.has_settings());
        // keys: shortcuts, the computer keyboard, Escape (not offscreen)
        if let Some(ctx) = ui.egui_ctx().cloned() {
            app.shortcuts(&ctx);
            app.computer_keys(&ctx);
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.menu = None;
            }
        }
        // files dropped on an engine go to it
        if !ui.input().dropped.is_empty() {
            let files = ui.input().dropped.clone();
            let over_two = ui.input().pointer.is_some_and(|p| self.engine_rects[1].contains(p));
            app.import_files(&files, over_two as usize);
        }

        // what sits on top: dialogs and the menu
        let mut covers = dialogs::open_rects(app);
        let menu_rect = self.menu.as_ref().map(|m| m.rect(app));
        if let Some(r) = menu_rect {
            covers.push(r);
        }

        ui.beneath(&covers, |ui| {
            self.header(ui, app);
            match app.page {
                1 => pages::mod_page(ui, app, self),
                2 => pages::arp_page(ui, app, self),
                3 => pages::fx_page(ui, app, self),
                _ => pages::synth_page(ui, app, self),
            }
            pages::keys_module(ui, app, self, KEYS);
            if !app.message.is_empty() {
                let theme = ui.theme().clone();
                let dim = theme.typography.label().color(theme.palette.text_dim);
                ui.text_in(STATUS, Align2::LEFT_CENTER, &app.message, &dim);
            }
        });
        self.floating_chip(ui);

        // dialogs, under the menu
        let menu_only: Vec<Rect> = menu_rect.into_iter().collect();
        ui.beneath(&menu_only, |ui| dialogs::show(ui, app, self));

        if let Some(open) = self.menu.take() {
            self.menu = menu::show(ui, app, open);
        }
        if ui.input().released || !ui.input().primary_down {
            self.chip = None;
            self.fx_drag = None;
        }

        let busy = ui.input().primary_down;
        let t = app.started.elapsed().as_secs_f64();
        app.history.track(&app.params, t, busy);
    }

    /// The source chip being dragged, under the pointer, with a line back
    /// to where it came from.
    fn floating_chip(&mut self, ui: &mut Ui<'_>) {
        let (Some((s, from)), Some(at)) = (self.chip, ui.input().pointer) else {
            return;
        };
        let accent = if (crate::params::SRC_MACRO..crate::params::SRC_MACRO + 4).contains(&s) {
            colours().macros
        } else {
            colours().modulation
        };
        ui.painter().line_segment([from, at], Stroke::new(1.5, alpha(accent, 0.6)));
        let size = widgets::chip_size(ui, s);
        widgets::paint_chip(ui, Rect::from_min_size(at + Vec2::new(8.0, 8.0), size), s, accent, true);
    }

    fn header(&mut self, ui: &mut Ui<'_>, app: &mut App) {
        let theme = ui.theme().clone();
        let pal = &theme.palette;
        let cy = HEADER.center().y;
        let right = wordmark(ui, Pos2::new(HEADER.left(), cy + 1.0), pal.text);

        // pages: plain names, the open one lit and underlined in its colour
        let tabs = Rect::from_min_size(Pos2::new(right + 22.0, cy - 16.0), Vec2::new(250.0, 32.0));
        if let Some(page) = page_tabs(ui, tabs, app.page) {
            app.page = page;
            self.menu = None;
        }

        // presets
        let bar = Rect::from_min_size(Pos2::new(tabs.right() + 18.0, cy - 17.0), Vec2::new(290.0, 34.0));
        let label = app.preset_label();
        match PresetBar::new(&label).show(ui, bar) {
            Some(PresetAction::Next) => app.step_preset(1),
            Some(PresetAction::Previous) => app.step_preset(-1),
            Some(PresetAction::Save) => {
                app.open_save();
                self.save_focus = true;
            }
            Some(PresetAction::Load | PresetAction::Browse) => {
                app.browser.open = !app.browser.open;
                app.browser.focus = app.browser.open;
            }
            None => {}
        }
        ui.tooltip(bar, "Click the name to browse presets (⌘F). Save stores the sound as a user preset");
        let mut x = bar.right() + 12.0;
        let can_undo = app.history.can_undo();
        if widgets::history_button(ui, Pos2::new(x + 14.0, cy), false, can_undo) {
            app.undo();
        }
        ui.tooltip(Rect::from_center_size(Pos2::new(x + 14.0, cy), Vec2::splat(28.0)), "Undo (⌘Z / Ctrl+Z)");
        x += 34.0;
        let can_redo = app.history.can_redo();
        if widgets::history_button(ui, Pos2::new(x + 14.0, cy), true, can_redo) {
            app.redo();
        }
        ui.tooltip(Rect::from_center_size(Pos2::new(x + 14.0, cy), Vec2::splat(28.0)), "Redo (⇧⌘Z / Ctrl+Y)");
        x += 38.0;
        if app.random_label.is_none() {
            let fav = app.is_favourite();
            let star = Rect::from_center_size(Pos2::new(x + 9.0, cy), Vec2::splat(20.0));
            if widgets::star(ui, star, fav) {
                app.toggle_favourite();
            }
            ui.tooltip(star, if fav { "Remove from favourites" } else { "Add to favourites" });
        }
        x += 28.0;
        let die = Rect::from_center_size(Pos2::new(x + 15.0, cy), Vec2::splat(30.0));
        if widgets::dice(ui, die) {
            let vary = ui.input().shift;
            app.dice(vary);
        }
        ui.tooltip(die, "Random sound (Shift-click: vary the current sound a little). Undo goes back");

        // from the right: settings, volume, meters, tempo, voices, CPU
        let mut r = HEADER.right();
        // settings: audio and MIDI in the app; the colour theme and panic in both
        let at = Pos2::new(r - 15.0, cy);
        if IconButton::new(Icon::Gear).ghost().diameter(30.0).show_at(ui, at).clicked {
            app.show_settings = !app.show_settings;
        }
        ui.tooltip(Rect::from_center_size(at, Vec2::splat(30.0)), if app.host.has_settings() { "Settings: audio, MIDI and colour theme" } else { "Settings: colour theme and panic (all notes off)" });
        r -= 44.0;
        let tempo = Rect::from_min_size(Pos2::new(r - 100.0, cy - 14.0), Vec2::new(100.0, 28.0));
        widgets::tempo_box(ui, tempo, &app.params, &app.shared, app.host.host_clock());
        r -= 116.0;
        let voices = app.shared.voices();
        let dim = theme.typography.scale().size(10.0).color(pal.text_dim);
        let value = theme.typography.value(11.0).color(pal.text);
        ui.text(Pos2::new(r - 30.0, cy - 7.0), Align2::CENTER_CENTER, "VOICES", &dim);
        let t = ui.text(
            Pos2::new(r - 30.0, cy + 8.0),
            Align2::CENTER_CENTER,
            &format!("{voices} / 16"),
            &value,
        );
        Led::new(if voices > 0 { 1.0 } else { 0.0 })
            .color(colours().amp)
            .radius(3.5)
            .show_at(ui, Pos2::new(t.left() - 9.0, cy + 8.0));
        ui.tooltip(Rect::from_center_size(Pos2::new(r - 30.0, cy), Vec2::new(64.0, 32.0)), "Voices playing, of 16");
        r -= 84.0;
        let cpu = Rect::from_min_size(Pos2::new(r - 74.0, cy - 13.0), Vec2::new(74.0, 26.0));
        widgets::cpu_meter(ui, cpu, &app.shared);
    }
}

/// The colour of the page each tab opens.
fn tab_colours() -> [Color32; 4] {
    let c = colours();
    [c.e1, c.modulation, c.arp, c.e2]
}

/// The page tabs across `rect`: names in plain type, the open page's lit in
/// its colour over a glowing underline. Returns a page clicked.
fn page_tabs(ui: &mut Ui<'_>, rect: Rect, open: usize) -> Option<usize> {
    let theme = ui.theme().clone();
    let pal = &theme.palette;
    let font = theme.typography.label().size(theme.typography.label_size * 1.15);
    let w = rect.width() / PAGES.len() as f32;
    let mut picked = None;
    for (i, name) in PAGES.iter().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(rect.left() + w * i as f32, rect.top()),
            Vec2::new(w, rect.height()),
        );
        let hovered = ui.hovers(cell);
        if hovered {
            ui.set_cursor(ichos::vello::MouseCursor::Hand);
        }
        if ui.pressed_in(cell) && i != open {
            picked = Some(i);
        }
        let on = i == open;
        let colour = tab_colours()[i];
        let ink = if on {
            colour
        } else if hovered {
            pal.text
        } else {
            ichos::vello::paint::mix(pal.text_dim, pal.text, 0.35)
        };
        let t = ui.text(cell.center(), Align2::CENTER_CENTER, name, &font.color(ink));
        if on {
            let y = cell.bottom() - 1.0;
            let line = [Pos2::new(t.left() - 6.0, y), Pos2::new(t.right() + 6.0, y)];
            let mut p = ui.painter();
            p.line_round(line, Stroke::new(7.0, alpha(colour, 0.12)));
            p.line_round(line, Stroke::new(4.0, alpha(colour, 0.25)));
            p.line_round(line, Stroke::new(2.0, colour));
        }
    }
    picked
}

/// The TERRANOS wordmark with its left edge at `left`, centred on `left.y`:
/// widely spaced capitals, the O a blue ring with one wave cycle through it
/// (docs/logo/terranos-logo.svg). Returns the right edge.
fn wordmark(ui: &mut Ui<'_>, left: Pos2, text: Color32) -> f32 {
    let theme = ui.theme().clone();
    let style = theme.typography.heading(1.0).size(25.0).weight(500.0).color(text);
    let track = 4.5;
    let mut p = ui.painter();
    let mut x = left.x;
    let letter = |p: &mut ichos::vello::Painter<'_>, x: &mut f32, s: &str| {
        let r = p.engraved_text(Pos2::new(*x, left.y), Align2::LEFT_CENTER, s, &style);
        *x = r.right() + track;
    };
    for s in ["T", "E", "R", "R", "A", "N"] {
        letter(&mut p, &mut x, s);
    }
    let r = 9.0;
    let c = Pos2::new(x + r + 3.0, left.y);
    p.circle_stroke(c, r + 1.5, Stroke::new(4.0, alpha(colours().fx, 0.12)));
    p.circle_stroke(c, r, Stroke::new(2.6, colours().fx));
    let wave: Vec<Pos2> = (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            Pos2::new(c.x - 6.5 + 13.0 * t, c.y - 5.0 * (t * std::f32::consts::TAU).sin())
        })
        .collect();
    p.line_rounded(&wave, Stroke::new(1.8, text));
    x = c.x + r + 1.3 + track;
    letter(&mut p, &mut x, "S");
    x - track
}

/// The editor: the Vello panel, with the crug panel as its fallback.
pub(crate) fn editor(
    cell: ShellCell,
    open_size: Option<(u32, u32)>,
    fallback: Box<dyn ichos::Editor>,
) -> Box<dyn ichos::Editor> {
    let open = open_size.unwrap_or((
        (SIZE.0 as f32 * OPEN_SCALE) as u32,
        (SIZE.1 as f32 * OPEN_SCALE) as u32,
    ));
    let theme = cell.with(|shell| shell.app.colour_theme).unwrap_or_default();
    VelloEditor::new(SIZE, (cell, Panel::default()), |ui, (cell, panel)| {
        cell.with(|shell| {
            panel.show(ui, &mut shell.app);
            let down = ui.input().primary_down;
            shell.after_frame(ui.host(), down);
        });
    })
    .with_theme(theme.theme())
    // Drag the window's corner to scale the whole panel, down to half size.
    .with_scaling(MIN_SCALE)
    .with_open_size(open)
    .with_icon(WindowIcon {
        rgba: crate::icon::rgba(256),
        width: 256,
        height: 256,
    })
    .with_fallback(fallback)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Host, App};
    use crate::dsp::TapConsumer;

    struct Silent;
    impl Host for Silent {
        fn note_on(&mut self, _: u8, _: u8) {}
        fn note_off(&mut self, _: u8) {}
        fn pitch_bend(&mut self, _: f32) {}
        fn panic(&mut self) {}
        fn tap(&mut self) -> Option<&mut TapConsumer> {
            None
        }
        fn sample_rate(&self) -> f64 {
            48_000.0
        }
        fn has_settings(&self) -> bool {
            true
        }
    }

    /// The desktop app's host: one with audio and MIDI devices.
    struct Desk;
    impl Host for Desk {
        fn note_on(&mut self, _: u8, _: u8) {}
        fn note_off(&mut self, _: u8) {}
        fn pitch_bend(&mut self, _: f32) {}
        fn panic(&mut self) {}
        fn tap(&mut self) -> Option<&mut TapConsumer> {
            None
        }
        fn sample_rate(&self) -> f64 {
            48_000.0
        }
        fn has_settings(&self) -> bool {
            true
        }
        fn devices(&self) -> Option<crate::ui::Devices> {
            Some(crate::ui::Devices {
                status: "MacBook Pro Speakers · 48 kHz".into(),
                outputs: vec!["MacBook Pro Speakers".into()],
                midi_inputs: vec![],
                output: None,
                midi_input: None,
            })
        }
    }

    fn app(page: &str) -> App {
        app_on(Box::new(Silent), page)
    }

    fn app_on(host: Box<dyn Host>, page: &str) -> App {
        let bank = std::sync::Arc::new(crate::wavetables::factory_bank().unwrap());
        let params = std::sync::Arc::new(crate::params::Params::new(bank.factory_count()).unwrap());
        let shared = std::sync::Arc::new(crate::dsp::shared::Shared::default());
        App::new(params, bank, shared, host, Some("Init"), true, Some(page))
    }

    /// A file chosen in the wavetable editor's dialog is analysed into its
    /// draft by the next frame; a cancelled dialog changes nothing.
    #[test]
    fn a_picked_recording_reaches_the_wavetable_editor() {
        use crate::ui::picker::{Picker, Purpose};
        let mut app = app("synth");
        app.open_wt_editor(0, None, false);
        app.picker = Picker::answered(Purpose::Analyse, vec![]);
        app.begin_frame(0.0);
        assert_eq!(app.wt_editor.as_ref().unwrap().status, "");

        let missing = std::path::PathBuf::from("no-such-recording.wav");
        app.picker = Picker::answered(Purpose::Analyse, vec![missing]);
        app.begin_frame(0.0);
        let status = &app.wt_editor.as_ref().unwrap().status;
        assert!(status.starts_with("Couldn't analyse"), "{status}");

        let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5).collect();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        let path = dir.join(format!("picked-tone-{}.wav", std::process::id()));
        crate::wav::write(&path, 48_000, 1, &tone).unwrap();
        app.picker = Picker::answered(Purpose::Analyse, vec![path.clone()]);
        app.begin_frame(0.0);
        std::fs::remove_file(&path).unwrap();
        let ed = app.wt_editor.as_ref().unwrap();
        assert!(ed.status.starts_with("Analysed"), "{}", ed.status);
    }

    /// Draws the settings window, as the app and as a plugin shows it, in a
    /// dark and a light theme, to `target/terranos-settings-<host>-<theme>.png`.
    #[test]
    #[ignore = "renders on the GPU; run by hand to look at the settings window"]
    fn settings_snapshot() {
        for theme in [ColourTheme::Graphite, ColourTheme::Daylight] {
            for (host, name) in [(Box::new(Desk) as Box<dyn Host>, "app"), (Box::new(Silent), "plugin")] {
                let mut app = app_on(host, "synth");
                app.colour_theme = theme;
                app.show_settings = true;
                let mut panel = Panel::default();
                let shot = ichos::vello::offscreen::render(SIZE, 1.0, theme.theme(), |ui| panel.show(ui, &mut app));
                if let Some(shot) = shot {
                    let t = theme.name().to_lowercase();
                    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join(format!("target/terranos-settings-{name}-{t}.png"));
                    shot.save_png(&path).unwrap();
                }
            }
        }
    }

    /// Draws each page in each colour theme, to
    /// `target/terranos-theme-<name>-<page>.png`.
    #[test]
    #[ignore = "renders on the GPU; run by hand to look at the themes"]
    fn theme_snapshots() {
        for theme in ColourTheme::ALL {
            for page in ["synth", "mod", "arp", "fx"] {
                let mut app = app(page);
                app.colour_theme = theme;
                let mut panel = Panel::default();
                let shot = ichos::vello::offscreen::render(SIZE, 1.0, theme.theme(), |ui| panel.show(ui, &mut app));
                if let Some(shot) = shot {
                    let name = theme.name().to_lowercase();
                    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join(format!("target/terranos-theme-{name}-{page}.png"));
                    shot.save_png(&path).unwrap();
                }
            }
        }
    }

    /// Draws each page without a window, to `target/terranos-<page>.png`.
    #[test]
    #[ignore = "renders on the GPU; run by hand to look at the panel"]
    fn editor_snapshot() {
        for page in ["synth", "mod", "arp", "fx"] {
            let mut app = app(page);
            let mut panel = Panel::default();
            let shot = ichos::vello::offscreen::render(SIZE, 2.0, app.colour_theme.theme(), |ui| panel.show(ui, &mut app));
            if let Some(shot) = shot {
                let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/terranos-{page}.png"));
                shot.save_png(&path).unwrap();
            }
        }
    }
}
