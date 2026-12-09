//! The SYNTH, MOD and FX pages.

use super::controls::{
    analog_view, div_knob, envelope, knob, power, segmented, source_chip, step_bars, step_toggles, switch,
};
use super::{col, App};
use crate::params::*;
use crug::prelude::*;

use egui::{self, Color32, Ui, Vec2};

const ROW_GAP: f32 = 12.0;


/// A row of knobs whose labels share a baseline.
fn knob_row(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(w, height),
        egui::Layout::left_to_right(egui::Align::Max),
        |ui| {
            ui.set_max_height(height);
            add(ui);
        },
    );
}

/// LFO frequency in Hz (free rate or tempo-synced division).
fn lfo_hz(lp: &LfoParams, bpm: f32) -> f32 {
    if lp.sync.get() > 0.5 {
        1.0 / div_seconds(idx(&lp.div), bpm)
    } else {
        lp.rate.get()
    }
}

/// The LFO's RATE knob, or its division when synced.
fn lfo_rate(
    ui: &mut Ui,
    lp: &LfoParams,
    d: f32,
    params: &Params,
    shared: &crate::dsp::shared::Shared,
) {
    if lp.sync.get() > 0.5 {
        div_knob(&lp.div, "RATE", d, col::MOD).show(ui, params, shared);
    } else {
        knob(&lp.rate, "RATE", d, col::MOD)
            .log()
            .show(ui, params, shared);
    }
}

/// MSEG controls: mode, time (or synced length) and the shape presets menu.
fn mseg_controls(ui: &mut Ui, m: &MsegParams, d: f32, params: &Params, shared: &crate::dsp::shared::Shared) {
    if m.sync.get() > 0.5 {
        div_knob(&m.div, "TIME", d, col::MOD).show(ui, params, shared);
    } else {
        knob(&m.time, "TIME", d, col::MOD)
            .log()
            .fmt(|v| if v < 1.0 { format!("{:.0} ms", v * 1000.0) } else { format!("{v:.2} s") })
            .show(ui, params, shared);
    }
}

