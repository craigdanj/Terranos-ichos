//! crug widgets bound to Terranos parameters.
//!
//! crug controls edit plain `f32`s; these helpers read the atomic parameter,
//! show the widget and write back only when the user changed it.

use crate::dsp::shared::Shared;
use crate::params::*;
use crug::prelude::*;
use egui::{self, Color32, Response, Ui};

fn col_mod() -> Color32 {
    super::col::MOD
}

/// Sources whose output is 0..=1 (the rest are bipolar −1..=1).
fn unipolar(src: usize) -> bool {
    !matches!(src, SRC_LFO1 | SRC_LFO2 | SRC_KEY | SRC_RAND)
}

/// Drag-and-drop payload: a modulation source being dragged onto a knob.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModDrag(pub usize);

/// Amount a drop sets: an existing route keeps its amount; a new one starts
/// at +50 % (−50 % with Shift held).
pub fn drop_amount(current: f32, invert: bool) -> f32 {
    if current != 0.0 {
        current
    } else if invert {
        -0.5
    } else {
        0.5
    }
}

/// Route source `s` to destination `d` as a drop does; returns the amount set.
pub fn drop_source(params: &Params, s: usize, d: usize, invert: bool) -> f32 {
    let p = params.amount(s, d);
    let a = drop_amount(p.get(), invert);
    let _ = p.set(a);
    a
}

fn paint_chip(p: &egui::Painter, rect: egui::Rect, text: &str, accent: Color32, strong: bool) {
    p.rect_filled(rect, rect.height() * 0.5, crug::paint::alpha(accent, if strong { 0.45 } else { 0.16 }));
    p.rect_stroke(rect, rect.height() * 0.5, egui::Stroke::new(1.0, crug::paint::alpha(accent, 0.8)), egui::StrokeKind::Inside);
    // grip: two columns of three dots
    for c in 0..2 {
        for r in 0..3 {
            let pt = egui::pos2(rect.left() + 8.0 + c as f32 * 3.5, rect.center().y - 4.0 + r as f32 * 4.0);
            p.circle_filled(pt, 1.0, crug::paint::alpha(Color32::WHITE, 0.7));
        }
    }
    p.text(
        egui::pos2(rect.left() + 17.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(10.0),
        Color32::WHITE,
    );
}

/// A small pill for modulation source `s` that can be dragged onto any
/// modulatable knob to route it.
pub fn source_chip(ui: &mut Ui, s: usize, accent: Color32) -> Response {
    let text = SOURCES[s];
    let w = 24.0 + text.len() as f32 * 6.2;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 18.0), egui::Sense::drag());
    r.dnd_set_drag_payload(ModDrag(s));
    let dragging = r.dragged();
    paint_chip(ui.painter(), rect, text, accent, r.hovered() || dragging);
    if dragging {
        if let Some(pos) = ui.ctx().pointer_interact_pos() {
            let layer = egui::LayerId::new(egui::Order::Tooltip, r.id.with("float"));
            let p = ui.ctx().layer_painter(layer);
            p.line_segment([rect.center(), pos], egui::Stroke::new(1.5, crug::paint::alpha(accent, 0.6)));
            let fr = egui::Rect::from_min_size(pos + egui::vec2(8.0, 8.0), rect.size());
            paint_chip(&p, fr, text, accent, true);
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    r.on_hover_text(format!("Drag {text} onto a knob to modulate it (Shift: negative amount)"))
}

/// Builder for a parameter knob.
pub struct PKnob<'a> {
    p: &'a P,
    label: &'a str,
    d: f32,
    accent: Color32,
    log: bool,
    bipolar: bool,
    dest: Option<usize>,
    /// An effect setting (unit, index) that FX modulation slots can move.
    fx: Option<(usize, usize)>,
    ticks: u16,
    step: Option<f32>,
    fmt: Option<Box<dyn Fn(f32) -> String + 'a>>,
}

