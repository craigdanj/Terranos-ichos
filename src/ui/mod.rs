//! Terranos's interface.
//!
//! The panel is drawn on the GPU with Ichos's Vello widgets ([`vello`]); where
//! Vello can't run (no usable GPU, or `ICHOS_GUI=egui`) the crug panel in this
//! module opens instead. Both draw the same [`App`], which runs in the desktop
//! window (`standalone`) and inside a plugin host's editor window. What
//! differs — where notes go, audio-device settings, the clock — is behind the
//! [`Host`] trait.

pub mod plugin_host;
#[cfg(feature = "plugin")]
pub mod plugin_editor;
mod analysis;
mod controls;
mod mseg_editor;
pub mod browser;
pub mod wt_editor;
pub mod history;
mod pages;
mod picker;
pub mod vello;
#[cfg(feature = "standalone")]
pub mod settings;
#[cfg(feature = "standalone")]
pub mod standalone;

use crate::dsp::shared::Shared;
use crate::dsp::TapConsumer;
use crate::params::{idx, Params};
use crate::presets::{self, Preset};
use crate::wavetables::{self, Bank, Builder};
use analysis::Analysis;
use history::History;
use picker::{Picker, Purpose};
use crug::prelude::*;
use egui::{Align, Key, Layout, Vec2};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// What the interface needs from whatever is running the engine.
pub trait Host {
    fn note_on(&mut self, note: u8, velocity: u8);
    fn note_off(&mut self, note: u8);
    /// −1..=1.
    fn pitch_bend(&mut self, value: f32);
    fn panic(&mut self);
    /// Output samples for the scopes.
    fn tap(&mut self) -> Option<&mut TapConsumer>;
    fn sample_rate(&self) -> f64;
    /// The wavetable bank changed (import/remove): use it for future engines.
    fn set_bank(&mut self, _bank: Arc<Bank>) {}
    /// Is there an audio/MIDI settings window?
    fn has_settings(&self) -> bool {
        false
    }
    /// The audio outputs and MIDI inputs, for the settings window.
    fn devices(&self) -> Option<Devices> {
        None
    }
    /// Act on the settings window; returns a status message to show.
    fn device_action(&mut self, _action: DeviceAction) -> Option<String> {
        None
    }
    /// Names of the audio output and MIDI input in use (desktop app), for saving.
    fn device_names(&self) -> (Option<String>, Option<String>) {
        (None, None)
    }
    /// Tempo comes from a plugin host.
    fn host_clock(&self) -> bool {
        false
    }
}

/// The audio and MIDI devices, as the settings window shows them.
#[derive(Debug, Clone, Default)]
pub struct Devices {
    /// What's playing: device and sample rate, or why there's no audio.
    pub status: String,
    pub outputs: Vec<String>,
    pub midi_inputs: Vec<String>,
    /// The chosen output (`None`: the system default) and MIDI input.
    pub output: Option<String>,
    pub midi_input: Option<String>,
}

/// Something done in the settings window.
#[derive(Debug, Clone, PartialEq)]
pub enum DeviceAction {
    Output(Option<String>),
    MidiInput(Option<String>),
    RestartAudio,
    RefreshDevices,
    Panic,
}

/// Section colours.
pub mod col {
    use egui::Color32;
    pub const E1: Color32 = Color32::from_rgb(64, 218, 170);
    pub const E2: Color32 = Color32::from_rgb(78, 196, 236);
    pub const FILTER: Color32 = Color32::from_rgb(170, 120, 255);
    pub const MOD: Color32 = Color32::from_rgb(240, 110, 190);
    pub const AMP: Color32 = Color32::from_rgb(110, 220, 140);
    pub const FX: Color32 = Color32::from_rgb(110, 150, 255);
    pub const MACRO: Color32 = Color32::from_rgb(255, 205, 90);
    pub const ARP: Color32 = Color32::from_rgb(250, 120, 95);
}

const PAGES: [&str; 4] = ["SYNTH", "MOD", "ARP", "FX"];

/// What runs after each frame of either panel, with the editor's host and
/// whether a mouse button is held: reporting edits to a plugin host, or
/// saving the desktop app's settings.
pub type AfterFrame = Box<dyn FnMut(&mut App, &dyn ichos::GuiHost, bool)>;

/// The interface's state, shared by the Vello panel and the crug panel it
/// falls back to (only one of them is open at a time).
pub struct Shell {
    pub app: App,
    pub after_frame: Option<AfterFrame>,
}

/// A [`Shell`] the editors share.
#[derive(Clone)]
pub struct ShellCell(Arc<std::sync::Mutex<Shell>>);

// SAFETY: the App holds state for the GUI thread (its host, egui-side
// caches). It is created before the editor opens and then used only by the
// editor's frames, on the thread that draws them, one at a time, through the
// mutex; the desktop app touches it again only after the window has closed.
unsafe impl Send for ShellCell {}

impl ShellCell {
    pub fn new(app: App, after_frame: Option<AfterFrame>) -> Self {
        Self(Arc::new(std::sync::Mutex::new(Shell { app, after_frame })))
    }

    /// Runs `f` on the shell, unless a frame panicked while holding it.
    pub fn with<R>(&self, f: impl FnOnce(&mut Shell) -> R) -> Option<R> {
        self.0.lock().ok().map(|mut shell| f(&mut shell))
    }
}

impl Shell {
    fn after_frame(&mut self, host: &dyn ichos::GuiHost, pointer_down: bool) {
        if let Some(f) = self.after_frame.as_mut() {
            f(&mut self.app, host, pointer_down);
        }
    }
}