fn mseg_options(ui: &mut Ui, m: &MsegParams) {
    ui.horizontal(|ui| {
        segmented(ui, &m.mode, &MSEG_MODES, col::MOD, 50.0)
            .on_hover_text("ENV: play once per note and hold the last point · LOOP: repeat like an LFO");
        switch(ui, &m.sync, col::MOD).on_hover_text("Lock the length to the tempo");
        crug::caption(ui, "SYNC");
        ui.menu_button("SHAPES", |ui| {
            for (name, shape) in crate::mseg::presets() {
                if ui.button(name).clicked() {
                    shape.store(m);
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text("Start from a ready-made shape");
    });
}

/// Playhead of MSEG `i` for the last-played voice, when a note is sounding.
fn mseg_playhead(shared: &crate::dsp::shared::Shared, i: usize) -> Option<f32> {
    shared.is_live().then(|| shared.mseg_pos(i))
}

/// The large MSEG module on the MOD page.
fn mseg_module(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let tab_cell = std::cell::Cell::new(app.mseg_tab.min(1));
    Module::new("MSEG")
        .header(|ui| {
            let mut t = tab_cell.get();
            source_chip(ui, SRC_MSEG + t, col::MOD);
            ui.add(Segmented::new(&mut t, &["MSEG 1", "MSEG 2"]).accent(col::MOD).segment_width(64.0).height(24.0));
            tab_cell.set(t);
        })
        .show(ui, |ui| {
        let tab = tab_cell.get();
        mseg_options(ui, &params.mseg[tab]);
        let m = &params.mseg[tab];
        ui.horizontal_top(|ui| {
            super::mseg_editor::mseg_editor(ui, m, Vec2::new(740.0, 92.0), col::MOD, mseg_playhead(&shared, tab));
            ui.vertical(|ui| {
                mseg_controls(ui, m, 46.0, &params, &shared);
            });
        });
    });
    app.mseg_tab = tab_cell.get();
}

// ===========================================================================
// SYNTH
// ===========================================================================

pub fn synth_page(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing = Vec2::new(12.0, ROW_GAP);
    ui.horizontal_top(|ui| {
        engine_module(app, ui, 0);
        engine_module(app, ui, 1);
        filter_module(app, ui);
    });
    ui.horizontal_top(|ui| {
        amp_module(app, ui);
        modulators_module(app, ui);
        macros_module(app, ui);
        voice_module(app, ui);
    });
    keys_module(app, ui);
}

fn engine_module(app: &mut App, ui: &mut Ui, e: usize) {
    let accent = if e == 0 { col::E1 } else { col::E2 };
    let (params, shared, bank) = (app.params.clone(), app.shared.clone(), app.bank.clone());
    let ep = &params.eng[e];
    let kind = idx(&ep.kind).min(3);
    let pick_sample = std::cell::Cell::new(false);
    let remove_sample: std::cell::Cell<Option<usize>> = std::cell::Cell::new(None);
    let import = std::cell::Cell::new(false);
    let edit: std::cell::Cell<Option<(Option<usize>, bool)>> = std::cell::Cell::new(None);
    let mut remove = None;
    let r = Module::new(if e == 0 { "ENGINE 1" } else { "ENGINE 2" })
        .id_salt(("engine", e))
        .header(|ui| {
            power(ui, &ep.on, accent);
            segmented(ui, &ep.kind, &ENGINE_TYPES, accent, 50.0).on_hover_text("WAVE: wavetable · ANALOG: virtual-analog shapes · FM: wavetable carrier, sine modulator · SAMPLE: sampler and granular");
            if kind == ENG_SAMPLE && ui.add(IconButton::new(Icon::Download).ghost().diameter(26.0).tooltip("Load a sample (.wav)… — or drop a file on this engine")).clicked() {
                pick_sample.set(true);
            }
            if matches!(kind, ENG_WAVE | ENG_FM) && ui.add(IconButton::new(Icon::Download).ghost().diameter(26.0).tooltip("Import wavetable (.wav)… — or drop a file on this engine")).clicked() {
                import.set(true);
            }
            if matches!(kind, ENG_WAVE | ENG_FM) && ui.add(PillButton::new("EDIT").accent(accent)).on_hover_text("Open the wavetable editor with this table (right-click the table name for more)").clicked() {
                edit.set(Some((Some(idx(&ep.table)), false)));
            }
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
            if kind == ENG_SAMPLE {
                sample_body(ui, e, accent, &params, &shared, &bank, &pick_sample, &remove_sample);
                return;
            }
            let on = ep.on.get() > 0.5;
            let live = shared.is_live() && on;
            ui.horizontal_top(|ui| {
                let t = idx(&ep.table).min(bank.tables.len() - 1);
                if kind == ENG_ANALOG {
                    let lp = if live { Some(shared.live_pos(e)) } else { None };
                    let pw = 0.5 - ep.warp.get() * 0.45;
                    analog_view(ui, Vec2::new(428.0, 152.0), ep.pos.get(), pw, lp, if on { accent } else { Color32::from_gray(110) });
                    return;
                }
                let mut pos = ep.pos.get();
                let mut view = WavetableView::new(&bank.tables[t].display, &mut pos).size(Vec2::new(246.0, 152.0)).accent(if on { accent } else { Color32::from_gray(110) }).label(&bank.tables[t].name);
                if live {
                    view = view.live(shared.live_pos(e));
                }
                let r = ui.add(view);
                if r.changed() {
                    let _ = ep.pos.set(pos);
                }
                super::controls::mod_menu(&r, &params, D_POS[e], "Position");
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let mut ti = t;
                    let names: Vec<&str> = app.table_names.iter().map(|s| s.as_str()).collect();
                    let sel = ui.add(Selector::new(&mut ti, &names).caption(if bank.tables[t].user { "TABLE · IMPORTED" } else { "TABLE" }).tint(accent).size(Vec2::new(172.0, 74.0)));
                    if sel.changed() {
                        let _ = ep.table.set(ti as f32);
                    }
                    sel.context_menu(|ui| {
                        if ui.button("Import wavetable…").clicked() {
                            import.set(true);
                            ui.close();
                        }
                        if ui.button(format!("Edit a copy of \"{}\"…", bank.tables[t].name)).clicked() {
                            edit.set(Some((Some(t), false)));
                            ui.close();
                        }
                        if ui.button("New wavetable…").clicked() {
                            edit.set(Some((None, false)));
                            ui.close();
                        }
                        if ui.button("Wavetable from audio…").clicked() {
                            edit.set(Some((None, true)));
                            ui.close();
                        }
                        if bank.tables[t].user && ui.button(format!("Remove \"{}\"", bank.tables[t].name)).clicked() {
                            remove = Some(t);
                            ui.close();
                        }
                    });
                    if kind == ENG_FM {
                        let mut ri = idx(&ep.ratio).min(FM_RATIO_NAMES.len() - 1);
                        if ui.add(Selector::new(&mut ri, &FM_RATIO_NAMES).caption("FM RATIO").tint(accent).size(Vec2::new(172.0, 70.0))).on_hover_text("Modulator frequency as a multiple of the note").changed() {
                            let _ = ep.ratio.set(ri as f32);
                        }
                    } else {
                        crug::caption(ui, "WARP MODE");
                        segmented(ui, &ep.warp_mode, &WARP_MODES, accent, 42.0);
                    }
                });
            });
            let (pos_l, warp_l) = match kind {
                ENG_ANALOG => ("SHAPE", "PWM"),
                ENG_FM => ("POSITION", "FM AMT"),
                _ => ("POSITION", "WARP"),
            };
            knob_row(ui, 100.0, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                knob(&ep.pos, pos_l, 58.0, accent).dest(D_POS[e]).show(ui, &params, &shared);
                knob(&ep.warp, warp_l, 44.0, accent).dest(D_WARP[e]).show(ui, &params, &shared);
                knob(&ep.coarse, "COARSE", 44.0, accent).bipolar().step(1.0).dest(D_PITCH[e]).show(ui, &params, &shared);
                knob(&ep.fine, "FINE", 44.0, accent).bipolar().show(ui, &params, &shared);
                knob(&ep.level, "LEVEL", 44.0, accent).dest(D_LEVEL[e]).show(ui, &params, &shared);
                knob(&ep.pan, "PAN", 44.0, accent).bipolar().show(ui, &params, &shared);
            });
            knob_row(ui, 74.0, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                knob(&ep.unison, "UNISON", 36.0, accent).step(1.0).ticks(7).fmt(|v| format!("{} voice{}", v as u32, if v as u32 == 1 { "" } else { "s" })).show(ui, &params, &shared);
                knob(&ep.detune, "DETUNE", 36.0, accent).dest(D_DETUNE).show(ui, &params, &shared);
                knob(&ep.spread, "SPREAD", 36.0, accent).show(ui, &params, &shared);
                if e == 1 {
                    ui.add_space(8.0);
                    knob(&params.noise, "NOISE", 36.0, Color32::from_gray(200)).show(ui, &params, &shared);
                }
            });
        });
    app.engine_rects[e] = r.response.rect;
    if import.get() {
        app.pick_wavetables(e);
    }
    if pick_sample.get() {
        app.pick_samples(e);
    }
    if let Some(i) = remove_sample.get() {
        app.remove_sample(i);
    }
    if let Some((from, audio)) = edit.get() {
        app.open_wt_editor(e, from, audio);
    }
    if let Some(t) = remove {
        app.remove_wavetable(t);
    }
}

/// Waveform overview of a sample with the play position (and, for
/// granular, the spray range and grain size) marked.
fn sample_view(ui: &mut Ui, smp: &crate::samples::Sample, pos: &mut f32, live: Option<f32>, granular: Option<(f32, f32)>, accent: Color32) -> egui::Response {
    let theme = crug::theme(ui.ctx());
    let pal = &theme.palette;
    let (rect, r) = ui.allocate_exact_size(Vec2::new(246.0, 152.0), egui::Sense::click_and_drag());
    let inner = rect.shrink2(Vec2::new(10.0, 22.0));
    let mut r = r;
    if r.dragged() || r.clicked() {
        if let Some(p) = r.interact_pointer_pos() {
            *pos = ((p.x - inner.left()) / inner.width()).clamp(0.0, 1.0);
            r.mark_changed();
        }
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10.0, pal.screen);
    crug::paint::inner_shadow(&p, rect, 10.0, 0.6);
    let x_of = |t: f32| inner.left() + t * inner.width();
    if let Some((spray, size_frac)) = granular {
        // where grains can start: position ± spray/2 (wrapping)
        let a = *pos - spray * 0.5;
        let b = *pos + spray * 0.5 + size_frac;
        for (lo, hi) in [(a, b), (a + 1.0, b + 1.0), (a - 1.0, b - 1.0)] {
            let (lo, hi) = (lo.max(0.0), hi.min(1.0));
            if hi > lo {
                p.rect_filled(egui::Rect::from_x_y_ranges(x_of(lo)..=x_of(hi), inner.y_range()), 2.0, crug::paint::alpha(accent, 0.14));
            }
        }
    }
    let n = smp.display.len().max(1);
    let bw = inner.width() / n as f32;
    for (i, v) in smp.display.iter().enumerate() {
        let x = inner.left() + (i as f32 + 0.5) * bw;
        let h = v.min(1.0) * inner.height() * 0.42;
        let c = if (i as f32 / n as f32) >= *pos || granular.is_some() { crug::paint::alpha(accent, 0.7) } else { crug::paint::alpha(accent, 0.3) };
        p.line_segment([egui::pos2(x, inner.center().y - h), egui::pos2(x, inner.center().y + h)], egui::Stroke::new((bw - 0.6).max(0.6), c));
    }
    p.line_segment([egui::pos2(x_of(*pos), inner.top() - 4.0), egui::pos2(x_of(*pos), inner.bottom() + 4.0)], egui::Stroke::new(2.0, Color32::WHITE));
    if let Some(l) = live {
        p.line_segment([egui::pos2(x_of(l), inner.top()), egui::pos2(x_of(l), inner.bottom())], egui::Stroke::new(1.0, crug::paint::alpha(Color32::WHITE, 0.5)));
    }
    p.text(rect.left_top() + Vec2::new(10.0, 8.0), egui::Align2::LEFT_TOP, &smp.name, egui::FontId::proportional(11.0), pal.text);
    p.text(rect.right_bottom() - Vec2::new(10.0, 6.0), egui::Align2::RIGHT_BOTTOM, format!("{:.2} s · POS {:.0}%", smp.seconds(), *pos * 100.0), egui::FontId::proportional(10.0), pal.text_dim);
    r
}