pub fn knob<'a>(p: &'a P, label: &'a str, d: f32, accent: Color32) -> PKnob<'a> {
    PKnob {
        p,
        label,
        d,
        accent,
        log: false,
        bipolar: false,
        dest: None,
        fx: None,
        ticks: 0,
        step: None,
        fmt: None,
    }
}

impl<'a> PKnob<'a> {
    pub fn log(mut self) -> Self {
        self.log = true;
        self
    }
    pub fn bipolar(mut self) -> Self {
        self.bipolar = true;
        self
    }
    /// An effect setting: modulatable through the FX A–D slots.
    pub fn fx_target(mut self, unit: usize, j: usize) -> Self {
        self.fx = Some((unit, j));
        self
    }
    /// Show modulation for this matrix destination and offer the modulation menu.
    pub fn dest(mut self, d: usize) -> Self {
        self.dest = Some(d);
        self
    }
    pub fn ticks(mut self, n: u16) -> Self {
        self.ticks = n;
        self
    }
    pub fn step(mut self, s: f32) -> Self {
        self.step = Some(s);
        self
    }
    pub fn fmt(mut self, f: impl Fn(f32) -> String + 'a) -> Self {
        self.fmt = Some(Box::new(f));
        self
    }

    pub fn show(mut self, ui: &mut Ui, params: &Params, shared: &Shared) -> Response {
        // FX slots are in fractions of the knob's travel, not the knob's units
        let mut norm = false;
        if let Some((u, j)) = self.fx {
            if let Some(s) = params.fx_mod_slot_for(u, j) {
                self.dest = Some(D_FX[s]);
                norm = true;
            }
        }
        let info = self.p.info();
        let (min, max) = (info.min, info.max);
        let mut v = self.p.get();
        let v0 = v;
        let mut k = Knob::new(&mut v, min..=max)
            .diameter(self.d)
            .label(self.label)
            .accent(self.accent)
            .default_value(info.default);
        if self.log {
            k = k.logarithmic();
        }
        if self.bipolar {
            k = k.bipolar().arc(true);
        }
        if self.ticks > 0 {
            k = k.ticks(self.ticks);
        }
        if let Some(s) = self.step {
            k = k.step(s);
        }
        let unit = info.unit;
        k = match self.fmt {
            Some(f) => k.formatter(f),
            None => k.formatter(move |x| fmt_value(x, unit)),
        };
        if let Some(d) = self.dest {
            // normalised knob units per unit of the destination's scaled offset
            let per = if norm {
                1.0
            } else if self.log {
                1.0 / (max / min).log2()
            } else {
                1.0 / (max - min)
            };
            let (mut lo, mut hi) = (0.0f32, 0.0f32);
            for s in 0..NS {
                let a = params.amount(s, d).get() * DEST_SCALE[d] * per;
                if a == 0.0 {
                    continue;
                }
                if unipolar(s) {
                    lo += a.min(0.0);
                    hi += a.max(0.0);
                } else {
                    lo -= a.abs();
                    hi += a.abs();
                }
            }
            if lo != 0.0 || hi != 0.0 {
                k = k.modulation(lo, hi);
                if shared.is_live() {
                    let base = if self.log {
                        (v0 / min).ln() / (max / min).ln()
                    } else {
                        (v0 - min) / (max - min)
                    };
                    k = k.mod_live((base + shared.dest(d) * per).clamp(0.0, 1.0));
                }
            }
        }
        let r = ui.add(k);
        if self.dest.is_some() || self.fx.is_some() {
            if let Some(drag) = egui::DragAndDrop::payload::<ModDrag>(ui.ctx()) {
                // a source is being dragged: show which knobs accept it
                let over = r.contains_pointer();
                let ring = r.rect.expand(2.0);
                let c = col_mod();
                if over {
                    ui.painter().rect_filled(ring, 10.0, crug::paint::alpha(c, 0.18));
                }
                ui.painter().rect_stroke(ring, 10.0, egui::Stroke::new(if over { 2.0 } else { 1.0 }, crug::paint::alpha(c, if over { 0.95 } else { 0.45 })), egui::StrokeKind::Outside);
                if over {
                    let amt = self.dest.map_or(0.0, |d| params.amount(drag.0, d).get());
                    let target = match (self.fx, self.dest) {
                        (Some((u, j)), _) => params.fx_target_name(u, j),
                        (None, Some(d)) => DESTS[d].to_string(),
                        _ => String::new(),
                    };
                    let tip = if self.fx.is_some() && self.dest.is_none() && (0..FX_MOD_SLOTS).all(|s| params.fx_mod_target(s).is_some()) {
                        "All four FX slots are in use".to_string()
                    } else if amt != 0.0 {
                        format!("{} > {} ({:+.0} %)", SOURCES[drag.0], target, amt * 100.0)
                    } else {
                        format!("{} > {}", SOURCES[drag.0], target)
                    };
                    ui.painter().text(egui::pos2(r.rect.center().x, r.rect.top() - 5.0), egui::Align2::CENTER_BOTTOM, tip, egui::FontId::proportional(9.0), Color32::WHITE);
                }
            }
            if let Some(drag) = r.dnd_release_payload::<ModDrag>() {
                let invert = ui.input(|i| i.modifiers.shift);
                let d = self.dest.or_else(|| self.fx.and_then(|(u, j)| params.fx_mod_assign(u, j)).map(|s| D_FX[s]));
                if let Some(d) = d {
                    drop_source(params, drag.0, d, invert);
                }
            }
        }
        // ignore float noise from the knob's own value mapping
        if r.changed() && (v - v0).abs() > 1e-6 * v0.abs().max(1.0) {
            let _ = self.p.set(v);
        }
        let index = params.index_of(self.p);
        if let Some(i) = index {
            if shared.learning() == Some(i) {
                // waiting for a controller: pulse an outline and say so
                let t = ui.input(|inp| inp.time) as f32;
                let a = 0.45 + 0.35 * (t * 6.0).sin();
                let ring = r.rect.expand(3.0);
                ui.painter().rect_stroke(ring, 8.0, egui::Stroke::new(2.0, crug::paint::alpha(self.accent, a)), egui::StrokeKind::Outside);
                ui.painter().text(
                    egui::pos2(r.rect.center().x, r.rect.top() - 2.0),
                    egui::Align2::CENTER_BOTTOM,
                    "MOVE A CONTROL",
                    egui::FontId::proportional(9.0),
                    self.accent,
                );
                ui.ctx().request_repaint();
            }
        }
        if let Some((u, j)) = self.fx {
            fx_knob_menu(&r, params, shared, (u, j), self.label, index, self.log);
        } else {
            knob_menu(&r, params, shared, self.dest, self.label, index, self.log);
        }
        let cc = index.and_then(|i| shared.cc_for_param(i));
        let hint = match (self.dest.is_some() || self.fx.is_some(), cc) {
            (true, Some(cc)) => format!("MIDI CC {cc} · right-click to modulate or change MIDI learn"),
            (true, None) => "Right-click to modulate or MIDI learn".to_string(),
            (false, Some(cc)) => format!("MIDI CC {cc} · right-click to change"),
            (false, None) => "Right-click for MIDI learn".to_string(),
        };
        r.on_hover_text(hint)
    }
}

