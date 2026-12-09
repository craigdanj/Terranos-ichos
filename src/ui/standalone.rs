//! The desktop app: an eframe window around [`App`], with audio devices and MIDI.

use super::plugin_host::PluginHost;
use super::settings::{self, Settings};
use super::{install_theme, App, Host};
use crate::dsp::TapConsumer;
use crate::params::Params;
use crate::plugin::Terranos;
use crate::wavetables::Bank;
use ichos::standalone::{SavedState, Session, SessionState};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// How often the sound is saved while the app runs (and always on quit).
const AUTOSAVE_EVERY: Duration = Duration::from_secs(10);

/// Interface sizes offered in Audio & MIDI settings (0 = fit the window).
const SCALES: [(f32, &str); 6] = [(0.0, "Fit window"), (0.75, "75%"), (1.0, "100%"), (1.25, "125%"), (1.5, "150%"), (2.0, "200%")];
/// Steps for ⌘+ / ⌘−.
const STEPS: [f32; 9] = [0.5, 0.625, 0.75, 0.875, 1.0, 1.25, 1.5, 1.75, 2.0];

/// The chosen interface scale, shared by the settings window and the main
/// window: 0.0 means "fit the window".
#[derive(Clone, Default)]
struct Scale(Arc<AtomicU32>);

impl Scale {
    fn get(&self) -> Option<f32> {
        let v = f32::from_bits(self.0.load(Ordering::Relaxed));
        (v > 0.0).then_some(v.clamp(super::MIN_SCALE, super::MAX_SCALE))
    }
    fn set(&self, v: Option<f32>) {
        self.0.store(v.unwrap_or(0.0).to_bits(), Ordering::Relaxed);
    }
}

pub struct Options {
    pub params: Arc<Params>,
    pub bank: Arc<Bank>,
    pub device: Option<usize>,
    pub midi: Option<usize>,
    pub no_audio: bool,
    pub screenshot: Option<String>,
    pub page: Option<String>,
    pub preset: Option<String>,
    pub demo: bool,
    /// Problems loading imported wavetables, shown once at start-up.
    pub notes: Vec<String>,
}

/// The audio session plus the Audio & MIDI settings window.
struct DeviceHost {
    inner: PluginHost,
    session: Session<Terranos>,
    devices: Vec<String>,
    midi_ports: Vec<String>,
    /// The output and MIDI input the user chose, by name. Kept even while that
    /// device is unplugged, so it's used again next time it's there.
    wanted_output: Option<String>,
    wanted_midi: Option<String>,
    status: String,
    scale: Scale,
}

impl DeviceHost {
    /// (Re)starts audio on the wanted output, if it's connected, else the
    /// system default; falls back to preview mode when there's no device.
    fn start(&mut self, live: bool) {
        let name = self.wanted_output.clone().filter(|n| self.devices.contains(n));
        if !live {
            self.session.start_preview();
            self.status = "Preview mode (audio disabled)".into();
            return;
        }
        match self.session.start(name.as_deref()) {
            Ok(()) => {
                if let SessionState::Live { device, sample_rate } = self.session.state() {
                    self.status = format!("{device} · {sample_rate} Hz");
                }
            }
            Err(e) => {
                self.session.start_preview();
                self.status = format!("No audio output ({e}) — preview mode");
            }
        }
    }

    fn connect_midi(&mut self) -> Option<String> {
        let ports: Vec<String> =
            self.wanted_midi.iter().filter(|m| self.midi_ports.contains(m)).cloned().collect();
        let errors = self.session.connect_midi(&ports);
        errors.first().map(|(name, e)| format!("MIDI {name}: {e}"))
    }
}