/// Body of an engine in SAMPLE mode.
#[allow(clippy::too_many_arguments)]
fn sample_body(ui: &mut Ui, e: usize, accent: Color32, params: &Params, shared: &crate::dsp::shared::Shared, bank: &crate::wavetables::Bank, pick: &std::cell::Cell<bool>, remove: &std::cell::Cell<Option<usize>>) {
    let ep = &params.eng[e];
    let on = ep.on.get() > 0.5;
    let granular = idx(&ep.smp_mode) == 1;
    let tint = if on { accent } else { Color32::from_gray(110) };
    if bank.samples.is_empty() {
        ui.label("No samples");
        return;
    }
    let si = idx(&ep.sample).min(bank.samples.len() - 1);
    let smp = &bank.samples[si];
    ui.horizontal_top(|ui| {
        let mut pos = ep.pos.get();
        let live = (shared.is_live() && on).then(|| shared.live_pos(e));
        let size = 0.01 * 50f32.powf(ep.warp.get());
        let g = granular.then(|| (ep.spray.get(), size / smp.seconds().max(0.01)));
        let r = sample_view(ui, smp, &mut pos, live, g, tint);
        if r.changed() {
            let _ = ep.pos.set(pos);
        }
        super::controls::mod_menu(&r, params, D_POS[e], "Position");
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let names = bank.sample_names();
            let names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
            let mut i = si;
            let sel = ui.add(Selector::new(&mut i, &names).caption(if smp.user { "SAMPLE · YOURS" } else { "SAMPLE" }).tint(accent).size(Vec2::new(172.0, 74.0)));
            if sel.changed() {
                let _ = ep.sample.set(i as f32);
                let _ = ep.root.set(bank.samples[i].root);
            }
            sel.context_menu(|ui| {
                if ui.button("Load sample…").clicked() {
                    pick.set(true);
                    ui.close();
                }
                if smp.user && ui.button(format!("Remove \"{}\"", smp.name)).clicked() {
                    remove.set(Some(si));
                    ui.close();
                }
            });
            crug::caption(ui, "MODE");
            segmented(ui, &ep.smp_mode, &SAMPLE_MODES, accent, 84.0).on_hover_text("SAMPLER: plays the recording from POSITION · GRANULAR: a cloud of short grains you can freeze, stretch and scatter");
        });
    });
    let shared_ref = shared;
    knob_row(ui, 100.0, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        knob(&ep.pos, if granular { "POSITION" } else { "START" }, 58.0, accent).dest(D_POS[e]).show(ui, params, shared_ref);
        if granular {
            knob(&ep.warp, "SIZE", 44.0, accent).dest(D_WARP[e]).fmt(|v| format!("{:.0} ms", 10.0 * 50f32.powf(v))).show(ui, params, shared_ref);
        }
        knob(&ep.coarse, "COARSE", 44.0, accent).bipolar().step(1.0).dest(D_PITCH[e]).show(ui, params, shared_ref);
        knob(&ep.fine, "FINE", 44.0, accent).bipolar().show(ui, params, shared_ref);
        knob(&ep.level, "LEVEL", 44.0, accent).dest(D_LEVEL[e]).show(ui, params, shared_ref);
        knob(&ep.pan, "PAN", 44.0, accent).bipolar().show(ui, params, shared_ref);
    });
    knob_row(ui, 74.0, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if granular {
            knob(&ep.density, "DENSITY", 36.0, accent).log().fmt(|v| format!("{v:.0} /s")).show(ui, params, shared_ref);
            knob(&ep.spray, "SPRAY", 36.0, accent).show(ui, params, shared_ref);
            knob(&ep.scan, "SCAN", 36.0, accent).fmt(|v| format!("{v:+.2}×")).show(ui, params, shared_ref);
            knob(&ep.jitter, "JITTER", 36.0, accent).show(ui, params, shared_ref);
            knob(&ep.spread, "WIDTH", 36.0, accent).show(ui, params, shared_ref);
        } else {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                switch(ui, &ep.smp_loop, accent).on_hover_text("Repeat from START to the end while the key is held");
                crug::caption(ui, "LOOP");
            });
            ui.add_space(6.0);
        }
        knob(&ep.root, "ROOT", 36.0, accent).step(1.0).fmt(super::note_name).show(ui, params, shared_ref).on_hover_text("The note at which the sample plays at its own speed (detected when you load it)");
        if e == 1 {
            ui.add_space(8.0);
            knob(&params.noise, "NOISE", 36.0, Color32::from_gray(200)).show(ui, params, shared_ref);
        }
    });
}