/// A knob's right-click menu: modulation sliders (for modulatable knobs) and MIDI learn.
pub fn knob_menu(r: &Response, params: &Params, shared: &Shared, dest: Option<usize>, name: &str, index: Option<usize>, log: bool) {
    r.context_menu(|ui| {
        ui.set_min_width(240.0);
        if let Some(d) = dest {
            mod_sliders(ui, params, d, name);
            ui.separator();
        }
        midi_learn_items(ui, shared, index, log);
    });
}

fn midi_learn_items(ui: &mut Ui, shared: &Shared, index: Option<usize>, log: bool) {
    let Some(i) = index else { return };
        let label = |t: &str| egui::RichText::new(t.to_string());
        if shared.learning() == Some(i) {
            ui.label(label("Waiting for a controller… move a knob or fader on your MIDI device").weak());
            if ui.button("Cancel MIDI learn").clicked() {
                shared.cancel_learn();
                ui.close();
            }
        } else if ui.button(match shared.cc_for_param(i) {
            Some(cc) => format!("MIDI learn (now CC {cc})…"),
            None => "MIDI learn…".to_string(),
        })
        .on_hover_text("Then move a knob or fader on your MIDI controller")
        .clicked()
        {
            shared.start_learn(i, log);
            ui.close();
        }
        if let Some(cc) = shared.cc_for_param(i) {
            if ui.button(format!("Forget CC {cc}")).clicked() {
                shared.clear_cc(cc);
                ui.close();
            }
        }
}