/// The editor: the Vello panel, with the crug panel as its fallback. It
/// opens at `open_size` (logical pixels) if given, else at 75%.
pub fn editor(cell: ShellCell, open_size: Option<(u32, u32)>) -> Box<dyn ichos::Editor> {
    vello::editor(cell.clone(), open_size, crug_editor(cell))
}

/// The crug panel in an Ichos egui editor, scaled to fit its window.
fn crug_editor(cell: ShellCell) -> Box<dyn ichos::Editor> {
    use ichos::gui::{EguiEditor, gui_host};
    const OPEN_SCALE: f32 = 0.75;
    let size = ((WIDTH * OPEN_SCALE) as u32, (HEIGHT * OPEN_SCALE) as u32);
    // Below the smallest interface scale the design no longer fits.
    let min_size = ((WIDTH * MIN_SCALE) as u32, (HEIGHT * MIN_SCALE) as u32);
    EguiEditor::new(size, cell, |ui, cell| {
        let ctx = ui.ctx().clone();
        let themed = egui::Id::unique("terranos-theme");
        if ctx.data(|d| d.get_temp::<bool>(themed)).is_none() {
            install_theme(&ctx);
            ctx.data_mut(|d| d.insert_temp(themed, true));
        }
        // fit the design size into the window
        let native = ctx.viewport_rect().size() * ctx.zoom_factor();
        let z = fit_scale(native);
        if native.x > 0.0 && (z - ctx.zoom_factor()).abs() > 0.002 {
            ctx.set_zoom_factor(z);
        }
        cell.with(|shell| {
            shell.app.show(ui);
            let host = gui_host(&ctx);
            let down = ctx.input(|i| i.pointer.any_down());
            shell.after_frame(&*host, down);
        });
    })
    .with_resizing(min_size)
    .boxed()
}

/// Design size of the interface in points.
pub const WIDTH: f32 = 1448.0;
pub const HEIGHT: f32 = 1030.0;

/// Computer-keyboard piano: two rows, starting at C.
const KEYMAP: [(Key, i32); 17] = [
    (Key::A, 0),
    (Key::W, 1),
    (Key::S, 2),
    (Key::E, 3),
    (Key::D, 4),
    (Key::F, 5),
    (Key::T, 6),
    (Key::G, 7),
    (Key::Y, 8),
    (Key::H, 9),
    (Key::U, 10),
    (Key::J, 11),
    (Key::K, 12),
    (Key::O, 13),
    (Key::L, 14),
    (Key::P, 15),
    (Key::Semicolon, 16),
];

pub struct App {
    pub params: Arc<Params>,
    pub bank: Arc<Bank>,
    pub shared: Arc<Shared>,
    pub host: Box<dyn Host>,
    pub analysis: Analysis,
    pub table_names: Vec<String>,
    pub page: usize,
    /// Where the last frame's page content reached, relative to the page area
    /// (checked by the layout tests).
    content_used: egui::Rect,
    pub mod_tab: usize,
    pub mseg_tab: usize,
    pub wt_editor: Option<wt_editor::WtEditor>,
    /// The file dialog, answered in [`begin_frame`](Self::begin_frame).
    picker: Picker,
    pub(crate) presets: Vec<Preset>,
    pub(crate) preset: usize,
    /// The colour theme the Vello panel is drawn in.
    pub(crate) colour_theme: vello::themes::ColourTheme,
    pub(crate) show_settings: bool,
    pub(crate) show_save: bool,
    pub(crate) browser: browser::Browser,
    pub(crate) favourites: presets::Favourites,
    pub(crate) save_name: String,
    pub(crate) save_tags: String,
    /// Shown instead of the preset name after the dice made a new sound.
    pub(crate) random_label: Option<String>,
    pub message: String,
    pub(crate) keys_down: [bool; KEYMAP.len()],
    pub(crate) octave: i32,
    pub pitch_wheel: f32,
    /// Engine module rectangles, for dropping wavetable files on an engine.
    pub engine_rects: [egui::Rect; 2],
    pub frame: u64,
    pub demo: bool,
    pub(crate) started: Instant,
    pub time: f32,
    /// Recent TAP presses (seconds since start).
    pub(crate) taps: Vec<f32>,
    pub history: History,
    /// Parameter that was waiting for MIDI learn last frame.
    pub(crate) learning: Option<usize>,
}

/// Paint the TERRANOS wordmark with its left edge at `left`, centred on
/// `left.y`: widely spaced capitals, the O a blue ring with one wave cycle
/// through it (docs/logo/terranos-logo.svg). Returns the right edge.
pub fn wordmark(p: &egui::Painter, left: egui::Pos2, text: egui::Color32) -> f32 {
    let font = egui::FontId::proportional(25.0);
    let track = 4.5;
    let mut x = left.x;
    let letter = |x: &mut f32, s: &str| {
        let r = crug::paint::engraved_text(p, egui::pos2(*x, left.y), egui::Align2::LEFT_CENTER, s, font.clone(), text, true);
        *x = r.right() + track;
    };
    for s in ["T", "E", "R", "R", "A", "N"] {
        letter(&mut x, s);
    }
    let r = 9.0;
    let c = egui::pos2(x + r + 3.0, left.y);
    p.circle_stroke(c, r + 1.5, egui::Stroke::new(4.0, crug::paint::alpha(col::FX, 0.12)));
    p.circle_stroke(c, r, egui::Stroke::new(2.6, col::FX));
    let wave: Vec<egui::Pos2> = (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            egui::pos2(c.x - 6.5 + 13.0 * t, c.y - 5.0 * (t * std::f32::consts::TAU).sin())
        })
        .collect();
    p.add(egui::Shape::line(wave, egui::Stroke::new(1.8, text)));
    x = c.x + r + 1.3 + track;
    letter(&mut x, "S");
    x - track
}