fn filter_module(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let accent = col::FILTER;
    let f2c = Color32::from_rgb(240, 130, 200);
    Module::new("FILTERS")
        .header(|ui| {
            segmented(ui, &params.routing, &ROUTINGS, accent, 74.0);
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
            // response display: drag a node to set cutoff, scroll to set resonance
            let routing = idx(&params.routing);
            let mut bands: Vec<EqBand> = (0..2)
                .map(|i| {
                    let f = &params.filt[i];
                    let res = f.res.get();
                    let (kind, gain, q) = match idx(&f.kind) {
                        0 | 1 | 5 => (FilterKind::HighCut, 0.0, 0.5 + res * 6.0),
                        2 => (FilterKind::Bell, 12.0, 0.6 + res * 6.0),
                        3 => (FilterKind::LowCut, 0.0, 0.5 + res * 6.0),
                        _ => (FilterKind::Notch, 0.0, 0.4 + res * 4.0),
                    };
                    let mut b = EqBand::new(
                        kind,
                        f.cutoff.get(),
                        gain,
                        q,
                        if i == 0 { accent } else { f2c },
                    );
                    b.enabled = i == 0 || routing != 2;
                    b
                })
                .collect();
            let before = bands.clone();
            ui.add(
                EqEditor::new(&mut bands)
                    .size(Vec2::new(410.0, 124.0))
                    .db_range(24.0)
                    .accent(Color32::from_gray(235)),
            );
            for i in 0..2 {
                let f = &params.filt[i];
                if (bands[i].freq - before[i].freq).abs() > 1e-3 {
                    let _ = f.cutoff.set(bands[i].freq.clamp(20.0, 20_000.0));
                }
                if (bands[i].q - before[i].q).abs() > 1e-4 {
                    let base = if matches!(bands[i].kind, FilterKind::Notch) {
                        0.4
                    } else {
                        0.5
                    };
                    let span = if matches!(bands[i].kind, FilterKind::Notch) {
                        4.0
                    } else {
                        6.0
                    };
                    let _ = f.res.set(((bands[i].q - base) / span).clamp(0.0, 1.0));
                }
            }
            for i in 0..2 {
                let f = &params.filt[i];
                let c = if i == 0 { accent } else { f2c };
                ui.horizontal(|ui| {
                    crug::caption(ui, if i == 0 { "FILTER 1" } else { "FILTER 2" });
                    ui.add_space(4.0);
                    segmented(ui, &f.kind, &FILTER_TYPES, c, 56.0).on_hover_text(
                        "LP24/LP12: low-pass · BP: band-pass · HP: high-pass · NOTCH · LADDER: 4-pole ladder low-pass with saturating resonance",
                    );
                });
                knob_row(ui, 92.0, |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    knob(&f.cutoff, "CUTOFF", 54.0, c)
                        .log()
                        .dest(D_CUT[i])
                        .show(ui, &params, &shared);
                    let r = knob(&f.res, "RESO", 44.0, c);
                    if i == 0 {
                        r.dest(D_RES).show(ui, &params, &shared);
                    } else {
                        r.show(ui, &params, &shared);
                    }
                    knob(&f.drive, "DRIVE", 44.0, c).show(ui, &params, &shared);
                    knob(&f.key, "KEYTRACK", 44.0, c).show(ui, &params, &shared);
                });
            }
        });
}

fn amp_module(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    Module::new("AMP")
        .header(|ui| {
            ui.add(Led::new(shared.amp_level()).color(col::AMP).radius(4.5));
        })
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                envelope(ui, &params.amp, Vec2::new(250.0, 132.0), col::AMP);
                knob(&params.velocity, "VELOCITY", 40.0, col::AMP).show(ui, &params, &shared);
            });
        });
}

fn modulators_module(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let tab_cell = std::cell::Cell::new(app.mod_tab);
    let time = app.time;
    Module::new("MODULATORS")
        .header(|ui| {
            let t = tab_cell.get();
            let src = match t {
                0 | 1 => SRC_ENV2 + t,
                2 | 3 => SRC_LFO1 + t - 2,
                _ => SRC_MSEG + t - 4,
            };
            source_chip(ui, src, col::MOD);
        })
        .show(ui, |ui| {
        let mut t = tab_cell.get();
        ui.add(
            Segmented::new(&mut t, &["ENV 2", "ENV 3", "LFO 1", "LFO 2", "MSEG 1", "MSEG 2"])
                .accent(col::MOD)
                .segment_width(58.0)
                .height(28.0),
        );
        tab_cell.set(t);
        let tab = t;
        ui.set_min_width(356.0);
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
        let live = shared.is_live();
        match tab {
            0 | 1 => {
                ui.horizontal_top(|ui| {
                    envelope(ui, &params.env[tab], Vec2::new(320.0, 96.0), col::MOD);
                    let v = if live {
                        shared.source(SRC_ENV2 + tab)
                    } else {
                        0.0
                    };
                    ui.add(Meter::new(v).size(Vec2::new(10.0, 96.0)).colors([
                        (0.0, col::MOD),
                        (0.7, col::MOD),
                        (1.0, Color32::WHITE),
                    ]));
                });
            }
            4 | 5 => {
                let m = &params.mseg[tab - 4];
                ui.horizontal_top(|ui| {
                    super::mseg_editor::mseg_editor(ui, m, Vec2::new(270.0, 96.0), col::MOD, mseg_playhead(&shared, tab - 4));
                    mseg_controls(ui, m, 40.0, &params, &shared);
                });
                mseg_options(ui, m);
            }
            _ => {
                let l = tab - 2;
                let lp = &params.lfo[l];
                ui.horizontal_top(|ui| {
                    let shape = idx(&lp.shape).min(5);
                    let phase = time * lfo_hz(lp, shared.tempo());
                    ui.add(
                        LfoDisplay::new(LfoShape::ALL[shape], phase)
                            .cycles(2.0)
                            .size(Vec2::new(230.0, 96.0))
                            .accent(col::MOD),
                    );
                    // the rate knob and the switches side by side, so this tab is
                    // no taller than the envelope and MSEG tabs
                    lfo_rate(ui, lp, 40.0, &params, &shared);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            switch(ui, &lp.retrig, col::MOD);
                            crug::caption(ui, "RETRIG");
                        });
                        ui.horizontal(|ui| {
                            switch(ui, &lp.sync, col::MOD)
                                .on_hover_text("Lock the rate to the tempo");
                            crug::caption(ui, "SYNC");
                        });
                    });
                });
                ui.horizontal(|ui| {
                    segmented(ui, &lp.shape, &LFO_SHAPES, col::MOD, 46.0);
                });
            }
        }
    });
    app.mod_tab = tab_cell.get();
}

fn macros_module(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    Module::new("MACROS").show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (i, name) in ["TONE", "MORPH", "WARP", "WIDTH"].iter().enumerate() {
                knob(&params.macros[i], name, 50.0, col::MACRO).show(ui, &params, &shared);
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for i in 0..4 {
                source_chip(ui, SRC_MACRO + i, col::MACRO);
            }
        });
    });
}