impl Host for DeviceHost {
    fn note_on(&mut self, note: u8, velocity: u8) {
        self.inner.note_on(note, velocity);
    }
    fn note_off(&mut self, note: u8) {
        self.inner.note_off(note);
    }
    fn pitch_bend(&mut self, value: f32) {
        self.inner.pitch_bend(value);
    }
    fn panic(&mut self) {
        self.inner.panic();
    }
    fn tap(&mut self) -> Option<&mut TapConsumer> {
        self.inner.tap()
    }
    fn sample_rate(&self) -> f64 {
        self.inner.sample_rate()
    }
    fn set_bank(&mut self, bank: Arc<Bank>) {
        self.inner.set_bank(bank);
    }
    fn has_settings(&self) -> bool {
        true
    }
    fn device_names(&self) -> (Option<String>, Option<String>) {
        (self.wanted_output.clone(), self.wanted_midi.clone())
    }
    fn settings_ui(&mut self, ui: &mut egui::Ui) -> Option<String> {
        let mut message = None;
        ui.label(egui::RichText::new(&self.status).weak());
        ui.add_space(6.0);
        let current = self.wanted_output.clone().unwrap_or_else(|| "System default".into());
        let mut pick: Option<Option<String>> = None;
        egui::ComboBox::from_label("Output")
            .selected_text(current)
            .width(260.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(self.wanted_output.is_none(), "System default").clicked() {
                    pick = Some(None);
                }
                for d in &self.devices {
                    if ui.selectable_label(self.wanted_output.as_ref() == Some(d), d).clicked() {
                        pick = Some(Some(d.clone()));
                    }
                }
            });
        if let Some(d) = pick {
            self.wanted_output = d;
            self.start(true);
        }
        let midi_name = self.wanted_midi.clone().unwrap_or_else(|| "None".into());
        let mut mpick: Option<Option<String>> = None;
        egui::ComboBox::from_label("MIDI input")
            .selected_text(midi_name)
            .width(260.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(self.wanted_midi.is_none(), "None").clicked() {
                    mpick = Some(None);
                }
                for d in &self.midi_ports {
                    if ui.selectable_label(self.wanted_midi.as_ref() == Some(d), d).clicked() {
                        mpick = Some(Some(d.clone()));
                    }
                }
            });
        if let Some(m) = mpick {
            self.wanted_midi = m;
            message = Some(self.connect_midi().unwrap_or_else(|| "MIDI input changed".into()));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Restart audio").clicked() {
                self.start(true);
            }
            if ui.button("Refresh devices").clicked() {
                self.devices = Session::<Terranos>::output_devices();
                self.midi_ports = Session::<Terranos>::midi_inputs();
            }
            if ui.button("Panic (all notes off)").clicked() {
                self.inner.panic();
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Interface size");
            let now = self.scale.get();
            for (v, name) in SCALES {
                let want = (v > 0.0).then_some(v);
                let on = match (now, want) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a - b).abs() < 0.01,
                    _ => false,
                };
                if ui.selectable_label(on, name).clicked() {
                    self.scale.set(want);
                }
            }
        })
        .response
        .on_hover_text("Fit window: everything scales as you resize the window. A percentage keeps that size and resizes the window to match. Shortcuts: ⌘+ / ⌘− (Ctrl on Windows and Linux) to step, ⌘0 to fit");
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "Computer keys: A W S E D F T G Y H U J K O L P ;   ·   Z / X = octave",
            )
            .weak(),
        );
        message
    }
}

struct Window {
    app: App,
    screenshot: Option<String>,
    /// Remember settings (off for screenshot runs, so they don't touch yours).
    remember: bool,
    /// Settings as last written.
    saved: Settings,
    /// When the settings started differing from `saved` (seconds).
    dirty_since: Option<f64>,
    /// For saving on exit.
    ctx: Option<egui::Context>,
    /// The whole sound, saved between launches (when remembering).
    session_state: Option<Arc<SavedState>>,
    scale: Scale,
    /// The scale last applied, to notice a new choice.
    applied: Option<Option<f32>>,
    /// A fixed scale whose window size is still to be set (once the new
    /// scale is in effect, since window sizes are given in scaled points).
    resize_to: Option<f32>,
}

