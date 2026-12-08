//! The plugin editor: the same [`App`] as the desktop app inside an Ichos
//! egui editor. The interface scales to fit whatever size the host gives it,
//! and edits made in it are reported to the host for automation and undo.

use super::plugin_host::PluginHost;
use super::{App, HEIGHT, Host, WIDTH, fit_scale, install_theme};
use crate::plugin::Handles;
use ichos::gui::{create_resizable_editor, gui_host};
use ichos::params::Param;


/// Opens at 75% of the design size, a comfortable default on laptop screens.
const OPEN_SCALE: f32 = 0.75;

struct State {
    handles: Handles,
    app: Option<App>,
    /// Values last reported to the host.
    sent: Vec<f32>,
}

// The App holds egui-thread-only state but is created and used on the editor's
// thread only; `State` is moved there once, before the first frame.
struct SendState(State);
// SAFETY: see above. Nothing in State is touched from two threads.
unsafe impl Send for SendState {}

pub fn create(handles: Handles) -> Box<dyn ichos::Editor> {
    let sent = handles.params.all.iter().map(|p| p.get()).collect();
    let size = ((WIDTH * OPEN_SCALE) as u32, (HEIGHT * OPEN_SCALE) as u32);
    create_resizable_editor(size, SendState(State { handles, app: None, sent }), |ui, s| {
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
        for (last, p) in s.sent.iter_mut().zip(&s.handles.params.all) {
            let v = p.get();
            if v != *last {
                *last = v;
                let p: &dyn Param = &**p;
                host.begin_edit(p);
                host.set_param(p, p.normalized());
                host.end_edit(p);
            }
        }
        if let Ok(mut n) = s.handles.preset_name.try_lock()
            && n.as_str() != app.preset_name()
        {
            *n = app.preset_name().to_string();
        }
    })
}