/// Right-click menu of an effect knob: its FX modulation slot and MIDI learn.
fn fx_knob_menu(r: &Response, params: &Params, shared: &Shared, (u, j): (usize, usize), name: &str, index: Option<usize>, log: bool) {
    r.context_menu(|ui| {
        ui.set_min_width(240.0);
        match params.fx_mod_slot_for(u, j) {
            Some(s) => {
                mod_sliders(ui, params, D_FX[s], name);
                if ui.button(format!("Stop modulating (frees {})", DESTS[D_FX[s]])).clicked() {
                    for src in 0..NS {
                        let _ = params.amount(src, D_FX[s]).set(0.0);
                    }
                    let _ = params.fx_mod[s].set(0.0);
                    ui.close();
                }
            }
            None => {
                let free = (0..FX_MOD_SLOTS).any(|s| params.fx_mod_target(s).is_none());
                if ui.add_enabled(free, egui::Button::new("Modulate this…")).on_hover_text("Uses one of the four FX modulation slots (FX A–D)").on_disabled_hover_text("All four FX slots are in use: stop one first").clicked() {
                    params.fx_mod_assign(u, j);
                }
            }
        }
        ui.separator();
        midi_learn_items(ui, shared, index, log);
    });
}

/// Right-click menu: a slider per modulation source for destination `d`.
pub fn mod_menu(r: &Response, params: &Params, d: usize, name: &str) {
    r.context_menu(|ui| {
        ui.set_min_width(240.0);
        mod_sliders(ui, params, d, name);
    });
}

fn mod_sliders(ui: &mut Ui, params: &Params, d: usize, name: &str) {
        ui.label(egui::RichText::new(format!("Modulate {name}  ({})", DESTS[d])).strong());
        ui.separator();
        for (s, src) in SOURCES.iter().enumerate() {
            let p = params.amount(s, d);
            let mut a = p.get();
            ui.horizontal(|ui| {
                ui.add_sized([48.0, 18.0], egui::Label::new(*src));
                if ui
                    .add(
                        egui::Slider::new(&mut a, -1.0..=1.0)
                            .show_value(true)
                            .fixed_decimals(2),
                    )
                    .changed()
                {
                    let _ = p.set(a);
                }
            });
        }
        if ui.button("Clear all").clicked() {
            for s in 0..NS {
                let _ = params.amount(s, d).set(0.0);
            }
        }
}

pub fn fmt_value(x: f32, unit: &str) -> String {
    match unit {
        "Hz" => crug::format_hz(x),
        "s" => {
            if x < 1.0 {
                format!("{:.0} ms", x * 1000.0)
            } else {
                format!("{x:.2} s")
            }
        }
        "ms" => format!("{x:.0} ms"),
        "st" => format!("{x:+.0} st"),
        "ct" => format!("{x:+.0} ct"),
        _ => format!("{:.0}%", x * 100.0),
    }
}

/// Segmented switch bound to an enum parameter.
pub fn segmented(ui: &mut Ui, p: &P, options: &[&str], accent: Color32, seg_w: f32) -> Response {
    let mut i = idx(p).min(options.len() - 1);
    let r = ui.add(
        Segmented::new(&mut i, options)
            .accent(accent)
            .segment_width(seg_w)
            .height(28.0),
    );
    if r.changed() {
        let _ = p.set(i as f32);
    }
    r
}