fn voice_module(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    Module::new("VOICE")
        .header(|ui| {
            segmented(ui, &params.quality, &QUALITY, col::E2, 30.0).on_hover_text(
                "Oversampling for warp modes and FM: removes the harsh aliasing on high notes. 2× is a good default; 4× is cleaner but uses more CPU",
            );
        })
        .show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        segmented(ui, &params.mode, &VOICE_MODES, col::E2, 62.0);
        ui.horizontal_top(|ui| {
            knob(&params.glide, "GLIDE", 42.0, col::E2)
                .fmt(|v| {
                    if v <= 0.0005 {
                        "Off".into()
                    } else {
                        format!("{:.0} ms", v * 1000.0)
                    }
                })
                .show(ui, &params, &shared);
            knob(&params.bend, "BEND", 42.0, col::E2)
                .step(1.0)
                .fmt(|v| format!("±{v:.0} st"))
                .show(ui, &params, &shared);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                switch(ui, &params.mpe, col::E2).on_hover_text(
                    "MPE: each note on MIDI channels 2–16 gets its own pitch bend, pressure (AFTER) and slide (CC 74). Channel 1 stays global",
                );
                crug::caption(ui, "MPE");
            });
            if params.mpe.get() > 0.5 {
                knob(&params.mpe_bend, "MPE BEND", 42.0, col::E2)
                    .step(1.0)
                    .fmt(|v| format!("±{v:.0} st"))
                    .show(ui, &params, &shared)
                    .on_hover_text("Pitch-bend range of each note (48 is the MPE standard)");
            }
        });
    });
}

fn keys_module(app: &mut App, ui: &mut Ui) {
    let held = app.shared.held_notes();
    let params = app.params.clone();
    let mut events = vec![];
    let mut bend = app.pitch_wheel;
    let mut wheel = params.wheel.get();
    let scope = app.analysis.scope(400);
    Module::new("")
        .margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.add(
                    Wheel::pitch(&mut bend)
                        .size(Vec2::new(28.0, 116.0))
                        .accent(col::E1),
                );
                if ui
                    .add(
                        Wheel::modulation(&mut wheel)
                            .size(Vec2::new(28.0, 116.0))
                            .accent(col::MOD),
                    )
                    .changed()
                {
                    let _ = params.wheel.set(wheel);
                }
                ui.add_space(4.0);
                let (_, ev) = Keyboard::new(36..=96)
                    .held(&held)
                    .key_width(24.0)
                    .height(134.0)
                    .highlight_color(col::E1)
                    .show(ui);
                events = ev;
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for s in [SRC_VEL, SRC_KEY, SRC_WHEEL, SRC_AFTER, SRC_SLIDE, SRC_RAND] {
                        super::controls::source_chip(ui, s, col::MOD);
                    }
                });
                ui.vertical(|ui| {
                    ui.add(
                        Scope::new(&scope)
                            .bars(false)
                            .tint(col::E2)
                            .size(Vec2::new(ui.available_width().min(230.0), 104.0)),
                    );
                    crug::caption(ui, "OUTPUT");
                });
            });
        });
    for e in events {
        match e {
            NoteEvent::On { note, velocity } => app
                .host
                .note_on(note, (velocity * 127.0).round().clamp(1.0, 127.0) as u8),
            NoteEvent::Off { note } => app.host.note_off(note),
        }
    }
    if (bend - app.pitch_wheel).abs() > 1e-4 {
        app.pitch_wheel = bend;
        app.host.pitch_bend(bend);
    }
}

// ===========================================================================
// MOD
// ===========================================================================

/// Which effect setting each of FX A–D moves.
fn fx_slot_targets(ui: &mut Ui, params: &Params) {
    ui.horizontal(|ui| {
        for s in 0..FX_MOD_SLOTS {
            crug::caption(ui, DESTS[D_FX[s]]);
            let cur = idx(&params.fx_mod[s]);
            let name = |t: usize| if t == 0 { "—".to_string() } else { let (u, j) = params.fx_targets[t - 1]; params.fx_target_name(u, j) };
            egui::ComboBox::from_id_salt(("fxslot", s)).width(118.0).selected_text(name(cur)).show_ui(ui, |ui| {
                for t in 0..=params.fx_targets.len() {
                    if ui.selectable_label(t == cur, name(t)).clicked() {
                        let _ = params.fx_mod[s].set(t as f32);
                    }
                }
            });
            ui.add_space(4.0);
        }
    })
    .response
    .on_hover_text("FX A–D modulate effect settings: pick a setting here, or drag a source chip onto any knob on the FX page");
}

/// Dropping a source chip on a matrix column routes it to that destination.
/// The columns are right-aligned in the matrix, `cell` wide with a 4 px gap.
fn matrix_drop(ui: &mut Ui, r: &egui::Response, params: &Params, cell: Vec2) {
    use super::controls::{drop_source, ModDrag};
    let Some(drag) = egui::DragAndDrop::payload::<ModDrag>(ui.ctx()) else { return };
    let Some(pos) = ui.ctx().pointer_hover_pos() else { return };
    if !r.rect.contains(pos) {
        return;
    }
    let pitch = cell.x + 4.0;
    let from_right = ((r.rect.right() - pos.x) / pitch).floor() as usize;
    if from_right >= ND {
        return;
    }
    let d = ND - 1 - from_right;
    let x0 = r.rect.right() - (ND - d) as f32 * pitch;
    let col_rect = egui::Rect::from_min_max(egui::pos2(x0 - 2.0, r.rect.top()), egui::pos2(x0 + cell.x + 2.0, r.rect.bottom()));
    ui.painter().rect_stroke(col_rect, 6.0, egui::Stroke::new(2.0, col::MOD), egui::StrokeKind::Outside);
    let row = r.rect.top() + 22.0 + drag.0 as f32 * (cell.y + 4.0);
    ui.painter().rect_stroke(egui::Rect::from_min_size(egui::pos2(x0, row), cell), 4.0, egui::Stroke::new(2.0, egui::Color32::WHITE), egui::StrokeKind::Outside);
    if let Some(drag) = r.dnd_release_payload::<ModDrag>() {
        drop_source(params, drag.0, d, ui.input(|i| i.modifiers.shift));
    }
}