pub fn run(o: Options) -> Result<(), Box<dyn std::error::Error>> {
    let remember = o.screenshot.is_none();
    let saved = if remember { Settings::load_from(&settings::path()) } else { Settings::default() };
    let synth = Terranos::new(o.params.clone(), o.bank.clone());
    let handles = synth.handles();
    let shared = handles.shared.clone();
    crate::presets::import_midi_map(&o.params, &shared, &saved.midi_map);
    let devices = Session::<Terranos>::output_devices();
    let midi_ports = Session::<Terranos>::midi_inputs();
    let mut notes = o.notes.clone();
    // command-line choices win; otherwise the saved devices
    let wanted_output = match o.device {
        Some(i) => devices.get(i).cloned(),
        None => saved.output.clone(),
    };
    if o.device.is_none() && saved.output.is_some() && settings::find(&devices, &saved.output).is_none() {
        notes.push(format!("Saved output \"{}\" isn't connected; using the system default", saved.output.as_deref().unwrap_or("")));
    }
    let wanted_midi = match o.midi {
        Some(i) => midi_ports.get(i).cloned(),
        None => saved.midi_input.clone(),
    };
    if o.midi.is_none() && saved.midi_input.is_some() && settings::find(&midi_ports, &saved.midi_input).is_none() {
        notes.push(format!("Saved MIDI input \"{}\" isn't connected", saved.midi_input.as_deref().unwrap_or("")));
    }
    let preset = o.preset.clone().or_else(|| saved.preset.clone());
    let scale = Scale::default();
    scale.set(saved.ui_scale.filter(|_| remember));
    let session = Session::new(synth);
    // the sound as it was when the app last closed, tweaks and all; a preset
    // named on the command line starts from that preset instead
    let session_state = remember.then(|| Arc::new(session.saved_state(settings::session_path())));
    let mut restored = false;
    if let Some(state) = session_state.as_ref().filter(|_| o.preset.is_none()) {
        match state.restore() {
            Ok(r) => restored = r,
            Err(e) => notes.push(format!("Couldn't restore the last session: {e}")),
        }
    }
    let autosave = session_state.as_ref().map(|s| s.autosave(AUTOSAVE_EVERY));
    let mut host = DeviceHost {
        inner: PluginHost::new(handles, false),
        session,
        devices,
        midi_ports,
        wanted_output,
        wanted_midi,
        status: String::new(),
        scale: scale.clone(),
    };
    host.start(!o.no_audio);
    if let Some(e) = host.connect_midi() {
        notes.push(e);
    }
    // restored: the preset is only selected (for its name), not applied over the sound
    let mut app = App::new(o.params, o.bank, shared, Box::new(host), preset.as_deref(), !restored, o.page.as_deref());
    app.message = notes.join("; ");
    app.demo = o.demo;
    let min = [super::WIDTH * super::MIN_SCALE, super::HEIGHT * super::MIN_SCALE];
    let size = saved.window.filter(|_| remember).map(|[w, h]| [w.max(min[0]), h.max(min[1])]).unwrap_or([super::WIDTH, super::HEIGHT]);
    let win = Window { app, screenshot: o.screenshot, remember, saved, dirty_since: None, ctx: None, session_state, scale, applied: None, resize_to: None };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size(min)
            .with_resizable(true)
            .with_title("Terranos")
            .with_icon(std::sync::Arc::new(app_icon(256)))
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Terranos",
        options,
        Box::new(|cc| {
            install_theme(&cc.egui_ctx);
            // Terranos handles ⌘+ / ⌘− / ⌘0 itself (see Window::scale_ui)
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            Ok(Box::new(win))
        }),
    )?;
    if let Some(autosave) = autosave {
        autosave.finish()?;
    }
    Ok(())
}