/// Round power-style toggle bound to a 0/1 parameter.
pub fn power(ui: &mut Ui, p: &P, accent: Color32) -> Response {
    let mut on = p.get() > 0.5;
    let r = ui.add(
        IconButton::toggle(&mut on, Icon::Power)
            .accent(accent)
            .diameter(28.0),
    );
    if r.changed() {
        let _ = p.set(on as u8 as f32);
    }
    r
}

/// Slide switch bound to a 0/1 parameter.
pub fn switch(ui: &mut Ui, p: &P, accent: Color32) -> Response {
    let mut on = p.get() > 0.5;
    let r = ui.add(Switch::new(&mut on).accent(accent));
    if r.changed() {
        let _ = p.set(on as u8 as f32);
    }
    r
}

/// crug envelope editor bound to four parameters.
pub fn envelope(ui: &mut Ui, e: &EnvParams, size: egui::Vec2, accent: Color32) -> Response {
    let mut adsr = crug::Adsr {
        attack: e.a.get(),
        decay: e.d.get(),
        sustain: e.s.get(),
        release: e.r.get(),
    };
    let r = ui.add(
        EnvelopeEditor::new(&mut adsr)
            .max_time(8.0)
            .size(size)
            .accent(accent),
    );
    if r.changed() {
        let _ = e.a.set(adsr.attack.clamp(0.001, 8.0));
        let _ = e.d.set(adsr.decay.clamp(0.001, 8.0));
        let _ = e.s.set(adsr.sustain.clamp(0.0, 1.0));
        let _ = e.r.set(adsr.release.clamp(0.001, 8.0));
    }
    r
}

/// Tempo readout in the top bar: editable BPM, or the host's tempo when hosted.
/// Audio-thread load: a small bar and a percentage. Turns red above 75 %.
pub fn cpu_meter(ui: &mut Ui, shared: &Shared) -> Response {
    let (avg, peak) = shared.cpu();
    let theme = crug::theme(ui.ctx());
    let hot = peak > 0.75;
    let colour = if hot { Color32::from_rgb(235, 80, 70) } else if peak > 0.5 { super::col::ARP } else { super::col::AMP };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(74.0, 26.0), egui::Sense::hover());
    let p = ui.painter();
    p.text(egui::pos2(rect.left(), rect.top() + 6.0), egui::Align2::LEFT_CENTER, "CPU", egui::FontId::proportional(10.0), theme.palette.text_dim);
    p.text(egui::pos2(rect.right(), rect.top() + 6.0), egui::Align2::RIGHT_CENTER, format!("{:.0}%", (avg * 100.0).min(999.0)), egui::FontId::monospace(10.0), if hot { colour } else { theme.palette.text });
    let bar = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - 8.0), egui::vec2(rect.width(), 5.0));
    p.rect_filled(bar, 2.0, theme.palette.well);
    let w = |x: f32| bar.left() + bar.width() * x.clamp(0.0, 1.0);
    p.rect_filled(egui::Rect::from_min_max(bar.min, egui::pos2(w(avg), bar.bottom())), 2.0, colour);
    p.line_segment([egui::pos2(w(peak), bar.top() - 1.0), egui::pos2(w(peak), bar.bottom() + 1.0)], egui::Stroke::new(1.5, Color32::WHITE));
    r.on_hover_text(format!(
        "Audio processing load: {:.0}% on average, {:.0}% at the recent peak (the white mark).\nThis is the share of each audio block's time spent making sound; above 100% the audio breaks up. Fewer voices, less unison, 1× oversampling or a larger buffer help.",
        avg * 100.0,
        peak * 100.0
    ))
}