pub fn mod_page(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    ui.spacing_mut().item_spacing = Vec2::new(12.0, ROW_GAP);
    ui.horizontal_top(|ui| {
        Module::new("MODULATION MATRIX").show(ui, |ui| {
            let mut m: Vec<Vec<f32>> = (0..NS).map(|s| (0..ND).map(|d| params.amount(s, d).get()).collect()).collect();
            let before = m.clone();
            let mr = ui.add(ModMatrix::new(&mut m, &SOURCES, &DESTS).cell_size(Vec2::new(50.0, 19.0)).accent(col::MOD));
            matrix_drop(ui, &mr, &params, Vec2::new(50.0, 19.0));
            for s in 0..NS {
                for d in 0..ND {
                    if m[s][d] != before[s][d] {
                        let _ = params.amount(s, d).set(m[s][d]);
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Drag a cell up/down · Shift: fine · double-click: clear").small().weak())
                    .on_hover_text("Or drag a source chip onto any knob");
                ui.add_space(16.0);
                fx_slot_targets(ui, &params);
            });
        });
        ui.vertical(|ui| {
            Module::new("SOURCES").show(ui, |ui| {
                ui.set_min_width(250.0);
                let live = shared.is_live();
                ui.spacing_mut().item_spacing.y = 6.0;
                for (s, name) in SOURCES.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let c0 = if (SRC_MACRO..SRC_MACRO + 4).contains(&s) { col::MACRO } else { col::MOD };
                        let _ = name;
                        let r = source_chip(ui, s, c0);
                        ui.add_space((62.0 - r.rect.width()).max(0.0));
                        let v = if live { shared.source(s) } else { 0.0 };
                        let bip = matches!(s, SRC_LFO1 | SRC_LFO2 | SRC_KEY | SRC_RAND);
                        let level = if bip { (v + 1.0) * 0.5 } else { v };
                        let c = if (SRC_MACRO..SRC_MACRO + 4).contains(&s) { col::MACRO } else { col::MOD };
                        ui.add(Meter::new(level).horizontal().size(Vec2::new(170.0, 9.0)).colors([(0.0, c), (0.8, c), (1.0, Color32::WHITE)]));
                    });
                }
            });
        });
    });
    ui.horizontal_top(|ui| {
        mseg_module(app, ui);
        modulators_module(app, ui);
    });
    keys_module(app, ui);
}

// ===========================================================================
// ARP
// ===========================================================================

pub fn arp_page(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    let ap = &params.arp;
    let accent = col::ARP;
    let hosted = app.host.host_clock();
    ui.spacing_mut().item_spacing = Vec2::new(12.0, ROW_GAP);
    ui.horizontal_top(|ui| {
        Module::new("ARPEGGIATOR")
            .header(|ui| {
                power(ui, &ap.on, accent).on_hover_text("Arpeggiator on/off");
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                ui.horizontal(|ui| {
                    crug::caption(ui, "MODE");
                    segmented(ui, &ap.mode, &ARP_MODES, accent, 66.0);
                });
                knob_row(ui, 96.0, |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    div_knob(&ap.rate, "RATE", 56.0, accent).show(ui, &params, &shared);
                    knob(&ap.octaves, "OCTAVES", 48.0, accent).step(1.0).ticks(4).fmt(|v| format!("{v:.0} oct")).show(ui, &params, &shared);
                    knob(&ap.gate, "GATE", 48.0, accent).fmt(|v| if v >= 0.999 { "Tie".into() } else { format!("{:.0}%", v * 100.0) }).show(ui, &params, &shared);
                    knob(&ap.swing, "SWING", 48.0, accent).fmt(|v| format!("{:.0}%", 50.0 + v * 25.0)).show(ui, &params, &shared);
                    knob(&ap.length, "STEPS", 48.0, accent).step(1.0).fmt(|v| format!("{v:.0} steps")).show(ui, &params, &shared);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.add_space(18.0);
                        switch(ui, &ap.latch, accent).on_hover_text("Keep playing after you let go; a new chord replaces the old one");
                        crug::caption(ui, "LATCH");
                    });
                });
                ui.label(egui::RichText::new("Hold a chord: the arp plays its notes in time. Modes run across OCTAVES; CHORD plays them all together.").small().weak());
            });
        Module::new("KEY & CHORD").show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
            let mut sc = idx(&ap.scale).min(ARP_SCALES.len() - 1);
            let names: Vec<&str> = ARP_SCALES.iter().map(|s| s.0).collect();
            ui.horizontal(|ui| {
                if ui.add(Selector::new(&mut sc, &names).caption("SCALE").tint(accent).size(Vec2::new(150.0, 62.0))).on_hover_text("Keep the arp in key: notes outside the scale move to the nearest scale note, and step transposes count scale degrees").changed() {
                    let _ = ap.scale.set(sc as f32);
                }
                let mut r = idx(&ap.root).min(11);
                if ui.add(Selector::new(&mut r, &NOTE_NAMES).caption("ROOT").tint(accent).size(Vec2::new(76.0, 62.0))).changed() {
                    let _ = ap.root.set(r as f32);
                }
            });
            ui.horizontal(|ui| {
                switch(ui, &ap.chord_mem, accent).on_hover_text("Each key plays the stored chord built on it (with the arp on or off)");
                crug::caption(ui, "CHORD MEMORY");
                let learning = shared.chord_learning();
                if ui.add(PillButton::new(if learning { "PLAY A CHORD…" } else { "LEARN" }).accent(accent)).on_hover_text("Click, then play a chord and let go: it becomes the stored chord").clicked() {
                    shared.start_chord_learn(!learning);
                }
            });
            let mask = ap.chord.get().round().max(1.0) as u32;
            let names: Vec<&str> = (0..24).filter(|b| mask >> b & 1 == 1).map(|b| NOTE_NAMES[b % 12]).collect();
            ui.label(egui::RichText::new(format!("Chord on C: {}", names.join(" "))).small().weak());
        });
        let w = ui.available_width();
        Module::new("CLOCK").min_size(Vec2::new(w, 0.0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
            if hosted {
                ui.label(egui::RichText::new(format!("{:.1} BPM", shared.tempo())).size(30.0).color(accent));
                crug::caption(ui, "FOLLOWING THE HOST");
                ui.label(egui::RichText::new("Steps line up with the host's bars while it plays.").small().weak());
            } else {
                knob_row(ui, 96.0, |ui| {
                    knob(&params.bpm, "TEMPO", 60.0, accent).step(0.5).fmt(|v| format!("{v:.1} BPM")).show(ui, &params, &shared);
                    ui.vertical(|ui| {
                        ui.add_space(14.0);
                        if ui.add(PillButton::new("TAP").accent(accent)).on_hover_text("Tap four times in time to set the tempo").clicked() {
                            app.tap_tempo();
                        }
                        crug::caption(ui, "TAP TEMPO");
                    });
                });
                ui.label(egui::RichText::new("Also sets synced LFOs and the delay.").small().weak());
            }
        });
    });
    // --- the step pattern
    let len = idx(&ap.length).clamp(1, ARP_STEPS);
    let playing = shared.arp_step();
    let playhead = if playing >= 0 {
        Some(playing as usize)
    } else {
        None
    };
    let cell = Vec2::new(66.0, 0.0);
    let gap = 12.0;
    Module::new("PATTERN")
        .header(|ui| {
            if ui.add(PillButton::new("RANDOMISE").accent(accent)).on_hover_text("A new random pattern: rests, accents and transposes (in scale degrees when a scale is set)").clicked() {
                let seed = (ui.input(|i| i.time) * 1e6) as u32 ^ 0x9E37_79B9;
                let pat = crate::dsp::arp::random_pattern(seed, idx(&ap.scale) > 0);
                for (st, (on, vel, tr)) in ap.steps.iter().zip(pat) {
                    let _ = st.on.set(on as u8 as f32);
                    let _ = st.vel.set(vel);
                    let _ = st.trans.set(tr as f32);
                }
            }
            if ui.add(PillButton::new("RESET").accent(accent)).on_hover_text("All steps on, full velocity, no transpose").clicked() {
                for st in &ap.steps {
                    let _ = st.on.set(1.0);
                    let _ = st.vel.set(1.0);
                    let _ = st.trans.set(0.0);
                }
            }
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(gap, 8.0);
            let label_w = 92.0;
            let row_label = |ui: &mut Ui, t: &str, h: f32| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(label_w, h), egui::Sense::hover());
                let th = crug::theme(ui.ctx());
                ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, t, egui::FontId::proportional(th.typography.label_size), th.palette.text_dim);
            };
            let mut on: Vec<bool> = ap.steps.iter().map(|s| s.on.get() > 0.5).collect();
            let mut vel: Vec<f32> = ap.steps.iter().map(|s| s.vel.get()).collect();
            ui.horizontal(|ui| {
                row_label(ui, "STEP", 34.0);
                if step_toggles(ui, &mut on, len, playhead, Vec2::new(cell.x, 34.0), gap, accent) {
                    for (st, v) in ap.steps.iter().zip(&on) {
                        let _ = st.on.set(*v as u8 as f32);
                    }
                }
            });
            ui.horizontal(|ui| {
                row_label(ui, "VELOCITY", 150.0);
                let shown: Vec<bool> = on.iter().enumerate().map(|(i, o)| *o && i < len).collect();
                if step_bars(ui, &mut vel, &shown, playhead, Vec2::new(cell.x, 150.0), gap, accent) {
                    for (st, v) in ap.steps.iter().zip(&vel) {
                        let _ = st.vel.set(*v);
                    }
                }
            });
            ui.horizontal(|ui| {
                row_label(ui, "TRANSPOSE", 24.0);
                for st in &ap.steps {
                    let mut t = st.trans.get();
                    let unit = if idx(&ap.scale) > 0 { "deg" } else { "st" };
                    if ui.add(NumberBox::new(&mut t, -12.0..=12.0).decimals(0).unit(unit).width(cell.x)).changed() {
                        let _ = st.trans.set(t.round());
                    }
                }
            });
            ui.label(egui::RichText::new("Click a pad to rest a step · drag the bars to set velocity · drag a number for its transpose (±12 semitones, or scale degrees with a scale) · STEPS sets the pattern length").small().weak());
        });
    keys_module(app, ui);
}

