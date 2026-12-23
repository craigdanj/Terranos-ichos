//! The desktop app: the interface in its own window, playing through an
//! Ichos [`Session`] with a choice of audio output and MIDI input.

use super::plugin_host::PluginHost;
use super::settings::{self, Settings};
use super::{App, DeviceAction, Devices, Host, Shell, ShellCell};
use crate::dsp::TapConsumer;
use crate::params::Params;
use crate::plugin::Terranos;
use crate::wavetables::Bank;
use ichos::standalone::{Session, SessionState};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often the sound is saved while the app runs (and always on quit).
const AUTOSAVE_EVERY: Duration = Duration::from_secs(10);

pub struct Options {
    pub params: Arc<Params>,
    pub bank: Arc<Bank>,
    pub device: Option<usize>,
    pub midi: Option<usize>,
    pub no_audio: bool,
    /// Draw the interface to this PNG and quit.
    pub screenshot: Option<String>,
    pub page: Option<String>,
    pub preset: Option<String>,
    pub demo: bool,
    /// Problems loading imported wavetables, shown once at start-up.
    pub notes: Vec<String>,
}

/// The audio session, behind the settings window.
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
}

impl DeviceHost {
    /// (Re)starts audio on the wanted output, if it's connected, else the
    /// system default; falls back to preview mode when there's no device.
    fn start(&mut self, live: bool) {
        let name = self
            .wanted_output
            .clone()
            .filter(|n| self.devices.contains(n));
        if !live {
            self.session.start_preview();
            self.status = "Preview mode (audio disabled)".into();
            return;
        }
        match self.session.start(name.as_deref()) {
            Ok(()) => {
                if let SessionState::Live {
                    device,
                    sample_rate,
                } = self.session.state()
                {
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
        let ports: Vec<String> = self
            .wanted_midi
            .iter()
            .filter(|m| self.midi_ports.contains(m))
            .cloned()
            .collect();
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
    fn devices(&self) -> Option<Devices> {
        Some(Devices {
            status: self.status.clone(),
            outputs: self.devices.clone(),
            midi_inputs: self.midi_ports.clone(),
            output: self.wanted_output.clone(),
            midi_input: self.wanted_midi.clone(),
        })
    }
    fn device_action(&mut self, action: DeviceAction) -> Option<String> {
        match action {
            DeviceAction::Output(o) => {
                self.wanted_output = o;
                self.start(true);
                Some(self.status.clone())
            }
            DeviceAction::MidiInput(m) => {
                self.wanted_midi = m;
                Some(
                    self.connect_midi()
                        .unwrap_or_else(|| "MIDI input changed".into()),
                )
            }
            DeviceAction::RestartAudio => {
                self.start(true);
                Some(self.status.clone())
            }
            DeviceAction::RefreshDevices => {
                self.devices = Session::<Terranos>::output_devices();
                self.midi_ports = Session::<Terranos>::midi_inputs();
                None
            }
            DeviceAction::Panic => {
                self.inner.panic();
                Some("All notes off".into())
            }
        }
    }
}

/// Saves the app's settings once they've stopped changing for a second.
struct Remember {
    saved: Settings,
    dirty_since: Option<Instant>,
}

impl Remember {
    /// The settings as they are right now.
    fn current(&self, app: &App) -> Settings {
        let (output, midi_input) = app.host.device_names();
        Settings {
            output,
            midi_input,
            preset: Some(app.preset_name().to_string()).filter(|p| !p.is_empty()),
            window: self.saved.window,
            midi_map: crate::presets::export_midi_map(&app.params, &app.shared),
            ui_scale: self.saved.ui_scale,
            // the theme, once one has been picked
            theme: (self.saved.theme.is_some() || app.colour_theme != self.saved.colour_theme())
                .then(|| app.colour_theme.key().to_string()),
        }
    }

    /// Save once changes have been stable for a second (or right away with `now`).
    fn tick(&mut self, app: &mut App, now: bool) {
        let cur = self.current(app);
        if cur == self.saved {
            self.dirty_since = None;
            return;
        }
        let since = *self.dirty_since.get_or_insert_with(Instant::now);
        if now || since.elapsed() > Duration::from_secs(1) {
            match cur.save_to(&settings::path()) {
                Ok(()) => self.saved = cur,
                Err(e) => app.message = format!("Couldn't save settings: {e}"),
            }
            self.dirty_since = None;
        }
    }
}

pub fn run(o: Options) -> Result<(), Box<dyn std::error::Error>> {
    let remember = o.screenshot.is_none();
    let saved = if remember {
        Settings::load_from(&settings::path())
    } else {
        Settings::default()
    };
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
    if o.device.is_none()
        && saved.output.is_some()
        && settings::find(&devices, &saved.output).is_none()
    {
        notes.push(format!(
            "Saved output \"{}\" isn't connected; using the system default",
            saved.output.as_deref().unwrap_or("")
        ));
    }
    let wanted_midi = match o.midi {
        Some(i) => midi_ports.get(i).cloned(),
        None => saved.midi_input.clone(),
    };
    if o.midi.is_none()
        && saved.midi_input.is_some()
        && settings::find(&midi_ports, &saved.midi_input).is_none()
    {
        notes.push(format!(
            "Saved MIDI input \"{}\" isn't connected",
            saved.midi_input.as_deref().unwrap_or("")
        ));
    }
    let preset = o.preset.clone().or_else(|| saved.preset.clone());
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
    };
    host.start(!o.no_audio);
    if let Some(e) = host.connect_midi() {
        notes.push(e);
    }
    // restored: the preset is only selected (for its name), not applied over the sound
    let mut app = App::new(
        o.params,
        o.bank,
        shared,
        Box::new(host),
        preset.as_deref(),
        !restored,
        o.page.as_deref(),
    );
    app.message = notes.join("; ");
    app.demo = o.demo;
    app.colour_theme = saved.colour_theme();

    if let Some(path) = &o.screenshot {
        return screenshot(app, path);
    }

    let open = saved.window.map(|[w, h]| (w as u32, h as u32));
    let mut keep = remember.then_some(Remember {
        saved,
        dirty_since: None,
    });
    let after: super::AfterFrame = Box::new(move |app, _host, _pointer_down| {
        if let Some(keep) = keep.as_mut() {
            keep.tick(app, false);
        }
    });
    let cell = ShellCell::new(app, Some(after));
    let mut editor = super::editor(cell.clone(), open);
    let result = editor.run_window("Terranos", Arc::new(ichos::DirectHost));
    // the window has closed: save what's changed since the last save
    if remember {
        cell.with(|shell| {
            let mut last = Remember {
                saved: Settings::load_from(&settings::path()),
                dirty_since: None,
            };
            last.tick(&mut shell.app, true);
        });
    }
    drop(editor);
    if let Some(Err(e)) = session_state.as_ref().map(|s| s.save()) {
        eprintln!("terranos: couldn't save the session: {e}");
    }
    if let Some(autosave) = autosave {
        autosave.finish()?;
    }
    result.map_err(|e| e.0.into())
}

/// Plays for a moment (so the scopes and meters have something to show,
/// with `--demo`), then draws the interface to a PNG.
fn screenshot(app: App, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut shell = Shell {
        app,
        after_frame: None,
    };
    for _ in 0..45 {
        shell.app.begin_frame(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(16));
    }
    let mut panel = super::vello::Panel::default();
    let theme = shell.app.colour_theme.theme();
    let shot =
        ichos::vello::offscreen::render(super::vello::SIZE, 2.0, theme, |ui| {
            panel.show(ui, &mut shell.app)
        })
        .ok_or("no GPU to draw the screenshot with")?;
    shot.save_png(std::path::Path::new(path))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance() -> (
        Session<Terranos>,
        Arc<Params>,
        Arc<crate::dsp::shared::Shared>,
    ) {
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
        let cutoff_index = params
            .all
            .iter()
            .position(|p| p.info().id == "f1.cutoff")
            .unwrap();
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
        let state = session
            .saved_state(std::env::temp_dir().join("terranos-no-such-dir/session.ichosstate"));
        assert!(!state.restore().unwrap());
    }
}