impl Window {
    /// The settings as they are right now.
    fn current(&self, ctx: &egui::Context) -> Settings {
        let (output, midi_input) = self.app.host.device_names();
        // the window's size in screen points (egui's own points shrink and grow with the interface scale)
        let size = ctx.viewport_rect().size() * ctx.zoom_factor();
        let window = (size.x > 0.0).then(|| [size.x.round(), size.y.round()]).or(self.saved.window);
        Settings {
            output,
            midi_input,
            preset: Some(self.app.preset_name().to_string()).filter(|p| !p.is_empty()),
            window,
            midi_map: crate::presets::export_midi_map(&self.app.params, &self.app.shared),
            ui_scale: self.scale.get(),
        }
    }

    /// Save once changes have been stable for a second (or right away with `now`).
    fn remember(&mut self, ctx: &egui::Context, now: bool) {
        if !self.remember {
            return;
        }
        let cur = self.current(ctx);
        if cur == self.saved {
            self.dirty_since = None;
            return;
        }
        let t = ctx.input(|i| i.time);
        let since = *self.dirty_since.get_or_insert(t);
        if now || t - since > 1.0 {
            match cur.save_to(&settings::path()) {
                Ok(()) => self.saved = cur,
                Err(e) => self.app.message = format!("Couldn't save settings: {e}"),
            }
            self.dirty_since = None;
        }
    }
}

impl Window {
    /// Size the interface: fit the window, or keep a fixed scale and size
    /// the window to it.
    fn scale_ui(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        // ⌘+ / ⌘− step through fixed sizes, ⌘0 goes back to fitting the window
        let (bigger, smaller, fit) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Equals)) || i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Plus)),
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Minus)),
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0)),
            )
        });
        let zoom = ctx.zoom_factor();
        if fit {
            self.scale.set(None);
        } else if bigger || smaller {
            let cur = self.scale.get().unwrap_or(zoom);
            let next = if bigger { STEPS.iter().copied().find(|s| *s > cur + 0.01).unwrap_or(STEPS[STEPS.len() - 1]) } else { STEPS.iter().rev().copied().find(|s| *s < cur - 0.01).unwrap_or(STEPS[0]) };
            self.scale.set(Some(next));
        }
        let want = self.scale.get();
        let native = ctx.viewport_rect().size() * zoom;
        if self.applied != Some(want) {
            // a new fixed size: resize the window to fit it exactly
            if let Some(s) = want {
                self.resize_to = Some(s);
                self.app.message = format!("Interface size {:.0}%", s * 100.0);
            } else if self.applied.is_some() {
                self.app.message = "Interface fits the window".into();
            }
            self.applied = Some(want);
        }
        let z = want.unwrap_or_else(|| super::fit_scale(native));
        if native.x > 0.0 && (z - zoom).abs() > 0.002 {
            ctx.set_zoom_factor(z);
        } else if let Some(s) = self.resize_to.take() {
            // the scale is now `s`, so WIDTH × HEIGHT points are exactly the layout
            if (s - zoom).abs() <= 0.002 {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(super::WIDTH, super::HEIGHT)));
            }
        }
    }
}

impl eframe::App for Window {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(ctx) = self.ctx.clone() {
            self.remember(&ctx, true);
        }
        // here too, in case the event loop never returns to `run`
        if let Some(Err(e)) = self.session_state.as_ref().map(|s| s.save()) {
            eprintln!("terranos: couldn't save the session: {e}");
        }
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.scale_ui(&ctx);
        self.app.show(root);
        self.remember(&ctx, false);
        self.ctx = Some(ctx);
        if let Some(path) = &self.screenshot {
            if self.app.frame == 45 {
                let path = path.clone();
                root.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Screenshot(
                        egui::ScreenshotCallback::new(move |img| {
                            let [w, h] = img.resolution();
                            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                            for px in img.pixels() {
                                out.extend_from_slice(&[px.r(), px.g(), px.b()]);
                            }
                            let _ = std::fs::write(&path, out);
                            std::process::exit(0);
                        }),
                    ));
            }
        }
    }
}