// ===========================================================================
// FX
// ===========================================================================

#[derive(Clone, Copy)]
struct FxMove(usize);

/// The chain as a row of chips in processing order: drag one to reorder,
/// click to switch it on or off.
fn fx_chain(ui: &mut Ui, params: &Params) {
    let order = params.fx_order();
    let theme = crug::theme(ui.ctx());
    ui.horizontal(|ui| {
        crug::caption(ui, "SIGNAL CHAIN");
        ui.add_space(6.0);
        let dragging = egui::DragAndDrop::payload::<FxMove>(ui.ctx());
        for (pos, &u) in order.iter().enumerate() {
            let on = params.fx_on[u].get() > 0.5;
            let (rect, r) = ui.allocate_exact_size(Vec2::new(104.0, 26.0), egui::Sense::click_and_drag());
            r.dnd_set_drag_payload(FxMove(u));
            if r.clicked() {
                let _ = params.fx_on[u].set(if on { 0.0 } else { 1.0 });
            }
            let hot = r.contains_pointer() && dragging.as_ref().is_some_and(|d| d.0 != u);
            let p = ui.painter();
            let fill = if on { crug::paint::alpha(col::FX, 0.28) } else { theme.palette.well };
            p.rect_filled(rect, 13.0, fill);
            p.rect_stroke(rect, 13.0, egui::Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { Color32::WHITE } else { crug::paint::alpha(col::FX, if on { 0.9 } else { 0.35 }) }), egui::StrokeKind::Inside);
            p.text(rect.center(), egui::Align2::CENTER_CENTER, FX_NAMES[u], egui::FontId::proportional(11.0), if on { Color32::WHITE } else { theme.palette.text_dim });
            if r.dragged() {
                if let Some(pp) = ui.ctx().pointer_interact_pos() {
                    let lp = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, r.id.with("f")));
                    let fr = egui::Rect::from_center_size(pp, rect.size());
                    lp.rect_filled(fr, 13.0, crug::paint::alpha(col::FX, 0.6));
                    lp.text(fr.center(), egui::Align2::CENTER_CENTER, FX_NAMES[u], egui::FontId::proportional(11.0), Color32::WHITE);
                }
            }
            if let Some(m) = r.dnd_release_payload::<FxMove>() {
                params.move_fx(m.0, pos);
            }
            r.on_hover_text("Click: on/off · drag: move in the chain");
            if pos + 1 < NFX {
                ui.label(egui::RichText::new("›").color(theme.palette.text_dim));
            }
        }
    });
}

/// Knobs for one effect: (setting key, label, log).
fn fx_knobs(u: usize) -> &'static [(&'static str, &'static str, bool)] {
    match u {
        FX_DRIVE => &[("drive", "DRIVE", false), ("tone", "TONE", false), ("mix", "MIX", false)],
        1 => &[("rate_hz", "RATE", true), ("depth_ms", "DEPTH", false), ("mix", "MIX", false)],
        2 => &[("rate_hz", "RATE", true), ("depth", "DEPTH", false), ("feedback", "FEEDBACK", false), ("mix", "MIX", false)],
        FX_DELAY => &[("time_ms", "TIME", true), ("feedback", "FEEDBACK", false), ("tone", "TONE", false), ("spread", "PING-PONG", false), ("mix", "MIX", false)],
        4 => &[("rt60", "DECAY", true), ("damping_hz", "DAMPING", true), ("predelay_ms", "PREDELAY", false), ("diffusion", "DIFFUSION", false), ("modulation", "MOD", false), ("mix", "MIX", false)],
        FX_EQ => &[("low_db", "LOW", false), ("low_hz", "LOW FREQ", true), ("mid_db", "MID", false), ("mid_hz", "MID FREQ", true), ("mid_q", "MID Q", true), ("high_db", "HIGH", false), ("high_hz", "HIGH FREQ", true)],
        FX_COMP => &[("threshold_db", "THRESH", false), ("ratio", "RATIO", true), ("attack_ms", "ATTACK", true), ("release_ms", "RELEASE", true), ("makeup_db", "MAKEUP", false), ("mix", "MIX", false)],
        _ => &[("cutoff", "CUTOFF", true), ("res", "RESO", false), ("drive", "DRIVE", false), ("mix", "MIX", false)],
    }
}