pub fn tempo_box(ui: &mut Ui, params: &Params, shared: &Shared, host_clock: bool) {
    if host_clock {
        let mut t = shared.tempo();
        ui.add_enabled(
            false,
            NumberBox::new(&mut t, 20.0..=999.0)
                .decimals(1)
                .unit("BPM")
                .width(96.0),
        )
        .on_disabled_hover_text("Tempo follows the host");
        crug::caption(ui, "HOST");
    } else {
        let mut t = params.bpm.get();
        let r = ui
            .add(
                NumberBox::new(&mut t, 40.0..=240.0)
                    .decimals(1)
                    .unit("BPM")
                    .width(96.0),
            )
            .on_hover_text(
                "Tempo for synced LFOs, delay and the arpeggiator · drag or double-click to type",
            );
        if r.changed() {
            let _ = params.bpm.set(t.clamp(40.0, 240.0));
        }
    }
}

/// Knob for a tempo-division parameter (see `params::DIVS`).
pub fn div_knob<'a>(p: &'a P, label: &'a str, d: f32, accent: Color32) -> PKnob<'a> {
    knob(p, label, d, accent)
        .step(1.0)
        .fmt(|v| DIV_NAMES[(v.round().max(0.0) as usize).min(DIV_NAMES.len() - 1)].to_string())
}

/// Screen showing the virtual-analog engine's waveform for `shape` and `pw`.
pub fn analog_view(
    ui: &mut Ui,
    size: egui::Vec2,
    shape: f32,
    pw: f32,
    live: Option<f32>,
    accent: Color32,
) -> Response {
    let theme = crug::theme(ui.ctx());
    let pal = &theme.palette;
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, pal.screen);
    crug::paint::inner_shadow(p, rect, 10.0, 0.6);
    let inner = rect.shrink2(egui::vec2(14.0, 22.0));
    for i in 0..=4 {
        let x = inner.left() + inner.width() * i as f32 / 4.0;
        p.line_segment(
            [egui::pos2(x, inner.top()), egui::pos2(x, inner.bottom())],
            egui::Stroke::new(1.0, pal.grid),
        );
    }
    p.line_segment(
        [
            egui::pos2(inner.left(), inner.center().y),
            egui::pos2(inner.right(), inner.center().y),
        ],
        egui::Stroke::new(1.0, pal.grid),
    );
    let curve = |shape: f32| -> Vec<egui::Pos2> {
        let n = 240;
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                // two cycles, drawn with a gentle band-limit so edges stay crisp but finite
                let v = crate::dsp::parts::analog((t * 2.0).fract(), 1.0 / 120.0, shape, pw);
                egui::pos2(
                    inner.left() + t * inner.width(),
                    inner.center().y - v * inner.height() * 0.42,
                )
            })
            .collect()
    };
    if let Some(l) = live {
        p.add(egui::Shape::line(
            curve(l),
            egui::Stroke::new(1.2, crug::paint::alpha(accent, 0.45)),
        ));
    }
    crug::paint::glow_curve(p, curve(shape), 2.0, accent, 0.5);
    let label = if shape < 0.5 {
        format!("TRIANGLE > SAW   {:.0}%", shape * 200.0)
    } else {
        format!("SAW > PULSE   {:.0}%", (shape - 0.5) * 200.0)
    };
    p.text(
        rect.left_top() + egui::vec2(12.0, 8.0),
        egui::Align2::LEFT_TOP,
        label,
        egui::FontId::proportional(11.0),
        pal.text_dim,
    );
    p.text(
        rect.right_top() + egui::vec2(-12.0, 8.0),
        egui::Align2::RIGHT_TOP,
        "VIRTUAL ANALOG",
        egui::FontId::proportional(11.0),
        accent,
    );
    r
}