/// Apply Terranos's crug theme to a context.
pub fn install_theme(ctx: &egui::Context) {
    let theme = Theme::skeuomorphic().with_palette(Palette::graphite());
    theme.apply_to_egui(ctx);
    crug::set_theme(ctx, theme);
}

/// Load the factory bank plus every imported table in the user folder.
/// Width and height of the page area inside the window's margins.
const BODY: Vec2 = Vec2::new(WIDTH - 44.0, HEIGHT - 26.0);

/// The page area, centred in `full` when the window has room to spare.
pub fn content_rect(full: egui::Rect) -> egui::Rect {
    let w = BODY.x.min(full.width());
    let h = full.height().max(0.0);
    let top = full.top() + ((full.height() - BODY.y) * 0.5).max(0.0);
    egui::Rect::from_min_size(egui::pos2(full.center().x - w * 0.5, top), Vec2::new(w, h - (top - full.top())))
}

/// Interface scale that fits the whole layout in a window of `size` (points).
pub fn fit_scale(size: Vec2) -> f32 {
    (size.x / WIDTH).min(size.y / HEIGHT).clamp(MIN_SCALE, MAX_SCALE)
}

/// Smallest and largest interface scale.
pub const MIN_SCALE: f32 = 0.5;
pub const MAX_SCALE: f32 = 2.5;

/// "C4"-style name of a MIDI note.
pub fn note_name(n: f32) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let n = n.round().clamp(0.0, 127.0) as i32;
    format!("{}{}", N[(n % 12) as usize], n / 12 - 1)
}

pub use crate::wavetables::load_bank;