/// The app icon (docs/logo/terranos-icon.svg), drawn here at `n`×`n` so it
/// needs no image decoder: a dark rounded square holding a blue ring around
/// one wave cycle.
pub fn app_icon(n: u32) -> egui::IconData {
    let k = 512.0 / n as f32; // icon units per pixel
    let cov = |d: f32| (0.5 - d / k).clamp(0.0, 1.0);
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let hex = |c: u32| [(c >> 16) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32];
    // one sine cycle across the ring, as points
    let wave: Vec<(f32, f32)> = (0..=160)
        .map(|i| {
            let t = i as f32 / 160.0;
            (-105.0 + 210.0 * t, -73.0 * (t * std::f32::consts::TAU).sin())
        })
        .collect();
    let mut rgba = Vec::with_capacity((n * n * 4) as usize);
    for py in 0..n {
        for px in 0..n {
            let (x, y) = ((px as f32 + 0.5) * k, (py as f32 + 0.5) * k);
            // rounded square, 16..496 with corner radius 108
            let (qx, qy) = ((x - 256.0).abs() - 240.0 + 108.0, (y - 256.0).abs() - 240.0 + 108.0);
            let sq = (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)) - 108.0;
            let a = cov(sq);
            let mut c = lerp(hex(0x34363D), hex(0x1C1D21), (y - 16.0) / 480.0);
            let over = |c: &mut [f32; 3], col: [f32; 3], al: f32| *c = lerp(*c, col, al);
            over(&mut c, [255.0; 3], 0.08 * cov((sq + 1.0).abs() - 1.0)); // rim
            let (cx, cy) = (x - 256.0, y - 256.0);
            let ring = (cx.hypot(cy) - 150.0).abs() - 15.0;
            over(&mut c, hex(0x6E96FF), 0.35 * (-(ring.max(0.0) / 16.0).powi(2)).exp() * (1.0 - cov(ring))); // glow
            over(&mut c, lerp(hex(0x9DB8FF), hex(0x5A7BF0), (cx + cy + 212.0) / 424.0), cov(ring));
            let w = wave.iter().map(|&(wx, wy)| (cx - wx).hypot(cy - wy)).fold(f32::MAX, f32::min) - 10.0;
            over(&mut c, hex(0xE9ECF3), cov(w));
            rgba.extend_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, (a * 255.0) as u8]);
        }
    }
    egui::IconData { rgba, width: n, height: n }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance() -> (Session<Terranos>, Arc<Params>, Arc<crate::dsp::shared::Shared>) {
        let bank = Arc::new(crate::wavetables::factory_bank().unwrap());
        let params = Arc::new(Params::new(bank.tables.len()).unwrap());
        let synth = Terranos::new(params.clone(), bank);
        let shared = synth.handles().shared.clone();
        (Session::new(synth), params, shared)
    }

    #[test]
    fn the_whole_sound_comes_back_next_launch() {
        let dir = std::env::temp_dir().join(format!("terranos-session-{}", std::process::id()));
        let path = dir.join("session.ichosstate");
        // first launch: tweak a knob past any preset, learn a controller
        let (session, params, shared) = instance();
        let cutoff = params.by_id("f1.cutoff").unwrap();
        cutoff.set(1234.0).unwrap();
        let cutoff_index = params.all.iter().position(|p| p.info().id == "f1.cutoff").unwrap();
        shared.set_cc(21, cutoff_index, true);
        let state = session.saved_state(&path);
        assert!(state.save().unwrap());
        drop(session);

        // next launch: a fresh instance at the defaults until restored
        let (session, params, shared) = instance();
        assert_ne!(params.by_id("f1.cutoff").unwrap().get(), 1234.0);
        assert!(session.saved_state(&path).restore().unwrap());
        assert!((params.by_id("f1.cutoff").unwrap().get() - 1234.0).abs() < 0.5);
        assert_eq!(shared.cc_for_param(cutoff_index), Some(21));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_first_launch_has_nothing_to_restore() {
        let (session, _, _) = instance();
        let state = session.saved_state(std::env::temp_dir().join("terranos-no-such-dir/session.ichosstate"));
        assert!(!state.restore().unwrap());
    }
}