/// Sixteen velocity bars (drag to draw). Dimmed bars are rests. Returns true if changed.
pub fn step_bars(
    ui: &mut Ui,
    values: &mut [f32],
    on: &[bool],
    playhead: Option<usize>,
    cell: egui::Vec2,
    gap: f32,
    accent: Color32,
) -> bool {
    let theme = crug::theme(ui.ctx());
    let pal = &theme.palette;
    let n = values.len();
    let size = egui::vec2(n as f32 * (cell.x + gap) - gap, cell.y);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let col_rect = |i: usize| {
        egui::Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * (cell.x + gap), rect.top()),
            cell,
        )
    };
    let mut changed = false;
    if r.dragged() || r.clicked() {
        if let Some(pos) = r.interact_pointer_pos() {
            for i in 0..n {
                let c = col_rect(i);
                if pos.x >= c.left() - gap * 0.5 && pos.x < c.right() + gap * 0.5 {
                    let v = ((c.bottom() - pos.y) / c.height()).clamp(0.05, 1.0);
                    if (values[i] - v).abs() > 1e-4 {
                        values[i] = v;
                        changed = true;
                    }
                }
            }
        }
    }
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let p = ui.painter();
    for i in 0..n {
        let c = col_rect(i);
        p.rect_filled(c, 4.0, pal.well);
        let lit = on.get(i).copied().unwrap_or(true);
        let playing = playhead == Some(i);
        let h = c.height() * values[i].clamp(0.0, 1.0);
        let bar = egui::Rect::from_min_max(
            egui::pos2(c.left() + 2.0, c.bottom() - h),
            egui::pos2(c.right() - 2.0, c.bottom() - 1.0),
        );
        let colour = if !lit {
            crug::paint::alpha(pal.text_dim, 0.35)
        } else if playing {
            crug::paint::mix(accent, Color32::WHITE, 0.35)
        } else {
            accent
        };
        p.rect_filled(bar, 3.0, colour);
        if playing {
            p.rect_stroke(
                c.expand(1.5),
                5.0,
                egui::Stroke::new(1.5, crug::paint::alpha(Color32::WHITE, 0.6)),
                egui::StrokeKind::Outside,
            );
        }
    }
    changed
}

/// A row of step on/off pads matching `step_bars` geometry. Returns true if changed.
pub fn step_toggles(
    ui: &mut Ui,
    on: &mut [bool],
    len: usize,
    playhead: Option<usize>,
    cell: egui::Vec2,
    gap: f32,
    accent: Color32,
) -> bool {
    let theme = crug::theme(ui.ctx());
    let pal = &theme.palette;
    let n = on.len();
    let size = egui::vec2(n as f32 * (cell.x + gap) - gap, cell.y);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let col_rect = |i: usize| {
        egui::Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * (cell.x + gap), rect.top()),
            cell,
        )
    };
    let mut changed = false;
    if r.clicked() {
        if let Some(pos) = r.interact_pointer_pos() {
            if let Some(i) = (0..n).find(|&i| col_rect(i).expand(gap * 0.5).contains(pos)) {
                on[i] = !on[i];
                changed = true;
            }
        }
    }
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    for i in 0..n {
        let c = col_rect(i);
        let inside = i < len;
        crug::paint::rrect_gradient(
            p,
            c,
            6.0,
            crug::paint::shade(pal.knob, 0.12),
            crug::paint::shade(pal.knob, -0.2),
        );
        p.rect_stroke(
            c,
            6.0,
            egui::Stroke::new(1.0, pal.shadow),
            egui::StrokeKind::Inside,
        );
        p.text(
            egui::pos2(c.center().x, c.top() + 10.0),
            egui::Align2::CENTER_CENTER,
            format!("{}", i + 1),
            egui::FontId::proportional(10.0),
            crug::paint::alpha(pal.text, if inside { 0.75 } else { 0.3 }),
        );
        let led = egui::Rect::from_center_size(
            egui::pos2(c.center().x, c.bottom() - 9.0),
            egui::vec2(c.width() - 18.0, 5.0),
        );
        let lit = on[i] && inside;
        let colour = if lit {
            if playhead == Some(i) {
                crug::paint::mix(accent, Color32::WHITE, 0.5)
            } else {
                accent
            }
        } else {
            crug::paint::alpha(pal.text_dim, if inside { 0.25 } else { 0.1 })
        };
        if lit {
            crug::paint::soft_rect(p, led, 3.0, crug::paint::alpha(accent, 0.5), 6.0);
        }
        p.rect_filled(led, 3.0, colour);
    }
    changed
}