impl App {
    /// `preset` selects a preset by name; it is only applied when `apply` is set
    /// (a plugin editor opening must not reset the sound the host restored).
    pub fn new(
        params: Arc<Params>,
        bank: Arc<Bank>,
        shared: Arc<Shared>,
        host: Box<dyn Host>,
        preset: Option<&str>,
        apply: bool,
        page: Option<&str>,
    ) -> Self {
        let mut presets = presets::factory();
        presets.extend(presets::load_dir(&presets::user_dir()));
        let mut index = 0;
        if let Some(name) = preset {
            if let Some(i) = presets
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(name))
            {
                index = i;
            }
        }
        if apply {
            presets::apply_with_bank(&params, &bank, &presets[index]);
        }
        let page = match page {
            Some("mod") => 1,
            Some("arp") => 2,
            Some("fx") => 3,
            _ => 0,
        };
        let history = History::new(&params);
        Self {
            table_names: bank.names(),
            params,
            bank,
            shared,
            host,
            analysis: Analysis::default(),
            page,
            content_used: egui::Rect::NOTHING,
            mod_tab: 0,
            mseg_tab: 0,
            wt_editor: None,
            picker: Picker::default(),
            presets,
            preset: index,
            colour_theme: Default::default(),
            show_settings: false,
            show_save: false,
            browser: browser::Browser::default(),
            favourites: presets::Favourites::load_from(&presets::Favourites::path()),
            save_name: String::new(),
            save_tags: String::new(),
            random_label: None,
            message: String::new(),
            keys_down: [false; KEYMAP.len()],
            octave: 4,
            pitch_wheel: 0.0,
            engine_rects: [egui::Rect::NOTHING; 2],
            frame: 0,
            demo: false,
            started: Instant::now(),
            time: 0.0,
            taps: vec![],
            history,
            learning: None,
        }
    }

    pub fn undo(&mut self) {
        self.message = if self.history.undo(&self.params) { "Undo".into() } else { "Nothing to undo".into() };
    }

    pub fn redo(&mut self) {
        self.message = if self.history.redo(&self.params) { "Redo".into() } else { "Nothing to redo".into() };
    }

    /// ⌘Z / Ctrl+Z undo, ⇧⌘Z / Ctrl+Y redo, Esc cancels MIDI learn.
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return; // text fields have their own undo
        }
        use egui::{KeyboardShortcut, Modifiers};
        let undo = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
        let redo = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        let redo_y = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);
        // check the longer shortcut first: ⇧⌘Z also matches ⌘Z
        let (r, u) = ctx.input_mut(|i| (i.consume_shortcut(&redo) || i.consume_shortcut(&redo_y), i.consume_shortcut(&undo)));
        if r {
            self.redo();
        } else if u {
            self.undo();
        }
        let find = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
        if ctx.input_mut(|i| i.consume_shortcut(&find)) {
            self.browser.open = true;
            self.browser.focus = true;
        }
        if self.shared.learning().is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.shared.cancel_learn();
            self.message = "MIDI learn cancelled".into();
        }
    }

    /// Report when a MIDI learn completes.
    pub(crate) fn learn_status(&mut self) {
        let now = self.shared.learning();
        if let Some(i) = self.learning {
            if now.is_none() {
                if let (Some(cc), Some(p)) = (self.shared.cc_for_param(i), self.params.all.get(i)) {
                    self.message = format!("MIDI CC {cc} now controls {}", p.info().name);
                }
            }
        }
        if let Some(i) = now {
            if self.learning != now {
                if let Some(p) = self.params.all.get(i) {
                    self.message = format!("MIDI learn: move a control on your MIDI device for {} (Esc cancels)", p.info().name);
                }
            }
        }
        self.learning = now;
    }

    /// Tap tempo: average the last few intervals.
    pub fn tap_tempo(&mut self) {
        let now = self.time;
        if self.taps.last().is_some_and(|t| now - t > 2.0) {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 5 {
            self.taps.remove(0);
        }
        if self.taps.len() >= 2 {
            let span = self.taps[self.taps.len() - 1] - self.taps[0];
            let bpm = 60.0 * (self.taps.len() - 1) as f32 / span.max(1e-3);
            let _ = self.params.bpm.set(bpm.clamp(40.0, 240.0));
        }
    }

    /// Name of the selected preset.
    pub fn preset_name(&self) -> &str {
        self.presets
            .get(self.preset)
            .map_or("", |p| p.name.as_str())
    }

    pub(crate) fn load_preset(&mut self, i: usize) {
        if let Some(p) = self.presets.get(i) {
            self.host.panic();
            presets::apply_with_bank(&self.params, &self.bank, p);
            self.preset = i;
            self.random_label = None;
            self.message = format!("Loaded {}", p.name);
        }
    }

    pub(crate) fn computer_keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (down, oct_dn, oct_up): (Vec<bool>, bool, bool) = ctx.input(|i| {
            (
                KEYMAP.iter().map(|(k, _)| i.key_down(*k)).collect(),
                i.key_pressed(Key::Z),
                i.key_pressed(Key::X),
            )
        });
        if oct_dn || oct_up {
            self.all_keys_up();
            self.octave = (self.octave + if oct_up { 1 } else { -1 }).clamp(0, 8);
        }
        for (i, d) in down.into_iter().enumerate() {
            if d != self.keys_down[i] {
                let note = ((self.octave + 1) * 12 + KEYMAP[i].1).clamp(0, 127) as u8;
                if d {
                    self.host.note_on(note, 100);
                } else {
                    self.host.note_off(note);
                }
                self.keys_down[i] = d;
            }
        }
    }

    pub(crate) fn all_keys_up(&mut self) {
        for i in 0..KEYMAP.len() {
            if self.keys_down[i] {
                let note = ((self.octave + 1) * 12 + KEYMAP[i].1).clamp(0, 127) as u8;
                self.host.note_off(note);
                self.keys_down[i] = false;
            }
        }
    }

    // -----------------------------------------------------------------------
    // Wavetable import
    // -----------------------------------------------------------------------

    /// Switch everything (audio thread, host, UI) to `bank`, keeping each
    /// engine on the table it had by name.
    fn install_bank(&mut self, bank: Bank) {
        let keep: Vec<String> = (0..2)
            .map(|e| {
                self.table_names
                    .get(idx(&self.params.eng[e].table))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
        let bank = Arc::new(bank);
        for (e, name) in keep.iter().enumerate() {
            let i = bank.find(name).unwrap_or(0);
            let _ = self.params.eng[e].table.set(i as f32);
        }
        self.shared.offer_bank(bank.clone());
        self.host.set_bank(bank.clone());
        self.table_names = bank.names();
        self.bank = bank;
    }

    /// Import `.wav` files into the user folder and select the last one on `engine`.
    pub fn import_wavetables(&mut self, paths: &[PathBuf], engine: usize) {
        let dir = wavetables::user_dir();
        let mut user = self.bank.user_tables();
        let mut builder = match Builder::new() {
            Ok(b) => b,
            Err(e) => {
                self.message = format!("Import failed: {e:?}");
                return;
            }
        };
        let mut last = None;
        let mut errors = vec![];
        for path in paths {
            if user.len() >= crate::params::MAX_USER_TABLES {
                errors.push(format!(
                    "only {} imported tables fit; remove one first",
                    crate::params::MAX_USER_TABLES
                ));
                break;
            }
            match wavetables::import_wav(&mut builder, path) {
                Ok(table) => {
                    // keep a copy so it loads next time (and in other projects)
                    let _ = std::fs::create_dir_all(&dir);
                    let dest = dir.join(path.file_name().unwrap_or_default());
                    if dest != *path {
                        if let Err(e) = std::fs::copy(path, &dest) {
                            errors.push(format!("couldn't copy to {}: {e}", dir.display()));
                        }
                    }
                    let name = table.name.clone();
                    user.retain(|t| !t.name.eq_ignore_ascii_case(&name));
                    user.push(Arc::new(table));
                    last = Some(name);
                }
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
        if let Some(name) = last {
            let bank = self.bank.with_user(user);
            self.install_bank(bank);
            if let Some(i) = self.bank.find(&name) {
                let _ = self.params.eng[engine].table.set(i as f32);
            }
            self.message = format!("Imported {name} into Engine {}", engine + 1);
        }
        if !errors.is_empty() {
            self.message = format!("Import: {}", errors.join("; "));
        }
    }

    /// Remove imported table `index` (and its file in the user folder).
    pub fn remove_wavetable(&mut self, index: usize) {
        let Some(t) = self.bank.tables.get(index).cloned() else {
            return;
        };
        if !t.user {
            return;
        }
        let dir = wavetables::user_dir();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.file_stem()
                    .is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&t.name))
                {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        let user: Vec<_> = self
            .bank
            .user_tables()
            .into_iter()
            .filter(|u| !Arc::ptr_eq(u, &t))
            .collect();
        let bank = self.bank.with_user(user);
        self.install_bank(bank);
        self.message = format!("Removed {}", t.name);
    }

    /// Open the wavetable editor for `engine`: a new table, a copy of
    /// `from`, or (with `audio`) straight into the audio file picker.
    pub fn open_wt_editor(&mut self, engine: usize, from: Option<usize>, audio: bool) {
        let draft = match from.and_then(|t| self.bank.tables.get(t)) {
            Some(t) => crate::wtedit::Draft::from_table(t),
            None => crate::wtedit::Draft::new("My table"),
        };
        let mut ed = wt_editor::WtEditor::new(engine, draft);
        ed.pick_audio = audio;
        self.wt_editor = Some(ed);
    }

    /// Save an edited table to the user folder and select it on `engine`.
    pub fn save_drafted_table(&mut self, draft: &crate::wtedit::Draft, engine: usize) -> Result<(), String> {
        let name: String = draft.name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect::<String>().trim().to_string();
        if name.is_empty() {
            return Err("give the table a name".into());
        }
        let replaces = self.bank.user_tables().iter().any(|t| t.name.eq_ignore_ascii_case(&name));
        if !replaces && self.bank.user_tables().len() >= crate::params::MAX_USER_TABLES {
            return Err(format!("only {} of your own tables fit; remove one first", crate::params::MAX_USER_TABLES));
        }
        if self.bank.tables[..self.bank.factory_count()].iter().any(|t| t.name.eq_ignore_ascii_case(&name)) {
            return Err(format!("\"{name}\" is a factory table name; pick another"));
        }
        let dir = wavetables::user_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{name}.wav"));
        let mut d = draft.clone();
        d.name = name;
        d.save_wav(&path).map_err(|e| e.to_string())?;
        self.import_wavetables(&[path], engine);
        Ok(())
    }

    /// Import `.wav` files as samples (copied to the samples folder) and
    /// select the last one on `engine`, with its detected root note.
    pub fn import_samples(&mut self, paths: &[PathBuf], engine: usize) {
        let dir = crate::samples::user_dir();
        let mut user = self.bank.user_samples();
        let mut last = None;
        let mut errors = vec![];
        for path in paths {
            if user.len() >= crate::samples::MAX_USER_SAMPLES {
                errors.push(format!("only {} samples fit; remove one first", crate::samples::MAX_USER_SAMPLES));
                break;
            }
            match crate::samples::import(path) {
                Ok(smp) => {
                    let _ = std::fs::create_dir_all(&dir);
                    let dest = dir.join(path.file_name().unwrap_or_default());
                    if dest != *path {
                        if let Err(e) = std::fs::copy(path, &dest) {
                            errors.push(format!("couldn't copy to {}: {e}", dir.display()));
                        }
                    }
                    let (name, root) = (smp.name.clone(), smp.root);
                    user.retain(|t| !t.name.eq_ignore_ascii_case(&name));
                    user.push(Arc::new(smp));
                    last = Some((name, root));
                }
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
        if let Some((name, root)) = last {
            let keep: Vec<String> = (0..2).map(|e| self.bank.samples.get(idx(&self.params.eng[e].sample)).map(|s| s.name.clone()).unwrap_or_default()).collect();
            let bank = self.bank.with_user_samples(user);
            for (e, n) in keep.iter().enumerate() {
                let _ = self.params.eng[e].sample.set(bank.find_sample(n).unwrap_or(0) as f32);
            }
            self.install_bank(bank);
            if let Some(i) = self.bank.find_sample(&name) {
                let ep = &self.params.eng[engine];
                let _ = ep.sample.set(i as f32);
                let _ = ep.root.set(root);
            }
            self.message = format!("Loaded sample {name} into Engine {} (root note {})", engine + 1, crate::ui::note_name(root));
        }
        if !errors.is_empty() {
            self.message = format!("Sample: {}", errors.join("; "));
        }
    }

    /// Remove sample `index` (one of yours) and its file in the samples folder.
    pub fn remove_sample(&mut self, index: usize) {
        let Some(t) = self.bank.samples.get(index).cloned() else { return };
        if !t.user {
            return;
        }
        if let Ok(rd) = std::fs::read_dir(crate::samples::user_dir()) {
            for e in rd.flatten() {
                let p = e.path();
                if p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&t.name)) {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        let keep: Vec<String> = (0..2).map(|e| self.bank.samples.get(idx(&self.params.eng[e].sample)).map(|s| s.name.clone()).unwrap_or_default()).collect();
        let user: Vec<_> = self.bank.user_samples().into_iter().filter(|u| !Arc::ptr_eq(u, &t)).collect();
        let bank = self.bank.with_user_samples(user);
        for (e, n) in keep.iter().enumerate() {
            let _ = self.params.eng[e].sample.set(bank.find_sample(n).unwrap_or(0) as f32);
        }
        self.install_bank(bank);
        self.message = format!("Removed sample {}", t.name);
    }

    /// Open a file dialog for samples to load into `engine`.
    pub fn pick_samples(&mut self, engine: usize) {
        self.picker.open(Purpose::Samples(engine));
    }

    /// Open a file dialog for wavetables to import into `engine`.
    pub fn pick_wavetables(&mut self, engine: usize) {
        self.picker.open(Purpose::Wavetables(engine));
    }

    /// Open the file dialog the wavetable editor asked for, and use the files
    /// chosen in one that has closed.
    fn picked_files(&mut self) {
        if self.wt_editor.as_mut().is_some_and(|ed| std::mem::take(&mut ed.pick_audio)) {
            self.picker.open(Purpose::Analyse);
        }
        let Some((purpose, files)) = self.picker.poll() else { return };
        if files.is_empty() {
            return; // cancelled
        }
        match purpose {
            Purpose::Samples(engine) => self.import_samples(&files, engine),
            Purpose::Wavetables(engine) => self.import_wavetables(&files, engine),
            Purpose::Analyse => {
                if let Some(ed) = self.wt_editor.as_mut() {
                    ed.analyse_file(&files[0]);
                }
            }
        }
    }

    /// Everything that happens each frame whichever panel is showing:
    /// the clock, the demo chord, files picked, meters and scopes, MIDI learn news.
    pub(crate) fn begin_frame(&mut self, dt: f32) {
        self.frame += 1;
        self.time = self.started.elapsed().as_secs_f32();
        if self.demo {
            self.demo_notes();
        }
        self.picked_files();
        self.shared.collect_garbage();
        let sr = self.host.sample_rate();
        self.analysis.update(self.host.tap(), &self.shared, sr, dt);
        self.learn_status();
    }

    /// The preset bar's text: the preset and its category, or what the
    /// dice made.
    pub(crate) fn preset_label(&self) -> String {
        match &self.random_label {
            Some(l) => l.clone(),
            None => self
                .presets
                .get(self.preset)
                .map(|p| format!("{}   ·   {}", p.name, p.category))
                .unwrap_or_default(),
        }
    }

    /// Load the next (`+1`) or previous (`-1`) preset.
    pub(crate) fn step_preset(&mut self, delta: i32) {
        let n = self.presets.len().max(1) as i32;
        self.load_preset((self.preset as i32 + delta).rem_euclid(n) as usize);
    }

    /// Open the save window with the current preset's name and tags.
    pub(crate) fn open_save(&mut self) {
        let cur = self.presets.get(self.preset).filter(|_| self.random_label.is_none());
        self.save_name = cur.map(|p| p.name.clone()).unwrap_or_default();
        self.save_tags = cur.map(|p| p.tags.join(", ")).unwrap_or_default();
        self.show_save = true;
    }

    /// Save the sound as a user preset named `save_name`.
    pub(crate) fn save_preset(&mut self) {
        if self.save_name.trim().is_empty() {
            return;
        }
        let mut p = presets::capture(&self.params, &self.bank, self.save_name.trim());
        p.tags = presets::parse_tags(&self.save_tags);
        match presets::save(&presets::user_dir(), &p) {
            Ok(path) => {
                self.message = format!("Saved {}", path.display());
                self.presets.retain(|x| !(x.category == "User" && x.name == p.name));
                self.presets.push(p);
                self.preset = self.presets.len() - 1;
                self.random_label = None;
            }
            Err(e) => self.message = format!("Save failed: {e}"),
        }
        self.show_save = false;
    }

    /// Whether the loaded preset is a favourite (never for a dice sound).
    pub(crate) fn is_favourite(&self) -> bool {
        self.random_label.is_none() && self.presets.get(self.preset).is_some_and(|p| self.favourites.contains(p))
    }

    pub(crate) fn toggle_favourite(&mut self) {
        if self.random_label.is_some() {
            return;
        }
        if let Some(p) = self.presets.get(self.preset) {
            self.favourites.toggle(p);
            let _ = self.favourites.save_to(&presets::Favourites::path());
        }
    }

    /// The dice: a new random sound, or with `vary` a small variation of
    /// this one.
    pub(crate) fn dice(&mut self, vary: bool) {
        let seed = (self.started.elapsed().as_nanos() as u32) ^ (self.frame as u32).wrapping_mul(2_654_435_761);
        if vary {
            presets::vary(&self.params, seed, 0.5);
            self.message = "Varied the sound (undo to go back)".into();
            if self.random_label.is_none() {
                self.random_label = self.presets.get(self.preset).map(|p| format!("{} (varied)", p.name));
            }
        } else {
            self.host.panic();
            presets::randomise(&self.params, &self.bank, seed);
            self.random_label = Some(format!("Random {:04}", seed % 10_000));
            self.message = "New random sound: save it to keep it, or undo to go back".into();
        }
    }

    /// Files dropped on `engine`: samples on a SAMPLE engine, else wavetables.
    pub(crate) fn import_files(&mut self, files: &[PathBuf], engine: usize) {
        if idx(&self.params.eng[engine].kind) == crate::params::ENG_SAMPLE {
            self.import_samples(files, engine);
        } else {
            self.import_wavetables(files, engine);
        }
    }

    /// Act on the settings window.
    pub(crate) fn device_action(&mut self, action: DeviceAction) {
        if let Some(m) = self.host.device_action(action) {
            self.message = m;
        }
    }

    fn dropped_files(&mut self, ctx: &egui::Context) {
        let (files, pos) = ctx.input(|i| {
            (
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect::<Vec<_>>(),
                i.pointer.latest_pos(),
            )
        });
        if files.is_empty() {
            return;
        }
        let engine = pos.map_or(0, |p| {
            if self.engine_rects[1].contains(p) {
                1
            } else {
                0
            }
        });
        self.import_files(&files, engine);
    }

    // -----------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let theme = crug::theme(ui.ctx());
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            // wordmark: TERRANOS, its O a blue ring around one wave cycle
            let right = wordmark(ui.painter(), egui::pos2(ui.cursor().left(), ui.cursor().center().y + 1.0), theme.palette.text);
            let x = right;
            ui.add_space(x - ui.cursor().left() + 18.0);
            let mut page = self.page;
            if ui
                .add(
                    Segmented::new(&mut page, &PAGES)
                        .accent(col::E1)
                        .segment_width(70.0)
                        .height(32.0),
                )
                .changed()
            {
                self.page = page;
            }
            ui.add_space(18.0);
            let name = self.preset_label();
            match PresetBar::new(&name).width(224.0).show(ui) {
                Some(PresetAction::Next) => self.step_preset(1),
                Some(PresetAction::Previous) => self.step_preset(-1),
                Some(PresetAction::Save) => self.open_save(),
                Some(PresetAction::Load) | Some(PresetAction::Browse) => {
                    self.browser.open = !self.browser.open;
                    self.browser.focus = self.browser.open;
                }
                None => {}
            }
            ui.add_space(6.0);
            if controls::history_button(ui, false, self.history.can_undo(), "Undo (⌘Z / Ctrl+Z)").clicked() {
                self.undo();
            }
            if controls::history_button(ui, true, self.history.can_redo(), "Redo (⇧⌘Z / Ctrl+Y)").clicked() {
                self.redo();
            }
            let fav = self.is_favourite();
            if self.random_label.is_none() && browser::star(ui, fav).clicked() {
                self.toggle_favourite();
            }
            if browser::dice(ui).clicked() {
                let vary = ui.input(|i| i.modifiers.shift);
                self.dice(vary);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if self.host.has_settings()
                    && ui
                        .add(
                            IconButton::new(Icon::Gear)
                                .ghost()
                                .diameter(30.0)
                                .tooltip("Audio & MIDI settings"),
                        )
                        .clicked()
                {
                    self.show_settings = !self.show_settings;
                }
                ui.allocate_ui_with_layout(
                    Vec2::new(90.0, 30.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.add_space(6.0);
                        let a = &self.analysis;
                        ui.add(
                            Meter::new(a.peak[0])
                                .peak(a.hold[0])
                                .horizontal()
                                .size(Vec2::new(90.0, 7.0)),
                        );
                        ui.add(
                            Meter::new(a.peak[1])
                                .peak(a.hold[1])
                                .horizontal()
                                .size(Vec2::new(90.0, 7.0)),
                        );
                    },
                );
                let mut v = self.params.volume.get();
                if ui
                    .add(
                        Knob::new(&mut v, 0.0..=1.0)
                            .diameter(30.0)
                            .accent(theme.palette.text)
                            .default_value(0.8)
                            .show_value(false),
                    )
                    .on_hover_text("Volume")
                    .changed()
                {
                    let _ = self.params.volume.set(v);
                }
                ui.add_space(6.0);
                controls::tempo_box(ui, &self.params, &self.shared, self.host.host_clock());
                ui.add_space(6.0);
                let voices = self.shared.voices();
                ui.add(
                    Led::new(if voices > 0 { 1.0 } else { 0.0 })
                        .color(col::AMP)
                        .radius(4.0),
                );
                crug::caption(ui, &format!("{voices:>2} / 16"));
                ui.add_space(6.0);
                controls::cpu_meter(ui, &self.shared);
            });
        });
    }

    /// The Audio & MIDI window's contents (crug panel).
    fn devices_ui(&mut self, ui: &mut egui::Ui) -> Option<String> {
        let d = self.host.devices()?;
        let mut action = None;
        ui.label(egui::RichText::new(&d.status).weak());
        ui.add_space(6.0);
        egui::ComboBox::from_label("Output")
            .selected_text(d.output.clone().unwrap_or_else(|| "System default".into()))
            .width(260.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(d.output.is_none(), "System default").clicked() {
                    action = Some(DeviceAction::Output(None));
                }
                for o in &d.outputs {
                    if ui.selectable_label(d.output.as_ref() == Some(o), o).clicked() {
                        action = Some(DeviceAction::Output(Some(o.clone())));
                    }
                }
            });
        egui::ComboBox::from_label("MIDI input")
            .selected_text(d.midi_input.clone().unwrap_or_else(|| "None".into()))
            .width(260.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(d.midi_input.is_none(), "None").clicked() {
                    action = Some(DeviceAction::MidiInput(None));
                }
                for m in &d.midi_inputs {
                    if ui.selectable_label(d.midi_input.as_ref() == Some(m), m).clicked() {
                        action = Some(DeviceAction::MidiInput(Some(m.clone())));
                    }
                }
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Restart audio").clicked() {
                action = Some(DeviceAction::RestartAudio);
            }
            if ui.button("Refresh devices").clicked() {
                action = Some(DeviceAction::RefreshDevices);
            }
            if ui.button("Panic (all notes off)").clicked() {
                action = Some(DeviceAction::Panic);
            }
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new("The interface scales with the window: drag its corner.").weak());
        ui.label(egui::RichText::new("Computer keys: A W S E D F T G Y H U J K O L P ;   ·   Z / X = octave").weak());
        action.and_then(|a| self.host.device_action(a))
    }

    fn windows(&mut self, ctx: &egui::Context) {
        if self.show_settings {
            let mut open = true;
            let mut msg = None;
            egui::Window::new("Audio & MIDI")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    msg = self.devices_ui(ui);
                });
            if let Some(m) = msg {
                self.message = m;
            }
            self.show_settings &= open;
        }
        if self.show_save {
            let mut open = true;
            let mut save = false;
            egui::Window::new("Save preset")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    let r = ui.text_edit_singleline(&mut self.save_name);
                    if ui.memory(|m| m.focused().is_none()) {
                        r.request_focus();
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.save_tags).hint_text("Tags, separated by commas: warm, pad, evolving"));
                    save = ui.button("Save").clicked()
                        || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                    ui.label(
                        egui::RichText::new(presets::user_dir().display().to_string())
                            .weak()
                            .small(),
                    );
                });
            if save && !self.save_name.trim().is_empty() {
                self.save_preset();
                open = false;
            }
            self.show_save &= open;
        }
        if self.browser.open {
            if let browser::Pick::Load(i) = self.browser.show(ctx, &self.presets, self.preset, &mut self.favourites) {
                self.load_preset(i);
            }
        }
    }

    pub(crate) fn demo_notes(&mut self) {
        // used by --demo / screenshots: hold a chord so modulation and scopes are live
        if self.frame == 2 {
            for n in [57u8, 60, 64, 69] {
                self.host.note_on(n, 100);
            }
        }
    }

    /// Draw one frame of the whole interface into `root`.
    pub fn show(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
        self.begin_frame(dt);
        self.shortcuts(&ctx);
        self.computer_keys(&ctx);
        self.dropped_files(&ctx);
        let theme = crug::theme(&ctx);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme.palette.background)
                    .inner_margin(egui::Margin {
                        left: 22,
                        right: 22,
                        top: 14,
                        bottom: 12,
                    }),
            )
            .show(root, |ui| {
                // The layout is designed for WIDTH × HEIGHT. When the window
                // has a different shape than that, keep it centred.
                let full = ui.max_rect();
                let body = content_rect(full);
                let used = ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    self.top_bar(ui);
                    ui.add_space(10.0);
                    match self.page {
                        1 => pages::mod_page(self, ui),
                        2 => pages::arp_page(self, ui),
                        3 => pages::fx_page(self, ui),
                        _ => pages::synth_page(self, ui),
                    }
                    if !self.message.is_empty() {
                        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                            ui.label(egui::RichText::new(&self.message).weak().small());
                        });
                    }
                });
                self.content_used = used.response.rect.translate(-body.min.to_vec2());
            });
        self.windows(&ctx);
        if let Some(mut ed) = self.wt_editor.take() {
            match ed.show(&ctx) {
                wt_editor::Action::None => self.wt_editor = Some(ed),
                wt_editor::Action::Close => {}
                wt_editor::Action::Save => match self.save_drafted_table(&ed.draft, ed.engine) {
                    Ok(()) => {}
                    Err(e) => {
                        ed.status = format!("Not saved: {e}");
                        self.wt_editor = Some(ed);
                    }
                },
            }
        }
        let (time, busy) = ctx.input(|i| (i.time, i.pointer.any_down()));
        self.history.track(&self.params, time, busy);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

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
    }

    /// Every page fits the design size whatever is showing: each modulator
    /// tab, engine type and filter routing, on a plain and a busy preset.
    #[test]
    fn every_page_fits_the_design_size() {
        let bank = Arc::new(crate::wavetables::factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        let shared = Arc::new(crate::dsp::shared::Shared::default());
        let ctx = egui::Context::default();
        install_theme(&ctx);
        let mut app = App::new(params.clone(), bank, shared, Box::new(Silent), None, true, None);
        let (mut tallest, mut widest): ((f32, String), (f32, String)) = Default::default();
        for preset in ["Init", "Trance Gate"] {
            let i = app.presets.iter().position(|p| p.name == preset).unwrap();
            app.load_preset(i);
            for page in 0..PAGES.len() {
                for tab in 0..6 {
                    for kind in 0..4 {
                        for routing in 0..3 {
                            for e in &params.eng {
                                e.kind.set(kind as f32).unwrap();
                            }
                            params.routing.set(routing as f32).unwrap();
                            (app.page, app.mod_tab, app.mseg_tab) = (page, tab, tab % 2);
                            for _ in 0..2 {
                                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(WIDTH, HEIGHT));
                                let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| app.show(ui));
                                out.textures_delta.clear();
                            }
                            let used = app.content_used;
                            let what = format!("{preset}, page {}, modulator tab {tab}, engine type {kind}, routing {routing}", PAGES[page]);
                            if used.bottom() > tallest.0 {
                                tallest = (used.bottom(), what.clone());
                            }
                            if used.right() > widest.0 {
                                widest = (used.right(), what);
                            }
                        }
                    }
                }
            }
        }
        assert!(tallest.0 <= BODY.y + 0.5, "{}: the page is {} tall, the design has {}", tallest.1, tallest.0, BODY.y);
        assert!(widest.0 <= BODY.x + 0.5, "{}: the page is {} wide, the design has {}", widest.1, widest.0, BODY.x);
    }

    #[test]
    fn interface_scale_fits_and_centres() {
        assert_eq!(fit_scale(Vec2::new(WIDTH, HEIGHT)), 1.0);
        assert_eq!(fit_scale(Vec2::new(WIDTH * 2.0, HEIGHT)), 1.0, "height limits");
        assert!((fit_scale(Vec2::new(720.0, 2000.0)) - 0.5).abs() < 1e-6, "width limits");
        assert_eq!(fit_scale(Vec2::new(100.0, 100.0)), MIN_SCALE);
        assert_eq!(fit_scale(Vec2::new(10_000.0, 10_000.0)), MAX_SCALE);
        // the exact size: the page fills it
        let full = egui::Rect::from_min_size(egui::pos2(22.0, 14.0), BODY);
        assert_eq!(content_rect(full), full);
        // a wider window: centred horizontally
        let wide = egui::Rect::from_min_size(egui::pos2(22.0, 14.0), BODY + Vec2::new(200.0, 0.0));
        let r = content_rect(wide);
        assert_eq!((r.left(), r.width(), r.top()), (122.0, BODY.x, 14.0));
        // a taller one: centred vertically
        let tall = egui::Rect::from_min_size(egui::pos2(22.0, 14.0), BODY + Vec2::new(0.0, 100.0));
        let r = content_rect(tall);
        assert_eq!((r.top(), r.height()), (64.0, BODY.y + 50.0));
    }
}
