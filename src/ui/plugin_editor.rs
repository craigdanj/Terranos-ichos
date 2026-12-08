//! The plugin editor: the same [`App`] as the desktop app inside an Ichos
//! egui editor. The interface scales to fit whatever size the host gives it,
//! and edits made in it are reported to the host for automation and undo.

use super::plugin_host::PluginHost;
use super::{App, HEIGHT, Host, MIN_SCALE, WIDTH, fit_scale, install_theme};
use crate::plugin::Handles;
use ichos::gui::{create_resizable_editor_with_min_size, gui_host};
use ichos::params::Param;


/// Opens at 75% of the design size, a comfortable default on laptop screens.
const OPEN_SCALE: f32 = 0.75;

struct State {
    handles: Handles,
    app: Option<App>,
    gestures: Gestures,
}

/// One step of an edit to report, for the parameter at an index.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Report {
    Begin(usize),
    Set(usize),
    End(usize),
}

/// Turns the App's direct parameter changes into host gestures. A parameter
/// that changes opens a gesture, which stays open while it keeps changing and
/// closes once no mouse button is held, so one drag is one automation touch.
/// Changes made with no button held (presets, keyboard) are a gesture each.
struct Gestures {
    /// Values last reported to the host.
    sent: Vec<f32>,
    open: Vec<bool>,
}

impl Gestures {
    fn new(values: impl Iterator<Item = f32>) -> Self {
        let sent: Vec<f32> = values.collect();
        let open = vec![false; sent.len()];
        Self { sent, open }
    }

    fn update(
        &mut self,
        values: impl Iterator<Item = f32>,
        pointer_down: bool,
        mut report: impl FnMut(Report),
    ) {
        for (i, v) in values.enumerate().take(self.sent.len()) {
            if v != self.sent[i] {
                self.sent[i] = v;
                if !self.open[i] {
                    self.open[i] = true;
                    report(Report::Begin(i));
                }
                report(Report::Set(i));
            }
        }
        if !pointer_down {
            for (i, open) in self.open.iter_mut().enumerate() {
                if std::mem::take(open) {
                    report(Report::End(i));
                }
            }
        }
    }
}

// The App holds egui-thread-only state but is created and used on the editor's
// thread only; `State` is moved there once, before the first frame.
struct SendState(State);
// SAFETY: see above. Nothing in State is touched from two threads.
unsafe impl Send for SendState {}

pub fn create(handles: Handles) -> Box<dyn ichos::Editor> {
    let gestures = Gestures::new(handles.params.all.iter().map(|p| p.get()));
    let size = ((WIDTH * OPEN_SCALE) as u32, (HEIGHT * OPEN_SCALE) as u32);
    // Below the smallest interface scale the design no longer fits.
    let min_size = ((WIDTH * MIN_SCALE) as u32, (HEIGHT * MIN_SCALE) as u32);
    create_resizable_editor_with_min_size(size, min_size, SendState(State { handles, app: None, gestures }), |ui, s| {
        let s = &mut s.0;
        let ctx = ui.ctx().clone();
        let app = s.app.get_or_insert_with(|| {
            install_theme(&ctx);
            let h = &s.handles;
            let name = h.preset_name.lock().map(|n| n.clone()).unwrap_or_default();
            App::new(
                h.params.clone(),
                h.bank(),
                h.shared.clone(),
                Box::new(PluginHost::new(h.clone(), true)) as Box<dyn Host>,
                Some(&name),
                false,
                None,
            )
        });
        // fit the design size into the window
        let native = ctx.viewport_rect().size() * ctx.zoom_factor();
        let z = fit_scale(native);
        if native.x > 0.0 && (z - ctx.zoom_factor()).abs() > 0.002 {
            ctx.set_zoom_factor(z);
        }
        app.show(ui);

        // tell the host about edits so it can record automation and mark
        // the project changed
        let host = gui_host(&ctx);
        let params = &s.handles.params.all;
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        s.gestures
            .update(params.iter().map(|p| p.get()), pointer_down, |r| match r {
                Report::Begin(i) => host.begin_edit(&*params[i]),
                Report::Set(i) => {
                    let p: &dyn Param = &*params[i];
                    host.set_param(p, p.normalized());
                }
                Report::End(i) => host.end_edit(&*params[i]),
            });
        if let Ok(mut n) = s.handles.preset_name.try_lock()
            && n.as_str() != app.preset_name()
        {
            *n = app.preset_name().to_string();
        }
    })
}


#[cfg(test)]
mod tests {
    use super::{Gestures, Report};

    #[test]
    fn a_drag_is_one_gesture() {
        let mut g = Gestures::new([0.0, 0.0].into_iter());
        let mut out = Vec::new();
        for v in [0.1, 0.2, 0.3] {
            g.update([v, 0.0].into_iter(), true, |r| out.push(r));
        }
        g.update([0.3, 0.0].into_iter(), false, |r| out.push(r));
        assert_eq!(
            out,
            [
                Report::Begin(0),
                Report::Set(0),
                Report::Set(0),
                Report::Set(0),
                Report::End(0),
            ]
        );
    }

    #[test]
    fn changes_without_a_button_held_are_one_gesture_each() {
        let mut g = Gestures::new([0.0, 0.0].into_iter());
        let mut out = Vec::new();
        g.update([0.5, 0.7].into_iter(), false, |r| out.push(r));
        assert_eq!(
            out,
            [
                Report::Begin(0),
                Report::Set(0),
                Report::Begin(1),
                Report::Set(1),
                Report::End(0),
                Report::End(1),
            ]
        );
        out.clear();
        g.update([0.5, 0.7].into_iter(), false, |r| out.push(r));
        assert!(out.is_empty());
    }
}