/// A round undo (curved arrow left) or redo (right) button. Greyed out when disabled.
pub fn history_button(ui: &mut Ui, redo: bool, enabled: bool, tip: &str) -> Response {
    let theme = crug::theme(ui.ctx());
    let pal = &theme.palette;
    let size = egui::vec2(28.0, 28.0);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    let p = ui.painter();
    let c = rect.center();
    let hot = enabled && r.hovered();
    p.circle_filled(c, 13.0, if hot { crug::paint::shade(pal.knob, 0.15) } else { pal.knob });
    p.circle_stroke(c, 13.0, egui::Stroke::new(1.0, pal.shadow));
    let col = if enabled { pal.text } else { crug::paint::alpha(pal.text_dim, 0.45) };
    // an arc over the top, with an arrow head at the start
    let dir = if redo { -1.0 } else { 1.0 };
    let pts: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * (0.15 + 0.85 * i as f32 / 16.0);
            egui::pos2(c.x + dir * 6.5 * a.cos(), c.y + 2.5 - 6.5 * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts.clone(), egui::Stroke::new(1.8, col)));
    let tip_pt = pts[pts.len() - 1];
    let head = [tip_pt + egui::vec2(dir * 0.5, 4.5), tip_pt + egui::vec2(dir * 4.0, -1.0), tip_pt + egui::vec2(dir * -4.0, 0.5)];
    p.add(egui::Shape::convex_polygon(vec![head[0], head[1], head[2]], col, egui::Stroke::NONE));
    if enabled {
        r.on_hover_text(tip)
    } else {
        r.on_hover_text(format!("{tip} — nothing to {}", if redo { "redo" } else { "undo" }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_a_source_routes_it_once() {
        let params = Params::new(12).unwrap();
        assert_eq!(drop_source(&params, SRC_LFO1, D_CUT[0], false), 0.5);
        // a second drop keeps the amount the user may have tuned
        params.amount(SRC_LFO1, D_CUT[0]).set(0.2).unwrap();
        assert_eq!(drop_source(&params, SRC_LFO1, D_CUT[0], true), 0.2);
        assert_eq!(drop_source(&params, SRC_MSEG, D_PAN, true), -0.5);
        assert_eq!(params.amount(SRC_MSEG, D_PAN).get(), -0.5);
    }

    /// Drive a real egui frame loop: press on a chip, drag onto a knob, release.
    #[test]
    fn dragging_a_chip_onto_a_knob_routes_it() {
        use egui::{Event, PointerButton, Pos2, RawInput};
        let params = Params::new(12).unwrap();
        let shared = Shared::default();
        let ctx = egui::Context::default();
        let mut rects = (egui::Rect::NOTHING, egui::Rect::NOTHING);
        let frame = |events: Vec<Event>, rects: &mut (egui::Rect, egui::Rect)| {
            let input = RawInput { events, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    rects.0 = source_chip(ui, SRC_ENV3, Color32::RED).rect;
                    ui.add_space(40.0);
                    rects.1 = knob(&params.filt[0].cutoff, "CUT", 50.0, Color32::RED).log().dest(D_CUT[0]).show(ui, &params, &shared).rect;
                });
            });
            out.textures_delta.clear();
        };
        frame(vec![], &mut rects);
        let (chip, knob_r) = rects;
        let a = chip.center();
        let b = knob_r.center();
        let mv = |p: Pos2| Event::PointerMoved(p);
        let btn = |p: Pos2, pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![mv(a)], &mut rects);
        frame(vec![btn(a, true)], &mut rects);
        for k in 1..=6 {
            frame(vec![mv(a + (b - a) * (k as f32 / 6.0))], &mut rects);
        }
        assert_eq!(params.amount(SRC_ENV3, D_CUT[0]).get(), 0.0, "nothing until release");
        frame(vec![btn(b, false)], &mut rects);
        frame(vec![], &mut rects);
        assert_eq!(params.amount(SRC_ENV3, D_CUT[0]).get(), 0.5);
        // the knob itself didn't move
        assert_eq!(params.filt[0].cutoff.get(), params.filt[0].cutoff.info().default);
    }
}