fn eq_curve(ui: &mut Ui, params: &Params, accent: Color32) {
    let g = |k: &str| params.fx_param(FX_EQ, k).map_or(0.0, |p| p.get());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(296.0, 40.0), egui::Sense::hover());
    let theme = crug::theme(ui.ctx());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, theme.palette.screen);
    p.line_segment([egui::pos2(rect.left(), rect.center().y), egui::pos2(rect.right(), rect.center().y)], egui::Stroke::new(1.0, theme.palette.grid));
    let pts: Vec<egui::Pos2> = (0..=120)
        .map(|i| {
            let f = 20.0 * 1000f32.powf(i as f32 / 120.0);
            let db = crate::dsp::fx::eq_response_db(g("low_db"), g("low_hz"), g("mid_db"), g("mid_hz"), g("mid_q"), g("high_db"), g("high_hz"), f);
            egui::pos2(rect.left() + rect.width() * i as f32 / 120.0, rect.center().y - (db / 18.0).clamp(-1.0, 1.0) * rect.height() * 0.45)
        })
        .collect();
    crug::paint::glow_curve(&p, pts, 1.5, accent, 0.4);
}

fn fx_module(ui: &mut Ui, params: &Params, shared: &crate::dsp::shared::Shared, u: usize, pos: usize) {
    Module::new(FX_NAMES[u])
        .id_salt(("fx", u))
        .min_size(Vec2::new(340.0, 196.0))
        .header(|ui| {
            power(ui, &params.fx_on[u], col::FX);
            if ui.add_enabled(pos + 1 < NFX, IconButton::new(Icon::ChevronRight).ghost().diameter(22.0)).on_hover_text("Move later in the chain").clicked() {
                params.move_fx(u, pos + 1);
            }
            if ui.add_enabled(pos > 0, IconButton::new(Icon::ChevronLeft).ghost().diameter(22.0)).on_hover_text("Move earlier in the chain").clicked() {
                params.move_fx(u, pos - 1);
            }
            if u == FX_DELAY {
                ui.add_space(6.0);
                switch(ui, &params.delay_sync, col::FX).on_hover_text("Lock the delay time to the tempo");
                crug::caption(ui, "SYNC");
            }
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 6.0);
            ui.set_width(296.0);
            let on = params.fx_on[u].get() > 0.5;
            let accent = if on { col::FX } else { Color32::from_gray(120) };
            let synced = u == FX_DELAY && params.delay_sync.get() > 0.5;
            match u {
                FX_DRIVE => {
                    if let Some(t) = params.fx_param(u, "type") {
                        segmented(ui, t, &crate::dsp::fx::DRIVE_TYPES, accent, 50.0).on_hover_text("SOFT: smooth saturation · HARD: clipping · TUBE: warm, uneven · FOLD: wave folding · CRUSH: bit and sample-rate reduction · RECT: rectifier, adds an octave");
                    }
                }
                FX_FILTER => {
                    if let Some(t) = params.fx_param(u, "type") {
                        segmented(ui, t, &FX_FILTER_TYPES, accent, 50.0);
                    }
                }
                FX_EQ => eq_curve(ui, params, accent),
                _ => {}
            }
            let knobs = fx_knobs(u);
            let cols = 4;
            let d = if u == FX_EQ { 34.0 } else { 42.0 };
            ui.horizontal_top(|ui| {
                egui::Grid::new(("fxgrid", u)).spacing([8.0, 4.0]).show(ui, |ui| {
                    for (i, (key, label, log)) in knobs.iter().enumerate() {
                        if *key == "time_ms" && synced {
                            div_knob(&params.delay_div, "TIME", d, accent).show(ui, params, shared);
                        } else if let Some(p) = params.fx_param(u, key) {
                            let j = params.fx[u].iter().position(|q| std::sync::Arc::ptr_eq(q, p)).unwrap_or(0);
                            let mut k = knob(p, label, d, accent).fx_target(u, j);
                            if *log {
                                k = k.log();
                            }
                            k = match *key {
                                "drive" if u == FX_DRIVE => k.fmt(|v| format!("{v:.1}x")),
                                "rt60" => k.fmt(|v| format!("{v:.1} s")),
                                "ratio" => k.fmt(|v| format!("{v:.1}:1")),
                                "low_db" | "mid_db" | "high_db" | "threshold_db" | "makeup_db" => k.fmt(|v| format!("{v:+.1} dB")),
                                _ => k,
                            };
                            k.show(ui, params, shared);
                        }
                        if (i + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });
                if u == FX_COMP {
                    let gr = if on { shared.comp_gr() } else { 0.0 };
                    ui.vertical(|ui| {
                        ui.add(Meter::new((gr / 24.0).clamp(0.0, 1.0)).size(Vec2::new(10.0, 120.0)).colors([(0.0, col::FX), (0.6, col::FX), (1.0, Color32::WHITE)])).on_hover_text(format!("Gain reduction {gr:.1} dB"));
                        crug::caption(ui, "GR");
                    });
                }
            });
        });
}

pub fn fx_page(app: &mut App, ui: &mut Ui) {
    let (params, shared) = (app.params.clone(), app.shared.clone());
    ui.spacing_mut().item_spacing = Vec2::new(12.0, 10.0);
    fx_chain(ui, &params);
    let order = params.fx_order();
    for row in 0..2 {
        ui.horizontal_top(|ui| {
            for pos in row * 4..row * 4 + 4 {
                fx_module(ui, &params, &shared, order[pos], pos);
            }
        });
    }
    let pairs = app.analysis.pairs(1024);
    ui.horizontal_top(|ui| {
        Module::new("").margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let spec = app.analysis.spectrum.clone();
                ui.add(
                    crug::Analyzer::new()
                        .size(Vec2::new(1000.0, 110.0))
                        .freq_range(20.0, 20_000.0)
                        .grid(&[50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0])
                        .spectrum(&spec)
                        .title("TERRANOS")
                        .radius(16.0),
                );
                ui.add(Goniometer::new(&pairs).size(110.0).tint(col::E2));
                ui.vertical(|ui| {
                    let a = &app.analysis;
                    ui.horizontal(|ui| {
                        ui.add(
                            Meter::new(a.peak[0])
                                .peak(a.hold[0])
                                .size(Vec2::new(12.0, 92.0))
                                .segments(18),
                        );
                        ui.add(
                            Meter::new(a.peak[1])
                                .peak(a.hold[1])
                                .size(Vec2::new(12.0, 92.0))
                                .segments(18),
                        );
                    });
                    crug::caption(ui, "L    R");
                });
                knob(&params.volume, "VOLUME", 52.0, Color32::from_gray(230))
                    .show(ui, &params, &shared);
            });
        });
    });
    keys_module(app, ui);
}
